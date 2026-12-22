use super::*;
use accounts::{database_error, lock_session, password_digest};
use sha2::{Digest, Sha256};
use std::time::Duration;

pub(super) struct Mailer {
    client: reqwest::Client,
    endpoint: String,
    key: String,
    from: String,
    origin: String,
}

impl Mailer {
    pub(super) fn from_env(development: bool) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let setting = |name| std::env::var(name).unwrap_or_default().trim().to_owned();
        Self::configured(
            setting("RESEND_API_KEY"),
            setting("EMAIL_FROM"),
            setting("APP_PUBLIC_URL"),
            development,
        )
    }

    fn configured(
        key: String,
        from: String,
        origin: String,
        development: bool,
    ) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        if key.is_empty() && from.is_empty() && origin.is_empty() {
            return Ok(None);
        }
        if key.is_empty() || !valid_email(&from) || origin.is_empty() {
            return Err(
                "Set RESEND_API_KEY, EMAIL_FROM (address only) and APP_PUBLIC_URL together".into(),
            );
        }
        let url = reqwest::Url::parse(&origin)?;
        let local = development
            && url.scheme() == "http"
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if !(url.scheme() == "https" || local)
            || !url.username().is_empty()
            || url.password().is_some()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("APP_PUBLIC_URL must be the HTTPS origin of the frontend".into());
        }
        Ok(Some(Self {
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()?,
            endpoint: "https://api.resend.com/emails".into(),
            key,
            from,
            origin: url.origin().ascii_serialization(),
        }))
    }

    #[cfg(test)]
    pub(super) fn local(addr: SocketAddr) -> Self {
        let mut mailer = Self::configured(
            "test-key".into(),
            "team@example.com".into(),
            "https://learn.example.com/".into(),
            false,
        )
        .unwrap()
        .unwrap();
        mailer.endpoint = format!("http://{addr}/emails");
        mailer
    }

    // Keep the raw token in the fragment so it stays out of HTTP request URLs.
    pub(super) async fn send(&self, email: &str, token: &str) -> bool {
        let link = format!("{}/#set-password={token}", self.origin);
        let heading = "Welcome to the IELTS learning platform";
        let intro = "An administrator created a teacher account for you. Use this one-time link within 24 hours to set your password.";
        let help = "Then sign in with this email address. If the link expires, ask your administrator to resend it. If you weren’t expecting this invitation, you can ignore this email.";
        let text = format!("{heading}\n\n{intro}\n\n{link}\n\n{help}");
        let html = format!(
            r#"<div style="font:16px/1.5 Arial,sans-serif;color:#18212f;max-width:520px">
            <h2>{heading}</h2><p>{intro}</p>
            <p><a href="{link}" style="display:inline-block;background:#0f766e;color:white;padding:12px 18px;border-radius:8px;text-decoration:none">Set your password</a></p>
            <p>{help}</p></div>"#
        );
        let result = self
            .client
            .post(&self.endpoint)
            .bearer_auth(&self.key)
            .json(&serde_json::json!({
                "from": self.from, "to": [email],
                "subject": "Set your teacher account password", "text": text, "html": html,
            }))
            .send()
            .await;
        match result {
            Ok(response) if response.status().is_success() => true,
            Ok(response) => {
                tracing::warn!(status = %response.status(), "teacher invitation rejected");
                false
            }
            Err(_) => {
                tracing::warn!("could not send teacher invitation");
                false
            }
        }
    }
}

pub(super) fn digest(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Resend {
    version: i64,
}

pub(super) async fn resend(
    Extension(actor): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<Resend>,
) -> Result<Json<bool>, StatusCode> {
    require_role(&actor, "admin")?;
    let mailer = state
        .mailer
        .as_ref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let token = random_hex_token().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut tx = state.database.begin().await.map_err(database_error)?;
    lock_session(&mut tx, &actor).await?;
    let email = sqlx::query_scalar::<_, String>(
        "UPDATE app_users SET invitation_hash=$3, invitation_expires_at=NOW()+INTERVAL '24 hours'
         WHERE id=$1 AND session_version=$2 AND role='teacher' AND is_active
           AND password_hash IS NULL RETURNING email",
    )
    .bind(id)
    .bind(input.version)
    .bind(digest(&token))
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::CONFLICT)?;
    tx.commit().await.map_err(database_error)?;
    if !mailer.send(&email, &token).await {
        return Err(StatusCode::BAD_GATEWAY);
    }
    Ok(Json(true))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetPassword {
    token: String,
    password: String,
}

pub(super) async fn accept(
    State(state): State<AppState>,
    Json(input): Json<SetPassword>,
) -> Result<StatusCode, StatusCode> {
    if input.token.len() != 64
        || !input.token.bytes().all(|b| b.is_ascii_hexdigit())
        || !(8..=1024).contains(&input.password.len())
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let hash = digest(&input.token);
    // Reject unknown tokens before performing expensive password hashing.
    let id = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM app_users WHERE invitation_hash=$1 AND invitation_expires_at>NOW()",
    )
    .bind(&hash)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::BAD_REQUEST)?;
    let password = password_digest(input.password).await?;
    // Recheck on the write. Only one concurrent redemption can consume the link.
    sqlx::query_scalar::<_, i64>(
        "UPDATE app_users SET password_hash=$3, session_version=session_version+1,
            invitation_hash=NULL, invitation_expires_at=NULL, updated_at=NOW()
         WHERE id=$1 AND invitation_hash=$2 AND invitation_expires_at>clock_timestamp()
           AND is_active AND role='teacher' AND password_hash IS NULL RETURNING id",
    )
    .bind(id)
    .bind(hash)
    .bind(password)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::BAD_REQUEST)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_settings_require_a_complete_configuration_and_trusted_origin() {
        let configure = |url: &str, dev| {
            Mailer::configured(
                "test-key".into(),
                "team@example.com".into(),
                url.into(),
                dev,
            )
        };
        assert!(
            Mailer::configured(String::new(), String::new(), String::new(), false)
                .unwrap()
                .is_none()
        );
        for origin in [
            "",
            "http://learn.example.com",
            "https://user@learn.example.com",
            "https://learn.example.com/path",
            "https://learn.example.com/?query",
            "https://learn.example.com/#fragment",
            "http://localhost:8080",
        ] {
            assert!(configure(origin, false).is_err());
        }
        assert!(configure("http://localhost:8080", true).unwrap().is_some());
        assert!(configure("http://learn.example.com", true).is_err());
    }
}
