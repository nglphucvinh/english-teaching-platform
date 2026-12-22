// Only part PUTs are delegated to the browser. Object keys, multipart IDs,
// quotas, completion and publication stay under API control.
use super::*;
use axum::http::Method;
use object_store::{
    multipart::{MultipartStore, PartId},
    signer::{SignedUrlOptions, Signer},
};

const PART: u64 = 8 * 1024 * 1024;
const URL_TTL: Duration = Duration::from_secs(900);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Start {
    filename: String,
    size: u64,
    version: i64,
}

#[derive(Serialize)]
pub(crate) struct Plan {
    key: String,
    part_size: u64,
    urls: Vec<String>,
}

pub(crate) async fn start(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, lesson)): Path<(i64, i64)>,
    Json(input): Json<Start>,
) -> Result<Json<Option<Plan>>, StatusCode> {
    let mut tx = lessons::begin(&state.database, &user, course, true).await?;
    draft(&mut tx, course, lesson, input.version).await?;
    let Some(s3) = &state.materials.direct else {
        return Ok(Json(None));
    };
    let name = input.filename.trim();
    content_type(name, false)?;
    if !(1..=LIMIT).contains(&input.size) {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let key = reserve(&mut tx, course, input.size as i64, "lessons").await?;
    tx.commit().await.map_err(database_error)?;
    state.materials.reschedule_cleanup();

    let upload = timeout(Duration::from_secs(30), s3.create_multipart(&key))
        .await
        .map_err(storage_error)?
        .map_err(storage_error)?;
    let mut urls = Vec::new();
    for n in 1..=input.size.div_ceil(PART) {
        let opts = SignedUrlOptions::new()
            .with_query([("partNumber", n.to_string()), ("uploadId", upload.clone())]);
        let url = s3
            .signed_url_opts(Method::PUT, &key, URL_TTL, &opts)
            .await
            .map_err(storage_error)?;
        urls.push(url.to_string());
    }
    sqlx::query(
        "INSERT INTO lesson_uploads (object_key,lesson_id,owner_id,version,filename,upload_id)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(key.as_ref())
    .bind(lesson)
    .bind(user.id)
    .bind(input.version)
    .bind(name)
    .bind(upload)
    .execute(&state.database)
    .await
    .map_err(database_error)?;
    Ok(Json(Some(Plan {
        key: key.to_string(),
        part_size: PART,
        urls,
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Complete {
    key: String,
    etags: Vec<String>,
}

#[derive(FromRow)]
struct Pending {
    upload_id: String,
    version: i64,
    filename: String,
    size_bytes: i64,
}

pub(crate) async fn complete(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, lesson)): Path<(i64, i64)>,
    Json(input): Json<Complete>,
) -> Result<Json<Vec<Lesson>>, StatusCode> {
    let mut tx = lessons::begin(&state.database, &user, course, true).await?;
    let s3 = state
        .materials
        .direct
        .clone()
        .ok_or(StatusCode::NOT_FOUND)?;
    let pending: Pending = sqlx::query_as(
        "SELECT u.upload_id,u.version,u.filename,q.size_bytes
         FROM lesson_uploads u JOIN material_cleanup q USING(object_key)
         WHERE q.object_key=$1 AND q.course_id=$2 AND u.lesson_id=$3 AND u.owner_id=$4
           AND NOT u.finishing AND NOT q.claimed AND q.delete_after>NOW()
         FOR UPDATE OF u,q",
    )
    .bind(&input.key)
    .bind(course)
    .bind(lesson)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    draft(&mut tx, course, lesson, pending.version).await?;
    if input.etags.len() != (pending.size_bytes as u64).div_ceil(PART) as usize
        || input.etags.iter().any(|t| {
            t.is_empty()
                || t.len() > 128
                || !t
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'"' | b'-' | b'_'))
        })
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let slot = state
        .materials
        .slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    // Claim exactly once. Keep cleanup away until after the bounded storage work.
    sqlx::query("UPDATE lesson_uploads SET finishing=true WHERE object_key=$1")
        .bind(&input.key)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    sqlx::query(
        "UPDATE material_cleanup SET delete_after=NOW()+INTERVAL '15 minutes' WHERE object_key=$1",
    )
    .bind(&input.key)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    state.materials.reschedule_cleanup();

    tokio::spawn(async move {
        let _slot = slot;
        let key = Key::from(input.key);
        let parts = input
            .etags
            .into_iter()
            .map(|content_id| PartId { content_id })
            .collect();
        let mime = content_type(&pending.filename, false)?;
        let size = pending.size_bytes;
        timeout(Duration::from_secs(600), async {
            s3.complete_multipart(&key, &pending.upload_id, parts)
                .await
                .map_err(storage_error)?;
            let object = s3.get(&key).await.map_err(storage_error)?;
            if object.meta.size != size as u64 {
                return Err(INVALID);
            }
            // Run the same bounded, on-disk format inspection as proxied uploads.
            let (_, actual, _) = receive(
                Body::from_stream(object.into_stream()),
                mime,
                false,
                size as u64,
            )
            .await?;
            if actual != size {
                return Err(INVALID);
            }
            Ok(())
        })
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)??;
        link(
            &state,
            &user,
            (course, lesson),
            pending.version,
            &key,
            pending.filename,
            size,
        )
        .await
    })
    .await
    .map_err(storage_error)?
}
