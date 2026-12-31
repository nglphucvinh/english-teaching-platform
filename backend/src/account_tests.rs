// Each test runs the actual HTTP router with a freshly migrated SQLx database.
use super::*;
use serde_json::{Value, json};
use tower::ServiceExt;

pub(super) struct Client(pub(super) Router);

impl Client {
    pub(super) fn new(pool: &PgPool) -> Self {
        Self::with_transcriber(pool, None)
    }

    pub(super) fn with_transcriber(
        pool: &PgPool,
        transcriber: Option<transcription::Provider>,
    ) -> Self {
        Self::with_storage(
            pool,
            transcriber,
            materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        )
    }

    pub(super) fn with_storage(
        pool: &PgPool,
        transcriber: Option<transcription::Provider>,
        materials: materials::Storage,
    ) -> Self {
        Self::configured(pool, transcriber, materials, None)
    }

    fn configured(
        pool: &PgPool,
        transcriber: Option<transcription::Provider>,
        materials: materials::Storage,
        mailer: Option<Arc<invitations::Mailer>>,
    ) -> Self {
        Self::with_pronunciation(pool, transcriber, materials, mailer, None)
    }

    pub(super) fn with_pronunciation(
        pool: &PgPool,
        transcriber: Option<transcription::Provider>,
        materials: materials::Storage,
        mailer: Option<Arc<invitations::Mailer>>,
        pronunciation: Option<pronunciation::Provider>,
    ) -> Self {
        let secret = random_hex_token().unwrap();
        Self(router(AppState {
            pronunciation,
            mailer,
            transcriber,
            materials,
            database: pool.clone(),
            jwt_keys: Arc::new(JwtKeys::from_secret(&secret).unwrap()),
        }))
    }

    pub(super) async fn request(
        &self,
        method: &str,
        path: &str,
        token: &str,
        data: Value,
    ) -> Response {
        self.raw(method, path, token, Body::from(data.to_string()), None)
            .await
    }

    pub(super) async fn raw(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Body,
        extra: Option<(&'static str, &str)>,
    ) -> Response {
        let key = (method == "POST" && path.contains("/assignment-files"))
            .then(|| random_hex_token().unwrap());
        self.with_upload_key(method, path, token, body, extra, key.as_deref())
            .await
    }

    pub(super) async fn with_upload_key(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Body,
        extra: Option<(&'static str, &str)>,
        key: Option<&str>,
    ) -> Response {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("Content-Type", "application/json");
        if let Some(key) = key {
            request = request.header("Idempotency-Key", key);
        }
        if let Some((name, value)) = extra {
            request = request.header(name, value);
        } else if method == "POST"
            && (path.ends_with("/lessons")
                || path.ends_with("/practice")
                || matches!(path, "/api/teacher/proposals" | "/api/teacher/library"))
        {
            request = request.header("Idempotency-Key", random_hex_token().unwrap());
        }
        if !token.is_empty() {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        self.0
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap()
    }

    pub(super) async fn call(
        &self,
        method: &str,
        path: &str,
        token: &str,
        data: Value,
        expected: u16,
    ) -> Value {
        let response = self.request(method, path, token, data).await;
        assert_eq!(response.status(), expected, "{method} {path}");
        assert_eq!(
            response.headers()["cache-control"],
            "private, no-store",
            "{method} {path}"
        );
        if !response.status().is_success() {
            return Value::Null;
        }
        let body = axum::body::to_bytes(response.into_body(), 100_000)
            .await
            .unwrap();
        let result: Value = serde_json::from_slice(&body).unwrap();
        assert!(!result.to_string().contains("password_hash"));
        result
    }

    pub(super) async fn login(&self, email: &str, expected: u16) -> Value {
        self.call(
            "POST",
            "/api/auth/login",
            "",
            json!({"email":email,"password":"example-password"}),
            expected,
        )
        .await
    }

    pub(super) async fn admin(&self, pool: &PgPool) -> String {
        accounts::create(pool, admin_request(), accounts::Source::Bootstrap)
            .await
            .unwrap();
        self.login("admin@example.com", 200).await["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

fn admin_request() -> RegisterRequest {
    RegisterRequest {
        email: "admin@example.com".into(),
        display_name: "Admin".into(),
        password: "example-password".into(),
    }
}

fn new_teacher() -> Value {
    json!({"role":"teacher", "email":"Teacher@example.com","display_name":"Lee","password":"example-password"})
}

const USERS: &str = "/api/admin/users";
const PROFILE: &str = "/api/profile";

#[sqlx::test]
async fn admin_lifecycle_and_session_revocation(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let mut second = admin_request();
    second.email = "another@example.com".into();
    assert_eq!(
        accounts::create(&pool, second, accounts::Source::Bootstrap)
            .await
            .unwrap_err(),
        StatusCode::CONFLICT
    );
    let account = client.call("POST", USERS, &admin, new_teacher(), 201).await;
    assert_eq!(account["email"], "teacher@example.com");
    client.call("POST", USERS, &admin, new_teacher(), 409).await;
    let page = client
        .call("GET", "/api/admin/users?q=LEE", &admin, Value::Null, 200)
        .await;
    assert_eq!(page["users"], json!([account]));
    let path = format!("{USERS}/{}", account["id"]);
    let login = client.login("teacher@example.com", 200).await;
    let teacher = login["token"].as_str().unwrap();
    let profile = json!({"version":0,"role":"teacher","biography":"IELTS teacher","teaching_experience_years":4,"certifications":"CELTA"});
    check_profile_updates(&client, teacher, profile).await;

    let mut edit = json!({"email":"new@example.com","display_name":"Lee Nguyen","role":"teacher","is_active":false,"version":0});
    client.call("PUT", &path, &admin, edit.clone(), 200).await;
    client.call("PUT", &path, &admin, edit.clone(), 409).await;
    client.login("new@example.com", 401).await;
    client
        .call("GET", "/api/auth/me", teacher, Value::Null, 401)
        .await;
    edit["version"] = json!(1);
    edit["is_active"] = json!(true);
    edit["role"] = json!("student");
    client.call("PUT", &path, &admin, edit, 200).await;
    client
        .call("GET", "/api/auth/me", teacher, Value::Null, 401)
        .await;
    let login = client.login("new@example.com", 200).await;
    let student = login["token"].as_str().unwrap();
    assert_eq!(
        client.call("GET", PROFILE, student, Value::Null, 200).await["role"],
        "student"
    );
    client
        .call("GET", "/api/teacher/courses", student, Value::Null, 403)
        .await;
    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM account_audit ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(actions, ["bootstrap", "create", "update", "update"]);
}

#[sqlx::test]
async fn public_signup_and_admin_boundaries(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let mut elevated = new_teacher();
    elevated["role"] = json!("admin");
    client
        .call("POST", USERS, &admin, elevated.clone(), 400)
        .await;
    client
        .call("POST", "/api/auth/register", "", elevated, 422)
        .await;
    client.call("GET", USERS, "", Value::Null, 401).await;
    let teacher = client.call("POST", USERS, &admin, new_teacher(), 201).await;
    let teacher_login = client.login("teacher@example.com", 200).await;
    let signup =
        json!({"email":"s@example.com","display_name":"Sam","password":"example-password"});
    let student = client
        .call("POST", "/api/auth/register", "", signup, 201)
        .await;
    assert_eq!(student["user"]["role"], "student");
    let mut edit = json!({"role":"teacher","email":"t@example.com","display_name":"Sam","is_active":true,"version":0});
    for login in [&student, &teacher_login] {
        let token = login["token"].as_str().unwrap();
        let path = format!("{USERS}/{}", login["user"]["id"]);
        client.call("GET", USERS, token, Value::Null, 403).await;
        client.call("POST", USERS, token, new_teacher(), 403).await;
        client.call("PUT", &path, token, edit.clone(), 403).await;
    }
    let admin_id = client.login("admin@example.com", 200).await["user"]["id"].clone();
    client
        .call(
            "PUT",
            &format!("{USERS}/{admin_id}"),
            &admin,
            edit.clone(),
            403,
        )
        .await;
    edit["role"] = json!("admin");
    client
        .call(
            "PUT",
            &format!("{USERS}/{}", teacher["id"]),
            &admin,
            edit,
            400,
        )
        .await;
    let token = student["token"].as_str().unwrap();
    let mut profile = json!({"version":0,"role":"student","learning_goals":"IELTS","target_band":7.5,"current_band":6.0});
    client
        .call(
            "PUT",
            PROFILE,
            teacher_login["token"].as_str().unwrap(),
            profile.clone(),
            403,
        )
        .await;
    check_profile_updates(&client, token, profile.clone()).await;
    profile["target_band"] = json!(7.1);
    client.call("PUT", PROFILE, token, profile, 400).await;
}

#[sqlx::test]
async fn directory_paginates_and_searches_literal_text(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    sqlx::query(
        "INSERT INTO app_users (email, display_name, role)
                 SELECT 'person_' || n || '@example.com', 'Student ' || n, 'student'
                 FROM generate_series(1, 26) AS n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let page = client
        .call(
            "GET",
            "/api/admin/users?q=PERSON_",
            &admin,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(page["has_more"], true);
    assert_eq!(page["users"].as_array().unwrap().len(), 25);
    let after = page["users"][24]["id"].as_i64().unwrap();
    let page = client
        .call(
            "GET",
            &format!("{USERS}?q=person_&after={after}"),
            &admin,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(page["has_more"], false);
    assert_eq!(page["users"].as_array().unwrap().len(), 1);
    assert!(page["users"][0]["id"].as_i64().unwrap() > after);
    let empty = client
        .call("GET", "/api/admin/users?q=%25", &admin, Value::Null, 200)
        .await;
    assert_eq!(empty["users"], json!([]));
}

// Exercise both profile types with two tabs holding the same original version.
async fn check_profile_updates(client: &Client, token: &str, mut edit: Value) {
    let stale = client.call("GET", PROFILE, token, Value::Null, 200).await;
    assert_eq!(stale["version"], edit["version"]);
    let saved = client.call("PUT", PROFILE, token, edit.clone(), 200).await;
    edit["version"] = json!(1);
    assert_eq!(saved, edit);
    client.call("PUT", PROFILE, token, stale, 409).await;
    assert_eq!(
        client.call("GET", PROFILE, token, Value::Null, 200).await,
        saved
    );
    let next = client.call("PUT", PROFILE, token, saved, 200).await;
    assert_eq!(next["version"], 2);
}

#[sqlx::test]
async fn admin_recovery_is_scoped_audited_and_revokes_sessions(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    client.call("POST", USERS, &admin, new_teacher(), 201).await;
    let new_password = "new-admin-password";
    assert_eq!(
        accounts::reset_admin_password(&pool, "teacher@example.com", new_password.into()).await,
        Err(StatusCode::NOT_FOUND)
    );
    assert_eq!(
        accounts::reset_admin_password(&pool, "admin@example.com", "short".into()).await,
        Err(StatusCode::BAD_REQUEST)
    );
    client.call("GET", USERS, &admin, Value::Null, 200).await;
    accounts::reset_admin_password(&pool, "Admin@example.com", new_password.into())
        .await
        .unwrap();
    client.call("GET", USERS, &admin, Value::Null, 401).await;
    client.login("admin@example.com", 401).await;
    let login = client
        .call(
            "POST",
            "/api/auth/login",
            "",
            json!({"email":"admin@example.com","password":new_password}),
            200,
        )
        .await;
    client
        .call(
            "GET",
            USERS,
            login["token"].as_str().unwrap(),
            Value::Null,
            200,
        )
        .await;
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account_audit WHERE action='admin_password_reset'
         AND operator_role=current_user AND actor_id IS NULL AND target_id=$1",
    )
    .bind(login["user"]["id"].as_i64().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}

// Hold an uncommitted edit so middleware and password verification see the
// previous row. Release it only once the request is waiting on that transaction.
async fn commit_when_blocked(mut edit: sqlx::Transaction<'_, sqlx::Postgres>) {
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let blocked: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE NOT granted
                 AND locktype='transactionid' AND transactionid=pg_current_xact_id()::xid)",
            )
            .fetch_one(&mut *edit)
            .await
            .unwrap();
            if blocked {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("request did not wait for the account edit");
    edit.commit().await.unwrap();
}

#[sqlx::test]
async fn teacher_write_rechecks_session_after_deactivation(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    client.call("POST", USERS, &admin, new_teacher(), 201).await;
    let login = client.login("teacher@example.com", 200).await;
    let token = login["token"].as_str().unwrap();
    let course = json!({"title":"Writing","description":"IELTS"});
    client
        .call("POST", "/api/teacher/courses", token, course, 201)
        .await;
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("UPDATE app_users SET is_active=false, session_version=session_version+1 WHERE role='teacher'")
        .execute(&mut *edit).await.unwrap();
    let request = client.call(
        "POST",
        "/api/teacher/courses",
        token,
        json!({"title":"Speaking","description":"IELTS"}),
        401,
    );
    tokio::join!(request, commit_when_blocked(edit));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM courses")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test]
async fn concurrent_account_edit_rejects_stale_login(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    client.call("POST", USERS, &admin, new_teacher(), 201).await;
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("UPDATE app_users SET session_version=session_version+1, display_name='New name' WHERE role='teacher'")
        .execute(&mut *edit).await.unwrap();
    tokio::join!(
        client.login("teacher@example.com", 401),
        commit_when_blocked(edit)
    );
    let login = client.login("teacher@example.com", 200).await;
    assert_eq!(login["user"]["display_name"], "New name");
    client
        .call(
            "GET",
            "/api/auth/me",
            login["token"].as_str().unwrap(),
            Value::Null,
            200,
        )
        .await;
}

async fn mail_client(
    pool: &PgPool,
    fail_first: bool,
) -> (Client, tokio::sync::mpsc::UnboundedReceiver<Value>) {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let fail = Arc::new(std::sync::atomic::AtomicBool::new(fail_first));
    let router = Router::new().route(
        "/emails",
        post(
            move |headers: HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers[AUTHORIZATION], "Bearer test-key");
                tx.send(body).unwrap();
                if fail.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    StatusCode::BAD_GATEWAY
                } else {
                    StatusCode::OK
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mailer = invitations::Mailer::local(listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = Client::configured(
        pool,
        None,
        materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        Some(Arc::new(mailer)),
    );
    (client, rx)
}

fn invitation_token(message: Value, email: &str) -> String {
    assert_eq!(message["from"], "team@example.com");
    assert_eq!(message["to"], json!([email]));
    let token = message["text"]
        .as_str()
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("https://learn.example.com/#set-password="))
        .unwrap();
    assert_eq!(token.len(), 64);
    assert!(message["html"].as_str().unwrap().contains(&format!(
        r#"href="https://learn.example.com/#set-password={token}""#
    )));
    token.into()
}

const SET_PASSWORD: &str = "/api/auth/set-password";

#[sqlx::test]
async fn teacher_invitation_is_single_use_and_only_for_new_teachers(pool: PgPool) {
    let (client, mut inbox) = mail_client(&pool, false).await;
    let admin = client.admin(&pool).await;
    let page = client.call("GET", USERS, &admin, Value::Null, 200).await;
    assert_eq!(page["teacher_invitations"], true);
    client.call("POST", USERS, &admin, new_teacher(), 400).await;
    let mut teacher = new_teacher();
    teacher.as_object_mut().unwrap().remove("password");
    let account = client
        .call("POST", USERS, &admin, teacher.clone(), 201)
        .await;
    assert_eq!(account["needs_password"], true);
    assert_eq!(account["invitation_sent"], true);
    let email = "teacher@example.com";
    let token = invitation_token(inbox.try_recv().unwrap(), email);
    assert!(!account.to_string().contains(&token));
    let stored = sqlx::query_scalar::<_, Vec<u8>>(
        "SELECT invitation_hash FROM app_users WHERE email=$1 AND password_hash IS NULL",
    )
    .bind(email)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, invitations::digest(&token));
    client.login(email, 401).await;
    client.call("POST", USERS, &admin, teacher, 409).await;
    let student = json!({"role":"student","email":"s@example.com","display_name":"Sam","password":"example-password"});
    client.call("POST", USERS, &admin, student, 201).await;
    let login = client.login("s@example.com", 200).await;
    let resend = format!("{USERS}/{}/invitation", account["id"]);
    client
        .call(
            "POST",
            &resend,
            login["token"].as_str().unwrap(),
            json!({"version":0}),
            403,
        )
        .await;
    client
        .call(
            "POST",
            SET_PASSWORD,
            "",
            json!({"token":token,"password":"short"}),
            400,
        )
        .await;
    let data = json!({"token":token,"password":"my-own-password"});
    let (a, b) = tokio::join!(
        client.request("POST", SET_PASSWORD, "", data.clone()),
        client.request("POST", SET_PASSWORD, "", data.clone()),
    );
    let mut statuses = [a.status().as_u16(), b.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [204, 400]);
    client.call("POST", SET_PASSWORD, "", data, 400).await;
    let signed_in = client
        .call(
            "POST",
            "/api/auth/login",
            "",
            json!({"email":email,"password":"my-own-password"}),
            200,
        )
        .await;
    assert_eq!(signed_in["user"]["role"], "teacher");
    client
        .call("POST", &resend, &admin, json!({"version":1}), 409)
        .await;
    assert!(inbox.try_recv().is_err());
}

#[sqlx::test]
async fn failed_delivery_can_be_retried_and_old_invitations_are_invalid(pool: PgPool) {
    let (client, mut inbox) = mail_client(&pool, true).await;
    let admin = client.admin(&pool).await;
    let teacher = json!({"role":"teacher","email":"t@example.com","display_name":"Lee"});
    let account = client.call("POST", USERS, &admin, teacher, 201).await;
    assert_eq!(account["invitation_sent"], false);
    let path = format!("{USERS}/{}", account["id"]);
    let resend = format!("{path}/invitation");
    let attempt = |token: String| json!({"token":token,"password":"example-password"});
    let old = invitation_token(inbox.try_recv().unwrap(), "t@example.com");
    client
        .call("POST", &resend, &admin, json!({"version":0}), 200)
        .await;
    let expired = invitation_token(inbox.try_recv().unwrap(), "t@example.com");
    client
        .call("POST", SET_PASSWORD, "", attempt(old), 400)
        .await;
    sqlx::query(
        "UPDATE app_users SET invitation_expires_at=NOW() WHERE invitation_hash IS NOT NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    client
        .call("POST", SET_PASSWORD, "", attempt(expired), 400)
        .await;
    client
        .call("POST", &resend, &admin, json!({"version":0}), 200)
        .await;
    let stale = invitation_token(inbox.try_recv().unwrap(), "t@example.com");
    let mut edit = json!({"role":"teacher","email":"new@example.com","display_name":"Lee","version":0,"is_active":false});
    client.call("PUT", &path, &admin, edit.clone(), 200).await;
    client
        .call("POST", &resend, &admin, json!({"version":1}), 409)
        .await;
    edit["is_active"] = json!(true);
    edit["version"] = json!(1);
    client.call("PUT", &path, &admin, edit, 200).await;
    client
        .call("POST", SET_PASSWORD, "", attempt(stale), 400)
        .await;
    client
        .call("POST", &resend, &admin, json!({"version":0}), 409)
        .await;
    client
        .call("POST", &resend, &admin, json!({"version":2}), 200)
        .await;
    let fresh = invitation_token(inbox.try_recv().unwrap(), "new@example.com");
    let result = client
        .request("POST", SET_PASSWORD, "", attempt(fresh))
        .await;
    assert_eq!(result.status(), StatusCode::NO_CONTENT);
    client.login("new@example.com", 200).await;
}

#[tokio::test]
async fn liveness_works_without_postgres_but_health_requires_it() {
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://localhost/unavailable")
        .unwrap();
    pool.close().await;
    let client = Client::new(&pool);
    let live = client.request("GET", "/api/live", "", Value::Null).await;
    assert_eq!(live.status(), StatusCode::NO_CONTENT);
    assert_eq!(live.headers()["cache-control"], "private, no-store");
    use tracing::instrument::WithSubscriber;
    let (output, subscriber) = crate::diagnostics::capture("info");
    client
        .call("GET", "/api/health", "", Value::Null, 503)
        .with_subscriber(subscriber)
        .await;
    let logs = std::fs::read_to_string(output.path()).unwrap();
    assert!(logs.contains("database health check failed"));
    assert_eq!(logs.matches("ERROR").count(), 1);
}
