//! Teacher-initiated Azure checks. Private results expire on release.
use super::*;
mod coaching;
mod validation;
use accounts::database_error;
use courses::{ItemPath, workspace_access as access};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command, time::timeout};

const CHECK_TIMEOUT: Duration = Duration::from_secs(405);
const CONFLICT: StatusCode = StatusCode::CONFLICT;
const UNAVAILABLE: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const FAILED: StatusCode = StatusCode::BAD_GATEWAY;

pub(super) fn validated_comment(value: &Value) -> Option<String> {
    validation::validate(Some(value)).ok()
}

// Mono 16 kHz, signed 16-bit samples. Container timestamps can include
// codec delay/padding that isn't present in the decoded audio.
const BYTES_PER_MS: usize = 32;
const MAX_TAIL_GAP_MS: usize = 50;

fn decoded_clip(mut samples: Vec<u8>, duration_ms: i32) -> Result<Vec<u8>, &'static str> {
    let expected = duration_ms as usize * BYTES_PER_MS;
    if !samples.len().is_multiple_of(2)
        || samples.len() > expected
        || expected - samples.len() > MAX_TAIL_GAP_MS * BYTES_PER_MS
    {
        return Err("duration_mismatch");
    }
    if samples.iter().all(|&x| x == 0) {
        return Err("silent_clip");
    }
    // Keep the selected interval and worker input exact without reading
    // any audio beyond the teacher's end time.
    samples.resize(expected, 0);
    Ok(samples)
}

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
                tracing::error!("Invalid Azure pronunciation override. Expected true or false.");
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
            tracing::error!(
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

    async fn decode(
        &self,
        clip: &Clip,
        input: &Check,
        bytes: Vec<u8>,
    ) -> Result<Vec<u8>, StatusCode> {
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
        let duration = input.end_ms - input.start_ms;
        let output = timeout(
            Duration::from_secs(30),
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
                    &format!("{}ms", input.start_ms),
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
        if output.status.success() {
            decoded_clip(output.stdout, duration)
        } else {
            Err("decoder_failed")
        }
        .map_err(|code| {
            tracing::warn!(
                code,
                http_status = INVALID.as_u16(),
                "pronunciation clip rejected"
            );
            INVALID
        })
    }

    async fn recognize(&self, pcm: Vec<u8>) -> Result<Evidence, &'static str> {
        #[cfg(test)]
        if let Some(gate) = &self.mock {
            gate.notified().await;
            let detail = |symbol: &str, accuracy, top: &[&str]| SoundDetail {
                symbol: symbol.into(),
                accuracy,
                top: top.iter().map(|s| s.to_string()).collect(),
            };
            let mut evidence = Evidence {
                accuracy: 82.5,
                accuracy_sum: Some(9240.0),
                fluency: Some(76.0),
                words: 112,
                attention: 1,
                cues: vec![Cue {
                    accuracy: 64.0,
                    flagged: true,
                    sound: Some(Sound {
                        symbol: "k".into(),
                        accuracy: 60.0,
                    }),
                    sounds: vec![
                        detail("k", 60.0, &["k"]),
                        detail("ʌ", 84.0, &["ə", "ʌ"]),
                        detail("m", 77.0, &["n"]),
                        detail("f", 90.0, &[]),
                        detail("ɚ", 85.0, &["ɚ"]),
                        detail("t", 92.0, &["t"]),
                        detail("ə", 98.0, &["ə"]),
                        detail("b", 88.0, &["b"]),
                        detail("l", 95.0, &["l"]),
                    ],
                    start_ms: 100,
                    end_ms: 400,
                    word: "comfortable".into(),
                    whisper_word: None,
                }],
            };
            // The classroom test uploads a full three-minute synthetic WAV.
            if pcm.len() > 1_000_000 {
                for i in 1..26 {
                    evidence.cues.push(Cue {
                        start_ms: i * 1000,
                        end_ms: i * 1000 + 400,
                        whisper_word: None,
                        word: match i {
                            25 => "awesome".into(),
                            24 => "family".into(),
                            _ => format!("example{i}"),
                        },
                        accuracy: if i == 25 { 52.0 } else { 70.0 },
                        flagged: true,
                        // Exercise an older single-sound result and a wording mismatch.
                        sound: match i {
                            1 => Some(Sound {
                                symbol: "ih".into(),
                                accuracy: 61.0,
                            }),
                            25 => Some(Sound {
                                symbol: "ɔ".into(),
                                accuracy: 45.0,
                            }),
                            _ => None,
                        },
                        sounds: if i == 25 {
                            vec![
                                detail("ɔ", 45.0, &["ɔ"]),
                                detail("s", 82.0, &["s"]),
                                detail("ə", 82.0, &["ə"]),
                                detail("m", 82.0, &["m"]),
                            ]
                        } else {
                            vec![]
                        },
                    });
                }
                evidence.attention = 26;
            }
            return Ok(evidence);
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
            .map_err(|_| "worker_unavailable")?;
        child
            .stdin
            .take()
            .ok_or("worker_input")?
            .write_all(&pcm)
            .await
            .map_err(|_| "worker_input")?;
        let out = child
            .wait_with_output()
            .await
            .map_err(|_| "worker_failed")?;
        // Only the fixed exit codes from azure_speech.py cross this boundary.
        match out.status.code() {
            Some(0) if out.stdout.len() <= 1024 * 1024 => {
                serde_json::from_slice(&out.stdout).map_err(|_| "invalid_response")
            }
            Some(40) => Err("authorization"),
            Some(41) => Err("rate_limit"),
            _ => Err("worker_failed"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    #[serde(default)]
    cached_only: bool,
    #[serde(default)]
    background: bool,
    #[serde(default)]
    retry_feedback: bool,
    #[serde(default)]
    defer_feedback: bool,
    selection: Option<Selection>,
    refresh_revision: Option<i32>,
    attempts: i32,
    start_ms: i32,
    end_ms: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    revision: i32,
    excluded: Vec<i32>,
}

#[derive(FromRow, Serialize)]
struct Assessment {
    #[sqlx(json)]
    evidence: Evidence,
    revision: i32,
    excluded: Vec<i32>,
    suggestion: Option<String>,
    fluency_suggestion: Option<String>,
    #[sqlx(json)]
    #[serde(skip)]
    feedback_rejections: validation::Rejections,
}

type SoundLists = sqlx::types::Json<Vec<Vec<SoundDetail>>>;

#[derive(FromRow)]
struct SavedAssessment {
    #[sqlx(flatten)]
    result: Assessment,
    sound_details: Option<SoundLists>,
}

impl SavedAssessment {
    fn into_result(mut self) -> Assessment {
        self.result.evidence.attach_sounds(self.sound_details);
        self.result
    }
}

#[derive(FromRow)]
struct Clip {
    sync_active: bool,
    object_key: String,
    filename: String,
    size_bytes: i64,
    enrollment: i64,
    groq: bool,
    simple_english: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cue {
    start_ms: i32,
    end_ms: i32,
    word: String,
    // Teacher response only. Never read from Azure or write to cached evidence.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    whisper_word: Option<String>,
    accuracy: f64,
    flagged: bool,
    sound: Option<Sound>,
    // Private to the review. Coaching explicitly selects only the old single sound.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sounds: Vec<SoundDetail>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SoundDetail {
    symbol: String,
    accuracy: f64,
    top: Vec<String>,
}

impl SoundDetail {
    fn valid(&self) -> bool {
        let valid_symbol = |s: &str| {
            !s.is_empty()
                && s.len() <= 16
                && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        };
        valid_symbol(&self.symbol)
            && (0.0..=100.0).contains(&self.accuracy)
            && self.top.len() <= 5
            && self.top.iter().all(|s| valid_symbol(s))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sound {
    symbol: String,
    accuracy: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    accuracy: f64,
    // Legacy clips only stored the rounded mean.
    accuracy_sum: Option<f64>,
    fluency: Option<f64>,
    words: u32,
    attention: u32,
    cues: Vec<Cue>,
}

impl Evidence {
    // Older replicas reject unknown cue fields. Move the lists out before
    // serializing evidence, and restore them only for the owning teacher.
    fn take_sounds(&mut self) -> Option<SoundLists> {
        self.cues.iter().any(|cue| !cue.sounds.is_empty()).then(|| {
            sqlx::types::Json(
                self.cues
                    .iter_mut()
                    .map(|cue| std::mem::take(&mut cue.sounds))
                    .collect(),
            )
        })
    }

    fn attach_sounds(&mut self, lists: Option<SoundLists>) {
        if let Some(sqlx::types::Json(lists)) = lists
            && lists.len() == self.cues.len()
        {
            for (cue, sounds) in self.cues.iter_mut().zip(lists) {
                cue.sounds = sounds;
            }
        }
    }

    async fn compare_whisper(
        &mut self,
        tx: &mut sqlx::PgConnection,
        id: i64,
    ) -> Result<(), StatusCode> {
        if self.cues.is_empty() {
            return Ok(());
        }
        let words: Option<sqlx::types::Json<Vec<whisper::Word>>> = sqlx::query_scalar(
            "SELECT whisper_words FROM speaking_reviews WHERE file_id=$1 AND released IS NULL",
        )
        .bind(id)
        .fetch_one(tx)
        .await
        .map_err(database_error)?;
        if let Some(words) = words {
            for cue in &mut self.cues {
                cue.whisper_word = whisper::difference(&words, cue.start_ms, cue.end_ms, &cue.word);
            }
        }
        Ok(())
    }

    fn validate(&mut self, input: &Check) -> Result<(), StatusCode> {
        let score = |n: f64| (0.0..=100.0).contains(&n);
        let text =
            |s: &str| !s.trim().is_empty() && s.len() <= 128 && !s.chars().any(char::is_control);
        if self.words == 0
            || self.attention > self.words
            || self.cues.len() != self.attention as usize
            || !self
                .accuracy_sum
                .is_some_and(|sum| (0.0..=100.0 * self.words as f64).contains(&sum))
            || !score(self.accuracy)
            || self.fluency.is_some_and(|n| !score(n))
        {
            return Err(FAILED);
        }
        for cue in &mut self.cues {
            if cue.sounds.len() > 24 || !cue.sounds.iter().all(SoundDetail::valid) {
                cue.sounds.clear();
            }
            if cue.start_ms < 0
                || cue.start_ms >= cue.end_ms
                || cue.end_ms > input.end_ms - input.start_ms
                || !text(&cue.word)
                || !score(cue.accuracy)
                || (!cue.flagged && cue.accuracy >= 75.0)
                || cue
                    .sound
                    .as_ref()
                    .is_some_and(|s| !text(&s.symbol) || !score(s.accuracy))
            {
                return Err(FAILED);
            }
            cue.start_ms += input.start_ms;
            cue.end_ms += input.start_ms;
        }
        Ok(())
    }
}

struct Review<'a> {
    automatic: Option<i64>,
    course: Option<i64>,
    id: i64,
    user: &'a AuthenticatedUser,
}

impl Review<'_> {
    async fn authorized(
        &self,
        tx: &mut sqlx::PgConnection,
        attempts: Option<i32>,
    ) -> Result<Clip, StatusCode> {
        let version = transcriber::lock_owner(tx, self.course, self.id, self.user.id)
            .await
            .map_err(|e| {
                if e == StatusCode::NOT_FOUND {
                    CONFLICT
                } else {
                    e
                }
            })?;
        sqlx::query_as("SELECT f.object_key,f.filename,f.size_bytes,$2::bigint AS enrollment,
          COALESCE(r.az_sync_until > now(),false) AS sync_active,
          COALESCE((r.content->'style'->>'simple')::boolean,false) AS simple_english,
          (r.speech_provider='Groq' AND (NOT r.permission_requested OR (r.ai_mode='request' AND r.allow_transcription))) AS groq
          FROM speaking_reviews r JOIN assignment_files f ON f.id=r.file_id
          WHERE r.file_id=$1 AND ($3::int IS NULL OR r.az_tries=$3)
          AND (r.az_enrollment IS NULL OR r.az_enrollment=$2) AND r.released IS NULL")
          .bind(self.id).bind(version).bind(attempts)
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
      UPDATE pronunciation_budget SET period=m.month,lease=lease+1,busy_until=now()+interval '270 seconds',
        used_seconds=CASE WHEN period=m.month THEN used_seconds ELSE 0 END+$1 FROM m
      WHERE (busy_until IS NULL OR busy_until<now()) AND
        (CASE WHEN period=m.month THEN used_seconds ELSE 0 END)+$1 <= $2 RETURNING lease")
      .bind(seconds).bind(budget).fetch_optional(tx).await.map_err(database_error)?.ok_or_else(|| {
          tracing::warn!(code="busy_or_quota", "pronunciation reservation unavailable");
          StatusCode::TOO_MANY_REQUESTS
      })
}

#[derive(Deserialize)]
pub(super) struct JobQuery {
    job: i64,
}

// Polling is strictly read-only. In particular a cache miss here can never
// start another Azure check or regenerate feedback.
pub(super) async fn status(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
    axum::extract::Query(query): axum::extract::Query<JobQuery>,
) -> Result<Json<Value>, StatusCode> {
    require_role(&user, "teacher")?;
    let review = Review {
        automatic: None,
        course,
        id,
        user: &user,
    };
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let clip = review.authorized(&mut tx, None).await?;
    let (mut data, evidence, sounds) = sqlx::query_as::<_, (Value, Option<sqlx::types::Json<Evidence>>, Option<SoundLists>)>(
        "SELECT jsonb_build_object('state',j.state,'error_status',j.error_status,
           'result',CASE WHEN j.state='ready' THEN jsonb_build_object(
               'cached',false,'revision',p.revision,'excluded',p.excluded,
               'suggestion',p.suggestion,
               'fluency_suggestion',p.fluency_suggestion,'feedback_issue',j.feedback_issue) END),
               CASE WHEN j.state='ready' THEN p.evidence END,
               CASE WHEN j.state='ready' THEN p.sound_details END
         FROM pronunciation_job_status j LEFT JOIN pronunciation_results p USING(file_id,start_ms,end_ms)
         WHERE j.file_id=$1 AND j.id=$2 AND j.enrollment=$3"
    ).bind(id).bind(query.job).bind(clip.enrollment)
     .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(CONFLICT)?;
    if let Some(sqlx::types::Json(mut evidence)) = evidence {
        evidence.attach_sounds(sounds);
        evidence.compare_whisper(&mut tx, id).await?;
        data["result"]["evidence"] = json!(evidence);
    }
    Ok(Json(data))
}

// The review row is locked by authorized() before testing/replacing its job.
async fn active_job(tx: &mut sqlx::PgConnection, id: i64) -> Result<Option<i64>, StatusCode> {
    sqlx::query_scalar(
        "SELECT id FROM pronunciation_job_status WHERE file_id=$1 AND state='working'",
    )
    .bind(id)
    .fetch_optional(tx)
    .await
    .map_err(database_error)
}

pub(super) async fn assess(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
    Json(input): Json<Check>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    assess_clip(user, state, course, id, input, None).await
}

// The pipeline owns the single preview notification. Reuse the synchronous
// check inside its detached worker, then request coaching only from the cache.
pub(super) async fn part_one(
    user: &AuthenticatedUser,
    state: &AppState,
    id: i64,
    generation: i64,
    [start_ms, end_ms]: [i32; 2],
    attempts: i32,
    coaching: bool,
) -> Result<Value, StatusCode> {
    let input = Check {
        start_ms,
        end_ms,
        attempts,
        background: false,
        cached_only: coaching,
        retry_feedback: coaching,
        defer_feedback: !coaching,
        selection: None,
        refresh_revision: None,
    };
    let (_, Json(result)) = assess_clip(
        user.clone(),
        state.clone(),
        None,
        id,
        input,
        Some(generation),
    )
    .await?;
    Ok(result)
}

async fn assess_clip(
    user: AuthenticatedUser,
    state: AppState,
    course: Option<i64>,
    id: i64,
    input: Check,
    automatic: Option<i64>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    require_role(&user, "teacher")?;
    if input.attempts < 0
        || input.start_ms < 0
        || input.end_ms > 86_400_000
        || !(1000..=180_000).contains(&input.end_ms.saturating_sub(input.start_ms))
    {
        tracing::warn!(code = "invalid_range", "pronunciation clip rejected");
        return Err(INVALID);
    }
    let review = Review {
        automatic,
        course,
        id,
        user: &user,
    };
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let clip = review.authorized(&mut tx, Some(input.attempts)).await?;
    if course.is_none() {
        let (managed, active): (bool, Option<i64>) = sqlx::query_as(
            "SELECT auto_plan IS NOT NULL AND ai_status<>'cancelled', CASE WHEN auto_until>now() THEN draft_generation END
             FROM speaking_reviews WHERE file_id=$1",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        if active != automatic
            || (managed
                && automatic.is_none()
                && (!input.cached_only
                    || input.selection.is_some()
                    || input.retry_feedback
                    || input.refresh_revision.is_some()))
        {
            return Err(CONFLICT);
        }
    }
    if clip.sync_active || active_job(&mut tx, id).await?.is_some() {
        return Err(CONFLICT);
    }
    let saved = sqlx::query_as::<_, SavedAssessment>(
        "SELECT evidence,sound_details,revision,excluded,suggestion,fluency_suggestion,feedback_rejections FROM pronunciation_results
         WHERE file_id=$1 AND start_ms=$2 AND end_ms=$3",
    )
    .bind(id)
    .bind(input.start_ms)
    .bind(input.end_ms)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .map(SavedAssessment::into_result);
    if let Some(revision) = input.refresh_revision {
        // Only an explicit request can spend quota again on an older truncated clip.
        let old = saved.ok_or(CONFLICT)?;
        if revision != old.revision
            || old.evidence.cues.len() >= old.evidence.attention as usize
            || input.retry_feedback
            || input.selection.is_some()
        {
            return Err(CONFLICT);
        }
    } else if let Some(mut result) = saved {
        if let Some(selection) = &input.selection {
            if selection.revision != result.revision {
                return Err(CONFLICT);
            }
            let indices = &selection.excluded;
            if indices
                .iter()
                .any(|&i| i < 0 || i as usize >= result.evidence.cues.len())
                || indices.windows(2).any(|pair| pair[0] >= pair[1])
            {
                return Err(INVALID);
            }
            if *indices != result.excluded {
                // Commit before calling Groq. Failed coaching must never restore stale notes.
                sqlx::query(
                    "UPDATE pronunciation_results SET excluded=$4,revision=revision+1,
                    suggestion=NULL,fluency_suggestion=NULL,generating_until=NULL,feedback_rejections='{}'
                    WHERE file_id=$1 AND start_ms=$2 AND end_ms=$3",
                )
                .bind(id)
                .bind(input.start_ms)
                .bind(input.end_ms)
                .bind(indices)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
                result.revision += 1;
                result.excluded.clone_from(indices);
                result.suggestion = None;
                result.fluency_suggestion = None;
                result.feedback_rejections = Default::default();
            }
        }
        result.evidence.compare_whisper(&mut tx, id).await?;
        let generate = input.retry_feedback || input.selection.is_some();
        if generate {
            // Previous coaching diagnostics no longer describe the requested update.
            sqlx::query(
                "UPDATE pronunciation_jobs SET feedback_issue=NULL
                WHERE file_id=$1 AND start_ms=$2 AND end_ms=$3 AND feedback_issue IS NOT NULL",
            )
            .bind(id)
            .bind(input.start_ms)
            .bind(input.end_ms)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
        tx.commit().await.map_err(database_error)?;
        return Ok((
            StatusCode::OK,
            review
                .respond(&state, &input, result, true, generate)
                .await?,
        ));
    } else if input.cached_only || input.retry_feedback || input.selection.is_some() {
        // A feedback change must never send audio, even on a cache miss.
        return Err(CONFLICT);
    }
    let provider = state.pronunciation.as_ref().ok_or_else(|| {
        tracing::warn!(code = "not_configured", "pronunciation unavailable");
        UNAVAILABLE
    })?;
    let slot = provider.slot.clone().try_acquire_owned().map_err(|_| {
        tracing::warn!(code = "busy", "pronunciation capacity reached");
        StatusCode::TOO_MANY_REQUESTS
    })?;
    if input.background {
        let job: i64 = sqlx::query_scalar(
            "INSERT INTO pronunciation_jobs(file_id,enrollment,start_ms,end_ms)
             VALUES($1,$2,$3,$4)
             ON CONFLICT(file_id) DO UPDATE SET id=DEFAULT,enrollment=excluded.enrollment,
                 start_ms=excluded.start_ms,end_ms=excluded.end_ms,assessment_saved=false,announced=false,
                 started_at=clock_timestamp(),finished_at=NULL,error_status=NULL,feedback_issue=NULL
             RETURNING id",
        )
        .bind(id)
        .bind(clip.enrollment)
        .bind(input.start_ms)
        .bind(input.end_ms)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        // The task owns its permit and inputs. Disconnecting the HTTP client
        // after acceptance cannot cancel the work or its database writes.
        tokio::spawn(async move {
            let review = Review {
                automatic: None,
                course,
                id,
                user: &user,
            };
            let outcome = timeout(
                CHECK_TIMEOUT,
                review.run(&state, &input, clip, slot, Some(job)),
            )
            .await
            .unwrap_or(Err(FAILED));
            let (error, issue) = match outcome {
                Ok(Json(data)) => (None, data.get("feedback_issue").cloned()),
                Err(status) => {
                    tracing::warn!(
                        http_status = status.as_u16(),
                        "background pronunciation check failed"
                    );
                    (Some(i32::from(status.as_u16())), None)
                }
            };
            // Release, deletion and a newer job invalidate late completions.
            if sqlx::query(
                "UPDATE pronunciation_jobs SET finished_at=clock_timestamp(),
                error_status=$2,feedback_issue=$3 WHERE id=$1",
            )
            .bind(job)
            .bind(error)
            .bind(issue)
            .execute(&state.database)
            .await
            .is_err()
            {
                tracing::error!("failed to finish background pronunciation check");
            }
        });
        return Ok((StatusCode::ACCEPTED, Json(json!({"job":job}))));
    }
    if course.is_some() {
        tx.commit().await.map_err(database_error)?;
        return Ok((
            StatusCode::OK,
            review.run(&state, &input, clip, slot, None).await?,
        ));
    }
    // Publish a synchronous Tools check under the same review lock used by
    // folder deletion. Bound the work below the lease so a lost process cannot
    // leave the folder busy indefinitely. No job or Inbox entry is created.
    let deadline = tokio::time::Instant::now() + CHECK_TIMEOUT;
    let claim = sqlx::query_scalar::<_, String>(
        "UPDATE speaking_reviews SET az_sync_until=clock_timestamp()+interval '7 minutes'
         WHERE file_id=$1 RETURNING az_sync_until::text",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    let result = tokio::time::timeout_at(deadline, review.run(&state, &input, clip, slot, None))
        .await
        .unwrap_or(Err(FAILED));
    // Release on provider errors and timeouts as well as successful saves.
    // An expired request must never clear a later check's claim.
    sqlx::query(
        "UPDATE speaking_reviews SET az_sync_until=NULL
         WHERE file_id=$1 AND az_sync_until=$2::text::timestamptz",
    )
    .bind(id)
    .bind(claim)
    .execute(&state.database)
    .await
    .map_err(database_error)?;
    Ok((StatusCode::OK, result?))
}

impl Review<'_> {
    async fn run(
        &self,
        state: &AppState,
        input: &Check,
        clip: Clip,
        slot: tokio::sync::OwnedSemaphorePermit,
        job: Option<i64>,
    ) -> Result<Json<Value>, StatusCode> {
        let provider = state.pronunciation.as_ref().ok_or(UNAVAILABLE)?;
        let id = self.id;
        let bytes = state
            .materials
            .recording(clip.object_key.clone(), clip.size_bytes)
            .await?;
        let pcm = provider
            .decode(&clip, input, bytes)
            .await
            .inspect_err(|status| {
                if status.is_server_error() {
                    tracing::error!(http_status = status.as_u16(), "audio decoding failed");
                }
            })?;
        let mut tx = access(&state.database, self.user, self.course, true, false).await?;
        if self
            .authorized(&mut tx, Some(input.attempts))
            .await?
            .enrollment
            != clip.enrollment
        {
            return Err(CONFLICT);
        }
        if active_job(&mut tx, id).await? != job {
            return Err(CONFLICT);
        }
        if let Some(generation) = self.automatic {
            transcriber::part_one::renew(&mut tx, id, generation, "azure").await?;
        }
        let lease = reserve(
            &mut tx,
            (input.end_ms - input.start_ms + 999) / 1000,
            provider.budget,
        )
        .await?;
        if job.is_none() {
            sqlx::query("DELETE FROM pronunciation_jobs WHERE file_id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
        }
        sqlx::query(
            "UPDATE speaking_reviews SET az_tries=az_tries+1,
        az_start_ms=$2,az_end_ms=$3,az_enrollment=$4 WHERE file_id=$1",
        )
        .bind(id)
        .bind(input.start_ms)
        .bind(input.end_ms)
        .bind(clip.enrollment)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        let call = diagnostics::ProviderCall::new("pronunciation", "Azure");
        let result = timeout(Duration::from_secs(240), provider.recognize(pcm)).await;
        // Keep the shared lease until the cache entry is committed. Release the
        // lease on failures too, including malformed worker responses.
        let saved = async {
            let mut evidence = result.unwrap_or(Err("timeout")).map_err(|code| {
                let status = call.failed(code);
                if code == "worker_unavailable" {
                    UNAVAILABLE
                } else {
                    status
                }
            })?;
            evidence
                .validate(input)
                .map_err(|_| call.failed("invalid_response"))?;
            call.success();
            self.save_assessment(state, input, job, evidence).await
        }
        .await;
        sqlx::query("UPDATE pronunciation_budget SET busy_until=NULL WHERE lease=$1")
            .bind(lease)
            .execute(&state.database)
            .await
            .map_err(database_error)?;
        drop(slot);
        self.respond(
            state,
            input,
            saved?,
            false,
            input.refresh_revision.is_none(),
        )
        .await
    }

    async fn save_assessment(
        &self,
        state: &AppState,
        input: &Check,
        job: Option<i64>,
        mut evidence: Evidence,
    ) -> Result<Assessment, StatusCode> {
        let id = self.id;
        // Save the Azure result before contacting Groq so feedback failures never
        // require resending audio. A release invalidates all in-flight writes.
        let mut tx = access(&state.database, self.user, self.course, true, false).await?;
        self.authorized(&mut tx, Some(input.attempts + 1)).await?;
        if active_job(&mut tx, id).await? != job {
            return Err(CONFLICT);
        }
        let sounds = evidence.take_sounds();
        let revision: i32 = sqlx::query_scalar(
            "INSERT INTO pronunciation_results(file_id,start_ms,end_ms,evidence,sound_details) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (file_id,start_ms,end_ms) DO UPDATE SET evidence=excluded.evidence,
                sound_details=excluded.sound_details,
                revision=pronunciation_results.revision+1, excluded='{}',
                suggestion=NULL,fluency_suggestion=NULL,generating_until=NULL,feedback_rejections='{}'
             WHERE pronunciation_results.revision=$6 RETURNING revision",
        )
        .bind(id)
        .bind(input.start_ms)
        .bind(input.end_ms)
        .bind(sqlx::types::Json(&evidence))
        .bind(&sounds)
        .bind(input.refresh_revision)
        .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(CONFLICT)?;
        evidence.attach_sounds(sounds);
        if let Some(job) = job {
            // Publish the evidence and its job marker atomically. An older
            // result for the same interval cannot mask an interrupted recheck.
            sqlx::query("UPDATE pronunciation_jobs SET assessment_saved=true WHERE id=$1")
                .bind(job)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
        }
        // Background requests return only a job ID. Attach comparisons on the
        // authorized status read, so a later permission withdrawal takes effect.
        if job.is_none() {
            evidence.compare_whisper(&mut tx, id).await?;
        }
        tx.commit().await.map_err(database_error)?;
        Ok(Assessment {
            evidence,
            revision,
            excluded: vec![],
            suggestion: None,
            fluency_suggestion: None,
            feedback_rejections: Default::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Assessment, BYTES_PER_MS, Provider, decoded_clip, json};

    #[test]
    fn optional_sound_details_fail_closed_without_losing_review_words() {
        let input =
            serde_json::from_value(json!({"start_ms":500,"end_ms":2000,"attempts":0})).unwrap();
        let valid = json!({"symbol":"i","accuracy":100.0,"top":["ɪ","i"]});
        for sounds in [
            json!([valid]),
            json!([{"symbol":"k","accuracy":101,"top":[]}]),
            json!([{"symbol":"k","accuracy":60,"top":["two words"]}]),
            json!([{"symbol":"k","accuracy":60,"top":["a","b","c","d","e","f"]}]),
            json!(vec![valid.clone(); 25]),
        ] {
            let mut evidence: super::Evidence = serde_json::from_value(json!({
                "accuracy":68, "accuracy_sum":68, "words":1, "attention":1,
                "cues":[{"word":"prefer","start_ms":100,"end_ms":600,"accuracy":68,
                    "flagged":false,"sounds":sounds}]
            }))
            .unwrap();
            evidence.validate(&input).unwrap();
            let cue = &evidence.cues[0];
            assert_eq!(cue.start_ms, 600);
            if sounds == json!([valid]) {
                assert_eq!(json!(cue.sounds), sounds);
            } else {
                assert!(cue.sounds.is_empty());
            }
        }
    }

    #[test]
    fn pronunciation_preserves_fractional_end_and_pads_only_a_small_tail_gap() {
        // Chrome reports 147.989 s for a WebM with 147.981 s of decoded audio.
        let original = vec![7; 147_981 * BYTES_PER_MS];
        let pcm = decoded_clip(original.clone(), 147_989).unwrap();
        assert_eq!(pcm.len(), 147_989 * BYTES_PER_MS);
        assert_eq!(&pcm[..original.len()], &original);
        assert!(pcm[original.len()..].iter().all(|&x| x == 0));
        assert_eq!(decoded_clip(pcm.clone(), 147_989).unwrap(), pcm);
    }

    #[test]
    fn pronunciation_rejects_invalid_pcm_before_dispatch() {
        let expected = 1_234 * BYTES_PER_MS;
        let min = expected - 50 * BYTES_PER_MS;
        assert_eq!(decoded_clip(vec![1; min], 1234).unwrap().len(), expected);
        for size in [0, min - 2, expected - 1, expected + 2] {
            assert_eq!(decoded_clip(vec![1; size], 1234), Err("duration_mismatch"));
        }
        assert_eq!(decoded_clip(vec![0; min], 1234), Err("silent_clip"));
    }

    #[test]
    fn pronunciation_review_only_excludes_the_selected_occurrence() {
        let mut result = Assessment {
            evidence: serde_json::from_value(json!({
                "accuracy":61.0, "words":2, "attention":2, "fluency":80.0,
                "cues":[
                    {"word":"awesome","start_ms":200,"end_ms":700,"accuracy":52.0,"flagged":true},
                    {"word":"awesome","start_ms":900,"end_ms":1300,"accuracy":70.0,"flagged":false}
                ]
            }))
            .unwrap(),
            excluded: vec![0],
            revision: 1,
            suggestion: None,
            fluency_suggestion: None,
            feedback_rejections: Default::default(),
        };
        // The old rounded mean cannot yield an exact adjusted score.
        let input = result.coaching_input();
        assert!(input["accuracy"].is_null());
        assert_eq!(input["words_assessed"], 1);
        assert_eq!(
            input["review_words"],
            json!([
                {"word":"awesome","accuracy":70.0,"flagged":false,"sound":null}
            ])
        );
        result.evidence.accuracy_sum = Some(122.0);
        assert_eq!(result.coaching_input()["accuracy"], 70.0);
        result.excluded.push(1);
        let empty = result.coaching_input();
        assert_eq!(empty["words_assessed"], 0);
        assert_eq!(empty["review_words"], json!([]));
        assert!(empty["accuracy"].is_null());
    }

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
