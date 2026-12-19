use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::net::SocketAddr;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

#[derive(Clone)]
struct AppState {
    database: PgPool,
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
    database: &'static str,
}

async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, StatusCode> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.database)
        .await
        .map_err(|error| {
            tracing::error!(%error, "database health check failed");
            StatusCode::SERVICE_UNAVAILABLE
        })?;

    Ok(Json(HealthResponse {
        status: "ok",
        service: "english-platform-backend",
        database: "ok",
    }))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://english_platform:english_platform_dev@localhost:5432/english_platform"
            .to_owned()
    });
    let database = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    // Migrations are embedded into the backend binary and applied on startup.
    sqlx::migrate!("./migrations").run(&database).await?;

    tracing::info!("database connected and migrations applied");

    let app = Router::new()
        .route("/api/health", get(health))
        .with_state(AppState { database })
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let address: SocketAddr = "0.0.0.0:3000".parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;

    tracing::info!(%address, "backend listening");
    axum::serve(listener, app).await?;

    Ok(())
}
