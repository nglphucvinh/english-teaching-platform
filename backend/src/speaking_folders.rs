//! Teacher Tools only. All writers take the same private workspace reservation
//! as review creation and removal before checking ownership and membership.
use super::*;

pub(super) async fn list(
    db: &mut sqlx::PgConnection,
    teacher: i64,
) -> Result<Vec<Value>, StatusCode> {
    sqlx::query_scalar(
        "SELECT to_jsonb(f)-'teacher_id' FROM speaking_folder_status f
         WHERE teacher_id=$1 ORDER BY lower(name),id",
    )
    .bind(teacher)
    .fetch_all(db)
    .await
    .map_err(database_error)
}

pub(super) async fn check(
    db: &mut sqlx::PgConnection,
    teacher: i64,
    id: i64,
) -> Result<(), StatusCode> {
    sqlx::query_scalar::<_, bool>(
        "SELECT true FROM speaking_review_folders WHERE id=$1 AND teacher_id=$2",
    )
    .bind(id)
    .bind(teacher)
    .fetch_optional(db)
    .await
    .map_err(database_error)?
    .map(|_| ())
    .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Name {
    name: String,
    revision: Option<i64>,
    reviews: Option<Vec<ReviewVersion>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewVersion {
    id: i64,
    version: i64,
}

fn name_error(error: sqlx::Error) -> StatusCode {
    if error
        .as_database_error()
        .is_some_and(|e| e.is_unique_violation() || e.is_check_violation())
    {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        database_error(error)
    }
}

pub(crate) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(input): Json<Name>,
) -> Result<Json<Value>, StatusCode> {
    save_name(&state, &user, None, input).await
}

pub(crate) async fn rename(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<Name>,
) -> Result<Json<Value>, StatusCode> {
    save_name(&state, &user, Some(id), input).await
}

async fn save_name(
    state: &AppState,
    user: &AuthenticatedUser,
    id: Option<i64>,
    input: Name,
) -> Result<Json<Value>, StatusCode> {
    let mut tx = access(&state.database, user, None, true, true).await?;
    let name = input.name.trim();
    if name.is_empty()
        || name.chars().any(char::is_control)
        || !valid(name, 60)
        || id.is_some() != input.revision.is_some()
        || (id.is_some() && input.reviews.is_some())
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let id = if let Some(id) = id {
        check(&mut tx, user.id, id).await?;
        sqlx::query_scalar(
            "UPDATE speaking_review_folders SET name=$1,revision=revision+1
             WHERE id=$2 AND teacher_id=$3 AND revision=$4 RETURNING id",
        )
        .bind(name)
        .bind(id)
        .bind(user.id)
        .bind(input.revision)
        .fetch_optional(&mut *tx)
        .await
        .map_err(name_error)?
        .ok_or(StatusCode::CONFLICT)?
    } else {
        sqlx::query_scalar::<_, i64>(
            "INSERT INTO speaking_review_folders (teacher_id,name) VALUES ($1,$2) RETURNING id",
        )
        .bind(user.id)
        .bind(name)
        .fetch_one(&mut *tx)
        .await
        .map_err(name_error)?
    };
    // A first move can create its destination. Roll both changes back on conflict.
    if let Some(reviews) = input.reviews {
        let moves = reviews
            .into_iter()
            .map(|r| Placement {
                id: r.id,
                version: r.version,
                destination: id,
            })
            .collect::<Vec<_>>();
        apply_moves(&mut tx, user.id, &moves).await?;
    }
    let folder = sqlx::query_scalar(
        "SELECT to_jsonb(f)-'teacher_id' FROM speaking_folder_status f
         WHERE teacher_id=$1 AND id=$2",
    )
    .bind(user.id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(folder))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Placement {
    id: i64,
    version: i64,
    // Zero is the explicit Ungrouped destination. Omission is invalid.
    destination: i64,
}

pub(crate) async fn relocate(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(moves): Json<Vec<Placement>>,
) -> Result<Json<i64>, StatusCode> {
    let mut tx = access(&state.database, &user, None, true, true).await?;
    let count = apply_moves(&mut tx, user.id, &moves).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(count))
}

async fn apply_moves(
    db: &mut sqlx::PgConnection,
    teacher: i64,
    moves: &[Placement],
) -> Result<i64, StatusCode> {
    let mut seen = std::collections::HashSet::new();
    if moves.is_empty()
        || moves
            .iter()
            .any(|m| m.destination < 0 || !seen.insert(m.id))
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    // One atomic statement for drag, picker, bulk move and multi-origin Undo.
    // Abort the transaction if even one item changed or is outside this workspace.
    // Validate even unchanged placements. Only real moves advance a version,
    // so including a review already at the destination cannot break its Undo.
    let count = sqlx::query_scalar::<_, i64>(
        "WITH valid AS (
            SELECT r.file_id, NULLIF(m.dest,0) AS destination,
                   r.folder_id IS DISTINCT FROM NULLIF(m.dest,0) AS changed
            FROM unnest($2::bigint[],$3::bigint[],$4::bigint[]) AS m(id,version,dest)
            JOIN speaking_reviews r ON r.file_id=m.id
            WHERE r.private_owner=$1 AND r.folder_version=m.version
              AND (m.dest=0 OR EXISTS (SELECT 1 FROM speaking_review_folders f
                   WHERE f.id=m.dest AND f.teacher_id=$1))
            FOR UPDATE OF r
         ), moved AS (
            UPDATE speaking_reviews r SET folder_id=v.destination, folder_version=r.folder_version+1
            FROM valid v WHERE r.file_id=v.file_id AND v.changed RETURNING r.file_id
         )
         SELECT (SELECT count(*) FROM moved) + (SELECT count(*) FROM valid WHERE NOT changed)",
    )
    .bind(teacher)
    .bind(moves.iter().map(|m| m.id).collect::<Vec<_>>())
    .bind(moves.iter().map(|m| m.version).collect::<Vec<_>>())
    .bind(moves.iter().map(|m| m.destination).collect::<Vec<_>>())
    .fetch_one(db)
    .await
    .map_err(database_error)?;
    if count as usize != moves.len() {
        return Err(StatusCode::CONFLICT);
    }
    Ok(count)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Removal {
    stamp: String,
    delete_reviews: bool,
}

pub(crate) async fn remove(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(input): Query<Removal>,
) -> Result<Json<i64>, StatusCode> {
    let mut tx = access(&state.database, &user, None, true, true).await?;
    check(&mut tx, user.id, id).await?;
    let ids:Vec<i64>=sqlx::query_scalar(
        "SELECT file_id FROM speaking_reviews WHERE folder_id=$1 AND private_owner=$2 ORDER BY file_id FOR UPDATE"
    ).bind(id).bind(user.id).fetch_all(&mut *tx).await.map_err(database_error)?;
    // A separate statement sees commits that the row locks had to wait for.
    let (stamp, busy): (String, bool) = sqlx::query_as(
        "SELECT stamp,busy FROM speaking_folder_status WHERE id=$1 AND teacher_id=$2",
    )
    .bind(id)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if stamp != input.stamp || (input.delete_reviews && busy) {
        return Err(StatusCode::CONFLICT);
    }
    if input.delete_reviews {
        remove_recordings(&mut tx, &ids).await?;
    } else {
        sqlx::query(
            "UPDATE speaking_reviews SET folder_id=NULL,folder_version=folder_version+1
             WHERE folder_id=$1 AND private_owner=$2",
        )
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    }
    sqlx::query("DELETE FROM speaking_review_folders WHERE teacher_id=$1 AND id=$2")
        .bind(user.id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    if input.delete_reviews {
        state.materials.reschedule_cleanup();
    }
    Ok(Json(id))
}
