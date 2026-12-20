use super::*;
use accounts::{database_error, lock_session};
use sqlx::{PgConnection, Postgres, Transaction};

#[path = "assignment_files.rs"]
pub(super) mod files;

type Tx<'a> = Transaction<'a, Postgres>;

// Keep course state, session and enrollment stable through each operation.
// The exclusive course lock serializes quota reservations across both upload APIs.
async fn access<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    course: i64,
    write: bool,
    reserve: bool,
) -> Result<Tx<'a>, StatusCode> {
    let mut tx = courses::begin(pool).await?;
    lock_session(&mut tx, user).await?;
    let sql = match (user.role.as_str(), reserve) {
        ("teacher", false) => "SELECT status FROM courses WHERE id=$1 AND teacher_id=$2 FOR SHARE",
        ("teacher", true) => "SELECT status FROM courses WHERE id=$1 AND teacher_id=$2 FOR UPDATE",
        ("student", false) => {
            "SELECT c.status FROM courses c JOIN enrollments e ON e.course_id=c.id
          WHERE c.id=$1 AND e.student_id=$2 AND e.status='active' FOR SHARE OF c,e"
        }
        ("student", true) => {
            "SELECT c.status FROM courses c JOIN enrollments e ON e.course_id=c.id
          WHERE c.id=$1 AND e.student_id=$2 AND e.status='active' FOR UPDATE OF c FOR SHARE OF e"
        }
        _ => return Err(StatusCode::FORBIDDEN),
    };
    let status: String = sqlx::query_scalar(sql)
        .bind(course)
        .bind(user.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    if !matches!(status.as_str(), "active" | "completed") {
        return Err(StatusCode::NOT_FOUND);
    }
    if write && status != "active" {
        return Err(StatusCode::CONFLICT);
    }
    Ok(tx)
}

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
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Vec<Assignment>>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let teacher = user.role == "teacher";
    let items = sqlx::query_as(
        "SELECT a.id,a.title,a.instructions,extract(epoch FROM a.due_at)::bigint AS due_at,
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
    let instructions = text_field(&task.instructions, 20000)?;
    if !(1..=253402300799).contains(&task.due_at) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = access(&state.database, &user, course, true, true).await?;
    let prior: Option<(i64, bool)> = sqlx::query_as(
        "SELECT id,title=$3 AND instructions=$4 AND student_id IS NOT DISTINCT FROM $5
         AND due_at=to_timestamp($6) AND resource_id IS NOT DISTINCT FROM $7 FROM assignments
         WHERE course_id=$1 AND creation_key=$2",
    )
    .bind(course)
    .bind(key)
    .bind(title)
    .bind(instructions)
    .bind(task.student_id)
    .bind(task.due_at as f64)
    .bind(task.resource_id)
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
    files::link(&mut tx, user.id, course, None, task.resource_id).await?;
    let id=sqlx::query_scalar(
        "INSERT INTO assignments(course_id,student_id,title,instructions,due_at,resource_id,creation_key,teacher_id)
         SELECT $1,$2,$3,$4,to_timestamp($5),$6,$7,$8 WHERE to_timestamp($5)>clock_timestamp() RETURNING id"
    ).bind(course).bind(task.student_id).bind(title).bind(instructions)
    .bind(task.due_at as f64).bind(task.resource_id).bind(key).bind(user.id)
    .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Serialize, FromRow)]
pub(super) struct Attempt {
    id: i64,
    attempt: i32,
    student: Option<String>,
    answer: String,
    file: Option<serde_json::Value>,
    submitted_at: i64,
    late: bool,
    feedback: Option<String>,
    score: Option<i32>,
    revision_requested: bool,
    reviewed_at: Option<i64>,
}

async fn visible(
    conn: &mut PgConnection,
    course: i64,
    assignment: i64,
    student: Option<i64>,
) -> Result<(), StatusCode> {
    sqlx::query(
        "SELECT 1 FROM assignments WHERE course_id=$1 AND id=$2
        AND ($3::bigint IS NULL OR student_id IS NULL OR student_id=$3)",
    )
    .bind(course)
    .bind(assignment)
    .bind(student)
    .fetch_optional(conn)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    Ok(())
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
        "SELECT t.id,t.attempt,CASE WHEN $2::bigint IS NULL THEN u.display_name || ' · ' || u.email END AS student,
            t.answer,extract(epoch FROM t.submitted_at)::bigint AS submitted_at,t.submitted_at>a.due_at AS late,
            CASE WHEN f.id IS NOT NULL THEN jsonb_build_object('id',f.id,'filename',f.filename,
              'size_bytes',f.size_bytes) END AS file,
            t.feedback,t.score,t.revision_requested,extract(epoch FROM t.reviewed_at)::bigint AS reviewed_at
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
    attempt: i32,
    #[serde(default)]
    answer: String,
    file_id: Option<i64>,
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
    let audience: i64 = sqlx::query_scalar(
        "SELECT audience FROM assignments WHERE id=$1 AND course_id=$2
         AND (student_id IS NULL OR student_id=$3) FOR KEY SHARE",
    )
    .bind(assignment)
    .bind(course)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    // A first attempt has no row to lock. Contend only with retries from
    // this student, leaving the rest of the class free to submit.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(format!("attempt:{assignment}:{}", user.id))
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    let latest: Option<(i64, i32, bool, bool)> = sqlx::query_as(
        "SELECT id,attempt,revision_requested,answer=$3 AND file_id IS NOT DISTINCT FROM $4
         FROM assignment_attempts WHERE assignment_id=$1 AND student_id=$2
         ORDER BY attempt DESC LIMIT 1 FOR UPDATE",
    )
    .bind(assignment)
    .bind(user.id)
    .bind(answer)
    .bind(input.file_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    match latest {
        Some((id, n, _, true)) if input.attempt == n => return Ok((StatusCode::CREATED, Json(id))),
        Some((_, n, true, _)) if n.checked_add(1) == Some(input.attempt) => (),
        None if input.attempt == 1 => (),
        _ => return Err(StatusCode::CONFLICT),
    }
    files::link(&mut tx, user.id, course, Some(assignment), input.file_id).await?;
    let id = sqlx::query_scalar(
        "INSERT INTO assignment_attempts(assignment_id,student_id,attempt,answer,file_id,course_id,audience)
         VALUES($1,$2,$3,$4,$5,$6,$7) RETURNING id",
    )
    .bind(assignment)
    .bind(user.id)
    .bind(input.attempt)
    .bind(answer)
    .bind(input.file_id)
    .bind(course)
    .bind(audience)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    feedback: String,
    score: Option<i32>,
    revision_requested: bool,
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
    visible(&mut tx, course, assignment, None).await?;
    let saved = sqlx::query(
        "UPDATE assignment_attempts SET feedback=$3,score=$4,
        revision_requested=$5,reviewed_at=clock_timestamp()
        WHERE assignment_id=$1 AND id=$2 AND reviewed_at IS NULL",
    )
    .bind(assignment)
    .bind(attempt)
    .bind(feedback)
    .bind(input.score)
    .bind(input.revision_requested)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if saved.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(attempt))
}
