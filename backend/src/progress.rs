use super::*;
use accounts::database_error;
use serde_json::Value;

pub(super) async fn report(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Vec<Value>>, StatusCode> {
    let mut tx = courses::access(&state.database, &user, course, false, false).await?;
    let students = sqlx::query_scalar(include_str!("progress.sql"))
        .bind(course)
        .bind(user.role == "teacher")
        .bind(user.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(students))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Update {
    version: i64,
    completed: bool,
    vocabulary: String,
}

pub(super) async fn update_lesson(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, lesson)): Path<(i64, i64)>,
    Json(input): Json<Update>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "student")?;
    if input.version < 0
        || input.vocabulary.contains('\0')
        || input.vocabulary.chars().count() > 2000
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = courses::access(&state.database, &user, course, true, false).await?;
    sqlx::query(
        "SELECT id FROM lessons WHERE id=$1 AND course_id=$2 AND status='published' FOR SHARE",
    )
    .bind(lesson)
    .bind(course)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let saved = if input.version == 0 {
        sqlx::query_scalar(
            "INSERT INTO lesson_progress(lesson_id,course_id,student_id,completed,vocabulary)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING RETURNING version",
        )
        .bind(lesson)
        .bind(course)
        .bind(user.id)
        .bind(input.completed)
        .bind(input.vocabulary.trim())
        .fetch_optional(&mut *tx).await
    } else {
        sqlx::query_scalar(
            "UPDATE lesson_progress SET completed=$4,vocabulary=$5,updated_at=NOW(),version=version+1
             WHERE lesson_id=$1 AND course_id=$2 AND student_id=$3 AND version=$6 RETURNING version",
        )
        .bind(lesson)
        .bind(course)
        .bind(user.id)
        .bind(input.completed)
        .bind(input.vocabulary.trim())
        .bind(input.version)
        .fetch_optional(&mut *tx)
        .await
    }
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(saved))
}
