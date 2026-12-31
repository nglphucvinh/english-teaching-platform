use super::*;
use accounts::{database_error, lock_session};
use sqlx::{Postgres, Transaction};

// Limit lock waits for both mutations and student reads. Transaction-local
// settings are reset before this connection returns to the pool.
pub(super) async fn begin(
    pool: &PgPool,
) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, StatusCode> {
    let mut tx = pool.begin().await.map_err(database_error)?;
    sqlx::query(
        "SELECT set_config('lock_timeout', '2s', true), set_config('statement_timeout', '5s', true)",
    )
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    Ok(tx)
}

pub(super) type Tx<'a> = Transaction<'a, Postgres>;

// Only routes explicitly registered under /api/tools can omit the course.
#[derive(Deserialize)]
pub(super) struct WorkspacePath {
    #[serde(alias = "course_id")]
    pub course: Option<i64>,
}

#[derive(Deserialize)]
pub(super) struct ItemPath {
    #[serde(alias = "course_id")]
    pub course: Option<i64>,
    #[serde(alias = "file")]
    pub id: i64,
}

pub(super) async fn workspace_access<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    course: Option<i64>,
    write: bool,
    reserve: bool,
) -> Result<Tx<'a>, StatusCode> {
    if let Some(course) = course {
        return access(pool, user, course, write, reserve).await;
    }
    require_role(user, "teacher")?;
    let mut tx = begin(pool).await?;
    if reserve {
        // Serialize this teacher's private storage reservations across sessions.
        sqlx::query("SELECT id FROM app_users WHERE id=$1 FOR NO KEY UPDATE")
            .bind(user.id)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    }
    lock_session(&mut tx, user).await?;
    Ok(tx)
}

// Keep course state, session and enrollment stable through each operation.
// The exclusive course lock serializes quota reservations across both upload APIs.
pub(super) async fn access<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    course: i64,
    write: bool,
    reserve: bool,
) -> Result<Tx<'a>, StatusCode> {
    let mut tx = begin(pool).await?;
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CourseFields {
    title: String,
    description: String,
    target_band: Option<String>,
    duration_months: Option<i32>,
}

impl CourseFields {
    fn validate(mut self) -> Result<Self, StatusCode> {
        self.title = self.title.trim().to_owned();
        self.description = self.description.trim().to_owned();
        if self.title.is_empty() || self.duration_months.is_some_and(|months| months <= 0) {
            return Err(StatusCode::BAD_REQUEST);
        }
        if let Some(band) = &mut self.target_band {
            let value = band
                .trim()
                .parse::<f64>()
                .map_err(|_| StatusCode::BAD_REQUEST)?;
            if !valid_band(value) {
                return Err(StatusCode::BAD_REQUEST);
            }
            *band = format!("{value:.1}");
        }
        Ok(self)
    }
}

#[derive(Serialize, FromRow)]
pub(super) struct Course {
    pub(super) id: i64,
    title: String,
    description: String,
    target_band: Option<String>,
    duration_months: Option<i32>,
    status: String,
    version: i64,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Change {
    Edit { version: i64, fields: CourseFields },
    Activate { version: i64 },
    Archive { version: i64 },
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<Vec<Course>>, StatusCode> {
    require_role(&user, "teacher")?;
    let courses = sqlx::query_as::<_, Course>(
        "SELECT id, title, description, target_band::text AS target_band, duration_months, status, version
         FROM courses WHERE teacher_id=$1 ORDER BY created_at DESC, id DESC",
    )
    .bind(user.id)
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(courses))
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(input): Json<CourseFields>,
) -> Result<(StatusCode, Json<Course>), StatusCode> {
    require_role(&user, "teacher")?;
    let fields = input.validate()?;
    let mut tx = begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let course = sqlx::query_as::<_, Course>(
        "INSERT INTO courses (teacher_id, title, description, target_band, duration_months, status)
         VALUES ($1, $2, $3, CAST($4 AS NUMERIC), $5, 'draft')
         RETURNING id, title, description, target_band::text AS target_band, duration_months, status, version",
    )
    .bind(user.id)
    .bind(fields.title)
    .bind(fields.description)
    .bind(fields.target_band)
    .bind(fields.duration_months)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(course)))
}

pub(super) async fn change(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(change): Json<Change>,
) -> Result<Json<Course>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    // Lock only an owned course. A missing ID and another teacher's ID look identical.
    let (status, current): (String, i64) = sqlx::query_as(
        "SELECT status, version FROM courses WHERE id=$1 AND teacher_id=$2 FOR UPDATE",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;

    let version = match &change {
        Change::Edit { version, .. }
        | Change::Activate { version }
        | Change::Archive { version } => *version,
    };
    if version != current {
        return Err(StatusCode::CONFLICT);
    }

    let updated = match change {
        Change::Edit { fields, .. } => {
            if !matches!(status.as_str(), "draft" | "active") {
                return Err(StatusCode::CONFLICT);
            }
            let fields = fields.validate()?;
            sqlx::query_as::<_, Course>(
                "UPDATE courses SET title=$3, description=$4, target_band=CAST($5 AS NUMERIC),
                 duration_months=$6, version=version+1, updated_at=NOW()
                 WHERE id=$1 AND teacher_id=$2
                 RETURNING id, title, description, target_band::text AS target_band, duration_months, status, version",
            )
            .bind(id)
            .bind(user.id)
            .bind(fields.title)
            .bind(fields.description)
            .bind(fields.target_band)
            .bind(fields.duration_months)
            .fetch_one(&mut *tx)
            .await
        }
        action => {
            let next = match action {
                Change::Activate { .. } if status == "draft" => "active",
                Change::Archive { .. } if matches!(status.as_str(), "draft" | "active" | "completed") => "archived",
                _ => return Err(StatusCode::CONFLICT),
            };
            sqlx::query_as::<_, Course>(
                "UPDATE courses SET status=$3, version=version+1, updated_at=NOW()
                 WHERE id=$1 AND teacher_id=$2
                 RETURNING id, title, description, target_band::text AS target_band, duration_months, status, version",
            )
            .bind(id)
            .bind(user.id)
            .bind(next)
            .fetch_one(&mut *tx)
            .await
        }
    }
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(updated))
}
