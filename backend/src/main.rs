#[cfg(test)]
mod account_tests;
mod accounts;
mod assessments;
use assessments::practice;
mod assignments;
mod attendance;
mod calendar;
mod communication;
#[cfg(test)]
mod course_tests;
mod courses;
mod curricula;
mod dashboard;
mod diagnostics;
mod drafts;
mod enrollments;
mod feedback;
mod invitations;
mod lessons;
mod library;
mod materials;
mod profiles;
mod progress;
mod pronunciation;
mod transcriber;
mod transcription;
mod whisper;

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::{
    Json, Router,
    body::Body,
    extract::{Extension, Path, State},
    http::{HeaderMap, Request, StatusCode, header::AUTHORIZATION},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use rand_core::TryRng;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, postgres::PgPoolOptions};
use std::{
    net::SocketAddr,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

#[derive(Clone)]
struct AppState {
    mailer: Option<Arc<invitations::Mailer>>,
    transcriber: Option<transcription::Provider>,
    pronunciation: Option<pronunciation::Provider>,
    database: PgPool,
    jwt_keys: Arc<JwtKeys>,
    materials: materials::Storage,
}

struct JwtKeys {
    encoding: EncodingKey,
    decoding: DecodingKey,
}

impl JwtKeys {
    fn from_secret(secret: &str) -> jsonwebtoken::errors::Result<Self> {
        Ok(Self {
            encoding: EncodingKey::from_secret(secret.as_bytes())?,
            decoding: DecodingKey::from_secret(secret.as_bytes())?,
        })
    }
}

#[derive(Debug, Clone, FromRow)]
struct UserRow {
    id: i64,
    email: String,
    display_name: String,
    role: String,
    session_version: i64,
    is_active: bool,
    password_hash: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
struct AuthenticatedUser {
    session_version: i64,
    id: i64,
    email: String,
    display_name: String,
    role: String,
}

impl From<UserRow> for AuthenticatedUser {
    fn from(user: UserRow) -> Self {
        Self {
            session_version: user.session_version,
            id: user.id,
            email: user.email,
            display_name: user.display_name,
            role: user.role,
        }
    }
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
    database: &'static str,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RegisterRequest {
    email: String,
    password: String,
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct PublicUser {
    id: i64,
    email: String,
    display_name: String,
    role: String,
}

impl From<AuthenticatedUser> for PublicUser {
    fn from(user: AuthenticatedUser) -> Self {
        Self {
            id: user.id,
            email: user.email,
            display_name: user.display_name,
            role: user.role,
        }
    }
}

#[derive(Debug, Serialize)]
struct AuthResponse {
    token: String,
    user: PublicUser,
}

#[derive(Debug, Serialize)]
struct RoleResponse {
    message: &'static str,
    user: PublicUser,
}

#[derive(Debug, Serialize, FromRow, Clone)]
struct StudentCourseResponse {
    id: i64,
    title: String,
    description: String,
    target_band: Option<String>,
    duration_months: Option<i32>,
    status: String,
    lesson_count: i64,
}

#[derive(Debug, Serialize)]
struct StudentCourseDetailResponse {
    course: StudentCourseResponse,
    lessons: Vec<lessons::Lesson>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    #[serde(default)]
    session_version: i64,
    sub: String,
    email: String,
    role: String,
    exp: usize,
}

async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, StatusCode> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.database)
        .await
        .map_err(|_| {
            tracing::error!("database health check failed");
            StatusCode::SERVICE_UNAVAILABLE
        })?;

    Ok(Json(HealthResponse {
        status: "ok",
        service: "english-platform-backend",
        database: "ok",
    }))
}

async fn register(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthResponse>), StatusCode> {
    let user = accounts::create(&state.database, payload, accounts::Source::Registration).await?;
    let authenticated_user: AuthenticatedUser = user.into();
    let token = create_token(&authenticated_user, &state.jwt_keys.encoding)?;

    Ok((
        StatusCode::CREATED,
        Json(AuthResponse {
            token,
            user: authenticated_user.into(),
        }),
    ))
}

fn valid_registration(email: &str, display_name: &str, password: &str) -> bool {
    valid_identity(email, display_name) && (8..=1024).contains(&password.len())
}

fn valid_identity(email: &str, display_name: &str) -> bool {
    valid_email(email) && (1..=100).contains(&display_name.trim().chars().count())
}

fn valid_email(email: &str) -> bool {
    email.len() <= 254
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.is_empty() && !domain.contains('@')
        })
}

async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, StatusCode> {
    let email = payload.email.trim().to_lowercase();
    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, display_name, role, session_version, is_active, password_hash \
         FROM app_users WHERE email = $1",
    )
    .bind(email)
    .fetch_optional(&state.database)
    .await
    .map_err(|_| {
        tracing::error!("user lookup failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?
    .ok_or(StatusCode::UNAUTHORIZED)?;

    if !user.is_active {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let password_hash = user
        .password_hash
        .as_deref()
        .ok_or(StatusCode::UNAUTHORIZED)?;
    verify_password(&payload.password, password_hash).map_err(|_| {
        tracing::warn!("password verification failed");
        StatusCode::UNAUTHORIZED
    })?;

    // Password verification happens outside the transaction. Only issue a token
    // if the account we verified is still current, holding its lock through signing.
    let mut tx = state
        .database
        .begin()
        .await
        .map_err(accounts::database_error)?;
    let authenticated_user = sqlx::query_as::<_, AuthenticatedUser>(
        "UPDATE app_users SET last_login_at = NOW()
         WHERE id = $1 AND is_active AND session_version = $2 AND password_hash = $3
         RETURNING id, email, display_name, role, session_version",
    )
    .bind(user.id)
    .bind(user.session_version)
    .bind(password_hash)
    .fetch_optional(&mut *tx)
    .await
    .map_err(accounts::database_error)?
    .ok_or(StatusCode::UNAUTHORIZED)?;
    let token = create_token(&authenticated_user, &state.jwt_keys.encoding)?;
    tx.commit().await.map_err(accounts::database_error)?;

    Ok(Json(AuthResponse {
        token,
        user: authenticated_user.into(),
    }))
}

async fn current_user(Extension(user): Extension<AuthenticatedUser>) -> Json<PublicUser> {
    Json(user.into())
}

async fn admin_dashboard(
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<RoleResponse>, StatusCode> {
    require_role(&user, "admin")?;
    Ok(Json(RoleResponse {
        message: "admin access granted",
        user: user.into(),
    }))
}

fn valid_band(band: f64) -> bool {
    (0.0..=9.0).contains(&band) && (band * 2.0).fract() == 0.0
}

async fn list_student_courses(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<Vec<StudentCourseResponse>>, StatusCode> {
    require_role(&user, "student")?;

    let courses = sqlx::query_as::<_, StudentCourseResponse>(
        "SELECT c.id, c.title, c.description, c.target_band::text AS target_band, \
                c.duration_months, c.status, COUNT(l.id)::bigint AS lesson_count \
         FROM courses c \
         INNER JOIN enrollments e ON e.course_id = c.id \
         LEFT JOIN lessons l ON l.course_id = c.id AND l.status = 'published' \
         WHERE e.student_id = $1 AND e.status = 'active' \
           AND c.status IN ('active', 'completed') \
         GROUP BY c.id ORDER BY MAX(e.enrolled_at) DESC",
    )
    .bind(user.id)
    .fetch_all(&state.database)
    .await
    .map_err(|_| {
        tracing::error!("failed to list student courses");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    Ok(Json(courses))
}

async fn get_student_course(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course_id): Path<i64>,
) -> Result<Json<StudentCourseDetailResponse>, StatusCode> {
    require_role(&user, "student")?;

    // Keep the visibility check and lesson read together while a teacher archives.
    let mut tx = courses::begin(&state.database).await?;
    let course = sqlx::query_as::<_, StudentCourseResponse>(
        "SELECT c.id, c.title, c.description, c.target_band::text AS target_band,
                c.duration_months, c.status,
                (SELECT count(*) FROM lessons WHERE course_id=c.id AND status='published') AS lesson_count
         FROM courses c
         INNER JOIN enrollments e ON e.course_id = c.id
         WHERE c.id = $1 AND e.student_id = $2 AND e.status = 'active'
           AND c.status IN ('active', 'completed')
         FOR SHARE OF c, e",
    )
    .bind(course_id)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(accounts::database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;

    let lessons = lessons::read(&mut tx, course_id, true).await?;
    tx.commit().await.map_err(accounts::database_error)?;
    Ok(Json(StudentCourseDetailResponse { course, lessons }))
}

async fn auth_middleware(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let authentication_result = match bearer_token(request.headers()) {
        Some(value) => authenticate_token(&state, value).await,
        None => Err(StatusCode::UNAUTHORIZED),
    };
    let user = match authentication_result {
        Ok(user) => user,
        Err(status) => return status.into_response(),
    };

    request.extensions_mut().insert(user);
    next.run(request).await
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

async fn authenticate_token(
    state: &AppState,
    token: &str,
) -> Result<AuthenticatedUser, StatusCode> {
    let token_data = decode::<Claims>(
        token,
        &state.jwt_keys.decoding,
        &Validation::new(Algorithm::HS256),
    )
    .map_err(|_| StatusCode::UNAUTHORIZED)?;

    let user_id = token_data
        .claims
        .sub
        .parse::<i64>()
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, display_name, role, session_version, is_active, password_hash \
         FROM app_users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(&state.database)
    .await
    .map_err(|_| {
        tracing::error!("session lookup failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })?
    .ok_or(StatusCode::UNAUTHORIZED)?;

    if !user.is_active || user.session_version != token_data.claims.session_version {
        return Err(StatusCode::UNAUTHORIZED);
    }

    Ok(user.into())
}

fn creation_key(headers: &HeaderMap) -> Result<&str, StatusCode> {
    headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .filter(|key| {
            (1..=128).contains(&key.len())
                && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .ok_or(StatusCode::BAD_REQUEST)
}

fn require_role(user: &AuthenticatedUser, expected_role: &str) -> Result<(), StatusCode> {
    if user.role == expected_role {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
}

fn verify_password(
    password: &str,
    password_hash: &str,
) -> Result<(), argon2::password_hash::Error> {
    let parsed_hash = PasswordHash::new(password_hash)?;
    Argon2::default().verify_password(password.as_bytes(), &parsed_hash)
}

fn create_token(user: &AuthenticatedUser, key: &EncodingKey) -> Result<String, StatusCode> {
    let expiration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| {
            tracing::error!("token clock invalid");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .as_secs()
        .saturating_add(24 * 60 * 60) as usize;
    let claims = Claims {
        session_version: user.session_version,
        sub: user.id.to_string(),
        email: user.email.clone(),
        role: user.role.clone(),
        exp: expiration,
    };

    encode(&Header::default(), &claims, key).map_err(|_| {
        tracing::error!("token creation failed");
        StatusCode::INTERNAL_SERVER_ERROR
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    // Enable application outcomes by default. Respect explicit operator filters.
    let mut filter = tracing_subscriber::EnvFilter::from_default_env();
    if std::env::var("RUST_LOG")
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        filter = filter.add_directive("english_platform_backend=info".parse()?);
    }
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let args: Vec<_> = std::env::args().skip(1).collect();
    if args
        .first()
        .is_some_and(|arg| arg == "reset-admin-password")
    {
        return accounts::recover_admin(&args).await;
    }
    let development = std::env::var("APP_ENV").as_deref() == Ok("development");
    let database_url = if development {
        std::env::var("DATABASE_URL").unwrap_or_else(|_| {
            "postgres://english_platform:english_platform_dev@localhost:5432/english_platform"
                .to_owned()
        })
    } else {
        std::env::var("DATABASE_URL")?
    };
    let jwt_keys = if args.is_empty() {
        Some(JwtKeys::from_secret(&server_secret()?)?)
    } else {
        None
    };
    let database = PgPoolOptions::new()
        .max_connections(5)
        // Release idle sockets before a serverless database suspends.
        .idle_timeout(std::time::Duration::from_secs(90))
        .connect(&database_url)
        .await
        .inspect_err(|_| tracing::error!("database connection failed"))?;

    // Migrations are embedded into the backend binary and applied on startup.
    sqlx::migrate!("./migrations")
        .run(&database)
        .await
        .inspect_err(|_| tracing::error!("database migration failed"))?;

    tracing::info!("database connected and migrations applied");

    let Some(jwt_keys) = jwt_keys else {
        return accounts::bootstrap(&database, &args).await;
    };
    let app_state = AppState {
        mailer: invitations::Mailer::from_env(development)?.map(Arc::new),
        transcriber: transcription::Provider::from_env()?,
        pronunciation: pronunciation::Provider::from_env(),
        materials: materials::Storage::from_env()?,
        database,
        jwt_keys: Arc::new(jwt_keys),
    };
    tokio::spawn(
        app_state
            .materials
            .clone()
            .cleanup_loop(app_state.database.clone()),
    );
    tokio::spawn(drafts::cleanup(app_state.database.clone()));
    let mut app = router(app_state);
    if development {
        app = app.layer(CorsLayer::permissive());
    }
    let address: SocketAddr = "0.0.0.0:3000".parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;

    tracing::info!(%address, "backend listening");
    axum::serve(listener, app).await?;

    Ok(())
}

fn router(app_state: AppState) -> Router {
    let protected_routes = Router::new()
        .route("/api/auth/me", get(current_user))
        .route("/api/inbox/announcements", post(communication::announce))
        .route(
            "/api/inbox",
            get(communication::inbox).patch(communication::update),
        )
        .route(
            "/api/courses/{course_id}/messages",
            get(communication::history).post(communication::send),
        )
        .route(
            "/api/courses/{course_id}/messages/{message_id}",
            post(communication::safety),
        )
        .route("/api/admin/message-reports", get(communication::reports))
        .route(
            "/api/admin/message-reports/{id}",
            axum::routing::patch(communication::resolve),
        )
        .route("/api/student/dashboard", get(dashboard::student))
        // Standalone assessments have no release, student consent or sharing routes.
        .route(
            "/api/tools/assignment-files",
            post(assignments::files::upload),
        )
        .route(
            "/api/tools/assignment-files/{id}",
            get(assignments::files::download),
        )
        .route(
            "/api/tools/transcriber",
            get(transcriber::list).post(transcriber::create),
        )
        .route(
            "/api/tools/transcriber/folders",
            post(transcriber::folders::create),
        )
        .route(
            "/api/tools/transcriber/folders/{id}",
            axum::routing::put(transcriber::folders::rename).delete(transcriber::folders::remove),
        )
        .route(
            "/api/tools/transcriber/move",
            axum::routing::put(transcriber::folders::relocate),
        )
        .route(
            "/api/tools/transcriber/{id}",
            get(transcriber::detail).delete(transcriber::remove),
        )
        .route(
            "/api/tools/transcriber/{id}/pronunciation",
            get(pronunciation::status).post(pronunciation::assess),
        )
        .route(
            "/api/tools/transcriber/{id}/regenerate",
            post(transcriber::part_one::regenerate),
        )
        .route(
            "/api/tools/transcriber/{id}/overall",
            post(transcriber::suggest),
        )
        .route(
            "/api/tools/transcriber/{id}/preview",
            post(transcriber::preview_action),
        )
        .route(
            "/api/tools/drafts/transcriber/{id}",
            get(transcriber::read).put(transcriber::save),
        )
        .route(
            "/api/courses/{course}/transcriber",
            get(transcriber::list).post(transcriber::create),
        )
        .route(
            "/api/courses/{course}/transcriber/{id}",
            get(transcriber::detail)
                .post(transcriber::release)
                .delete(transcriber::remove),
        )
        .route(
            "/api/courses/{course}/transcriber/{id}/pronunciation",
            get(pronunciation::status).post(pronunciation::assess),
        )
        .route(
            "/api/courses/{course}/transcriber/{id}/overall",
            post(transcriber::suggest),
        )
        .route(
            "/api/courses/{course}/transcriber/{id}/preview",
            post(transcriber::preview_action),
        )
        .route(
            "/api/courses/{course}/transcriber/{id}/consent",
            axum::routing::put(transcriber::consent),
        )
        .route(
            "/api/courses/{course}/transcriber/{id}/transcript",
            post(transcription::generate_review),
        )
        .route(
            "/api/courses/{course}/drafts/transcriber/{id}",
            get(transcriber::read).put(transcriber::save),
        )
        .route(
            "/api/courses/{course}/practice",
            get(practice::list).post(practice::publish),
        )
        .route(
            "/api/courses/{course}/practice/{id}",
            get(practice::detail).post(practice::action),
        )
        .route(
            "/api/courses/{course}/drafts/practice/{id}/{number}",
            get(practice::read).put(practice::save),
        )
        .route("/api/student/courses", get(list_student_courses))
        .route("/api/student/courses/{course_id}", get(get_student_course))
        .route(
            "/api/courses/{course}/drafts/{kind}/{item}/{part}",
            get(drafts::read).put(drafts::save),
        )
        .route(
            "/api/courses/{course_id}/assessments/{id}/start",
            post(assessments::start),
        )
        .route(
            "/api/courses/{course_id}/assessments",
            get(assessments::list).post(assessments::create),
        )
        .route(
            "/api/courses/{course_id}/assessments/{id}",
            get(assessments::detail).patch(assessments::change),
        )
        .route(
            "/api/courses/{course_id}/assessments/{id}/submissions",
            post(assessments::submit),
        )
        .route(
            "/api/courses/{course_id}/assessments/{id}/submissions/{submission}",
            axum::routing::patch(assessments::grade),
        )
        .route(
            "/api/courses/{course_id}/assignments",
            get(assignments::list).post(assignments::create),
        )
        .route(
            "/api/courses/{course_id}/assignments/{assignment}/attempts",
            get(assignments::attempts).post(assignments::submit),
        )
        .route(
            "/api/courses/{course_id}/assignments/{assignment}/attempts/{attempt}",
            axum::routing::patch(assignments::review),
        )
        .route(
            "/api/courses/{course_id}/assignments/{assignment}/attempts/{attempt}/transcript",
            post(transcription::generate),
        )
        .route(
            "/api/courses/{course_id}/assignment-files",
            post(assignments::files::upload),
        )
        .route(
            "/api/courses/{course_id}/assignment-files/{file}",
            get(assignments::files::download),
        )
        .route(
            "/api/calendar/{id}/attendance",
            get(attendance::list).patch(attendance::save),
        )
        .route("/api/courses/{course_id}/progress", get(progress::report))
        .route(
            "/api/courses/{course_id}/progress/lessons/{lesson}",
            axum::routing::patch(progress::update_lesson),
        )
        .route("/api/calendar", get(calendar::list).post(calendar::create))
        .route("/api/calendar/{id}", axum::routing::patch(calendar::change))
        .route(
            "/api/teacher/library",
            get(library::list).post(library::create),
        )
        .route(
            "/api/teacher/library/{id}",
            get(library::detail).put(library::revise),
        )
        .route("/api/curriculum-workspace", get(curricula::workspace))
        .route("/api/teacher/proposals", post(curricula::submit))
        .route(
            "/api/teacher/proposals/{id}",
            axum::routing::put(curricula::resubmit),
        )
        .route(
            "/api/admin/proposals/{id}",
            axum::routing::patch(curricula::review),
        )
        .route(
            "/api/admin/curricula/{id}/publish",
            post(curricula::publish),
        )
        .route(
            "/api/teacher/curricula/{id}/courses",
            post(curricula::reuse),
        )
        .route("/api/teacher/dashboard", get(dashboard::teacher))
        .route("/api/teacher/comments", post(dashboard::save_comment))
        .route(
            "/api/teacher/comments/{id}",
            axum::routing::delete(dashboard::remove_comment),
        )
        .route(
            "/api/teacher/courses",
            get(courses::list).post(courses::create),
        )
        .route(
            "/api/teacher/courses/{course_id}",
            axum::routing::patch(courses::change),
        )
        .route(
            "/api/teacher/courses/{course}/lessons",
            get(lessons::list).post(lessons::create),
        )
        .route(
            "/api/teacher/courses/{course}/lessons/{lesson}",
            axum::routing::patch(lessons::change),
        )
        .route(
            "/api/teacher/courses/{course}/lessons/{lesson}/materials",
            post(materials::upload),
        )
        .route(
            "/api/teacher/courses/{course}/lessons/{lesson}/materials/{id}",
            axum::routing::delete(materials::remove),
        )
        .route(
            "/api/teacher/courses/{course}/lessons/{lesson}/uploads",
            post(materials::direct::start),
        )
        .route(
            "/api/teacher/courses/{course}/lessons/{lesson}/uploads/complete",
            post(materials::direct::complete),
        )
        .route("/api/materials/{id}", get(materials::download))
        .route("/api/admin/courses", get(enrollments::admin_courses))
        .route(
            "/api/courses/{course_id}/enrollments",
            get(enrollments::list).post(enrollments::enroll),
        )
        .route(
            "/api/courses/{course_id}/enrollments/{student_id}",
            axum::routing::delete(enrollments::remove).patch(enrollments::timing),
        )
        .route("/api/admin/dashboard", get(admin_dashboard))
        .route("/api/admin/users", get(accounts::list).post(accounts::add))
        .route("/api/admin/users/{id}", axum::routing::put(accounts::edit))
        .route(
            "/api/admin/users/{id}/invitation",
            post(invitations::resend),
        )
        .route("/api/profile", get(profiles::read).put(profiles::save))
        .layer(middleware::from_fn_with_state(
            app_state.clone(),
            auth_middleware,
        ));
    Router::new()
        // Process-only probe. Keep /api/health as the explicit database check.
        .route("/api/live", get(|| async { StatusCode::NO_CONTENT }))
        .route("/api/health", get(health))
        .route("/api/auth/register", post(register))
        .route("/api/auth/login", post(login))
        .route("/api/auth/set-password", post(invitations::accept))
        .merge(protected_routes)
        .with_state(app_state)
        // The static host's header rules may not apply to proxied API responses.
        .layer(middleware::map_response(
            |mut response: Response| async move {
                response.headers_mut().insert(
                    axum::http::header::CACHE_CONTROL,
                    axum::http::HeaderValue::from_static("private, no-store"),
                );
                response
            },
        ))
        // Provider limits can be mapped to 502/503. Only the operation knows
        // whether to warn or alert. Avoid a duplicate generic 5xx error.
        .layer(TraceLayer::new_for_http().on_failure(()).make_span_with(
            |request: &Request<Body>| tracing::debug_span!("request", method = %request.method()),
        ))
}

fn server_secret() -> std::io::Result<String> {
    let app_environment = std::env::var("APP_ENV").unwrap_or_else(|_| "production".to_owned());
    let jwt_secret = match std::env::var("JWT_SECRET") {
        Ok(secret) if !secret.trim().is_empty() => secret,
        _ if app_environment == "development" => {
            tracing::warn!(
                "JWT_SECRET is not set; generating a temporary development secret for this process"
            );
            random_hex_token()?
        }
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "JWT_SECRET must be set to a non-empty secret unless APP_ENV=development",
            ));
        }
    };
    if app_environment != "development"
        && (jwt_secret.trim().len() < 32 || jwt_secret == "replace-this-with-a-long-random-secret")
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Use a new random JWT_SECRET of at least 32 bytes",
        ));
    }
    Ok(jwt_secret)
}

fn random_hex_token() -> std::io::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::SysRng
        .try_fill_bytes(&mut bytes)
        .inspect_err(|_| tracing::error!("random token generation failed"))
        .map_err(std::io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(role: &str) -> AuthenticatedUser {
        AuthenticatedUser {
            id: 1,
            session_version: 0,
            email: "test@example.com".to_owned(),
            display_name: "Test User".to_owned(),
            role: role.to_owned(),
        }
    }

    #[test]
    fn development_secret_encodes_32_random_bytes_as_hex() {
        let secret = random_hex_token().unwrap();
        assert_eq!(secret.len(), 64);
        assert!(secret.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn jwt_keys_reject_empty_secret() {
        assert!(JwtKeys::from_secret("").is_err());
    }

    #[test]
    fn role_guard_allows_matching_role_and_rejects_other_roles() {
        assert_eq!(require_role(&user("teacher"), "teacher"), Ok(()));
        assert_eq!(
            require_role(&user("student"), "teacher"),
            Err(StatusCode::FORBIDDEN)
        );
    }

    #[test]
    fn password_hash_verifies_only_original_password() {
        let hash = hash_password("password123").expect("hash password");
        assert!(verify_password("password123", &hash).is_ok());
        assert!(verify_password("wrong-password", &hash).is_err());
    }

    #[test]
    fn bearer_token_parser_requires_bearer_scheme() {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, "Bearer abc".parse().unwrap());
        assert_eq!(bearer_token(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, "Basic abc".parse().unwrap());
        assert_eq!(bearer_token(&headers), None);
    }

    #[test]
    fn registration_validation_rejects_invalid_fields() {
        assert!(!valid_registration("invalid", "Student", "password123"));
        assert!(!valid_registration(
            "student@example.com",
            " ",
            "password123"
        ));
        assert!(!valid_registration(
            "student@example.com",
            "Student",
            "short"
        ));
    }

    #[test]
    fn registration_validation_accepts_valid_input() {
        assert!(valid_registration(
            "student@example.com",
            "Student",
            "password123"
        ));
    }
}
