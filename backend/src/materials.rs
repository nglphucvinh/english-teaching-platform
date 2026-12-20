use super::*;
use accounts::database_error;
use axum::{extract::Query, http::header};
use futures_util::StreamExt;
use lessons::Lesson;
use object_store::{ObjectStore, ObjectStoreExt, buffered::BufWriter, path::Path as Key};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use tokio::{fs::File, io::AsyncWriteExt, sync::Semaphore};

const LIMIT: u64 = 200 * 1024 * 1024;
const INVALID: StatusCode = StatusCode::UNSUPPORTED_MEDIA_TYPE;

#[derive(Clone)]
pub(super) struct Storage {
    objects: Arc<dyn ObjectStore>,
    slots: Arc<Semaphore>,
}

impl Storage {
    pub(super) fn new(objects: Arc<dyn ObjectStore>) -> Self {
        Self {
            objects,
            slots: Arc::new(Semaphore::new(2)),
        }
    }

    pub(super) fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let root = std::env::var_os("MATERIALS_DIR");
        if let Ok(bucket) = std::env::var("MATERIALS_BUCKET") {
            if bucket.trim().is_empty() || root.is_some() {
                return Err("set a non-empty MATERIALS_BUCKET or MATERIALS_DIR, not both".into());
            }
            let s3 = object_store::aws::AmazonS3Builder::from_env()
                .with_bucket_name(bucket)
                .build()?;
            return Ok(Self::new(Arc::new(s3)));
        }
        let directory = match root {
            Some(dir) if !dir.is_empty() => dir,
            None if std::env::var("APP_ENV").as_deref() == Ok("development") => ".materials".into(),
            _ => {
                return Err(
                    "configure MATERIALS_BUCKET or a private persistent MATERIALS_DIR".into(),
                );
            }
        };
        std::fs::create_dir_all(&directory)?;
        Ok(Self::new(Arc::new(
            object_store::local::LocalFileSystem::new_with_prefix(directory)?,
        )))
    }

    async fn store(&self, file: &mut File) -> Result<Key, StatusCode> {
        let mut bytes = [0; 16];
        getrandom::SysRng
            .try_fill_bytes(&mut bytes)
            .map_err(storage_error)?;
        let key = Key::from(format!("lessons/{:032x}", u128::from_be_bytes(bytes)));
        let mut writer =
            BufWriter::with_capacity(self.objects.clone(), key.clone(), 8 * 1024 * 1024)
                .with_max_concurrency(2);
        if let Err(error) = tokio::io::copy(file, &mut writer).await {
            let _ = writer.abort().await;
            return Err(storage_error(error));
        }
        writer.shutdown().await.map_err(storage_error)?;
        Ok(key)
    }

    async fn discard(&self, key: &Key) {
        if let Err(error) = self.objects.delete(key).await {
            tracing::warn!(%key, %error, "unreferenced material requires cleanup");
        }
    }
}

fn storage_error(error: impl std::fmt::Display) -> StatusCode {
    tracing::error!(%error, "material storage operation failed");
    StatusCode::SERVICE_UNAVAILABLE
}

#[derive(Deserialize)]
pub(super) struct Upload {
    version: i64,
    filename: String,
}

fn content_type(name: &str) -> Result<&'static str, StatusCode> {
    if name.len() > 255
        || name.starts_with('.')
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(INVALID);
    }
    match name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("pdf") => Ok("application/pdf"),
        Some("pptx") => {
            Ok("application/vnd.openxmlformats-officedocument.presentationml.presentation")
        }
        _ => Err(INVALID),
    }
}

// Inspect the original package without extracting or executing any part of it.
fn validate(mut file: std::fs::File, mime: &str) -> Result<std::fs::File, StatusCode> {
    use std::io::{Read, Seek};
    file.rewind().map_err(storage_error)?;
    let mut head = [0; 5];
    file.read_exact(&mut head).map_err(|_| INVALID)?;
    if mime == "application/pdf" {
        if &head != b"%PDF-" {
            return Err(INVALID);
        }
    } else {
        if !head.starts_with(b"PK\x03\x04") {
            return Err(INVALID);
        }
        let zip = zip::ZipArchive::new(std::io::BufReader::new(&mut file)).map_err(|_| INVALID)?;
        if ["[Content_Types].xml", "ppt/presentation.xml", "_rels/.rels"]
            .iter()
            .any(|name| zip.index_for_name(name).is_none())
            || zip
                .file_names_raw()
                .any(|name| name.eq_ignore_ascii_case(b"ppt/vbaProject.bin"))
        {
            return Err(INVALID);
        }
    }
    file.rewind().map_err(storage_error)?;
    Ok(file)
}

async fn receive(body: Body, mime: &'static str) -> Result<(File, i64), StatusCode> {
    let mut file = File::from_std(tempfile::tempfile().map_err(storage_error)?);
    let mut chunks = body.into_data_stream();
    let mut size = 0;
    while let Some(chunk) = chunks.next().await {
        let data = chunk.map_err(|_| StatusCode::BAD_REQUEST)?;
        size += data.len() as u64;
        if size > LIMIT {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        file.write_all(&data).await.map_err(storage_error)?;
    }
    file.flush().await.map_err(storage_error)?;
    let file = file.into_std().await;
    let checked = tokio::task::spawn_blocking(move || validate(file, mime))
        .await
        .map_err(storage_error)??;
    Ok((File::from_std(checked), size as i64))
}

async fn draft(
    conn: &mut sqlx::PgConnection,
    course: i64,
    lesson: i64,
    version: i64,
) -> Result<(), StatusCode> {
    let (status, current): (String, i64) =
        sqlx::query_as("SELECT status,version FROM lessons WHERE course_id=$1 AND id=$2")
            .bind(course)
            .bind(lesson)
            .fetch_optional(conn)
            .await
            .map_err(database_error)?
            .ok_or(StatusCode::NOT_FOUND)?;
    if status != "draft" || current != version {
        return Err(StatusCode::CONFLICT);
    }
    Ok(())
}

async fn bump(tx: &mut sqlx::PgConnection, lesson: i64) -> Result<(), StatusCode> {
    sqlx::query("UPDATE lessons SET version=version+1, updated_at=NOW() WHERE id=$1")
        .bind(lesson)
        .execute(tx)
        .await
        .map_err(database_error)?;
    Ok(())
}

pub(super) async fn upload(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, lesson)): Path<(i64, i64)>,
    Query(mut input): Query<Upload>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    // Never pin a database connection while receiving or storing a large body.
    let mut tx = lessons::begin(&state.database, &user, course, true).await?;
    draft(&mut tx, course, lesson, input.version).await?;
    tx.commit().await.map_err(database_error)?;
    input.filename = input.filename.trim().to_owned();
    let mime = content_type(&input.filename)?;
    if headers
        .get(header::CONTENT_LENGTH)
        .and_then(|h| h.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|s| s > LIMIT)
    {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let slot = state
        .materials
        .slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let (mut file, size) =
        tokio::time::timeout(std::time::Duration::from_secs(900), receive(body, mime))
            .await
            .map_err(|_| StatusCode::REQUEST_TIMEOUT)??;
    // Once storage begins, finish the transaction or cleanup even if the client disconnects.
    tokio::spawn(async move {
        let _slot = slot;
        let key = state.materials.store(&mut file).await?;
        let attach = async {
            let mut tx = lessons::begin(&state.database, &user, course, true).await?;
            draft(&mut tx, course, lesson, input.version).await?;
            sqlx::query(
                "INSERT INTO lesson_materials (lesson_id, object_key, filename, size_bytes)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(lesson)
            .bind(key.as_ref())
            .bind(input.filename)
            .bind(size)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
            bump(&mut tx, lesson).await?;
            let items = lessons::read(&mut tx, course, false).await?;
            Ok((tx, items))
        }
        .await;
        match attach {
            Ok((tx, items)) => {
                // An ambiguous commit result must never delete a possibly referenced file.
                tx.commit().await.map_err(database_error)?;
                Ok(Json(items))
            }
            Err(e) => {
                state.materials.discard(&key).await;
                Err(e)
            }
        }
    })
    .await
    .map_err(storage_error)?
}

#[derive(Deserialize)]
pub(super) struct Version {
    version: i64,
}

pub(super) async fn remove(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, lesson, id)): Path<(i64, i64, i64)>,
    Query(input): Query<Version>,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    let mut tx = lessons::begin(&state.database, &user, course, true).await?;
    draft(&mut tx, course, lesson, input.version).await?;
    let key: String = sqlx::query_scalar(
        "DELETE FROM lesson_materials WHERE lesson_id=$1 AND id=$2 RETURNING object_key",
    )
    .bind(lesson)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    bump(&mut tx, lesson).await?;
    let result = lessons::finish(tx, course).await?;
    state.materials.discard(&Key::from(key)).await;
    Ok(result)
}

pub(super) async fn download(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, StatusCode> {
    if !matches!(user.role.as_str(), "teacher" | "student") {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut tx = courses::begin(&state.database).await?;
    accounts::lock_session(&mut tx, &user).await?;
    let (key,name,size):(String,String,i64)=sqlx::query_as(
        "SELECT m.object_key,m.filename,m.size_bytes FROM lesson_materials m
         JOIN lessons l ON l.id=m.lesson_id JOIN courses c ON c.id=l.course_id
         WHERE m.id=$1 AND l.status<>'archived' AND (
            ($2='teacher' AND c.teacher_id=$3) OR
            ($2='student' AND l.status='published' AND c.status IN ('active','completed')
             AND EXISTS (SELECT 1 FROM enrollments e WHERE e.course_id=c.id AND e.student_id=$3 AND e.status='active')))")
        .bind(id).bind(user.role).bind(user.id).fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(database_error)?;
    let object = state
        .materials
        .objects
        .get(&Key::from(key))
        .await
        .map_err(storage_error)?;
    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        utf8_percent_encode(&name, NON_ALPHANUMERIC)
    );
    Response::builder()
        .header(header::CONTENT_TYPE, content_type(&name)?)
        .header(header::CONTENT_LENGTH, size)
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Body::from_stream(object.into_stream()))
        .map_err(storage_error)
}
