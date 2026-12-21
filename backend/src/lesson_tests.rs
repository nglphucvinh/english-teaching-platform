use super::*;
use axum::body::{Body, to_bytes};

async fn setup(pool: &PgPool) -> (Client, String, String, i64) {
    let client = Client::new(pool);
    let admin = client.admin(pool).await;
    let owner = teacher(&client, &admin, "teacher@example.com").await;
    let id = client.call("POST", COURSES, &owner, fields(), 201).await["id"]
        .as_i64()
        .unwrap();
    (client, admin, owner, id)
}

#[sqlx::test]
async fn teachers_manage_their_own_ordered_lesson_drafts(pool: PgPool) {
    let (client, admin, owner, id) = setup(&pool).await;
    let other = teacher(&client, &admin, "other@example.com").await;
    let student = student(&client).await;
    let path = format!("{COURSES}/{id}/lessons");
    let lesson = json!({"title":"Writing"});
    for (token, code) in [
        ("", 401),
        (&admin, 403),
        (student["token"].as_str().unwrap(), 403),
        (&other, 404),
    ] {
        client.call("GET", &path, token, Value::Null, code).await;
        client
            .call("POST", &path, token, lesson.clone(), code)
            .await;
    }
    client
        .call("POST", &path, &owner, json!({"title":"  "}), 400)
        .await;
    let (first, second) = tokio::join!(
        client.call("POST", &path, &owner, lesson, 200),
        client.call("POST", &path, &owner, json!({"title":"Listening"}), 200)
    );
    assert_ne!(
        first.as_array().unwrap().len(),
        second.as_array().unwrap().len()
    );
    let list = client
        .call("POST", &path, &owner, json!({"title":"Reading"}), 200)
        .await;
    let a = list[0]["id"].as_i64().unwrap();
    let b = list[1]["id"].as_i64().unwrap();
    let item = format!("{path}/{a}");
    let edit = json!({"action":"edit","version":0,"fields":{"title":"Speaking","objectives":"Fluency","instructions":"Read aloud."}});
    client.call("PATCH", &item, &other, edit.clone(), 404).await;
    client.call("PATCH", &item, &owner, edit.clone(), 200).await;
    client.call("PATCH", &item, &owner, edit, 409).await;
    client
        .call(
            "PATCH",
            &item,
            &owner,
            json!({"action":"move","version":1,"neighbor":list[2]["id"]}),
            409,
        )
        .await;
    let moved = client
        .call(
            "PATCH",
            &item,
            &owner,
            json!({"action":"move","version":1,"neighbor":b}),
            200,
        )
        .await;
    assert_eq!(moved[0]["id"], b);
    assert_eq!(moved[1]["title"], "Speaking");
    assert_eq!(moved[1]["instructions"], "Read aloud.");
    assert_eq!(moved[1]["lesson_number"], 2);
    client
        .call(
            "PATCH",
            &format!("{path}/{b}"),
            &owner,
            json!({"action":"publish","version":0}),
            409,
        )
        .await;
    client
        .call(
            "PATCH",
            &format!("{COURSES}/{id}"),
            &owner,
            json!({"action":"archive","version":0}),
            200,
        )
        .await;
    client
        .call(
            "PATCH",
            &item,
            &owner,
            json!({"action":"publish","version":2}),
            409,
        )
        .await;
    client
        .call("POST", &path, &owner, json!({"title":"Late"}), 409)
        .await;
}

const PDF: &[u8] = b"%PDF-1.7\nWorksheet\n%%EOF";
async fn attach(client: &Client, token: &str, item: &str, version: i64) -> Value {
    let response = client
        .raw(
            "POST",
            &format!("{item}/materials?version={version}"),
            token,
            Body::from(PDF),
            Some(("X-Material-Name", "IELTS%20guide.pdf")),
        )
        .await;
    assert_eq!(response.status(), 200);
    let body = to_bytes(response.into_body(), 100_000).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[sqlx::test]
async fn material_download_rechecks_publication_course_and_active_enrollment(pool: PgPool) {
    let (client, admin, owner, id) = setup(&pool).await;
    let other = teacher(&client, &admin, "other@example.com").await;
    let student = student(&client).await;
    let token = student["token"].as_str().unwrap();
    let course = format!("{COURSES}/{id}");
    let path = format!("{course}/lessons");
    let list = client
        .call("POST", &path, &owner, json!({"title":"Part 1"}), 200)
        .await;
    let item = format!("{path}/{}", list[0]["id"]);
    let list = attach(&client, &owner, &item, 0).await;
    let material = &list[0]["materials"][0];
    assert!(material.get("object_key").is_none());
    let file = format!("/api/materials/{}", material["id"]);
    for (actor, code) in [("", 401), (&admin, 403), (&other, 404), (token, 404)] {
        client.call("GET", &file, actor, Value::Null, code).await;
    }
    let fetch = |who| client.request("GET", &file, who, Value::Null);
    assert_eq!(fetch(&owner).await.status(), 200);
    let publish = |v| json!({"action":"publish","version":v});
    client.call("PATCH", &item, &owner, publish(0), 409).await;
    client.call("PATCH", &item, &owner, publish(1), 200).await;
    let roster = format!("/api/courses/{id}/enrollments");
    let enroll = json!({"email":"student@example.com"});
    client
        .call("POST", &roster, &owner, enroll.clone(), 200)
        .await;
    assert_eq!(fetch(token).await.status(), 404);
    client
        .call(
            "PATCH",
            &course,
            &owner,
            json!({"action":"activate","version":0}),
            200,
        )
        .await;
    let detail = format!("{LIBRARY}/{id}");
    let visible = client.call("GET", &detail, token, Value::Null, 200).await;
    assert_eq!(visible["lessons"][0]["materials"][0], *material);
    let response = fetch(token).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "private, no-store");
    assert_eq!(response.headers()["content-type"], "application/pdf");
    assert_eq!(
        to_bytes(response.into_body(), 1000).await.unwrap().as_ref(),
        PDF
    );
    client
        .call(
            "PATCH",
            &item,
            &owner,
            json!({"action":"unpublish","version":2}),
            200,
        )
        .await;
    assert_eq!(fetch(token).await.status(), 404);
    assert_eq!(
        client.call("GET", &detail, token, Value::Null, 200).await["lessons"],
        json!([])
    );
    client.call("PATCH", &item, &owner, publish(3), 200).await;
    client
        .call(
            "DELETE",
            &format!("{roster}/{}?version=0", student["user"]["id"]),
            &admin,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(fetch(token).await.status(), 404);
    client.call("POST", &roster, &owner, enroll, 200).await;
    assert_eq!(fetch(token).await.status(), 200);
    client
        .call(
            "PATCH",
            &course,
            &owner,
            json!({"action":"archive","version":1}),
            200,
        )
        .await;
    assert_eq!(fetch(token).await.status(), 404);
}

#[sqlx::test]
async fn drafts_reject_invalid_duplicate_and_stale_attachments(pool: PgPool) {
    let (client, admin, owner, id) = setup(&pool).await;
    let other = teacher(&client, &admin, "other@example.com").await;
    let path = format!("{COURSES}/{id}/lessons");
    let list = client
        .call("POST", &path, &owner, json!({"title":"Test"}), 200)
        .await;
    let item = format!("{path}/{}", list[0]["id"]);
    for name in ["wrong.pptx", "bad.exe", "..%2Ftest.pdf", "bad%0Aname.pdf"] {
        let response = client
            .raw(
                "POST",
                &format!("{item}/materials?version=0"),
                &owner,
                Body::from(PDF),
                Some(("X-Material-Name", name)),
            )
            .await;
        assert_eq!(response.status(), 415);
    }
    let upload = format!("{item}/materials?version=0");
    client.call("POST", &upload, &other, Value::Null, 404).await;
    let list = attach(&client, &owner, &item, 0).await;
    client.call("POST", &upload, &owner, Value::Null, 409).await;
    let duplicate = format!("{item}/materials?version=1");
    assert_eq!(
        client
            .raw(
                "POST",
                &duplicate,
                &owner,
                Body::from(PDF),
                Some(("X-Material-Name", "IELTS%20guide.pdf"))
            )
            .await
            .status(),
        409
    );
    let mid = &list[0]["materials"][0]["id"];
    let delete = format!("{item}/materials/{mid}?version=1");
    client
        .call("DELETE", &delete, &other, Value::Null, 404)
        .await;
    let updated = client
        .call("DELETE", &delete, &owner, Value::Null, 200)
        .await;
    assert_eq!(updated[0]["materials"], json!([]));
    client
        .call(
            "GET",
            &format!("/api/materials/{mid}"),
            &owner,
            Value::Null,
            404,
        )
        .await;
}

fn presentation(macro_enabled: bool) -> Vec<u8> {
    presentation_with_media(macro_enabled, 0)
}

fn presentation_with_media(macro_enabled: bool, media_size: usize) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut parts = vec!["[Content_Types].xml", "_rels/.rels", "ppt/presentation.xml"];
    if macro_enabled {
        parts.push("ppt/vbaProject.bin");
    }
    for part in parts {
        archive
            .start_file(part, zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(b"<test/>").unwrap();
    }
    if media_size > 0 {
        archive
            .start_file(
                "ppt/media/example.bin",
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
        archive.write_all(&vec![1; media_size]).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

#[sqlx::test]
async fn publication_during_a_powerpoint_upload_prevents_late_attachment(pool: PgPool) {
    let (client, _, owner, id) = setup(&pool).await;
    let path = format!("{COURSES}/{id}/lessons");
    let list = client
        .call("POST", &path, &owner, json!({"title":"Reading"}), 200)
        .await;
    let item = format!("{path}/{}", list[0]["id"]);
    let upload = format!("{item}/materials?version=0");
    assert_eq!(
        client
            .raw(
                "POST",
                &upload,
                &owner,
                Body::from(presentation(true)),
                Some(("X-Material-Name", "Unit%201.pptx"))
            )
            .await
            .status(),
        415
    );
    let (started, receiving) = tokio::sync::oneshot::channel();
    let (resume, wait) = tokio::sync::oneshot::channel();
    let stream = futures_util::stream::once(async move {
        started.send(()).unwrap();
        wait.await.unwrap();
        Ok::<_, std::io::Error>(presentation(false))
    });
    let publish = async {
        receiving.await.unwrap();
        client
            .call(
                "PATCH",
                &item,
                &owner,
                json!({"action":"publish","version":0}),
                200,
            )
            .await;
        resume.send(()).unwrap();
    };
    let (response, _) = tokio::join!(
        client.raw(
            "POST",
            &upload,
            &owner,
            Body::from_stream(stream),
            Some(("X-Material-Name", "Unit%201.pptx"))
        ),
        publish
    );
    assert_eq!(response.status(), 409);
    let lessons = client.call("GET", &path, &owner, Value::Null, 200).await;
    assert_eq!(lessons[0]["materials"], json!([]));
    client
        .call(
            "PATCH",
            &item,
            &owner,
            json!({"action":"unpublish","version":1}),
            200,
        )
        .await;
    let retry = upload.replace("version=0", "version=2");
    assert_eq!(
        client
            .raw(
                "POST",
                &retry,
                &owner,
                Body::from(presentation(false)),
                Some(("X-Material-Name", "Unit%201.pptx"))
            )
            .await
            .status(),
        200
    );
}

#[sqlx::test]
async fn retry_keys_and_course_quotas_are_enforced(pool: PgPool) {
    let (client, _, owner, id) = setup(&pool).await;
    let path = format!("{COURSES}/{id}/lessons");
    for (title, expected) in [("Listening", 200), ("Listening", 200), ("Other", 409)] {
        let result = client
            .raw(
                "POST",
                &path,
                &owner,
                Body::from(json!({"title":title}).to_string()),
                Some(("Idempotency-Key", "retry-1")),
            )
            .await;
        assert_eq!(result.status(), expected);
    }
    let list = client.call("GET", &path, &owner, Value::Null, 200).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let upload = format!("{path}/{}/materials?version=0", list[0]["id"]);
    for (count, bytes) in [(200, 1i64), (16, 134217728)] {
        sqlx::query("INSERT INTO material_cleanup (object_key,course_id,size_bytes,delete_after)
                     SELECT 'test/'||n, $1, $2, NOW()+INTERVAL '1 hour' FROM generate_series(1,$3::int) n")
            .bind(id).bind(bytes).bind(count).execute(&pool).await.unwrap();
        let result = client
            .raw(
                "POST",
                &upload,
                &owner,
                Body::from(PDF),
                Some(("X-Material-Name", "sample.pdf")),
            )
            .await;
        assert_eq!(result.status(), 507);
        sqlx::query("DELETE FROM material_cleanup")
            .execute(&pool)
            .await
            .unwrap();
    }
    let response = client
        .raw(
            "POST",
            &upload,
            &owner,
            Body::from(PDF),
            Some(("X-Material-Name", "sample.pdf")),
        )
        .await;
    assert_eq!(response.status(), 200);
    let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM material_cleanup")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(queued, 0);
}

#[sqlx::test]
async fn cleanup_waits_for_downloads_and_reclaims_abandoned_objects(pool: PgPool) {
    use object_store::{ObjectStoreExt, path::Path};
    use std::sync::Arc;
    let objects = Arc::new(object_store::memory::InMemory::new());
    let storage = crate::materials::Storage::new(objects.clone());
    let key = Path::from("lessons/abandoned");
    objects.put(&key, PDF.into()).await.unwrap();
    sqlx::query(
        "INSERT INTO material_cleanup (object_key,course_id,size_bytes,delete_after)
                 VALUES ($1,42,100,NOW()+INTERVAL '5 minutes')",
    )
    .bind(key.as_ref())
    .execute(&pool)
    .await
    .unwrap();
    assert!(!storage.cleanup_one(&pool).await.unwrap());
    assert!(objects.get(&key).await.is_ok());
    sqlx::query("UPDATE material_cleanup SET delete_after=NOW()")
        .execute(&pool)
        .await
        .unwrap();
    assert!(storage.cleanup_one(&pool).await.unwrap());
    assert!(matches!(
        objects.get(&key).await,
        Err(object_store::Error::NotFound { .. })
    ));
    assert!(!storage.cleanup_one(&pool).await.unwrap());
}

#[sqlx::test]
async fn local_storage_keeps_the_authenticated_upload_path(pool: PgPool) {
    let (client, _, teacher, id) = setup(&pool).await;
    let lessons = format!("{COURSES}/{id}/lessons");
    let list = client
        .call("POST", &lessons, &teacher, json!({"title":"Intro"}), 200)
        .await;
    let url = format!("{lessons}/{}/uploads", list[0]["id"]);
    let input = json!({"version":0,"filename":"Intro.pdf","size":32});
    assert_eq!(
        client.call("POST", &url, &teacher, input, 200).await,
        Value::Null
    );
}

// Requires the disposable, loopback-only S3 service from CI.
#[sqlx::test]
#[ignore]
async fn direct_deck_roundtrip(pool: PgPool) {
    let port = std::env::var("TEST_S3_PORT")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let s3 = object_store::aws::AmazonS3Builder::new()
        .with_bucket_name("lesson-test")
        .with_endpoint(format!("http://127.0.0.1:{port}"))
        .with_region("us-east-1")
        .with_allow_http(true)
        .with_access_key_id("localtest")
        .with_secret_access_key("test-only-platform18")
        .build()
        .unwrap();
    let c = class_with_client(
        &pool,
        Client::with_storage(&pool, None, crate::materials::Storage::with_direct(s3)),
    )
    .await;
    let path = format!("{COURSES}/{}/lessons", c.course);
    let list = c
        .client
        .call("POST", &path, &c.teacher, json!({"title":"Essay"}), 200)
        .await;
    let item = format!("{path}/{}", list[0]["id"]);
    let start = format!("{item}/uploads");
    let complete = format!("{start}/complete");
    let data = presentation_with_media(false, 101 * 1024 * 1024);
    let input = |size: usize| json!({"filename":"Essay.pptx","version":0,"size":size});
    c.client
        .call("POST", &start, &c.student, input(1), 403)
        .await;
    c.client
        .call(
            "POST",
            &start,
            &c.teacher,
            input(200 * 1024 * 1024 + 1),
            413,
        )
        .await;
    let client = reqwest::Client::new();
    for (bytes, difference) in [(presentation(true), 0), (presentation(false), 1)] {
        let rejected = c
            .client
            .call(
                "POST",
                &start,
                &c.teacher,
                input(bytes.len() + difference),
                200,
            )
            .await;
        let uploaded = client
            .put(rejected["urls"][0].as_str().unwrap())
            .body(bytes)
            .send()
            .await
            .unwrap();
        let etag = uploaded.headers()["ETag"].to_str().unwrap();
        c.client
            .call(
                "POST",
                &complete,
                &c.teacher,
                json!({"key":rejected["key"],"etags":[etag]}),
                415,
            )
            .await;
    }
    let stale = c
        .client
        .call("POST", &start, &c.teacher, input(200 * 1024 * 1024), 200)
        .await;
    assert_eq!(stale["urls"].as_array().unwrap().len(), 25);
    let plan = c
        .client
        .call("POST", &start, &c.teacher, input(data.len()), 200)
        .await;
    let urls = plan["urls"].as_array().unwrap();
    let mut etags = Vec::new();
    assert_eq!(urls.len(), 13);
    for (i, chunk) in data.chunks(8 * 1024 * 1024).enumerate() {
        let url = urls[i].as_str().unwrap();
        assert!(url.contains("X-Amz-Expires=900"));
        // Retry a part after losing its first response.
        if i == 1 {
            assert!(
                client
                    .put(url)
                    .body(chunk.to_vec())
                    .send()
                    .await
                    .unwrap()
                    .status()
                    .is_success()
            );
        }
        let response = client.put(url).body(chunk.to_vec()).send().await.unwrap();
        assert_eq!(response.status(), 200);
        etags.push(response.headers()["ETag"].to_str().unwrap().to_owned());
    }
    let finish = json!({"key":plan["key"],"etags":etags});
    let missing = json!({"key":plan["key"],"etags":[]});
    c.client
        .call("POST", &complete, &c.teacher, missing, 400)
        .await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    c.client
        .call("POST", &complete, &other, finish.clone(), 404)
        .await;
    let list = c
        .client
        .call("POST", &complete, &c.teacher, finish.clone(), 200)
        .await;
    assert_eq!(list[0]["materials"][0]["size_bytes"], data.len());
    c.client
        .call("POST", &complete, &c.teacher, finish, 404)
        .await;
    c.client
        .call(
            "POST",
            &complete,
            &c.teacher,
            json!({"key":stale["key"],"etags":vec!["part";25]}),
            409,
        )
        .await;
    assert_eq!(list[0]["materials"].as_array().unwrap().len(), 1);
    let file = format!("/api/materials/{}", list[0]["materials"][0]["id"]);
    c.client
        .call("GET", &file, &c.student, Value::Null, 404)
        .await;
    c.client
        .call(
            "PATCH",
            &item,
            &c.teacher,
            json!({"action":"publish","version":1}),
            200,
        )
        .await;
    let response = c
        .client
        .request("GET", &file, &c.student, Value::Null)
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        to_bytes(response.into_body(), data.len())
            .await
            .unwrap()
            .as_ref(),
        data
    );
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
        .call("GET", &file, &c.student, Value::Null, 404)
        .await;
}
