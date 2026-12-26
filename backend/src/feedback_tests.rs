use super::*;

fn note(source: &Value) -> Value {
    json!({"source":source,"answer":0,"start":5,"end":8,"quote":"bad","category":"Vocabulary","comment":"Try a more precise adjective."})
}

#[sqlx::test]
async fn annotations_stay_private_and_belong_to_one_attempt(pool: PgPool) {
    let c = class(&pool).await;
    let api = &c.client;
    let task=c.assign(json!({"title":"Essay","skill":"writing","due_at":4102444800_i64,"instructions":"Write."}),201).await;
    let path = format!("/api/courses/{}/assignments/{task}/attempts", c.course);
    let id = api
        .call(
            "POST",
            &path,
            &c.student,
            json!({"attempt":1,"answer":"📝 bad and bad"}),
            201,
        )
        .await;
    let review = format!("{path}/{id}");
    let draft = format!("/api/courses/{}/drafts/review/{task}/{id}", c.course);
    let marking = json!({"task2":[6.5,null,7,8],"annotations":[note(&id)]});
    let save = json!({"version":0,"content":{"feedback":"Revise","score":"76","revision_requested":true,"transcript":"","marking":marking}});
    let other = teacher(api, &c.admin, "other@example.com").await;
    api.call("PUT", &draft, &other, save.clone(), 404).await;
    let saved = api.call("PUT", &draft, &c.teacher, save, 200).await;
    assert_eq!(
        api.call("GET", &draft, &c.teacher, Value::Null, 200).await,
        saved
    );
    api.call("GET", &draft, &c.student, Value::Null, 403).await;
    let student = api.call("GET", &path, &c.student, Value::Null, 200).await;
    assert!(student[0]["ielts_feedback"].is_null());
    assert!(!student.to_string().contains("precise"));
    let mut body = json!({"draft_version":saved["version"],"score":76,"feedback":"Revise","revision_requested":true,"marking":marking,"approve_estimates":true});
    api.call("PATCH", &review, &c.teacher, body.clone(), 422)
        .await;
    body["marking"]["task2"][1] = json!(6.5);
    body["approve_estimates"] = json!(false);
    api.call("PATCH", &review, &c.teacher, body.clone(), 422)
        .await;
    body["approve_estimates"] = json!(true);
    let mut blank = body.clone();
    blank["marking"]["annotations"][0]["comment"] = json!("   ");
    api.call("PATCH", &review, &c.teacher, blank, 422).await;
    api.call("PATCH", &review, &other, body.clone(), 404).await;
    for (field, bad) in [
        ("start", json!(1)),
        ("end", json!(900)),
        ("quote", json!("lie")),
        ("category", json!("Unknown")),
        ("answer", json!(1)),
    ] {
        let mut wrong = body.clone();
        wrong["marking"]["annotations"][0][field] = bad;
        api.call("PATCH", &review, &c.teacher, wrong, 400).await;
    }
    let mut overlap = body.clone();
    overlap["marking"]["annotations"] = json!([note(&id), note(&id)]);
    api.call("PATCH", &review, &c.teacher, overlap, 400).await;
    api.call("PATCH", &review, &c.student, body.clone(), 403)
        .await;
    assert_eq!(
        api.call("GET", &draft, &c.teacher, Value::Null, 200).await,
        saved
    );
    api.call("PATCH", &review, &c.teacher, body.clone(), 200)
        .await;
    api.call("PATCH", &review, &c.teacher, body.clone(), 409)
        .await;
    let revision = api
        .call(
            "POST",
            &path,
            &c.student,
            json!({"attempt":2,"answer":"📝 bad and misleading"}),
            201,
        )
        .await;
    body["draft_version"] = json!(0);
    api.call(
        "PATCH",
        &format!("{path}/{revision}"),
        &c.teacher,
        body,
        400,
    )
    .await;
    let history = api.call("GET", &path, &c.student, Value::Null, 200).await;
    assert!(history[0]["ielts_feedback"].is_null());
    assert_eq!(
        history[1]["ielts_feedback"]["marking"]["annotations"][0],
        note(&id)
    );
    assert_eq!(
        history[1]["ielts_feedback"]["estimates"]["task2"],
        json!(7.0)
    );
    assert_eq!(history[1]["score"], 76);
    assert_eq!(
        api.call("GET", &path, &c.peer, Value::Null, 200).await,
        json!([])
    );
}

#[sqlx::test]
async fn weighted_practice_estimates_do_not_replace_course_marks(pool: PgPool) {
    let c = class(&pool).await;
    let api = &c.client;
    let path = c
        .publish(json!({"title":"Mock","kind":"mock_exam","questions":[
        {"skill":"writing","prompt":"Describe","format":"manual","points":10,"rubric":"Task 1"},
        {"skill":"writing","prompt":"Discuss","format":"manual","points":10,"rubric":"Task 2"},
        {"skill":"speaking","prompt":"Talk","format":"manual","points":5,"rubric":"Talk"}]}))
        .await;
    let url = format!("{path}/submissions");
    let id = api
        .call(
            "POST",
            &url,
            &c.student,
            json!({"answers":["📝 bad","Essay","Notes"]}),
            201,
        )
        .await;
    let grading = format!("{url}/{id}");
    let draft = format!(
        "/api/courses/{}/drafts/grade/{}/{id}",
        c.course,
        path.rsplit('/').next().unwrap()
    );
    let marking =
        json!({"task1":[5,5,5,5],"task2":[8,8,8,8],"speaking":[6,7,7,6],"annotations":[note(&id)]});
    let saved=api.call("PUT",&draft,&c.teacher,json!({"version":0,"content":{"feedback":"OK","band":"","marks":[1,2,null],"marking":marking}}),200).await;
    assert!(
        !api.call("GET", &path, &c.student, Value::Null, 200)
            .await
            .to_string()
            .contains("precise")
    );
    let mut grade =
        json!({"draft_version":saved["version"],"feedback":"OK","marks":[1,2,3],"marking":marking});
    api.call("PATCH", &grading, &c.teacher, grade.clone(), 422)
        .await;
    grade["approve_estimates"] = json!(true);
    for bad in [json!(-1), json!(9.5), json!(6.25)] {
        let mut wrong = grade.clone();
        wrong["marking"]["speaking"][1] = bad;
        api.call("PATCH", &grading, &c.teacher, wrong, 400).await;
    }
    let mut wrong = grade.clone();
    wrong["marking"]["annotations"][0]["answer"] = json!(2);
    api.call("PATCH", &grading, &c.teacher, wrong, 400).await;
    api.call("PATCH", &grading, &c.teacher, grade, 200).await;
    let mine = api.call("GET", &path, &c.student, Value::Null, 200).await;
    let result = &mine["submissions"][0];
    assert_eq!(result["score"], 6);
    assert!(result["band"].is_null());
    assert_eq!(
        result["ielts_feedback"]["estimates"],
        json!({"writing":7.0,"task1":5.0,"task2":8.0,"speaking":6.5})
    );
    assert_eq!(
        api.call("GET", &path, &c.peer, Value::Null, 200).await["submissions"],
        json!([])
    );
}
