use super::*;
use axum::extract::Query;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Upload {
    assignment_id: Option<i64>,
}

async fn check<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    course: i64,
    assignment: Option<i64>,
    exclusive: bool,
) -> Result<Tx<'a>, StatusCode> {
    let mut tx = access(pool, user, course, true, exclusive).await?;
    match (user.role.as_str(), assignment) {
        ("teacher", None) => (),
        ("student", Some(id)) => {
            visible(&mut tx, course, id, Some(user.id)).await?;
            let allowed: bool = sqlx::query_scalar(
                "SELECT COALESCE((SELECT revision_requested FROM assignment_attempts
                 WHERE assignment_id=$1 AND student_id=$2 ORDER BY attempt DESC LIMIT 1),true)",
            )
            .bind(id)
            .bind(user.id)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
            if !allowed {
                return Err(StatusCode::CONFLICT);
            }
        }
        _ => return Err(StatusCode::FORBIDDEN),
    }
    Ok(tx)
}

pub(crate) async fn upload(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    Query(input): Query<Upload>,
    headers: HeaderMap,
    body: Body,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    let assignment = input.assignment_id;
    check(&state.database, &user, course, assignment, false)
        .await?
        .commit()
        .await
        .map_err(database_error)?;
    let materials::Incoming {
        mut file,
        filename,
        size,
        slot,
    } = materials::incoming(&state, headers, body, true).await?;
    let mut tx = check(&state.database, &user, course, assignment, true).await?;
    // Bound a student's share of the course budget, including unclaimed uploads.
    if assignment.is_some() {
        let fits:bool=sqlx::query_scalar(
            "SELECT count(*)<40 AND COALESCE(sum(size_bytes),0)+$3::bigint<=419430400 FROM (
               SELECT size_bytes FROM assignment_files WHERE course_id=$1 AND uploader_id=$2
               UNION ALL SELECT size_bytes FROM material_cleanup WHERE course_id=$1 AND uploader_id=$2
             ) files")
            .bind(course).bind(user.id).bind(size).fetch_one(&mut *tx).await.map_err(database_error)?;
        if !fits {
            return Err(StatusCode::INSUFFICIENT_STORAGE);
        }
    }
    let key = materials::reserve(&mut tx, course, size, "assignments").await?;
    sqlx::query("UPDATE material_cleanup SET uploader_id=$2,assignment_id=$3 WHERE object_key=$1")
        .bind(key.as_ref())
        .bind(user.id)
        .bind(assignment)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;

    // Only a completed upload gets a filename. No connection is held during I/O.
    // Finish (or abort) multipart uploads even if the client disconnects.
    let storage = state.materials.clone();
    let destination = key.clone();
    tokio::spawn(async move {
        let _slot = slot;
        storage.store(&mut file, &destination, size).await
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)??;
    let mut tx = check(&state.database, &user, course, assignment, false).await?;
    let id = sqlx::query_scalar(
        "UPDATE material_cleanup SET filename=$2,delete_after=NOW()+INTERVAL '1 hour'
         WHERE object_key=$1 AND NOT claimed RETURNING upload_id",
    )
    .bind(key.as_ref())
    .bind(filename)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

pub(super) async fn link(
    conn: &mut PgConnection,
    owner: i64,
    course: i64,
    assignment: Option<i64>,
    file: Option<i64>,
) -> Result<(), StatusCode> {
    let Some(id) = file else {
        return Ok(());
    };
    let linked = sqlx::query(
        "WITH ready AS (
           DELETE FROM material_cleanup WHERE upload_id=$1 AND course_id=$2 AND uploader_id=$3
            AND assignment_id IS NOT DISTINCT FROM $4 AND filename IS NOT NULL
            AND NOT claimed AND delete_after>clock_timestamp()
           RETURNING upload_id,course_id,uploader_id,filename,object_key,size_bytes)
         INSERT INTO assignment_files(id,course_id,uploader_id,filename,object_key,size_bytes)
         SELECT * FROM ready",
    )
    .bind(id)
    .bind(course)
    .bind(owner)
    .bind(assignment)
    .execute(conn)
    .await
    .map_err(database_error)?;
    if linked.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    Ok(())
}

pub(crate) async fn download(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
) -> Result<Response, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let (key,name,size):(String,String,i64)=sqlx::query_as(
        "SELECT f.object_key,f.filename,f.size_bytes FROM assignment_files f
         WHERE f.course_id=$1 AND f.id=$2 AND ($3 OR EXISTS (
           SELECT 1 FROM assignments a WHERE a.resource_id=f.id AND a.course_id=$1
             AND (a.student_id IS NULL OR a.student_id=$4))
           OR EXISTS (SELECT 1 FROM assignment_attempts t WHERE t.file_id=f.id AND t.student_id=$4))")
        .bind(course).bind(id).bind(user.role=="teacher").bind(user.id)
        .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(database_error)?;
    materials::serve(&state.materials, key, name, size).await
}
