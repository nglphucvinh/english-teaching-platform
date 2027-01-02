use super::*;
use accounts::database_error;
use reqwest::{Client, multipart};
use std::time::Duration;
use tokio::sync::Semaphore;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Service {
    Groq,
    OpenAI,
}

impl Service {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Groq => "Groq",
            Self::OpenAI => "OpenAI",
        }
    }

    fn select(value: &str, groq_configured: bool) -> Result<Self, &'static str> {
        match value.trim().to_ascii_lowercase().as_str() {
            "groq" => Ok(Self::Groq),
            "openai" => Ok(Self::OpenAI),
            "" if groq_configured => Ok(Self::Groq),
            "" => Ok(Self::OpenAI),
            _ => Err("SPEAKING_PROVIDER must be groq or openai"),
        }
    }
}

impl AppState {
    pub(super) fn speech_provider(&self) -> Option<&'static str> {
        self.transcriber.as_ref().map(|p| p.service.name())
    }
}

const UNAVAILABLE: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

#[derive(Clone)]
pub(super) struct Provider {
    pub(super) service: Service,
    client: Client,
    endpoint: String,
    key: Arc<str>,
    pub(super) slots: Arc<Semaphore>,
}

#[derive(Deserialize)]
pub(super) struct Draft {
    pub text: String,
    #[serde(default)]
    pub words: serde_json::Value,
}

impl Provider {
    pub(super) fn from_env() -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let groq = std::env::var("GROQ_API_KEY").unwrap_or_default();
        let selection = std::env::var("SPEAKING_PROVIDER").unwrap_or_default();
        let service = Service::select(&selection, !groq.trim().is_empty())?;
        let (endpoint, key) = match service {
            Service::Groq => ("https://api.groq.com/openai/v1", groq),
            Service::OpenAI => (
                "https://api.openai.com/v1",
                std::env::var("OPENAI_API_KEY").unwrap_or_default(),
            ),
        };
        if key.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(Self::new(service, endpoint, key.trim())?))
    }

    fn new(service: Service, endpoint: &str, key: &str) -> Result<Self, reqwest::Error> {
        Ok(Self {
            service,
            client: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(90))
                .build()?,
            endpoint: endpoint.into(),
            key: key.into(),
            slots: Arc::new(Semaphore::new(2)),
        })
    }

    #[cfg(test)]
    pub(super) fn local(addr: SocketAddr) -> Self {
        Self::local_for(addr, Service::OpenAI)
    }

    #[cfg(test)]
    pub(super) fn local_for(addr: SocketAddr, service: Service) -> Self {
        Self::new(service, &format!("http://{addr}/v1"), "test-key").unwrap()
    }

    pub(super) fn preview_request(&self) -> reqwest::RequestBuilder {
        let path = match self.service {
            Service::Groq => "chat/completions",
            Service::OpenAI => "responses",
        };
        self.client
            .post(format!("{}/{path}", self.endpoint))
            .bearer_auth(&*self.key)
            .timeout(Duration::from_secs(150))
    }

    pub(super) async fn transcribe(
        &self,
        audio: Vec<u8>,
        filename: &str,
        word_timings: bool,
    ) -> Result<Draft, StatusCode> {
        let ext = filename
            .rsplit_once('.')
            .ok_or(StatusCode::UNSUPPORTED_MEDIA_TYPE)?
            .1
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "wav" => "audio/wav",
            "mp3" => "audio/mpeg",
            "webm" => "audio/webm",
            "m4a" => "audio/mp4",
            _ => return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE),
        };
        // Avoid sending student names, the original filename or assignment metadata.
        let part = multipart::Part::bytes(audio)
            .file_name(format!("recording.{ext}"))
            .mime_str(mime)
            .map_err(|_| UNAVAILABLE)?;
        let form = multipart::Form::new().part("file", part);
        let form = match self.service {
            Service::Groq => form
                .text("model", "whisper-large-v3-turbo")
                .text("language", "en"),
            Service::OpenAI => form.text("model", "gpt-transcribe"),
        };
        let form = match self.service {
            Service::Groq if word_timings => form
                .text("response_format", "verbose_json")
                .text("timestamp_granularities[]", "word"),
            Service::Groq => form.text("response_format", "json"),
            Service::OpenAI => form,
        };
        let call = diagnostics::ProviderCall::new("transcription", self.service.name());
        let request = self
            .client
            .post(format!("{}/audio/transcriptions", self.endpoint))
            .bearer_auth(&*self.key)
            .multipart(form);
        let draft: Draft = call.json(request).await?;
        let text = draft.text.trim();
        if text.is_empty() || text.contains('\0') || text.chars().count() > 50000 {
            return Err(call.failed("invalid_response"));
        }
        call.success();
        Ok(Draft {
            text: text.to_owned(),
            words: draft.words,
        })
    }
}

#[derive(FromRow)]
struct Source {
    speech_provider: String,
    object_key: String,
    filename: String,
    size_bytes: i64,
    draft_transcript: Option<String>,
    busy: bool,
    enrollment_version: i64,
    draft_generation: i64,
}

#[derive(Clone, Copy)]
struct Attempt {
    course: i64,
    assignment: Option<i64>,
    id: i64,
}

impl Attempt {
    async fn open<'a>(
        self,
        pool: &'a PgPool,
        user: &AuthenticatedUser,
    ) -> Result<(courses::Tx<'a>, Source), StatusCode> {
        let mut tx = courses::access(pool, user, self.course, true, false).await?;
        let source = if let Some(assignment) = self.assignment {
            sqlx::query_as(
                "SELECT f.object_key,f.filename,f.size_bytes,t.speech_provider,t.draft_transcript,
                    t.draft_generation,e.version AS enrollment_version,
                    COALESCE(t.draft_started_at>clock_timestamp()-INTERVAL '3 minutes',false) AS busy
                 FROM assignment_attempts t JOIN assignments a ON a.id=t.assignment_id
                 JOIN assignment_files f ON f.id=t.file_id
                 JOIN enrollments e ON e.course_id=t.course_id AND e.student_id=t.student_id
                 JOIN app_users u ON u.id=t.student_id
                 WHERE t.course_id=$1 AND t.assignment_id=$2 AND t.id=$3 AND a.speaking
                 AND t.allow_transcription AND t.reviewed_at IS NULL
                 AND e.status='active' AND u.is_active FOR SHARE OF e,u FOR UPDATE OF t",
            )
            .bind(self.course)
            .bind(assignment)
            .bind(self.id)
            .fetch_optional(&mut *tx)
            .await
        } else {
            sqlx::query_as(
                "SELECT f.object_key,f.filename,f.size_bytes,r.speech_provider,r.draft_transcript,
                    r.draft_generation,e.version AS enrollment_version,
                    COALESCE(r.draft_started_at>clock_timestamp()-INTERVAL '3 minutes',false) AS busy
                 FROM speaking_reviews r JOIN assignment_files f ON f.id=r.file_id
                 JOIN enrollments e ON e.course_id=r.course_id AND e.student_id=r.student_id
                 JOIN app_users u ON u.id=r.student_id
                 WHERE r.course_id=$1 AND r.file_id=$2 AND r.allow_transcription AND r.ai_mode='manual'
                 AND r.released IS NULL AND e.status='active' AND u.is_active
                 FOR SHARE OF e,u FOR UPDATE OF r",
            )
            .bind(self.course)
            .bind(self.id)
            .fetch_optional(&mut *tx)
            .await
        }
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
        Ok((tx, source))
    }

    async fn run(
        self,
        state: AppState,
        user: AuthenticatedUser,
    ) -> Result<Json<String>, StatusCode> {
        let (mut tx, source) = self.open(&state.database, &user).await?;
        if let Some(text) = source.draft_transcript {
            return Ok(Json(text));
        }
        if source.busy {
            tracing::warn!(code = "in_progress", "transcription already in progress");
            return Err(StatusCode::CONFLICT);
        }
        let Some(provider) = state
            .transcriber
            .as_ref()
            .filter(|p| source.speech_provider == p.service.name())
        else {
            tracing::warn!(
                code = "not_configured",
                "transcription provider unavailable"
            );
            return Err(UNAVAILABLE);
        };
        let _slot = provider.slots.try_acquire().map_err(|_| {
            tracing::warn!(code = "busy", "transcription capacity reached");
            UNAVAILABLE
        })?;
        // Commit a recoverable reservation before object storage and external I/O.
        let reserve = if self.assignment.is_some() {
            "UPDATE assignment_attempts SET draft_generation=draft_generation+1,
             draft_started_at=clock_timestamp() WHERE id=$1 RETURNING draft_generation"
        } else {
            "UPDATE speaking_reviews SET draft_generation=draft_generation+1,
             draft_started_at=clock_timestamp() WHERE file_id=$1 RETURNING draft_generation"
        };
        let generation: i64 = sqlx::query_scalar(reserve)
            .bind(self.id)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;

        let result = async {
            let audio = state
                .materials
                .recording(source.object_key, source.size_bytes)
                .await?;
            // The teacher may have signed out, or the roster may have changed during download.
            let (tx, current) = self.open(&state.database, &user).await?;
            if current.enrollment_version != source.enrollment_version
                || current.draft_generation != generation
            {
                return Err(StatusCode::CONFLICT);
            }
            tx.commit().await.map_err(database_error)?;
            let text = provider
                .transcribe(audio, &source.filename, false)
                .await?
                .text;
            let (mut tx, current) = self.open(&state.database, &user).await?;
            if current.enrollment_version != source.enrollment_version
                || current.draft_generation != generation
            {
                return Err(StatusCode::CONFLICT);
            }
            let save = if self.assignment.is_some() {
                "UPDATE assignment_attempts SET draft_transcript=$3,draft_started_at=NULL
                 WHERE id=$1 AND draft_generation=$2 AND draft_started_at IS NOT NULL"
            } else {
                "UPDATE speaking_reviews SET draft_transcript=$3,draft_started_at=NULL
                 WHERE file_id=$1 AND draft_generation=$2 AND draft_started_at IS NOT NULL"
            };
            let saved = sqlx::query(save)
                .bind(self.id)
                .bind(generation)
                .bind(&text)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
            if saved.rows_affected() != 1 {
                return Err(StatusCode::CONFLICT);
            }
            tx.commit().await.map_err(database_error)?;
            Ok(Json(text))
        }
        .await;
        if result.is_err() {
            let clear = if self.assignment.is_some() {
                "UPDATE assignment_attempts SET draft_started_at=NULL WHERE id=$1 AND draft_generation=$2"
            } else {
                "UPDATE speaking_reviews SET draft_started_at=NULL WHERE file_id=$1 AND draft_generation=$2"
            };
            sqlx::query(clear)
                .bind(self.id)
                .bind(generation)
                .execute(&state.database)
                .await
                .map_err(database_error)?;
        }
        result
    }
}

pub(super) async fn generate(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, assignment, id)): Path<(i64, i64, i64)>,
) -> Result<Json<String>, StatusCode> {
    require_role(&user, "teacher")?;
    // Finish saving a paid result even if the browser closes before the reply.
    tokio::spawn(
        Attempt {
            course,
            assignment: Some(assignment),
            id,
        }
        .run(state, user),
    )
    .await
    .map_err(|_| {
        tracing::error!("transcription task failed");
        UNAVAILABLE
    })?
}

pub(super) async fn generate_review(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
) -> Result<Json<String>, StatusCode> {
    require_role(&user, "teacher")?;
    tokio::spawn(
        Attempt {
            course,
            assignment: None,
            id,
        }
        .run(state, user),
    )
    .await
    .map_err(|_| {
        tracing::error!("transcription task failed");
        UNAVAILABLE
    })?
}

#[test]
fn explicit_selection_never_falls_back_to_another_service() {
    assert_eq!(Service::select("", true), Ok(Service::Groq));
    assert_eq!(Service::select("", false), Ok(Service::OpenAI));
    assert_eq!(Service::select("openai", true), Ok(Service::OpenAI));
    assert_eq!(Service::select("Groq", false), Ok(Service::Groq));
    assert!(Service::select("unknown", true).is_err());
}
