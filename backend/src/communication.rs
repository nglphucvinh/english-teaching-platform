use super::*;
use accounts::{database_error, lock_session};
use axum::extract::Query;
use courses::{Tx, access};

fn text(value: &str, max: usize) -> Result<&str, StatusCode> {
    let value = value.trim();
    if value.is_empty() || value.contains('\0') || value.chars().count() > max {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(value)
}

async fn session<'a>(
    pool: &'a PgPool,
    user: &AuthenticatedUser,
    admin: bool,
) -> Result<Tx<'a>, StatusCode> {
    if admin {
        require_role(user, "admin")?;
    } else if !matches!(user.role.as_str(), "teacher" | "student") {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut tx = courses::begin(pool).await?;
    lock_session(&mut tx, user).await?;
    Ok(tx)
}

#[derive(Serialize, FromRow)]
struct Course {
    id: i64,
    title: String,
    active: bool,
}
#[derive(Serialize, FromRow)]
struct Alert {
    course_id: Option<i64>,
    review_id: Option<i64>,
    job_id: Option<i64>,
    preview_generation: Option<i64>,
    failed: bool,
    announce: bool,
    item: String,
    label: String,
    occurred: i64,
    thread: Option<String>,
    unread: bool,
    #[serde(skip)]
    unread_count: i64,
}
#[derive(Serialize, FromRow)]
struct Block {
    course_id: i64,
    blocked_id: i64,
    name: String,
}

#[derive(Serialize)]
pub(super) struct Inbox {
    courses: Vec<Course>,
    alerts: Vec<Alert>,
    unread: i64,
    blocks: Vec<Block>,
    messages: bool,
    activity: bool,
    pronunciation: bool,
    private_previews: bool,
    checking: bool,
}

pub(super) async fn inbox(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<Inbox>, StatusCode> {
    let mut tx = session(&state.database, &user, false).await?;
    let courses = sqlx::query_as(
        "SELECT course_id AS id,title,status='active' AS active FROM communication_members
         WHERE viewer=$1 ORDER BY title,course_id",
    )
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let (messages, activity, pronunciation, private_previews) = sqlx::query_as(
        "SELECT messages,activity,pronunciation,private_previews FROM inbox_preferences WHERE user_id=$1",
    )
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .unwrap_or((true, true, true, true));
    let checking = user.role == "teacher"
        && (pronunciation || private_previews)
        && sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM inbox_checks WHERE viewer=$1 AND state='working')
                 OR EXISTS(SELECT FROM inbox_previews WHERE viewer=$1 AND state='working')",
        )
        .bind(user.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?;
    let blocks = sqlx::query_as(
        "SELECT b.course_id,b.blocked_id,u.display_name AS name FROM message_blocks b
         JOIN communication_members m ON m.course_id=b.course_id AND m.viewer=b.owner_id
         JOIN app_users u ON u.id=b.blocked_id WHERE b.owner_id=$1 ORDER BY u.display_name",
    )
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let alerts: Vec<Alert> = sqlx::query_as(
        "SELECT i.course_id,i.item,i.label,extract(epoch FROM i.occurred)::bigint AS occurred,
                i.thread,i.review_id,i.job_id,i.preview_generation,i.failed,i.announce,
                r.item IS NULL AS unread,count(*) FILTER (WHERE r.item IS NULL) OVER () AS unread_count
         FROM inbox_notifications i LEFT JOIN inbox_reads r ON r.item=i.item AND r.user_id=i.viewer
         WHERE i.viewer=$1 ORDER BY unread DESC,i.occurred DESC,i.item DESC LIMIT 40",
    )
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let unread = alerts.first().map_or(0, |a| a.unread_count);
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Inbox {
        courses,
        alerts,
        unread,
        blocks,
        messages,
        activity,
        pronunciation,
        private_previews,
        checking,
    }))
}

// Keep accepting numeric pronunciation IDs from clients deployed before
// preview notifications. New clients use the same opaque IDs as read receipts.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Claims {
    Jobs(Vec<i64>),
    Items(Vec<String>),
}

// Claim each toast once, even across tabs. Claims never mark an item read.
pub(super) async fn announce(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(input): Json<Claims>,
) -> Result<Json<Claims>, StatusCode> {
    require_role(&user, "teacher")?;
    let legacy = matches!(input, Claims::Jobs(_));
    let items = match input {
        Claims::Jobs(ids) => ids
            .into_iter()
            .map(|id| format!("pronunciation-{id}"))
            .collect(),
        Claims::Items(items) => items,
    };
    if items.is_empty()
        || items.len() > 40
        || items.iter().any(|id| id.len() > 100 || id.contains('\0'))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = session(&state.database, &user, false).await?;
    let mut jobs = Vec::<i64>::new();
    if items.iter().any(|id| id.starts_with("pronunciation-")) {
        jobs = sqlx::query_scalar(
            "UPDATE pronunciation_jobs j SET announced=true FROM inbox_checks n
             WHERE j.id=n.job_id AND n.viewer=$1 AND n.item=ANY($2) AND j.announced=false
               AND n.state<>'working' AND n.occurred>=now()-interval '10 minutes'
               AND NOT EXISTS(SELECT FROM inbox_reads WHERE user_id=n.viewer AND item=n.item)
             RETURNING j.id",
        )
        .bind(user.id)
        .bind(&items)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
    }
    let mut previews = Vec::<String>::new();
    if items.iter().any(|id| id.starts_with("preview-")) {
        previews = sqlx::query_scalar(
            "UPDATE speaking_reviews r SET preview_announced=true FROM inbox_previews n
             WHERE r.file_id=n.review_id AND r.draft_generation=n.preview_generation
               AND n.viewer=$1 AND n.item=ANY($2) AND NOT r.preview_announced
               AND n.state<>'working' AND n.occurred>=now()-interval '10 minutes'
               AND NOT EXISTS(SELECT FROM inbox_reads WHERE user_id=n.viewer AND item=n.item)
             RETURNING n.item",
        )
        .bind(user.id)
        .bind(&items)
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(if legacy {
        Claims::Jobs(jobs)
    } else {
        previews.extend(jobs.into_iter().map(|id| format!("pronunciation-{id}")));
        Claims::Items(previews)
    }))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Update {
    Read {
        items: Vec<String>,
    },
    Preferences {
        messages: bool,
        activity: bool,
        pronunciation: Option<bool>,
        private_previews: Option<bool>,
    },
    Unblock {
        course_id: i64,
        blocked_id: i64,
    },
}

pub(super) async fn update(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(input): Json<Update>,
) -> Result<Json<bool>, StatusCode> {
    let mut tx = session(&state.database, &user, false).await?;
    match input {
        Update::Read { items } => {
            if items.is_empty()
                || items.len() > 50
                || items
                    .iter()
                    .any(|item| item.len() > 100 || item.contains('\0'))
            {
                return Err(StatusCode::BAD_REQUEST);
            }
            // Acknowledge only visible IDs the client saw, never a concurrent arrival.
            sqlx::query(
                "INSERT INTO inbox_reads(user_id,item)
                 SELECT viewer,item FROM inbox_notifications WHERE viewer=$1 AND item=ANY($2)
                     ON CONFLICT DO NOTHING",
            )
            .bind(user.id)
            .bind(items)
            .execute(&mut *tx)
            .await
        }
        Update::Preferences { messages, activity, pronunciation, private_previews } => {
            if pronunciation.is_some() || private_previews.is_some() {
                require_role(&user, "teacher")?;
            }
            sqlx::query(
                "INSERT INTO inbox_preferences(user_id,messages,activity,pronunciation,private_previews)
                 VALUES($1,$2,$3,COALESCE($4,true),COALESCE($5,true))
                 ON CONFLICT(user_id) DO UPDATE SET messages=$2,activity=$3,
                 pronunciation=COALESCE($4,inbox_preferences.pronunciation),
                 private_previews=COALESCE($5,inbox_preferences.private_previews)",
            )
            .bind(user.id)
            .bind(messages)
            .bind(activity)
            .bind(pronunciation)
            .bind(private_previews)
            .execute(&mut *tx)
            .await
        }
        Update::Unblock {
            course_id,
            blocked_id,
        } => {
            sqlx::query(
                "DELETE FROM message_blocks WHERE owner_id=$1 AND course_id=$2 AND blocked_id=$3",
            )
            .bind(user.id)
            .bind(course_id)
            .bind(blocked_id)
            .execute(&mut *tx)
            .await
        }
    }
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(true))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct History {
    thread: Option<String>,
    before: Option<i64>,
}

#[derive(Serialize, FromRow)]
struct Topic {
    thread: String,
    label: String,
    can_post: bool,
    blocked: bool,
}
#[derive(Serialize, FromRow)]
struct Message {
    id: i64,
    author: String,
    mine: bool,
    body: String,
    sent_at: i64,
    reported: bool,
}
#[derive(Serialize)]
pub(super) struct Conversation {
    topics: Vec<Topic>,
    thread: String,
    posts: Vec<Message>,
    older: bool,
}

pub(super) async fn history(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    Query(query): Query<History>,
) -> Result<Json<Conversation>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let thread = query.thread.unwrap_or_else(|| "announcements".into());
    let topics: Vec<Topic> = sqlx::query_as(
        "SELECT t.thread,t.label,t.can_post AND c.status='active' AS can_post,
            EXISTS(SELECT 1 FROM blocked_pairs b WHERE b.course_id=t.course_id
                AND b.viewer=t.viewer AND b.peer=t.peer) AS blocked
         FROM communication_threads t JOIN courses c ON c.id=t.course_id
         WHERE t.course_id=$1 AND t.viewer=$2 ORDER BY split_part(t.thread,'-',1),t.label,t.thread",
    )
    .bind(course)
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    if !topics.iter().any(|t| t.thread == thread) {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut posts: Vec<Message> = sqlx::query_as(
        "SELECT v.id,v.author,v.sender_id=v.viewer AS mine,v.body,extract(epoch FROM v.sent_at)::bigint AS sent_at,
            EXISTS(SELECT 1 FROM message_reports r WHERE r.message_id=v.id AND r.reporter_id=v.viewer) AS reported
         FROM visible_messages v WHERE v.course_id=$1 AND v.viewer=$2 AND v.thread=$3
            AND ($4::bigint IS NULL OR v.id<$4) ORDER BY v.id DESC LIMIT 51",
    )
    .bind(course)
    .bind(user.id)
    .bind(&thread)
    .bind(query.before)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    let older = posts.len() > 50;
    posts.truncate(50);
    posts.reverse();
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Conversation {
        topics,
        thread,
        posts,
        older,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Post {
    thread: String,
    body: String,
}

pub(super) async fn send(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<Post>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    let key = creation_key(&headers)?;
    let body = text(&input.body, 4000)?;
    let thread = text(&input.thread, 80)?;
    // Serialize block and send decisions in the course, including first contact.
    let mut tx = access(&state.database, &user, course, true, true).await?;
    let allowed: bool = sqlx::query_scalar(
        "SELECT t.can_post AND NOT EXISTS(SELECT 1 FROM blocked_pairs b WHERE b.course_id=t.course_id
            AND b.viewer=t.viewer AND b.peer=t.peer)
         FROM communication_threads t WHERE t.course_id=$1 AND t.viewer=$2 AND t.thread=$3",
    )
    .bind(course)
    .bind(user.id)
    .bind(thread)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if !allowed {
        return Err(StatusCode::FORBIDDEN);
    }
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO course_messages(course_id,sender_id,thread,body,creation_key)
         VALUES($1,$2,$3,$4,$5) ON CONFLICT(sender_id,creation_key) DO NOTHING RETURNING id",
    )
    .bind(course)
    .bind(user.id)
    .bind(thread)
    .bind(body)
    .bind(key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let id = if let Some(id) = inserted {
        id
    } else {
        sqlx::query_scalar(
            "SELECT id FROM course_messages WHERE course_id=$1 AND sender_id=$2
             AND thread=$3 AND body=$4 AND creation_key=$5",
        )
        .bind(course)
        .bind(user.id)
        .bind(thread)
        .bind(body)
        .bind(key)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::CONFLICT)?
    };
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Safety {
    Report { reason: String },
    Block,
}

pub(super) async fn safety(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(input): Json<Safety>,
) -> Result<Json<bool>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, true).await?;
    // Serialize new reports with administrators hiding the same message.
    let sender: i64 = sqlx::query_scalar(
        "SELECT m.sender_id FROM course_messages m JOIN visible_messages v ON m.id=v.id
         WHERE m.course_id=$1 AND v.viewer=$2 AND m.id=$3 AND m.sender_id<>v.viewer
           AND m.hidden_at IS NULL FOR UPDATE OF m",
    )
    .bind(course)
    .bind(user.id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    match input {
        Safety::Report { reason } => {
            sqlx::query(
                "INSERT INTO message_reports(message_id,reporter_id,reason) VALUES($1,$2,$3)
                 ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .bind(user.id)
            .bind(text(&reason, 1000)?)
            .execute(&mut *tx)
            .await
        }
        Safety::Block => {
            sqlx::query(
                "INSERT INTO message_blocks(course_id,owner_id,blocked_id) VALUES($1,$2,$3)
                 ON CONFLICT DO NOTHING",
            )
            .bind(course)
            .bind(user.id)
            .bind(sender)
            .execute(&mut *tx)
            .await
        }
    }
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(true))
}

#[derive(Serialize, FromRow)]
pub(super) struct Report {
    id: i64,
    course: String,
    author: String,
    reporter: String,
    body: String,
    reason: String,
    reported_at: i64,
}

pub(super) async fn reports(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<Vec<Report>>, StatusCode> {
    let mut tx = session(&state.database, &user, true).await?;
    let items = sqlx::query_as(
        "SELECT r.id,c.title AS course,a.email AS author,u.email AS reporter,m.body,r.reason,
            extract(epoch FROM r.reported_at)::bigint AS reported_at
         FROM message_reports r JOIN course_messages m ON m.id=r.message_id
         JOIN app_users a ON a.id=m.sender_id JOIN app_users u ON u.id=r.reporter_id
         JOIN courses c ON c.id=m.course_id WHERE r.resolved_at IS NULL ORDER BY r.id LIMIT 50",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(items))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Decision {
    hide: bool,
}

pub(super) async fn resolve(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(decision): Json<Decision>,
) -> Result<Json<bool>, StatusCode> {
    let mut tx = session(&state.database, &user, true).await?;
    let message: i64 = sqlx::query_scalar(
        "SELECT m.id FROM message_reports r JOIN course_messages m ON m.id=r.message_id
         WHERE r.id=$1 AND r.resolved_at IS NULL FOR UPDATE OF m",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    if decision.hide {
        sqlx::query("UPDATE course_messages SET hidden_at=NOW() WHERE id=$1")
            .bind(message)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    }
    let resolved: Vec<i64> = sqlx::query_scalar(
        "UPDATE message_reports SET resolved_at=NOW(),resolved_by=$2,outcome=$3
         WHERE resolved_at IS NULL AND (id=$1 OR ($3='hide' AND message_id=$4)) RETURNING id",
    )
    .bind(id)
    .bind(user.id)
    .bind(if decision.hide { "hide" } else { "dismiss" })
    .bind(message)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    if !resolved.contains(&id) {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(true))
}
