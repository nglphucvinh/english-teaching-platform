pub(super) mod direct;
use super::*;
use accounts::database_error;
use axum::{extract::Query, http::header};
use futures_util::StreamExt;
use lessons::Lesson;
use object_store::{ObjectStore, ObjectStoreExt, path::Path as Key};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest, Sha256};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Notify, Semaphore},
    time::{Duration, timeout},
};

pub(super) const AUDIO_LIMIT: u64 = 24_000_000;
pub(super) enum UploadKind {
    Lesson,
    Homework,
    Speaking,
}

const LIMIT: u64 = 200 * 1024 * 1024;
const INVALID: StatusCode = StatusCode::UNSUPPORTED_MEDIA_TYPE;

#[derive(Clone)]
pub(super) struct Storage {
    objects: Arc<dyn ObjectStore>,
    slots: Arc<Semaphore>,
    direct: Option<Arc<object_store::aws::AmazonS3>>,
    cleanup_changed: Arc<Notify>,
}

impl Storage {
    pub(super) fn new(objects: Arc<dyn ObjectStore>) -> Self {
        Self {
            direct: None,
            objects,
            slots: Arc::new(Semaphore::new(2)),
            cleanup_changed: Arc::new(Notify::new()),
        }
    }

    pub(super) fn with_direct(s3: object_store::aws::AmazonS3) -> Self {
        let s3 = Arc::new(s3);
        let mut storage = Self::new(s3.clone());
        storage.direct = Some(s3);
        storage
    }

    pub(super) fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let direct = std::env::var("MATERIALS_DIRECT_UPLOADS")
            .unwrap_or_else(|_| "false".into())
            .parse::<bool>()?;
        let root = std::env::var_os("MATERIALS_DIR");
        if let Ok(bucket) = std::env::var("MATERIALS_BUCKET") {
            if bucket.trim().is_empty() || root.is_some() {
                return Err("set a non-empty MATERIALS_BUCKET or MATERIALS_DIR, not both".into());
            }
            let s3 = object_store::aws::AmazonS3Builder::from_env()
                .with_bucket_name(bucket)
                .build()?;
            return Ok(if direct {
                Self::with_direct(s3)
            } else {
                Self::new(Arc::new(s3))
            });
        }
        if direct {
            return Err("direct uploads require MATERIALS_BUCKET".into());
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

    pub(super) async fn recording(&self, key: String, size: i64) -> Result<Vec<u8>, StatusCode> {
        if !(1..=AUDIO_LIMIT as i64).contains(&size) {
            return Err(INVALID);
        }
        let data = timeout(
            Duration::from_secs(25),
            self.objects.get_range(&Key::from(key), 0..size as u64),
        )
        .await
        .map_err(storage_error)?
        .map_err(storage_error)?;
        if data.len() != size as usize {
            tracing::error!("recording length does not match storage metadata");
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        Ok(data.to_vec())
    }

    pub(super) async fn store(
        &self,
        file: &mut File,
        key: &Key,
        mut size: i64,
    ) -> Result<(), StatusCode> {
        const PART: i64 = 8 * 1024 * 1024;
        let deadline = Duration::from_secs(30);
        if size <= PART {
            let mut data = vec![0; size as usize];
            file.read_exact(&mut data).await.map_err(storage_error)?;
            timeout(deadline, self.objects.put(key, data.into()))
                .await
                .map_err(storage_error)?
                .map_err(storage_error)?;
            return Ok(());
        }

        let mut upload = timeout(deadline, self.objects.put_multipart(key))
            .await
            .map_err(storage_error)?
            .map_err(storage_error)?;
        let transfer = async {
            while size > 0 {
                let part = size.min(PART);
                let mut data = vec![0; part as usize];
                file.read_exact(&mut data).await.map_err(storage_error)?;
                upload.put_part(data.into()).await.map_err(storage_error)?;
                size -= part;
            }
            upload.complete().await.map_err(storage_error)?;
            Ok(())
        };
        let result = timeout(Duration::from_secs(300), transfer)
            .await
            .unwrap_or_else(|err| Err(storage_error(err)));
        if result.is_err() {
            match timeout(deadline, upload.abort()).await {
                Ok(Ok(())) => (),
                Ok(Err(_)) => tracing::error!("multipart abort failed"),
                Err(_) => tracing::error!("multipart abort timed out"),
            }
        }
        result
    }

    // Claim work in one statement. No database connection is held during I/O.
    // A crashed worker's claim becomes retryable after five minutes.
    pub(super) async fn cleanup_one(&self, pool: &PgPool) -> Result<bool, StatusCode> {
        let key: Option<String> = sqlx::query_scalar(
            "UPDATE material_cleanup SET claimed=true, delete_after=NOW()+INTERVAL '5 minutes'
             WHERE object_key=(
                 SELECT q.object_key FROM material_cleanup q
                 WHERE q.delete_after<=NOW() AND NOT EXISTS
                    (SELECT 1 FROM lesson_materials m WHERE m.object_key=q.object_key)
                   AND NOT EXISTS (SELECT 1 FROM assignment_files f WHERE f.object_key=q.object_key)
                 ORDER BY q.delete_after LIMIT 1 FOR UPDATE SKIP LOCKED
             ) RETURNING object_key",
        )
        .fetch_optional(pool)
        .await
        .map_err(database_error)?;
        let Some(key) = key else { return Ok(false) };
        if let Some(s3) = &self.direct {
            use object_store::multipart::MultipartStore;
            let upload: Option<String> =
                sqlx::query_scalar("SELECT upload_id FROM lesson_uploads WHERE object_key=$1")
                    .bind(&key)
                    .fetch_optional(pool)
                    .await
                    .map_err(database_error)?;
            if let Some(id) = upload {
                // An already completed upload has no outstanding parts. Bucket
                // lifecycle expiry covers crashes before the session was saved.
                let result = timeout(
                    Duration::from_secs(30),
                    s3.abort_multipart(&Key::from(key.as_str()), &id),
                )
                .await;
                if !matches!(
                    result,
                    Ok(Ok(())) | Ok(Err(object_store::Error::NotFound { .. }))
                ) {
                    tracing::error!("could not abort upload, check bucket lifecycle expiry");
                }
            }
        }
        let path = Key::from(key.as_str());
        match timeout(Duration::from_secs(30), self.objects.delete(&path)).await {
            Ok(Ok(())) | Ok(Err(object_store::Error::NotFound { .. })) => {
                // Recordings share the assignment storage prefix. Keep the durable
                // retry until storage confirms absence, including after a timeout.
                if key.starts_with("assignments/")
                    && !matches!(
                        timeout(Duration::from_secs(30), self.objects.head(&path)).await,
                        Ok(Err(object_store::Error::NotFound { .. }))
                    )
                {
                    tracing::warn!(
                        retrying = true,
                        "could not verify recording or assignment file deletion"
                    );
                    return Ok(true);
                }
                sqlx::query("DELETE FROM material_cleanup WHERE object_key=$1 AND claimed")
                    .bind(key)
                    .execute(pool)
                    .await
                    .map_err(database_error)?;
            }
            Ok(Err(_)) => tracing::warn!(retrying = true, "material deletion failed"),
            Err(_) => tracing::warn!(retrying = true, "material deletion timed out"),
        }
        Ok(true)
    }

    // Signal only after commit. notify_one retains a permit if a change races
    // the worker's query. Multiple writes can share one queue refresh.
    pub(super) fn reschedule_cleanup(&self) {
        self.cleanup_changed.notify_one();
    }

    async fn cleanup_pass(&self, pool: &PgPool) -> Result<Duration, StatusCode> {
        // Use the database clock for deadlines. A bounded fallback also catches
        // writes from another replica that stopped before processing its queue.
        const RECONCILE: Duration = Duration::from_secs(6 * 60 * 60);
        let seconds: Option<i64> = sqlx::query_scalar(
            "SELECT ceil(extract(epoch FROM q.delete_after - NOW()))::bigint
             FROM material_cleanup q WHERE NOT EXISTS
                 (SELECT 1 FROM lesson_materials m WHERE m.object_key=q.object_key)
               AND NOT EXISTS (SELECT 1 FROM assignment_files f WHERE f.object_key=q.object_key)
             ORDER BY q.delete_after LIMIT 1",
        )
        .fetch_optional(pool)
        .await
        .map_err(database_error)?;
        match seconds {
            None => return Ok(RECONCILE),
            Some(s) if s > 0 => return Ok(Duration::from_secs(s as u64).min(RECONCILE)),
            _ => {}
        }
        for drained in 0..100 {
            if !self.cleanup_one(pool).await? {
                // If even the first due row was locked or claimed elsewhere,
                // back off. Otherwise read the next deadline immediately.
                return Ok(if drained == 0 {
                    Duration::from_secs(60)
                } else {
                    Duration::ZERO
                });
            }
        }
        Ok(Duration::from_secs(1))
    }

    pub(super) async fn cleanup_loop(self, pool: PgPool) {
        loop {
            match self.cleanup_pass(&pool).await {
                Ok(Duration::ZERO) => continue,
                Ok(delay) => {
                    let _ = timeout(delay, self.cleanup_changed.notified()).await;
                }
                Err(_) => tokio::time::sleep(Duration::from_secs(60)).await,
            }
        }
    }
}

// Caller holds the course row lock. Count pending writes and deferred removals
// as well as attached files so racing uploads can't bypass either limit.
pub(super) async fn reserve(
    tx: &mut sqlx::PgConnection,
    course: Option<i64>,
    owner: i64,
    size: i64,
    folder: &str,
) -> Result<Key, StatusCode> {
    let mut bytes = [0; 16];
    getrandom::SysRng
        .try_fill_bytes(&mut bytes)
        .map_err(storage_error)?;
    let key = Key::from(format!("{folder}/{:032x}", u128::from_be_bytes(bytes)));
    let saved=sqlx::query(
        "INSERT INTO material_cleanup (object_key,course_id,size_bytes,uploader_id,delete_after)
         SELECT $1,$2,$3,CASE WHEN $2::bigint IS NULL THEN $4::bigint END,NOW()+INTERVAL '15 minutes' FROM (
            SELECT size_bytes FROM lesson_materials m JOIN lessons l ON l.id=m.lesson_id WHERE l.course_id=$2
            UNION ALL SELECT size_bytes FROM assignment_files WHERE course_id=$2 OR ($2 IS NULL AND course_id IS NULL AND uploader_id=$4)
            UNION ALL SELECT size_bytes FROM material_cleanup WHERE course_id=$2 OR ($2 IS NULL AND course_id IS NULL AND uploader_id=$4)
         ) objects HAVING COUNT(*)<200 AND COALESCE(SUM(size_bytes),0)+$3::bigint<=2147483648")
        .bind(key.as_ref()).bind(course).bind(size).bind(owner).execute(tx).await.map_err(database_error)?;
    if saved.rows_affected() == 0 {
        return Err(StatusCode::INSUFFICIENT_STORAGE);
    }
    Ok(key)
}

fn upload_busy(_: tokio::sync::TryAcquireError) -> StatusCode {
    tracing::warn!(code = "busy", "upload capacity reached");
    StatusCode::SERVICE_UNAVAILABLE
}

fn storage_error<E>(_: E) -> StatusCode {
    // Store errors can include object paths and signed URLs.
    tracing::error!(
        kind = std::any::type_name::<E>(),
        "material storage operation failed"
    );
    StatusCode::SERVICE_UNAVAILABLE
}

pub(super) fn content_type(name: &str, homework: bool) -> Result<&'static str, StatusCode> {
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
        Some("png") if homework => Ok("image/png"),
        Some("jpg" | "jpeg") if homework => Ok("image/jpeg"),
        Some("webm") if homework => Ok("audio/webm"),
        Some("m4a") if homework => Ok("audio/mp4"),
        Some("mp3") if homework => Ok("audio/mpeg"),
        Some("wav") if homework => Ok("audio/wav"),
        Some("mp4") if homework => Ok("video/mp4"),
        Some("docx") if homework => {
            Ok("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
        }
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
    match mime {
        "application/pdf" if &head == b"%PDF-" => (),
        "image/jpeg" if head.starts_with(&[0xff, 0xd8, 0xff]) => (),
        "image/png" if &head == b"\x89PNG\r" => (),
        "audio/mpeg" if head.starts_with(b"ID3") || (head[0] == 0xff && head[1] & 0xe0 == 0xe0) => {
        }
        "audio/webm" if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) => (),
        "audio/wav" | "video/mp4" | "audio/mp4" => {
            file.rewind().map_err(storage_error)?;
            let mut bytes = [0; 12];
            file.read_exact(&mut bytes).map_err(|_| INVALID)?;
            if (mime == "audio/wav" && (&bytes[..4] != b"RIFF" || &bytes[8..] != b"WAVE"))
                || (mime != "audio/wav" && &bytes[4..8] != b"ftyp")
            {
                return Err(INVALID);
            }
        }
        _ if mime.starts_with("application/vnd.openxmlformats") => {
            let document = if mime.ends_with(".document") {
                "word/document.xml"
            } else {
                "ppt/presentation.xml"
            };
            if !head.starts_with(b"PK\x03\x04") {
                return Err(INVALID);
            }
            let zip =
                zip::ZipArchive::new(std::io::BufReader::new(&mut file)).map_err(|_| INVALID)?;
            if ["[Content_Types].xml", document, "_rels/.rels"]
                .iter()
                .any(|name| zip.index_for_name(name).is_none())
                || zip.file_names_raw().any(|name| {
                    name.rsplit(|b| *b == b'/')
                        .next()
                        .is_some_and(|n| n.eq_ignore_ascii_case(b"vbaProject.bin"))
                })
            {
                return Err(INVALID);
            }
        }
        _ => return Err(INVALID),
    }
    file.rewind().map_err(storage_error)?;
    Ok(file)
}

async fn receive(
    body: Body,
    mime: &'static str,
    homework: bool,
    limit: u64,
) -> Result<(File, i64, Option<Vec<u8>>), StatusCode> {
    let mut digest = homework.then(Sha256::new);
    let mut file = File::from_std(tempfile::tempfile().map_err(storage_error)?);
    let mut chunks = body.into_data_stream();
    let mut size = 0;
    while let Some(chunk) = timeout(Duration::from_secs(30), chunks.next())
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    {
        let data = chunk.map_err(|_| StatusCode::BAD_REQUEST)?;
        size += data.len() as u64;
        if size > limit {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        if let Some(hash) = &mut digest {
            hash.update(&data);
        }
        file.write_all(&data).await.map_err(storage_error)?;
    }
    file.flush().await.map_err(storage_error)?;
    let file = file.into_std().await;
    let checked = tokio::task::spawn_blocking(move || validate(file, mime))
        .await
        .map_err(storage_error)??;
    Ok((
        File::from_std(checked),
        size as i64,
        digest.map(|h| h.finalize().to_vec()),
    ))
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

pub(super) struct Incoming {
    pub(super) filename: String,
    pub(super) digest: Option<Vec<u8>>,
    pub(super) slot: tokio::sync::OwnedSemaphorePermit,
    pub(super) file: File,
    pub(super) size: i64,
}

pub(super) async fn incoming(
    state: &AppState,
    headers: HeaderMap,
    body: Body,
    kind: UploadKind,
) -> Result<Incoming, StatusCode> {
    let homework = !matches!(kind, UploadKind::Lesson);
    let speaking = matches!(kind, UploadKind::Speaking);
    let limit = if speaking { AUDIO_LIMIT } else { LIMIT };
    let encoded = headers
        .get("x-material-name")
        .and_then(|h| h.to_str().ok())
        .ok_or(INVALID)?;
    let filename = percent_encoding::percent_decode_str(encoded)
        .decode_utf8()
        .map_err(|_| INVALID)?
        .trim()
        .to_owned();
    let mime = content_type(&filename, homework)?;
    if speaking && !mime.starts_with("audio/") {
        return Err(INVALID);
    }
    if headers
        .get(header::CONTENT_LENGTH)
        .and_then(|h| h.to_str().ok()?.parse::<u64>().ok())
        .is_some_and(|s| s > limit)
    {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let slot = state
        .materials
        .slots
        .clone()
        .try_acquire_owned()
        .map_err(upload_busy)?;
    let (file, size, digest) = tokio::time::timeout(
        std::time::Duration::from_secs(900),
        receive(body, mime, homework, limit),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)??;
    Ok(Incoming {
        filename,
        digest,
        slot,
        file,
        size,
    })
}

pub(super) async fn upload(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, lesson)): Path<(i64, i64)>,
    Query(input): Query<Version>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    // Never pin a database connection while receiving or storing a large body.
    let mut tx = lessons::begin(&state.database, &user, course, true).await?;
    draft(&mut tx, course, lesson, input.version).await?;
    tx.commit().await.map_err(database_error)?;
    let Incoming {
        filename,
        slot,
        mut file,
        size,
        ..
    } = incoming(&state, headers, body, UploadKind::Lesson).await?;
    let mut tx = lessons::begin(&state.database, &user, course, true).await?;
    draft(&mut tx, course, lesson, input.version).await?;
    let key = reserve(&mut tx, Some(course), user.id, size, "lessons").await?;
    tx.commit().await.map_err(database_error)?;
    state.materials.reschedule_cleanup();

    // If anything fails after this point the durable reservation reclaims
    // the object. Only a committed attachment can cancel cleanup.
    tokio::spawn(async move {
        let _slot = slot;
        state.materials.store(&mut file, &key, size).await?;
        link(
            &state,
            &user,
            (course, lesson),
            input.version,
            &key,
            filename,
            size,
        )
        .await
    })
    .await
    .map_err(storage_error)?
}

async fn link(
    state: &AppState,
    user: &AuthenticatedUser,
    (course, lesson): (i64, i64),
    version: i64,
    key: &Key,
    filename: String,
    size: i64,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    let mut tx = lessons::begin(&state.database, user, course, true).await?;
    draft(&mut tx, course, lesson, version).await?;
    let linked = sqlx::query(
            "WITH reserved AS (
                DELETE FROM material_cleanup WHERE object_key=$1 AND NOT claimed AND delete_after>NOW() AND size_bytes=$4 RETURNING object_key
             )
             INSERT INTO lesson_materials (lesson_id, object_key, filename, size_bytes)
             SELECT $2, object_key, $3, $4 FROM reserved",
        )
        .bind(key.as_ref())
        .bind(lesson)
        .bind(filename)
        .bind(size)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    if linked.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    bump(&mut tx, lesson).await?;
    let result = lessons::finish(tx, course).await?;
    state.materials.reschedule_cleanup();
    Ok(result)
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
    // Block new downloads immediately but allow authorized requests to open
    // the object before reclaiming it. Storage GET has a shorter timeout.
    let removed=sqlx::query(
        "WITH removed AS (
            DELETE FROM lesson_materials WHERE lesson_id=$1 AND id=$2 RETURNING object_key,size_bytes
         )
         INSERT INTO material_cleanup (object_key, course_id, size_bytes, delete_after)
         SELECT object_key, $3, size_bytes, NOW()+INTERVAL '5 minutes' FROM removed",
    )
    .bind(lesson).bind(id).bind(course)
    .execute(&mut *tx).await.map_err(database_error)?;
    if removed.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    bump(&mut tx, lesson).await?;
    let result = lessons::finish(tx, course).await?;
    state.materials.reschedule_cleanup();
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
    serve(&state.materials, key, name, size).await
}

pub(super) async fn serve(
    storage: &Storage,
    key: String,
    name: String,
    size: i64,
) -> Result<Response, StatusCode> {
    let object = timeout(
        Duration::from_secs(30),
        storage.objects.get(&Key::from(key)),
    )
    .await
    .map_err(storage_error)?
    .map_err(storage_error)?;
    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        utf8_percent_encode(&name, NON_ALPHANUMERIC)
    );
    Response::builder()
        .header(header::CONTENT_TYPE, content_type(&name, true)?)
        .header(header::CONTENT_LENGTH, size)
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CACHE_CONTROL, "private, no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Body::from_stream(object.into_stream()))
        .map_err(storage_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use object_store::memory::InMemory;

    #[sqlx::test]
    async fn cleanup_sleeps_until_due_and_recovers_overdue_work_on_restart(pool: PgPool) {
        let storage = Storage::new(Arc::new(InMemory::new()));
        let empty = storage.cleanup_pass(&pool).await.unwrap();
        assert_eq!(empty, Duration::from_secs(6 * 3600));
        sqlx::query(
            "INSERT INTO material_cleanup(object_key,course_id,size_bytes,delete_after)
             VALUES ('lessons/soon',42,10,NOW()+INTERVAL '5 minutes'),
                    ('assignments/later',42,10,NOW()+INTERVAL '1 hour')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let due = storage.cleanup_pass(&pool).await.unwrap();
        assert!((290..=300).contains(&due.as_secs()));

        // A newly started process has never seen an in-memory notification.
        sqlx::query(
            "UPDATE material_cleanup SET delete_after=NOW() WHERE object_key='lessons/soon'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let restarted = Storage::new(Arc::new(InMemory::new()));
        restarted.cleanup_pass(&pool).await.unwrap();
        let remaining: Vec<String> = sqlx::query_scalar("SELECT object_key FROM material_cleanup")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(remaining, ["assignments/later"]);

        // A committed removal must wake a worker sleeping on a later deadline.
        let worker = tokio::spawn(restarted.clone().cleanup_loop(pool.clone()));
        tokio::time::sleep(Duration::from_millis(100)).await;
        sqlx::query("UPDATE material_cleanup SET delete_after=NOW()")
            .execute(&pool)
            .await
            .unwrap();
        restarted.reschedule_cleanup();
        let result = timeout(Duration::from_secs(5), async {
            loop {
                let empty: bool =
                    sqlx::query_scalar("SELECT NOT EXISTS (SELECT FROM material_cleanup)")
                        .fetch_one(&pool)
                        .await
                        .unwrap();
                if empty {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        })
        .await;
        worker.abort();
        result.expect("worker missed queue change");
    }
}
