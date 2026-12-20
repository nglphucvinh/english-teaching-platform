use super::*;

const WORKSPACE: &str = "/api/curriculum-workspace";
const PROPOSALS: &str = "/api/teacher/proposals";

fn submission() -> Value {
    json!({
        "title":"IELTS 7", "description":"Academic preparation", "duration_months":16,
        "plan":{"objectives":"Express ideas clearly", "lessons":[
            {"title":"Speaking","objectives":"Fluency","instructions":"Read aloud"},
            {"title":"Writing"}
        ]}
    })
}

async fn read(client: &Client, token: &str) -> Value {
    client.call("GET", WORKSPACE, token, Value::Null, 200).await
}

#[sqlx::test]
async fn proposal_permissions_and_input_validation(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let author = teacher(&client, &admin, "a@example.com").await;
    let other = teacher(&client, &admin, "b@example.com").await;
    let signup = student(&client).await;
    let student = signup["token"].as_str().unwrap();
    for (token, code) in [("", 401), (student, 403)] {
        client
            .call("GET", WORKSPACE, token, Value::Null, code)
            .await;
        client
            .call("POST", PROPOSALS, token, submission(), code)
            .await;
    }
    client
        .call("POST", PROPOSALS, &admin, submission(), 403)
        .await;
    for (path, bad) in [
        ("/title", json!(" ")),
        ("/description", json!("\u{0}")),
        ("/duration_months", json!(0)),
        ("/plan/objectives", json!("")),
        ("/plan/lessons", json!([])),
        ("/plan/lessons/0/title", json!("a".repeat(201))),
    ] {
        let mut input = submission();
        *input.pointer_mut(path).unwrap() = bad;
        client.call("POST", PROPOSALS, &author, input, 400).await;
    }
    let mut forged = submission();
    forged["status"] = json!("approved");
    client.call("POST", PROPOSALS, &author, forged, 422).await;
    let id = client
        .call("POST", PROPOSALS, &author, submission(), 201)
        .await;
    let review = format!("/api/admin/proposals/{id}");
    let edit = format!("{PROPOSALS}/{id}");
    let fields = json!({"version":0,"fields":submission()});
    client
        .call("PUT", &edit, &author, fields.clone(), 409)
        .await;
    client.call("PUT", &edit, &other, fields.clone(), 404).await;
    client.call("PUT", &edit, &admin, fields, 403).await;
    for token in [&author[..], student] {
        client
            .call(
                "PATCH",
                &review,
                token,
                json!({"version":0,"action":"approve"}),
                403,
            )
            .await;
        client
            .call(
                "POST",
                "/api/admin/curricula/1/publish",
                token,
                Value::Null,
                403,
            )
            .await;
    }
    for token in [&admin[..], student] {
        client
            .call(
                "POST",
                "/api/teacher/curricula/1/courses",
                token,
                json!({"title":"Copy"}),
                403,
            )
            .await;
    }
    client
        .call(
            "PATCH",
            &review,
            &admin,
            json!({"version":0,"action":"request_revision","notes":"  "}),
            400,
        )
        .await;
    assert_eq!(read(&client, &other).await["proposals"], json!([]));
    assert_eq!(
        read(&client, &author).await["proposals"][0]["status"],
        "submitted"
    );
}

#[sqlx::test]
async fn revisions_approval_publication_and_independent_courses(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let author = teacher(&client, &admin, "a@example.com").await;
    let other = teacher(&client, &admin, "b@example.com").await;
    let id = client
        .call("POST", PROPOSALS, &author, submission(), 201)
        .await;
    let review = format!("/api/admin/proposals/{id}");
    let edit = format!("{PROPOSALS}/{id}");
    let revisions = json!({"action":"request_revision","version":0,"notes":"Add a mock exam"});
    client.call("PATCH", &review, &admin, revisions, 200).await;
    let returned = read(&client, &author).await;
    assert_eq!(returned["proposals"][0]["review_notes"], "Add a mock exam");
    assert_eq!(returned["proposals"][0]["status"], "revision_requested");
    client
        .call(
            "PATCH",
            &review,
            &admin,
            json!({"action":"approve","version":1}),
            409,
        )
        .await;
    let mut revised = submission();
    revised["plan"]["lessons"][1]["title"] = json!("Mock exam");
    let fields = json!({"version":1,"fields":revised});
    client.call("PUT", &edit, &other, fields.clone(), 404).await;
    client
        .call("PUT", &edit, &author, fields.clone(), 200)
        .await;
    client.call("PUT", &edit, &author, fields, 409).await;
    client
        .call(
            "PATCH",
            &review,
            &admin,
            json!({"action":"approve","version":0}),
            409,
        )
        .await;
    let approval = json!({"action":"approve","version":2});
    let (a, b) = tokio::join!(
        client.request("PATCH", &review, &admin, approval.clone()),
        client.request("PATCH", &review, &admin, approval.clone())
    );
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let approved = read(&client, &admin).await;
    let proposal = &approved["proposals"][0];
    assert_eq!(proposal["status"], "approved");
    assert_eq!(proposal["published"], false);
    let curriculum = proposal["curriculum_id"].as_i64().unwrap();
    let publish = format!("/api/admin/curricula/{curriculum}/publish");
    let reuse = format!("/api/teacher/curricula/{curriculum}/courses");
    client
        .call(
            "PUT",
            &edit,
            &author,
            json!({"version":3,"fields":submission()}),
            409,
        )
        .await;
    assert_eq!(read(&client, &author).await["library"], json!([]));
    let title = json!({"title":"Class A"});
    client
        .call("POST", &reuse, &other, title.clone(), 404)
        .await;
    client
        .call("POST", &publish, &admin, Value::Null, 200)
        .await;
    client
        .call("POST", &publish, &admin, Value::Null, 409)
        .await;
    assert_eq!(
        read(&client, &author).await["proposals"][0]["published"],
        true
    );
    let catalog = read(&client, &other).await;
    assert_eq!(catalog["proposals"], json!([]));
    assert_eq!(
        catalog["library"][0]["plan"]["lessons"][1]["title"],
        "Mock exam"
    );
    assert!(catalog["library"][0].get("review_notes").is_none());
    let course = client
        .call("POST", &reuse, &other, title.clone(), 201)
        .await;
    assert_eq!(course["status"], "draft");
    assert_eq!(course["duration_months"], 16);
    assert!(
        course["description"]
            .as_str()
            .unwrap()
            .contains("Academic preparation")
    );
    assert!(
        course["description"]
            .as_str()
            .unwrap()
            .contains("Express ideas clearly")
    );
    client.call("POST", &reuse, &other, title, 409).await;
    let lessons = format!("{COURSES}/{}/lessons", course["id"]);
    let list = client.call("GET", &lessons, &other, Value::Null, 200).await;
    assert_eq!(list[0]["instructions"], "Read aloud");
    assert_eq!(list[0]["objectives"], "Fluency");
    assert_eq!(list[1]["lesson_number"], 2);
    assert_eq!(list[1]["status"], "draft");
    client
        .call(
            "PATCH",
            &format!("{lessons}/{}", list[0]["id"]),
            &other,
            json!({"action":"edit","version":0,"fields":{"title":"New"}}),
            200,
        )
        .await;
    let edited = client.call("GET", &lessons, &other, Value::Null, 200).await;
    assert_eq!(edited[0]["title"], "New");
    let copy = client
        .call("POST", &reuse, &other, json!({"title":"Class B"}), 201)
        .await;
    let fresh = client
        .call(
            "GET",
            &format!("{COURSES}/{}/lessons", copy["id"]),
            &other,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(fresh[0]["title"], "Speaking");
    assert_eq!(fresh[1]["title"], "Mock exam");
    assert_eq!(read(&client, &other).await, catalog);
    let history: Vec<String> = sqlx::query_scalar(
        "SELECT submission#>>'{plan,lessons,1,title}' FROM curriculum_reviews ORDER BY version",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history, ["Writing", "Mock exam"]);
}

#[sqlx::test]
async fn submission_retries_are_scoped_and_survive_revision(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let author = teacher(&client, &admin, "a@example.com").await;
    let other = teacher(&client, &admin, "b@example.com").await;
    let post = |token: String, fields: Value| {
        let client = &client;
        async move {
            let response = client
                .raw(
                    "POST",
                    PROPOSALS,
                    &token,
                    axum::body::Body::from(fields.to_string()),
                    Some(("Idempotency-Key", "retry-1")),
                )
                .await;
            let code = response.status().as_u16();
            let body = axum::body::to_bytes(response.into_body(), 100)
                .await
                .unwrap();
            (code, String::from_utf8(body.to_vec()).unwrap())
        }
    };
    let (first, second) = tokio::join!(
        post(author.clone(), submission()),
        post(author.clone(), submission())
    );
    assert_eq!(first.0, 201);
    assert_eq!(first, second);
    assert_eq!(
        read(&client, &admin).await["proposals"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let id = &first.1;
    let mut changed = submission();
    changed["title"] = json!("Updated");
    assert_eq!(post(author.clone(), changed.clone()).await.0, 409);
    client
        .call(
            "PATCH",
            &format!("/api/admin/proposals/{id}"),
            &admin,
            json!({"action":"request_revision","notes":"Rename","version":0}),
            200,
        )
        .await;
    client
        .call(
            "PUT",
            &format!("{PROPOSALS}/{id}"),
            &author,
            json!({"version":1,"fields":changed}),
            200,
        )
        .await;
    assert_eq!(post(author.clone(), submission()).await, first);
    assert_eq!(
        read(&client, &author).await["proposals"][0]["title"],
        "Updated"
    );
    let separate = post(other, submission()).await;
    assert_eq!(separate.0, 201);
    assert_ne!(separate, first);
}

#[sqlx::test]
async fn legacy_proposal_is_readable_and_requires_revision(pool: PgPool) {
    let client = Client::new(&pool);
    let admin = client.admin(&pool).await;
    let author = teacher(&client, &admin, "a@example.com").await;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO curriculum_proposals (teacher_id,title,duration_months)
         SELECT id,'Old proposal',16 FROM app_users WHERE email='a@example.com' RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for token in [&admin, &author] {
        let data = read(&client, token).await;
        assert_eq!(
            data["proposals"][0]["plan"],
            json!({"objectives":"","lessons":[]})
        );
    }
    let review = format!("/api/admin/proposals/{id}");
    client
        .call(
            "PATCH",
            &review,
            &admin,
            json!({"action":"approve","version":0}),
            409,
        )
        .await;
    client
        .call(
            "PATCH",
            &review,
            &admin,
            json!({"action":"request_revision","version":0,"notes":"Add lessons"}),
            200,
        )
        .await;
    client
        .call(
            "PUT",
            &format!("{PROPOSALS}/{id}"),
            &author,
            json!({"version":1,"fields":submission()}),
            200,
        )
        .await;
    client
        .call(
            "PATCH",
            &review,
            &admin,
            json!({"action":"approve","version":2}),
            200,
        )
        .await;
}
