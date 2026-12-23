use super::*;
use accounts::{database_error, lock_session};
use axum::extract::Query;
use sqlx::{Postgres, Transaction};

#[derive(Serialize, FromRow)]
pub(super) struct CourseOption {
    id: i64,
    title: String,
    teacher_email: String,
    status: String,
}

pub(super) async fn admin_courses(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<Vec<CourseOption>>, StatusCode> {
    require_role(&user, "admin")?;
    let courses = sqlx::query_as(
        "SELECT c.id, c.title, t.email AS teacher_email, c.status
         FROM courses c JOIN app_users t ON t.id=c.teacher_id
         WHERE c.status <> 'archived' ORDER BY c.title, t.email, c.id",
    )
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(courses))
}

#[derive(Serialize, FromRow)]
struct Member {
    student_id: i64,
    status: String,
    display_name: String,
    email: String,
    eligible: bool,
    extra_minutes: i32,
    version: i64,
}

#[derive(Serialize)]
pub(super) struct Roster {
    status: String,
    students: Vec<Member>,
}

// Hold a shared lock across the roster operation so archiving can't race it.
// The unique enrollment key serializes writes to the same student and course.
async fn open_course<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    course: i64,
) -> Result<(Transaction<'a, Postgres>, String), StatusCode> {
    let owner = match user.role.as_str() {
        "teacher" => Some(user.id),
        "admin" => None,
        _ => return Err(StatusCode::FORBIDDEN),
    };
    let mut tx = courses::begin(pool).await?;
    lock_session(&mut tx, user).await?;
    let status: String = sqlx::query_scalar(
        "SELECT status FROM courses WHERE id=$1 AND ($2::bigint IS NULL OR teacher_id=$2)
         FOR SHARE",
    )
    .bind(course)
    .bind(owner)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if status == "archived" {
        return Err(StatusCode::CONFLICT);
    }
    Ok((tx, status))
}

async fn roster(
    mut tx: Transaction<'_, Postgres>,
    course: i64,
    status: String,
) -> Result<Json<Roster>, StatusCode> {
    // Keep inactive and re-assigned accounts removable.
    let students = sqlx::query_as(
        "SELECT e.student_id, e.status, u.display_name, u.email, e.version, e.extra_minutes,
                (u.is_active AND u.role='student') AS eligible
         FROM enrollments e JOIN app_users u ON u.id=e.student_id
         WHERE e.course_id=$1 AND e.status<>'cancelled' ORDER BY u.display_name, u.id",
    )
    .bind(course)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Roster { status, students }))
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Roster>, StatusCode> {
    let (tx, status) = open_course(&state.database, &user, course).await?;
    roster(tx, course, status).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Enroll {
    email: String,
}

pub(super) async fn enroll(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    Json(input): Json<Enroll>,
) -> Result<Json<Roster>, StatusCode> {
    let (mut tx, status) = open_course(&state.database, &user, course).await?;
    if !matches!(status.as_str(), "draft" | "active") {
        return Err(StatusCode::CONFLICT);
    }
    let email = input.email.trim().to_lowercase();
    if !valid_email(&email) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let student: i64 = sqlx::query_scalar(
        "SELECT id FROM app_users WHERE email=$1 AND role='student' AND is_active FOR SHARE",
    )
    .bind(email)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;

    let changed = sqlx::query(
        "WITH added AS (
            INSERT INTO enrollments (course_id, student_id) VALUES ($1, $2)
            ON CONFLICT (course_id, student_id) DO UPDATE
              SET status='active', extra_minutes=0, enrolled_at=NOW(), completed_at=NULL, version=enrollments.version+1
              WHERE enrollments.status='cancelled'
            RETURNING id, version
         )
         INSERT INTO enrollment_audit (enrollment_id, version, actor_id, action)
         SELECT id, version, $3, 'enroll' FROM added",
    )
    .bind(course)
    .bind(student)
    .bind(user.id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if changed.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    roster(tx, course, status).await
}

#[derive(Deserialize)]
pub(super) struct Removal {
    version: i64,
}

pub(super) async fn remove(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, student)): Path<(i64, i64)>,
    Query(removal): Query<Removal>,
) -> Result<Json<Roster>, StatusCode> {
    let (mut tx, status) = open_course(&state.database, &user, course).await?;
    let changed = sqlx::query(
        "WITH removed AS (
            UPDATE enrollments SET status='cancelled', version=version+1
            WHERE course_id=$1 AND student_id=$2 AND status<>'cancelled' AND version=$3
            RETURNING id, version
         )
         INSERT INTO enrollment_audit (enrollment_id, version, actor_id, action)
         SELECT id, version, $4, 'remove' FROM removed",
    )
    .bind(course)
    .bind(student)
    .bind(removal.version)
    .bind(user.id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if changed.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    roster(tx, course, status).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Timing {
    version: i64,
    extra_minutes: i32,
}

pub(super) async fn timing(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, student)): Path<(i64, i64)>,
    Json(input): Json<Timing>,
) -> Result<Json<Roster>, StatusCode> {
    let (mut tx, status) = open_course(&state.database, &user, course).await?;
    if !(0..=240).contains(&input.extra_minutes) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if !matches!(status.as_str(), "draft" | "active") {
        return Err(StatusCode::CONFLICT);
    }
    let result = sqlx::query(
        "UPDATE enrollments SET extra_minutes=$4,version=version+1
        WHERE course_id=$1 AND student_id=$2 AND version=$3 AND status='active'",
    )
    .bind(course)
    .bind(student)
    .bind(input.version)
    .bind(input.extra_minutes)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if result.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    roster(tx, course, status).await
}
