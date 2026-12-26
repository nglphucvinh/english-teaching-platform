//! Course-scoped, ungraded practice and timed mock sections.
use super::*;
use axum::extract::Query;
use serde_json::{Value, json};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    item: i64,
    revision: i64,
    kind: String,
    #[serde(default)]
    hint: String,
    #[serde(default)]
    review: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Publish {
    title: String,
    mode: String,
    minutes: Option<i32>,
    attempts: i32,
    passage: String,
    tasks: Vec<Source>,
}

#[derive(Serialize, Deserialize)]
struct Task {
    question: Question,
    kind: String,
    hint: String,
    review: String,
}

#[derive(Serialize, Deserialize)]
struct Section {
    title: String,
    mode: String,
    minutes: Option<i32>,
    attempts: i32,
    passage: String,
    tasks: Vec<Task>,
}

fn compatible(q: &Question, kind: &str) -> bool {
    match (q.skill.as_str(), q.format.as_str(), kind) {
        ("reading", "choice", "choice" | "matching") | ("reading", "short", "completion") => true,
        ("reading", "choice", "tfng") => q.options == ["True", "False", "Not Given"],
        ("reading", "choice", "ynng") => q.options == ["Yes", "No", "Not Given"],
        ("writing", "manual", "academic1" | "academic2" | "general1" | "general2") => true,
        _ => false,
    }
}

pub(crate) async fn publish(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<Publish>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "teacher")?;
    let key = creation_key(&headers)?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    if !valid_text(&input.title, 200, true)
        || !valid_text(&input.passage, 20000, false)
        || !matches!(input.mode.as_str(), "practice" | "mock")
        || (input.mode == "mock" && input.minutes.is_none())
        || input.minutes.is_some_and(|n| !(1..=480).contains(&n))
        || !(1..=100).contains(&input.attempts)
        || !(1..=40).contains(&input.tasks.len())
    {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let request = json!(input);
    // Retry an acknowledged publication even if the source has since been revised.
    if let Some((id, same)) = sqlx::query_as::<_, (i64, bool)>(
        "SELECT id,request=$3 FROM practice_sections WHERE course_id=$1 AND creation_key=$2",
    )
    .bind(course)
    .bind(key)
    .bind(&request)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    {
        if !same {
            return Err(StatusCode::CONFLICT);
        }
        tx.commit().await.map_err(database_error)?;
        return Ok((StatusCode::CREATED, Json(id)));
    }
    let ids = input.tasks.iter().map(|t| t.item).collect::<Vec<_>>();
    let mut sources: Vec<(i64, i64, DbJson<Question>)> = sqlx::query_as(
        "SELECT i.id,v.version,v.content->'question' FROM teaching_items i
         JOIN teaching_versions v ON v.item_id=i.id AND v.version=i.current_version
         WHERE i.owner_id=$1 AND i.id=ANY($2) AND v.published AND v.content ? 'question'
         ORDER BY i.id FOR SHARE OF i",
    )
    .bind(user.id)
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let mut tasks: Vec<Task> = vec![];
    for t in input.tasks {
        let pos = sources
            .iter()
            .position(|(id, v, _)| *id == t.item && *v == t.revision)
            .ok_or(StatusCode::CONFLICT)?;
        let (_, _, DbJson(mut q)) = sources.swap_remove(pos);
        if !compatible(&q, &t.kind)
            || tasks
                .first()
                .is_some_and(|first| first.question.skill != q.skill)
            || !valid_text(&t.hint, 500, false)
            || !valid_text(&t.review, 2000, false)
            || (input.mode == "mock" && !t.hint.is_empty())
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
        // Only text explicitly written for learners can ever be released.
        q.explanation.clear();
        q.marking_notes.clear();
        tasks.push(Task {
            question: q,
            kind: t.kind,
            hint: t.hint,
            review: t.review,
        });
    }
    let section = Section {
        title: input.title,
        mode: input.mode,
        minutes: input.minutes,
        attempts: input.attempts,
        passage: ielts_feedback::normalize(&input.passage),
        tasks,
    };
    let id = sqlx::query_scalar(
        "INSERT INTO practice_sections(course_id,teacher_id,creation_key,request,section)
        VALUES($1,$2,$3,$4,$5) ON CONFLICT(course_id,creation_key) DO NOTHING RETURNING id",
    )
    .bind(course)
    .bind(user.id)
    .bind(key)
    .bind(&request)
    .bind(DbJson(section))
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let id = match id {
        Some(id) => id,
        None => sqlx::query_scalar(
            "SELECT id FROM practice_sections
             WHERE course_id=$1 AND creation_key=$2 AND request=$3",
        )
        .bind(course)
        .bind(key)
        .bind(request)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::CONFLICT)?,
    };
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(FromRow, Serialize)]
pub(crate) struct Summary {
    id: i64,
    title: String,
    mode: String,
    skill: String,
    minutes: Option<i32>,
    attempts: i32,
    count: i32,
    started: i32,
    finished: bool,
    paused: bool,
}

pub(crate) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Vec<Summary>>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let rows = sqlx::query_as(
        "SELECT s.id,section->>'title' AS title,section->>'mode' AS mode,
         section#>>'{tasks,0,question,skill}' AS skill,(section->>'minutes')::int AS minutes,
         (section->>'attempts')::int AS attempts,jsonb_array_length(section->'tasks') AS count,
         COALESCE(a.number,0) AS started, a.finished_at IS NOT NULL AS finished,a.paused_at IS NOT NULL AS paused
         FROM practice_sections s LEFT JOIN LATERAL (
          SELECT number,finished_at,paused_at FROM practice_status WHERE section_id=s.id AND student_id=$2
          ORDER BY number DESC LIMIT 1
         ) a ON true WHERE s.course_id=$1 ORDER BY s.id DESC",
    )
    .bind(course)
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(rows))
}

async fn section(db: &mut PgConnection, course: i64, id: i64) -> Result<Section, StatusCode> {
    let DbJson(s) =
        sqlx::query_scalar("SELECT section FROM practice_sections WHERE id=$1 AND course_id=$2")
            .bind(id)
            .bind(course)
            .fetch_optional(db)
            .await
            .map_err(database_error)?
            .ok_or(StatusCode::NOT_FOUND)?;
    Ok(s)
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Work {
    answers: Vec<String>,
    flags: Vec<bool>,
    notes: String,
    highlights: Vec<(usize, usize)>,
    current: usize,
}

impl Work {
    fn empty(n: usize) -> Self {
        Self {
            answers: vec![String::new(); n],
            flags: vec![false; n],
            notes: String::new(),
            highlights: vec![],
            current: 0,
        }
    }
    fn valid(&self, s: &Section) -> bool {
        let n = s.tasks.len();
        self.answers.len() == n
            && self.flags.len() == n
            && self.current < n
            && valid_text(&self.notes, 4000, false)
            && self.highlights.len() <= 50
            && self.highlights.iter().enumerate().all(|(i, &(a, b))| {
                a < b
                    && s.passage.get(a..b).is_some_and(|v| !v.trim().is_empty())
                    && (i == 0 || self.highlights[i - 1].1 <= a)
            })
            && self.answers.iter().zip(&s.tasks).all(|(a, t)| {
                let q = &t.question;
                valid_text(a, if q.format == "manual" { 20000 } else { 500 }, false)
                    && (q.format != "choice" || a.is_empty() || q.options.contains(a))
            })
    }
}

#[derive(Deserialize)]
pub(crate) struct View {
    number: Option<i32>,
}

#[derive(FromRow)]
struct Attempt {
    number: i32,
    version: i64,
    finished: bool,
    automatic: bool,
    paused: bool,
    seconds: Option<i64>,
    content: DbJson<Work>,
}

pub(crate) async fn detail(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Query(view): Query<View>,
) -> Result<Json<Value>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let mut s = section(&mut tx, course, id).await?;
    if user.role == "teacher" {
        return Ok(Json(json!({"section":s})));
    }
    let a: Attempt = sqlx::query_as(
        "SELECT number,version,finished_at IS NOT NULL AS finished,
        finished_at IS NOT NULL AND submitted_at IS NULL AS automatic, paused_at IS NOT NULL AS paused,
        ceil(extract(epoch FROM deadline-COALESCE(paused_at,statement_timestamp())))::bigint AS seconds, content
        FROM practice_status WHERE section_id=$1 AND student_id=$2 AND ($3::int IS NULL OR number=$3)
        ORDER BY number DESC LIMIT 1",
    )
    .bind(id)
    .bind(user.id)
    .bind(view.number)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    tx.commit().await.map_err(database_error)?;
    let mut result = json!({"number":a.number,"version":a.version,"finished":a.finished,"automatic":a.automatic,
        "paused":a.paused,"seconds":a.seconds.map(|n|n.max(0)),"title":s.title,"attempts":s.attempts});
    if !a.paused {
        let review = a.finished && (s.mode == "practice" || a.number == s.attempts);
        let mut marks = vec![];
        for (t, answer) in s.tasks.iter_mut().zip(&a.content.answers) {
            let q = &mut t.question;
            if a.finished {
                let score = if q.format == "manual" {
                    None
                } else if answer.trim().is_empty() {
                    Some(0)
                } else {
                    q.mark(answer.trim())?
                };
                marks.push(score);
            }
            q.correct = None;
            if !review {
                t.review.clear();
            }
            if s.mode == "mock" {
                t.hint.clear();
            }
        }
        if a.finished {
            result["work"] = json!(a.content);
            if let Some(score) = marks.iter().copied().sum::<Option<i32>>() {
                result["score"] = json!(score);
            }
            if review {
                result["marks"] = json!(marks);
            }
        }
        result["section"] = json!(s);
    }
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Command {
    action: String,
    number: i32,
    #[serde(default)]
    version: i64,
}

pub(crate) async fn action(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(cmd): Json<Command>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "student")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let s = section(&mut tx, course, id).await?;
    if !(1..=s.attempts).contains(&cmd.number) {
        return Err(StatusCode::CONFLICT);
    }
    // Serialize starts, saves and state changes without locking other learners.
    lock(&mut tx, id, user.id).await?;
    if cmd.action == "start" {
        let last: Option<(i32, bool)> = sqlx::query_as(
            "SELECT number,finished_at IS NOT NULL FROM practice_status
            WHERE section_id=$1 AND student_id=$2 ORDER BY number DESC LIMIT 1",
        )
        .bind(id)
        .bind(user.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?;
        let (number, finished) = last.unwrap_or((0, true));
        if cmd.number == number + 1 && finished {
            sqlx::query(
                "INSERT INTO practice_attempts(section_id,course_id,student_id,number,content,deadline)
                SELECT $1,$2,$3,$4,$5,CASE WHEN $6::int IS NOT NULL THEN
                clock_timestamp()+make_interval(mins=>$6+extra_minutes) END FROM enrollments
                WHERE course_id=$2 AND student_id=$3",
            )
            .bind(id)
            .bind(course)
            .bind(user.id)
            .bind(cmd.number)
            .bind(DbJson(Work::empty(s.tasks.len())))
            .bind(s.minutes)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        } else if cmd.number != number {
            return Err(StatusCode::CONFLICT);
        }
    } else {
        if !matches!(cmd.action.as_str(), "submit" | "pause" | "resume") {
            return Err(StatusCode::BAD_REQUEST);
        }
        if s.mode != "practice" && cmd.action != "submit" {
            return Err(StatusCode::CONFLICT);
        }
        let (version, paused, finished, automatic): (i64, bool, bool, bool) = sqlx::query_as(
            "SELECT version,paused_at IS NOT NULL,finished_at IS NOT NULL,
             submitted_at IS NULL AND finished_at IS NOT NULL FROM practice_status
             WHERE section_id=$1 AND student_id=$2 AND number=$3",
        )
        .bind(id)
        .bind(user.id)
        .bind(cmd.number)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
        if automatic {
            return Err(StatusCode::GONE);
        }
        if finished {
            if cmd.action == "submit" && cmd.version == version {
                return Ok(Json(id));
            }
            return Err(StatusCode::CONFLICT);
        }
        if cmd.version != version || paused != (cmd.action == "resume") {
            return Err(StatusCode::CONFLICT);
        }
        // A submission consumes the last confirmed draft. Never accept new text at the deadline.
        let changed = sqlx::query(
            "UPDATE practice_attempts SET
            submitted_at=CASE WHEN $4='submit' THEN statement_timestamp() END,
            paused_at=CASE WHEN $4='pause' THEN statement_timestamp() END,
            deadline=CASE WHEN $4='resume' THEN statement_timestamp()+(deadline-paused_at) ELSE deadline END,
            version=version+CASE WHEN $4='submit' THEN 0 ELSE 1 END
            WHERE section_id=$1 AND student_id=$2 AND number=$3 AND submitted_at IS NULL
              AND (paused_at IS NOT NULL OR deadline IS NULL OR deadline>statement_timestamp())",
        )
        .bind(id)
        .bind(user.id)
        .bind(cmd.number)
        .bind(cmd.action)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
        if changed.rows_affected() != 1 {
            return Err(StatusCode::GONE);
        }
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

async fn lock(db: &mut PgConnection, id: i64, user: i64) -> Result<(), StatusCode> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(format!("practice:{id}:{user}"))
        .execute(db)
        .await
        .map_err(database_error)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Save {
    version: i64,
    content: Work,
}

#[derive(Serialize, FromRow)]
pub(crate) struct Saved {
    version: i64,
    saved_at: i64,
    content: DbJson<Work>,
}

async fn draft(
    db: &mut PgConnection,
    course: i64,
    id: i64,
    number: i32,
    student: i64,
) -> Result<Saved, StatusCode> {
    let (version, saved_at, content, finished, paused) = sqlx::query_as::<_, (i64, i64, DbJson<Work>, bool, bool)>(
        "SELECT version,extract(epoch FROM saved_at)::bigint,content,finished_at IS NOT NULL,paused_at IS NOT NULL
         FROM practice_status WHERE course_id=$1 AND section_id=$2 AND student_id=$3 AND number=$4",
    )
    .bind(course)
    .bind(id)
    .bind(student)
    .bind(number)
    .fetch_optional(db)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if finished {
        return Err(StatusCode::GONE);
    }
    if paused {
        return Err(StatusCode::CONFLICT);
    }
    Ok(Saved {
        version,
        saved_at,
        content,
    })
}

pub(crate) async fn read(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id, number)): Path<(i64, i64, i32)>,
) -> Result<Json<Option<Saved>>, StatusCode> {
    require_role(&user, "student")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let saved = draft(&mut tx, course, id, number, user.id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json((saved.version != 0).then_some(saved)))
}

pub(crate) async fn save(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id, number)): Path<(i64, i64, i32)>,
    Json(input): Json<Save>,
) -> Result<Json<Saved>, StatusCode> {
    require_role(&user, "student")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    lock(&mut tx, id, user.id).await?;
    let previous = draft(&mut tx, course, id, number, user.id).await?;
    if previous.content.0 == input.content {
        return Ok(Json(previous));
    }
    if previous.version != input.version {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    let s = section(&mut tx, course, id).await?;
    if !input.content.valid(&s) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let saved = sqlx::query_as(
        "UPDATE practice_attempts SET content=$4,version=version+1,saved_at=statement_timestamp()
        WHERE section_id=$1 AND student_id=$2 AND number=$3 AND submitted_at IS NULL
        AND paused_at IS NULL AND (deadline IS NULL OR deadline>statement_timestamp())
        RETURNING version,extract(epoch FROM saved_at)::bigint AS saved_at,content",
    )
    .bind(id)
    .bind(user.id)
    .bind(number)
    .bind(DbJson(input.content))
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::GONE)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(saved))
}
