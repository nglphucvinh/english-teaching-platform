use super::*;
use accounts::{database_error, lock_session};
use sqlx::{PgConnection, Postgres, Transaction};

#[derive(Debug, Serialize, Deserialize)]
struct Material {
    id: i64,
    filename: String,
    size_bytes: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub(super) struct Lesson {
    id: i64,
    lesson_number: i32,
    title: String,
    objectives: String,
    instructions: String,
    status: String,
    version: i64,
    materials: sqlx::types::Json<Vec<Material>>,
    resources: sqlx::types::Json<Vec<serde_json::Value>>,
}

pub(super) async fn read(
    conn: &mut PgConnection,
    course: i64,
    published_only: bool,
) -> Result<Vec<Lesson>, StatusCode> {
    sqlx::query_as(
        "SELECT l.id, l.lesson_number, l.title, l.objectives, l.instructions, l.status, l.version,
            COALESCE((SELECT json_agg(json_build_object('id', m.id, 'filename', m.filename,
                'size_bytes', m.size_bytes) ORDER BY m.id)
                FROM lesson_materials m WHERE m.lesson_id=l.id), '[]') AS materials,
            COALESCE((SELECT json_agg(json_build_object(
                'id',r.item_id,'version',r.version,'title',v.content->>'title',
                'source',v.content->>'source','resource',v.content->'resource') ORDER BY r.item_id)
                FROM lesson_resources r JOIN teaching_versions v ON v.item_id=r.item_id AND v.version=r.version
                WHERE r.lesson_id=l.id AND v.published AND v.content ? 'resource'), '[]') AS resources
         FROM lessons l WHERE l.course_id=$1 AND l.status <> 'archived'
           AND (NOT $2 OR l.status='published') ORDER BY l.lesson_number",
    )
    .bind(course)
    .bind(published_only)
    .fetch_all(conn)
    .await
    .map_err(database_error)
}

// Serialize ordering changes, publication and attachment writes per course.
pub(super) async fn begin<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    course: i64,
    write: bool,
) -> Result<Transaction<'a, Postgres>, StatusCode> {
    require_role(user, "teacher")?;
    let mut tx = courses::begin(pool).await?;
    lock_session(&mut tx, user).await?;
    let query = if write {
        "SELECT status FROM courses WHERE id=$1 AND teacher_id=$2 FOR UPDATE"
    } else {
        "SELECT status FROM courses WHERE id=$1 AND teacher_id=$2 FOR SHARE"
    };
    let status: String = sqlx::query_scalar(query)
        .bind(course)
        .bind(user.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    if write && !matches!(status.as_str(), "draft" | "active") {
        return Err(StatusCode::CONFLICT);
    }
    Ok(tx)
}

pub(super) async fn finish(
    mut tx: Transaction<'_, Postgres>,
    course: i64,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    let lessons = read(&mut tx, course, false).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(lessons))
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    finish(begin(&state.database, &user, course, false).await?, course).await
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fields {
    title: String,
    #[serde(default)]
    objectives: String,
    #[serde(default)]
    instructions: String,
}

impl Fields {
    pub(super) fn validate(&self) -> Result<(), StatusCode> {
        if self.title.trim().is_empty()
            || self.title.chars().count() > 200
            || self.objectives.chars().count() > 4000
            || self.instructions.chars().count() > 20000
            || [&self.title, &self.objectives, &self.instructions]
                .iter()
                .any(|s| s.contains('\0'))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(())
    }
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    headers: HeaderMap,
    Json(fields): Json<Fields>,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    let mut tx = begin(&state.database, &user, course, true).await?;
    fields.validate()?;
    let key = creation_key(&headers)?;
    let saved = sqlx::query(
        "INSERT INTO lessons (course_id, lesson_number, title, objectives, instructions, creation_key)
         SELECT $1, COALESCE(MAX(lesson_number),0)+1, $2, $3, $4, $5 FROM lessons WHERE course_id=$1
         ON CONFLICT (course_id, creation_key) DO NOTHING",
    )
    .bind(course).bind(fields.title.trim()).bind(fields.objectives.trim())
    .bind(fields.instructions.trim()).bind(key)
    .execute(&mut *tx).await.map_err(database_error)?;
    if saved.rows_affected() == 0 {
        let unchanged: bool = sqlx::query_scalar(
            "SELECT title=$3 AND objectives=$4 AND instructions=$5 FROM lessons
             WHERE course_id=$1 AND creation_key=$2",
        )
        .bind(course)
        .bind(key)
        .bind(fields.title.trim())
        .bind(fields.objectives.trim())
        .bind(fields.instructions.trim())
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
        if !unchanged {
            return Err(StatusCode::CONFLICT);
        }
    }
    finish(tx, course).await
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Change {
    Edit {
        version: i64,
        fields: Fields,
    },
    Publish {
        version: i64,
    },
    Unpublish {
        version: i64,
    },
    Move {
        version: i64,
        neighbor: i64,
    },
    Attach {
        version: i64,
        item: i64,
        revision: i64,
    },
    Detach {
        version: i64,
        item: i64,
    },
}

pub(super) async fn change(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, lesson)): Path<(i64, i64)>,
    Json(input): Json<Change>,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    let mut tx = begin(&state.database, &user, course, true).await?;
    let (number, status, version): (i32, String, i64) = sqlx::query_as(
        "SELECT lesson_number, status, version FROM lessons
         WHERE course_id=$1 AND id=$2 AND status<>'archived' FOR UPDATE",
    )
    .bind(course)
    .bind(lesson)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    match input {
        Change::Edit { version: v, fields } if version == v && status == "draft" => {
            fields.validate()?;
            sqlx::query("UPDATE lessons SET title=$2, objectives=$3, instructions=$4, version=version+1, updated_at=NOW() WHERE id=$1")
                .bind(lesson).bind(fields.title.trim()).bind(fields.objectives.trim()).bind(fields.instructions.trim())
                .execute(&mut *tx).await.map_err(database_error)?;
        }
        Change::Attach {
            version: v,
            item,
            revision,
        } if v == version && status == "draft" => {
            // Pin a published revision. A stale picker cannot reuse a withdrawn resource.
            let current: Option<i64> = sqlx::query_scalar(
                "SELECT current_version FROM teaching_items
                WHERE id=$1 AND owner_id=$2 FOR SHARE",
            )
            .bind(item)
            .bind(user.id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database_error)?;
            if current.ok_or(StatusCode::NOT_FOUND)? != revision {
                return Err(StatusCode::CONFLICT);
            }
            let result = sqlx::query(
                "INSERT INTO lesson_resources(lesson_id,item_id,version)
                SELECT $1,item_id,version FROM teaching_versions WHERE item_id=$2 AND version=$3
                AND published AND content ? 'resource' ON CONFLICT DO NOTHING",
            )
            .bind(lesson)
            .bind(item)
            .bind(revision)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
            bump_resource_version(&mut tx, lesson, result.rows_affected()).await?;
        }
        Change::Detach { version: v, item } if v == version && status == "draft" => {
            let result =
                sqlx::query("DELETE FROM lesson_resources WHERE lesson_id=$1 AND item_id=$2")
                    .bind(lesson)
                    .bind(item)
                    .execute(&mut *tx)
                    .await
                    .map_err(database_error)?;
            bump_resource_version(&mut tx, lesson, result.rows_affected()).await?;
        }
        Change::Move {
            version: v,
            neighbor,
        } if version == v => {
            swap(&mut tx, course, lesson, number, neighbor).await?;
        }
        action => {
            let next = match action {
                Change::Publish { version: v } if v == version && status == "draft" => "published",
                Change::Unpublish { version: v } if v == version && status == "published" => {
                    "draft"
                }
                _ => return Err(StatusCode::CONFLICT),
            };
            sqlx::query(
                "UPDATE lessons SET status=$2, version=version+1, updated_at=NOW() WHERE id=$1",
            )
            .bind(lesson)
            .bind(next)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
    }
    finish(tx, course).await
}

// The existing unique constraint is immediate. Park one row at an unused
// number while swapping neighbors, including across gaps left by archives.
async fn swap(
    conn: &mut PgConnection,
    course: i64,
    lesson: i64,
    number: i32,
    neighbor: i64,
) -> Result<(), StatusCode> {
    let other: i32 = sqlx::query_scalar(
        "SELECT lesson_number FROM lessons n WHERE course_id=$1 AND id=$2 AND status<>'archived'
         AND lesson_number<>$3 AND NOT EXISTS (
             SELECT 1 FROM lessons l WHERE l.course_id=$1 AND l.status<>'archived'
             AND l.lesson_number > LEAST($3,n.lesson_number)
             AND l.lesson_number < GREATEST($3,n.lesson_number))",
    )
    .bind(course)
    .bind(neighbor)
    .bind(number)
    .fetch_optional(&mut *conn)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    sqlx::query("UPDATE lessons SET lesson_number=(SELECT MAX(lesson_number)+1 FROM lessons WHERE course_id=$1) WHERE id=$2")
        .bind(course).bind(lesson).execute(&mut *conn).await.map_err(database_error)?;
    for (id, position) in [(neighbor, number), (lesson, other)] {
        sqlx::query(
            "UPDATE lessons SET lesson_number=$2,version=version+1,updated_at=NOW() WHERE id=$1",
        )
        .bind(id)
        .bind(position)
        .execute(&mut *conn)
        .await
        .map_err(database_error)?;
    }
    Ok(())
}

async fn bump_resource_version(
    db: &mut PgConnection,
    lesson: i64,
    changed: u64,
) -> Result<(), StatusCode> {
    if changed != 1 {
        return Err(StatusCode::CONFLICT);
    }
    sqlx::query("UPDATE lessons SET version=version+1,updated_at=NOW() WHERE id=$1")
        .bind(lesson)
        .execute(db)
        .await
        .map_err(database_error)?;
    Ok(())
}
