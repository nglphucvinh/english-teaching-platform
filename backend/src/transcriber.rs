//! Private teacher uploads. A learner sees a permission request or a finished review.
use super::*;
use accounts::database_error;
use courses::access;
use ielts_feedback::Marking;
use serde_json::{Value, json};
use sqlx::types::Json as DbJson;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct New {
    file_id: i64,
    student_id: i64,
    title: String,
    part: String,
    questions: Vec<String>,
    permission_requested: bool,
    storage_confirmed: bool,
}

fn valid(text: &str, limit: usize) -> bool {
    !text.contains('\0') && text.chars().count() <= limit
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    Json(new): Json<New>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "teacher")?;
    if !new.storage_confirmed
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
    let mut tx = access(&state.database, &user, course, true, true).await?;
    sqlx::query(
        "SELECT 1 FROM enrollments e JOIN app_users u ON u.id=e.student_id
        WHERE e.course_id=$1 AND e.student_id=$2 AND e.status='active' AND u.is_active
        FOR SHARE OF e,u",
    )
    .bind(course)
    .bind(new.student_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    // The staged file is the retry key. Never reassign it to another learner.
    let prior: Option<bool> = sqlx::query_scalar(
        "SELECT student_id=$3 AND title=$4 AND part=$5 AND questions=$6 AND permission_requested=$7
         FROM speaking_reviews WHERE file_id=$1 AND course_id=$2",
    )
    .bind(new.file_id)
    .bind(course)
    .bind(new.student_id)
    .bind(&new.title)
    .bind(&new.part)
    .bind(DbJson(&new.questions))
    .bind(new.permission_requested)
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
    if new.permission_requested && state.transcriber.is_none() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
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
        title,part,questions,permission_requested)
        VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(new.file_id)
    .bind(course)
    .bind(user.id)
    .bind(new.student_id)
    .bind(new.title)
    .bind(new.part)
    .bind(DbJson(new.questions))
    .bind(new.permission_requested)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(new.file_id)))
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Value>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let items: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('id',r.file_id,'student',u.display_name,'title',r.title,
         'part',r.part,'requested',r.permission_requested,'allowed',r.allow_transcription,
         'returned',r.released IS NOT NULL)
         FROM speaking_reviews r JOIN app_users u ON u.id=r.student_id
         JOIN enrollments e USING(course_id,student_id)
         WHERE r.course_id=$1 AND e.status='active' AND u.is_active
           AND (r.teacher_id=$2 OR (r.student_id=$2
            AND (r.permission_requested OR r.released IS NOT NULL)))
         ORDER BY r.file_id DESC",
    )
    .bind(course)
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    Ok(Json(
        json!({"items":items,"enabled":state.transcriber.is_some()}),
    ))
}

pub(super) async fn detail(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
) -> Result<Json<Value>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let data: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object('id',r.file_id,'student',u.display_name,'title',r.title,
         'part',r.part,'questions',r.questions,'requested',r.permission_requested,'allowed',r.allow_transcription,
         'consent_version',r.consent_version,'released',r.released,
         'generated',CASE WHEN r.teacher_id=$3 THEN r.draft_transcript END)
         FROM speaking_reviews r JOIN app_users u ON u.id=r.student_id
         JOIN enrollments e USING(course_id,student_id)
         WHERE r.course_id=$1 AND r.file_id=$2 AND e.status='active' AND u.is_active
         AND (r.teacher_id=$3 OR (r.student_id=$3
            AND (r.permission_requested OR r.released IS NOT NULL)))",
    )
    .bind(course)
    .bind(id)
    .bind(user.id)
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
}

pub(super) async fn consent(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Consent>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "student")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    // Invalidate in-flight generation even if permission is later restored.
    let row = sqlx::query(
        "UPDATE speaking_reviews SET allow_transcription=$4,consent_version=consent_version+1,
        draft_generation=draft_generation+1,draft_started_at=NULL
        WHERE course_id=$1 AND file_id=$2 AND student_id=$3 AND permission_requested
        AND consent_version=$5 AND released IS NULL",
    )
    .bind(course)
    .bind(id)
    .bind(user.id)
    .bind(input.allow)
    .bind(input.version)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if row.rows_affected() != 1 {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(database_error)?;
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
    answers: Vec<Answer>,
    feedback: String,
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
    count: i32,
    version: i64,
    saved_at: i64,
    content: Option<DbJson<Review>>,
    release_request: Option<Value>,
}

async fn locked(tx: &mut sqlx::PgConnection, course: i64, id: i64) -> Result<Stored, StatusCode> {
    sqlx::query_as(
        "SELECT jsonb_array_length(r.questions) AS count,r.version,
        extract(epoch FROM r.saved_at)::bigint AS saved_at,r.content,r.release_request
        FROM speaking_reviews r JOIN enrollments e USING(course_id,student_id)
        JOIN app_users u ON u.id=r.student_id
        WHERE r.course_id=$1 AND r.file_id=$2 AND e.status='active' AND u.is_active
        FOR SHARE OF e,u FOR UPDATE OF r",
    )
    .bind(course)
    .bind(id)
    .fetch_optional(tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn read(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
) -> Result<Json<Value>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let row = locked(&mut tx, course, id).await?;
    if row.release_request.is_some() {
        return Err(StatusCode::CONFLICT);
    }
    Ok(Json(match row.content {
        None => Value::Null,
        Some(c) => json!({"version":row.version,"saved_at":row.saved_at,"content":c.0}),
    }))
}

pub(super) async fn save(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Save>,
) -> Result<Json<Value>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let row = locked(&mut tx, course, id).await?;
    if row.release_request.is_some() {
        return Err(StatusCode::CONFLICT);
    }
    let c = input.content;
    if c.answers.len() != row.count as usize
        || !valid(&c.feedback, 5000)
        || c.answers.iter().any(|a| {
            !valid(&a.transcript, 50000)
                || !valid(&a.note, 2000)
                || a.seconds.is_some_and(|s| !(0..=86400).contains(&s))
        })
        || c.answers
            .iter()
            .map(|a| a.transcript.chars().count())
            .sum::<usize>()
            > 50000
        || !c.marking.valid_for(id, false, true, &[])
        || !c.marking.annotations.is_empty()
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let saved: Value = sqlx::query_scalar(
        "UPDATE speaking_reviews SET
        version=version+CASE WHEN content=$3 THEN 0 ELSE 1 END,
        saved_at=CASE WHEN content=$3 THEN saved_at ELSE now() END,content=$3
        WHERE file_id=$1 AND (version=$2 OR content=$3)
        RETURNING jsonb_build_object('version',version,'saved_at',extract(epoch FROM saved_at)::bigint,
        'content',content)",
    )
    .bind(id)
    .bind(input.version)
    .bind(DbJson(c))
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::PRECONDITION_FAILED)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(saved))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Release {
    version: i64,
    share_transcript: bool,
    approved: bool,
}

pub(super) async fn release(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Release>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let row = locked(&mut tx, course, id).await?;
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
    if c.feedback.trim().is_empty()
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
    let released = json!({"answers":c.answers,"feedback":c.feedback,"report":report});
    sqlx::query(
        "UPDATE speaking_reviews SET released=$2,release_request=$3,content=NULL,
        draft_transcript=NULL,draft_started_at=NULL,draft_generation=draft_generation+1 WHERE file_id=$1",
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
