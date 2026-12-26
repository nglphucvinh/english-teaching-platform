use super::*;
use crate::transcription::Provider;
use axum::{
    Json, Router,
    body::{Body, Bytes, to_bytes},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn speaking() -> Value {
    json!({"title":"Speaking part 1","instructions":"Talk about a book.","due_at":4102444800_i64,"speaking":true})
}
const AUDIO: &[u8] = b"RIFFabcdWAVEexample";

impl Class {
    async fn recording(&self, id: &Value, name: &str, body: &'static [u8], status: u16) -> Value {
        let r = self
            .client
            .raw(
                "POST",
                &format!(
                    "/api/courses/{}/assignment-files?assignment_id={id}",
                    self.course
                ),
                &self.student,
                Body::from(body),
                Some(("X-Material-Name", name)),
            )
            .await;
        assert_eq!(r.status(), status);
        if status == 201 {
            serde_json::from_slice(&to_bytes(r.into_body(), 100).await.unwrap()).unwrap()
        } else {
            Value::Null
        }
    }
    fn history(&self, id: &Value) -> String {
        format!("/api/courses/{}/assignments/{id}/attempts", self.course)
    }
    async fn submit_audio(&self, consent: bool) -> (String, String) {
        let id = self.assign(speaking(), 201).await;
        let file = self.recording(&id, "name.wav", AUDIO, 201).await;
        let url = self.history(&id);
        let data = json!({"attempt":1,"file_id":file,"allow_transcription":consent});
        let attempt = self
            .client
            .call("POST", &url, &self.student, data.clone(), 201)
            .await;
        assert_eq!(
            attempt,
            self.client
                .call("POST", &url, &self.student, data, 201)
                .await
        );
        self.client
            .call(
                "POST",
                &url,
                &self.student,
                json!({"attempt":1,"file_id":file,"allow_transcription":!consent}),
                409,
            )
            .await;
        let review = format!("{url}/{attempt}");
        (url, review)
    }
}

#[sqlx::test]
async fn speaking_requires_private_audio_and_supports_manual_review(pool: PgPool) {
    let c = class(&pool).await;
    let id = c.assign(speaking(), 201).await;
    let mut changed = speaking();
    changed["speaking"] = json!(false);
    c.assign(changed, 409).await;
    let url = c.history(&id);
    c.client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"attempt":1,"answer":"text only"}),
            422,
        )
        .await;
    c.recording(&id, "essay.pdf", b"%PDF-not-speech", 415).await;
    c.recording(&id, "bad.wav", b"wrong format", 415).await;
    c.recording(&id, "bad.webm", b"wrong format", 415).await;
    c.recording(&id, "bad.m4a", b"wrong format", 415).await;
    let file = c.recording(&id, "name.wav", AUDIO, 201).await;
    let access = format!("/api/courses/{}/assignment-files/{file}", c.course);
    c.client
        .call("GET", &access, &c.student, Value::Null, 404)
        .await;
    let attempt = c
        .client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"attempt":1,"file_id":file}),
            201,
        )
        .await;
    let review = format!("{url}/{attempt}");
    for user in [&c.student, &c.teacher] {
        let response = c.client.request("GET", &access, user, Value::Null).await;
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "audio/wav");
        assert_eq!(
            to_bytes(response.into_body(), 100).await.unwrap().as_ref(),
            AUDIO
        );
    }
    c.client
        .call("GET", &access, &c.peer, Value::Null, 404)
        .await;
    c.client
        .call(
            "POST",
            &format!("{review}/transcript"),
            &c.teacher,
            Value::Null,
            404,
        )
        .await;
    let manual = json!({"feedback":"Repeat that example","transcript":"I enjoy reading.","revision_requested":true});
    c.client
        .call("PATCH", &review, &c.student, manual.clone(), 403)
        .await;
    c.client
        .call("PATCH", &review, &c.teacher, manual, 200)
        .await;
    let next = c.recording(&id, "second.mp3", b"ID3abc", 201).await;
    let second = c
        .client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"attempt":2,"file_id":next,"allow_transcription":true}),
            201,
        )
        .await;
    c.client
        .call(
            "POST",
            &format!("{url}/{second}/transcript"),
            &c.teacher,
            Value::Null,
            503,
        )
        .await;
    let history = c
        .client
        .call("GET", &url, &c.student, Value::Null, 200)
        .await;
    assert_eq!(history[1]["transcript"], "I enjoy reading.");
    assert!(history[0]["transcript"].is_null());
    assert_eq!(
        c.client.call("GET", &url, &c.peer, Value::Null, 200).await,
        json!([])
    );
}

// A local HTTP server checks the actual multipart request. Never send test recordings externally.
async fn mock(pool: &PgPool) -> (Class, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    mock_with_gate(pool, None).await
}

async fn mock_with_gate(
    pool: &PgPool,
    gate: Option<Arc<tokio::sync::Notify>>,
) -> (Class, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let router = Router::new().route(
        "/v1/audio/transcriptions",
        post(move |headers: HeaderMap, body: Bytes| async move {
            assert_eq!(headers["authorization"], "Bearer test-key");
            let body = String::from_utf8(body.to_vec()).unwrap();
            assert!(
                body.contains("gpt-transcribe")
                    && body.contains("recording.wav")
                    && body.contains("RIFFabcdWAVEexample")
            );
            assert!(!body.contains("name.wav") && !body.contains("@example.com"));
            let n = counter.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(json!({"error":"private error"})),
                );
            }
            if let Some(gate) = gate {
                tokio::time::timeout(std::time::Duration::from_secs(10), gate.notified())
                    .await
                    .unwrap();
            } else {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            }
            (StatusCode::OK, Json(json!({"text":" Draft only. "})))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider = Provider::local(listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let c = class_with_client(pool, Client::with_transcriber(pool, Some(provider))).await;
    (c, calls, server)
}

#[sqlx::test]
async fn generated_drafts_are_private_retryable_and_single_use(pool: PgPool) {
    let (c, calls, server) = mock(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let (url, review) = c.submit_audio(true).await;
    let generate = format!("{review}/transcript");
    for (user, code) in [
        (&c.admin, 403),
        (&c.student, 403),
        (&other, 404),
        (&c.peer, 403),
    ] {
        c.client
            .call("POST", &generate, user, Value::Null, code)
            .await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    c.client
        .call("POST", &generate, &c.teacher, Value::Null, 502)
        .await;
    let send = || c.client.request("POST", &generate, &c.teacher, Value::Null);
    let (a, b) = tokio::join!(send(), send());
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes[0], 200);
    assert!([200, 409].contains(&codes[1]));
    assert_eq!(
        c.client
            .call("POST", &generate, &c.teacher, Value::Null, 200)
            .await,
        "Draft only."
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let teacher_view = c
        .client
        .call("GET", &url, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(teacher_view[0]["draft_transcript"], "Draft only.");
    let student_view = c
        .client
        .call("GET", &url, &c.student, Value::Null, 200)
        .await;
    assert!(!student_view.to_string().contains("Draft only."));
    assert!(student_view[0].get("draft_transcript").is_none());
    assert!(student_view[0]["score"].is_null());
    let result = json!({"feedback":"Nice detail","score":80,"revision_requested":false,"transcript":"Corrected text."});
    c.client
        .call("PATCH", &review, &c.teacher, result, 200)
        .await;
    c.client
        .call("POST", &generate, &c.teacher, Value::Null, 404)
        .await;
    let returned = c
        .client
        .call("GET", &url, &c.student, Value::Null, 200)
        .await;
    assert_eq!(returned[0]["transcript"], "Corrected text.");
    assert_eq!(returned[0]["score"], 80);
    assert!(
        !c.client
            .call("GET", &url, &c.teacher, Value::Null, 200)
            .await
            .to_string()
            .contains("Draft only.")
    );
    server.abort();
}

#[sqlx::test]
async fn enrollment_removal_prevents_external_processing(pool: PgPool) {
    let (c, calls, server) = mock(&pool).await;
    let (url, review) = c.submit_audio(true).await;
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
    c.client
        .call(
            "POST",
            &format!("{review}/transcript"),
            &c.teacher,
            Value::Null,
            404,
        )
        .await;
    c.client
        .call("GET", &url, &c.student, Value::Null, 404)
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    server.abort();
}

#[sqlx::test]
async fn oversized_recording_without_content_length_never_reserves_storage(pool: PgPool) {
    let c = class(&pool).await;
    let id = c.assign(speaking(), 201).await;
    let mut chunk = vec![0u8; 1_000_000];
    chunk[..AUDIO.len()].copy_from_slice(AUDIO);
    let data = Bytes::from(chunk);
    let stream =
        futures_util::stream::iter((0..25).map(move |_| Ok::<_, std::io::Error>(data.clone())));
    let response = c
        .client
        .raw(
            "POST",
            &format!(
                "/api/courses/{}/assignment-files?assignment_id={id}",
                c.course
            ),
            &c.student,
            Body::from_stream(stream),
            Some(("X-Material-Name", "large.wav")),
        )
        .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM material_cleanup WHERE assignment_id=$1")
            .bind(id.as_i64().unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test]
async fn speaking_homework_accepts_only_speaking_rubric(pool: PgPool) {
    let c = class(&pool).await;
    let (path, review) = c.submit_audio(false).await;
    let mut body = json!({"feedback":"Good","revision_requested":false,"approve_estimates":true,"marking":{"task1":[7,7,7,7]}});
    c.client
        .call("PATCH", &review, &c.teacher, body.clone(), 400)
        .await;
    body["marking"] = json!({"speaking":[6.5,7,7.5,7]});
    c.client.call("PATCH", &review, &c.teacher, body, 200).await;
    let history = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert_eq!(
        history[0]["ielts_feedback"]["estimates"]["speaking"],
        json!(7.0)
    );
    assert!(history[0]["score"].is_null());
}

#[path = "transcriber_tests.rs"]
mod transcriber_tests;
