use super::*;
use axum::response::IntoResponse;

impl Class {
    fn reviews(&self) -> String {
        format!("/api/courses/{}/transcriber", self.course)
    }
    async fn audio_review(&self, request: bool) -> (String, String, String) {
        self.make_review(request, "manual").await
    }
    async fn make_review(&self, request: bool, mode: &str) -> (String, String, String) {
        self.make_with_provider(request, mode, "OpenAI").await
    }
    async fn make_with_provider(
        &self,
        request: bool,
        mode: &str,
        provider: &str,
    ) -> (String, String, String) {
        self.make_with_style(request, mode, provider, false).await
    }
    async fn make_with_style(
        &self,
        request: bool,
        mode: &str,
        provider: &str,
        simple: bool,
    ) -> (String, String, String) {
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
        let mut data = json!({"student_id":self.student_id,"file_id":id,
            "ai_mode":mode,"speech_provider":provider,"part":"1","questions":["Are you interested in fashion?","What clothes do you wear?"],"title":"Fashion"});
        if simple {
            data["simple_english"] = json!(true);
        }
        if request {
            data["permission_requested"] = json!(true);
        }
        let mut bad = data.clone();
        bad["storage_confirmed"] = json!(false);
        self.client
            .call("POST", &self.reviews(), &self.teacher, bad, 422)
            .await;
        if mode == "private" {
            let mut denied = data.clone();
            denied["provider_permission"] = json!(false);
            self.client
                .call("POST", &self.reviews(), &self.teacher, denied, 422)
                .await;
        }
        let url = self.reviews();
        let submit = || {
            self.client
                .call("POST", &url, &self.teacher, data.clone(), 201)
        };
        let (first, retry) = tokio::join!(submit(), submit());
        assert_eq!(first, id);
        assert_eq!(retry, id);
        let mut other_style = data.clone();
        other_style["simple_english"] = json!(!simple);
        self.client
            .call(
                "POST",
                &self.reviews(),
                &self.teacher,
                other_style,
                if provider == "Groq" && mode != "manual" {
                    409
                } else {
                    422
                },
            )
            .await;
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
async fn delete_speaking_review_requires_owner_and_removes_only_selected_recording(pool: PgPool) {
    let storage = crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new()));
    let c = class_with_client(&pool, Client::with_storage(&pool, None, storage.clone())).await;
    let (other_review, _, _) = c.audio_review(false).await;
    let (review, save, audio) = c.audio_review(false).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let delete = format!("{review}?version=0&returned=false");
    c.client
        .call("DELETE", &delete, &c.student, Value::Null, 403)
        .await;
    c.client
        .call("DELETE", &delete, &other, Value::Null, 404)
        .await;
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    c.client
        .call("DELETE", &delete, &c.teacher, Value::Null, 409)
        .await;
    let list = c
        .client
        .call("GET", &c.reviews(), &c.teacher, Value::Null, 200)
        .await;
    let item = &list["items"][0];
    assert_eq!(item["version"], 1);
    let id = item["id"].as_i64().unwrap();
    let key: String = sqlx::query_scalar("SELECT object_key FROM assignment_files WHERE id=$1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO pronunciation_results(file_id,start_ms,end_ms,evidence) VALUES($1,0,1000,'{}')")
        .bind(id).execute(&pool).await.unwrap();
    let delete = format!("{review}?version=1&returned=false");
    assert_eq!(
        c.client
            .call("DELETE", &delete, &c.teacher, Value::Null, 200)
            .await,
        id
    );
    for path in [&review, &save, &audio] {
        c.client
            .call("GET", path, &c.teacher, Value::Null, 404)
            .await;
    }
    c.client
        .call("DELETE", &delete, &c.teacher, Value::Null, 404)
        .await;
    c.client
        .call("GET", &other_review, &c.teacher, Value::Null, 200)
        .await;
    let cleaned: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM speaking_reviews WHERE file_id=$1)
            AND NOT EXISTS(SELECT FROM pronunciation_results WHERE file_id=$1)
            AND NOT EXISTS(SELECT FROM assignment_files WHERE id=$1)
            AND EXISTS(SELECT FROM material_cleanup WHERE object_key=$2 AND course_id=$3 AND NOT claimed)"
    ).bind(id).bind(key).bind(c.course).fetch_one(&pool).await.unwrap();
    assert!(cleaned);

    // Even a stale cleanup entry must not delete a still-linked recording.
    sqlx::query(
        "INSERT INTO material_cleanup(object_key,course_id,size_bytes,delete_after)
        SELECT object_key,course_id,size_bytes,NOW() FROM assignment_files WHERE course_id=$1",
    )
    .bind(c.course)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE material_cleanup SET delete_after=NOW()")
        .execute(&pool)
        .await
        .unwrap();
    assert!(storage.cleanup_one(&pool).await.unwrap());
    assert!(!storage.cleanup_one(&pool).await.unwrap());
    let protected: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM material_cleanup JOIN assignment_files USING(object_key))",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(protected);
}

#[sqlx::test]
#[ignore = "requires the disposable S3 service from deploy/test-storage.sh"]
async fn speaking_storage_roundtrip(pool: PgPool) {
    use crate::materials::Storage;
    use object_store::{ObjectStoreExt, path::Path};

    let bucket = test_bucket("test-only-platform18");
    let storage = Storage::with_direct(bucket.clone());
    let c = class_with_client(&pool, Client::with_storage(&pool, None, storage.clone())).await;
    let (_, _, kept_audio) = c.audio_review(false).await;
    let (review, _, _) = c.audio_review(false).await;
    let id = c
        .client
        .call(
            "DELETE",
            &format!("{review}?version=0&returned=false"),
            &c.teacher,
            Value::Null,
            200,
        )
        .await
        .as_i64()
        .unwrap();
    let key: String = sqlx::query_scalar("SELECT object_key FROM material_cleanup")
        .fetch_one(&pool)
        .await
        .unwrap();
    let path = Path::from(key.as_str());
    assert_eq!(bucket.head(&path).await.unwrap().size, AUDIO.len() as u64);
    assert!(!storage.cleanup_one(&pool).await.unwrap());

    // Advance the grace period, then simulate a storage permission failure.
    let due = "UPDATE material_cleanup SET delete_after=NOW() WHERE object_key=$1";
    sqlx::query(due).bind(&key).execute(&pool).await.unwrap();
    let denied = Storage::with_direct(test_bucket("invalid-test-secret"));
    assert!(denied.cleanup_one(&pool).await.unwrap());
    assert!(bucket.head(&path).await.is_ok());
    let pending: bool = sqlx::query_scalar(
        "SELECT claimed AND delete_after>NOW() FROM material_cleanup WHERE object_key=$1",
    )
    .bind(&key)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(pending);

    // A new worker can finish the persisted job after credentials recover.
    sqlx::query(due).bind(&key).execute(&pool).await.unwrap();
    assert!(storage.cleanup_one(&pool).await.unwrap());
    assert!(matches!(
        bucket.head(&path).await,
        Err(object_store::Error::NotFound { .. })
    ));
    let removed: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT FROM material_cleanup WHERE object_key=$1)
            AND NOT EXISTS(SELECT FROM assignment_files WHERE id=$2)
            AND NOT EXISTS(SELECT FROM speaking_reviews WHERE file_id=$2)",
    )
    .bind(key)
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(removed);
    let other = c
        .client
        .request("GET", &kept_audio, &c.teacher, Value::Null)
        .await;
    assert_eq!(other.status(), 200);
    assert_eq!(to_bytes(other.into_body(), 100).await.unwrap(), AUDIO);
}

#[sqlx::test]
async fn delete_speaking_review_requires_current_release_state_and_revokes_student_access(
    pool: PgPool,
) {
    let c = class(&pool).await;
    let (review, save, audio) = c.audio_review(false).await;
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    c.client
        .call(
            "POST",
            &review,
            &c.teacher,
            json!({"version":1,"share_transcript":true,"approved":true}),
            200,
        )
        .await;
    c.client
        .call(
            "DELETE",
            &format!("{review}?version=1&returned=false"),
            &c.teacher,
            Value::Null,
            409,
        )
        .await;
    c.client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    c.client
        .call(
            "DELETE",
            &format!("{review}?version=1&returned=true"),
            &c.teacher,
            Value::Null,
            200,
        )
        .await;
    for user in [&c.teacher, &c.student] {
        c.client.call("GET", &review, user, Value::Null, 404).await;
        c.client.call("GET", &audio, user, Value::Null, 404).await;
        let list = c
            .client
            .call("GET", &c.reviews(), user, Value::Null, 200)
            .await;
        assert_eq!(list["items"], json!([]));
    }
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

fn suggestions() -> Value {
    json!({
        "answers":[{"transcript":"A little.","note":"Give a reason."},{"transcript":"I wear jeans.","note":"Name an occasion."}],
        "feedback":"Add a reason.",
        "fluency_and_coherence":"Connect the two ideas.",
        "lexical_resource":"Name a fabric.",
        "grammatical_range_and_accuracy":"Try a because clause.",
        "pronunciation":"Check the final sound in jeans."
    })
}

async fn preview_fixture(
    pool: &PgPool,
    gate: Option<Arc<tokio::sync::Notify>>,
    fail_once: bool,
) -> (Class, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let app=Router::new().route("/v1/responses",post(move |headers:HeaderMap,Json(data):Json<Value>|async move{
        assert_eq!(headers["authorization"],"Bearer test-key");
        assert_eq!(data["store"],false);
        assert_eq!(data["text"]["format"]["strict"],true);
        assert_eq!(data["text"]["format"]["schema"]["properties"]["answers"]["maxItems"],2);
        let input=&data["input"][0]["content"];
        assert!(input[0]["text"].as_str().unwrap().contains("Are you interested in fashion?"));
        assert_eq!(input[1]["type"],"input_audio");
        assert!(input[1]["audio_url"].as_str().unwrap().starts_with("data:audio/wav;base64,UklG"));
        for private in ["@example.com","name.wav","test-key"] {assert!(!data.to_string().contains(private));}
        let n=counter.fetch_add(1,Ordering::SeqCst);
        if let Some(notify)=gate{
            tokio::time::timeout(std::time::Duration::from_secs(8),notify.notified()).await.unwrap();
        }
        let mut response=suggestions();
        if fail_once && n==0{response["pronunciation"]=json!("");}
        Json(json!({"status":"completed","output":[{"type":"reasoning"},{"type":"message","content":[
            {"type":"output_text","text":response.to_string()}]}]}))
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider = Provider::local(listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let c = class_with_client(pool, Client::with_transcriber(pool, Some(provider))).await;
    (c, calls, server)
}

async fn wait_for(c: &Class, path: &str, status: &str) -> Value {
    tokio::time::timeout(std::time::Duration::from_secs(6), async {
        loop {
            let data = c
                .client
                .call("GET", path, &c.teacher, Value::Null, 200)
                .await;
            if data["ai_status"] == status {
                return data;
            }
            if status == "ready" && data["ai_status"] == "failed" {
                panic!("preview generation failed")
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap()
}

#[sqlx::test]
async fn save_automatically_creates_one_private_editable_preview(pool: PgPool) {
    let (c, calls, server) = preview_fixture(&pool, None, false).await;
    let (path, save, audio) = c.make_review(false, "private").await;
    wait_for(&c, &path, "ready").await;
    let inbox = c
        .client
        .call("GET", NOTICES, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(inbox["alerts"][0]["course_id"], c.course);
    assert_eq!(inbox["alerts"][0]["failed"], false);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    c.client
        .call("GET", &path, &c.student, Value::Null, 404)
        .await;
    c.client
        .call("GET", &audio, &c.student, Value::Null, 404)
        .await;
    c.client
        .call("GET", &save, &c.student, Value::Null, 403)
        .await;
    let mut draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(
        draft["content"]["answers"][1]["transcript"],
        "I wear jeans."
    );
    assert_eq!(
        draft["content"]["criteria"],
        json!([
            "Connect the two ideas.",
            "Name a fabric.",
            "Try a because clause.",
            "Check the final sound in jeans."
        ])
    );
    assert!(draft["content"]["marking"]["speaking"].is_null());
    let mut release = json!({"version":1,"share_transcript":true,"approved":false});
    c.client
        .call("POST", &path, &c.teacher, release.clone(), 422)
        .await;
    draft["content"]["answers"][1]["transcript"] = json!("I usually wear jeans.");
    draft["content"]["criteria"][3] = json!("Teacher correction.");
    draft.as_object_mut().unwrap().remove("saved_at");
    c.client.call("PUT", &save, &c.teacher, draft, 200).await;
    release["reviewed_ai"] = json!(true);
    c.client
        .call("POST", &path, &c.teacher, release.clone(), 409)
        .await;
    release["version"] = json!(2);
    c.client.call("POST", &path, &c.teacher, release, 200).await;
    let result = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert_eq!(result["released"]["criteria"][3], "Teacher correction.");
    assert_eq!(
        result["released"]["answers"][1]["transcript"],
        "I usually wear jeans."
    );
    assert!(result["released"]["report"].is_null());
    assert!(!result.to_string().contains("final sound"));
    let inbox = c
        .client
        .call("GET", NOTICES, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(inbox["alerts"], json!([]));
    c.client.call("GET", &path, &c.peer, Value::Null, 404).await;
    server.abort();
}

#[sqlx::test]
async fn in_app_permission_is_specific_and_partial_output_is_retryable(pool: PgPool) {
    let (c, calls, server) = preview_fixture(&pool, None, true).await;
    let (path, save, _) = c.make_review(true, "request").await;
    let consent = format!("{path}/consent");
    wait_for(&c, &path, "waiting").await;
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":0,"allow":true}),
            409,
        )
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":0,"allow":true,"feedback":true}),
            200,
        )
        .await;
    let failed = wait_for(&c, &path, "failed").await;
    assert!(
        c.client
            .call("GET", &save, &c.teacher, Value::Null, 200)
            .await
            .is_null()
    );
    let retry = format!("{path}/preview");
    let body = json!({"generation":failed["generation"],"retry":true});
    c.client
        .call("POST", &retry, &c.student, body.clone(), 403)
        .await;
    c.client
        .call("POST", &retry, &c.teacher, body.clone(), 200)
        .await;
    c.client.call("POST", &retry, &c.teacher, body, 409).await;
    wait_for(&c, &path, "ready").await;
    let result = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert!(
        result["released"].is_null()
            && result["generated"].is_null()
            && result["ai_status"].is_null()
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    server.abort();
}

#[sqlx::test]
async fn cancelled_preview_cannot_overwrite_teacher_work(pool: PgPool) {
    let gate = Arc::new(tokio::sync::Notify::new());
    let (c, calls, server) = preview_fixture(&pool, Some(gate.clone()), false).await;
    let (path, save, _) = c.make_review(true, "request").await;
    let consent = format!("{path}/consent");
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":0,"allow":true,"feedback":true}),
            200,
        )
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while calls.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await
        }
    })
    .await
    .unwrap();
    c.client.call("PUT", &save, &c.teacher, draft(), 409).await;
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":1,"allow":false}),
            200,
        )
        .await;
    let failed = wait_for(&c, &path, "failed").await;
    let retry = format!("{path}/preview");
    let mut body = json!({"generation":failed["generation"],"retry":true});
    c.client
        .call("POST", &retry, &c.teacher, body.clone(), 409)
        .await;
    body["retry"] = json!(false);
    c.client.call("POST", &retry, &c.teacher, body, 200).await;
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    gate.notify_one();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let saved = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(
        saved["content"]["answers"][0]["transcript"],
        "Private draft"
    );
    assert_eq!(saved["version"], 1);
    server.abort();
}

#[sqlx::test]
async fn groq_reuses_private_whisper_text_and_checks_provider_consent(pool: PgPool) {
    use crate::transcription::Service;
    let uploads = Arc::new(AtomicUsize::new(0));
    let feedback = Arc::new(AtomicUsize::new(0));
    let count = uploads.clone();
    let attempts = feedback.clone();
    let app = Router::new()
        .route("/v1/audio/transcriptions",post(move |headers:HeaderMap,body:Bytes|async move{
            assert_eq!(headers["authorization"],"Bearer test-key");
            let body = String::from_utf8(body.to_vec()).unwrap();
            assert!(body.contains("whisper-large-v3-turbo") && body.contains("recording.wav"));
            assert!(!body.contains("name.wav") && !body.contains("interested in fashion"));
            // Only the two reviews need word timings. The homework upload stays text-only.
            let review = count.fetch_add(1,Ordering::SeqCst) < 2;
            assert_eq!(body.contains("verbose_json"),review);
            assert_eq!(body.contains("timestamp_granularities[]"),review);
            assert_eq!(body.contains("\r\n\r\nword\r\n"),review);
            Json(json!({"text":"A little. I wear jeans.","words":[{"word":" little","start":0.2,"end":0.6,"extra":"private"}]}))
        }))
        .route("/v1/chat/completions",post(move |headers:HeaderMap, Json(body):Json<Value>|async move{
            assert_eq!(headers["authorization"],"Bearer test-key");
            assert_eq!(body["model"],"openai/gpt-oss-20b");
            assert_eq!(body["response_format"]["json_schema"]["strict"],true);
            let input=body["messages"][1]["content"].as_str().unwrap();
            assert!(input.contains("I wear jeans.") && input.contains("interested in fashion"));
            assert!(!input.contains("name.wav") && !input.contains("audio") && !input.contains("student_id"));
            let attempt=attempts.fetch_add(1,Ordering::SeqCst);
            assert_eq!(body["messages"][0]["content"].as_str().unwrap().contains("CEFR A2"),attempt<2);
            if attempt==0 {
                return Json(json!({"choices":[{"finish_reason":"length"}]}));
            }
            Json(json!({"choices":[{"finish_reason":"stop","message":{"content":suggestions().to_string()}}]}))
        }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = socket.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
    let client = Client::with_transcriber(&pool, Some(Provider::local_for(addr, Service::Groq)));
    let c = class_with_client(&pool, client).await;
    let (path, save, _) = c.make_with_style(true, "request", "Groq", true).await;
    let consent = format!("{path}/consent");
    let other = Client::with_transcriber(&pool, Some(Provider::local(addr)));
    let student_session = other.login("student@example.com", 200).await;
    let teacher_session = other.login("teacher@example.com", 200).await;
    let student_token = student_session["token"].as_str().unwrap();
    let teacher_token = teacher_session["token"].as_str().unwrap();
    let mut approve = json!({"version":0,"allow":true,"feedback":true});
    c.client
        .call("PUT", &consent, &c.student, approve.clone(), 409)
        .await;
    approve["speech_provider"] = json!("Groq");
    other
        .call("PUT", &consent, student_token, approve.clone(), 409)
        .await;
    assert_eq!(uploads.load(Ordering::SeqCst), 0);
    c.client
        .call("PUT", &consent, &c.student, approve, 200)
        .await;
    let failed = wait_for(&c, &path, "failed").await;
    assert_eq!(failed["generated"], "A little. I wear jeans.");
    let track: Value = sqlx::query_scalar("SELECT whisper_words FROM speaking_reviews")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        track,
        json!([{"word":"little","start_ms":200,"end_ms":600}])
    );
    assert!(failed.get("whisper_words").is_none());
    let visible = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert!(visible["generated"].is_null());
    let retry = json!({"retry":true,"generation":failed["generation"]});
    other
        .call(
            "POST",
            &format!("{path}/preview"),
            teacher_token,
            retry.clone(),
            409,
        )
        .await;
    c.client
        .call("POST", &format!("{path}/preview"), &c.teacher, retry, 200)
        .await;
    wait_for(&c, &path, "ready").await;
    let draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    let criteria = &draft["content"]["criteria"];
    assert_eq!(draft["content"]["style"]["simple"], true);
    assert!(
        criteria[0]
            .as_str()
            .unwrap()
            .contains("Listen to check your speed")
    );
    assert!(
        criteria[3]
            .as_str()
            .unwrap()
            .contains("Listen to check your sounds")
    );
    assert_eq!(
        draft["content"]["refinement"]["coherence"],
        "Connect the two ideas."
    );
    assert_eq!(uploads.load(Ordering::SeqCst), 1);
    assert_eq!(feedback.load(Ordering::SeqCst), 2);
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":1,"allow":false}),
            200,
        )
        .await;
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT whisper_words IS NULL FROM speaking_reviews")
            .fetch_one(&pool)
            .await
            .unwrap()
    );
    let (private, _, _) = c.make_with_provider(false, "private", "Groq").await;
    wait_for(&c, &private, "ready").await;
    assert_eq!(uploads.load(Ordering::SeqCst), 2);
    let id = c.assign(speaking(), 201).await;
    let file = c.recording(&id, "name.wav", AUDIO, 201).await;
    let history = c.history(&id);
    let mut data = json!({"attempt":1,"file_id":file,"allow_transcription":true});
    c.client
        .call("POST", &history, &c.student, data.clone(), 409)
        .await;
    data["speech_provider"] = json!("Groq");
    let attempt = c.client.call("POST", &history, &c.student, data, 201).await;
    let request = format!("{history}/{attempt}/transcript");
    other
        .call("POST", &request, teacher_token, Value::Null, 503)
        .await;
    let text = c
        .client
        .call("POST", &request, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(text, "A little. I wear jeans.");
    assert_eq!(uploads.load(Ordering::SeqCst), 3);
    server.abort();
}

#[sqlx::test]
async fn older_replicas_can_release_or_revoke_a_timed_review(pool: PgPool) {
    let (provider, server) = mock_coach(Arc::new(AtomicUsize::new(0)), Coach::Success).await;
    let c = class_with_client(&pool, Client::with_transcriber(&pool, Some(provider))).await;
    let (path, _, _) = c.make_with_provider(true, "request", "Groq").await;
    c.client
        .call(
            "PUT",
            &format!("{path}/consent"),
            &c.student,
            json!({"version":0,"allow":true,"feedback":true,"speech_provider":"Groq"}),
            200,
        )
        .await;
    wait_for(&c, &path, "ready").await;
    server.abort();

    // Both updates deliberately omit the new column. Roll back the release so
    // the withdrawal exercises the same review with its timing track intact.
    let mut tx = pool.begin().await.unwrap();
    let cleared: bool = sqlx::query_scalar(
        "UPDATE speaking_reviews SET released='{}',release_request='{}',content=NULL,
         draft_transcript=NULL WHERE whisper_words IS NOT NULL
         RETURNING whisper_words IS NULL AND released IS NOT NULL",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert!(cleared);
    tx.rollback().await.unwrap();
    let revoked: bool = sqlx::query_scalar(
        "UPDATE speaking_reviews SET allow_transcription=false,consent_version=consent_version+1
         WHERE whisper_words IS NOT NULL
         RETURNING whisper_words IS NULL AND NOT allow_transcription AND draft_transcript IS NOT NULL",
    ).fetch_one(&pool).await.unwrap();
    assert!(revoked);
}

async fn pronunciation_class(pool: &PgPool, budget: i32) -> (Class, Arc<tokio::sync::Notify>) {
    let gate = Arc::new(tokio::sync::Notify::new());
    let client = Client::with_pronunciation(
        pool,
        None,
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(budget, gate.clone())),
    );
    (class_with_client(pool, client).await, gate)
}

#[sqlx::test]
async fn pronunciation_checks_three_minutes_directly_and_keeps_recording_private(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 180).await;
    let (review, save, audio) = c.audio_review(false).await;
    let path = format!("{review}/pronunciation");
    let run = json!({"start_ms":1200,"end_ms":181200,"attempts":0});
    c.client
        .call("POST", &path, &c.student, run.clone(), 403)
        .await;
    for (key, value) in [
        ("start_ms", json!(-1)),
        ("end_ms", json!(2199)),
        ("end_ms", json!(181201)),
        ("attempts", json!(-1)),
    ] {
        let mut invalid = run.clone();
        invalid[key] = value;
        c.client.call("POST", &path, &c.teacher, invalid, 422).await;
    }
    gate.notify_one();
    let result = c
        .client
        .call("POST", &path, &c.teacher, run.clone(), 200)
        .await;
    assert_eq!(result["cached"], false);
    assert_eq!(result["evidence"]["accuracy"], 82.5);
    assert_eq!(result["evidence"]["cues"][0]["start_ms"], 1300);
    assert_eq!(result["evidence"]["cues"][0]["sound"]["symbol"], "k");
    let mut saved = run.clone();
    saved["attempts"] = json!(1);
    let cached = c.client.call("POST", &path, &c.teacher, saved, 200).await;
    assert_eq!(cached["cached"], true);
    assert_eq!(cached["evidence"], result["evidence"]);
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap(),
        180
    );
    let detail = c
        .client
        .call("GET", &review, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(detail["pronunciation"]["end_ms"], 181200);
    assert_eq!(detail["pronunciation"]["attempts"], 1);
    assert!(!detail.to_string().contains("comfortable"));
    for url in [&review, &audio] {
        c.client
            .call("GET", url, &c.student, Value::Null, 404)
            .await;
    }
    c.client
        .call("POST", &path, &c.teacher, run.clone(), 409)
        .await;
    let mut retry = run;
    retry["attempts"] = json!(1);
    retry["end_ms"] = json!(2200);
    c.client
        .call("POST", &path, &c.teacher, retry.clone(), 429)
        .await;
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    c.client
        .call(
            "POST",
            &review,
            &c.teacher,
            json!({"version":1,"share_transcript":false,"approved":true}),
            200,
        )
        .await;
    c.client.call("POST", &path, &c.teacher, retry, 409).await;
    let student = c
        .client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM pronunciation_results")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert!(student["pronunciation"]["saved"].is_null());
    assert!(student["pronunciation"]["start_ms"].is_null());
    assert!(!student.to_string().contains("comfortable"));
}

#[derive(Clone, Copy)]
enum Coach {
    Success,
    Incomplete,
    Transient,
    RateLimited,
    Partial,
    CorrectFluency,
    Denied,
}

async fn mock_coach(
    counter: Arc<AtomicUsize>,
    scenario: Coach,
) -> (Provider, tokio::task::JoinHandle<()>) {
    mock_coach_with_gate(counter, scenario, None).await
}

#[derive(Clone)]
enum CoachGate {
    Preview(Arc<tokio::sync::Notify>),
    Overall(Arc<tokio::sync::Barrier>),
    Simple,
}

async fn mock_coach_with_gate(
    counter: Arc<AtomicUsize>,
    scenario: Coach,
    gate: Option<CoachGate>,
) -> (Provider, tokio::task::JoinHandle<()>) {
    let app=Router::new()
        .route("/v1/audio/transcriptions",post(||async {Json(json!({
            "text":"A little. I wear jeans. Some.",
            "words":[{"word":"little","start":1.10,"end":1.40},{"word":"some","start":25.0,"end":25.4}]
        }))}))
        .route("/v1/chat/completions",post(move |Json(body):Json<Value>| async move {
        let schema=&body["response_format"]["json_schema"];
        let simple=body["messages"][0]["content"].as_str().unwrap().contains("CEFR A2");
        if matches!(gate,Some(CoachGate::Simple)) {
            assert_eq!(simple,schema["name"]!="speaking_rewrite");
        }
        if schema["name"]=="speaking_transcript_update" {
            let input:Value=serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
            let keys=schema["schema"]["required"].as_array().unwrap();
            let mut output=json!({});
            for key in keys {
                let key=key.as_str().unwrap();
                output[key]=json!(match key {
                    "answer_1"=>"Explain what you like.",
                    "answer_2"=>"Give a clothing example.",
                    "vocabulary"=>"Try a word for colour.",
                    "grammar"=>"Check your verbs.",
                    "coherence"=>"Link ideas with because.",
                    _=>panic!("Unexpected target")
                });
            }
            for answer in input.as_object().unwrap().values(){
                assert_eq!(answer.as_object().unwrap().len(),2);
                assert!(answer["question"].is_string() && answer["transcript"].is_string());
            }
            if matches!(gate,Some(CoachGate::Simple)) {
                let mut expected=json!({"answer_1":{"question":"Are you interested in fashion?","transcript":"Yes, I like fashion."}});
                if keys.iter().any(|key|matches!(key.as_str(),Some("coherence"|"vocabulary"|"grammar"|"answer_2"))) {
                    expected["answer_2"]=json!({"question":"What clothes do you wear?","transcript":"I wear jeans every day."});
                }
                assert_eq!(input,expected);
            }
            counter.fetch_add(1,Ordering::SeqCst);
            return Json(json!({"choices":[{"finish_reason":"stop","message":{"content":output.to_string()}}]})).into_response();
        }
        if schema["name"]=="speaking_rewrite" {
            let input:Value=serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
            assert_eq!(input.as_object().unwrap().len(),3);
            assert_eq!(input["notes"].as_array().unwrap().len(),2);
            if matches!(gate,Some(CoachGate::Simple)) {
                assert_eq!(input["notes"],json!(["My own note.","Name an occasion."]));
            }
            assert_eq!(input["criteria"].as_array().unwrap().len(),4);
            assert!(input["feedback"].is_string());
            assert!(!input.to_string().contains("I wear jeans."));
            let mut output=input;
            output["notes"][0]=json!("Say why you like it.");
            output["criteria"][1]=json!("Say what your clothes are made of.");
            output["feedback"]=json!(if simple {"Say why."} else {"Explain your choice."});
            counter.fetch_add(1,Ordering::SeqCst);
            return Json(json!({"choices":[{"finish_reason":"stop","message":{"content":output.to_string()}}]})).into_response();
        }
        if schema["name"]=="speaking_preview" {
            if let Some(CoachGate::Preview(gate)) = gate {
                // Seed a failed course preview and a ready Tools draft. Hold the
                // teacher's retry until the browser has switched to Calendar.
                match counter.fetch_add(1, Ordering::SeqCst) {
                    0 => return Json(json!({"choices":[{"finish_reason":"length"}]})).into_response(),
                    2 => gate.notified().await,
                    _ => {}
                }
            }
            return Json(json!({"choices":[{"finish_reason":"stop","message":{"content":suggestions().to_string()}}]})).into_response();
        }
        if schema["name"]=="speaking_overall" {
            if let Some(CoachGate::Overall(barrier)) = gate {
                barrier.wait().await;
                barrier.wait().await;
            }
            let input:Value=serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
            assert_eq!(input.as_object().unwrap().len(),4);
            for name in ["fluency_and_coherence","lexical_resource","grammatical_range_and_accuracy","pronunciation"] {
                assert!(input[name].is_string());
            }
            let feedback = if input["lexical_resource"] == "Use the word linen." {
                "Describe a shirt using the word linen."
            } else if input["lexical_resource"] == "Reject score." {
                "Band 7."
            } else {
                "Link your ideas and practise the last sound in jeans."
            };
            counter.fetch_add(1,Ordering::SeqCst);
            return Json(json!({"choices":[{"finish_reason":"stop","message":{"content":json!({"feedback":feedback}).to_string()}}]})).into_response();
        }
        assert_eq!(schema["schema"]["required"],json!(["feedback","fluency"]));
        let input=body["messages"][1]["content"].as_str().unwrap();
        let coaching: Value = serde_json::from_str(input).unwrap();
        assert!(coaching["review_words"].as_array().unwrap().iter().all(|w|
            w.get("sounds").is_none() && w.get("whisper_word").is_none() && w["word"] != "little" && w["word"] != "some"));
        match coaching["words_assessed"].as_u64().unwrap() {
            112 => {
                assert!(input.contains("comfortable") && input.contains("82.5"));
                if coaching["review_words"].as_array().unwrap().len()>1 {
                    assert_eq!(coaching["review_words"].as_array().unwrap().len(),26);
                    assert!(input.contains("awesome"));
                }
            },
            111 => {
                assert_eq!(coaching["accuracy"], 82.7);
                assert_eq!(coaching["review_words"], json!([]));
            },
            110 => {
                assert_eq!(coaching["accuracy"], 82.9);
                assert_eq!(coaching["review_words"].as_array().unwrap().len(), 24);
                assert!(input.contains("family"));
                assert!(!input.contains("comfortable") && !input.contains("awesome"));
            },
            _ => panic!("Unexpected word count"),
        }
        for forbidden in ["start_ms","name.wav","student_id","questions","transcript","audio"] {
            assert!(!input.contains(forbidden));
        }
        let call=counter.fetch_add(1,Ordering::SeqCst);
        match scenario {
            Coach::Incomplete if call==0 => return Json(json!({"choices":[{"finish_reason":"length"}]})).into_response(),
            Coach::Transient if call==0 => return axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response(),
            Coach::Denied => return (axum::http::StatusCode::UNAUTHORIZED,"sensitive diagnostic").into_response(),
            Coach::RateLimited => return (axum::http::StatusCode::TOO_MANY_REQUESTS,[("retry-after","0")],"sensitive diagnostic").into_response(),
            _=>{}
        }
        let feedback = if input.contains("comfortable") {"Replay comfortable, then say it in a short sentence."} else {"Practise saying a short sentence clearly."};
        let mut message=json!({"feedback":feedback,"fluency":"Practise pausing between phrases."});
        let prompt=body["messages"][0]["content"].as_str().unwrap();
        if matches!(scenario,Coach::CorrectFluency) {
            if call==0 {
                message["fluency"]=json!("Private example 85/100.");
            } else {
                assert!(prompt.contains("Correct the fluency field. Remove numerical values"));
                assert!(prompt.contains("feedback field is already saved"));
                assert!(!body.to_string().contains("Private example"));
                message["feedback"]=json!("");
                message["fluency"]=json!("  Practise for 30\r\nseconds.\tRepeat 3 times. ");
            }
        }
        if matches!(scenario,Coach::Partial) {
            if call>0 {
                assert!(prompt.contains("Correct the feedback field. Remove all band references"));
                assert!(prompt.contains("fluency field is already saved"));
                assert!(!body.to_string().contains("Band 7."));
            }
            if call<2 {
                message["feedback"]=json!("Band 7.");
            } else {
                message["fluency"]=json!("New pacing advice.");
            }
        }
        Json(json!({"choices":[{"finish_reason":"stop","message":{"content":message.to_string()}}]})).into_response()
    }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider = Provider::local_for(
        socket.local_addr().unwrap(),
        crate::transcription::Service::Groq,
    );
    (
        provider,
        tokio::spawn(async move { axum::serve(socket, app).await.unwrap() }),
    )
}

#[sqlx::test]
async fn pronunciation_four_clips_and_feedback_retry_reuse_saved_evidence(pool: PgPool) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) = mock_coach(calls.clone(), Coach::Incomplete).await;
    let gate = Arc::new(tokio::sync::Notify::new());
    let client = Client::with_pronunciation(
        &pool,
        Some(provider),
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(4, gate.clone())),
    );
    let c = class_with_client(&pool, client).await;
    let (review, _, _) = c.make_with_provider(false, "manual", "Groq").await;
    let path = format!("{review}/pronunciation");
    for n in 0..4 {
        gate.notify_one();
        let run = json!({"attempts":n,"start_ms":n*1000,"end_ms":(n+1)*1000});
        let data = c.client.call("POST", &path, &c.teacher, run, 200).await;
        assert_eq!(data["cached"], false);
        assert_eq!(data["suggestion"].is_null(), n == 0);
        assert_eq!(data["fluency_suggestion"].is_null(), n == 0);
    }
    let mut retry = json!({"attempts":4,"start_ms":0,"end_ms":1000,"retry_feedback":true});
    for _ in 0..2 {
        let saved = c
            .client
            .call("POST", &path, &c.teacher, retry.clone(), 200)
            .await;
        assert_eq!(saved["cached"], true);
        assert_eq!(
            saved["fluency_suggestion"],
            "Practise pausing between phrases."
        );
        assert!(
            saved["suggestion"]
                .as_str()
                .unwrap()
                .contains("Replay comfortable")
        );
    }
    retry["end_ms"] = json!(2000);
    c.client.call("POST", &path, &c.teacher, retry, 409).await;
    assert_eq!(calls.load(Ordering::SeqCst), 5);
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    server.abort();
}

#[sqlx::test]
async fn pronunciation_review_filters_feedback_persists_and_restores(pool: PgPool) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) = mock_coach(calls.clone(), Coach::Incomplete).await;
    let gate = Arc::new(tokio::sync::Notify::new());
    let client = Client::with_pronunciation(
        &pool,
        Some(provider),
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(1, gate.clone())),
    );
    let c = class_with_client(&pool, client).await;
    let (review, _, _) = c.make_with_provider(false, "manual", "Groq").await;
    let path = format!("{review}/pronunciation");
    gate.notify_one();
    let run = json!({"attempts":0,"start_ms":0,"end_ms":1000,"defer_feedback":true});
    let first = c.client.call("POST", &path, &c.teacher, run, 200).await;
    assert!(first["suggestion"].is_null());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let open = json!({"attempts":1,"start_ms":0,"end_ms":1000});
    let mut change = open.clone();
    for invalid in [json!([-1]), json!([1]), json!([0, 0])] {
        change["selection"] = json!({"revision":0,"excluded":invalid});
        c.client
            .call("POST", &path, &c.teacher, change.clone(), 422)
            .await;
    }
    change["selection"] = json!({"revision":0,"excluded":[0]});
    c.client
        .call("POST", &path, &c.student, change.clone(), 403)
        .await;
    // A different selection starts fresh even if an earlier generation failed.
    sqlx::query("UPDATE pronunciation_results SET feedback_rejections=$1")
        .bind(json!({"fluency":"empty_field"}))
        .execute(&pool)
        .await
        .unwrap();
    let failed = c
        .client
        .call("POST", &path, &c.teacher, change.clone(), 200)
        .await;
    assert!(failed["suggestion"].is_null());
    assert_eq!(failed["excluded"], json!([0]));
    assert_eq!(
        sqlx::query_scalar::<_, Value>("SELECT feedback_rejections FROM pronunciation_results")
            .fetch_one(&pool)
            .await
            .unwrap(),
        json!({})
    );
    c.client
        .call("POST", &path, &c.teacher, change.clone(), 409)
        .await;
    change["selection"]["revision"] = json!(1);
    let updated = c
        .client
        .call("POST", &path, &c.teacher, change.clone(), 200)
        .await;
    assert_eq!(
        updated["suggestion"],
        "Practise saying a short sentence clearly."
    );
    let reopened = c.client.call("POST", &path, &c.teacher, open, 200).await;
    assert_eq!(reopened, updated);
    change["selection"]["excluded"] = json!([]);
    let restored = c.client.call("POST", &path, &c.teacher, change, 200).await;
    assert!(
        restored["suggestion"]
            .as_str()
            .unwrap()
            .contains("comfortable")
    );
    assert_eq!(restored["revision"], 2);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    server.abort();
}

#[sqlx::test]
async fn pronunciation_retries_transient_failure_once(pool: PgPool) {
    check_coach(pool, Coach::Transient).await;
}
#[sqlx::test]
async fn pronunciation_reports_persistent_rate_limit(pool: PgPool) {
    check_coach(pool, Coach::RateLimited).await;
}
#[sqlx::test]
async fn pronunciation_does_not_retry_credentials(pool: PgPool) {
    check_coach(pool, Coach::Denied).await;
}
#[sqlx::test]
async fn pronunciation_retries_only_missing_feedback(pool: PgPool) {
    check_coach(pool, Coach::Partial).await;
}

#[sqlx::test]
async fn pronunciation_corrects_invalid_fluency_on_retry(pool: PgPool) {
    check_coach(pool, Coach::CorrectFluency).await;
}

async fn check_coach(pool: PgPool, scenario: Coach) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) = mock_coach(calls.clone(), scenario).await;
    let gate = Arc::new(tokio::sync::Notify::new());
    let client = Client::with_pronunciation(
        &pool,
        Some(provider),
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(1, gate.clone())),
    );
    let c = class_with_client(&pool, client).await;
    let (review, _, _) = c.make_with_provider(false, "manual", "Groq").await;
    let path = format!("{review}/pronunciation");
    gate.notify_one();
    let run = json!({"attempts":0,"start_ms":0,"end_ms":1000});
    use tracing::instrument::WithSubscriber;
    let (output, subscriber) =
        crate::diagnostics::capture("english_platform_backend::pronunciation::coaching=info");
    let data = c
        .client
        .call("POST", &path, &c.teacher, run, 200)
        .with_subscriber(subscriber)
        .await;
    let logs = std::fs::read_to_string(output.path()).unwrap();
    let expected: &[&str] = match scenario {
        Coach::Denied => &["ERROR"],
        Coach::RateLimited => &["WARN", "WARN"],
        Coach::Partial => &["WARN", "ERROR"],
        Coach::Transient | Coach::CorrectFluency => &["WARN", "INFO"],
        _ => unreachable!(),
    };
    let events = logs
        .lines()
        .filter(|line| line.contains("groq_pronunciation"))
        .collect::<Vec<_>>();
    assert_eq!(events.len(), expected.len(), "{logs}");
    for (i, (line, level)) in events.iter().zip(expected).enumerate() {
        assert!(line.contains(level) && line.contains("elapsed_ms="));
        assert!(line.contains(&format!("attempt={}", i + 1)));
        if *level != "INFO" {
            assert!(line.contains(&format!("retrying={}", i + 1 < expected.len())));
        }
    }
    for private in [
        "comfortable",
        "Practise pausing",
        "Band 7",
        "Private example",
        "sensitive diagnostic",
        "name.wav",
        "82.5",
        "teacher@example.com",
    ] {
        assert!(!logs.contains(private));
    }
    let count = if matches!(scenario, Coach::Denied) {
        1
    } else {
        2
    };
    assert_eq!(calls.load(Ordering::SeqCst), count);
    assert!(!data.to_string().contains("sensitive diagnostic"));
    let issue = &data["feedback_issue"];
    if matches!(scenario, Coach::Transient | Coach::CorrectFluency) {
        assert!(issue.is_null());
        assert!(logs.contains("retrying=true"));
        if matches!(scenario, Coach::CorrectFluency) {
            assert!(logs.contains("fluency_reason=\"numeric_content\""));
            assert_eq!(
                data["fluency_suggestion"],
                "Practise for 30 seconds. Repeat 3 times."
            );
        } else {
            assert!(logs.contains("http_status=503"));
        }
        assert!(logs.contains("groq_pronunciation succeeded") && logs.contains("attempt=2"));
        assert!(data["suggestion"].is_string());
    } else {
        assert_eq!(issue["attempts"], count);
        assert!(logs.contains(issue["reference"].as_str().unwrap()));
        assert!(logs.contains(issue["code"].as_str().unwrap()));
        assert_eq!(issue["reference"].as_str().unwrap().len(), 12);
        assert_eq!(
            issue["code"],
            match scenario {
                Coach::Denied => "authorization",
                Coach::RateLimited => "rate_limit",
                Coach::Partial => "invalid_pronunciation",
                _ => unreachable!(),
            }
        );
        assert!(data["suggestion"].is_null());
    }
    if matches!(scenario, Coach::Partial) {
        assert_eq!(issue["reasons"], json!({"pronunciation":"band_reference"}));
        assert!(logs.contains("pronunciation_reason=\"band_reference\""));
        assert_eq!(
            data["fluency_suggestion"],
            "Practise pausing between phrases."
        );
        let mut reopen = json!({"attempts":1,"start_ms":0,"end_ms":1000});
        let cached = c
            .client
            .call("POST", &path, &c.teacher, reopen.clone(), 200)
            .await;
        assert_eq!(cached["fluency_suggestion"], data["fluency_suggestion"]);
        assert!(cached.get("feedback_rejections").is_none());
        assert_eq!(
            sqlx::query_scalar::<_, Value>("SELECT feedback_rejections FROM pronunciation_results")
                .fetch_one(&pool)
                .await
                .unwrap(),
            json!({"pronunciation":"band_reference"})
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        reopen["selection"] = json!({"revision":0,"excluded":[]});
        let completed = c.client.call("POST", &path, &c.teacher, reopen, 200).await;
        assert_eq!(completed["fluency_suggestion"], data["fluency_suggestion"]);
        assert!(completed["suggestion"].is_string());
        assert!(completed["feedback_issue"].is_null());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }
    assert_eq!(
        sqlx::query_scalar::<_, Value>("SELECT feedback_rejections FROM pronunciation_results")
            .fetch_one(&pool)
            .await
            .unwrap(),
        json!({})
    );
    server.abort();
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
}

#[sqlx::test]
async fn pronunciation_only_explicit_legacy_refresh_spends_more_quota(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 2).await;
    let (review, _, _) = c.audio_review(false).await;
    let path = format!("{review}/pronunciation");
    let mut run = json!({"attempts":0,"start_ms":0,"end_ms":1000});
    gate.notify_one();
    c.client
        .call("POST", &path, &c.teacher, run.clone(), 200)
        .await;
    run["attempts"] = json!(1);
    run["refresh_revision"] = json!(0);
    c.client
        .call("POST", &path, &c.teacher, run.clone(), 409)
        .await;
    sqlx::query("UPDATE pronunciation_results SET evidence=jsonb_set(evidence-'accuracy_sum','{attention}','26'), sound_details=NULL")
        .execute(&pool).await.unwrap();
    let mut open = run.clone();
    open["refresh_revision"] = Value::Null;
    let old = c.client.call("POST", &path, &c.teacher, open, 200).await;
    assert_eq!(old["evidence"]["attention"], 26);
    assert!(old["evidence"]["cues"][0].get("sounds").is_none());
    assert_eq!(old["evidence"]["cues"][0]["sound"]["symbol"], "k");
    assert_eq!(old["cached"], true);
    gate.notify_one();
    let fresh = c.client.call("POST", &path, &c.teacher, run, 200).await;
    assert_eq!(fresh["cached"], false);
    assert_eq!(fresh["revision"], 1);
    assert_eq!(fresh["evidence"]["attention"], 1);
    assert_eq!(
        fresh["evidence"]["cues"][0]["sounds"][1]["top"],
        json!(["ə", "ʌ"])
    );
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
}

#[sqlx::test]
async fn overall_tools_suggestions_are_private_to_the_owner(pool: PgPool) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) = mock_coach(calls.clone(), Coach::Success).await;
    let c = class_with_client(&pool, Client::with_transcriber(&pool, Some(provider))).await;
    let other = teacher(&c.client, &c.admin, "another@example.com").await;
    let id = tool_recording_with_provider(&c, "1", "private", "Groq").await;
    let path = format!("{TOOLS}/{id}");
    wait_for(&c, &path, "ready").await;
    let endpoint = format!("{path}/overall");
    for (actor, expected) in [(&other, 404), (&c.student, 403), (&c.teacher, 200)] {
        c.client
            .call("POST", &endpoint, actor, json!({"version":1}), expected)
            .await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    server.abort();
}

#[sqlx::test]
async fn simple_english_stays_private_and_rewrites_only_saved_feedback(pool: PgPool) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) =
        mock_coach_with_gate(calls.clone(), Coach::Success, Some(CoachGate::Simple)).await;
    let gate = Arc::new(tokio::sync::Notify::new());
    let client = Client::with_pronunciation(
        &pool,
        Some(provider),
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(60, gate.clone())),
    );
    let c = class_with_client(&pool, client).await;
    let (path, save, _) = c.make_with_style(false, "private", "Groq", true).await;
    wait_for(&c, &path, "ready").await;
    let load = || c.client.call("GET", &save, &c.teacher, Value::Null, 200);
    let initial = load().await;
    assert_eq!(initial["content"]["style"]["simple"], true);
    let mut legacy = initial["content"].clone();
    legacy.as_object_mut().unwrap().remove("style");
    legacy["answers"][0]["note"] = json!("My own note.");
    let old = c
        .client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":initial["version"],"content":legacy}),
            200,
        )
        .await;
    assert!(old["content"].get("style").is_none());
    let saved = load().await;
    assert_eq!(saved["content"]["style"]["simple"], true);
    let endpoint = format!("{path}/overall");
    let version = &saved["version"];
    c.client
        .call(
            "POST",
            &endpoint,
            &c.teacher,
            json!({"version":version}),
            200,
        )
        .await;
    gate.notify_one();
    let result = c
        .client
        .call(
            "POST",
            &format!("{path}/pronunciation"),
            &c.teacher,
            json!({"start_ms":0,"end_ms":1000,"attempts":0}),
            200,
        )
        .await;
    assert!(result["suggestion"].is_string());
    let body = json!({"version":version,"rewrite_simple_english":false});
    c.client
        .call(
            "POST",
            &endpoint,
            &c.teacher,
            json!({"version":version,"rewrite_simple_english":true}),
            422,
        )
        .await;
    c.client
        .call(
            "POST",
            &endpoint,
            &c.teacher,
            json!({"version":initial["version"],"rewrite_simple_english":false}),
            409,
        )
        .await;
    let preview = c
        .client
        .call("POST", &endpoint, &c.teacher, body, 200)
        .await;
    assert_eq!(preview["feedback"], "Explain your choice.");
    assert_eq!(load().await, saved);
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    let mut changed = saved["content"].clone();
    changed["style"]["simple"] = json!(false);
    changed["feedback"] = preview["feedback"].clone();
    let updated = c
        .client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":version,"content":changed}),
            200,
        )
        .await;
    assert_eq!(updated["content"]["answers"][0]["note"], "My own note.");
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM pronunciation_results WHERE suggestion IS NULL AND fluency_suggestion IS NULL AND evidence IS NOT NULL").fetch_one(&pool).await.unwrap(),1);
    server.abort();
}

#[sqlx::test]
async fn overall_budget_survives_edits_and_serializes_the_last_reservation(pool: PgPool) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) = mock_coach(calls.clone(), Coach::Success).await;
    let c = class_with_client(&pool, Client::with_transcriber(&pool, Some(provider))).await;
    let (path, save, _) = c.make_with_provider(false, "private", "Groq").await;
    wait_for(&c, &path, "ready").await;
    let endpoint = format!("{path}/overall");
    let mut draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    for _ in 0..9 {
        c.client
            .call(
                "POST",
                &endpoint,
                &c.teacher,
                json!({"version":draft["version"]}),
                200,
            )
            .await;
    }
    let last = || {
        c.client.request(
            "POST",
            &endpoint,
            &c.teacher,
            json!({"version":draft["version"]}),
        )
    };
    let (a, b) = tokio::join!(last(), last());
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 429]);
    draft["content"]["criteria"][1] = json!("Use the word linen.");
    let saved = c
        .client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":draft["version"],"content":draft["content"]}),
            200,
        )
        .await;
    let request = json!({"version":saved["version"]});
    c.client
        .call("POST", &endpoint, &c.teacher, request.clone(), 429)
        .await;
    c.client
        .call(
            "POST",
            &endpoint,
            &c.teacher,
            json!({"version":saved["version"],"rewrite_simple_english":true}),
            429,
        )
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 10);
    sqlx::query("UPDATE speaking_reviews SET overall_day=overall_day-1")
        .execute(&pool)
        .await
        .unwrap();
    let result = c
        .client
        .call("POST", &endpoint, &c.teacher, request, 200)
        .await;
    assert_eq!(result, "Describe a shirt using the word linen.");
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT overall_requests FROM speaking_reviews")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    server.abort();
}

#[sqlx::test]
async fn overall_discards_a_response_after_another_tab_updates_the_draft(pool: PgPool) {
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let (provider, server) = mock_coach_with_gate(
        Arc::new(AtomicUsize::new(0)),
        Coach::Success,
        Some(CoachGate::Overall(barrier.clone())),
    )
    .await;
    let c = class_with_client(&pool, Client::with_transcriber(&pool, Some(provider))).await;
    let (path, save, _) = c.make_with_provider(false, "private", "Groq").await;
    wait_for(&c, &path, "ready").await;
    let mut draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    let endpoint = format!("{path}/overall");
    let request = c.client.call(
        "POST",
        &endpoint,
        &c.teacher,
        json!({"version":draft["version"]}),
        409,
    );
    let edit = async {
        barrier.wait().await;
        draft["content"]["criteria"][3] = json!("My new pronunciation comment.");
        c.client
            .call(
                "PUT",
                &save,
                &c.teacher,
                json!({"version":draft["version"],"content":draft["content"]}),
                200,
            )
            .await;
        barrier.wait().await;
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(request, edit)
    })
    .await
    .unwrap();
    server.abort();
}

#[sqlx::test]
async fn legacy_autosave_preserves_overall_undo_until_the_teacher_edits_feedback(pool: PgPool) {
    use ielts_feedback::refinement::Overall;
    let (provider, server) = mock_coach(Arc::new(AtomicUsize::new(0)), Coach::Success).await;
    let c = class_with_client(&pool, Client::with_transcriber(&pool, Some(provider))).await;
    let (path, save, _) = c.make_with_provider(false, "private", "Groq").await;
    wait_for(&c, &path, "ready").await;
    let draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    let mut content = draft["content"].clone();
    let mut history: Overall = serde_json::from_value(content["overall"].clone()).unwrap();
    let mut feedback = content["feedback"].as_str().unwrap().to_owned();
    history.accept(
        &serde_json::from_value(content["criteria"].clone()).unwrap(),
        &mut feedback,
        "Accepted goal.".into(),
    );
    content["feedback"] = json!(feedback);
    content["overall"] = json!(history);
    let saved = c
        .client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":draft["version"],"content":content}),
            200,
        )
        .await;
    content.as_object_mut().unwrap().remove("overall");
    content["criteria"][0] = json!("Keep a steady pace.");
    let legacy = json!({"version":saved["version"],"content":content});
    let ack = c
        .client
        .call("PUT", &save, &c.teacher, legacy.clone(), 200)
        .await;
    assert_eq!(ack["content"], content);
    assert_eq!(
        c.client.call("PUT", &save, &c.teacher, legacy, 200).await,
        ack
    );
    let restored = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(restored["content"]["overall"], saved["content"]["overall"]);
    content["feedback"] = json!("My manual correction.");
    c.client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":ack["version"],"content":content}),
            200,
        )
        .await;
    let restored = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(restored["content"]["feedback"], "My manual correction.");
    assert!(restored["content"]["overall"]["previous"].is_null());
    server.abort();
}

#[sqlx::test]
async fn overall_uses_only_the_saved_authorized_revision_and_never_writes_it(pool: PgPool) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) = mock_coach(calls.clone(), Coach::Success).await;
    let c = class_with_client(&pool, Client::with_transcriber(&pool, Some(provider))).await;
    let (path, save, _) = c.make_with_provider(true, "request", "Groq").await;
    let overall = format!("{path}/overall");
    let consent = format!("{path}/consent");
    let request = json!({"version":1});
    c.client
        .call("POST", &overall, &c.teacher, request.clone(), 409)
        .await;
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":0,"allow":true,"feedback":true,"speech_provider":"Groq"}),
            200,
        )
        .await;
    wait_for(&c, &path, "ready").await;
    c.client
        .call("POST", &overall, &c.student, request.clone(), 403)
        .await;
    let mut draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    draft["content"]["criteria"][1] = json!("Use the word linen.");
    draft["content"]["feedback"] = json!("Private original.");
    let saved = c
        .client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":draft["version"],"content":draft["content"]}),
            200,
        )
        .await;
    c.client
        .call("POST", &overall, &c.teacher, request, 409)
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let response = c
        .client
        .call(
            "POST",
            &overall,
            &c.teacher,
            json!({"version":saved["version"]}),
            200,
        )
        .await;
    assert_eq!(response, "Describe a shirt using the word linen.");
    assert_eq!(
        saved,
        c.client
            .call("GET", &save, &c.teacher, Value::Null, 200)
            .await
    );
    let mut version = saved["version"].clone();
    for (comment, status) in [(" ", 422), ("Reject score.", 502)] {
        draft["content"]["criteria"][1] = json!(comment);
        let updated = c
            .client
            .call(
                "PUT",
                &save,
                &c.teacher,
                json!({"version":version,"content":draft["content"]}),
                200,
            )
            .await;
        version = updated["version"].clone();
        c.client
            .call(
                "POST",
                &overall,
                &c.teacher,
                json!({"version":version}),
                status,
            )
            .await;
        assert_eq!(
            updated,
            c.client
                .call("GET", &save, &c.teacher, Value::Null, 200)
                .await
        );
    }
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":1,"allow":false,"feedback":true,"speech_provider":"Groq"}),
            200,
        )
        .await;
    c.client
        .call(
            "POST",
            &overall,
            &c.teacher,
            json!({"version":version}),
            409,
        )
        .await;
    let (manual, _, _) = c.make_with_provider(false, "manual", "Groq").await;
    c.client
        .call(
            "POST",
            &format!("{manual}/overall"),
            &c.teacher,
            json!({"version":0}),
            409,
        )
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    server.abort();
}

#[sqlx::test]
async fn pronunciation_release_keeps_only_reviewed_comments(pool: PgPool) {
    use ielts_feedback::refinement::Refinement;
    let (provider, server) = mock_coach(Arc::new(AtomicUsize::new(0)), Coach::Success).await;
    let gate = Arc::new(tokio::sync::Notify::new());
    let client = Client::with_pronunciation(
        &pool,
        Some(provider),
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(60, gate.clone())),
    );
    let c = class_with_client(&pool, client).await;
    let (path, save, _) = c.make_with_provider(false, "private", "Groq").await;
    wait_for(&c, &path, "ready").await;
    let draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    let mut content = draft["content"].clone();
    let mut tracking: Refinement = serde_json::from_value(content["refinement"].clone()).unwrap();
    let mut comment = content["criteria"][3].as_str().unwrap().to_owned();
    gate.notify_one();
    let check = json!({"start_ms":1000,"end_ms":2000,"attempts":0});
    let result = c
        .client
        .call(
            "POST",
            &format!("{path}/pronunciation"),
            &c.teacher,
            check,
            200,
        )
        .await;
    assert_eq!(result["evidence"]["cues"][0]["whisper_word"], "little");
    let (stored, sounds): (Value, Value) =
        sqlx::query_as("SELECT evidence, sound_details FROM pronunciation_results")
            .fetch_one(&pool)
            .await
            .unwrap();
    // The pre-8c API rejects *any* unknown field in the cached cue.
    assert_eq!(
        stored["cues"][0],
        json!({
            "word":"comfortable", "start_ms":1100, "end_ms":1400,
            "accuracy":64.0, "flagged":true, "sound":{"symbol":"k","accuracy":60.0}
        })
    );
    assert_eq!(sounds[0][1]["top"], json!(["ə", "ʌ"]));
    assert_eq!(sounds[0], result["evidence"]["cues"][0]["sounds"]);
    let saved_check = c
        .client
        .call(
            "POST",
            &format!("{path}/pronunciation"),
            &c.teacher,
            json!({"start_ms":1000,"end_ms":2000,"attempts":1}),
            200,
        )
        .await;
    assert_eq!(saved_check["evidence"], result["evidence"]);
    gate.notify_one();
    let job = c.client.call("POST",&format!("{path}/pronunciation"),&c.teacher,
        json!({"start_ms":24900,"end_ms":25900,"attempts":1,"background":true,"defer_feedback":true}),202).await;
    let poll = await_pronunciation(&c, &format!("{path}/pronunciation?job={}", job["job"])).await;
    assert_eq!(
        poll["result"]["evidence"]["cues"][0]["whisper_word"],
        "some"
    );
    assert_eq!(poll["result"]["evidence"]["cues"][0]["sounds"], sounds[0]);
    assert!(tracking.apply(3, &mut comment, result["suggestion"].as_str().unwrap()));
    content["criteria"][3] = json!(comment);
    content["refinement"] = json!(tracking);
    let mut overall: ielts_feedback::refinement::Overall =
        serde_json::from_value(content["overall"].clone()).unwrap();
    let criteria = serde_json::from_value(content["criteria"].clone()).unwrap();
    let mut original = "Private overall comment.".to_owned();
    overall.accept(
        &criteria,
        &mut original,
        "Accepted overall comment.".to_owned(),
    );
    content["feedback"] = json!(original);
    content["overall"] = json!(overall);
    let body = json!({"version":draft["version"],"content":content});
    let saved = c.client.call("PUT", &save, &c.teacher, body, 200).await;
    assert!(
        saved["content"]["refinement"]
            .to_string()
            .contains("listening check")
    );
    let mut release = json!({"version":saved["version"],"approved":false,"share_transcript":false});
    c.client
        .call("POST", &path, &c.teacher, release.clone(), 422)
        .await;
    release["reviewed_ai"] = json!(true);
    c.client.call("POST", &path, &c.teacher, release, 200).await;
    let report = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert!(report.get("whisper_words").is_none());
    assert!(!report.to_string().contains("\"sounds\""));
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT whisper_words IS NULL FROM speaking_reviews")
            .fetch_one(&pool)
            .await
            .unwrap()
    );
    assert_eq!(report["released"]["criteria"][3], comment);
    assert_eq!(report["released"]["feedback"], "Accepted overall comment.");
    assert!(report["released"].get("overall").is_none());
    assert!(report["released"].get("transcripts").is_none());
    assert!(report["released"].get("style").is_none());
    assert!(!report.to_string().contains("Private overall comment."));
    c.client
        .call(
            "POST",
            &format!("{path}/overall"),
            &c.teacher,
            json!({"version":saved["version"]}),
            409,
        )
        .await;
    for private in [
        "refinement",
        "listening check",
        "Practise pausing",
        "fluency_suggestion",
    ] {
        assert!(!report.to_string().contains(private));
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM pronunciation_results")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    server.abort();
}

#[sqlx::test]
async fn pronunciation_release_discards_late_result(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 180).await;
    let (review, save, _) = c.audio_review(false).await;
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    let path = format!("{review}/pronunciation");
    let check = json!({"attempts":0,"start_ms":0,"end_ms":72000});
    let inflight = c.client.call("POST", &path, &c.teacher, check.clone(), 409);
    let release = async {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
                .fetch_one(&pool)
                .await
                .unwrap()
                == 0
            {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        c.client
            .call("POST", &path, &c.teacher, check.clone(), 409)
            .await;
        c.client
            .call(
                "POST",
                &review,
                &c.teacher,
                json!({"version":1,"share_transcript":false,"approved":true}),
                200,
            )
            .await;
        gate.notify_one();
    };
    tokio::join!(inflight, release);
    assert_eq!(
        sqlx::query_scalar::<_, i32>(
            "SELECT used_seconds FROM pronunciation_budget WHERE busy_until IS NULL"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        72
    );
}

// Opt-in because this exercises an actual Trunk build in a local Chrome installation.
#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn pronunciation_browser(pool: PgPool) {
    run_classroom(pool, "manual").await;
}

#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn pronunciation_browser_refines_untouched_draft(pool: PgPool) {
    run_classroom(pool, "auto").await;
}

#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn pronunciation_browser_protects_pending_edits(pool: PgPool) {
    run_classroom(pool, "edit").await;
}

#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn pronunciation_browser_keeps_partial_feedback(pool: PgPool) {
    run_classroom(pool, "partial").await;
}

#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn teacher_tools_browser(pool: PgPool) {
    run_classroom(pool, "tools").await;
}

#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn part_one_browser(pool: PgPool) {
    run_classroom(pool, "part-one").await;
}

async fn run_classroom(pool: PgPool, mode: &str) {
    // One 180-second clip fits. The next check must offer the local fallback.
    let scenario = if mode == "partial" {
        Coach::Partial
    } else {
        Coach::Success
    };
    let gate = Arc::new(tokio::sync::Notify::new());
    let (provider, coach) = mock_coach_with_gate(
        Arc::new(AtomicUsize::new(0)),
        scenario,
        (mode == "previews").then(|| CoachGate::Preview(gate.clone())),
    )
    .await;
    let client = Client::with_pronunciation(
        &pool,
        Some(provider),
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(180, gate.clone())),
    );
    let c = class_with_client(&pool, client).await;
    let mut app = c.client.0.clone();
    if matches!(mode, "tools" | "previews") {
        app = app.route(
            "/test/finish-processing",
            axum::routing::post(move || async move {
                gate.notify_one();
                StatusCode::OK
            }),
        );
    } else {
        gate.notify_one();
    }
    if mode == "notifications" {
        notification_pair(&c).await;
    } else if mode == "previews" {
        let (review, _, _) = c.make_with_provider(false, "private", "Groq").await;
        wait_for(&c, &review, "failed").await;
        let id = tool_recording_with_provider(&c, "1", "private", "Groq").await;
        wait_for(&c, &format!("{TOOLS}/{id}"), "ready").await;
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = app.layer(tower_http::cors::CorsLayer::permissive());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let status = tokio::process::Command::new("node")
        .arg("../tools/pronunciation/static/classroom-test.mjs")
        .env("TEST_API", format!("http://{address}"))
        .env("TEST_COURSE", c.course.to_string())
        .env("TEST_MODE", mode)
        .env("TEST_TEACHER", c.teacher)
        .env("TEST_STUDENT", c.student)
        .env("TEST_LEARNER", c.student_id.to_string())
        .status()
        .await
        .unwrap();
    server.abort();
    coach.abort();
    assert!(status.success());
}

const TOOLS: &str = "/api/tools/transcriber";

async fn tool_recording(c: &Class, part: &str, mode: &str) -> i64 {
    tool_recording_with_provider(c, part, mode, "OpenAI").await
}

async fn stage_tool_audio(c: &Class) -> i64 {
    let response = c
        .client
        .raw(
            "POST",
            "/api/tools/assignment-files?speaking=true",
            &c.teacher,
            Body::from(AUDIO),
            Some(("X-Material-Name", "name.wav")),
        )
        .await;
    assert_eq!(response.status(), 201);
    serde_json::from_slice(&to_bytes(response.into_body(), 100).await.unwrap()).unwrap()
}

async fn tool_recording_with_provider(c: &Class, part: &str, mode: &str, provider: &str) -> i64 {
    let id = stage_tool_audio(c).await;
    let data = json!({"file_id":id,"part":part,"ai_mode":mode,"title":"Fashion","speech_provider":provider,
        "questions":["Are you interested in fashion?","What clothes do you wear?"]});
    for (field, value) in [
        ("student_id", json!(c.student_id)),
        ("permission_requested", json!(true)),
        ("part", json!("mock")),
    ] {
        let mut invalid = data.clone();
        invalid[field] = value;
        c.client.call("POST", TOOLS, &c.teacher, invalid, 422).await;
    }
    let mut course = data.clone();
    course["student_id"] = json!(c.student_id);
    c.client
        .call("POST", &c.reviews(), &c.teacher, course, 409)
        .await;
    let submit = || c.client.call("POST", TOOLS, &c.teacher, data.clone(), 201);
    let (first, retry) = tokio::join!(submit(), submit());
    assert_eq!(first, id);
    assert_eq!(retry, id);
    id
}

#[sqlx::test]
async fn teacher_tools_keep_audio_drafts_and_scores_private(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "another@example.com").await;
    c.client
        .call("GET", TOOLS, &c.student, Value::Null, 403)
        .await;
    let id = tool_recording(&c, "1", "manual").await;
    let review = format!("{TOOLS}/{id}");
    let save = format!("/api/tools/drafts/transcriber/{id}");
    let audio = format!("/api/tools/assignment-files/{id}");
    let list = c
        .client
        .call("GET", TOOLS, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(list["items"][0]["id"], id);
    assert!(list["items"][0]["student"].is_null());
    for (path, viewer) in [
        (TOOLS.to_owned(), &other),
        (c.reviews(), &c.teacher),
        (c.reviews(), &c.student),
    ] {
        assert_eq!(
            c.client.call("GET", &path, viewer, Value::Null, 200).await["items"],
            json!([])
        );
    }
    for path in [&review, &save, &audio] {
        c.client
            .call("GET", path, &c.student, Value::Null, 403)
            .await;
        c.client.call("GET", path, &other, Value::Null, 404).await;
        c.client
            .call(
                "GET",
                &path.replace("/tools/", &format!("/courses/{}/", c.course)),
                &c.teacher,
                Value::Null,
                404,
            )
            .await;
    }
    assert_eq!(
        c.client
            .raw("GET", &audio, &c.teacher, Body::empty(), None)
            .await
            .status(),
        200
    );
    assert_eq!(
        c.client
            .raw("POST", &review, &c.teacher, Body::empty(), None)
            .await
            .status(),
        405
    );
    c.client.call("PUT", &save, &other, draft(), 404).await;
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    let saved = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(
        saved["content"]["marking"]["speaking"],
        json!([6.0, 6.5, 6.0, 5.5])
    );
    let legacy = format!("{review}?version=1&returned=false");
    c.client
        .call("DELETE", &legacy, &c.teacher, Value::Null, 409)
        .await;
    let delete = format!("{legacy}&folder_version=0");
    c.client
        .call("DELETE", &delete, &other, Value::Null, 404)
        .await;
    c.client
        .call("DELETE", &delete, &c.teacher, Value::Null, 200)
        .await;
    c.client
        .call("GET", &audio, &c.teacher, Value::Null, 404)
        .await;
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM material_cleanup WHERE course_id IS NULL AND uploader_id IS NOT NULL").fetch_one(&pool).await.unwrap(),1);
}

#[sqlx::test]
async fn teacher_tools_create_an_editable_private_preview(pool: PgPool) {
    let (c, calls, server) = preview_fixture(&pool, None, false).await;
    let id = tool_recording(&c, "2", "private").await;
    wait_for(&c, &format!("{TOOLS}/{id}"), "ready").await;
    let save = format!("/api/tools/drafts/transcriber/{id}");
    let saved = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(
        saved["content"]["answers"][1]["transcript"],
        "I wear jeans."
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    server.abort();
}

#[sqlx::test]
async fn teacher_tools_reopen_pronunciation_checks(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 180).await;
    let id = tool_recording(&c, "3", "manual").await;
    let path = format!("{TOOLS}/{id}/pronunciation");
    let run = json!({"start_ms":1200,"end_ms":181200,"attempts":0});
    gate.notify_one();
    c.client.call("POST", &path, &c.teacher, run, 200).await;
    let detail = c
        .client
        .call(
            "GET",
            &format!("{TOOLS}/{id}"),
            &c.teacher,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(detail["pronunciation"]["saved"], json!([[1200, 181200]]));
}

async fn await_pronunciation(c: &Class, url: &str) -> Value {
    tokio::time::timeout(std::time::Duration::from_secs(8), async {
        loop {
            let poll = c
                .client
                .call("GET", url, &c.teacher, Value::Null, 200)
                .await;
            if poll["state"] != "working" {
                return poll;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap()
}

#[sqlx::test]
async fn pronunciation_background_survives_departure_and_charges_once(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 148).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let id = tool_recording(&c, "1", "manual").await;
    let review = format!("{TOOLS}/{id}");
    let path = format!("{review}/pronunciation");
    let run = json!({"start_ms":0,"end_ms":147989,"attempts":0,"background":true});
    let ack = c
        .client
        .call("POST", &path, &c.teacher, run.clone(), 202)
        .await;
    let url = format!("{path}?job={}", ack["job"]);
    let pending = c
        .client
        .call("GET", &url, &c.teacher, Value::Null, 200)
        .await;
    let inbox = c
        .client
        .call("GET", NOTICES, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(inbox["checking"], true);
    assert_eq!(inbox["unread"], 0);
    assert_eq!(
        c.client
            .call("POST", ANNOUNCE, &c.teacher, json!([ack["job"]]), 200)
            .await,
        json!([])
    );
    assert_eq!(pending["state"], "working");
    assert!(pending["result"].is_null());
    c.client.call("GET", &url, &other, Value::Null, 409).await;
    c.client
        .call("GET", &url, &c.student, Value::Null, 403)
        .await;
    c.client
        .call("POST", &path, &c.teacher, run.clone(), 409)
        .await;
    let detail = c
        .client
        .call("GET", &review, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(detail["pronunciation"]["job"]["id"], ack["job"]);
    assert_eq!(detail["pronunciation"]["job"]["end_ms"], 147989);
    // No browser or status polling is required to complete the job.
    gate.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while sqlx::query_scalar::<_, bool>("SELECT finished_at IS NULL FROM pronunciation_jobs")
            .fetch_one(&pool)
            .await
            .unwrap()
        {
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
    let history = c
        .client
        .call("GET", TOOLS, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(history["items"][0]["pronunciation_state"], "ready");
    for _ in 0..2 {
        let result = await_pronunciation(&c, &url).await;
        assert_eq!(result["state"], "ready");
        assert_eq!(result["result"]["evidence"]["accuracy"], 82.5);
    }
    let mut again = run;
    again["attempts"] = json!(1);
    let cached = c
        .client
        .call("POST", &path, &c.teacher, again.clone(), 200)
        .await;
    assert_eq!(cached["cached"], true);
    again["end_ms"] = json!(1000);
    let next = c.client.call("POST", &path, &c.teacher, again, 202).await;
    assert_ne!(next["job"], ack["job"]);
    c.client
        .call("GET", &url, &c.teacher, Value::Null, 409)
        .await;
    let failed = await_pronunciation(&c, &format!("{path}?job={}", next["job"])).await;
    assert_eq!(failed["state"], "failed");
    assert_eq!(failed["error_status"], 429);
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap(),
        148
    );
}

#[sqlx::test]
async fn pronunciation_background_release_removes_job_and_rejects_late_result(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 180).await;
    let (review, save, _) = c.audio_review(false).await;
    let path = format!("{review}/pronunciation");
    let ack = c
        .client
        .call(
            "POST",
            &path,
            &c.teacher,
            json!({"start_ms":0,"end_ms":1000,"attempts":0,"background":true}),
            202,
        )
        .await;
    let url = format!("{path}?job={}", ack["job"]);
    c.client
        .call("GET", &url, &c.student, Value::Null, 403)
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap()
            == 0
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    c.client
        .call(
            "POST",
            &review,
            &c.teacher,
            json!({"version":1,"share_transcript":false,"approved":true}),
            200,
        )
        .await;
    let student = c
        .client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    assert!(student["pronunciation"]["job"].is_null());
    gate.notify_one();
    c.client
        .call("GET", &url, &c.teacher, Value::Null, 409)
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while sqlx::query_scalar::<_, bool>(
            "SELECT busy_until IS NOT NULL FROM pronunciation_budget",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(sqlx::query_scalar::<_,bool>("SELECT NOT EXISTS(SELECT FROM pronunciation_jobs) AND NOT EXISTS(SELECT FROM pronunciation_results)").fetch_one(&pool).await.unwrap());
}

#[sqlx::test]
async fn pronunciation_background_interruption_never_replays_audio(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 180).await;
    let id = tool_recording(&c, "1", "manual").await;
    let path = format!("{TOOLS}/{id}/pronunciation");
    let abandoned: i64 = sqlx::query_scalar(
        "INSERT INTO pronunciation_jobs (file_id,enrollment,start_ms,end_ms,started_at)
         VALUES ($1,0,0,1000,now()-interval '8 minutes') RETURNING id",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let stale = await_pronunciation(&c, &format!("{path}?job={abandoned}")).await;
    assert_eq!(stale["state"], "failed");
    assert!(stale["error_status"].is_null());
    assert!(stale["result"].is_null());

    // Only the teacher's explicit retry should dispatch the clip.
    gate.notify_one();
    let ack = c
        .client
        .call(
            "POST",
            &path,
            &c.teacher,
            json!({"start_ms":0,"end_ms":1000,"attempts":0,"background":true}),
            202,
        )
        .await;
    let url = format!("{path}?job={}", ack["job"]);
    assert_eq!(await_pronunciation(&c, &url).await["state"], "ready");
    // Simulate process loss after the Azure transaction but before coaching finishes.
    sqlx::query(
        "UPDATE pronunciation_jobs SET started_at=now()-interval '8 minutes', finished_at=NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    let recovered = await_pronunciation(&c, &url).await;
    assert_eq!(recovered["state"], "ready");
    assert_eq!(recovered["result"]["evidence"]["accuracy"], 82.5);
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
}

const NOTICES: &str = "/api/inbox";
const ANNOUNCE: &str = "/api/inbox/announcements";

async fn notification_pair(c: &Class) -> (String, i64, i64) {
    let (review, save, _) = c.audio_review(false).await;
    c.client.call("PUT", &save, &c.teacher, draft(), 200).await;
    let private = tool_recording(c, "2", "manual").await;
    let mut ids = Vec::new();
    for (url, expected) in [
        (&review, "ready"),
        (&format!("{TOOLS}/{private}"), "failed"),
    ] {
        let path = format!("{url}/pronunciation");
        let body = json!({"start_ms":0,"end_ms":180000,"attempts":0,
            "background":true,"defer_feedback":true});
        let ack = c.client.call("POST", &path, &c.teacher, body, 202).await;
        let job = ack["job"].as_i64().unwrap();
        let data = await_pronunciation(c, &format!("{path}?job={job}")).await;
        assert_eq!(data["state"], expected);
        ids.push(job);
    }
    (review, ids[0], ids[1])
}

#[sqlx::test]
async fn pronunciation_notifications_are_private_scoped_and_claimed_once(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 180).await;
    gate.notify_one();
    let (review, ready, failed) = notification_pair(&c).await;
    let other = teacher(&c.client, &c.admin, "another@example.com").await;
    let inbox = |token| c.client.call("GET", NOTICES, token, Value::Null, 200);
    let data = inbox(&c.teacher).await;
    assert_eq!(data["pronunciation"], true);
    assert_eq!(data["checking"], false);
    assert_eq!(data["unread"], 2);
    let alerts = data["alerts"].as_array().unwrap();
    assert!(
        alerts
            .iter()
            .all(|a| a["announce"] == true && a["unread"] == true)
    );
    assert!(
        alerts
            .iter()
            .any(|a| a["job_id"] == ready && a["course_id"] == c.course && a["failed"] == false)
    );
    assert!(
        alerts
            .iter()
            .any(|a| a["job_id"] == failed && a["course_id"].is_null() && a["failed"] == true)
    );
    assert!(!data.to_string().contains("82.5"));
    for token in [&other, &c.student] {
        assert_eq!(inbox(token).await["unread"], 0);
    }
    let jobs = json!([ready, failed]);
    c.client
        .call("POST", ANNOUNCE, &c.student, jobs.clone(), 403)
        .await;
    assert_eq!(
        c.client
            .call("POST", ANNOUNCE, &other, jobs.clone(), 200)
            .await,
        json!([])
    );
    let claim = || {
        c.client
            .call("POST", ANNOUNCE, &c.teacher, jobs.clone(), 200)
    };
    let (left, right) = tokio::join!(claim(), claim());
    let mut claimed: Vec<_> = left
        .as_array()
        .unwrap()
        .iter()
        .chain(right.as_array().unwrap())
        .map(|v| v.as_i64().unwrap())
        .collect();
    claimed.sort();
    assert_eq!(claimed, vec![ready, failed]);
    assert_eq!(inbox(&c.teacher).await["unread"], 2);
    c.client
        .call(
            "PATCH",
            NOTICES,
            &c.teacher,
            json!({"action":"read","items":[format!("pronunciation-{ready}")]}),
            200,
        )
        .await;
    assert_eq!(inbox(&c.teacher).await["unread"], 1);

    let prefs = |enabled| json!({"action":"preferences","messages":true,"activity":false,"pronunciation":enabled});
    c.client
        .call("PATCH", NOTICES, &c.student, prefs(false), 403)
        .await;
    c.client
        .call("PATCH", NOTICES, &c.teacher, prefs(false), 200)
        .await;
    c.client
        .call(
            "PATCH",
            NOTICES,
            &c.teacher,
            json!({"action":"preferences","messages":true,"activity":true}),
            200,
        )
        .await;
    assert_eq!(inbox(&c.teacher).await["alerts"], json!([]));
    c.client
        .call("PATCH", NOTICES, &c.teacher, prefs(true), 200)
        .await;
    assert_eq!(inbox(&c.teacher).await["unread"], 1);
    assert_eq!(claim().await, json!([]));
    c.client
        .call(
            "POST",
            &review,
            &c.teacher,
            json!({"version":1,"share_transcript":false,"approved":true}),
            200,
        )
        .await;
    let left = inbox(&c.teacher).await;
    assert_eq!(left["alerts"].as_array().unwrap().len(), 1);
    let id = &left["alerts"][0]["review_id"];
    c.client
        .call(
            "DELETE",
            &format!("{TOOLS}/{id}?version=0&returned=false&folder_version=0"),
            &c.teacher,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(inbox(&c.teacher).await["alerts"], json!([]));
}

#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn pronunciation_notifications_browser(pool: PgPool) {
    run_classroom(pool, "notifications").await;
}

#[sqlx::test]
async fn pronunciation_notifications_expire_and_follow_enrollment(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 180).await;
    gate.notify_one();
    let (_, ready, failed) = notification_pair(&c).await;
    let inbox = || c.client.call("GET", NOTICES, &c.teacher, Value::Null, 200);
    sqlx::query("UPDATE enrollments SET version=version+1 WHERE course_id=$1 AND student_id=$2")
        .bind(c.course)
        .bind(c.student_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE pronunciation_jobs SET finished_at=now()-interval '11 minutes' WHERE id=$1",
    )
    .bind(failed)
    .execute(&pool)
    .await
    .unwrap();
    let data = inbox().await;
    assert_eq!(data["unread"], 1);
    assert_eq!(data["alerts"][0]["job_id"], failed);
    assert_eq!(data["alerts"][0]["announce"], false);
    assert_eq!(
        c.client
            .call("POST", ANNOUNCE, &c.teacher, json!([ready, failed]), 200)
            .await,
        json!([])
    );
    sqlx::query("UPDATE pronunciation_jobs SET finished_at=now()-interval '31 days'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(inbox().await["alerts"], json!([]));
}

#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn private_preview_notifications_browser(pool: PgPool) {
    run_classroom(pool, "previews").await;
}

#[sqlx::test]
async fn private_preview_notifications_follow_retry_and_visibility(pool: PgPool) {
    let (c, calls, server) = preview_fixture(&pool, None, true).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let id = tool_recording(&c, "1", "private").await;
    let review = format!("{TOOLS}/{id}");
    let failed = wait_for(&c, &review, "failed").await;
    let inbox = |token| c.client.call("GET", NOTICES, token, Value::Null, 200);
    let first = inbox(&c.teacher).await;
    assert_eq!(first["private_previews"], true);
    assert_eq!(first["unread"], 1);
    let alert = &first["alerts"][0];
    assert!(alert["course_id"].is_null() && alert["job_id"].is_null());
    assert_eq!(alert["preview_generation"], 0);
    assert_eq!(alert["failed"], true);
    assert_eq!(failed["preview_item"], alert["item"]);
    let items = json!([alert["item"]]);
    for user in [&other, &c.student] {
        assert_eq!(inbox(user).await["alerts"], json!([]));
    }
    assert_eq!(
        c.client
            .call("POST", ANNOUNCE, &other, items.clone(), 200)
            .await,
        json!([])
    );
    let claim = || {
        c.client
            .call("POST", ANNOUNCE, &c.teacher, items.clone(), 200)
    };
    let (a, b) = tokio::join!(claim(), claim());
    assert!((a == items && b == json!([])) || (a == json!([]) && b == items));
    c.client
        .call(
            "PATCH",
            NOTICES,
            &c.teacher,
            json!({"action":"read","items":items}),
            200,
        )
        .await;
    assert_eq!(inbox(&c.teacher).await["unread"], 0);
    c.client
        .call(
            "POST",
            &format!("{review}/preview"),
            &c.teacher,
            json!({"generation":0,"retry":true}),
            200,
        )
        .await;
    let ready = wait_for(&c, &review, "ready").await;
    assert_ne!(ready["preview_item"], failed["preview_item"]);
    assert_eq!(claim().await, json!([]));
    let second = inbox(&c.teacher).await;
    assert_eq!(second["unread"], 1);
    assert_eq!(second["alerts"].as_array().unwrap().len(), 1);
    assert_eq!(second["alerts"][0]["preview_generation"], 1);
    assert_eq!(second["alerts"][0]["announce"], true);
    assert_eq!(second["alerts"][0]["failed"], false);
    assert!(!second.to_string().contains("jeans"));
    let prefs =
        json!({"action":"preferences","messages":true,"activity":true,"private_previews":false});
    c.client
        .call("PATCH", NOTICES, &c.student, prefs.clone(), 403)
        .await;
    c.client
        .call("PATCH", NOTICES, &c.teacher, prefs, 200)
        .await;
    c.client
        .call(
            "PATCH",
            NOTICES,
            &c.teacher,
            json!({"action":"preferences","messages":true,"activity":true,"pronunciation":true}),
            200,
        )
        .await;
    let muted = inbox(&c.teacher).await;
    assert_eq!(muted["alerts"], json!([]));
    assert_eq!(muted["pronunciation"], true);
    assert_eq!(muted["private_previews"], false);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    server.abort();
}

#[sqlx::test]
async fn private_preview_notifications_ignore_cancellation_and_stale_enrollments(pool: PgPool) {
    let gate = Arc::new(tokio::sync::Notify::new());
    let (c, calls, server) = preview_fixture(&pool, Some(gate.clone()), false).await;
    let (review, _, _) = c.make_review(false, "private").await;
    // Wait until the first worker is parked at the provider before cancelling.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while calls.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let inbox = || c.client.call("GET", NOTICES, &c.teacher, Value::Null, 200);
    let running = inbox().await;
    assert_eq!(running["checking"], true);
    assert_eq!(running["alerts"], json!([]));
    sqlx::query("UPDATE speaking_reviews SET draft_started_at=now()-interval '5 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let expired = inbox().await;
    assert_eq!(expired["alerts"][0]["failed"], true);
    c.client
        .call(
            "POST",
            &format!("{review}/preview"),
            &c.teacher,
            json!({"generation":0,"retry":false}),
            200,
        )
        .await;
    gate.notify_one();
    assert_eq!(inbox().await["alerts"], json!([]));
    let (second, _, _) = c.make_review(false, "private").await;
    gate.notify_one();
    wait_for(&c, &second, "ready").await;
    assert_eq!(inbox().await["unread"], 1);
    sqlx::query("UPDATE enrollments SET version=version+1 WHERE course_id=$1 AND student_id=$2")
        .bind(c.course)
        .bind(c.student_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(inbox().await["alerts"], json!([]));
    server.abort();
}

#[sqlx::test]
async fn corrected_transcripts_use_only_saved_evidence_in_the_saved_style(pool: PgPool) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) =
        mock_coach_with_gate(calls.clone(), Coach::Success, Some(CoachGate::Simple)).await;
    let c = class_with_client(&pool, Client::with_transcriber(&pool, Some(provider))).await;
    let (path, save, _) = c.make_with_style(false, "private", "Groq", true).await;
    wait_for(&c, &path, "ready").await;
    let endpoint = format!("{path}/overall");
    let load = || c.client.call("GET", &save, &c.teacher, Value::Null, 200);
    let initial = load().await;
    let mut content = initial["content"].clone();
    assert_eq!(content["transcripts"]["rows"][0]["original"], "A little.");
    content["answers"][0]["transcript"] = json!("Yes, I like fashion.");
    content["answers"][1]["transcript"] = json!("I wear jeans every day.");
    content["answers"][0]["note"] = json!("Private correction.");
    let mut invalid = content.clone();
    invalid["transcripts"]["rows"][0]["original"] = json!("Tampered");
    c.client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":1,"content":invalid}),
            422,
        )
        .await;
    // An older UI can still save without erasing the original.
    content.as_object_mut().unwrap().remove("transcripts");
    let old = c
        .client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":1,"content":content}),
            200,
        )
        .await;
    assert!(old["content"].get("transcripts").is_none());
    let saved = load().await;
    assert_eq!(
        saved["content"]["transcripts"],
        initial["content"]["transcripts"]
    );
    let one = json!({"version":2,"transcript_update":[{"answer":0}]});
    c.client
        .call("POST", &endpoint, &c.student, one.clone(), 403)
        .await;
    for body in [
        json!({"version":2,"transcript_update":[]}),
        json!({"version":2,"transcript_update":[{"answer":2}]}),
        json!({"version":2,"transcript_update":["grammar","grammar"]}),
        json!({"version":2,"transcript_update":["pronunciation"]}),
        json!({"version":2,"transcript_update":["grammar"],"rewrite_simple_english":false}),
    ] {
        c.client
            .call("POST", &endpoint, &c.teacher, body, 422)
            .await;
    }
    c.client
        .call(
            "POST",
            &endpoint,
            &c.teacher,
            json!({"version":1,"transcript_update":["grammar"]}),
            409,
        )
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let note = c.client.call("POST", &endpoint, &c.teacher, one, 200).await;
    assert_eq!(note, json!(["Explain what you like."]));
    let batch=c.client.call("POST",&endpoint,&c.teacher,json!({"version":2,"transcript_update":["coherence",{"answer":0},"vocabulary","grammar"]}),200).await;
    assert_eq!(
        batch,
        json!([
            "Link ideas with because.",
            "Explain what you like.",
            "Try a word for colour.",
            "Check your verbs."
        ])
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(saved, load().await);
    server.abort();
}

const FOLDERS: &str = "/api/tools/transcriber/folders";
const MOVE: &str = "/api/tools/transcriber/move";
fn removal(folder: &Value, delete_reviews: bool) -> String {
    format!(
        "{FOLDERS}/{}?stamp={}&delete_reviews={delete_reviews}",
        folder["id"],
        folder["stamp"].as_str().unwrap()
    )
}

#[sqlx::test]
async fn speaking_folder_upload_checks_owner_before_consuming_staged_audio(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let own = c
        .client
        .call("POST", FOLDERS, &c.teacher, json!({"name":"Own"}), 200)
        .await;
    let foreign = c
        .client
        .call("POST", FOLDERS, &other, json!({"name":"Other"}), 200)
        .await;
    let id = stage_tool_audio(&c).await;
    let submit = |folder: &Value, status: u16| {
        c.client.call("POST",TOOLS,&c.teacher,
        json!({"file_id":id,"title":"Test","part":"1","questions":["Test?"],"folder_id":folder}),status)
    };
    submit(&foreign["id"], 404).await;
    let (a, b) = tokio::join!(submit(&own["id"], 201), submit(&own["id"], 201));
    assert_eq!((a, b), (json!(id), json!(id)));
    submit(&Value::Null, 409).await;
    let index = c
        .client
        .call("GET", TOOLS, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(index["folders"][0]["total"], 1);
    assert_eq!(index["items"][0]["folder_id"], own["id"]);
}

#[sqlx::test]
async fn speaking_folders_are_owner_only_and_moves_are_atomic(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let teacher = &c.teacher;
    let list = || c.client.call("GET", TOOLS, teacher, Value::Null, 200);
    let name = json!({"name":"  Phuoc "});
    c.client
        .call("POST", FOLDERS, &c.student, name.clone(), 403)
        .await;
    let a = c
        .client
        .call("POST", FOLDERS, teacher, name.clone(), 200)
        .await;
    assert_eq!(a["name"], "Phuoc");
    assert_eq!(a["total"], 0);
    for invalid in [
        " ",
        "phuoc",
        "ALL reviews",
        "Ungrouped",
        "two\nlines",
        &"x".repeat(61),
    ] {
        c.client
            .call("POST", FOLDERS, teacher, json!({"name":invalid}), 422)
            .await;
    }
    let b = c
        .client
        .call("POST", FOLDERS, teacher, json!({"name":"Mai"}), 200)
        .await;
    let foreign = c.client.call("POST", FOLDERS, &other, name, 200).await;
    assert_eq!(
        c.client.call("GET", TOOLS, &other, Value::Null, 200).await["folders"],
        json!([foreign])
    );
    let url = format!("{FOLDERS}/{}", a["id"]);
    let rename = json!({"revision":0,"name":"Phuoc A"});
    c.client
        .call("PUT", &url, &other, rename.clone(), 404)
        .await;
    c.client
        .call("DELETE", &removal(&a, true), &other, Value::Null, 404)
        .await;
    c.client
        .call("PUT", &url, teacher, rename.clone(), 200)
        .await;
    c.client.call("PUT", &url, teacher, rename, 409).await;
    c.client
        .call("DELETE", &removal(&a, false), teacher, Value::Null, 409)
        .await;
    let first = tool_recording(&c, "1", "manual").await;
    let second = tool_recording(&c, "3", "manual").await;
    let before = list().await;
    assert!(before["items"][0]["folder_id"].is_null());
    let (course, _, _) = c.audio_review(false).await;
    let course_id = course.rsplit('/').next().unwrap().parse::<i64>().unwrap();
    let course_list = c
        .client
        .call("GET", &c.reviews(), teacher, Value::Null, 200)
        .await;
    assert!(course_list.get("folders").is_none());
    c.client
        .call(
            "POST",
            &c.reviews(),
            teacher,
            json!({"student_id":c.student_id,"file_id":course_id,
        "part":"1","title":"Test","questions":["Test?"],"folder_id":a["id"]}),
            422,
        )
        .await;
    let one = json!({"id":first,"version":0,"destination":a["id"]});
    c.client
        .call(
            "PUT",
            MOVE,
            &other,
            json!([{"id":first,"version":0,"destination":foreign["id"]}]),
            409,
        )
        .await;
    c.client
        .call("PUT", MOVE, teacher, json!([one, one]), 422)
        .await;
    for invalid in [
        json!({"id":second,"version":0,"destination":foreign["id"]}),
        json!({"id":second,"version":1,"destination":a["id"]}),
        json!({"id":course_id,"version":0,"destination":a["id"]}),
    ] {
        c.client
            .call("PUT", MOVE, teacher, json!([one, invalid]), 409)
            .await;
    }
    assert_eq!(list().await, before);
    c.client.call("PUT", MOVE, teacher, json!([one]), 200).await;
    let legacy = format!("{TOOLS}/{first}?version=0&returned=false");
    for url in [legacy.clone(), format!("{legacy}&folder_version=0")] {
        c.client
            .call("DELETE", &url, teacher, Value::Null, 409)
            .await;
    }
    let bulk = json!([{"id":first,"version":1,"destination":b["id"]},{"id":second,"version":0,"destination":b["id"]}]);
    c.client.call("PUT", MOVE, teacher, bulk, 200).await;
    let after = list().await;
    assert_eq!(after["folders"][0]["total"], 2);
    for (i, item) in after["items"].as_array().unwrap().iter().enumerate() {
        assert_eq!(item["version"], before["items"][i]["version"]);
        assert_eq!(item["saved_at"], before["items"][i]["saved_at"]);
        assert_eq!(item["folder_id"], b["id"]);
    }
    let undo = json!([{"id":first,"version":2,"destination":a["id"]},{"id":second,"version":1,"destination":0}]);
    c.client.call("PUT", MOVE, teacher, undo.clone(), 200).await;
    c.client.call("PUT", MOVE, teacher, undo, 409).await;
    let restored = list().await;
    assert_eq!(restored["items"][1]["folder_id"], a["id"]);
    assert!(restored["items"][0]["folder_id"].is_null());
    c.client
        .call(
            "DELETE",
            &removal(&restored["folders"][1], false),
            teacher,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(list().await["items"][1]["folder_version"], 4);
    c.client
        .call(
            "DELETE",
            &removal(&restored["folders"][0], true),
            teacher,
            Value::Null,
            200,
        )
        .await;
    let create_and_move = |version: i64, expected: u16| {
        c.client.call(
            "POST",
            FOLDERS,
            teacher,
            json!({"name":"New","reviews":[
                {"id":first,"version":4},{"id":second,"version":version}
            ]}),
            expected,
        )
    };
    create_and_move(1, 409).await;
    assert_eq!(list().await["folders"], json!([]));
    let created = create_and_move(2, 200).await;
    assert_eq!(created["total"], 2);
    assert_eq!(list().await["items"][0]["folder_id"], created["id"]);
}

#[sqlx::test]
async fn speaking_folder_deletion_rechecks_contents_jobs_and_recordings(pool: PgPool) {
    let c = class(&pool).await;
    let teacher = &c.teacher;
    let list = || c.client.call("GET", TOOLS, teacher, Value::Null, 200);
    let folder = c
        .client
        .call("POST", FOLDERS, teacher, json!({"name":"Phuoc"}), 200)
        .await;
    let first = tool_recording(&c, "1", "manual").await;
    let second = tool_recording(&c, "2", "manual").await;
    let spare = tool_recording(&c, "3", "manual").await;
    let place = |id: i64, version: i64, destination: &Value| json!({"id":id,"version":version,"destination":destination});
    c.client
        .call(
            "PUT",
            MOVE,
            teacher,
            json!([place(first, 0, &folder["id"])]),
            200,
        )
        .await;
    let stale = list().await;
    // The total is unchanged but the recording was replaced in a different tab.
    c.client
        .call(
            "PUT",
            MOVE,
            teacher,
            json!([place(first, 1, &json!(0)), place(second, 0, &folder["id"])]),
            200,
        )
        .await;
    c.client
        .call(
            "DELETE",
            &removal(&stale["folders"][0], true),
            teacher,
            Value::Null,
            409,
        )
        .await;
    c.client
        .call(
            "PUT",
            MOVE,
            teacher,
            json!([place(first, 2, &folder["id"])]),
            200,
        )
        .await;
    let stale = list().await;
    c.client
        .call(
            "PUT",
            &format!("/api/tools/drafts/transcriber/{first}"),
            teacher,
            draft(),
            200,
        )
        .await;
    c.client
        .call(
            "DELETE",
            &removal(&stale["folders"][0], true),
            teacher,
            Value::Null,
            409,
        )
        .await;
    sqlx::query(
        "INSERT INTO pronunciation_jobs (file_id,enrollment,start_ms,end_ms) VALUES ($1,0,0,10000)",
    )
    .bind(second)
    .execute(&pool)
    .await
    .unwrap();
    let busy = list().await;
    assert_eq!(busy["folders"][0]["busy"], true);
    c.client
        .call(
            "DELETE",
            &removal(&busy["folders"][0], true),
            teacher,
            Value::Null,
            409,
        )
        .await;
    sqlx::query(
        "UPDATE pronunciation_jobs SET finished_at=now(),error_status=502 WHERE file_id=$1",
    )
    .bind(second)
    .execute(&pool)
    .await
    .unwrap();
    let ready = list().await;
    assert_eq!(ready["folders"][0]["busy"], false);
    assert_eq!(ready["folders"][0]["total"], 2);
    c.client
        .call(
            "DELETE",
            &removal(&ready["folders"][0], true),
            teacher,
            Value::Null,
            200,
        )
        .await;
    let after = list().await;
    assert_eq!(after["items"].as_array().unwrap().len(), 1);
    assert_eq!(after["items"][0]["id"], spare);
    for id in [first, second] {
        c.client
            .call(
                "GET",
                &format!("/api/tools/assignment-files/{id}"),
                teacher,
                Value::Null,
                404,
            )
            .await;
    }
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM material_cleanup WHERE uploader_id IS NOT NULL AND course_id IS NULL").fetch_one(&pool).await.unwrap(),2);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM pronunciation_jobs")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test]
async fn speaking_folder_move_validates_but_does_not_version_unchanged_items(pool: PgPool) {
    let c = class(&pool).await;
    let teacher = &c.teacher;
    let list = || c.client.call("GET", TOOLS, teacher, Value::Null, 200);
    let first = tool_recording(&c, "1", "manual").await;
    let second = tool_recording(&c, "2", "manual").await;
    let folder = c
        .client
        .call(
            "POST",
            FOLDERS,
            teacher,
            json!({"name":"Phuoc","reviews":[{"id":first,"version":0}]}),
            200,
        )
        .await;
    // A stale no-op must still invalidate the whole request. A valid no-op
    // counts as accepted but leaves that review's placement version intact.
    let mixed = |version| {
        json!([
            {"id":first,"version":version,"destination":folder["id"]},
            {"id":second,"version":0,"destination":folder["id"]}
        ])
    };
    c.client.call("PUT", MOVE, teacher, mixed(0), 409).await;
    assert_eq!(c.client.call("PUT", MOVE, teacher, mixed(1), 200).await, 2);
    let joined = list().await;
    assert_eq!(joined["folders"][0]["total"], 2);
    assert_eq!(joined["items"][1]["folder_version"], 1);
    assert_eq!(joined["items"][0]["folder_version"], 1);
    // Undo only the changed item. A mixed move to Ungrouped works too.
    c.client
        .call(
            "PUT",
            MOVE,
            teacher,
            json!([{"id":second,"version":1,"destination":0}]),
            200,
        )
        .await;
    let ungroup = json!([
        {"id":second,"version":2,"destination":0},
        {"id":first,"version":1,"destination":0}
    ]);
    c.client.call("PUT", MOVE, teacher, ungroup, 200).await;
    let after = list().await;
    assert_eq!(after["folders"][0]["total"], 0);
    assert_eq!(after["items"][0]["folder_version"], 2);
    assert_eq!(after["items"][1]["folder_version"], 2);
}

#[sqlx::test]
async fn speaking_folder_blocks_deletion_during_synchronous_pronunciation(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 1).await;
    let id = tool_recording(&c, "1", "manual").await;
    let path = format!("{TOOLS}/{id}/pronunciation");
    let list = || c.client.call("GET", TOOLS, &c.teacher, Value::Null, 200);
    let before = c
        .client
        .call(
            "POST",
            FOLDERS,
            &c.teacher,
            json!({"name":"Phuoc","reviews":[{"id":id,"version":0}]}),
            200,
        )
        .await;
    let check = c.client.call(
        "POST",
        &path,
        &c.teacher,
        json!({"start_ms":0,"end_ms":1000,"attempts":0}),
        200,
    );
    let during = async {
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            while sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
                .fetch_one(&pool)
                .await
                .unwrap()
                == 0
            {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let current = list().await;
        let busy = &current["folders"][0];
        assert_eq!(busy["busy"], true);
        assert!(current["items"][0]["pronunciation_state"].is_null());
        for stamp in [&before, busy] {
            c.client
                .call(
                    "DELETE",
                    &removal(stamp, true),
                    &c.teacher,
                    Value::Null,
                    409,
                )
                .await;
        }
        gate.notify_one();
    };
    let (saved, ()) = tokio::join!(check, during);
    assert_eq!(saved["cached"], false);
    assert_eq!(list().await["folders"][0]["busy"], false);
    // A failed new check must release the lease without waiting for its expiry.
    c.client
        .call(
            "POST",
            &path,
            &c.teacher,
            json!({"start_ms":1000,"end_ms":2000,"attempts":1}),
            429,
        )
        .await;
    let done = list().await;
    assert_eq!(done["folders"][0]["busy"], false);
    c.client
        .call(
            "DELETE",
            &removal(&done["folders"][0], true),
            &c.teacher,
            Value::Null,
            200,
        )
        .await;
}

async fn part_one_fixture(
    pool: &PgPool,
    scenario: Coach,
    clip: Value,
) -> (Class, i64, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    part_one_with_gate(pool, scenario, clip, None).await
}

async fn part_one_with_gate(
    pool: &PgPool,
    scenario: Coach,
    clip: Value,
    coach_gate: Option<CoachGate>,
) -> (Class, i64, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let (provider, server) = mock_coach_with_gate(calls.clone(), scenario, coach_gate).await;
    let gate = Arc::new(tokio::sync::Notify::new());
    let client = Client::with_pronunciation(
        pool,
        Some(provider),
        crate::materials::Storage::new(Arc::new(object_store::memory::InMemory::new())),
        None,
        Some(crate::pronunciation::Provider::fake(180, gate.clone())),
    );
    let c = class_with_client(pool, client).await;
    let id = stage_tool_audio(&c).await;
    let data = json!({"file_id":id,"part":"1","ai_mode":"private","speech_provider":"Groq",
        "title":"Fashion","questions":["Are you interested in fashion?","What clothes do you wear?"],
        "part_one":{"duration_ms":if clip.is_null(){272000}else{180000},"clip":clip}});
    for (field, val) in [
        ("part", json!("2")),
        ("speech_provider", json!("OpenAI")),
        ("ai_mode", json!("manual")),
        ("part_one", json!({"duration_ms":181000,"clip":[0,180001]})),
        ("part_one", json!({"duration_ms":990,"clip":null})),
        ("part_one", json!({"duration_ms":1000,"clip":[0,2000]})),
    ] {
        let mut bad = data.clone();
        bad[field] = val;
        c.client.call("POST", TOOLS, &c.teacher, bad, 422).await;
    }
    let post = || c.client.call("POST", TOOLS, &c.teacher, data.clone(), 201);
    let (one, two) = tokio::join!(post(), post());
    assert_eq!(one, two);
    let mut different = data;
    different["part_one"] = json!({"duration_ms":180000,"clip":[0,1000]});
    c.client
        .call("POST", TOOLS, &c.teacher, different, 409)
        .await;
    gate.notify_one();
    (c, id, calls, server)
}

#[sqlx::test]
async fn part_one_automatic_preview_and_combined_corrections(pool: PgPool) {
    let (c, id, calls, server) = part_one_fixture(&pool, Coach::Success, json!([0, 180000])).await;
    let url = format!("{TOOLS}/{id}");
    let save = format!("/api/tools/drafts/transcriber/{id}");
    let ready = wait_for(&c, &url, "ready").await;
    assert_eq!(ready["auto_stage"], "complete", "{ready}");
    assert_eq!(ready["pronunciation"]["attempts"], 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let items: Vec<String> =
        sqlx::query_scalar("SELECT label FROM inbox_notifications WHERE review_id=$1")
            .bind(id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(items, ["Ready for review · Fashion"]);
    let mut d = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(
        d["content"]["criteria"][0],
        "Connect the two ideas. Practise pausing between phrases."
    );
    assert_eq!(
        d["content"]["criteria"][3],
        "Replay comfortable, then say it in a short sentence."
    );
    assert_eq!(
        d["content"]["feedback"],
        "Link your ideas and practise the last sound in jeans."
    );
    d["content"]["answers"][0]["transcript"] = json!("Yes, I like fashion.");
    d["content"]["criteria"][1] = json!("Use the word linen.");
    d["content"]["auto_words"] = json!({"clip":[0,180000],"revision":0,"excluded":[99]});
    let put = |d: &Value| json!({"version":d["version"],"content":d["content"]});
    c.client.call("PUT", &save, &c.teacher, put(&d), 422).await;
    d["content"]["auto_words"]["excluded"] = json!([0]);
    c.client.call("PUT", &save, &c.teacher, put(&d), 200).await;
    let d = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(d["content"]["auto_words"]["excluded"], json!([0]));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let update = format!("{url}/regenerate");
    let body = json!({"version":d["version"],"generation":0});
    c.client
        .call("POST", &update, &c.teacher, body.clone(), 200)
        .await;
    c.client.call("POST", &update, &c.teacher, body, 409).await;
    let ready = wait_for(&c, &url, "ready").await;
    assert_eq!(ready["auto_stage"], "protected", "{ready}");
    assert_eq!(ready["pronunciation"]["attempts"], 1);
    let d = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(d["content"]["answers"][0]["note"], "Explain what you like.");
    assert_eq!(
        d["content"]["criteria"][0],
        "Link ideas with because. Practise pausing between phrases."
    );
    assert_eq!(d["content"]["criteria"][1], "Use the word linen.");
    assert_eq!(
        d["content"]["criteria"][3],
        "Practise saying a short sentence clearly."
    );
    assert_eq!(
        d["content"]["feedback"],
        "Describe a shirt using the word linen."
    );
    assert_eq!(calls.load(Ordering::SeqCst), 5);
    let cached = c
        .client
        .call(
            "POST",
            &format!("{url}/pronunciation"),
            &c.teacher,
            json!({"start_ms":0,"end_ms":180000,"attempts":1,"cached_only":true}),
            200,
        )
        .await;
    assert_eq!(cached["excluded"], json!([0]));
    assert_eq!(cached["cached"], true);
    server.abort();
}

#[sqlx::test]
async fn part_one_deferred_clip_partial_retry_and_quota(pool: PgPool) {
    let (c, id, calls, server) = part_one_fixture(&pool, Coach::Partial, Value::Null).await;
    let url = format!("{TOOLS}/{id}");
    let update = format!("{url}/regenerate");
    let d = wait_for(&c, &url, "ready").await;
    assert_eq!(d["auto_stage"], "select");
    assert_eq!(d["pronunciation"]["attempts"], 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    c.client
        .call(
            "POST",
            &update,
            &c.teacher,
            json!({"version":1,"generation":0,"clip":[12000,192001]}),
            422,
        )
        .await;
    c.client
        .call(
            "POST",
            &update,
            &c.teacher,
            json!({"version":1,"generation":0,"clip":[12000,192000]}),
            200,
        )
        .await;
    let d = wait_for(&c, &url, "ready").await;
    assert_eq!(d["auto_stage"], "coaching", "{d}");
    assert_eq!(d["pronunciation"]["attempts"], 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    c.client
        .call(
            "POST",
            &update,
            &c.teacher,
            json!({"version":d["version"],"generation":1}),
            200,
        )
        .await;
    let d = wait_for(&c, &url, "ready").await;
    assert_eq!(d["auto_stage"], "complete", "{d}");
    assert_eq!(d["pronunciation"]["attempts"], 1);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT used_seconds FROM pronunciation_budget")
            .fetch_one(&pool)
            .await
            .unwrap(),
        180
    );
    // A different clip would exceed the allowance. The previous result
    // remains usable even when the budget cannot cover another second.
    let select = |draft: &Value, clip: [i32; 2]| {
        c.client.call(
            "POST",
            &update,
            &c.teacher,
            json!({"version":draft["version"], "generation":draft["generation"], "clip":clip}),
            200,
        )
    };
    select(&d, [0, 1000]).await;
    let partial = wait_for(&c, &url, "ready").await;
    assert_eq!(partial["auto_stage"], "azure");
    assert_eq!(partial["auto_error"], 429);
    assert_eq!(partial["pronunciation"]["attempts"], 1);
    select(&partial, [12000, 192000]).await;
    let restored = wait_for(&c, &url, "ready").await;
    assert_eq!(restored["auto_stage"], "complete", "{restored}");
    assert_eq!(restored["pronunciation"]["attempts"], 1);
    server.abort();
}

#[sqlx::test]
async fn part_one_retries_only_the_overall_after_invalid_suggestion(pool: PgPool) {
    let (c, id, calls, server) = part_one_fixture(&pool, Coach::Success, json!([0, 180000])).await;
    let url = format!("{TOOLS}/{id}");
    let update = format!("{url}/regenerate");
    let save = format!("/api/tools/drafts/transcriber/{id}");
    let other = teacher(&c.client, &c.admin, "another@example.com").await;
    let mut ready = wait_for(&c, &url, "ready").await;
    for (actor, status) in [(&other, 404), (&c.student, 403)] {
        c.client
            .call(
                "POST",
                &update,
                actor,
                json!({"version":ready["version"],"generation":0}),
                status,
            )
            .await;
    }
    for (comment, stage) in [
        ("Reject score.", "overall"),
        ("Use the word linen.", "protected"),
    ] {
        let mut d = c
            .client
            .call("GET", &save, &c.teacher, Value::Null, 200)
            .await;
        d["content"]["criteria"][1] = json!(comment);
        let saved = c
            .client
            .call(
                "PUT",
                &save,
                &c.teacher,
                json!({"version":d["version"],"content":d["content"]}),
                200,
            )
            .await;
        c.client
            .call(
                "POST",
                &update,
                &c.teacher,
                json!({"version":saved["version"],"generation":ready["generation"]}),
                200,
            )
            .await;
        ready = wait_for(&c, &url, "ready").await;
        assert_eq!(ready["auto_stage"], stage, "{ready}");
        assert_eq!(ready["pronunciation"]["attempts"], 1);
        if stage == "overall" {
            assert_eq!(ready["auto_error"], 502);
        }
    }
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    server.abort();
}

#[sqlx::test]
async fn part_one_renews_before_dispatch_and_rejects_overlapping_retries(pool: PgPool) {
    // Simulate arriving at the final stage with little time left on the lease.
    sqlx::raw_sql(
        "CREATE FUNCTION short_lease() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN NEW.auto_until=clock_timestamp()+interval '30 seconds'; RETURN NEW; END; $$;
         CREATE TRIGGER shorten BEFORE UPDATE OF auto_stage ON speaking_reviews
         FOR EACH ROW WHEN (NEW.auto_stage='overall') EXECUTE FUNCTION short_lease();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let (c, id, calls, server) = part_one_with_gate(
        &pool,
        Coach::Success,
        json!([0, 180000]),
        Some(CoachGate::Overall(barrier.clone())),
    )
    .await;
    tokio::time::timeout(std::time::Duration::from_secs(10), barrier.wait())
        .await
        .unwrap();
    let (version, generation, renewed): (i64, i64, bool) = sqlx::query_as(
        "SELECT version,draft_generation,auto_until>clock_timestamp()+interval '9 minutes'
         FROM speaking_reviews WHERE file_id=$1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(renewed);
    let url = format!("{TOOLS}/{id}");
    c.client
        .call(
            "POST",
            &format!("{url}/regenerate"),
            &c.teacher,
            json!({"version":version,"generation":generation}),
            409,
        )
        .await;
    c.client
        .call(
            "POST",
            &format!("{url}/overall"),
            &c.teacher,
            json!({"version":version}),
            409,
        )
        .await;
    barrier.wait().await;
    assert_eq!(wait_for(&c, &url, "ready").await["auto_stage"], "complete");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    server.abort();

    // Even with the review lock, a stale worker cannot renew a replacement's
    // lease, switch stages, or resurrect an expired claim.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE speaking_reviews SET auto_stage='coaching',
                 auto_until=clock_timestamp()+interval '1 minute' WHERE file_id=$1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .unwrap();
    for (g, stage) in [(generation - 1, "coaching"), (generation, "azure")] {
        assert_eq!(
            crate::transcriber::part_one::renew(&mut tx, id, g, stage).await,
            Err(StatusCode::CONFLICT)
        );
    }
    sqlx::query("UPDATE speaking_reviews SET auto_until=clock_timestamp() WHERE file_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(
        crate::transcriber::part_one::renew(&mut tx, id, generation, "coaching").await,
        Err(StatusCode::CONFLICT)
    );
}

#[sqlx::test]
async fn part_one_reuses_both_suggestions_after_interrupted_checkpoints(pool: PgPool) {
    let (c, id, calls, server) = part_one_fixture(&pool, Coach::Success, json!([0, 180000])).await;
    let url = format!("{TOOLS}/{id}");
    let save = format!("/api/tools/drafts/transcriber/{id}");
    let mut ready = wait_for(&c, &url, "ready").await;
    let mut draft = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    draft["content"]["answers"][0]["transcript"] = json!("Yes, I like fashion.");
    let saved = c
        .client
        .call(
            "PUT",
            &save,
            &c.teacher,
            json!({"version":draft["version"],"content":draft["content"]}),
            200,
        )
        .await;
    ready["version"] = saved["version"].clone();
    // Only two suggestions remain today. The last retry must still succeed
    // with a fully used daily allowance.
    sqlx::query("UPDATE speaking_reviews SET overall_requests=8 WHERE file_id=$1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    // Drop the first application of each saved response. Sequences survive a
    // rolled-back checkpoint, so the next attempt can apply the same result.
    sqlx::raw_sql(
        "CREATE SEQUENCE applications;
         CREATE FUNCTION interrupt_checkpoint() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN IF nextval('applications') IN (1,3) THEN RETURN NULL; END IF; RETURN NEW; END; $$;
         CREATE TRIGGER interrupt BEFORE UPDATE OF auto_suggestion ON speaking_reviews
         FOR EACH ROW WHEN (OLD.auto_suggestion IS NOT NULL AND NEW.auto_suggestion IS NULL)
         EXECUTE FUNCTION interrupt_checkpoint();",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (stage, requests) in [("transcripts", 2), ("overall", 3), ("complete", 3)] {
        c.client
            .call(
                "POST",
                &format!("{url}/regenerate"),
                &c.teacher,
                json!({"version":ready["version"],"generation":ready["generation"]}),
                200,
            )
            .await;
        ready = wait_for(&c, &url, "ready").await;
        assert_eq!(ready["auto_stage"], stage, "{ready}");
        let (count, pending): (i32, Option<String>) = sqlx::query_as(
            "SELECT overall_requests,auto_suggestion->>'stage'
             FROM speaking_reviews WHERE file_id=$1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 7 + requests);
        assert_eq!(pending.as_deref(), (stage != "complete").then_some(stage));
        assert_eq!(calls.load(Ordering::SeqCst), requests as usize + 1);
    }
    let d = c
        .client
        .call("GET", &save, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(d["content"]["answers"][0]["note"], "Explain what you like.");
    assert_eq!(
        d["content"]["feedback"],
        "Link your ideas and practise the last sound in jeans."
    );
    server.abort();
}
