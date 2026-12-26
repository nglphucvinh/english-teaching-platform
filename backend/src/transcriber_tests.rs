use super::*;

impl Class {
    fn reviews(&self) -> String {
        format!("/api/courses/{}/transcriber", self.course)
    }
    async fn audio_review(&self, request: bool) -> (String, String, String) {
        let response = self
            .client
            .raw(
                "POST",
                &format!(
                    "/api/courses/{}/assignment-files?speaking=true",
                    self.course
                ),
                &self.teacher,
                Body::from(AUDIO),
                Some(("X-Material-Name", "name.wav")),
            )
            .await;
        assert_eq!(response.status(), 201);
        let id: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 100).await.unwrap()).unwrap();
        let data = json!({"student_id":self.student_id,"permission_requested":request,"file_id":id,
            "part":"1","questions":["Are you interested in fashion?","What clothes do you wear?"],"title":"Fashion","storage_confirmed":true});
        let mut bad = data.clone();
        bad["storage_confirmed"] = json!(false);
        self.client
            .call("POST", &self.reviews(), &self.teacher, bad, 422)
            .await;
        for _ in 0..2 {
            assert_eq!(
                self.client
                    .call("POST", &self.reviews(), &self.teacher, data.clone(), 201)
                    .await,
                id
            );
        }
        let mut changed = data;
        changed["title"] = json!("Other");
        self.client
            .call("POST", &self.reviews(), &self.teacher, changed, 409)
            .await;
        (
            format!("{}/{id}", self.reviews()),
            format!("/api/courses/{}/drafts/transcriber/{id}", self.course),
            format!("/api/courses/{}/assignment-files/{id}", self.course),
        )
    }
}
fn draft() -> Value {
    json!({"version":0,"content":{"feedback":"Practise describing colour.",
    "answers":[{"transcript":"Private draft","note":"Give a reason","seconds":1},{"transcript":"Jeans","note":"","seconds":6}],
    "marking":{"speaking":[6,6.5,6,5.5]}}})
}

#[sqlx::test]
async fn manual_teacher_review_is_private_until_explicit_release(pool: PgPool) {
    let c = class(&pool).await;
    let (review, save, audio) = c.audio_review(false).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    for user in [&c.student, &c.peer, &other] {
        c.client.call("GET", &review, user, Value::Null, 404).await;
        c.client.call("GET", &audio, user, Value::Null, 404).await;
    }
    let list = c
        .client
        .call("GET", &c.reviews(), &c.student, Value::Null, 200)
        .await;
    assert_eq!(list["items"], json!([]));
    let list = c
        .client
        .call("GET", &c.reviews(), &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(list["enabled"], false);
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    c.client
        .call("GET", &save, &c.student, Value::Null, 403)
        .await;
    c.client
        .call(
            "PUT",
            &format!("{review}/consent"),
            &c.student,
            json!({"version":0,"allow":true}),
            409,
        )
        .await;
    let mut invalid = draft();
    invalid["content"]["marking"]["task1"] = json!([6, 6, 6, 6]);
    c.client.call("PUT", &save, &c.teacher, invalid, 422).await;
    let saved = c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    assert_eq!(
        saved,
        c.client
            .call("GET", &save, &c.teacher, Value::Null, 200)
            .await
    );
    assert_eq!(
        saved,
        c.client.call("PUT", &save, &c.teacher, draft(), 200).await
    );
    let mut stale = draft();
    stale["content"]["feedback"] = json!("stale");
    c.client.call("PUT", &save, &c.teacher, stale, 412).await;
    let mut release = json!({"version":0,"share_transcript":false,"approved":true});
    c.client
        .call("POST", &review, &c.teacher, release.clone(), 409)
        .await;
    release["version"] = json!(1);
    release["approved"] = json!(false);
    c.client
        .call("POST", &review, &c.teacher, release.clone(), 422)
        .await;
    release["approved"] = json!(true);
    for _ in 0..2 {
        c.client
            .call("POST", &review, &c.teacher, release.clone(), 200)
            .await;
    }
    let result = c
        .client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    assert_eq!(result["released"]["report"]["estimates"]["speaking"], 6.0);
    assert!(!result.to_string().contains("Private draft"));
    assert_eq!(result["released"]["answers"][0]["note"], "Give a reason");
    assert_eq!(
        c.client
            .request("GET", &audio, &c.student, Value::Null)
            .await
            .status(),
        200
    );
    c.client
        .call("GET", &audio, &c.peer, Value::Null, 404)
        .await;
    c.client
        .call("GET", &review, &c.peer, Value::Null, 404)
        .await;
    c.client.call("PUT", &save, &c.teacher, draft(), 409).await;
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM assignment_attempts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[sqlx::test]
async fn optional_generation_requires_student_permission_and_reuses_one_private_result(
    pool: PgPool,
) {
    let (c, calls, server) = mock(&pool).await;
    let (review, save, audio) = c.audio_review(true).await;
    let generate = format!("{review}/transcript");
    let consent = format!("{review}/consent");
    let yes = json!({"allow":true,"version":0});
    c.client
        .call("POST", &generate, &c.teacher, Value::Null, 404)
        .await;
    c.client
        .call("PUT", &consent, &c.teacher, yes.clone(), 403)
        .await;
    c.client
        .call("PUT", &consent, &c.peer, yes.clone(), 409)
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    c.client.call("PUT", &consent, &c.student, yes, 200).await;
    c.client
        .call("POST", &generate, &c.teacher, Value::Null, 502)
        .await;
    for _ in 0..2 {
        assert_eq!(
            c.client
                .call("POST", &generate, &c.teacher, Value::Null, 200)
                .await,
            "Draft only."
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let mut saved = draft();
    saved["content"]["marking"] = json!({});
    c.client.call("PUT", &save, &c.teacher, saved, 200).await;
    let student = c
        .client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    assert!(student["generated"].is_null() && student["released"].is_null());
    assert!(!student.to_string().contains("Private draft"));
    c.client
        .call(
            "POST",
            &review,
            &c.teacher,
            json!({"version":1,"share_transcript":true,"approved":false}),
            200,
        )
        .await;
    let result = c
        .client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    assert_eq!(result["released"]["answers"][1]["transcript"], "Jeans");
    assert!(result["released"]["report"].is_null());
    c.client
        .call("POST", &generate, &c.teacher, Value::Null, 404)
        .await;
    sqlx::query("UPDATE enrollments SET status='cancelled' WHERE student_id=$1")
        .bind(c.student_id)
        .execute(&pool)
        .await
        .unwrap();
    for user in [&c.teacher, &c.student] {
        c.client.call("GET", &review, user, Value::Null, 404).await;
        c.client.call("GET", &audio, user, Value::Null, 404).await;
    }
    server.abort();
}

#[sqlx::test]
async fn withdrawal_disallows_a_pending_provider_result(pool: PgPool) {
    let gate = Arc::new(tokio::sync::Notify::new());
    let (c, calls, server) = mock_with_gate(&pool, Some(gate.clone())).await;
    let (review, _, _) = c.audio_review(true).await;
    let consent = format!("{review}/consent");
    let generate = format!("{review}/transcript");
    let yes = json!({"version":0,"allow":true});
    c.client
        .call("PUT", &consent, &c.student, yes.clone(), 200)
        .await;
    c.client
        .call("POST", &generate, &c.teacher, Value::Null, 502)
        .await;
    let revoke = async {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while calls.load(Ordering::SeqCst) < 2 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        c.client
            .call(
                "PUT",
                &consent,
                &c.student,
                json!({"version":1,"allow":false}),
                200,
            )
            .await;
        gate.notify_one();
    };
    tokio::join!(
        revoke,
        c.client
            .call("POST", &generate, &c.teacher, Value::Null, 404)
    );
    c.client.call("PUT", &consent, &c.student, yes, 409).await;
    let result = c
        .client
        .call("GET", &review, &c.teacher, Value::Null, 200)
        .await;
    assert!(result["generated"].is_null());
    assert_eq!(result["allowed"], false);
    server.abort();
}
