//! Private teacher uploads. A learner sees a permission request or a finished review.
use super::*;
#[path = "speaking_folders.rs"]
pub(super) mod folders;
#[path = "overall.rs"]
mod overall;
#[path = "part_one.rs"]
pub(super) mod part_one;
#[path = "transcript_feedback.rs"]
mod transcript_feedback;
use ielts_feedback::transcript::{Target, Tracking};
#[path = "speaking_preview.rs"]
mod preview;
use accounts::database_error;
use axum::extract::Query;
use courses::{ItemPath, WorkspacePath, workspace_access as access};
use ielts_feedback::{
    Marking,
    refinement::{Comments, Refinement, Style},
};
pub(super) use overall::suggest;
use serde_json::{Value, json};
use sqlx::types::Json as DbJson;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct New {
    file_id: i64,
    part_one: Option<part_one::Plan>,
    folder_id: Option<i64>,
    student_id: Option<i64>,
    title: String,
    part: String,
    questions: Vec<String>,
    #[serde(default)]
    permission_requested: bool,
    storage_confirmed: Option<bool>,
    #[serde(default)]
    ai_mode: Option<String>,
    #[serde(default)]
    openai_permission: bool,
    speech_provider: Option<String>,
    provider_permission: Option<bool>,
    #[serde(default)]
    simple_english: bool,
}

pub(crate) fn feedback_instructions(base: &str, simple: bool) -> String {
    if !simple {
        return base.to_owned();
    }
    format!("{base}\nUse simple English (CEFR A2) for all student feedback, including answer notes and practice goals.
Use everyday words. Aim for eight to twelve words per sentence and one idea at a time.
Explain necessary technical words simply. Keep examples, corrections and evidence accurate.
Give clear steps the learner can try. Be encouraging and respectful to adults.
Never label the learner or mention their level. Do not simplify transcripts, quotations or questions.")
}

fn valid(text: &str, limit: usize) -> bool {
    !text.contains('\0') && text.chars().count() <= limit
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(WorkspacePath { course }): Path<WorkspacePath>,
    Json(new): Json<New>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "teacher")?;
    // A legacy transcription grant never implies permission for automatic feedback.
    let mode = new.ai_mode.as_deref().unwrap_or("manual");
    let provider = new.speech_provider.as_deref().unwrap_or("OpenAI");
    if let Some(plan) = &new.part_one
        && (course.is_some()
            || new.part != "1"
            || provider != "Groq"
            || mode != "private"
            || !plan.valid())
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    if (new.openai_permission && provider != "OpenAI")
        || (new.simple_english && (provider != "Groq" || mode == "manual"))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    // New teacher uploads rely on the platform agreement. Honor explicit
    // choices from older clients, including requests to wait for the student.
    let status = match (
        mode,
        new.permission_requested,
        new.provider_permission.unwrap_or(mode == "private") || new.openai_permission,
    ) {
        ("manual", _, false) => "none",
        ("private", false, true) => "working",
        ("request", true, false) => "waiting",
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    if (course.is_some() && new.folder_id.is_some())
        || course.is_some() != new.student_id.is_some()
        || (course.is_none() && (new.permission_requested || new.part == "mock"))
        || new.storage_confirmed == Some(false)
        || !matches!(new.part.as_str(), "1" | "2" | "3" | "mock")
        || new.title.trim().is_empty()
        || !valid(&new.title, 200)
        || !(1..=30).contains(&new.questions.len())
        || new
            .questions
            .iter()
            .any(|q| q.trim().is_empty() || !valid(q, 2000))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Keep reserve=true. workspace_access locks the course (FOR UPDATE) or
    // private teacher (FOR NO KEY UPDATE) until commit. A concurrent submit
    // waits here, then its separate READ COMMITTED query sees the winning
    // review before trying to consume the same staged file.
    let mut tx = access(&state.database, &user, course, true, true).await?;
    let enrollment: i64 = if course.is_some() {
        sqlx::query_scalar(
            "SELECT e.version FROM enrollments e JOIN app_users u ON u.id=e.student_id
        WHERE e.course_id=$1 AND e.student_id=$2 AND e.status='active' AND u.is_active
        FOR SHARE OF e,u",
        )
        .bind(course)
        .bind(new.student_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?
    } else {
        0
    };
    // The staged file is the retry key. Never reassign it to another learner.
    let prior: Option<bool> = sqlx::query_scalar(
        "SELECT student_id IS NOT DISTINCT FROM $3 AND title=$4 AND part=$5 AND questions=$6 AND permission_requested=$7 AND ai_mode=$8 AND speech_provider=$9 AND initial_simple_english=$11 AND folder_id IS NOT DISTINCT FROM $12 AND auto_plan IS NOT DISTINCT FROM $13
         FROM speaking_reviews WHERE file_id=$1 AND course_id IS NOT DISTINCT FROM $2 AND teacher_id=$10",
    )
    .bind(new.file_id)
    .bind(course)
    .bind(new.student_id)
    .bind(&new.title)
    .bind(&new.part)
    .bind(DbJson(&new.questions))
    .bind(new.permission_requested)
    .bind(mode)
    .bind(provider)
    .bind(user.id)
    .bind(new.simple_english)
    .bind(new.folder_id)
    .bind(new.part_one.as_ref().map(DbJson))
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    if let Some(same) = prior {
        return if same {
            Ok((StatusCode::CREATED, Json(new.file_id)))
        } else {
            Err(StatusCode::CONFLICT)
        };
    }
    if (new.permission_requested || mode == "private") && state.transcriber.is_none() {
        tracing::warn!(code = "not_configured", "speaking preview unavailable");
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    if !matches!(provider, "Groq" | "OpenAI")
        || ((new.permission_requested || mode == "private")
            && state.speech_provider() != Some(provider))
    {
        return Err(StatusCode::CONFLICT);
    }
    if let Some(id) = new.folder_id {
        folders::check(&mut tx, user.id, id).await?;
    }
    assignments::files::link(&mut tx, user.id, course, None, Some(new.file_id)).await?;
    let (name, size): (String, i64) =
        sqlx::query_as("SELECT filename,size_bytes FROM assignment_files WHERE id=$1")
            .bind(new.file_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
    if size > materials::AUDIO_LIMIT as i64
        || !materials::content_type(&name, true)?.starts_with("audio/")
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    sqlx::query(
        "INSERT INTO speaking_reviews(file_id,course_id,teacher_id,student_id,
        title,part,questions,permission_requested,ai_mode,ai_status,ai_authorized_at,draft_started_at,ai_tries,speech_provider,preview_enrollment,initial_simple_english,folder_id,auto_plan)
        VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,
            CASE WHEN $9='private' THEN now() END,CASE WHEN $9='private' THEN now() END,
            CASE WHEN $9='private' THEN 1 ELSE 0 END,$11,$12,$13,$14,$15)",
    )
    .bind(new.file_id)
    .bind(course)
    .bind(user.id)
    .bind(new.student_id)
    .bind(new.title)
    .bind(new.part)
    .bind(DbJson(new.questions))
    .bind(new.permission_requested)
    .bind(mode)
    .bind(status)
    .bind(provider)
    .bind((mode=="private").then_some(enrollment))
    .bind(new.simple_english)
    .bind(new.folder_id)
    .bind(new.part_one.as_ref().map(DbJson))
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    if mode == "private" {
        preview::Job {
            course,
            id: new.file_id,
            generation: 0,
        }
        .start(state, user);
    }
    Ok((StatusCode::CREATED, Json(new.file_id)))
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(WorkspacePath { course }): Path<WorkspacePath>,
) -> Result<Json<Value>, StatusCode> {
    // Keep folder membership stable across the two history reads.
    let mut tx = access(&state.database, &user, course, false, course.is_none()).await?;
    let items: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('id',r.file_id,'student',u.display_name,'title',r.title,
         'version',CASE WHEN r.teacher_id=$2 THEN r.version END,
         'folder_id',r.folder_id,'folder_version',CASE WHEN r.course_id IS NULL THEN r.folder_version END,
         'pronunciation_state',CASE WHEN r.teacher_id=$2 AND r.released IS NULL THEN
             (SELECT state FROM pronunciation_job_status WHERE file_id=r.file_id AND enrollment=COALESCE(e.version,0)) END,
         'saved_at',CASE WHEN r.course_id IS NULL THEN extract(epoch FROM r.saved_at)::bigint END,
         'part',r.part,'requested',r.permission_requested,'allowed',r.allow_transcription,
         'auto_stage',r.auto_stage,'auto_clip',r.auto_clip,'auto_error',r.auto_error,
         'automatic',r.auto_plan IS NOT NULL AND r.ai_status<>'cancelled',
         'ai_status',CASE WHEN r.teacher_id=$2 THEN CASE WHEN r.auto_until>now() THEN 'working' WHEN r.ai_status='working'
             AND r.draft_started_at<now()-interval '4 minutes' THEN 'failed' ELSE r.ai_status END END,
         'ai_mode',r.ai_mode,'speech_provider',r.speech_provider,'returned',r.released IS NOT NULL)
         FROM speaking_reviews r LEFT JOIN app_users u ON u.id=r.student_id
         LEFT JOIN enrollments e ON e.course_id=r.course_id AND e.student_id=r.student_id
         WHERE r.course_id IS NOT DISTINCT FROM $1 AND (r.course_id IS NULL OR (e.status='active' AND u.is_active))
           AND (r.teacher_id=$2 OR (r.student_id=$2
            AND (r.permission_requested OR r.released IS NOT NULL)))
         ORDER BY r.file_id DESC",
    )
    .bind(course)
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let mut index = json!({"items":items,"enabled":state.transcriber.is_some(),"speech_provider":state.speech_provider()});
    if course.is_none() {
        index["folders"] = json!(folders::list(&mut tx, user.id).await?);
    }
    Ok(Json(index))
}

pub(super) async fn detail(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
) -> Result<Json<Value>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let data: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object('id',r.file_id,'student',u.display_name,'title',r.title,
         'pronunciation',jsonb_build_object('enabled',$4::bool,
           'job',CASE WHEN r.teacher_id=$3 AND r.released IS NULL THEN
             (SELECT jsonb_build_object('id',j.id,'state',j.state,'start_ms',j.start_ms,'end_ms',j.end_ms,
                  'error_status',j.error_status,'elapsed',greatest(0,extract(epoch FROM now()-j.started_at)::int))
              FROM pronunciation_job_status j WHERE j.file_id=r.file_id AND j.enrollment=COALESCE(e.version,0)) END,
           'start_ms',CASE WHEN r.teacher_id=$3 AND r.az_enrollment=COALESCE(e.version,0) THEN r.az_start_ms END,
           'end_ms',CASE WHEN r.teacher_id=$3 AND r.az_enrollment=COALESCE(e.version,0) THEN r.az_end_ms END,
           'stale',COALESCE(r.az_enrollment<>COALESCE(e.version,0),false),
           'attempts',CASE WHEN r.teacher_id=$3 THEN r.az_tries END,
           'groq',($5::bool AND r.speech_provider='Groq' AND
             (NOT r.permission_requested OR (r.ai_mode='request' AND r.allow_transcription))),
           'saved',CASE WHEN r.teacher_id=$3 AND r.released IS NULL AND r.az_enrollment=COALESCE(e.version,0)
             THEN (SELECT jsonb_agg(jsonb_build_array(p.start_ms,p.end_ms) ORDER BY p.start_ms,p.end_ms)
                   FROM pronunciation_results p WHERE p.file_id=r.file_id) END),
         'part',r.part,'questions',r.questions,'requested',r.permission_requested,'allowed',r.allow_transcription,
         'consent_version',r.consent_version,'released',r.released,'ai_mode',r.ai_mode,'speech_provider',r.speech_provider,
         'auto_stage',r.auto_stage,'auto_clip',r.auto_clip,'auto_error',r.auto_error,
         'automatic',r.auto_plan IS NOT NULL AND r.ai_status<>'cancelled',
         'ai_status',CASE WHEN r.teacher_id=$3 THEN CASE WHEN r.auto_until>now() THEN 'working' WHEN r.ai_status='working'
             AND r.draft_started_at<now()-interval '4 minutes' THEN 'failed' ELSE r.ai_status END END,
         'version',CASE WHEN r.teacher_id=$3 THEN r.version END,
         'generation',CASE WHEN r.teacher_id=$3 THEN r.draft_generation END,
         'cancelled',r.ai_status='cancelled',
         'preview_item',CASE WHEN r.teacher_id=$3 THEN (SELECT item FROM inbox_previews
             WHERE review_id=r.file_id AND state<>'working' AND occurred>=now()-interval '30 days') END,
         'can_retry',r.teacher_id=$3 AND r.speech_provider IS NOT DISTINCT FROM $6 AND r.ai_tries<3 AND (r.allow_transcription OR r.ai_mode='private'),
         'generated',CASE WHEN r.teacher_id=$3 THEN r.draft_transcript END)
         FROM speaking_reviews r LEFT JOIN app_users u ON u.id=r.student_id
         LEFT JOIN enrollments e ON e.course_id=r.course_id AND e.student_id=r.student_id
         WHERE r.course_id IS NOT DISTINCT FROM $1 AND r.file_id=$2 AND (r.course_id IS NULL OR (e.status='active' AND u.is_active))
         AND (r.teacher_id=$3 OR (r.student_id=$3
            AND (r.permission_requested OR r.released IS NOT NULL)))",
    )
    .bind(course)
    .bind(id)
    .bind(user.id)
    .bind(state.pronunciation.is_some())
    .bind(state.speech_provider()==Some("Groq"))
    .bind(state.speech_provider())
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(data))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Consent {
    version: i64,
    allow: bool,
    #[serde(default)]
    feedback: bool,
    speech_provider: Option<String>,
}

pub(super) async fn consent(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Consent>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "student")?;
    let mut tx = access(&state.database, &user, Some(course), true, false).await?;
    // Invalidate in-flight generation even if permission is later restored.
    let (generation, working): (i64, bool) = sqlx::query_as(
        "UPDATE speaking_reviews SET allow_transcription=$4,consent_version=consent_version+1,
         whisper_words=CASE WHEN $4 THEN whisper_words END,
         draft_generation=draft_generation+1,
         ai_authorized_at=CASE WHEN $4 AND ai_mode='request' THEN now() ELSE ai_authorized_at END,
         ai_status=CASE WHEN ai_status='waiting' AND $4 THEN 'working'
                    WHEN ai_status='working' THEN 'failed' ELSE ai_status END,
         ai_tries=ai_tries+CASE WHEN ai_status='waiting' AND $4 THEN 1 ELSE 0 END,
         draft_started_at=CASE WHEN ai_status='waiting' AND $4 THEN now() END
         WHERE course_id=$1 AND file_id=$2 AND student_id=$3 AND permission_requested
         AND consent_version=$5 AND released IS NULL AND ai_status<>'cancelled'
         AND allow_transcription<>$4 AND (NOT $4 OR ((ai_mode='request')=$6 AND speech_provider=$7 AND speech_provider=$8))
         RETURNING draft_generation,ai_status='working'",
    )
    .bind(course)
    .bind(id)
    .bind(user.id)
    .bind(input.allow)
    .bind(input.version)
    .bind(input.feedback)
    .bind(input.speech_provider.as_deref().unwrap_or("OpenAI"))
    .bind(state.speech_provider())
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    tx.commit().await.map_err(database_error)?;
    if working {
        preview::Job {
            course: Some(course),
            id,
            generation,
        }
        .start(state, user);
    }
    Ok(Json(id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PreviewAction {
    retry: bool,
    generation: i64,
}

pub(super) async fn preview_action(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
    Json(action): Json<PreviewAction>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let enrollment = lock_owner(&mut tx, course, id, user.id).await?;
    if action.retry && state.transcriber.is_none() {
        tracing::warn!(code = "not_configured", "speaking preview unavailable");
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let generation = sqlx::query_scalar(
        "UPDATE speaking_reviews SET draft_generation=draft_generation+1,
         draft_started_at=CASE WHEN $3 THEN now() END,
         preview_enrollment=CASE WHEN $3 AND ai_mode='private' THEN $6::bigint END,
         preview_finished_at=NULL,preview_announced=false,
         ai_status=CASE WHEN $3 THEN 'working' ELSE 'cancelled' END,
         ai_tries=ai_tries+CASE WHEN $3 THEN 1 ELSE 0 END
         WHERE course_id IS NOT DISTINCT FROM $1 AND file_id=$2 AND released IS NULL AND content IS NULL
           AND draft_generation=$4 AND ai_status IN ('waiting','working','failed')
           AND (NOT $3 OR ((ai_status='failed' OR draft_started_at<now()-interval '4 minutes')
                AND speech_provider=$5 AND ai_tries<3 AND (ai_mode='private' OR allow_transcription)))
         RETURNING draft_generation",
    )
    .bind(course)
    .bind(id)
    .bind(action.retry)
    .bind(action.generation)
    .bind(state.speech_provider())
    .bind(enrollment)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    tx.commit().await.map_err(database_error)?;
    if action.retry {
        preview::Job {
            course,
            id,
            generation,
        }
        .start(state, user);
    }
    Ok(Json(id))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    transcript: String,
    note: String,
    seconds: Option<i32>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_words: Option<part_one::Words>,
    answers: Vec<Answer>,
    feedback: String,
    #[serde(default)]
    criteria: [String; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refinement: Option<Refinement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    overall: Option<ielts_feedback::refinement::Overall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<Style>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transcripts: Option<Tracking>,
    #[serde(default)]
    marking: Marking,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Save {
    version: i64,
    content: Review,
}

#[derive(FromRow)]
struct Stored {
    folder_version: i64,
    count: i32,
    ai_status: String,
    speech_provider: String,
    version: i64,
    saved_at: i64,
    content: Option<DbJson<Review>>,
    release_request: Option<Value>,
}

// Keep enrollment and ownership stable for the whole edit or pronunciation check.
// Standalone reviews have no enrollment to invalidate, so use a stable revision of zero.
pub(super) async fn lock_owner(
    tx: &mut sqlx::PgConnection,
    course: Option<i64>,
    id: i64,
    teacher: i64,
) -> Result<i64, StatusCode> {
    let version = if let Some(course) = course {
        sqlx::query_scalar(
            "SELECT e.version FROM speaking_reviews r JOIN enrollments e USING(course_id,student_id)
             JOIN app_users u ON u.id=r.student_id
             WHERE r.course_id=$1 AND r.file_id=$2 AND r.teacher_id=$3 AND e.status='active' AND u.is_active
             FOR SHARE OF e,u FOR UPDATE OF r",
        ).bind(course).bind(id).bind(teacher).fetch_optional(tx).await
    } else {
        sqlx::query_scalar(
            "SELECT 0::bigint FROM speaking_reviews WHERE file_id=$1 AND private_owner=$2 FOR UPDATE",
        ).bind(id).bind(teacher).fetch_optional(tx).await
    };
    version
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)
}

async fn locked(
    tx: &mut sqlx::PgConnection,
    course: Option<i64>,
    id: i64,
    teacher: i64,
) -> Result<Stored, StatusCode> {
    lock_owner(tx, course, id, teacher).await?;
    sqlx::query_as(
        "SELECT jsonb_array_length(questions) AS count,version,folder_version,ai_status,speech_provider,
        extract(epoch FROM saved_at)::bigint AS saved_at,content,release_request
        FROM speaking_reviews WHERE file_id=$1",
    )
    .bind(id)
    .fetch_one(tx)
    .await
    .map_err(database_error)
}

#[derive(Deserialize)]
pub(super) struct DeleteReview {
    folder_version: Option<i64>,
    version: i64,
    returned: bool,
}

pub(super) async fn remove(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
    Query(input): Query<DeleteReview>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, true).await?;
    let row = locked(&mut tx, course, id, user.id).await?;
    // Returning feedback changes student access without bumping the draft version.
    // Older Tools clients lack placement information and must refresh before deleting.
    if (course.is_none() && input.folder_version != Some(row.folder_version))
        || input.version != row.version
        || input.returned != row.release_request.is_some()
    {
        return Err(StatusCode::CONFLICT);
    }
    remove_recordings(&mut tx, &[id]).await?;
    tx.commit().await.map_err(database_error)?;
    state.materials.reschedule_cleanup();
    Ok(Json(id))
}

// The caller has locked and authorized every review in this batch.
async fn remove_recordings(db: &mut sqlx::PgConnection, ids: &[i64]) -> Result<(), StatusCode> {
    sqlx::query("DELETE FROM speaking_reviews WHERE file_id=ANY($1)")
        .bind(ids)
        .execute(&mut *db)
        .await
        .map_err(database_error)?;
    // Revoke downloads now and give already authorized reads time to finish.
    sqlx::query(
        "WITH removed AS (
            DELETE FROM assignment_files WHERE id=ANY($1) RETURNING object_key,course_id,size_bytes,private_owner
         )
         INSERT INTO material_cleanup (object_key,course_id,size_bytes,uploader_id,delete_after)
         SELECT object_key,course_id,size_bytes,private_owner,NOW()+INTERVAL '5 minutes' FROM removed",
    )
    .bind(ids)
    .execute(&mut *db)
    .await
    .map_err(database_error)?;
    Ok(())
}

pub(super) async fn read(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
) -> Result<Json<Value>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let row = locked(&mut tx, course, id, user.id).await?;
    if row.release_request.is_some() {
        return Err(StatusCode::CONFLICT);
    }
    Ok(Json(match row.content {
        None => Value::Null,
        Some(DbJson(mut c)) => {
            // The initial generated preview is version one. Older edited
            // drafts have no reliable per-field history, so offer suggestions only.
            if row.version == 1
                && row.ai_status == "ready"
                && row.speech_provider == "Groq"
                && c.refinement.is_none()
            {
                c.refinement = Some(Refinement::from_preview(&c.criteria));
            }
            if row.ai_status == "ready" && row.speech_provider == "Groq" && c.overall.is_none() {
                c.overall = Some(ielts_feedback::refinement::Overall::new(&c.criteria));
            }
            if row.ai_status == "ready" && row.speech_provider == "Groq" {
                c.ensure_tracking(row.version);
                c.style.get_or_insert_with(Style::default);
            }
            json!({"version":row.version,"saved_at":row.saved_at,"content":c})
        }
    }))
}

pub(super) async fn save(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
    Json(input): Json<Save>,
) -> Result<Json<Value>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let row = locked(&mut tx, course, id, user.id).await?;
    if row.release_request.is_some() {
        return Err(StatusCode::CONFLICT);
    }
    let mut c = input.content;
    if let Some(words) = &c.auto_words {
        part_one::validate_words(&mut tx, id, words).await?;
    }
    let omitted_transcripts = c.transcripts.is_none();
    if row.ai_status == "ready" && row.speech_provider == "Groq" {
        let Some(mut prior) = row.content.as_ref().map(|old| old.tracking(row.version)) else {
            return Err(StatusCode::CONFLICT);
        };
        if let Some(next) = &c.transcripts {
            if !next.same_original(&prior) {
                return Err(StatusCode::UNPROCESSABLE_ENTITY);
            }
        } else {
            // Older clients cannot invalidate per-field Undo.
            for i in 0..row.count as usize {
                prior.forget(Target::Answer(i));
            }
            for target in Target::CRITERIA {
                prior.forget(target);
            }
            c.transcripts = Some(prior);
        }
    } else if !omitted_transcripts {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let omitted_style = c.style.is_none();
    let stored_style = row.content.as_ref().and_then(|old| old.style.as_ref());
    if omitted_style {
        // Old clients cannot tell whether a later edit invalidates style Undo.
        c.style = stored_style.map(|old| Style {
            simple: old.simple,
            previous: None,
        });
    } else if row.ai_status != "ready" || row.speech_provider != "Groq" {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let style_changed =
        stored_style.is_some_and(|s| s.simple) != c.style.as_ref().is_some_and(|s| s.simple);
    if style_changed && c.auto_words.is_some() {
        return Err(StatusCode::CONFLICT);
    }
    // Preserve legacy overall tracking except when the teacher rewrites the goal.
    let omitted_overall = c.overall.is_none();
    if omitted_overall
        && let Some(DbJson(saved)) = row.content
        && saved.feedback == c.feedback
    {
        c.overall = saved.overall;
    }
    if !matches!(row.ai_status.as_str(), "none" | "cancelled" | "ready") {
        return Err(StatusCode::CONFLICT);
    }
    if !c.valid_for(row.count as usize)
        || !c.marking.valid_for(id, false, true, &[])
        || !c.marking.annotations.is_empty()
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Echo the shape understood by the caller so an old autosaver's
    // comparison of its local and acknowledged snapshots can settle.
    let saved: Value = sqlx::query_scalar(
        "UPDATE speaking_reviews SET
        auto_suggestion=CASE WHEN content=$3 THEN auto_suggestion END,
        version=version+CASE WHEN content=$3 THEN 0 ELSE 1 END,
        saved_at=CASE WHEN content=$3 THEN saved_at ELSE now() END,content=$3
        WHERE file_id=$1 AND (version=$2 OR content=$3) AND (auto_until IS NULL OR auto_until<=now())
        RETURNING jsonb_build_object('version',version,'saved_at',extract(epoch FROM saved_at)::bigint,
        'content',content - array_remove(ARRAY[CASE WHEN $4 THEN 'overall' END,CASE WHEN $5 THEN 'style' END,CASE WHEN $6 THEN 'transcripts' END],NULL))",
    )
    .bind(id)
    .bind(input.version)
    .bind(DbJson(c))
    .bind(omitted_overall)
    .bind(omitted_style)
    .bind(omitted_transcripts)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::PRECONDITION_FAILED)?;
    if style_changed {
        // Retain Azure evidence and exclusions. Retire only old-language coaching
        // and invalidate any outstanding writer's revision and generation claim.
        sqlx::query(
            "UPDATE pronunciation_results SET suggestion=NULL,fluency_suggestion=NULL,
            generating_until=NULL,feedback_rejections='{}',revision=revision+1 WHERE file_id=$1",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        sqlx::query("UPDATE pronunciation_jobs SET feedback_issue=NULL WHERE file_id=$1 AND feedback_issue IS NOT NULL")
            .bind(id).execute(&mut *tx).await.map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(saved))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Release {
    version: i64,
    share_transcript: bool,
    approved: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    reviewed_ai: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

pub(super) async fn release(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Release>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, Some(course), true, false).await?;
    let row = locked(&mut tx, Some(course), id, user.id).await?;
    let request = json!(input);
    if let Some(previous) = row.release_request {
        return if previous == request {
            Ok(Json(id))
        } else {
            Err(StatusCode::CONFLICT)
        };
    }
    if input.version != row.version {
        return Err(StatusCode::CONFLICT);
    }
    let DbJson(mut c) = row.content.ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    let assisted = row.ai_status == "ready";
    if (assisted && !input.reviewed_ai)
        || c.feedback.trim().is_empty()
        || (input.share_transcript && c.answers.iter().all(|a| a.transcript.trim().is_empty()))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let report = feedback::release(c.marking, input.approved)?;
    if !input.share_transcript {
        for a in &mut c.answers {
            a.transcript.clear();
        }
    }
    let released = json!({"answers":c.answers,"feedback":c.feedback,"criteria":c.criteria,"assisted":assisted,"report":report});
    sqlx::query("DELETE FROM pronunciation_jobs WHERE file_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    sqlx::query("DELETE FROM pronunciation_results WHERE file_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    sqlx::query(
        "UPDATE speaking_reviews SET released=$2,release_request=$3,content=NULL,
        az_enrollment=NULL,az_start_ms=NULL,az_end_ms=NULL,
        draft_transcript=NULL,whisper_words=NULL,draft_started_at=NULL,draft_generation=draft_generation+1 WHERE file_id=$1",
    )
    .bind(id)
    .bind(released)
    .bind(request)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

impl Review {
    fn tracking(&self, version: i64) -> Tracking {
        self.transcripts.clone().unwrap_or_else(|| {
            Tracking::new(
                self.answers.iter().map(|a| a.transcript.as_str()),
                version == 1,
            )
        })
    }

    fn ensure_tracking(&mut self, version: i64) {
        if self.transcripts.is_none() {
            self.transcripts = Some(self.tracking(version));
        }
    }

    fn valid_for(&self, count: usize) -> bool {
        self.answers.len() == count
            && self.transcripts.as_ref().is_none_or(|t| t.valid(count))
            && self.style.as_ref().is_none_or(|s| s.valid(count))
            && valid(&self.feedback, 5000)
            && self.criteria.iter().all(|s| valid(s, 2000))
            && self.refinement.as_ref().is_none_or(Refinement::valid)
            && self
                .overall
                .as_ref()
                .is_none_or(ielts_feedback::refinement::Overall::valid)
            && self.answers.iter().all(|a| {
                valid(&a.transcript, 50000)
                    && valid(&a.note, 2000)
                    && a.seconds.is_none_or(|s| (0..=86400).contains(&s))
            })
            && self
                .answers
                .iter()
                .map(|a| a.transcript.chars().count())
                .sum::<usize>()
                <= 50000
    }
}
