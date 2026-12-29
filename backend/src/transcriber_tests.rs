use super::*;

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
            "ai_mode":mode,"speech_provider":provider,"provider_permission":mode=="private","part":"1","questions":["Are you interested in fashion?","What clothes do you wear?"],"title":"Fashion","storage_confirmed":true});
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
            count.fetch_add(1,Ordering::SeqCst);
            Json(json!({"text":"A little. I wear jeans."}))
        }))
        .route("/v1/chat/completions",post(move |headers:HeaderMap, Json(body):Json<Value>|async move{
            assert_eq!(headers["authorization"],"Bearer test-key");
            assert_eq!(body["model"],"openai/gpt-oss-20b");
            assert_eq!(body["response_format"]["json_schema"]["strict"],true);
            let input=body["messages"][1]["content"].as_str().unwrap();
            assert!(input.contains("I wear jeans.") && input.contains("interested in fashion"));
            assert!(!input.contains("name.wav") && !input.contains("audio") && !input.contains("student_id"));
            if attempts.fetch_add(1,Ordering::SeqCst)==0 {
                return Json(json!({"choices":[{"finish_reason":"length"}]}));
            }
            Json(json!({"choices":[{"finish_reason":"stop","message":{"content":suggestions().to_string()}}]}))
        }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = socket.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
    let client = Client::with_transcriber(&pool, Some(Provider::local_for(addr, Service::Groq)));
    let c = class_with_client(&pool, client).await;
    let (path, save, _) = c.make_with_provider(true, "request", "Groq").await;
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
    assert!(criteria[0].as_str().unwrap().contains("transcript only"));
    assert!(criteria[3].as_str().unwrap().contains("listening check"));
    assert_eq!(uploads.load(Ordering::SeqCst), 1);
    assert_eq!(feedback.load(Ordering::SeqCst), 2);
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
async fn pronunciation_needs_separate_clip_grant_and_keeps_results_private(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 3).await;
    let (review, save, audio) = c.audio_review(false).await;
    let path = format!("{review}/pronunciation");
    let consent = format!("{path}/consent");
    let request = json!({"version":0,"start_ms":1200,"end_ms":3700});
    let allow = json!({"version":1,"allow":true});
    let run = json!({"version":2,"attempts":0,"learner_only":true});
    c.client
        .call("PUT", &path, &c.student, request.clone(), 403)
        .await;
    c.client
        .call(
            "PUT",
            &path,
            &c.teacher,
            json!({"version":0,"start_ms":0,"end_ms":60001}),
            422,
        )
        .await;
    c.client
        .call("PUT", &path, &c.teacher, request.clone(), 200)
        .await;
    c.client.call("PUT", &path, &c.teacher, request, 409).await;
    c.client
        .call("PUT", &consent, &c.peer, allow.clone(), 409)
        .await;
    c.client
        .call("PUT", &consent, &c.teacher, allow.clone(), 403)
        .await;
    let item = c
        .client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    assert_eq!(item["pronunciation"]["start_ms"], 1200);
    assert_eq!(item["azure_requested"], true);
    assert_eq!(item["requested"], false);
    assert_eq!(
        c.client
            .request("GET", &audio, &c.student, Value::Null)
            .await
            .status(),
        200
    );
    c.client
        .call(
            "POST",
            &path,
            &c.teacher,
            json!({"version":1,"attempts":0,"learner_only":true}),
            409,
        )
        .await;
    c.client.call("PUT", &consent, &c.student, allow, 200).await;
    c.client
        .call("POST", &path, &c.student, run.clone(), 403)
        .await;
    c.client
        .call(
            "POST",
            &path,
            &c.teacher,
            json!({"version":2,"attempts":0,"learner_only":false}),
            422,
        )
        .await;
    gate.notify_one();
    let result = c
        .client
        .call("POST", &path, &c.teacher, run.clone(), 200)
        .await;
    assert_eq!(
        result,
        json!({"cues":[{"word":"comfortable","start_ms":1300,"end_ms":1600}]})
    );
    c.client
        .call("POST", &path, &c.teacher, run.clone(), 409)
        .await;
    let retry = json!({"version":2,"attempts":1,"learner_only":true});
    c.client
        .call("POST", &path, &c.teacher, retry.clone(), 429)
        .await;
    let student = c
        .client
        .call("GET", &review, &c.student, Value::Null, 200)
        .await;
    assert_eq!(student["allowed"], false);
    assert!(!student.to_string().contains("comfortable"));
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
    assert!(student["pronunciation"]["start_ms"].is_null());
    assert!(!student.to_string().contains("comfortable"));
}

#[sqlx::test]
async fn pronunciation_withdrawal_discards_late_result(pool: PgPool) {
    let (c, gate) = pronunciation_class(&pool, 60).await;
    let (review, _, _) = c.audio_review(false).await;
    let path = format!("{review}/pronunciation");
    let consent = format!("{path}/consent");
    c.client
        .call(
            "PUT",
            &path,
            &c.teacher,
            json!({"version":0,"start_ms":0,"end_ms":5000}),
            200,
        )
        .await;
    c.client
        .call(
            "PUT",
            &consent,
            &c.student,
            json!({"version":1,"allow":true}),
            200,
        )
        .await;
    let check = json!({"version":2,"attempts":0,"learner_only":true});
    let inflight = c.client.call("POST", &path, &c.teacher, check.clone(), 409);
    let revoke = async {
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
        c.client.call("POST", &path, &c.teacher, check, 429).await;
        c.client
            .call(
                "PUT",
                &consent,
                &c.student,
                json!({"version":2,"allow":false}),
                200,
            )
            .await;
        gate.notify_one();
    };
    tokio::join!(inflight, revoke);
    assert_eq!(
        sqlx::query_scalar::<_, i32>(
            "SELECT used_seconds FROM pronunciation_budget WHERE busy_until IS NULL"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        5
    );
}

// Opt-in because this exercises an actual Trunk build in a local Chrome installation.
#[sqlx::test]
#[ignore = "requires trunk build, Chrome and the pilot's Playwright installation"]
async fn pronunciation_browser(pool: PgPool) {
    // One 3-second clip fits. The next check must offer the local fallback.
    let (c, gate) = pronunciation_class(&pool, 3).await;
    gate.notify_one();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = c
        .client
        .0
        .clone()
        .layer(tower_http::cors::CorsLayer::permissive());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let status = tokio::process::Command::new("node")
        .arg("../tools/pronunciation/static/classroom-test.mjs")
        .env("TEST_API", format!("http://{address}"))
        .env("TEST_COURSE", c.course.to_string())
        .env("TEST_TEACHER", c.teacher)
        .env("TEST_STUDENT", c.student)
        .env("TEST_LEARNER", c.student_id.to_string())
        .status()
        .await
        .unwrap();
    server.abort();
    assert!(status.success());
}
