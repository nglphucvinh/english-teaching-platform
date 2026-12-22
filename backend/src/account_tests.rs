// Each test runs the actual HTTP router with a freshly migrated SQLx database.
use super::*;
use serde_json::{Value, json};
use tower::ServiceExt;

pub(super) struct Client(Router);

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
        let secret = generate_development_secret().unwrap();
        Self(router(AppState {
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
            .then(|| generate_development_secret().unwrap());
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
            && (path.ends_with("/lessons") || path == "/api/teacher/proposals")
        {
            request = request.header("Idempotency-Key", generate_development_secret().unwrap());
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
