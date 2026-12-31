use super::account_tests::Client;
use serde_json::{Value, json};
use sqlx::PgPool;

const COURSES: &str = "/api/teacher/courses";
const LIBRARY: &str = "/api/student/courses";

async fn teacher(client: &Client, admin: &str, email: &str) -> String {
    client.call("POST", "/api/admin/users", admin, json!({
        "role":"teacher", "email":email, "display_name":"Tutor","password":"example-password"
    }), 201).await;
    client.login(email, 200).await["token"]
        .as_str()
        .unwrap()
        .into()
}

async fn student(client: &Client) -> Value {
    client
        .call(
            "POST",
            "/api/auth/register",
            "",
            json!({
                "email":"student@example.com","display_name":"Student","password":"example-password"
            }),
            201,
        )
        .await
}

fn fields() -> Value {
    json!({"title":"IELTS", "description":"Course", "target_band":"7.5","duration_months":16})
}

#[sqlx::test]
async fn lifecycle_controls_enrolled_student_visibility_and_preserves_content(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let teacher = teacher(&client, &admin, "teacher@example.com").await;
    let student = student(&client).await;
    let token = student["token"].as_str().unwrap();
    let draft = client.call("POST", COURSES, &teacher, fields(), 201).await;
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["version"], 0);
    let id = draft["id"].as_i64().unwrap();
    let path = format!("{COURSES}/{id}");
    let detail = format!("{LIBRARY}/{id}");
    sqlx::query("INSERT INTO enrollments (course_id,student_id) VALUES ($1,$2)")
        .bind(id)
        .bind(student["user"]["id"].as_i64().unwrap())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO lessons (course_id, lesson_number, title, status)
        VALUES ($1,1,'Introduction','published'),($1,2,'Outline','draft')",
    )
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        client.call("GET", LIBRARY, token, Value::Null, 200).await,
        json!([])
    );
    client.call("GET", &detail, token, Value::Null, 404).await;

    let edit = json!({"action":"edit","version":0,"fields":{
        "title":"  IELTS Speaking  ","description":" Updated ","target_band":"8.0","duration_months":12}});
    let updated = client.call("PATCH", &path, &teacher, edit, 200).await;
    assert_eq!(updated["title"], "IELTS Speaking");
    assert_eq!(updated["version"], 1);
    assert_eq!(updated["status"], "draft");
    client
        .call(
            "PATCH",
            &path,
            &teacher,
            json!({"action":"activate","version":0}),
            409,
        )
        .await;
    let active = client
        .call(
            "PATCH",
            &path,
            &teacher,
            json!({"action":"activate","version":1}),
            200,
        )
        .await;
    assert_eq!(active["status"], "active");
    assert_eq!(active["duration_months"], 12);
    client
        .call(
            "PATCH",
            &path,
            &teacher,
            json!({"action":"activate","version":2}),
            409,
        )
        .await;
    let visible = client.call("GET", LIBRARY, token, Value::Null, 200).await;
    assert_eq!(visible[0]["id"], id);
    assert_eq!(visible[0]["description"], "Updated");
    assert_eq!(visible[0]["target_band"], "8.0");
    let course = client.call("GET", &detail, token, Value::Null, 200).await;
    assert_eq!(course["lessons"].as_array().unwrap().len(), 1);
    assert_eq!(course["lessons"][0]["title"], "Introduction");

    let edit = json!({"action":"edit","version":2,"fields":{
        "title":"Revised","description":"","target_band":null,"duration_months":null}});
    let active = client.call("PATCH", &path, &teacher, edit, 200).await;
    assert_eq!(active["status"], "active");
    assert!(active["target_band"].is_null() && active["duration_months"].is_null());
    let archived = client
        .call(
            "PATCH",
            &path,
            &teacher,
            json!({"action":"archive","version":3}),
            200,
        )
        .await;
    assert_eq!(archived["status"], "archived");
    assert_eq!(
        client
            .call("GET", COURSES, &teacher, Value::Null, 200)
            .await,
        json!([archived])
    );
    for action in [
        json!({"action":"activate","version":4}),
        json!({"action":"archive","version":4}),
        json!({"action":"edit","version":4,"fields":fields()}),
    ] {
        client.call("PATCH", &path, &teacher, action, 409).await;
    }
    assert_eq!(
        client.call("GET", LIBRARY, token, Value::Null, 200).await,
        json!([])
    );
    client.call("GET", &detail, token, Value::Null, 404).await;
    let retained: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM lessons JOIN enrollments USING(course_id)
        WHERE course_id=$1 AND enrollments.status='active'",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(retained, 2);
}

#[sqlx::test]
async fn course_writes_enforce_ownership_roles_validation_and_uniqueness(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let owner = teacher(&client, &admin, "owner@example.com").await;
    let other = teacher(&client, &admin, "other@example.com").await;
    let student = student(&client).await;
    let draft = client.call("POST", COURSES, &owner, fields(), 201).await;
    let path = format!("{COURSES}/{}", draft["id"]);
    client.call("POST", COURSES, &other, fields(), 201).await;
    client.call("POST", COURSES, &owner, fields(), 409).await;
    for action in [
        json!({"action":"activate","version":0}),
        json!({"action":"archive","version":0}),
        json!({"action":"edit","version":0,"fields":fields()}),
    ] {
        for (token, status) in [
            ("", 401),
            (student["token"].as_str().unwrap(), 403),
            (admin.as_str(), 403),
            (other.as_str(), 404),
        ] {
            client
                .call("PATCH", &path, token, action.clone(), status)
                .await;
        }
    }
    for (key, value) in [
        ("title", json!(" ")),
        ("duration_months", json!(0)),
        ("target_band", json!("6.7")),
        ("target_band", json!("9.5")),
    ] {
        let mut invalid = fields();
        invalid[key] = value;
        client
            .call(
                "PATCH",
                &path,
                &owner,
                json!({"action":"edit","version":0,"fields":invalid}),
                400,
            )
            .await;
    }
    client
        .call(
            "PATCH",
            &path,
            &owner,
            json!({"action":"activate","version":0,"teacher_id":1}),
            422,
        )
        .await;
    client
        .call("PATCH", &path, &owner, json!({"action":"archive"}), 422)
        .await;
    let duplicate = json!({"title":"Other","description":""});
    client
        .call("POST", COURSES, &owner, duplicate.clone(), 201)
        .await;
    client
        .call(
            "PATCH",
            &path,
            &owner,
            json!({"action":"edit","version":0,"fields":duplicate}),
            409,
        )
        .await;
    let archived = client
        .call(
            "PATCH",
            &path,
            &owner,
            json!({"action":"archive","version":0}),
            200,
        )
        .await;
    assert_eq!(archived["status"], "archived");
}

#[sqlx::test]
async fn only_one_concurrent_change_can_consume_a_course_version(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let owner = teacher(&client, &admin, "owner@example.com").await;
    let draft = client.call("POST", COURSES, &owner, fields(), 201).await;
    let path = format!("{COURSES}/{}", draft["id"]);
    let (activate, archive) = tokio::join!(
        client.request(
            "PATCH",
            &path,
            &owner,
            json!({"action":"activate","version":0})
        ),
        client.request(
            "PATCH",
            &path,
            &owner,
            json!({"action":"archive","version":0})
        ),
    );
    let mut codes = [activate.status().as_u16(), archive.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let saved = client.call("GET", COURSES, &owner, Value::Null, 200).await;
    assert_eq!(saved[0]["version"], 1);
    assert_eq!(
        saved[0]["status"],
        if activate.status().is_success() {
            "active"
        } else {
            "archived"
        }
    );
}

#[sqlx::test]
async fn blocked_course_requests_time_out_and_can_be_retried(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let owner = teacher(&client, &admin, "owner@example.com").await;
    let student = student(&client).await;
    let token = student["token"].as_str().unwrap();
    let draft = client.call("POST", COURSES, &owner, fields(), 201).await;
    let id = draft["id"].as_i64().unwrap();
    let path = format!("{COURSES}/{id}");
    let detail = format!("{LIBRARY}/{id}");
    client
        .call(
            "PATCH",
            &path,
            &owner,
            json!({"action":"activate","version":0}),
            200,
        )
        .await;
    sqlx::query("INSERT INTO enrollments (course_id,student_id) VALUES ($1,$2)")
        .bind(id)
        .bind(student["user"]["id"].as_i64().unwrap())
        .execute(&pool)
        .await
        .unwrap();

    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM courses WHERE id=$1 FOR UPDATE")
        .bind(id)
        .execute(&mut *blocker)
        .await
        .unwrap();
    let archive = json!({"action":"archive","version":1});
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(
            client.call("GET", &detail, token, Value::Null, 503),
            client.call("PATCH", &path, &owner, archive.clone(), 503)
        );
    })
    .await
    .expect("blocked requests should return before the lock is released");
    blocker.rollback().await.unwrap();
    client.call("GET", &detail, token, Value::Null, 200).await;
    client.call("PATCH", &path, &owner, archive, 200).await;
}

#[sqlx::test]
async fn enrollment_grants_and_revokes_access_in_the_same_session(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let owner = teacher(&client, &admin, "teacher@example.com").await;
    let student = student(&client).await;
    let token = student["token"].as_str().unwrap();
    let sid = student["user"]["id"].as_i64().unwrap();
    let id = client.call("POST", COURSES, &owner, fields(), 201).await["id"]
        .as_i64()
        .unwrap();
    let path = format!("/api/courses/{id}/enrollments");
    let remove = format!("{path}/{sid}?version=0");
    let detail = format!("{LIBRARY}/{id}");
    let email = json!({"email":" Student@Example.com "});
    let options = client
        .call("GET", "/api/admin/courses", &admin, Value::Null, 200)
        .await;
    assert_eq!(
        options,
        json!([{"id":id,"title":"IELTS","teacher_email":"teacher@example.com","status":"draft"}])
    );
    let added = client.call("POST", &path, &owner, email.clone(), 200).await;
    assert_eq!(
        added,
        json!({"status":"draft","students":[{"student_id":sid,"status":"active","email":"student@example.com",
        "display_name":"Student","eligible":true,"version":0,"extra_minutes":0}]})
    );
    assert_eq!(
        client.call("GET", &path, &admin, Value::Null, 200).await,
        added
    );
    client.call("GET", &detail, token, Value::Null, 404).await;
    client
        .call(
            "PATCH",
            &format!("{COURSES}/{id}"),
            &owner,
            json!({"action":"activate","version":0}),
            200,
        )
        .await;
    sqlx::query("INSERT INTO lessons (course_id, lesson_number, title, status) VALUES ($1,1,'Intro','published')")
        .bind(id).execute(&pool).await.unwrap();
    assert_eq!(
        client.call("GET", LIBRARY, token, Value::Null, 200).await[0]["id"],
        id
    );
    assert_eq!(
        client.call("GET", &detail, token, Value::Null, 200).await["lessons"][0]["title"],
        "Intro"
    );
    let removed = client
        .call("DELETE", &remove, &admin, Value::Null, 200)
        .await;
    assert_eq!(removed, json!({"status":"active","students":[]}));
    assert_eq!(
        client.call("GET", LIBRARY, token, Value::Null, 200).await,
        json!([])
    );
    client.call("GET", &detail, token, Value::Null, 404).await;

    let renewed = client.call("POST", &path, &admin, email, 200).await;
    assert_eq!(renewed["students"][0]["version"], 2);
    client
        .call("DELETE", &remove, &owner, Value::Null, 409)
        .await;
    client.call("GET", &detail, token, Value::Null, 200).await;
    client
        .call(
            "DELETE",
            &format!("{path}/{sid}?version=2"),
            &owner,
            Value::Null,
            200,
        )
        .await;
    client.call("GET", &detail, token, Value::Null, 404).await;
    let audit: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.action, u.role FROM enrollment_audit a JOIN app_users u ON u.id=a.actor_id
         JOIN enrollments e ON e.id=a.enrollment_id WHERE e.status='cancelled' ORDER BY a.version",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        json!(audit),
        json!([
            ["enroll", "teacher"],
            ["remove", "admin"],
            ["enroll", "admin"],
            ["remove", "teacher"]
        ])
    );
}

#[sqlx::test]
async fn enrollment_limits_roster_access_and_rejects_ineligible_students(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let owner = teacher(&client, &admin, "teacher@example.com").await;
    let other = teacher(&client, &admin, "other@example.com").await;
    let student = student(&client).await;
    let token = student["token"].as_str().unwrap();
    let sid = student["user"]["id"].as_i64().unwrap();
    let id = client.call("POST", COURSES, &owner, fields(), 201).await["id"]
        .as_i64()
        .unwrap();
    let path = format!("/api/courses/{id}/enrollments");
    let remove = format!("{path}/{sid}?version=0");
    let email = json!({"email":"student@example.com"});
    for (actor, code) in [("", 401), (token, 403), (&other, 404)] {
        client.call("GET", &path, actor, Value::Null, code).await;
        client.call("POST", &path, actor, email.clone(), code).await;
        client
            .call("DELETE", &remove, actor, Value::Null, code)
            .await;
    }
    for actor in [token, &owner] {
        client
            .call("GET", "/api/admin/courses", actor, Value::Null, 403)
            .await;
    }
    for address in [
        "admin@example.com",
        "teacher@example.com",
        "absent@example.com",
        "invalid\0@example.com",
    ] {
        client
            .call("POST", &path, &owner, json!({"email":address}), 422)
            .await;
    }
    let (first, second) = tokio::join!(
        client.request("POST", &path, &owner, email.clone()),
        client.request("POST", &path, &admin, email.clone())
    );
    let mut codes = [first.status().as_u16(), second.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    sqlx::query("UPDATE app_users SET is_active=false WHERE id=$1")
        .bind(sid)
        .execute(&pool)
        .await
        .unwrap();
    let roster = client.call("GET", &path, &owner, Value::Null, 200).await;
    assert_eq!(roster["students"][0]["eligible"], false);
    client
        .call("DELETE", &remove, &owner, Value::Null, 200)
        .await;
    client.call("POST", &path, &owner, email.clone(), 422).await;
    sqlx::query("UPDATE courses SET status='archived' WHERE id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    client.call("GET", &path, &owner, Value::Null, 409).await;
    client.call("POST", &path, &admin, email, 409).await;
    client
        .call("DELETE", &remove, &admin, Value::Null, 409)
        .await;
    assert_eq!(
        client
            .call("GET", "/api/admin/courses", &admin, Value::Null, 200)
            .await,
        json!([])
    );
}

#[sqlx::test]
async fn completed_courses_allow_revocation_only(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let owner = teacher(&client, &admin, "teacher@example.com").await;
    let student = student(&client).await;
    let sid = student["user"]["id"].as_i64().unwrap();
    let id = client.call("POST", COURSES, &owner, fields(), 201).await["id"]
        .as_i64()
        .unwrap();
    let path = format!("/api/courses/{id}/enrollments");
    let email = json!({"email":"student@example.com"});
    client.call("POST", &path, &owner, email.clone(), 200).await;
    sqlx::query("UPDATE courses SET status='completed' WHERE id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    client
        .call(
            "DELETE",
            &format!("{path}/{sid}?version=0"),
            &admin,
            Value::Null,
            200,
        )
        .await;
    client.call("POST", &path, &owner, email, 409).await;
}

#[sqlx::test]
async fn paused_and_completed_enrollments_require_explicit_removal_before_reenrolling(
    pool: PgPool,
) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let owner = teacher(&client, &admin, "teacher@example.com").await;
    let student = student(&client).await;
    let sid = student["user"]["id"].as_i64().unwrap();
    let token = student["token"].as_str().unwrap();
    let email = json!({"email":"student@example.com"});

    for status in ["paused", "completed"] {
        let mut course = fields();
        course["title"] = json!(format!("Course with {status} enrollment"));
        let id = client.call("POST", COURSES, &owner, course, 201).await["id"]
            .as_i64()
            .unwrap();
        client
            .call(
                "PATCH",
                &format!("{COURSES}/{id}"),
                &owner,
                json!({"action":"activate","version":0}),
                200,
            )
            .await;
        sqlx::query("INSERT INTO enrollments (course_id, student_id, status) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(sid)
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();
        let path = format!("/api/courses/{id}/enrollments");
        let detail = format!("{LIBRARY}/{id}");
        let roster = client.call("GET", &path, &owner, Value::Null, 200).await;
        assert_eq!(roster["students"][0]["status"], status);
        client.call("POST", &path, &admin, email.clone(), 409).await;
        client.call("GET", &detail, token, Value::Null, 404).await;
        let removed = client
            .call(
                "DELETE",
                &format!("{path}/{sid}?version=0"),
                &owner,
                Value::Null,
                200,
            )
            .await;
        assert_eq!(removed["students"], json!([]));
        client.call("GET", &detail, token, Value::Null, 404).await;
        let restored = client.call("POST", &path, &admin, email.clone(), 200).await;
        assert_eq!(restored["students"][0]["status"], "active");
        assert_eq!(restored["students"][0]["version"], 2);
        client.call("GET", &detail, token, Value::Null, 200).await;
    }
}

#[path = "lesson_tests.rs"]
mod lesson_tests;

// Only the disposable, loopback-only S3 service from deploy/test-storage.sh.
fn test_bucket(secret: &str) -> object_store::aws::AmazonS3 {
    let port = std::env::var("TEST_S3_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    object_store::aws::AmazonS3Builder::new()
        .with_bucket_name("lesson-test")
        .with_endpoint(format!("http://127.0.0.1:{port}"))
        .with_region("us-east-1")
        .with_allow_http(true)
        .with_access_key_id("localtest")
        .with_secret_access_key(secret)
        .build()
        .unwrap()
}

#[path = "curriculum_tests.rs"]
mod curriculum_tests;

struct Class {
    client: Client,
    admin: String,
    teacher: String,
    student: String,
    student_id: i64,
    peer: String,
    course: i64,
}

async fn class(pool: &PgPool) -> Class {
    class_with_client(pool, Client::new(pool)).await
}

async fn class_with_client(pool: &PgPool, client: Client) -> Class {
    let admin = client.admin(pool).await;
    let teacher = teacher(&client, &admin, "teacher@example.com").await;
    let first = student(&client).await;
    let second = client
        .call(
            "POST",
            "/api/auth/register",
            "",
            json!({
                "display_name":"Peer","email":"peer@example.com","password":"example-password"
            }),
            201,
        )
        .await;
    let course = client.call("POST", COURSES, &teacher, fields(), 201).await["id"]
        .as_i64()
        .unwrap();
    let url = format!("/api/courses/{course}");
    for email in ["student@example.com", "peer@example.com"] {
        client
            .call(
                "POST",
                &format!("{url}/enrollments"),
                &teacher,
                json!({"email":email}),
                200,
            )
            .await;
    }
    client
        .call(
            "GET",
            &format!("{url}/assignments"),
            first["token"].as_str().unwrap(),
            Value::Null,
            404,
        )
        .await;
    client
        .call(
            "PATCH",
            &format!("{COURSES}/{course}"),
            &teacher,
            json!({"action":"activate","version":0}),
            200,
        )
        .await;
    Class {
        client,
        teacher,
        admin,
        course,
        student: first["token"].as_str().unwrap().into(),
        student_id: first["user"]["id"].as_i64().unwrap(),
        peer: second["token"].as_str().unwrap().into(),
    }
}

#[path = "assignment_tests.rs"]
mod assignment_tests;

#[path = "calendar_tests.rs"]
mod calendar_tests;

#[path = "assessment_tests.rs"]
mod assessment_tests;

#[path = "progress_tests.rs"]
mod progress_tests;

#[path = "speaking_tests.rs"]
mod speaking_tests;

#[path = "communication_tests.rs"]
mod communication_tests;

#[path = "draft_tests.rs"]
mod draft_tests;

#[path = "dashboard_tests.rs"]
mod dashboard_tests;

#[path = "feedback_tests.rs"]
mod feedback_tests;

#[path = "library_tests.rs"]
mod library_tests;

#[path = "practice_tests.rs"]
mod practice_tests;
