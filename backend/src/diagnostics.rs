//! Record outcomes at the operation boundary. HTTP status alone cannot tell
//! a saved partial result (200) from a provider limit mapped to a gateway error.
use axum::http::StatusCode;
use std::time::Instant;

pub(crate) fn http_code(status: u16) -> &'static str {
    match status {
        401 | 403 => "authorization",
        408 => "timeout",
        413 => "too_large",
        429 => "rate_limit",
        500..=599 => "provider_unavailable",
        _ => "request_rejected",
    }
}

// Keep the caller's tracing target and identical fields at both levels.
// Capacity limits stay warnings even after the final attempt.
macro_rules! provider_failure {
    ($code:expr, $retrying:expr, $($fields:tt)+) => {{
        let code = $code;
        let retrying = $retrying;
        if retrying || matches!(code, "busy" | "in_progress" | "rate_limit") {
            tracing::warn!(code, retrying, $($fields)+);
        } else {
            tracing::error!(code, retrying, $($fields)+);
        }
    }};
}
pub(crate) use provider_failure;

// Use only static operation names and categories. Never format an HTTP
// error, request, provider response or user input into a diagnostic.
pub(crate) struct ProviderCall {
    operation: &'static str,
    provider: &'static str,
    started: Instant,
}

impl ProviderCall {
    pub fn new(operation: &'static str, provider: &'static str) -> Self {
        Self {
            operation,
            provider,
            started: Instant::now(),
        }
    }

    pub fn success(&self) {
        tracing::info!(
            operation = self.operation,
            provider = self.provider,
            elapsed_ms = self.started.elapsed().as_millis() as u64,
            "provider call succeeded"
        );
    }

    pub fn failed(&self, code: &'static str) -> StatusCode {
        self.report(code, None)
    }

    fn report(&self, code: &'static str, http_status: Option<u16>) -> StatusCode {
        provider_failure!(
            code,
            false,
            operation = self.operation,
            provider = self.provider,
            http_status,
            elapsed_ms = self.started.elapsed().as_millis() as u64,
            "provider call failed"
        );
        StatusCode::BAD_GATEWAY
    }

    pub async fn send(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, StatusCode> {
        let response = request.send().await.map_err(|err| {
            self.failed(if err.is_timeout() {
                "timeout"
            } else {
                "network"
            })
        })?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            return Err(self.report(http_code(status), Some(status)));
        }
        Ok(response)
    }

    pub async fn json<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, StatusCode> {
        self.send(request).await?.json().await.map_err(|err| {
            self.failed(if err.is_timeout() {
                "timeout"
            } else {
                "invalid_response"
            })
        })
    }
}

#[cfg(test)]
pub(crate) fn capture(filter: &str) -> (tempfile::NamedTempFile, tracing::Dispatch) {
    // Other tests can be the first to reach a callsite without a subscriber.
    // Keep two dispatches registered during capture so tracing checks interest
    // per dispatcher instead of caching that other thread's disabled state.
    static BASELINE: std::sync::LazyLock<tracing::Dispatch> = std::sync::LazyLock::new(|| {
        tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default())
    });
    std::sync::LazyLock::force(&BASELINE);
    let output = tempfile::NamedTempFile::new().unwrap();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_env_filter(filter)
        .with_writer(output.reopen().unwrap())
        .finish();
    (output, tracing::Dispatch::new(subscriber))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::get};
    use tracing::instrument::WithSubscriber;

    #[tokio::test]
    async fn provider_http_errors_use_upstream_status_without_exposing_request_or_body() {
        let app = Router::new()
            .route(
                "/limited",
                get(|| async { (StatusCode::TOO_MANY_REQUESTS, "private response") }),
            )
            .route(
                "/denied",
                get(|| async { (StatusCode::FORBIDDEN, "private response") }),
            )
            .route("/invalid", get(|| async { "private response" }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let (output, subscriber) = crate::diagnostics::capture("english_platform_backend=info");
        async {
            let client = reqwest::Client::new();
            for path in ["limited", "denied", "invalid"] {
                let request = client
                    .get(format!("http://{address}/{path}?private=value"))
                    .bearer_auth("private");
                let call = ProviderCall::new("transcription", "Groq");
                assert_eq!(
                    call.json::<serde_json::Value>(request).await,
                    Err(StatusCode::BAD_GATEWAY)
                );
            }
        }
        .with_subscriber(subscriber)
        .await;
        server.abort();
        let logs = std::fs::read_to_string(output.path()).unwrap();
        assert!(!logs.contains("private"));
        let events = logs.lines().collect::<Vec<_>>();
        assert_eq!(events.len(), 3);
        assert!(
            events[0].contains("WARN")
                && events[0].contains("rate_limit")
                && events[0].contains("http_status=429")
        );
        assert!(
            events[1].contains("ERROR")
                && events[1].contains("authorization")
                && events[1].contains("http_status=403")
        );
        assert!(events[2].contains("ERROR") && events[2].contains("invalid_response"));
    }

    #[test]
    fn database_failures_do_not_print_row_data() {
        let (output, subscriber) = crate::diagnostics::capture("english_platform_backend=info");
        tracing::dispatcher::with_default(&subscriber, || {
            use crate::accounts::database_error;
            assert_eq!(
                database_error(sqlx::Error::PoolTimedOut),
                StatusCode::SERVICE_UNAVAILABLE
            );
            assert_eq!(
                database_error(sqlx::Error::Protocol("private value".into())),
                StatusCode::INTERNAL_SERVER_ERROR
            );
        });
        let logs = std::fs::read_to_string(output.path()).unwrap();
        assert!(!logs.contains("private"));
        assert!(
            logs.lines()
                .any(|l| l.contains("WARN") && l.contains("timed out"))
        );
        assert!(
            logs.lines()
                .any(|l| l.contains("ERROR") && l.contains("database operation failed"))
        );
    }
}
