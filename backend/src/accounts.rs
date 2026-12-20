use super::*;
use axum::extract::Query;
use sqlx::PgConnection;
use std::io::IsTerminal;

pub(super) fn database_error(error: sqlx::Error) -> StatusCode {
    if error
        .as_database_error()
        .is_some_and(|e| e.is_unique_violation())
    {
        return StatusCode::CONFLICT;
    }
    tracing::error!(%error, "account database operation failed");
    StatusCode::INTERNAL_SERVER_ERROR
}

// No HTTP handler accepts this enum from the client.
pub(super) enum Source {
    Bootstrap,
    Registration,
    Admin { id: i64, role: String },
}

pub(super) async fn bootstrap(
    pool: &PgPool,
    args: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    let [command, email, display_name] = args else {
        return Err("usage: bootstrap-admin EMAIL NAME (supply password on stdin)".into());
    };
    if command != "bootstrap-admin" || std::io::stdin().is_terminal() {
        return Err("use bootstrap-admin EMAIL NAME with a password piped via stdin".into());
    }
    let mut password = String::new();
    std::io::stdin().read_line(&mut password)?;
    let request = RegisterRequest {
        email: email.clone(),
        display_name: display_name.clone(),
        password: password.trim_end_matches(['\r', '\n']).to_owned(),
    };
    create(pool, request, Source::Bootstrap)
        .await
        .map_err(|status| match status {
            StatusCode::CONFLICT => "administrator or email already exists",
            StatusCode::BAD_REQUEST => "invalid name, email or password",
            _ => "unable to create administrator",
        })?;
    println!("First administrator created.");
    Ok(())
}

async fn ensure_profile(conn: &mut PgConnection, id: i64, role: &str) -> Result<(), StatusCode> {
    let query = match role {
        "teacher" => {
            sqlx::query("INSERT INTO teacher_profiles (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        }
        "student" => {
            sqlx::query("INSERT INTO student_profiles (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        }
        "admin" => return Ok(()),
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    query.bind(id).execute(conn).await.map_err(database_error)?;
    Ok(())
}

pub(super) async fn create(
    pool: &PgPool,
    input: RegisterRequest,
    source: Source,
) -> Result<UserRow, StatusCode> {
    let role = match &source {
        Source::Registration => "student",
        Source::Bootstrap => "admin",
        Source::Admin { role, .. } if matches!(role.as_str(), "student" | "teacher") => role,
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let email = input.email.trim().to_lowercase();
    let name = input.display_name.trim();
    if !valid_registration(&email, name, &input.password) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let hash = tokio::task::spawn_blocking(move || hash_password(&input.password))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut tx = pool.begin().await.map_err(database_error)?;
    if matches!(source, Source::Bootstrap) {
        // Serialize competing setup commands even when the user table is empty.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext('english-platform-bootstrap-admin'))")
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
        if sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM app_users WHERE role = 'admin')",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(database_error)?
        {
            return Err(StatusCode::CONFLICT);
        }
    }
    let user = sqlx::query_as::<_, UserRow>(
        "INSERT INTO app_users (email, display_name, role, password_hash)
         VALUES ($1, $2, $3, $4)
         RETURNING id, email, display_name, role, session_version, is_active, password_hash",
    )
    .bind(email)
    .bind(name)
    .bind(role)
    .bind(hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    ensure_profile(&mut tx, user.id, role).await?;
    let audit = match source {
        Source::Bootstrap => Some((user.id, "bootstrap")),
        Source::Admin { id, .. } => Some((id, "create")),
        Source::Registration => None,
    };
    if let Some((actor, action)) = audit {
        sqlx::query(
            "INSERT INTO account_audit (actor_id, target_id, action, new_role, is_active)
                     VALUES ($1, $2, $3, $4, TRUE)",
        )
        .bind(actor)
        .bind(user.id)
        .bind(action)
        .bind(role)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(user)
}

#[derive(Serialize, FromRow)]
pub(super) struct Account {
    id: i64,
    email: String,
    display_name: String,
    role: String,
    is_active: bool,
    version: i64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct Search {
    q: String,
    after: i64,
}

#[derive(Serialize)]
pub(super) struct Page {
    users: Vec<Account>,
    has_more: bool,
}

pub(super) async fn list(
    Extension(actor): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Query(search): Query<Search>,
) -> Result<Json<Page>, StatusCode> {
    require_role(&actor, "admin")?;
    if search.q.len() > 512 || search.after < 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut users = sqlx::query_as::<_, Account>(
        "SELECT id, email, display_name, role, is_active, session_version AS version
         FROM app_users WHERE id > $1 AND
           (strpos(lower(display_name), lower($2)) > 0 OR strpos(lower(email), lower($2)) > 0)
         ORDER BY id LIMIT 26",
    )
    .bind(search.after)
    .bind(search.q.trim())
    .fetch_all(&state.database)
    .await
    .map_err(database_error)?;
    let has_more = users.len() > 25;
    users.truncate(25);
    Ok(Json(Page { users, has_more }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewAccount {
    email: String,
    display_name: String,
    password: String,
    role: String,
}

pub(super) async fn add(
    Extension(actor): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(input): Json<NewAccount>,
) -> Result<(StatusCode, Json<Account>), StatusCode> {
    require_role(&actor, "admin")?;
    let request = RegisterRequest {
        email: input.email,
        display_name: input.display_name,
        password: input.password,
    };
    let user = create(
        &state.database,
        request,
        Source::Admin {
            id: actor.id,
            role: input.role,
        },
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(Account {
            id: user.id,
            email: user.email,
            display_name: user.display_name,
            role: user.role,
            is_active: user.is_active,
            version: user.session_version,
        }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Edit {
    email: String,
    display_name: String,
    role: String,
    is_active: bool,
    version: i64,
}

pub(super) async fn edit(
    Extension(actor): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<Edit>,
) -> Result<Json<Account>, StatusCode> {
    require_role(&actor, "admin")?;
    let email = input.email.trim().to_lowercase();
    let name = input.display_name.trim();
    if !valid_identity(&email, name) || !matches!(input.role.as_str(), "teacher" | "student") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = state.database.begin().await.map_err(database_error)?;
    let old = sqlx::query_as::<_, Account>(
        "SELECT id, email, display_name, role, is_active, session_version AS version
         FROM app_users WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if old.role == "admin" {
        return Err(StatusCode::FORBIDDEN);
    }
    if old.version != input.version {
        return Err(StatusCode::CONFLICT);
    }
    let updated = sqlx::query_as::<_, Account>(
        "UPDATE app_users SET email=$2, display_name=$3, role=$4, is_active=$5,
            session_version=session_version+1, updated_at=NOW() WHERE id=$1
         RETURNING id, email, display_name, role, is_active, session_version AS version",
    )
    .bind(id)
    .bind(&email)
    .bind(name)
    .bind(&input.role)
    .bind(input.is_active)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    // Keep historical profiles and course data when switching roles.
    ensure_profile(&mut tx, id, &input.role).await?;
    sqlx::query("INSERT INTO account_audit
        (actor_id, target_id, action, previous_role, new_role, previously_active, is_active, email_changed, display_name_changed)
        VALUES ($1, $2, 'update', $3, $4, $5, $6, $7, $8)")
        .bind(actor.id).bind(id).bind(old.role).bind(input.role).bind(old.is_active)
        .bind(input.is_active).bind(old.email != email).bind(old.display_name != name)
        .execute(&mut *tx).await.map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(updated))
}
