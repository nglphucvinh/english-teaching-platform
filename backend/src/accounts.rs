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
    // SQLSTATE is safe for correlation. The error text may contain row values.
    let sqlstate = error.as_database_error().and_then(|e| e.code());
    // PostgreSQL lock timeout (55P03) or query cancellation/timeout (57014).
    if matches!(error, sqlx::Error::PoolTimedOut)
        || matches!(sqlstate.as_deref(), Some("55P03" | "57014"))
    {
        tracing::warn!(
            sqlstate = sqlstate.as_deref(),
            "database operation timed out or was cancelled"
        );
        return StatusCode::SERVICE_UNAVAILABLE;
    }
    tracing::error!(sqlstate = sqlstate.as_deref(), "database operation failed");
    StatusCode::INTERNAL_SERVER_ERROR
}

// Keep this shared row lock until the protected write commits. Account edits
// and password resets need an exclusive lock, so revocation cannot race the write.
pub(super) async fn lock_session(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
) -> Result<(), StatusCode> {
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM app_users
         WHERE id = $1 AND session_version = $2 AND role = $3 AND is_active FOR SHARE",
    )
    .bind(user.id)
    .bind(user.session_version)
    .bind(&user.role)
    .fetch_optional(conn)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(())
}

// No HTTP handler accepts this enum from the client.
pub(super) enum Source<'a> {
    Bootstrap,
    Registration,
    Admin {
        actor: &'a AuthenticatedUser,
        role: String,
    },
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

pub(super) async fn recover_admin(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let [_, email] = args else {
        return Err("usage: reset-admin-password EMAIL (supply the new password on stdin)".into());
    };
    if std::io::stdin().is_terminal() {
        return Err("pipe the new password via stdin".into());
    }
    // Never use the server's connection string or development defaults here.
    let url = std::env::var("ADMIN_RECOVERY_DATABASE_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .ok_or(
            "set ADMIN_RECOVERY_DATABASE_URL to the intended database as its account table owner",
        )?;
    let mut password = String::new();
    std::io::stdin().read_line(&mut password)?;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    reset_admin_password(
        &pool,
        email,
        password.trim_end_matches(['\r', '\n']).to_owned(),
    )
    .await
    .map_err(|status| match status {
        StatusCode::BAD_REQUEST => "password must be 8 to 1024 bytes",
        StatusCode::NOT_FOUND => "no active administrator with that email",
        StatusCode::FORBIDDEN => "recovery requires the database role that owns app_users",
        _ => "administrator recovery failed; verify that migrations are current",
    })?;
    println!("Password changed. Existing administrator sessions revoked.");
    Ok(())
}

pub(super) async fn reset_admin_password(
    pool: &PgPool,
    email: &str,
    password: String,
) -> Result<(), StatusCode> {
    if !(8..=1024).contains(&password.len()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let hash = password_digest(password).await?;
    let mut tx = pool.begin().await.map_err(database_error)?;
    let authorized = sqlx::query_scalar::<_, bool>(
        "SELECT pg_has_role(current_user, relowner, 'USAGE')
         FROM pg_class WHERE oid = 'app_users'::regclass",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    if !authorized {
        return Err(StatusCode::FORBIDDEN);
    }
    let id = sqlx::query_scalar::<_, i64>(
        "UPDATE app_users SET password_hash=$2, session_version=session_version+1, updated_at=NOW()
         WHERE email=$1 AND role='admin' AND is_active RETURNING id",
    )
    .bind(email.trim().to_lowercase())
    .bind(hash)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    sqlx::query(
        "INSERT INTO account_audit
         (operator_role, target_id, action, previous_role, new_role, previously_active, is_active)
         VALUES (current_user, $1, 'admin_password_reset', 'admin', 'admin', TRUE, TRUE)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)
}

pub(super) async fn password_digest(password: String) -> Result<String, StatusCode> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|_| {
            tracing::error!("password hashing task failed");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .map_err(|_| {
            tracing::error!("password hashing failed");
            StatusCode::INTERNAL_SERVER_ERROR
        })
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
    source: Source<'_>,
) -> Result<UserRow, StatusCode> {
    insert(
        pool,
        input.email,
        input.display_name,
        Credential::Password(input.password),
        source,
    )
    .await
}

enum Credential<'a> {
    Password(String),
    Invitation(&'a str),
}

async fn insert(
    pool: &PgPool,
    email: String,
    display_name: String,
    credential: Credential<'_>,
    source: Source<'_>,
) -> Result<UserRow, StatusCode> {
    let role = match &source {
        Source::Registration => "student",
        Source::Bootstrap => "admin",
        Source::Admin { role, .. } if matches!(role.as_str(), "student" | "teacher") => role,
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let email = email.trim().to_lowercase();
    let name = display_name.trim();
    let (hash, invitation) = match credential {
        Credential::Password(password) if valid_registration(&email, name, &password) => {
            (Some(password_digest(password).await?), None)
        }
        Credential::Invitation(token) if role == "teacher" && valid_identity(&email, name) => {
            (None, Some(invitations::digest(token)))
        }
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    let mut tx = pool.begin().await.map_err(database_error)?;
    if let Source::Admin { actor, .. } = &source {
        require_role(actor, "admin")?;
        lock_session(&mut tx, actor).await?;
    }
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
        "INSERT INTO app_users (email, display_name, role, password_hash, invitation_hash, invitation_expires_at)
         VALUES ($1, $2, $3, $4, $5, CASE WHEN $5::bytea IS NOT NULL THEN NOW()+INTERVAL '24 hours' END)
         RETURNING id, email, display_name, role, session_version, is_active, password_hash",
    )
    .bind(email)
    .bind(name)
    .bind(role)
    .bind(hash)
    .bind(invitation)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    ensure_profile(&mut tx, user.id, role).await?;
    let audit = match source {
        Source::Bootstrap => Some((user.id, "bootstrap")),
        Source::Admin { actor, .. } => Some((actor.id, "create")),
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
    needs_password: bool,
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
    teacher_invitations: bool,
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
        "SELECT id, email, display_name, role, is_active, session_version AS version,
                (role='teacher' AND password_hash IS NULL) AS needs_password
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
    Ok(Json(Page {
        users,
        has_more,
        teacher_invitations: state.mailer.is_some(),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewAccount {
    email: String,
    display_name: String,
    password: Option<String>,
    role: String,
}

#[derive(Serialize)]
pub(super) struct CreatedAccount {
    #[serde(flatten)]
    account: Account,
    #[serde(skip_serializing_if = "Option::is_none")]
    invitation_sent: Option<bool>,
}

pub(super) async fn add(
    Extension(actor): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Json(input): Json<NewAccount>,
) -> Result<(StatusCode, Json<CreatedAccount>), StatusCode> {
    require_role(&actor, "admin")?;
    let invitation = match (&state.mailer, input.role.as_str()) {
        (Some(mailer), "teacher") => {
            if input.password.is_some() {
                return Err(StatusCode::BAD_REQUEST);
            }
            Some((
                mailer,
                random_hex_token().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
            ))
        }
        _ => None,
    };
    let credential = match &invitation {
        Some((_, token)) => Credential::Invitation(token),
        None => Credential::Password(input.password.ok_or(StatusCode::BAD_REQUEST)?),
    };
    let user = insert(
        &state.database,
        input.email,
        input.display_name,
        credential,
        Source::Admin {
            actor: &actor,
            role: input.role,
        },
    )
    .await?;
    // Deliver only after commit, with no database connection held during the HTTP call.
    let invitation_sent = match invitation {
        Some((mailer, token)) => Some(mailer.send(&user.email, &token).await),
        None => None,
    };
    Ok((
        StatusCode::CREATED,
        Json(CreatedAccount {
            account: Account {
                id: user.id,
                email: user.email,
                display_name: user.display_name,
                role: user.role,
                is_active: user.is_active,
                version: user.session_version,
                needs_password: user.password_hash.is_none(),
            },
            invitation_sent,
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
    lock_session(&mut tx, &actor).await?;
    let old = sqlx::query_as::<_, Account>(
        "SELECT id, email, display_name, role, is_active, session_version AS version,
                (role='teacher' AND password_hash IS NULL) AS needs_password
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
    if old.needs_password && input.role != "teacher" {
        return Err(StatusCode::BAD_REQUEST);
    }
    if old.version != input.version {
        return Err(StatusCode::CONFLICT);
    }
    let updated = sqlx::query_as::<_, Account>(
        "UPDATE app_users SET email=$2, display_name=$3, role=$4, is_active=$5,
            invitation_hash=NULL, invitation_expires_at=NULL,
            session_version=session_version+1, updated_at=NOW() WHERE id=$1
         RETURNING id, email, display_name, role, is_active, session_version AS version,
                (role='teacher' AND password_hash IS NULL) AS needs_password",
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
