use super::*;
use accounts::{database_error, lock_session};
use assessments::Question;
use axum::extract::Query;
use sqlx::types::Json as DbJson;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Resource {
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    url: String,
}

fn text(s: &str, max: usize, required: bool) -> bool {
    !s.contains('\0') && s.chars().count() <= max && (!required || !s.trim().is_empty())
}

impl Resource {
    fn valid(&self) -> bool {
        let inline = matches!(self.kind.as_str(), "passage" | "model" | "document");
        (inline || matches!(self.kind.as_str(), "audio" | "image" | "video" | "link"))
            && text(&self.text, 20000, false)
            && ((inline && self.url.is_empty() && !self.text.trim().is_empty())
                || (text(&self.url, 2048, true)
                    && self.url.starts_with("https://")
                    && !self.url.contains(char::is_whitespace)
                    && reqwest::Url::parse(&self.url).is_ok_and(|u| {
                        u.has_host() && u.username().is_empty() && u.password().is_none()
                    })))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Content {
    title: String,
    topic: String,
    level: String,
    #[serde(default)]
    tags: String,
    rights: String,
    source: String,
    #[serde(default)]
    license: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    question: Option<Question>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resource: Option<Resource>,
}

impl Content {
    fn validate(&self) -> Result<(), StatusCode> {
        if text(&self.title, 200, true)
            && text(&self.topic, 120, true)
            && text(&self.level, 50, true)
            && text(&self.tags, 250, false)
            && text(&self.source, 500, true)
            && matches!(self.rights.as_str(), "original" | "licensed")
            && text(&self.license, 1000, self.rights == "licensed")
            && match (&self.question, &self.resource) {
                (Some(q), None) => q.valid(),
                (None, Some(r)) => r.valid(),
                _ => false,
            }
        {
            Ok(())
        } else {
            Err(StatusCode::BAD_REQUEST)
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Save {
    version: i64,
    published: bool,
    content: Content,
}

#[derive(Serialize, FromRow)]
pub(super) struct Entry {
    id: i64,
    version: i64,
    published: bool,
    content: DbJson<Content>,
}

async fn access<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
) -> Result<courses::Tx<'a>, StatusCode> {
    require_role(user, "teacher")?;
    let mut tx = courses::begin(pool).await?;
    lock_session(&mut tx, user).await?;
    Ok(tx)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Search {
    kind: String,
    #[serde(default)]
    query: String,
    #[serde(default)]
    skill: String,
    #[serde(default)]
    format: String,
    #[serde(default)]
    level: String,
    #[serde(default)]
    topic: String,
    published: Option<bool>,
    before: Option<i64>,
}

#[derive(Serialize, FromRow)]
pub(super) struct Summary {
    id: i64,
    version: i64,
    published: bool,
    title: String,
    topic: String,
    level: String,
    skill: Option<String>,
    format: String,
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Query(search): Query<Search>,
) -> Result<Json<Vec<Summary>>, StatusCode> {
    let mut tx = access(&state.database, &user).await?;
    if !matches!(search.kind.as_str(), "question" | "resource")
        || [
            &search.query,
            &search.skill,
            &search.format,
            &search.level,
            &search.topic,
        ]
        .iter()
        .any(|s| !text(s, 250, false))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let rows=sqlx::query_as(
        "SELECT i.id,v.version,v.published,content->>'title' AS title,content->>'topic' AS topic,
            content->>'level' AS level,content#>>'{question,skill}' AS skill,
            COALESCE(content#>>'{question,format}',content#>>'{resource,kind}') AS format
         FROM teaching_items i JOIN teaching_versions v ON v.item_id=i.id AND v.version=i.current_version
         WHERE i.owner_id=$1 AND content ? $2 AND ($3::bigint IS NULL OR i.id<$3)
           AND ($4::boolean IS NULL OR v.published=$4)
           AND ($5='' OR content#>>'{question,skill}'=$5)
           AND ($6='' OR COALESCE(content#>>'{question,format}',content#>>'{resource,kind}')=$6)
           AND ($7='' OR lower(content->>'level')=lower($7))
           AND strpos(lower(content->>'topic'),lower($8))>0
           AND ($9='' OR strpos(lower(concat_ws(' ',content->>'title',content->>'topic',
             content->>'tags',content->>'source',content#>>'{question,prompt}',content#>>'{resource,text}')),lower($9))>0)
         ORDER BY i.id DESC LIMIT 21")
        .bind(user.id).bind(search.kind).bind(search.before).bind(search.published)
        .bind(search.skill).bind(search.format).bind(search.level.trim()).bind(search.topic.trim())
        .bind(search.query.trim()).fetch_all(&mut *tx).await.map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub(super) struct Revision {
    version: Option<i64>,
}

pub(super) async fn detail(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(r): Query<Revision>,
) -> Result<Json<Entry>, StatusCode> {
    let mut tx = access(&state.database, &user).await?;
    let entry = sqlx::query_as(
        "SELECT i.id,v.version,v.published,v.content FROM teaching_items i
        JOIN teaching_versions v ON v.item_id=i.id AND v.version=COALESCE($3,i.current_version)
        WHERE i.id=$1 AND i.owner_id=$2",
    )
    .bind(id)
    .bind(user.id)
    .bind(r.version)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(entry))
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<Save>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    let mut tx = access(&state.database, &user).await?;
    let key = creation_key(&headers)?;
    if input.version != 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    input.content.validate()?;
    let inserted = sqlx::query_scalar::<_, i64>(
        "INSERT INTO teaching_items(owner_id,creation_key)
        VALUES($1,$2) ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(user.id)
    .bind(key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let id = if let Some(id) = inserted {
        append(&mut tx, id, input).await?;
        id
    } else {
        sqlx::query_scalar("SELECT i.id FROM teaching_items i JOIN teaching_versions v ON v.item_id=i.id
            WHERE i.owner_id=$1 AND i.creation_key=$2 AND v.version=1 AND v.content=$3 AND v.published=$4")
            .bind(user.id).bind(key).bind(DbJson(input.content)).bind(input.published)
            .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(StatusCode::CONFLICT)?
    };
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn append(db: &mut sqlx::PgConnection, id: i64, input: Save) -> Result<(), StatusCode> {
    sqlx::query(
        "INSERT INTO teaching_versions(item_id,version,published,content) VALUES($1,$2,$3,$4)",
    )
    .bind(id)
    .bind(input.version + 1)
    .bind(input.published)
    .bind(DbJson(input.content))
    .execute(db)
    .await
    .map_err(database_error)?;
    Ok(())
}

pub(super) async fn revise(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<Save>,
) -> Result<Json<i64>, StatusCode> {
    let mut tx = access(&state.database, &user).await?;
    input.content.validate()?;
    let (version,question):(i64,bool)=sqlx::query_as(
        "SELECT current_version,content ? 'question' FROM teaching_items i JOIN teaching_versions v
         ON v.item_id=i.id AND v.version=i.current_version WHERE i.id=$1 AND owner_id=$2 FOR UPDATE OF i")
        .bind(id).bind(user.id).fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(StatusCode::NOT_FOUND)?;
    if version != input.version || question != input.content.question.is_some() {
        return Err(StatusCode::CONFLICT);
    }
    append(&mut tx, id, input).await?;
    sqlx::query("UPDATE teaching_items SET current_version=current_version+1 WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}
