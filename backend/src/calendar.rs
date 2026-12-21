use super::*;
use accounts::{database_error, lock_session};
use axum::extract::Query;
use sqlx::PgConnection;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Window {
    from: i64,
    to: i64,
}

#[derive(Serialize, FromRow)]
struct Course {
    id: i64,
    title: String,
    teacher: String,
}

#[derive(Serialize, FromRow)]
struct Event {
    id: i64,
    course_id: i64,
    course: String,
    title: String,
    kind: String,
    starts_at: i64,
    ends_at: Option<i64>,
    recipient: Option<String>,
    location: String,
    notes: String,
    meet_url: Option<String>,
    reminder_minutes: Option<i32>,
    status: String,
    version: i64,
    editable: bool,
    attendance_available: bool,
    occurrence: i32,
    occurrences: i32,
}

#[derive(Serialize)]
pub(super) struct Calendar {
    courses: Vec<Course>,
    events: Vec<Event>,
}

// Keep the visible window bounded and use half-open intervals. Assignment
// deadlines are read directly so enrollment and due-date changes take effect.
pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Query(window): Query<Window>,
) -> Result<Json<Calendar>, StatusCode> {
    if !(0..=MAX_TIME).contains(&window.from)
        || window.to <= window.from
        || window.to > MAX_TIME
        || window.to - window.from > 42 * 86400
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let courses = sqlx::query_as(
        "SELECT c.id,c.title,u.display_name AS teacher FROM courses c
         JOIN app_users u ON u.id=c.teacher_id WHERE c.status='active'
           AND ($1='admin' OR ($1='teacher' AND c.teacher_id=$2))
         ORDER BY c.title,c.id",
    )
    .bind(&user.role)
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let events=sqlx::query_as(
        "WITH visible AS (
           SELECT c.id,c.title,c.status FROM courses c WHERE c.status IN ('active','completed')
             AND ($1='admin' OR ($1='teacher' AND c.teacher_id=$2)
               OR ($1='student' AND EXISTS (
                 SELECT 1 FROM enrollments e WHERE e.student_id=$2 AND e.course_id=c.id AND e.status='active')))
         )
         SELECT e.id,c.id AS course_id,c.title AS course,s.title,s.kind,
            extract(epoch FROM e.starts_at)::bigint AS starts_at,extract(epoch FROM e.ends_at)::bigint AS ends_at,
            CASE WHEN $1<>'student' THEN u.display_name || ' · ' || u.email END AS recipient,
            s.location,s.notes,
            CASE WHEN c.status='active' AND e.status IN ('scheduled','rescheduled') THEN s.meet_url END AS meet_url,
            s.reminder_minutes,e.status,e.version,($1<>'student' AND c.status='active'
                AND e.status IN ('scheduled','rescheduled')) AS editable,
            ($1<>'student' AND c.status='active' AND e.status IN ('completed','cancelled')
                AND s.kind IN ('lesson','exam','mock_exam','activity')) AS attendance_available,
            e.occurrence,s.occurrences
         FROM visible c JOIN calendar_schedules s ON s.course_id=c.id
         JOIN calendar_events e ON e.schedule_id=s.id LEFT JOIN app_users u ON u.id=s.student_id
         WHERE ($1<>'student' OR s.student_id IS NULL OR s.student_id=$2)
           AND e.starts_at<to_timestamp($4) AND e.ends_at>to_timestamp($3)
           AND e.starts_at>=to_timestamp($3)-INTERVAL '24 hours'
         UNION ALL
         SELECT -a.id,c.id,c.title,a.title,'assignment',extract(epoch FROM a.due_at)::bigint,NULL,
            CASE WHEN $1='teacher' THEN u.display_name || ' · ' || u.email END,
            '','',NULL,
            CASE WHEN $1='teacher' OR COALESCE((
                SELECT t.revision_requested FROM assignment_attempts t
                WHERE t.assignment_id=a.id AND t.student_id=$2 ORDER BY t.attempt DESC LIMIT 1
            ), true) THEN 1440 END,
            'due',0,false,false,1,1
         FROM visible c JOIN assignments a ON a.course_id=c.id LEFT JOIN app_users u ON u.id=a.student_id
         WHERE ($1='teacher' OR ($1='student' AND (a.student_id IS NULL OR a.student_id=$2)))
           AND a.due_at>=to_timestamp($3) AND a.due_at<to_timestamp($4)
         ORDER BY starts_at,kind,id"
    ).bind(&user.role).bind(user.id).bind(window.from as f64).bind(window.to as f64)
    .fetch_all(&mut *tx).await.map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Calendar { courses, events }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Schedule {
    course_id: i64,
    student_id: Option<i64>,
    kind: String,
    title: String,
    starts_at: i64,
    duration_minutes: i32,
    #[serde(default)]
    location: String,
    #[serde(default)]
    notes: String,
    meet_url: Option<String>,
    reminder_minutes: Option<i32>,
    occurrences: i32,
    time_zone: String,
}

const MAX_TIME: i64 = 253402300799;

fn valid_meet(url: &str) -> bool {
    let Some(code) = url.strip_prefix("https://meet.google.com/") else {
        return false;
    };
    code.len() == 12
        && code.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 3 | 8) {
                b == b'-'
            } else {
                b.is_ascii_lowercase()
            }
        })
}

fn valid_slot(start: i64, duration: i32) -> bool {
    (1..=1440).contains(&duration) && (1..=MAX_TIME - i64::from(duration) * 60).contains(&start)
}

impl Schedule {
    fn validate(&mut self) -> Result<(), StatusCode> {
        self.title = self.title.trim().to_owned();
        self.location = self.location.trim().to_owned();
        self.notes = self.notes.trim().to_owned();
        if self.title.is_empty()
            || self.title.chars().count() > 200
            || self.location.chars().count() > 300
            || self.notes.chars().count() > 4000
            || self.time_zone.len() > 100
            || [&self.title, &self.notes, &self.location, &self.time_zone]
                .iter()
                .any(|s| s.contains('\0'))
            || !matches!(
                self.kind.as_str(),
                "lesson"
                    | "exam"
                    | "mock_exam"
                    | "homework"
                    | "activity"
                    | "availability"
                    | "break"
            )
            || !valid_slot(self.starts_at, self.duration_minutes)
            || !(1..=104).contains(&self.occurrences)
            || (self.occurrences > 1 && self.kind != "lesson")
            || self
                .reminder_minutes
                .is_some_and(|m| !(1..=10080).contains(&m))
            || self.meet_url.as_deref().is_some_and(|url| {
                self.kind != "lesson" || self.student_id.is_none() || !valid_meet(url)
            })
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(())
    }
}

pub(super) fn manager(user: &AuthenticatedUser) -> Result<(), StatusCode> {
    match user.role.as_str() {
        "teacher" | "admin" => Ok(()),
        _ => Err(StatusCode::FORBIDDEN),
    }
}

async fn eligible(
    conn: &mut PgConnection,
    course: i64,
    student: Option<i64>,
) -> Result<(), StatusCode> {
    if let Some(id) = student {
        sqlx::query(
            "SELECT 1 FROM enrollments e JOIN app_users u ON e.student_id=u.id
          WHERE e.course_id=$1 AND e.student_id=$2 AND e.status='active'
          AND u.is_active AND u.role='student' FOR SHARE OF e,u",
        )
        .bind(course)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    }
    Ok(())
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(mut input): Json<Schedule>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    manager(&user)?;
    let key = creation_key(&headers)?;
    input.validate()?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    sqlx::query(
        "SELECT 1 FROM courses WHERE id=$1 AND ($2='admin' OR teacher_id=$3)
        AND status='active' FOR SHARE",
    )
    .bind(input.course_id)
    .bind(&user.role)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    eligible(&mut tx, input.course_id, input.student_id).await?;
    sqlx::query("SELECT 1 FROM pg_timezone_names WHERE name=$1")
        .bind(&input.time_zone)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::BAD_REQUEST)?;

    // An identical retry returns the immutable schedule ID. It must not
    // recreate cancelled occurrences or undo later edits.
    let inserted:Option<i64>=sqlx::query_scalar(
        "INSERT INTO calendar_schedules(course_id,student_id,created_by,creation_key,title,kind,
            location,notes,meet_url,reminder_minutes,time_zone,first_start,duration_minutes,occurrences)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,to_timestamp($12),$13,$14)
         ON CONFLICT (created_by,creation_key) DO NOTHING RETURNING id")
        .bind(input.course_id).bind(input.student_id).bind(user.id).bind(key)
        .bind(&input.title).bind(&input.kind).bind(&input.location).bind(&input.notes)
        .bind(&input.meet_url).bind(input.reminder_minutes).bind(&input.time_zone)
        .bind(input.starts_at as f64).bind(input.duration_minutes).bind(input.occurrences)
        .fetch_optional(&mut *tx).await.map_err(database_error)?;
    let id = if let Some(id) = inserted {
        // Add weeks in local wall time, then convert each occurrence back to UTC.
        // Reject the entire series if a local time disappears in a DST gap.
        let saved=sqlx::query(
            "WITH slots AS (
                SELECT s.*,n,(first_start AT TIME ZONE time_zone)+(n-1)*INTERVAL '7 days' AS local_start
                FROM calendar_schedules s CROSS JOIN LATERAL generate_series(1,occurrences) AS n
                WHERE s.id=$1
             ), times AS (
                SELECT *,CASE WHEN n=1 THEN first_start ELSE local_start AT TIME ZONE time_zone END AS start_time
                FROM slots
             )
             INSERT INTO calendar_events(schedule_id,occurrence,starts_at,ends_at,updated_by)
             SELECT id,n,start_time,start_time+duration_minutes*INTERVAL '1 minute',created_by
             FROM times WHERE (start_time AT TIME ZONE time_zone)=local_start
                AND start_time+duration_minutes*INTERVAL '1 minute'<=to_timestamp($2)")
            .bind(id).bind(MAX_TIME as f64).execute(&mut *tx).await.map_err(database_error)?;
        if saved.rows_affected() != input.occurrences as u64 {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        id
    } else {
        sqlx::query_scalar(
            "SELECT id FROM calendar_schedules WHERE course_id=$1 AND student_id IS NOT DISTINCT FROM $2
             AND created_by=$3 AND creation_key=$4 AND title=$5 AND kind=$6 AND location=$7
             AND notes=$8 AND meet_url IS NOT DISTINCT FROM $9 AND reminder_minutes IS NOT DISTINCT FROM $10
             AND time_zone=$11 AND first_start=to_timestamp($12) AND duration_minutes=$13 AND occurrences=$14")
            .bind(input.course_id).bind(input.student_id).bind(user.id).bind(key)
            .bind(input.title).bind(input.kind).bind(input.location).bind(input.notes)
            .bind(input.meet_url).bind(input.reminder_minutes).bind(input.time_zone)
            .bind(input.starts_at as f64).bind(input.duration_minutes).bind(input.occurrences)
            .fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(StatusCode::CONFLICT)?
    };
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Change {
    Reschedule {
        version: i64,
        starts_at: i64,
        duration_minutes: i32,
    },
    Complete {
        version: i64,
    },
    Cancel {
        version: i64,
    },
}

pub(super) async fn change(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(action): Json<Change>,
) -> Result<Json<i64>, StatusCode> {
    manager(&user)?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let (course, student, current, status): (i64, Option<i64>, i64, String) = sqlx::query_as(
        "SELECT c.id,s.student_id,e.version,e.status FROM calendar_events e
         JOIN calendar_schedules s ON s.id=e.schedule_id JOIN courses c ON c.id=s.course_id
         WHERE e.id=$1 AND c.status='active' AND ($2='admin' OR c.teacher_id=$3)
         FOR SHARE OF c FOR UPDATE OF e",
    )
    .bind(id)
    .bind(&user.role)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let (version, next, start, duration) = match action {
        Change::Cancel { version } => (version, "cancelled", None, None),
        Change::Complete { version } => (version, "completed", None, None),
        Change::Reschedule {
            version,
            starts_at,
            duration_minutes,
        } => {
            if !valid_slot(starts_at, duration_minutes) {
                return Err(StatusCode::BAD_REQUEST);
            }
            eligible(&mut tx, course, student).await?;
            (
                version,
                "rescheduled",
                Some(starts_at as f64),
                Some(duration_minutes),
            )
        }
    };
    if version != current || !matches!(status.as_str(), "scheduled" | "rescheduled") {
        return Err(StatusCode::CONFLICT);
    }
    let revision = sqlx::query_scalar(
        "UPDATE calendar_events SET status=$2,
          starts_at=COALESCE(to_timestamp($3),starts_at),
          ends_at=COALESCE(to_timestamp($3)+$4::integer*INTERVAL '1 minute',ends_at),
          version=version+1,updated_at=NOW(),updated_by=$5 WHERE id=$1 RETURNING version",
    )
    .bind(id)
    .bind(next)
    .bind(start)
    .bind(duration)
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(revision))
}
