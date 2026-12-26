use super::*;
use accounts::{database_error, lock_session};

#[derive(Serialize, FromRow)]
pub(super) struct Activity {
    course_id: i64,
    course: String,
    item: i64,
    title: String,
    assessment: bool,
    happened_at: Option<i64>,
    correction: bool,
    feedback: Option<String>,
}

#[derive(Serialize, FromRow)]
pub(super) struct Work {
    course_id: i64,
    course: String,
    item: i64,
    title: String,
    student_id: i64,
    student: String,
    submission: Option<i64>,
    kind: String,
    skills: Vec<String>,
    happened_at: i64,
}

#[derive(Serialize, FromRow)]
pub(super) struct Comment {
    id: i64,
    body: String,
}

#[derive(Serialize)]
pub(super) struct StudentDashboard {
    #[serde(flatten)]
    access: RoleResponse,
    activities: Vec<Activity>,
}

#[derive(Serialize)]
pub(super) struct TeacherDashboard {
    #[serde(flatten)]
    access: RoleResponse,
    work: Vec<Work>,
    comments: Vec<Comment>,
}

pub(super) async fn student(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<StudentDashboard>, StatusCode> {
    require_role(&user, "student")?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let activities = sqlx::query_as(include_str!("student_dashboard.sql"))
        .bind(user.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(StudentDashboard {
        access: RoleResponse {
            message: "student access granted",
            user: user.into(),
        },
        activities,
    }))
}

async fn teacher_session<'a>(
    state: &'a AppState,
    user: &AuthenticatedUser,
) -> Result<courses::Tx<'a>, StatusCode> {
    require_role(user, "teacher")?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, user).await?;
    Ok(tx)
}

pub(super) async fn teacher(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<TeacherDashboard>, StatusCode> {
    let mut tx = teacher_session(&state, &user).await?;
    let work = sqlx::query_as(include_str!("teacher_dashboard.sql"))
        .bind(user.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
    let comments =
        sqlx::query_as("SELECT id,body FROM grading_comments WHERE teacher_id=$1 ORDER BY id DESC")
            .bind(user.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(TeacherDashboard {
        access: RoleResponse {
            message: "teacher access granted",
            user: user.into(),
        },
        work,
        comments,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewComment {
    body: String,
}

pub(super) async fn save_comment(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(input): Json<NewComment>,
) -> Result<Json<i64>, StatusCode> {
    let mut tx = teacher_session(&state, &user).await?;
    let body = input.body.trim();
    if body.is_empty() || body.contains('\0') || body.chars().count() > 500 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = sqlx::query_scalar(
        "INSERT INTO grading_comments(teacher_id,body) VALUES ($1,$2)
        ON CONFLICT(teacher_id,body) DO UPDATE SET body=excluded.body RETURNING id",
    )
    .bind(user.id)
    .bind(body)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

pub(super) async fn remove_comment(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<i64>, StatusCode> {
    let mut tx = teacher_session(&state, &user).await?;
    sqlx::query("DELETE FROM grading_comments WHERE teacher_id=$1 AND id=$2 RETURNING id")
        .bind(user.id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}
