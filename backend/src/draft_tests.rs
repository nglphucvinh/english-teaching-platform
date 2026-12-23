use super::*;

fn paper() -> Value {
    json!({"title":"Writing","kind":"exam","questions":[
        {"skill":"writing","format":"manual","prompt":"Discuss.","points":5,"rubric":"Clarity"},
        {"skill":"reading","format":"choice","prompt":"Pick","points":2,"options":["One","Two"],"correct":"One"}
    ]})
}

impl Class {
    fn work(&self, kind: &str, item: &Value, part: &Value) -> String {
        format!("/api/courses/{}/drafts/{kind}/{item}/{part}", self.course)
    }
}

#[sqlx::test]
async fn recover_private_answers_conflict_and_final_grade(pool: PgPool) {
    let c = class(&pool).await;
    let path = c.publish(paper()).await;
    let id = json!(path.rsplit('/').next().unwrap().parse::<i64>().unwrap());
    let url = c.work("answers", &id, &json!(1));
    let api = &c.client;
    let save = json!({"version":0,"content":{"answers":["  essay\n",""]}});
    let stored = api.call("PUT", &url, &c.student, save.clone(), 200).await;
    assert_eq!(api.call("PUT", &url, &c.student, save, 200).await, stored);
    let relogin = api.login("student@example.com", 200).await;
    assert_eq!(
        api.call(
            "GET",
            &url,
            relogin["token"].as_str().unwrap(),
            Value::Null,
            200
        )
        .await,
        stored
    );
    assert_eq!(
        api.call("GET", &url, &c.peer, Value::Null, 200).await,
        Value::Null
    );
    api.call("GET", &url, &c.teacher, Value::Null, 403).await;
    let mut tab = json!({"version":0,"content":{"answers":["second","One"]}});
    api.call("PUT", &url, &c.student, tab.clone(), 412).await;
    tab["version"] = stored["version"].clone();
    let newer = api.call("PUT", &url, &c.student, tab.clone(), 200).await;
    let submit = format!("{path}/submissions");
    let mut final_form = json!({"answers":["second","One"],"draft_version":stored["version"]});
    api.call("POST", &submit, &c.student, final_form.clone(), 409)
        .await;
    assert_eq!(
        api.call("GET", &url, &c.student, Value::Null, 200).await,
        newer
    );
    final_form["draft_version"] = newer["version"].clone();
    let sid = api
        .call("POST", &submit, &c.student, final_form.clone(), 201)
        .await;
    assert_eq!(
        api.call("POST", &submit, &c.student, final_form, 201).await,
        sid
    );
    api.call("PUT", &url, &c.student, tab, 409).await;
    let grading = c.work("grade", &id, &sid);
    let grade =
        json!({"version":0,"content":{"feedback":"private grade","marks":[2,null],"band":"6.5"}});
    let saved = api
        .call("PUT", &grading, &c.teacher, grade.clone(), 200)
        .await;
    api.call("GET", &grading, &c.student, Value::Null, 403)
        .await;
    assert!(
        !api.call("GET", &path, &c.student, Value::Null, 200)
            .await
            .to_string()
            .contains("private grade")
    );
    assert_eq!(
        api.call("GET", &grading, &c.teacher, Value::Null, 200)
            .await,
        saved
    );
    api.call(
        "PATCH",
        &format!("{submit}/{sid}"),
        &c.teacher,
        json!({"feedback":"returned","marks":[4,null],"draft_version":saved["version"]}),
        200,
    )
    .await;
    api.call("PUT", &grading, &c.teacher, grade, 409).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM work_drafts")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test]
async fn homework_retention_access_and_corrections(pool: PgPool) {
    let c = class(&pool).await;
    let task = json!({"title":"Essay","instructions":"Write","due_at":4102444800_i64,"student_id":c.student_id});
    let id = c.assign(task, 201).await;
    let api = &c.client;
    let url = c.work("homework", &id, &json!(1));
    let body = json!({"version":0,"content":{"answer":"notes"}});
    api.call("PUT", &url, &c.peer, body.clone(), 404).await;
    let original = api.call("PUT", &url, &c.student, body.clone(), 200).await;
    sqlx::query("UPDATE work_drafts SET saved_at=now()-interval '31 days'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        api.call("GET", &url, &c.student, Value::Null, 200).await,
        Value::Null
    );
    let stored = api.call("PUT", &url, &c.student, body.clone(), 200).await;
    assert_ne!(original["version"], stored["version"]);
    let history = format!("/api/courses/{}/assignments/{id}/attempts", c.course);
    let attempt = api
        .call(
            "POST",
            &history,
            &c.student,
            json!({"attempt":1,"answer":"essay","draft_version":stored["version"]}),
            201,
        )
        .await;
    api.call("PUT", &url, &c.student, body.clone(), 409).await;
    let review = c.work("review", &id, &attempt);
    let review_draft = json!({"version":0,"content":{
        "feedback":"secret","transcript":"","score":"75","revision_requested":true
    }});
    let saved = api
        .call("PUT", &review, &c.teacher, review_draft, 200)
        .await;
    assert!(
        !api.call("GET", &history, &c.student, Value::Null, 200)
            .await
            .to_string()
            .contains("secret")
    );
    let grading = format!("{history}/{attempt}");
    let mut feedback = json!({"feedback":"please revise","revision_requested":true});
    api.call("PATCH", &grading, &c.teacher, feedback.clone(), 409)
        .await;
    feedback["draft_version"] = saved["version"].clone();
    api.call("PATCH", &grading, &c.teacher, feedback, 200).await;
    let correction = c.work("homework", &id, &json!(2));
    api.call("PUT", &correction, &c.student, body.clone(), 200)
        .await;
    api.call("GET", &url, &c.student, Value::Null, 409).await;
    api.call(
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
    api.call("GET", &correction, &c.student, Value::Null, 404)
        .await;
    api.call("PUT", &correction, &c.student, body, 404).await;
}

#[sqlx::test]
async fn timing_is_private_and_never_resets(pool: PgPool) {
    let c = class(&pool).await;
    let api = &c.client;
    let mut timed = paper();
    timed["minutes"] = json!(30);
    let path = c.publish(timed).await;
    let roster = format!("/api/courses/{}/enrollments/{}", c.course, c.student_id);
    let settings = json!({"version":0,"extra_minutes":15});
    api.call("PATCH", &roster, &c.peer, settings.clone(), 403)
        .await;
    api.call("PATCH", &roster, &c.teacher, settings, 200).await;
    for (who, minutes) in [(&c.student, 45), (&c.peer, 30)] {
        let detail = api.call("GET", &path, who, Value::Null, 200).await;
        assert_eq!(detail["paper"]["questions"], json!([]));
        assert_eq!(detail["timing"]["minutes"], minutes);
        assert!(detail["timing"]["deadline"].is_null());
    }
    let id = json!(path.rsplit('/').next().unwrap().parse::<i64>().unwrap());
    let url = c.work("answers", &id, &json!(1));
    api.call("GET", &url, &c.student, Value::Null, 409).await;
    let start = format!("{path}/start");
    api.call("POST", &start, &c.student, Value::Null, 200).await;
    let detail = api.call("GET", &path, &c.student, Value::Null, 200).await;
    let deadline = detail["timing"]["deadline"].as_i64().unwrap();
    assert!(
        (2698..=2700).contains(&(deadline - detail["timing"]["server_time"].as_i64().unwrap()))
    );
    api.call(
        "PATCH",
        &roster,
        &c.teacher,
        json!({"version":1,"extra_minutes":0}),
        200,
    )
    .await;
    assert_eq!(
        api.call("GET", &path, &c.student, Value::Null, 200).await["timing"]["minutes"],
        45
    );
    let save = json!({"version":0,"content":{"answers":["draft",""]}});
    api.call("PUT", &url, &c.student, save.clone(), 200).await;
    api.call("POST", &start, &c.student, Value::Null, 200).await;
    assert_eq!(
        api.call("GET", &path, &c.student, Value::Null, 200).await["timing"]["deadline"],
        deadline
    );
    sqlx::query("UPDATE assessment_starts SET deadline=now()-interval '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    api.call("POST", &start, &c.student, Value::Null, 410).await;
    let list = format!("/api/courses/{}/assessments", c.course);
    assert_eq!(
        api.call("GET", &list, &c.student, Value::Null, 200).await[0]["expired"],
        true
    );
    assert_eq!(
        api.call("GET", &list, &c.peer, Value::Null, 200).await[0]["expired"],
        false
    );
    api.call("GET", &url, &c.student, Value::Null, 410).await;
    api.call("PUT", &url, &c.student, save, 410).await;
    api.call(
        "POST",
        &format!("{path}/submissions"),
        &c.student,
        json!({"answers":["essay","Two"]}),
        410,
    )
    .await;
}

#[sqlx::test]
async fn concurrent_first_save_has_one_winner_and_rejects_malformed_work(pool: PgPool) {
    let c = class(&pool).await;
    let path = c.publish(paper()).await;
    let id = json!(path.rsplit('/').next().unwrap().parse::<i64>().unwrap());
    let url = c.work("answers", &id, &json!(1));
    let api = &c.client;
    for content in [
        json!({"answers":["wrong count"]}),
        json!({"answers":["essay","unlisted choice"]}),
        json!({"answers":["x".repeat(20001),""]}),
        json!({"answers":["",""],"grade":10}),
    ] {
        api.call(
            "PUT",
            &url,
            &c.student,
            json!({"version":0,"content":content}),
            400,
        )
        .await;
    }
    let save = |text: &str| {
        api.request(
            "PUT",
            &url,
            &c.student,
            json!({"version":0,"content":{"answers":[text,""]}}),
        )
    };
    let (a, b) = tokio::join!(save("tab A"), save("tab B"));
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 412]);
    let saved = api.call("GET", &url, &c.student, Value::Null, 200).await;
    let winner = if a.status().is_success() {
        "tab A"
    } else {
        "tab B"
    };
    assert_eq!(saved["content"]["answers"][0], winner);
    sqlx::query("UPDATE courses SET status='completed' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    api.call("GET", &url, &c.student, Value::Null, 409).await;
}
