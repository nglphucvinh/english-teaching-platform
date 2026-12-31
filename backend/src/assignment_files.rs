use super::*;
use axum::extract::Query;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Upload {
    assignment_id: Option<i64>,
    #[serde(default)]
    speaking: bool,
}

async fn check<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    course: Option<i64>,
    assignment: Option<i64>,
    exclusive: bool,
) -> Result<(Tx<'a>, bool), StatusCode> {
    let mut tx = courses::workspace_access(pool, user, course, true, exclusive).await?;
    let Some(course) = course else {
        if assignment.is_some() {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        return Ok((tx, true));
    };
    let speaking = match (user.role.as_str(), assignment) {
        ("teacher", None) => false,
        ("student", Some(id)) => visible(&mut tx, course, id, Some(user.id)).await?,
        _ => return Err(StatusCode::FORBIDDEN),
    };
    Ok((tx, speaking))
}

pub(crate) async fn upload(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(courses::WorkspacePath { course }): Path<courses::WorkspacePath>,
    Query(input): Query<Upload>,
    headers: HeaderMap,
    body: Body,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    let assignment = input.assignment_id;
    let (initial, speaking) = check(&state.database, &user, course, assignment, false).await?;
    initial.commit().await.map_err(database_error)?;
    let upload_key = creation_key(&headers)?.to_owned();
    let materials::Incoming {
        digest,
        mut file,
        filename,
        size,
        slot,
    } = materials::incoming(
        &state,
        headers,
        body,
        if speaking || input.speaking {
            materials::UploadKind::Speaking
        } else {
            materials::UploadKind::Homework
        },
    )
    .await?;
    let (mut tx, _) = check(&state.database, &user, course, assignment, true).await?;
    // The course lock protects this lookup and quota reservation. An in-flight
    // copy is retryable, and a completed copy consumes no additional quota.
    let prior: Option<(i64, bool, Option<String>)> = sqlx::query_as(
        "SELECT upload_id, (assignment_id IS NOT DISTINCT FROM $4) AND content_digest=$5, filename
         FROM material_cleanup WHERE course_id IS NOT DISTINCT FROM $1 AND uploader_id=$2 AND upload_key=$3
         AND NOT claimed AND delete_after>clock_timestamp()
         UNION ALL
         SELECT id, (assignment_id IS NOT DISTINCT FROM $4) AND content_digest=$5, filename
         FROM assignment_files WHERE course_id IS NOT DISTINCT FROM $1 AND uploader_id=$2 AND upload_key=$3",
    )
    .bind(course)
    .bind(user.id)
    .bind(&upload_key)
    .bind(assignment)
    .bind(&digest)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    if let Some((id, same, stored)) = prior {
        return match stored {
            None => {
                tracing::warn!(code = "in_progress", "assignment upload pending");
                Err(StatusCode::SERVICE_UNAVAILABLE)
            }
            Some(name) if same && name == filename => Ok((StatusCode::CREATED, Json(id))),
            _ => Err(StatusCode::CONFLICT),
        };
    }
    if let Some(id) = assignment {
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
    let key = materials::reserve(&mut tx, course, user.id, size, "assignments").await?;
    sqlx::query("UPDATE material_cleanup SET uploader_id=$2,assignment_id=$3,upload_key=$4,content_digest=$5 WHERE object_key=$1")
        .bind(key.as_ref())
        .bind(user.id)
        .bind(assignment)
        .bind(upload_key)
        .bind(digest)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    state.materials.reschedule_cleanup();

    // Only a completed upload gets a filename. No connection is held during I/O.
    // Finish (or abort) multipart uploads even if the client disconnects.
    tokio::spawn(async move {
        let _slot=slot;
        if let Err(error)=state.materials.store(&mut file,&key,size).await {
            sqlx::query("UPDATE material_cleanup SET upload_key=NULL,delete_after=NOW() WHERE object_key=$1")
                .bind(key.as_ref()).execute(&state.database).await.map_err(database_error)?;
            state.materials.reschedule_cleanup();
            return Err(error);
        }
        let (mut tx,_)=check(&state.database,&user,course,assignment,false).await?;
        let id=sqlx::query_scalar(
            "UPDATE material_cleanup SET filename=$2,delete_after=NOW()+INTERVAL '1 hour'
             WHERE object_key=$1 AND NOT claimed RETURNING upload_id"
        ).bind(key.as_ref()).bind(filename).fetch_optional(&mut *tx)
        .await.map_err(database_error)?.ok_or(StatusCode::CONFLICT)?;
        tx.commit().await.map_err(database_error)?;
        state.materials.reschedule_cleanup();
        Ok((StatusCode::CREATED,Json(id)))
    }).await.map_err(|_| {
        tracing::error!("assignment upload task failed");
        StatusCode::SERVICE_UNAVAILABLE
    })?
}

pub(crate) async fn link(
    conn: &mut PgConnection,
    owner: i64,
    course: Option<i64>,
    assignment: Option<i64>,
    file: Option<i64>,
) -> Result<(), StatusCode> {
    let Some(id) = file else {
        return Ok(());
    };
    let linked = sqlx::query(
        "WITH ready AS (
           DELETE FROM material_cleanup WHERE upload_id=$1 AND course_id IS NOT DISTINCT FROM $2 AND uploader_id=$3
            AND assignment_id IS NOT DISTINCT FROM $4 AND filename IS NOT NULL
            AND NOT claimed AND delete_after>clock_timestamp()
           RETURNING upload_id,course_id,uploader_id,filename,object_key,size_bytes,assignment_id,upload_key,content_digest)
         INSERT INTO assignment_files(id,course_id,uploader_id,filename,object_key,size_bytes,assignment_id,upload_key,content_digest)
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
    Path(courses::ItemPath { course, id }): Path<courses::ItemPath>,
) -> Result<Response, StatusCode> {
    let mut tx = courses::workspace_access(&state.database, &user, course, false, false).await?;
    let (key, name, size): (String, String, i64) = sqlx::query_as(
        "SELECT f.object_key,CASE WHEN r.file_id IS NOT NULL AND NOT $3
         THEN 'recording.' || reverse(split_part(reverse(f.filename),'.',1)) ELSE f.filename END,
         f.size_bytes FROM assignment_files f
         LEFT JOIN speaking_reviews r ON r.file_id=f.id
         WHERE f.course_id IS NOT DISTINCT FROM $1 AND f.id=$2 AND CASE
         WHEN f.course_id IS NULL THEN r.private_owner=$4
         WHEN r.file_id IS NOT NULL THEN
           EXISTS (SELECT 1 FROM enrollments e JOIN app_users u ON u.id=e.student_id
              WHERE e.course_id=$1 AND e.student_id=r.student_id AND e.status='active' AND u.is_active
              AND (r.teacher_id=$4 OR (r.student_id=$4 AND
                (r.permission_requested OR r.released IS NOT NULL))))
         ELSE ($3 OR EXISTS (
           SELECT 1 FROM assignments a WHERE a.resource_id=f.id AND a.course_id=$1
             AND (a.student_id IS NULL OR a.student_id=$4))
           OR EXISTS (SELECT 1 FROM assignment_attempts t WHERE t.file_id=f.id AND t.student_id=$4
             AND f.uploader_id=$4 AND t.assignment_id=f.assignment_id)) END",
    )
    .bind(course)
        .bind(id)
        .bind(user.role=="teacher",
    )
        .bind(user.id)
    .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?.ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(database_error)?;
    materials::serve(&state.materials, key, name, size).await
}
