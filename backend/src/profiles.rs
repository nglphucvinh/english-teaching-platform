use super::*;
use accounts::database_error;

#[derive(Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Profile {
    Teacher {
        biography: String,
        teaching_experience_years: Option<i32>,
        certifications: String,
    },
    Student {
        learning_goals: String,
        target_band: Option<f64>,
        current_band: Option<f64>,
    },
}

pub(super) async fn read(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<Profile>, StatusCode> {
    let profile = match user.role.as_str() {
        "teacher" => {
            let (biography, teaching_experience_years, certifications) = sqlx::query_as(
                "SELECT coalesce(biography, ''), teaching_experience_years, coalesce(certifications, '')
                 FROM teacher_profiles WHERE user_id=$1",
            ).bind(user.id).fetch_one(&state.database).await.map_err(database_error)?;
            Profile::Teacher {
                biography,
                teaching_experience_years,
                certifications,
            }
        }
        "student" => {
            let (learning_goals, target_band, current_band) = sqlx::query_as(
                "SELECT coalesce(learning_goals, ''), target_band::float8, current_band::float8
                 FROM student_profiles WHERE user_id=$1",
            )
            .bind(user.id)
            .fetch_one(&state.database)
            .await
            .map_err(database_error)?;
            Profile::Student {
                learning_goals,
                target_band,
                current_band,
            }
        }
        _ => return Err(StatusCode::FORBIDDEN),
    };
    Ok(Json(profile))
}

pub(super) async fn save(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(profile): Json<Profile>,
) -> Result<Json<Profile>, StatusCode> {
    let mut tx = state.database.begin().await.map_err(database_error)?;
    // Serialize profile changes with account edits and recheck the session after locking.
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM app_users WHERE id=$1 AND session_version=$2 AND is_active FOR UPDATE",
    )
    .bind(user.id)
    .bind(user.session_version)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::UNAUTHORIZED)?;
    let result = match &profile {
        Profile::Teacher {
            biography,
            teaching_experience_years,
            certifications,
        } => {
            require_role(&user, "teacher")?;
            if biography.chars().count() > 2000
                || certifications.chars().count() > 2000
                || teaching_experience_years.is_some_and(|years| years < 0)
            {
                return Err(StatusCode::BAD_REQUEST);
            }
            sqlx::query(
                "UPDATE teacher_profiles SET biography=$2, teaching_experience_years=$3,
                         certifications=$4, updated_at=NOW() WHERE user_id=$1",
            )
            .bind(user.id)
            .bind(biography)
            .bind(teaching_experience_years)
            .bind(certifications)
            .execute(&mut *tx)
            .await
        }
        Profile::Student {
            learning_goals,
            target_band,
            current_band,
        } => {
            require_role(&user, "student")?;
            if learning_goals.chars().count() > 2000
                || [target_band, current_band]
                    .into_iter()
                    .any(|band| band.is_some_and(|n| !valid_band(n)))
            {
                return Err(StatusCode::BAD_REQUEST);
            }
            sqlx::query(
                "UPDATE student_profiles SET learning_goals=$2, target_band=$3::float8,
                         current_band=$4::float8, updated_at=NOW() WHERE user_id=$1",
            )
            .bind(user.id)
            .bind(learning_goals)
            .bind(target_band)
            .bind(current_band)
            .execute(&mut *tx)
            .await
        }
    }
    .map_err(database_error)?;
    if result.rows_affected() != 1 {
        return Err(StatusCode::NOT_FOUND);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(profile))
}
