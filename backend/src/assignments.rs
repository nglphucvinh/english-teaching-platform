use super::*;
use accounts::database_error;
use courses::{Tx, access};
use drafts::{Kind, Target};
use ielts_feedback::{Marking, Released};
use sqlx::{PgConnection, types::Json as DbJson};

#[path = "assignment_files.rs"]
pub(super) mod files;

fn text_field(text: &str, max: usize) -> Result<&str, StatusCode> {
    if text.contains('\0') || text.trim().is_empty() || text.chars().count() > max {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(text.trim())
}

#[derive(Serialize, FromRow)]
pub(super) struct Assignment {
    id: i64,
    title: String,
    instructions: String,
    due_at: i64,
    recipient: Option<String>,
    resource: Option<serde_json::Value>,
    pending: i64,
    latest: Option<String>,
    speaking: bool,
    skill: String,
    transcription_enabled: bool,
    speech_provider: Option<String>,
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Vec<Assignment>>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let teacher = user.role == "teacher";
    let items = sqlx::query_as(
        "SELECT a.id,a.title,a.instructions,a.speaking,a.skill,$4::text IS NOT NULL AS transcription_enabled,$4::text AS speech_provider,extract(epoch FROM a.due_at)::bigint AS due_at,
            CASE WHEN $2 THEN u.display_name || ' · ' || u.email END AS recipient,
            CASE WHEN f.id IS NOT NULL THEN jsonb_build_object('id',f.id,'filename',f.filename,
              'size_bytes',f.size_bytes) END AS resource,
            (SELECT count(*) FROM assignment_attempts t WHERE $2 AND t.assignment_id=a.id
              AND t.reviewed_at IS NULL) AS pending,
            (SELECT CASE WHEN t.revision_requested THEN 'Correction requested'
                WHEN t.reviewed_at IS NOT NULL THEN 'Reviewed'
                WHEN t.submitted_at>a.due_at THEN 'Submitted late' ELSE 'Submitted' END
             FROM assignment_attempts t WHERE NOT $2 AND t.assignment_id=a.id AND t.student_id=$3
             ORDER BY t.attempt DESC LIMIT 1) AS latest
         FROM assignments a LEFT JOIN app_users u ON a.student_id=u.id
         LEFT JOIN assignment_files f ON f.id=a.resource_id
         WHERE a.course_id=$1 AND ($2 OR a.student_id IS NULL OR a.student_id=$3)
         ORDER BY a.due_at,a.id",
    )
    .bind(course)
    .bind(teacher)
    .bind(user.id)
    .bind(state.speech_provider())
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(items))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Task {
    title: String,
    instructions: String,
    student_id: Option<i64>,
    due_at: i64,
    resource_id: Option<i64>,
    #[serde(default)]
    speaking: bool,
    skill: Option<String>,
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    headers: HeaderMap,
    Json(task): Json<Task>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "teacher")?;
    let key = creation_key(&headers)?;
    let title = text_field(&task.title, 200)?;
    let skill = task.skill.as_deref().unwrap_or("homework");
    if !matches!(
        skill,
        "reading"
            | "listening"
            | "writing"
            | "grammar"
            | "vocabulary"
            | "participation"
            | "homework"
    ) || (task.speaking && skill != "homework")
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let instructions = text_field(&task.instructions, 20000)?;
    if !(1..=253402300799).contains(&task.due_at) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = access(&state.database, &user, course, true, true).await?;
    let prior: Option<(i64, bool)> = sqlx::query_as(
        "SELECT id,title=$3 AND instructions=$4 AND student_id IS NOT DISTINCT FROM $5
         AND due_at=to_timestamp($6) AND resource_id IS NOT DISTINCT FROM $7 AND speaking=$8 AND skill=$9 FROM assignments
         WHERE course_id=$1 AND creation_key=$2",
    )
    .bind(course)
    .bind(key)
    .bind(title)
    .bind(instructions)
    .bind(task.student_id)
    .bind(task.due_at as f64)
    .bind(task.resource_id)
    .bind(task.speaking)
    .bind(skill)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    if let Some((id, same)) = prior {
        return if same {
            Ok((StatusCode::CREATED, Json(id)))
        } else {
            Err(StatusCode::CONFLICT)
        };
    }
    if let Some(student) = task.student_id {
        sqlx::query(
            "SELECT 1 FROM enrollments e JOIN app_users u ON u.id=e.student_id
            WHERE e.course_id=$1 AND e.student_id=$2 AND e.status='active' AND u.is_active
            AND u.role='student' FOR SHARE OF u,e",
        )
        .bind(course)
        .bind(student)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    }
    files::link(&mut tx, user.id, Some(course), None, task.resource_id).await?;
    let id=sqlx::query_scalar(
        "INSERT INTO assignments(course_id,student_id,title,instructions,due_at,resource_id,creation_key,teacher_id,speaking,skill)
         SELECT $1,$2,$3,$4,to_timestamp($5),$6,$7,$8,$9,$10 WHERE to_timestamp($5)>clock_timestamp() RETURNING id"
    ).bind(course).bind(task.student_id).bind(title).bind(instructions)
    .bind(task.due_at as f64).bind(task.resource_id).bind(key).bind(user.id).bind(task.speaking).bind(skill)
    .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    tx.commit().await.map_err(database_error)?;
    if task.resource_id.is_some() {
        state.materials.reschedule_cleanup();
    }
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Serialize, FromRow)]
pub(super) struct Attempt {
    id: i64,
    attempt: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    student_id: Option<i64>,
    student: Option<String>,
    answer: String,
    file: Option<serde_json::Value>,
    submitted_at: i64,
    late: bool,
    feedback: Option<String>,
    score: Option<i32>,
    revision_requested: bool,
    reviewed_at: Option<i64>,
    ielts_feedback: Option<DbJson<Released>>,
    allow_transcription: bool,
    speech_provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    draft_transcript: Option<String>,
    transcript: Option<String>,
}

async fn visible(
    conn: &mut PgConnection,
    course: i64,
    assignment: i64,
    student: Option<i64>,
) -> Result<bool, StatusCode> {
    sqlx::query_scalar(
        "SELECT speaking FROM assignments WHERE course_id=$1 AND id=$2
        AND ($3::bigint IS NULL OR student_id IS NULL OR student_id=$3)",
    )
    .bind(course)
    .bind(assignment)
    .bind(student)
    .fetch_optional(conn)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn attempts(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, assignment)): Path<(i64, i64)>,
) -> Result<Json<Vec<Attempt>>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let student = (user.role == "student").then_some(user.id);
    visible(&mut tx, course, assignment, student).await?;
    let attempts=sqlx::query_as(
        "SELECT t.id,t.attempt,CASE WHEN $2::bigint IS NULL THEN t.student_id END AS student_id,
            CASE WHEN $2 IS NULL THEN u.display_name || ' · ' || u.email END AS student,
            t.answer,extract(epoch FROM t.submitted_at)::bigint AS submitted_at,t.submitted_at>a.due_at AS late,
            CASE WHEN f.id IS NOT NULL THEN jsonb_build_object('id',f.id,'filename',f.filename,
              'size_bytes',f.size_bytes) END AS file,
            t.allow_transcription,t.speech_provider,t.transcript,
            CASE WHEN $2 IS NULL THEN t.draft_transcript END AS draft_transcript,
            t.feedback,t.score,t.revision_requested,t.ielts_feedback,extract(epoch FROM t.reviewed_at)::bigint AS reviewed_at
         FROM assignment_attempts t JOIN assignments a ON a.id=t.assignment_id
         JOIN app_users u ON u.id=t.student_id LEFT JOIN assignment_files f ON f.id=t.file_id
         WHERE t.assignment_id=$1 AND ($2 IS NULL OR t.student_id=$2)
         ORDER BY t.reviewed_at IS NULL DESC,t.submitted_at DESC,t.id DESC"
    ).bind(assignment).bind(student).fetch_all(&mut *tx).await.map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(attempts))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Submission {
    #[serde(default)]
    draft_version: i64,
    attempt: i32,
    #[serde(default)]
    answer: String,
    file_id: Option<i64>,
    #[serde(default)]
    allow_transcription: bool,
    speech_provider: Option<String>,
}

pub(super) async fn submit(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, assignment)): Path<(i64, i64)>,
    Json(input): Json<Submission>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "student")?;
    let answer = if input.file_id.is_some() && input.answer.trim().is_empty() {
        ""
    } else {
        text_field(&input.answer, 20000)?
    };
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let (audience, speaking): (i64, bool) = sqlx::query_as(
        "SELECT audience,speaking FROM assignments WHERE id=$1 AND course_id=$2
         AND (student_id IS NULL OR student_id=$3) FOR KEY SHARE",
    )
    .bind(assignment)
    .bind(course)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if (speaking && input.file_id.is_none()) || (!speaking && input.allow_transcription) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let provider = if input.allow_transcription {
        input.speech_provider.as_deref().unwrap_or("OpenAI")
    } else {
        "OpenAI"
    };
    // A first attempt has no row to lock. Contend only with retries from
    // this student, leaving the rest of the class free to submit.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(format!("attempt:{assignment}:{}", user.id))
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    let latest: Option<(i64, i32, bool, bool)> = sqlx::query_as(
        "SELECT id,attempt,revision_requested,answer=$3 AND file_id IS NOT DISTINCT FROM $4 AND allow_transcription=$5 AND speech_provider=$6
         FROM assignment_attempts WHERE assignment_id=$1 AND student_id=$2
         ORDER BY attempt DESC LIMIT 1 FOR UPDATE",
    )
    .bind(assignment)
    .bind(user.id)
    .bind(answer)
    .bind(input.file_id)
    .bind(input.allow_transcription)
    .bind(provider)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    match latest {
        Some((id, n, _, true)) if input.attempt == n => return Ok((StatusCode::CREATED, Json(id))),
        Some((_, n, true, _)) if n.checked_add(1) == Some(input.attempt) => (),
        None if input.attempt == 1 => (),
        _ => return Err(StatusCode::CONFLICT),
    }
    if input.allow_transcription && state.speech_provider().unwrap_or("OpenAI") != provider {
        return Err(StatusCode::CONFLICT);
    }
    let target = Target::new(course, Kind::Homework, assignment, i64::from(input.attempt));
    target.lock(&mut tx, user.id).await?;
    target.finish(&mut tx, user.id, input.draft_version).await?;
    files::link(
        &mut tx,
        user.id,
        Some(course),
        Some(assignment),
        input.file_id,
    )
    .await?;
    let id = sqlx::query_scalar(
        "INSERT INTO assignment_attempts(assignment_id,student_id,attempt,answer,file_id,course_id,audience,allow_transcription,speech_provider)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING id",
    )
    .bind(assignment)
    .bind(user.id)
    .bind(input.attempt)
    .bind(answer)
    .bind(input.file_id)
    .bind(course)
    .bind(audience)
    .bind(input.allow_transcription)
    .bind(provider)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    if input.file_id.is_some() {
        state.materials.reschedule_cleanup();
    }
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    #[serde(default)]
    marking: Marking,
    #[serde(default)]
    approve_estimates: bool,
    #[serde(default)]
    draft_version: i64,
    transcript: Option<String>,
    feedback: String,
    score: Option<i32>,
    revision_requested: bool,
}

async fn validate_marking(
    db: &mut PgConnection,
    assignment: i64,
    attempt: i64,
    marking: &Marking,
) -> Result<(), StatusCode> {
    if marking == &Marking::default() {
        return Ok(());
    }
    let (speaking, skill, answer): (bool, String, String) = sqlx::query_as(
        "SELECT a.speaking,a.skill,t.answer FROM assignments a
         JOIN assignment_attempts t ON t.assignment_id=a.id WHERE a.id=$1 AND t.id=$2",
    )
    .bind(assignment)
    .bind(attempt)
    .fetch_optional(db)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    // Untagged homework includes essays created before skill tagging.
    let writing = !speaking && matches!(skill.as_str(), "writing" | "homework");
    if !marking.valid_for(
        attempt,
        writing,
        speaking,
        &[writing.then_some(answer.as_str())],
    ) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(())
}

pub(super) async fn review(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, assignment, attempt)): Path<(i64, i64, i64)>,
    Json(input): Json<Review>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    let feedback = text_field(&input.feedback, 4000)?;
    if input.score.is_some_and(|s| !(0..=100).contains(&s)) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let speaking = visible(&mut tx, course, assignment, None).await?;
    let transcript = input
        .transcript
        .as_deref()
        .map(|v| text_field(v, 50000))
        .transpose()?;
    if !speaking && transcript.is_some() {
        return Err(StatusCode::BAD_REQUEST);
    }
    validate_marking(&mut tx, assignment, attempt, &input.marking).await?;
    let released = feedback::release(input.marking, input.approve_estimates)?;
    let target = Target::new(course, Kind::Review, assignment, attempt);
    target.lock(&mut tx, user.id).await?;
    target.finish(&mut tx, user.id, input.draft_version).await?;
    let saved = sqlx::query(
        "UPDATE assignment_attempts SET feedback=$3,score=$4,
        revision_requested=$5,reviewed_at=clock_timestamp(),transcript=$6,
        draft_transcript=NULL,draft_started_at=NULL,ielts_feedback=$7
        WHERE assignment_id=$1 AND id=$2 AND reviewed_at IS NULL",
    )
    .bind(assignment)
    .bind(attempt)
    .bind(feedback)
    .bind(input.score)
    .bind(input.revision_requested)
    .bind(transcript)
    .bind(released)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if saved.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(attempt))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HomeworkDraft {
    answer: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewDraft {
    #[serde(default)]
    marking: Marking,
    feedback: String,
    score: String,
    #[serde(rename = "revision_requested")]
    _revision_requested: bool,
    transcript: String,
}

pub(super) async fn check_draft(
    db: &mut PgConnection,
    course: i64,
    assignment: i64,
    part: i64,
    user: &AuthenticatedUser,
    content: Option<&serde_json::Value>,
) -> Result<(), StatusCode> {
    let student = (user.role == "student").then_some(user.id);
    let speaking = visible(db, course, assignment, student).await?;
    if let Some(student) = student {
        let latest: Option<(i32, bool)> = sqlx::query_as(
            "SELECT attempt,revision_requested FROM assignment_attempts
            WHERE assignment_id=$1 AND student_id=$2 ORDER BY attempt DESC LIMIT 1",
        )
        .bind(assignment)
        .bind(student)
        .fetch_optional(&mut *db)
        .await
        .map_err(database_error)?;
        let expected = match latest {
            None => 1,
            Some((n, true)) => i64::from(n) + 1,
            _ => return Err(StatusCode::CONFLICT),
        };
        if part != expected {
            return Err(StatusCode::CONFLICT);
        }
        if let Some(data) = content {
            let draft = HomeworkDraft::deserialize(data).map_err(|_| StatusCode::BAD_REQUEST)?;
            if draft.answer.contains('\0') || draft.answer.chars().count() > 20000 {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
    } else {
        let open: bool = sqlx::query_scalar(
            "SELECT reviewed_at IS NULL FROM assignment_attempts
            WHERE assignment_id=$1 AND id=$2",
        )
        .bind(assignment)
        .bind(part)
        .fetch_optional(&mut *db)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
        if !open {
            return Err(StatusCode::CONFLICT);
        }
        if let Some(data) = content {
            let draft = ReviewDraft::deserialize(data).map_err(|_| StatusCode::BAD_REQUEST)?;
            validate_marking(db, assignment, part, &draft.marking).await?;
            if [&draft.feedback, &draft.score, &draft.transcript]
                .iter()
                .any(|text| text.contains('\0'))
                || draft.feedback.chars().count() > 4000
                || draft.score.len() > 32
                || draft.transcript.chars().count() > 50000
                || (!speaking && !draft.transcript.is_empty())
            {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
    }
    Ok(())
}
