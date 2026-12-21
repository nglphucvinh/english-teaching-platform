use super::*;
use accounts::{database_error, lock_session};
use courses::Tx;

#[derive(FromRow)]
struct Event {
    course_id: i64,
    recipient: Option<i64>,
    version: i64,
    cancelled: bool,
}

#[derive(Serialize, FromRow)]
struct Member {
    student_id: i64,
    name: String,
    enrollment_version: i64,
    status: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Register {
    version: i64,
    cancelled: bool,
    students: Vec<Member>,
}

// Lock the occurrence before reading the roster. Its version protects the entire
// register from concurrent corrections, including two first-time submissions.
async fn open<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    id: i64,
) -> Result<(Tx<'a>, Event), StatusCode> {
    calendar::manager(user)?;
    let mut tx = courses::begin(pool).await?;
    lock_session(&mut tx, user).await?;
    let event = sqlx::query_as(
        "SELECT s.course_id,s.student_id AS recipient,e.version,e.status='cancelled' AS cancelled
         FROM calendar_events e JOIN calendar_schedules s ON s.id=e.schedule_id
         JOIN courses c ON c.id=s.course_id
         WHERE e.id=$1 AND c.status='active' AND ($2='admin' OR c.teacher_id=$3)
           AND e.status IN ('completed','cancelled') AND s.kind IN ('lesson','exam','mock_exam','activity')
         FOR SHARE OF c FOR UPDATE OF e",
    )
    .bind(id)
    .bind(&user.role)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    Ok((tx, event))
}

async fn roster(tx: &mut Tx<'_>, id: i64, event: &Event) -> Result<Vec<Member>, StatusCode> {
    sqlx::query_as(
        "SELECT e.student_id,u.display_name || ' · ' || u.email AS name,
                e.version AS enrollment_version,a.status
         FROM enrollments e JOIN app_users u ON u.id=e.student_id
         LEFT JOIN attendance a ON a.event_id=$1 AND a.student_id=e.student_id
         WHERE e.course_id=$2 AND e.status='active' AND u.is_active AND u.role='student'
           AND ($3::bigint IS NULL OR e.student_id=$3)
         ORDER BY u.display_name,e.student_id FOR SHARE OF e,u",
    )
    .bind(id)
    .bind(event.course_id)
    .bind(event.recipient)
    .fetch_all(&mut **tx)
    .await
    .map_err(database_error)
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Register>, StatusCode> {
    let (mut tx, event) = open(&state.database, &user, id).await?;
    let students = roster(&mut tx, id, &event).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Register {
        version: event.version,
        cancelled: event.cancelled,
        students,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Changes {
    version: i64,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    student_id: i64,
    enrollment_version: i64,
    status: String,
}

pub(super) async fn save(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<Changes>,
) -> Result<Json<i64>, StatusCode> {
    let (mut tx, event) = open(&state.database, &user, id).await?;
    if input.version != event.version {
        return Err(StatusCode::CONFLICT);
    }
    let mut eligible: std::collections::HashMap<_, _> = roster(&mut tx, id, &event)
        .await?
        .into_iter()
        .map(|s| (s.student_id, s.enrollment_version))
        .collect();
    if input.entries.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    for entry in input.entries {
        if eligible.remove(&entry.student_id) != Some(entry.enrollment_version) {
            return Err(StatusCode::CONFLICT);
        }
        let valid = match entry.status.as_str() {
            "unmarked" | "cancelled_by_student" => true,
            "cancelled_by_teacher" => event.cancelled,
            "present" | "late" | "absent" | "excused" => !event.cancelled,
            _ => false,
        };
        if !valid {
            return Err(StatusCode::BAD_REQUEST);
        }
        if entry.status == "unmarked" {
            sqlx::query("DELETE FROM attendance WHERE event_id=$1 AND student_id=$2")
                .bind(id)
                .bind(entry.student_id)
                .execute(&mut *tx)
                .await
                .map_err(database_error)?;
        } else {
            sqlx::query(
                "INSERT INTO attendance(event_id,course_id,student_id,status,recorded_by)
                 VALUES($1,$2,$3,$4,$5) ON CONFLICT(event_id,student_id) DO UPDATE
                 SET status=EXCLUDED.status,recorded_by=EXCLUDED.recorded_by,updated_at=NOW()",
            )
            .bind(id)
            .bind(event.course_id)
            .bind(entry.student_id)
            .bind(entry.status)
            .bind(user.id)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        }
    }
    let version = sqlx::query_scalar(
        "UPDATE calendar_events SET version=version+1,updated_by=$2,updated_at=NOW()
         WHERE id=$1 RETURNING version",
    )
    .bind(id)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(version))
}
