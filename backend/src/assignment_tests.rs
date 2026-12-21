use super::*;
use axum::body::{Body, to_bytes};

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
    let client = Client::new(pool);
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

impl Class {
    fn url(&self) -> String {
        format!("/api/courses/{}/assignments", self.course)
    }
    fn files(&self) -> String {
        format!("/api/courses/{}/assignment-files", self.course)
    }
    async fn assign(&self, task: Value, code: u16) -> Value {
        let r = self
            .client
            .raw(
                "POST",
                &self.url(),
                &self.teacher,
                Body::from(task.to_string()),
                Some(("Idempotency-Key", "example")),
            )
            .await;
        assert_eq!(r.status(), code);
        if code == 201 {
            serde_json::from_slice(&to_bytes(r.into_body(), 200).await.unwrap()).unwrap()
        } else {
            Value::Null
        }
    }
    async fn upload(&self, token: &str, suffix: &str, code: u16) -> Value {
        let r = self
            .client
            .raw(
                "POST",
                &format!("{}{suffix}", self.files()),
                token,
                Body::from("%PDF-1.7\nTest"),
                Some(("X-Material-Name", "Guide.pdf")),
            )
            .await;
        assert_eq!(r.status(), code);
        if code == 201 {
            serde_json::from_slice(&to_bytes(r.into_body(), 200).await.unwrap()).unwrap()
        } else {
            Value::Null
        }
    }
}

fn task() -> Value {
    json!({"title":"Essay","instructions":"Discuss both views.","due_at":4102444800_i64})
}

#[sqlx::test]
async fn individual_assignment_and_files_respect_enrollment(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    for (token, code) in [("", 401), (&c.admin, 403), (&other, 404)] {
        c.client
            .call("GET", &c.url(), token, Value::Null, code)
            .await;
    }
    c.client
        .call("POST", &c.url(), &c.student, task(), 403)
        .await;
    c.client
        .call("POST", &c.url(), &c.teacher, task(), 400)
        .await;
    let mut invalid = task();
    invalid["due_at"] = json!(1);
    c.assign(invalid, 422).await;
    let mut private = task();
    private["student_id"] = json!(-1);
    c.assign(private.clone(), 422).await;
    private["student_id"] = json!(c.student_id);
    let file = c.upload(&c.teacher, "", 201).await;
    let resource = format!("{}/{file}", c.files());
    c.client
        .call("GET", &resource, &c.student, Value::Null, 404)
        .await;
    private["resource_id"] = file;
    let id = c.assign(private.clone(), 201).await;
    assert_eq!(id, c.assign(private, 201).await);
    c.assign(task(), 409).await;
    let attempts = format!("{}/{id}/attempts", c.url());
    let list = c
        .client
        .call("GET", &c.url(), &c.student, Value::Null, 200)
        .await;
    assert_eq!(list[0]["resource"]["filename"], "Guide.pdf");
    assert!(list[0]["recipient"].is_null());
    assert_eq!(
        c.client
            .call("GET", &c.url(), &c.peer, Value::Null, 200)
            .await,
        json!([])
    );
    assert_eq!(
        c.client
            .request("GET", &resource, &c.student, Value::Null)
            .await
            .status(),
        200
    );
    for url in [&resource, &attempts] {
        c.client.call("GET", url, &c.peer, Value::Null, 404).await;
        c.client.call("GET", url, &other, Value::Null, 404).await;
    }
    c.client
        .call(
            "POST",
            &attempts,
            &c.peer,
            json!({"answer":"No","attempt":1}),
            404,
        )
        .await;
    c.upload(&c.peer, &format!("?assignment_id={id}"), 404)
        .await;
    c.client
        .call(
            "DELETE",
            &format!(
                "/api/courses/{}/enrollments/{}?version=0",
                c.course, c.student_id
            ),
            &c.teacher,
            Value::Null,
            200,
        )
        .await;
    for url in [&resource, &attempts, &c.url()] {
        c.client
            .call("GET", url, &c.student, Value::Null, 404)
            .await;
    }
    c.client
        .call(
            "POST",
            &attempts,
            &c.student,
            json!({"answer":"Late","attempt":1}),
            404,
        )
        .await;
}

#[sqlx::test]
async fn class_work_keeps_private_history_and_serializes_feedback(pool: PgPool) {
    let c = class(&pool).await;
    let id = c.assign(task(), 201).await;
    let attempts = format!("{}/{id}/attempts", c.url());
    let upload = c
        .upload(&c.student, &format!("?assignment_id={id}"), 201)
        .await;
    let file = format!("{}/{upload}", c.files());
    let first = json!({"attempt":1,"file_id":upload});
    c.client
        .call("POST", &attempts, &c.peer, first.clone(), 409)
        .await;
    c.client
        .call(
            "POST",
            &attempts,
            &c.student,
            json!({"attempt":1,"answer":" "}),
            400,
        )
        .await;
    sqlx::query("UPDATE assignments SET due_at=NOW()-INTERVAL '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    let (a, b) = tokio::join!(
        c.client
            .call("POST", &attempts, &c.student, first.clone(), 201),
        c.client
            .call("POST", &attempts, &c.student, first.clone(), 201)
    );
    assert_eq!(a, b);
    let history = c
        .client
        .call("GET", &attempts, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(history[0]["late"], true);
    assert_eq!(history[0]["file"]["id"], upload);
    assert_eq!(
        c.client
            .call("GET", &attempts, &c.peer, Value::Null, 200)
            .await,
        json!([])
    );
    c.client.call("GET", &file, &c.peer, Value::Null, 404).await;
    for token in [&c.student, &c.teacher] {
        let r = c.client.request("GET", &file, token, Value::Null).await;
        assert_eq!(r.status(), 200);
        assert_eq!(
            to_bytes(r.into_body(), 100).await.unwrap(),
            "%PDF-1.7\nTest"
        );
    }
    let correction = json!({"attempt":2,"answer":"Corrected"});
    c.client
        .call("POST", &attempts, &c.student, correction.clone(), 409)
        .await;
    let review = format!("{attempts}/{a}");
    let request = json!({"feedback":"Add evidence","revision_requested":true,"score":50});
    c.client
        .call("PATCH", &review, &c.student, request.clone(), 403)
        .await;
    c.client
        .call(
            "PATCH",
            &review,
            &c.teacher,
            json!({"feedback":"Bad score","score":101,"revision_requested":false}),
            400,
        )
        .await;
    let (one, two) = tokio::join!(
        c.client
            .request("PATCH", &review, &c.teacher, request.clone()),
        c.client
            .request("PATCH", &review, &c.teacher, request.clone())
    );
    let mut codes = [one.status().as_u16(), two.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    c.client
        .call("POST", &attempts, &c.student, first, 201)
        .await;
    let next = c
        .client
        .call("POST", &attempts, &c.student, correction, 201)
        .await;
    c.client
        .call(
            "PATCH",
            &format!("{attempts}/{next}"),
            &c.teacher,
            json!({"feedback":"Excellent","score":95,"revision_requested":false}),
            200,
        )
        .await;
    let history = c
        .client
        .call("GET", &attempts, &c.student, Value::Null, 200)
        .await;
    assert_eq!(history[0]["score"], 95);
    assert_eq!(history[0]["answer"], "Corrected");
    assert_eq!(history[1]["feedback"], "Add evidence");
    assert_eq!(history[1]["score"], 50);
    assert_eq!(
        c.client
            .call("GET", &c.url(), &c.student, Value::Null, 200)
            .await[0]["latest"],
        "Reviewed"
    );
    c.client
        .call(
            "POST",
            &attempts,
            &c.student,
            json!({"attempt":3,"answer":"No"}),
            409,
        )
        .await;
    c.client
        .call(
            "PATCH",
            &format!("{COURSES}/{}", c.course),
            &c.teacher,
            json!({"action":"archive","version":1}),
            200,
        )
        .await;
    c.client
        .call("GET", &file, &c.student, Value::Null, 404)
        .await;
    c.client
        .call("GET", &attempts, &c.student, Value::Null, 404)
        .await;
}

#[sqlx::test]
async fn file_formats_expiry_and_student_quota(pool: PgPool) {
    let c = class(&pool).await;
    let id = c.assign(task(), 201).await;
    let url = format!("{}?assignment_id={id}", c.files());
    let cases: &[(&str, &[u8], u16)] = &[
        ("answer.png", b"\x89PNG\r\n\x1a\n", 201),
        ("photo.jpg", b"\xff\xd8\xff\xe0\x00", 201),
        ("answer.mp4", b"\x00\x00\x00\x18ftypisom", 201),
        ("speaking.wav", b"RIFFabcdWAVE", 201),
        ("speaking.mp3", b"ID3\x04\x00", 201),
        ("bad.mp4", b"invalid header", 415),
        ("bad.docx", b"not a document", 415),
        ("bad.html", b"<html>", 415),
        ("..%2Fbad.pdf", b"%PDF-1.7", 415),
    ];
    for &(name, bytes, expected) in cases {
        let result = c
            .client
            .raw(
                "POST",
                &url,
                &c.student,
                Body::from(bytes.to_owned()),
                Some(("X-Material-Name", name)),
            )
            .await;
        assert_eq!(result.status(), expected, "{name}");
    }
    let file = c
        .upload(&c.student, &format!("?assignment_id={id}"), 201)
        .await;
    sqlx::query(
        "UPDATE material_cleanup SET delete_after=NOW()-INTERVAL '1 second' WHERE upload_id=$1",
    )
    .bind(file.as_i64().unwrap())
    .execute(&pool)
    .await
    .unwrap();
    c.client
        .call(
            "POST",
            &format!("{}/{id}/attempts", c.url()),
            &c.student,
            json!({"attempt":1,"file_id":file}),
            409,
        )
        .await;
    sqlx::query("INSERT INTO material_cleanup(object_key,course_id,size_bytes,delete_after,uploader_id)
        SELECT 'reserved-' || n,$1,209715200,NOW()+INTERVAL '1 hour',$2 FROM generate_series(1,2) AS n")
        .bind(c.course).bind(c.student_id).execute(&pool).await.unwrap();
    c.upload(&c.student, &format!("?assignment_id={id}"), 507)
        .await;
    c.upload(&c.peer, &format!("?assignment_id={id}"), 201)
        .await;
}

#[sqlx::test]
async fn completed_course_keeps_feedback_readable_and_blocks_writes(pool: PgPool) {
    let c = class(&pool).await;
    let id = c.assign(task(), 201).await;
    let attempts = format!("{}/{id}/attempts", c.url());
    let submitted = c
        .client
        .call(
            "POST",
            &attempts,
            &c.student,
            json!({"attempt":1,"answer":"Essay"}),
            201,
        )
        .await;
    let other = teacher(&c.client, &c.admin, "different@example.com").await;
    let review = format!("{attempts}/{submitted}");
    let feedback = json!({"feedback":"Good","revision_requested":false,"score":90});
    c.client
        .call("PATCH", &review, &other, feedback.clone(), 404)
        .await;
    c.client
        .call("PATCH", &review, &c.teacher, feedback.clone(), 200)
        .await;
    sqlx::query("UPDATE courses SET status='completed' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        c.client
            .call("GET", &attempts, &c.student, Value::Null, 200)
            .await[0]["feedback"],
        "Good"
    );
    c.client
        .call(
            "POST",
            &attempts,
            &c.peer,
            json!({"attempt":1,"answer":"No"}),
            409,
        )
        .await;
    c.client
        .call("PATCH", &review, &c.teacher, feedback, 409)
        .await;
    c.upload(&c.teacher, "", 409).await;
}

#[sqlx::test]
async fn upload_retries_reuse_quota_and_foreign_files_cannot_be_reassigned(pool: PgPool) {
    let c = class(&pool).await;
    let assignment = c.assign(task(), 201).await;
    let url = format!("{}?assignment_id={assignment}", c.files());
    let upload = |body: &'static str| {
        c.client.with_upload_key(
            "POST",
            &url,
            &c.student,
            Body::from(body),
            Some(("X-Material-Name", "answer.pdf")),
            Some("same-file"),
        )
    };
    let body = "%PDF-1.7\nA";
    let first = upload(body).await;
    assert_eq!(first.status(), 201);
    let file: i64 =
        serde_json::from_slice(&to_bytes(first.into_body(), 100).await.unwrap()).unwrap();
    let retry = upload(body).await;
    assert_eq!(retry.status(), 201);
    assert_eq!(
        to_bytes(retry.into_body(), 100).await.unwrap(),
        file.to_string()
    );
    assert_eq!(upload("%PDF-1.7\nB").await.status(), 409);
    let pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM material_cleanup WHERE uploader_id=$1")
            .bind(c.student_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pending, 1);
    let history = format!("{}/{assignment}/attempts", c.url());
    c.client
        .call(
            "POST",
            &history,
            &c.student,
            json!({"attempt":1,"file_id":file}),
            201,
        )
        .await;
    let linked = upload(body).await;
    assert_eq!(linked.status(), 201);
    assert_eq!(
        to_bytes(linked.into_body(), 100).await.unwrap(),
        file.to_string()
    );
    let bad=sqlx::query("UPDATE assignment_attempts SET student_id=(SELECT id FROM app_users WHERE email='peer@example.com')
        WHERE file_id=$1").bind(file).execute(&pool).await.unwrap_err();
    assert!(bad.as_database_error().unwrap().is_foreign_key_violation());
    let bad = sqlx::query("UPDATE assignments SET resource_id=$1")
        .bind(file)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(bad.as_database_error().unwrap().is_foreign_key_violation());
    c.client
        .call(
            "GET",
            &format!("{}/{file}", c.files()),
            &c.peer,
            Value::Null,
            404,
        )
        .await;
}

#[sqlx::test]
async fn different_students_do_not_wait_on_an_assignment_lock(pool: PgPool) {
    let c = class(&pool).await;
    let id = c.assign(task(), 201).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM assignments WHERE id=$1 FOR KEY SHARE")
        .bind(id.as_i64().unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(format!("attempt:{id}:{}", c.student_id))
        .execute(&mut *tx)
        .await
        .unwrap();
    c.client
        .call(
            "POST",
            &format!("{}/{id}/attempts", c.url()),
            &c.peer,
            json!({"attempt":1,"answer":"Independent submission"}),
            201,
        )
        .await;
    tx.rollback().await.unwrap();
}
