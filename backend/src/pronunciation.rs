//! Independent, student-authorized Azure checks. Results live only in the teacher response.
use super::*;
use accounts::database_error;
use courses::access;
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

const CONFLICT: StatusCode = StatusCode::CONFLICT;
const UNAVAILABLE: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const FAILED: StatusCode = StatusCode::BAD_GATEWAY;

#[derive(Clone)]
pub(super) struct Provider {
    python: String,
    ffmpeg: String,
    key: Arc<str>,
    region: String,
    budget: i32,
    slot: Arc<tokio::sync::Semaphore>,
    #[cfg(test)]
    pub mock: Option<Arc<tokio::sync::Notify>>,
}

impl Provider {
    pub fn from_env() -> Option<Self> {
        Self::configured(|name| std::env::var(name))
    }

    fn configured(var: impl Fn(&str) -> Result<String, std::env::VarError>) -> Option<Self> {
        use std::env::VarError;
        let automatic = match var("AZURE_PRONUNCIATION_ENABLED").as_deref() {
            Err(VarError::NotPresent) => true,
            Ok("true") => false,
            Ok("false") => return None,
            _ => {
                tracing::warn!("Invalid Azure pronunciation override. Expected true or false.");
                return None;
            }
        };
        let key = var("SPEECH_KEY").unwrap_or_default();
        let region = var("SPEECH_REGION").unwrap_or_default();
        if automatic && key.is_empty() && region.is_empty() {
            return None;
        }
        let python = var("SPEECH_PYTHON").unwrap_or_default();
        let ffmpeg = var("SPEECH_FFMPEG").unwrap_or_default();
        let budget = var("SPEECH_MONTHLY_SECONDS")
            .unwrap_or_else(|_| "15000".into())
            .parse::<i32>()
            .unwrap_or_default();
        if key.trim().is_empty()
            || !(1..=18000).contains(&budget)
            || !(3..=32).contains(&region.len())
            || !region
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || [&python, &ffmpeg].iter().any(|s| {
                let path = std::path::Path::new(s);
                !path.is_absolute() || !path.is_file()
            })
        {
            tracing::warn!(
                "Azure pronunciation disabled: check SDK paths, key, region and monthly limit"
            );
            return None;
        }
        Some(Self {
            python,
            ffmpeg,
            key: key.trim().into(),
            region,
            budget,
            slot: Arc::new(tokio::sync::Semaphore::new(1)),
            #[cfg(test)]
            mock: None,
        })
    }

    #[cfg(test)]
    pub fn fake(budget: i32, mock: Arc<tokio::sync::Notify>) -> Self {
        Self {
            python: String::new(),
            ffmpeg: String::new(),
            key: "".into(),
            region: String::new(),
            budget,
            slot: Arc::new(tokio::sync::Semaphore::new(1)),
            mock: Some(mock),
        }
    }

    async fn decode(&self, clip: &Clip, bytes: Vec<u8>) -> Result<Vec<u8>, StatusCode> {
        #[cfg(test)]
        if self.mock.is_some() {
            return Ok(bytes);
        }
        let format = match materials::content_type(&clip.filename, true)? {
            "audio/wav" => "wav",
            "audio/mpeg" => "mp3",
            "audio/webm" => "matroska",
            "audio/mp4" => "mov",
            _ => return Err(INVALID),
        };
        // A private seekable input also handles M4A files with a trailing index.
        let file = tempfile::NamedTempFile::new().map_err(|_| UNAVAILABLE)?;
        tokio::fs::write(file.path(), bytes)
            .await
            .map_err(|_| UNAVAILABLE)?;
        let duration = clip.end_ms - clip.start_ms;
        let output = timeout(
            Duration::from_secs(15),
            Command::new(&self.ffmpeg)
                .env_clear()
                .kill_on_drop(true)
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-xerror",
                    "-protocol_whitelist",
                    "file",
                    "-threads",
                    "1",
                    "-f",
                    format,
                    "-i",
                ])
                .arg(file.path())
                .args([
                    "-map",
                    "0:a:0",
                    "-ss",
                    &format!("{}ms", clip.start_ms),
                    "-t",
                    &format!("{duration}ms"),
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-f",
                    "s16le",
                    "pipe:1",
                ])
                .stderr(Stdio::null())
                .output(),
        )
        .await
        .map_err(|_| FAILED)?
        .map_err(|_| UNAVAILABLE)?;
        let samples = output.stdout;
        if !output.status.success()
            || samples.len() != duration as usize * 32
            || samples.iter().all(|&x| x == 0)
        {
            return Err(INVALID);
        }
        Ok(samples)
    }

    async fn recognize(&self, pcm: Vec<u8>) -> Result<Vec<Cue>, StatusCode> {
        #[cfg(test)]
        if let Some(gate) = &self.mock {
            gate.notified().await;
            return Ok(vec![Cue {
                start_ms: 100,
                end_ms: 400,
                word: "comfortable".into(),
            }]);
        }
        // Only the SDK child gets the key. No filenames, identities or questions.
        let mut child = Command::new(&self.python)
            .env_clear()
            .env("SPEECH_KEY", self.key.as_ref())
            .env("SPEECH_REGION", &self.region)
            .args(["-I", "-c", include_str!("azure_speech.py")])
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| UNAVAILABLE)?;
        child
            .stdin
            .take()
            .ok_or(FAILED)?
            .write_all(&pcm)
            .await
            .map_err(|_| FAILED)?;
        let out = child.wait_with_output().await.map_err(|_| FAILED)?;
        if !out.status.success() || out.stdout.len() > 16384 {
            return Err(FAILED);
        }
        serde_json::from_slice(&out.stdout).map_err(|_| FAILED)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    version: i64,
    start_ms: i32,
    end_ms: i32,
}

pub(super) async fn request(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Selection>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    state.pronunciation.as_ref().ok_or(UNAVAILABLE)?;
    if input.start_ms < 0
        || input.end_ms > 86_400_000
        || !(1000..=60_000).contains(&input.end_ms.saturating_sub(input.start_ms))
    {
        return Err(INVALID);
    }
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let version=sqlx::query_scalar("UPDATE speaking_reviews r SET az_version=az_version+1,az_start_ms=$5,az_end_ms=$6,
      az_granted=false,az_enrollment=e.version FROM enrollments e JOIN app_users u ON u.id=e.student_id
      WHERE r.course_id=$1 AND r.file_id=$2 AND r.teacher_id=$3 AND r.az_version=$4 AND r.released IS NULL
        AND r.az_tries<3 AND e.course_id=r.course_id AND e.student_id=r.student_id AND e.status='active' AND u.is_active
      RETURNING r.az_version")
      .bind(course).bind(id).bind(user.id).bind(input.version).bind(input.start_ms).bind(input.end_ms)
      .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(CONFLICT)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(version))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Grant {
    version: i64,
    allow: bool,
}

pub(super) async fn consent(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Grant>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "student")?;
    if input.allow && state.pronunciation.is_none() {
        return Err(UNAVAILABLE);
    }
    let mut tx = access(&state.database, &user, course, input.allow, false).await?;
    sqlx::query_scalar::<_,i64>("UPDATE speaking_reviews r SET az_version=az_version+1,az_granted=$5
      FROM enrollments e WHERE r.course_id=$1 AND r.file_id=$2 AND r.student_id=$3 AND r.az_version=$4
      AND r.released IS NULL AND r.az_granted<>$5 AND e.course_id=r.course_id AND e.student_id=r.student_id
      AND e.status='active' AND r.az_enrollment=e.version RETURNING r.file_id")
      .bind(course).bind(id).bind(user.id).bind(input.version).bind(input.allow)
      .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(CONFLICT)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    version: i64,
    attempts: i32,
    learner_only: bool,
}
#[derive(FromRow)]
struct Clip {
    object_key: String,
    filename: String,
    size_bytes: i64,
    start_ms: i32,
    end_ms: i32,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cue {
    start_ms: i32,
    end_ms: i32,
    word: String,
}

struct Review<'a> {
    course: i64,
    id: i64,
    user: &'a AuthenticatedUser,
    version: i64,
}

impl Review<'_> {
    async fn authorized(
        &self,
        tx: &mut sqlx::PgConnection,
        attempts: i32,
    ) -> Result<Clip, StatusCode> {
        sqlx::query_as("SELECT f.object_key,f.filename,f.size_bytes,r.az_start_ms AS start_ms,r.az_end_ms AS end_ms
          FROM speaking_reviews r JOIN assignment_files f ON f.id=r.file_id
          JOIN enrollments e ON e.course_id=r.course_id AND e.student_id=r.student_id
          JOIN app_users u ON u.id=r.student_id WHERE r.course_id=$1 AND r.file_id=$2 AND r.teacher_id=$3
          AND r.az_version=$4 AND r.az_tries=$5 AND r.az_granted AND r.az_enrollment=e.version
          AND r.released IS NULL AND e.status='active' AND u.is_active FOR UPDATE OF r FOR SHARE OF e,u")
          .bind(self.course).bind(self.id).bind(self.user.id).bind(self.version).bind(attempts)
          .fetch_optional(tx).await.map_err(database_error)?.ok_or(CONFLICT)
    }
}

// Reserve before sending. Even a timeout may have consumed quota. A lease spans
// replicas and expires after the bounded worker if this process is interrupted.
async fn reserve(
    tx: &mut sqlx::PgConnection,
    seconds: i32,
    budget: i32,
) -> Result<i64, StatusCode> {
    sqlx::query_scalar("WITH m AS (SELECT date_trunc('month',now() AT TIME ZONE 'UTC')::date AS month)
      UPDATE pronunciation_budget SET period=m.month,lease=lease+1,busy_until=now()+interval '120 seconds',
        used_seconds=CASE WHEN period=m.month THEN used_seconds ELSE 0 END+$1 FROM m
      WHERE (busy_until IS NULL OR busy_until<now()) AND
        (CASE WHEN period=m.month THEN used_seconds ELSE 0 END)+$1 <= $2 RETURNING lease")
      .bind(seconds).bind(budget).fetch_optional(tx).await.map_err(database_error)?.ok_or(StatusCode::TOO_MANY_REQUESTS)
}

pub(super) async fn assess(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Check>,
) -> Result<Json<Value>, StatusCode> {
    require_role(&user, "teacher")?;
    if !input.learner_only || !(0..3).contains(&input.attempts) {
        return Err(INVALID);
    }
    let provider = state.pronunciation.as_ref().ok_or(UNAVAILABLE)?;
    let _slot = provider
        .slot
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let review = Review {
        course,
        id,
        user: &user,
        version: input.version,
    };
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let clip = review.authorized(&mut tx, input.attempts).await?;
    tx.commit().await.map_err(database_error)?;
    let bytes = state
        .materials
        .recording(clip.object_key.clone(), clip.size_bytes)
        .await?;
    let pcm = provider.decode(&clip, bytes).await?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    review.authorized(&mut tx, input.attempts).await?;
    let lease = reserve(
        &mut tx,
        (clip.end_ms - clip.start_ms + 999) / 1000,
        provider.budget,
    )
    .await?;
    sqlx::query("UPDATE speaking_reviews SET az_tries=az_tries+1 WHERE file_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    let result = timeout(Duration::from_secs(100), provider.recognize(pcm)).await;
    sqlx::query("UPDATE pronunciation_budget SET busy_until=NULL WHERE lease=$1")
        .bind(lease)
        .execute(&state.database)
        .await
        .map_err(database_error)?;
    let mut cues = result.map_err(|_| FAILED)??;
    if cues.len() > 12 {
        return Err(FAILED);
    }
    for cue in &mut cues {
        if cue.start_ms < 0
            || cue.start_ms >= cue.end_ms
            || cue.end_ms > clip.end_ms - clip.start_ms
            || cue.word.trim().is_empty()
            || cue.word.len() > 128
            || cue.word.chars().any(char::is_control)
        {
            return Err(FAILED);
        }
        cue.start_ms += clip.start_ms;
        cue.end_ms += clip.start_ms;
    }
    // Recheck release, withdrawal, session and enrollment after the external call.
    let mut tx = access(&state.database, &user, course, true, false).await?;
    review.authorized(&mut tx, input.attempts + 1).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(json!({"cues":cues})))
}

#[cfg(test)]
mod tests {
    use super::Provider;

    #[test]
    fn pronunciation_uses_configured_azure_by_default_and_respects_opt_out() {
        let executable = std::env::current_exe().unwrap();
        let configured = |flag: Option<&str>, key: &str, region: &str, budget: &str| {
            Provider::configured(|name| {
                match name {
                    "AZURE_PRONUNCIATION_ENABLED" => flag,
                    "SPEECH_KEY" => Some(key),
                    "SPEECH_REGION" => Some(region),
                    "SPEECH_PYTHON" | "SPEECH_FFMPEG" => executable.to_str(),
                    "SPEECH_MONTHLY_SECONDS" => Some(budget),
                    _ => None,
                }
                .map(str::to_owned)
                .ok_or(std::env::VarError::NotPresent)
            })
            .is_some()
        };
        assert!(configured(None, "dummy", "southeastasia", "15000"));
        assert!(configured(Some("true"), "dummy", "southeastasia", "15000"));
        for flag in ["false", "invalid", ""] {
            assert!(!configured(Some(flag), "dummy", "southeastasia", "15000"));
        }
        assert!(!configured(None, "", "southeastasia", "15000"));
        assert!(!configured(None, "dummy", "", "15000"));
        assert!(!configured(None, "dummy", "southeastasia", "0"));
    }
}
