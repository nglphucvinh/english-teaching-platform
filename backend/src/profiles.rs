use super::*;
use accounts::database_error;

#[derive(Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Profile {
    Teacher {
        version: i64,
        biography: String,
        teaching_experience_years: Option<i32>,
        certifications: String,
    },
    Student {
        version: i64,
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
            let (version, biography, teaching_experience_years, certifications) = sqlx::query_as(
                "SELECT version, coalesce(biography, ''), teaching_experience_years, coalesce(certifications, '')
                 FROM teacher_profiles WHERE user_id=$1",
            ).bind(user.id).fetch_one(&state.database).await.map_err(database_error)?;
            Profile::Teacher {
                version,
                biography,
                teaching_experience_years,
                certifications,
            }
        }
        "student" => {
            let (version, learning_goals, target_band, current_band) = sqlx::query_as(
                "SELECT version, coalesce(learning_goals, ''), target_band::float8, current_band::float8
                 FROM student_profiles WHERE user_id=$1",
            )
            .bind(user.id)
            .fetch_one(&state.database)
            .await
            .map_err(database_error)?;
            Profile::Student {
                version,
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
    Json(mut profile): Json<Profile>,
) -> Result<Json<Profile>, StatusCode> {
    let mut tx = state.database.begin().await.map_err(database_error)?;
    accounts::lock_session(&mut tx, &user).await?;
    let next_version = match &profile {
        Profile::Teacher {
            version,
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
            sqlx::query_scalar::<_, i64>(
                "UPDATE teacher_profiles SET biography=$2, teaching_experience_years=$3,
                         certifications=$4, updated_at=NOW(), version=version+1
                 WHERE user_id=$1 AND version=$5 RETURNING version",
            )
            .bind(user.id)
            .bind(biography)
            .bind(teaching_experience_years)
            .bind(certifications)
            .bind(version)
            .fetch_optional(&mut *tx)
            .await
        }
        Profile::Student {
            version,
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
            sqlx::query_scalar::<_, i64>(
                "UPDATE student_profiles SET learning_goals=$2, target_band=$3::float8,
                         current_band=$4::float8, updated_at=NOW(), version=version+1
                 WHERE user_id=$1 AND version=$5 RETURNING version",
            )
            .bind(user.id)
            .bind(learning_goals)
            .bind(target_band)
            .bind(current_band)
            .bind(version)
            .fetch_optional(&mut *tx)
            .await
        }
    }
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    match &mut profile {
        Profile::Teacher { version, .. } | Profile::Student { version, .. } => {
            *version = next_version
        }
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(profile))
}
