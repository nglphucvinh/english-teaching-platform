use super::*;

const BANK: &str = "/api/teacher/library";

fn item() -> Value {
    json!({"version":0,"published":true,"content":{"title":"Weather","level":"B1","topic":"Climate","tags":"nature,week1",
    "source":"My lesson","rights":"original","question":{"skill":"reading","format":"short","prompt":"Water from clouds?","correct":"rain",
    "explanation":"secret explanation","marking_notes":"secret rules","points":2}}})
}

#[sqlx::test]
async fn copies_freeze_keys_and_keep_notes_private(pool: PgPool) {
    let c = class(&pool).await;
    let api = &c.client;
    let other = teacher(api, &c.admin, "other@example.com").await;
    let search = format!(
        "{BANK}?kind=question&query=nature&level=b1&topic=clim&skill=reading&format=short&published=true"
    );
    let id = api.call("POST", BANK, &c.teacher, item(), 201).await;
    let url = format!("{BANK}/{id}");
    let hit = api.call("GET", &search, &c.teacher, Value::Null, 200).await;
    assert_eq!(hit[0]["id"], id);
    assert!(!hit.to_string().contains("secret"));
    for key in [
        "level=b2",
        "format=choice",
        "skill=speaking",
        "query=holiday",
        "topic=time",
        "published=false",
    ] {
        assert_eq!(
            api.call(
                "GET",
                &format!("{BANK}?kind=question&{key}"),
                &c.teacher,
                Value::Null,
                200
            )
            .await,
            json!([])
        );
    }
    for user in [&c.student, &c.admin] {
        api.call("GET", &search, user, Value::Null, 403).await;
        api.call("GET", &url, user, Value::Null, 403).await;
        api.call("POST", BANK, user, item(), 403).await;
    }
    assert_eq!(
        api.call("GET", &search, &other, Value::Null, 200).await,
        json!([])
    );
    api.call("GET", &url, &other, Value::Null, 404).await;
    let first = api.call("GET", &url, &c.teacher, Value::Null, 200).await;
    let paper = c
        .publish(json!({"title":"Quiz","kind":"quiz","questions":[first["content"]["question"]]}))
        .await;
    let answer = json!({"answers":["rain"]});
    api.call(
        "POST",
        &format!("{paper}/submissions"),
        &c.student,
        answer.clone(),
        201,
    )
    .await;
    let mut edit = item();
    edit["version"] = json!(1);
    edit["content"]["question"]["correct"] = json!("hail");
    api.call("PUT", &url, &other, edit.clone(), 404).await;
    api.call("PUT", &url, &c.teacher, edit.clone(), 200).await;
    api.call("PUT", &url, &c.teacher, edit, 409).await;
    assert_eq!(
        api.call(
            "GET",
            &format!("{url}?version=1"),
            &c.teacher,
            Value::Null,
            200
        )
        .await,
        first
    );
    assert_eq!(
        api.call("GET", &url, &c.teacher, Value::Null, 200).await["content"]["question"]["correct"],
        "hail"
    );
    api.call(
        "POST",
        &format!("{paper}/submissions"),
        &c.peer,
        answer,
        201,
    )
    .await;
    for student in [&c.student, &c.peer] {
        let visible = api.call("GET", &paper, student, Value::Null, 200).await;
        assert_eq!(visible["submissions"][0]["score"], 2);
        assert!(visible["paper"]["questions"][0].get("correct").is_none());
        assert!(!visible.to_string().contains("secret"));
    }
    let frozen = api.call("GET", &paper, &c.teacher, Value::Null, 200).await;
    assert_eq!(
        frozen["paper"]["questions"][0],
        first["content"]["question"]
    );
}

#[sqlx::test]
async fn lesson_release_pins_only_authorized_published_resources(pool: PgPool) {
    let c = class(&pool).await;
    let api = &c.client;
    let other = teacher(api, &c.admin, "other@example.com").await;
    let mut resource = item();
    resource["content"]
        .as_object_mut()
        .unwrap()
        .remove("question");
    resource["content"]["resource"] = json!({"kind":"passage","text":"Clouds form."});
    resource["content"]["rights"] = json!("licensed");
    api.call("POST", BANK, &c.teacher, resource.clone(), 400)
        .await;
    resource["content"]["license"] = json!("Private contract");
    resource["published"] = json!(false);
    let id = api
        .call("POST", BANK, &c.teacher, resource.clone(), 201)
        .await;
    let url = format!("{BANK}/{id}");
    let list = format!("{COURSES}/{}/lessons", c.course);
    let lessons = api
        .call("POST", &list, &c.teacher, json!({"title":"Science"}), 200)
        .await;
    let lesson = format!("{list}/{}", lessons[0]["id"]);
    let view = format!("{LIBRARY}/{}", c.course);
    for (item, code) in [
        (id.clone(), 409),
        (
            api.call("POST", BANK, &other, resource.clone(), 201).await,
            404,
        ),
        (api.call("POST", BANK, &c.teacher, item(), 201).await, 409),
    ] {
        api.call(
            "PATCH",
            &lesson,
            &c.teacher,
            json!({"action":"attach","version":0,"item":item,"revision":1}),
            code,
        )
        .await;
    }
    resource["published"] = json!(true);
    resource["version"] = json!(1);
    api.call("PUT", &url, &c.teacher, resource.clone(), 200)
        .await;
    let attach = json!({"action":"attach","version":0,"item":id,"revision":2});
    api.call("PATCH", &lesson, &c.student, attach.clone(), 403)
        .await;
    api.call("PATCH", &lesson, &c.teacher, attach.clone(), 200)
        .await;
    api.call("PATCH", &lesson, &c.teacher, attach, 409).await;
    assert_eq!(
        api.call("GET", &view, &c.student, Value::Null, 200).await["lessons"],
        json!([])
    );
    api.call(
        "PATCH",
        &lesson,
        &c.teacher,
        json!({"action":"publish","version":1}),
        200,
    )
    .await;
    resource["version"] = json!(2);
    resource["content"]["resource"]["text"] = json!("Replaced");
    api.call("PUT", &url, &c.teacher, resource, 200).await;
    let student = api.call("GET", &view, &c.student, Value::Null, 200).await;
    assert_eq!(
        student["lessons"][0]["resources"][0]["resource"]["text"],
        "Clouds form."
    );
    assert!(!student.to_string().contains("contract"));
    api.call(
        "PATCH",
        &lesson,
        &c.teacher,
        json!({"action":"detach","version":2,"item":id}),
        409,
    )
    .await;
    api.call(
        "PATCH",
        &lesson,
        &c.teacher,
        json!({"action":"unpublish","version":2}),
        200,
    )
    .await;
    api.call(
        "PATCH",
        &lesson,
        &c.teacher,
        json!({"action":"attach","version":3,"item":id,"revision":2}),
        409,
    )
    .await;
    let changed = api
        .call(
            "PATCH",
            &lesson,
            &c.teacher,
            json!({"action":"detach","version":3,"item":id}),
            200,
        )
        .await;
    assert_eq!(changed[0]["resources"], json!([]));
}

#[sqlx::test]
async fn validate_content_and_reject_unsafe_links(pool: PgPool) {
    let c = class(&pool).await;
    let mut data = item();
    data["content"]["question"]["correct"] = Value::Null;
    c.client
        .call("POST", BANK, &c.teacher, data.clone(), 400)
        .await;
    data["content"].as_object_mut().unwrap().remove("question");
    for url in [
        "",
        "javascript:alert(1)",
        "https://user:pass@example.com",
        "http://example.com",
        "https://",
    ] {
        data["content"]["resource"] = json!({"kind":"link","url":url});
        c.client
            .call("POST", BANK, &c.teacher, data.clone(), 400)
            .await;
    }
    for kind in [
        "document", "audio", "image", "video", "link", "model", "passage",
    ] {
        data["content"]["resource"] = json!({"kind":kind,"url":"https://example.com/original"});
        c.client
            .call("POST", BANK, &c.teacher, data.clone(), 201)
            .await;
    }
}

#[sqlx::test]
async fn retries_and_paging_do_not_duplicate_entries(pool: PgPool) {
    use axum::body::{Body, to_bytes};
    let c = class(&pool).await;
    let api = &c.client;
    let post = |data: Value| {
        api.raw(
            "POST",
            BANK,
            &c.teacher,
            Body::from(data.to_string()),
            Some(("Idempotency-Key", "first")),
        )
    };
    let response = post(item()).await;
    assert_eq!(response.status(), 201);
    let id: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 100).await.unwrap()).unwrap();
    let mut revision = item();
    revision["version"] = json!(1);
    revision["content"]["title"] = json!("Revised");
    revision["published"] = json!(false);
    api.call(
        "PUT",
        &format!("{BANK}/{id}"),
        &c.teacher,
        revision.clone(),
        200,
    )
    .await;
    let retry = post(item()).await;
    assert_eq!(retry.status(), 201);
    assert_eq!(
        to_bytes(retry.into_body(), 100).await.unwrap(),
        id.to_string()
    );
    revision["version"] = json!(0);
    assert_eq!(post(revision).await.status(), 409);
    for _ in 0..21 {
        api.call("POST", BANK, &c.teacher, item(), 201).await;
    }
    let path = format!("{BANK}?kind=question");
    let page = api.call("GET", &path, &c.teacher, Value::Null, 200).await;
    assert_eq!(page.as_array().unwrap().len(), 21);
    let next = format!("{path}&before={}", page[19]["id"]);
    let tail = api.call("GET", &next, &c.teacher, Value::Null, 200).await;
    assert_eq!(tail.as_array().unwrap().len(), 2);
    assert_eq!(tail[0], page[20]);
    assert_eq!(tail[1]["title"], "Revised");
    assert_eq!(tail[1]["id"], id);
    assert_eq!(tail[1]["published"], false);
    assert_eq!(
        api.call(
            "GET",
            &format!("{next}&published=true"),
            &c.teacher,
            Value::Null,
            200
        )
        .await,
        json!([tail[0]])
    );
}
