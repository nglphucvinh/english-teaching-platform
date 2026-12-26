use super::*;
const BANK: &str = "/api/teacher/library";

fn entry() -> Value {
    json!({"version":0,"published":true,"content":{"title":"Weather","level":"B1","topic":"Climate","rights":"original","source":"Tutor",
        "question":{"skill":"reading","format":"short","prompt":"Water from clouds?","correct":"rain","points":2,
        "explanation":"Private explanation","marking_notes":"Private notes"}}})
}

fn section(item: Value) -> Value {
    json!({"title":"Weather","mode":"practice","minutes":10,"attempts":2,"passage":"📝 Wet weather.",
        "tasks":[{"item":item,"revision":1,"kind":"completion","hint":"Four letters","review":"Read the first sentence."}]})
}

fn draft() -> Value {
    json!({"version":0,"content":{"answers":["RAIN"],"flags":[true],"notes":"Check spelling","current":0,"highlights":[[5,8]]}})
}

impl Class {
    fn practice(&self) -> String {
        format!("/api/courses/{}/practice", self.course)
    }
    async fn practice_call(&self, method: &str, path: &str, data: Value, status: u16) -> Value {
        self.client
            .call(method, path, &self.student, data, status)
            .await
    }
    async fn publish_section(&self, s: Value) -> (String, String) {
        let path = self.practice();
        let id = self.client.call("POST", &path, &self.teacher, s, 201).await;
        (
            format!("{path}/{id}"),
            format!("/api/courses/{}/drafts/practice/{id}/1", self.course),
        )
    }
}

#[sqlx::test]
async fn repeatable_private_practice_has_versioned_work_and_no_grade(pool: PgPool) {
    let c = class(&pool).await;
    let item = c.client.call("POST", BANK, &c.teacher, entry(), 201).await;
    let (path, save) = c.publish_section(section(item.clone())).await;
    let mut edit = entry();
    edit["version"] = json!(1);
    edit["content"]["question"]["correct"] = json!("hail");
    c.client
        .call("PUT", &format!("{BANK}/{item}"), &c.teacher, edit, 200)
        .await;
    let list = c
        .practice_call("GET", &c.practice(), Value::Null, 200)
        .await;
    assert!(!list.to_string().contains("clouds"));
    c.practice_call("GET", &path, Value::Null, 404).await;
    let start = json!({"action":"start","number":1});
    let (_, _) = tokio::join!(
        c.practice_call("POST", &path, start.clone(), 200),
        c.practice_call("POST", &path, start.clone(), 200)
    );
    let live = c.practice_call("GET", &path, Value::Null, 200).await;
    assert_eq!(live["section"]["tasks"][0]["hint"], "Four letters");
    for secret in ["Private", "Read the first", "rain", "correct"] {
        assert!(!live.to_string().contains(secret));
    }
    c.practice_call("POST", &path, json!({"action":"start","number":2}), 409)
        .await;
    let mut invalid = draft();
    invalid["content"]["highlights"] = json!([[1, 4]]);
    c.practice_call("PUT", &save, invalid, 400).await;
    let saved = c.practice_call("PUT", &save, draft(), 200).await;
    assert_eq!(saved, c.practice_call("PUT", &save, draft(), 200).await);
    assert_eq!(saved, c.practice_call("GET", &save, Value::Null, 200).await);
    let mut stale = draft();
    stale["content"]["notes"] = json!("stale");
    c.practice_call("PUT", &save, stale, 412).await;
    c.client.call("GET", &save, &c.peer, Value::Null, 404).await;
    c.client
        .call("GET", &save, &c.teacher, Value::Null, 403)
        .await;
    c.practice_call(
        "POST",
        &path,
        json!({"action":"submit","number":1,"version":0}),
        409,
    )
    .await;
    c.practice_call(
        "POST",
        &path,
        json!({"action":"pause","number":1,"version":1}),
        200,
    )
    .await;
    sqlx::query("UPDATE practice_attempts SET paused_at=paused_at-interval '2 hours',deadline=deadline-interval '2 hours'").execute(&pool).await.unwrap();
    let paused = c.practice_call("GET", &path, Value::Null, 200).await;
    assert_eq!(paused["paused"], true);
    assert!(paused.get("section").is_none());
    c.practice_call("PUT", &save, draft(), 409).await;
    c.practice_call(
        "POST",
        &path,
        json!({"action":"resume","number":1,"version":2}),
        200,
    )
    .await;
    let current = c.practice_call("GET", &path, Value::Null, 200).await;
    assert!((598..=600).contains(&current["seconds"].as_i64().unwrap()));
    let submit = json!({"action":"submit","number":1,"version":3});
    c.practice_call("POST", &path, submit.clone(), 200).await;
    c.practice_call("POST", &path, submit, 200).await;
    c.practice_call("PUT", &save, draft(), 410).await;
    let result = c.practice_call("GET", &path, Value::Null, 200).await;
    assert_eq!(result["score"], 2);
    assert_eq!(
        result["section"]["tasks"][0]["review"],
        "Read the first sentence."
    );
    assert!(!result.to_string().contains("Private"));
    c.practice_call("POST", &path, json!({"action":"start","number":2}), 200)
        .await;
    assert_eq!(
        c.practice_call("GET", &format!("{path}?number=1"), Value::Null, 200)
            .await,
        result
    );
    c.practice_call("POST", &path, json!({"action":"start","number":3}), 409)
        .await;
    let report = c
        .practice_call(
            "GET",
            &format!("/api/courses/{}/progress", c.course),
            Value::Null,
            200,
        )
        .await;
    assert_eq!(report[0]["assessments"], json!([]));
}

#[sqlx::test]
async fn mock_clock_survives_reload_and_expiry_consumes_only_saved_work(pool: PgPool) {
    let c = class(&pool).await;
    let item = c.client.call("POST", BANK, &c.teacher, entry(), 201).await;
    let mut s = section(item);
    s["mode"] = json!("mock");
    c.client
        .call("POST", &c.practice(), &c.teacher, s.clone(), 422)
        .await;
    s["tasks"][0]["hint"] = json!("");
    s["minutes"] = Value::Null;
    c.client
        .call("POST", &c.practice(), &c.teacher, s.clone(), 422)
        .await;
    s["minutes"] = json!(5);
    let (path, save) = c.publish_section(s).await;
    sqlx::query("UPDATE enrollments SET extra_minutes=7")
        .execute(&pool)
        .await
        .unwrap();
    let start = json!({"action":"start","number":1});
    c.practice_call("POST", &path, start.clone(), 200).await;
    sqlx::query("UPDATE enrollments SET extra_minutes=0")
        .execute(&pool)
        .await
        .unwrap();
    c.practice_call("POST", &path, start, 200).await;
    let live = c.practice_call("GET", &path, Value::Null, 200).await;
    assert!((718..=720).contains(&live["seconds"].as_i64().unwrap()));
    c.practice_call("POST", &path, json!({"action":"pause","number":1}), 409)
        .await;
    c.practice_call("PUT", &save, draft(), 200).await;
    for number in 1..=2 {
        if number == 2 {
            c.practice_call("POST", &path, json!({"action":"start","number":2}), 200)
                .await;
        }
        sqlx::query(
            "UPDATE practice_attempts SET deadline=now()-interval '1 second' WHERE number=$1",
        )
        .bind(number)
        .execute(&pool)
        .await
        .unwrap();
        c.practice_call(
            "POST",
            &path,
            json!({"action":"submit","number":number,"version":1}),
            410,
        )
        .await;
        let result = c.practice_call("GET", &path, Value::Null, 200).await;
        assert_eq!(result["automatic"], true);
        assert_eq!(result["finished"], true);
        assert_eq!(result["score"], if number == 1 { 2 } else { 0 });
        assert_eq!(result.to_string().contains("Read the first"), number == 2);
        assert_eq!(result.get("marks").is_some(), number == 2);
    }
    c.practice_call("PUT", &save, draft(), 410).await;
}

#[sqlx::test]
async fn only_current_published_owned_questions_and_authorized_enrollments(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let mut private = entry();
    private["published"] = json!(false);
    for (owner, data) in [(&other, entry()), (&c.teacher, private)] {
        let id = c.client.call("POST", BANK, owner, data, 201).await;
        c.client
            .call("POST", &c.practice(), &c.teacher, section(id), 409)
            .await;
    }
    let id = c.client.call("POST", BANK, &c.teacher, entry(), 201).await;
    let mut s = section(id.clone());
    s["minutes"] = Value::Null;
    c.client
        .call("POST", &c.practice(), &other, s.clone(), 404)
        .await;
    c.practice_call("POST", &c.practice(), s.clone(), 403).await;
    let (path, save) = c.publish_section(s).await;
    c.practice_call("POST", &path, json!({"action":"start","number":1}), 200)
        .await;
    assert!(c.practice_call("GET", &path, Value::Null, 200).await["seconds"].is_null());
    sqlx::query("UPDATE enrollments SET status='cancelled' WHERE student_id=$1")
        .bind(c.student_id)
        .execute(&pool)
        .await
        .unwrap();
    c.practice_call("GET", &path, Value::Null, 404).await;
    c.practice_call("GET", &save, Value::Null, 404).await;
    c.practice_call("PUT", &save, draft(), 404).await;
}

#[sqlx::test]
async fn writing_is_ungraded_and_reading_formats_require_matching_options(pool: PgPool) {
    let c = class(&pool).await;
    for (kind, options) in [
        ("tfng", json!(["True", "False", "Not Given"])),
        ("ynng", json!(["Yes", "No", "Not Given"])),
        ("matching", json!(["A", "B"])),
        ("choice", json!(["Blue", "Green"])),
    ] {
        let mut data = entry();
        data["content"]["question"] = json!({"skill":"reading","format":"choice","prompt":"Choose","points":1,"options":options,"correct":options[0]});
        let id = c.client.call("POST", BANK, &c.teacher, data, 201).await;
        let mut s = section(id);
        c.client
            .call("POST", &c.practice(), &c.teacher, s.clone(), 422)
            .await;
        s["tasks"][0]["kind"] = json!(kind);
        let (path, save) = c.publish_section(s).await;
        c.practice_call("POST", &path, json!({"action":"start","number":1}), 200)
            .await;
        c.practice_call("PUT", &save, draft(), 400).await;
        let mut work = draft();
        work["content"]["answers"][0] = options[0].clone();
        c.practice_call("PUT", &save, work, 200).await;
        c.practice_call(
            "POST",
            &path,
            json!({"action":"submit","number":1,"version":1}),
            200,
        )
        .await;
        assert_eq!(
            c.practice_call("GET", &path, Value::Null, 200).await["score"],
            1
        );
    }
    let mut data = entry();
    data["content"]["question"] = json!({"skill":"writing","format":"manual","prompt":"Describe","rubric":"Structure","points":5});
    let id = c.client.call("POST", BANK, &c.teacher, data, 201).await;
    for kind in ["academic1", "academic2", "general1", "general2"] {
        let mut s = section(id.clone());
        s["tasks"][0]["kind"] = json!(kind);
        let (path, save) = c.publish_section(s).await;
        c.practice_call("POST", &path, json!({"action":"start","number":1}), 200)
            .await;
        c.practice_call("PUT", &save, draft(), 200).await;
        c.practice_call(
            "POST",
            &path,
            json!({"action":"submit","number":1,"version":1}),
            200,
        )
        .await;
        let result = c.practice_call("GET", &path, Value::Null, 200).await;
        assert!(result.get("score").is_none());
        assert_eq!(result["work"]["answers"][0], "RAIN");
    }
}

#[sqlx::test]
async fn publishing_retries_preserve_the_section_after_a_bank_revision(pool: PgPool) {
    let c = class(&pool).await;
    let item = c.client.call("POST", BANK, &c.teacher, entry(), 201).await;
    let path = c.practice();
    let publish = |data: &Value| {
        c.client.raw(
            "POST",
            &path,
            &c.teacher,
            axum::body::Body::from(data.to_string()),
            Some(("Idempotency-Key", "reading-section")),
        )
    };
    let mut original = section(item.clone());
    let (a, b) = tokio::join!(publish(&original), publish(&original));
    assert_eq!(a.status(), 201);
    assert_eq!(b.status(), 201);
    let id = axum::body::to_bytes(a.into_body(), 100).await.unwrap();
    assert_eq!(axum::body::to_bytes(b.into_body(), 100).await.unwrap(), id);

    let mut edited = entry();
    edited["version"] = json!(1);
    edited["content"]["question"]["prompt"] = json!("Revised prompt");
    c.client
        .call("PUT", &format!("{BANK}/{item}"), &c.teacher, edited, 200)
        .await;
    let retry = publish(&original).await;
    assert_eq!(retry.status(), 201);
    assert_eq!(
        axum::body::to_bytes(retry.into_body(), 100).await.unwrap(),
        id
    );
    // A fresh publication must resolve the new revision. A reused key cannot change the request.
    c.client
        .call("POST", &path, &c.teacher, original.clone(), 409)
        .await;
    original["tasks"][0]["revision"] = json!(2);
    assert_eq!(publish(&original).await.status(), 409);
    let list = c.practice_call("GET", &path, Value::Null, 200).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let preview = c
        .client
        .call(
            "GET",
            &format!("{path}/{}", list[0]["id"]),
            &c.teacher,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(
        preview["section"]["tasks"][0]["question"]["prompt"],
        "Water from clouds?"
    );
}
