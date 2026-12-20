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
            &format!("{item}/materials?version={version}&filename=IELTS%20guide.pdf"),
            token,
            Body::from(PDF),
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
                &format!("{item}/materials?version=0&filename={name}"),
                &owner,
                Body::from(PDF),
            )
            .await;
        assert_eq!(response.status(), 415);
    }
    let upload = format!("{item}/materials?version=0&filename=file.pdf");
    client.call("POST", &upload, &other, Value::Null, 404).await;
    let list = attach(&client, &owner, &item, 0).await;
    client.call("POST", &upload, &owner, Value::Null, 409).await;
    let duplicate = format!("{item}/materials?version=1&filename=IELTS%20guide.pdf");
    assert_eq!(
        client
            .raw("POST", &duplicate, &owner, Body::from(PDF))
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
    let upload = format!("{item}/materials?version=0&filename=Unit%201.pptx");
    assert_eq!(
        client
            .raw("POST", &upload, &owner, Body::from(presentation(true)))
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
        client.raw("POST", &upload, &owner, Body::from_stream(stream)),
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
            .raw("POST", &retry, &owner, Body::from(presentation(false)))
            .await
            .status(),
        200
    );
}
