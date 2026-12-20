// Each test runs the actual HTTP router with a freshly migrated SQLx database.
use super::*;
use serde_json::{Value, json};
use tower::ServiceExt;

struct Client(Router);

impl Client {
    fn new(pool: &PgPool) -> Self {
        Self(router(AppState {
            database: pool.clone(),
            jwt_secret: generate_development_secret(),
        }))
    }

    async fn call(
        &self,
        method: &str,
        path: &str,
        token: &str,
        data: Value,
        expected: u16,
    ) -> Value {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("Content-Type", "application/json");
        if !token.is_empty() {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = self
            .0
            .clone()
            .oneshot(request.body(Body::from(data.to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{method} {path}");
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

    async fn login(&self, email: &str, expected: u16) -> Value {
        self.call(
            "POST",
            "/api/auth/login",
            "",
            json!({"email":email,"password":"example-password"}),
            expected,
        )
        .await
    }

    async fn admin(&self, pool: &PgPool) -> String {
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
    let profile = json!({"role":"teacher","biography":"IELTS teacher","teaching_experience_years":4,"certifications":"CELTA"});
    client
        .call("PUT", PROFILE, teacher, profile.clone(), 200)
        .await;
    assert_eq!(
        client.call("GET", PROFILE, teacher, Value::Null, 200).await,
        profile
    );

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
    let mut profile =
        json!({"role":"student","learning_goals":"IELTS","target_band":7.5,"current_band":6.0});
    client
        .call(
            "PUT",
            PROFILE,
            teacher_login["token"].as_str().unwrap(),
            profile.clone(),
            403,
        )
        .await;
    client
        .call("PUT", PROFILE, token, profile.clone(), 200)
        .await;
    assert_eq!(
        client.call("GET", PROFILE, token, Value::Null, 200).await,
        profile
    );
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
