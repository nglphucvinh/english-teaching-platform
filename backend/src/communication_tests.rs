use super::*;
use axum::body::{Body, to_bytes};

const INBOX: &str = "/api/inbox";
const REPORTS: &str = "/api/admin/message-reports";

impl Class {
    fn messages(&self) -> String {
        format!("/api/courses/{}/messages", self.course)
    }
    fn direct(&self) -> String {
        format!("direct-{}", self.student_id)
    }
    async fn inbox(&self, user: &str) -> Value {
        self.client.call("GET", INBOX, user, Value::Null, 200).await
    }
    async fn thread(&self, user: &str, topic: &str, status: u16) -> Value {
        self.client
            .call(
                "GET",
                &format!("{}?thread={topic}", self.messages()),
                user,
                Value::Null,
                status,
            )
            .await
    }
    async fn message(&self, user: &str, topic: &str, body: &str, key: &str, status: u16) -> Value {
        let input = json!({"thread":topic,"body":body});
        let response = self
            .client
            .raw(
                "POST",
                &self.messages(),
                user,
                Body::from(input.to_string()),
                Some(("Idempotency-Key", key)),
            )
            .await;
        assert_eq!(response.status(), status, "{topic}");
        if status == 201 {
            serde_json::from_slice(&to_bytes(response.into_body(), 100).await.unwrap()).unwrap()
        } else {
            Value::Null
        }
    }
}

#[sqlx::test]
async fn direct_messages_are_private_retry_safe_and_revocable(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let topic = c.direct();
    c.thread(&other, &topic, 404).await;
    c.thread(&c.admin, &topic, 403).await;
    c.thread(&c.peer, &topic, 404).await;
    c.message(&c.peer, &topic, "forged", "peer", 404).await;
    c.message(&c.student, &topic, " ", "empty", 400).await;
    c.client
        .call(
            "POST",
            &c.messages(),
            &c.student,
            json!({"thread":topic,"body":"Hello"}),
            400,
        )
        .await;
    let send = || c.message(&c.student, &topic, "Private note", "retry", 201);
    let (a, b) = tokio::join!(send(), send());
    assert_eq!(a, b);
    c.message(&c.student, &topic, "changed", "retry", 409).await;
    let history = c.thread(&c.teacher, &topic, 200).await;
    assert_eq!(history["posts"].as_array().unwrap().len(), 1);
    assert_eq!(history["posts"][0]["body"], "Private note");
    assert_eq!(c.inbox(&c.teacher).await["unread"], 1);
    assert_eq!(c.inbox(&c.peer).await["unread"], 0);
    c.message(&c.teacher, &topic, "Reply", "reply", 201).await;
    assert_eq!(c.inbox(&c.student).await["unread"], 1);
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
    c.thread(&c.student, &topic, 404).await;
    c.message(&c.teacher, &topic, "again", "again", 404).await;
    assert_eq!(c.inbox(&c.student).await["courses"], json!([]));
    assert_eq!(c.inbox(&c.teacher).await["unread"], 0);
}

#[sqlx::test]
async fn announcements_discussions_and_read_preferences_are_scoped(pool: PgPool) {
    let c = class(&pool).await;
    c.message(&c.student, "announcements", "forged", "forged", 403)
        .await;
    let news = c
        .message(&c.teacher, "announcements", "Room 2", "new", 201)
        .await;
    let lesson: i64 = sqlx::query_scalar(
        "INSERT INTO lessons(course_id,lesson_number,title,status)
         VALUES ($1,1,'Grammar','draft') RETURNING id",
    )
    .bind(c.course)
    .fetch_one(&pool)
    .await
    .unwrap();
    let topic = format!("lesson-{lesson}");
    c.message(&c.student, &topic, "hidden", "hidden", 404).await;
    sqlx::query("UPDATE lessons SET status='published' WHERE id=$1")
        .bind(lesson)
        .execute(&pool)
        .await
        .unwrap();
    c.message(&c.peer, &topic, "Question", "ask", 201).await;
    let discussion = c.thread(&c.student, &topic, 200).await;
    assert_eq!(discussion["posts"][0]["author"], "Peer");
    assert!(!discussion.to_string().contains("peer@example.com"));
    assert_eq!(c.inbox(&c.student).await["unread"], 2);
    let mark = json!({"action":"read","items":[format!("message-{news}"),"message-12345"]});
    for _ in 0..2 {
        c.client
            .call("PATCH", INBOX, &c.student, mark.clone(), 200)
            .await;
    }
    assert_eq!(c.inbox(&c.student).await["unread"], 1);
    assert_eq!(c.inbox(&c.peer).await["unread"], 1);
    c.client
        .call(
            "PATCH",
            INBOX,
            &c.student,
            json!({"action":"preferences","messages":false,"activity":true}),
            200,
        )
        .await;
    assert_eq!(c.inbox(&c.student).await["alerts"], json!([]));
    assert_eq!(
        c.thread(&c.student, &topic, 200).await["posts"][0]["body"],
        "Question"
    );
    sqlx::query("UPDATE lessons SET status='draft' WHERE id=$1")
        .bind(lesson)
        .execute(&pool)
        .await
        .unwrap();
    c.thread(&c.student, &topic, 404).await;
    assert_eq!(c.inbox(&c.teacher).await["unread"], 0);
    sqlx::query("UPDATE courses SET status='completed' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    c.thread(&c.student, "announcements", 200).await;
    c.message(&c.teacher, "announcements", "no", "late", 409)
        .await;
    sqlx::query("UPDATE courses SET status='archived' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    c.thread(&c.student, "announcements", 404).await;
    assert_eq!(c.inbox(&c.peer).await["unread"], 0);
}

#[sqlx::test]
async fn assignment_comments_and_activity_follow_the_recipient(pool: PgPool) {
    let c = class(&pool).await;
    let id = c
        .assign(
            json!({
                "student_id":c.student_id,"title":"Private essay",
                "instructions":"Write","due_at":4102444800_i64
            }),
            201,
        )
        .await;
    sqlx::query("UPDATE assignments SET due_at=NOW()+INTERVAL '1 hour'")
        .execute(&pool)
        .await
        .unwrap();
    let topic = format!("task-{id}-{}", c.student_id);
    c.message(&c.teacher, &topic, "Can you revise?", "comment", 201)
        .await;
    c.thread(&c.peer, &topic, 404).await;
    assert_eq!(c.inbox(&c.student).await["unread"], 3);
    assert_eq!(c.inbox(&c.peer).await["unread"], 0);
    let url = format!("/api/courses/{}/assignments/{id}/attempts", c.course);
    let attempt = c
        .client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"attempt":1,"answer":"Essay"}),
            201,
        )
        .await;
    assert_eq!(c.inbox(&c.student).await["unread"], 2);
    assert_eq!(c.inbox(&c.teacher).await["unread"], 1);
    c.client
        .call(
            "PATCH",
            &format!("{url}/{attempt}"),
            &c.teacher,
            json!({"feedback":"Try again","revision_requested":true}),
            200,
        )
        .await;
    assert_eq!(c.inbox(&c.student).await["unread"], 4);
    let mut data = calendar_tests::lesson(&c);
    data["student_id"] = json!(c.student_id);
    calendar_tests::create(&c, &c.teacher, "private", &data, 201).await;
    sqlx::query(
        "UPDATE calendar_events SET starts_at=NOW()+INTERVAL '2 minutes',
         ends_at=NOW()+INTERVAL '1 hour'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        c.inbox(&c.student)
            .await
            .to_string()
            .contains("Starting soon")
    );
    assert_eq!(c.inbox(&c.peer).await["alerts"], json!([]));
    c.client
        .call(
            "PATCH",
            INBOX,
            &c.student,
            json!({"action":"preferences","activity":false,"messages":true}),
            200,
        )
        .await;
    assert_eq!(c.inbox(&c.student).await["unread"], 1);
}

#[sqlx::test]
async fn blocking_and_reporting_never_expose_unreported_content(pool: PgPool) {
    let c = class(&pool).await;
    let topic = c.direct();
    let id = c.message(&c.teacher, &topic, "Problem", "one", 201).await;
    c.message(&c.teacher, &topic, "Other text", "two", 201)
        .await;
    let path = format!("{}/{id}", c.messages());
    let report = json!({"action":"report","reason":"Spam"});
    for user in [&c.peer, &c.teacher] {
        c.client
            .call("POST", &path, user, report.clone(), 404)
            .await;
    }
    for _ in 0..2 {
        c.client
            .call("POST", &path, &c.student, report.clone(), 200)
            .await;
    }
    c.client
        .call("POST", &path, &c.student, json!({"action":"block"}), 200)
        .await;
    assert_eq!(c.inbox(&c.student).await["unread"], 0);
    assert_eq!(c.thread(&c.student, &topic, 200).await["posts"], json!([]));
    c.message(&c.teacher, &topic, "again", "three", 403).await;
    c.message(&c.student, &topic, "again", "four", 403).await;
    let blocked = c.inbox(&c.student).await["blocks"][0]["blocked_id"].clone();
    c.client
        .call(
            "PATCH",
            INBOX,
            &c.student,
            json!({"action":"unblock","course_id":c.course,"blocked_id":blocked}),
            200,
        )
        .await;
    assert_eq!(c.inbox(&c.student).await["unread"], 2);
    c.client
        .call("GET", REPORTS, &c.teacher, Value::Null, 403)
        .await;
    let queue = c
        .client
        .call("GET", REPORTS, &c.admin, Value::Null, 200)
        .await;
    assert_eq!(queue.as_array().unwrap().len(), 1);
    assert_eq!(queue[0]["body"], "Problem");
    assert!(!queue.to_string().contains("Other text"));
    let resolve = format!("{REPORTS}/{}", queue[0]["id"]);
    for (user, status) in [(&c.student, 403), (&c.admin, 200), (&c.admin, 409)] {
        c.client
            .call("PATCH", &resolve, user, json!({"hide":true}), status)
            .await;
    }
    assert_eq!(c.inbox(&c.student).await["unread"], 1);
    assert_eq!(
        c.thread(&c.teacher, &topic, 200).await["posts"][0]["body"],
        "Other text"
    );
}

#[sqlx::test]
async fn paging_and_receipts_do_not_skip_concurrent_messages(pool: PgPool) {
    let c = class(&pool).await;
    sqlx::query(
        "INSERT INTO course_messages(course_id,sender_id,thread,body,creation_key)
         SELECT id,teacher_id,'announcements','News ' || n,'key-' || n
         FROM courses CROSS JOIN generate_series(1,51) n WHERE id=$1 ORDER BY n",
    )
    .bind(c.course)
    .execute(&pool)
    .await
    .unwrap();
    let data = c.inbox(&c.student).await;
    assert_eq!(data["unread"], 51);
    let alerts = data["alerts"].as_array().unwrap();
    assert_eq!(alerts.len(), 40);
    let items: Vec<_> = alerts.iter().map(|alert| &alert["item"]).collect();
    let current = c.thread(&c.student, "announcements", 200).await;
    assert_eq!(current["older"], true);
    assert_eq!(current["posts"].as_array().unwrap().len(), 50);
    let cursor = &current["posts"][0]["id"];
    c.message(&c.teacher, "announcements", "New arrival", "arrival", 201)
        .await;
    c.client
        .call(
            "PATCH",
            INBOX,
            &c.student,
            json!({"action":"read","items":items}),
            200,
        )
        .await;
    assert_eq!(c.inbox(&c.student).await["unread"], 12);
    let older = c
        .client
        .call(
            "GET",
            &format!("{}?before={cursor}", c.messages()),
            &c.student,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(older["older"], false);
    assert_eq!(older["posts"].as_array().unwrap().len(), 1);
    assert_eq!(older["posts"][0]["body"], "News 1");
}

#[sqlx::test]
async fn hiding_an_announcement_closes_concurrent_reports(pool: PgPool) {
    let c = class(&pool).await;
    let id = c
        .message(&c.teacher, "announcements", "Spam", "bad", 201)
        .await;
    let path = format!("{}/{id}", c.messages());
    let report = json!({"action":"report","reason":"Spam"});
    c.client
        .call("POST", &path, &c.student, report.clone(), 200)
        .await;
    let queue = c
        .client
        .call("GET", REPORTS, &c.admin, Value::Null, 200)
        .await;
    let resolve = format!("{REPORTS}/{}", queue[0]["id"]);
    let (second, ()) = tokio::join!(c.client.request("POST", &path, &c.peer, report), async {
        c.client
            .call("PATCH", &resolve, &c.admin, json!({"hide":true}), 200)
            .await;
    });
    assert!(matches!(second.status().as_u16(), 200 | 404));
    assert_eq!(
        c.client
            .call("GET", REPORTS, &c.admin, Value::Null, 200)
            .await,
        json!([])
    );
    assert_eq!(c.inbox(&c.peer).await["unread"], 0);
}
