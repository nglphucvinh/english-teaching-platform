use super::*;

const TEACHER: &str = "/api/teacher/dashboard";
const STUDENT: &str = "/api/student/dashboard";
const COMMENTS: &str = "/api/teacher/comments";

impl Class {
    async fn dashboard(&self, teacher: bool) -> Value {
        let (url, token) = if teacher {
            (TEACHER, &self.teacher)
        } else {
            (STUDENT, &self.student)
        };
        self.client.call("GET", url, token, Value::Null, 200).await
    }
}

#[sqlx::test]
async fn queue_tracks_corrections_and_private_comments(pool: PgPool) {
    let c = class(&pool).await;
    let api = &c.client;
    let other = teacher(api, &c.admin, "second@example.com").await;
    api.call("GET", TEACHER, &c.student, Value::Null, 403).await;
    api.call("GET", STUDENT, &c.teacher, Value::Null, 403).await;
    let body = json!({"body":"private snippet"});
    api.call("POST", COMMENTS, &c.student, body.clone(), 403)
        .await;
    let comment = api
        .call("POST", COMMENTS, &c.teacher, body.clone(), 200)
        .await;
    assert_eq!(
        api.call("POST", COMMENTS, &c.teacher, body, 200).await,
        comment
    );
    let delete = format!("{COMMENTS}/{comment}");
    api.call("DELETE", &delete, &other, Value::Null, 404).await;
    assert_eq!(
        c.dashboard(true).await["comments"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let task = json!({"title":"Essay","instructions":"Write","student_id":c.student_id,
        "skill":"writing","due_at":4102444800_i64});
    let id = c.assign(task.clone(), 201).await;
    let mut changed = task;
    changed["skill"] = json!("reading");
    c.assign(changed, 409).await;
    sqlx::query("UPDATE assignments SET due_at=now()-interval '1 day'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(c.dashboard(true).await["work"][0]["kind"], "Overdue");
    assert_eq!(
        api.call("GET", STUDENT, &c.peer, Value::Null, 200).await["activities"],
        json!([])
    );
    assert_eq!(c.dashboard(false).await["activities"][0]["item"], id);
    let path = format!("/api/courses/{}/assignments/{id}/attempts", c.course);
    for attempt in 1..=2 {
        let sid = api
            .call(
                "POST",
                &path,
                &c.student,
                json!({"attempt":attempt,"answer":"My text"}),
                201,
            )
            .await;
        let dashboard = c.dashboard(true).await;
        let rows = dashboard["work"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["submission"], sid);
        assert_eq!(rows[0]["skills"], json!(["writing"]));
        assert_eq!(
            rows[0]["kind"],
            if attempt == 1 {
                "Assignment"
            } else {
                "Correction"
            }
        );
        let private = api.call("GET", TEACHER, &other, Value::Null, 200).await;
        assert_eq!(private["work"], json!([]));
        assert_eq!(private["comments"], json!([]));
        let saved=api.call("PUT",&format!("/api/courses/{}/drafts/review/{id}/{sid}",c.course),
            &c.teacher,json!({"version":0,"content":{"feedback":"private draft","score":"","revision_requested":false,"transcript":""}}),200).await;
        let student = c.dashboard(false).await;
        assert!(!student.to_string().contains("private"));
        assert!(
            student["activities"]
                .as_array()
                .unwrap()
                .iter()
                .all(|a| a["feedback"].is_string())
        );
        api.call("PATCH",&format!("{path}/{sid}"),&c.teacher,
            json!({"feedback":"Returned","revision_requested":attempt==1,"draft_version":saved["version"]}),200).await;
        if attempt == 1 {
            let work = c.dashboard(true).await;
            assert_eq!(work["work"][0]["kind"], "Awaiting correction");
            assert!(work["work"][0]["submission"].is_null());
            assert_eq!(
                c.dashboard(false).await["activities"][0]["correction"],
                true
            );
        }
    }
    assert_eq!(c.dashboard(true).await["work"], json!([]));
    assert_eq!(
        c.dashboard(false).await["activities"][0]["feedback"],
        "Returned"
    );
    api.call("DELETE", &delete, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(c.dashboard(true).await["comments"], json!([]));
    sqlx::query("UPDATE enrollments SET status='paused'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(c.dashboard(false).await["activities"], json!([]));
}

#[sqlx::test]
async fn queue_combines_courses_and_only_counts_manual_grading(pool: PgPool) {
    let mut c = class(&pool).await;
    let first = c.course;
    let id = c
        .assign(
            json!({"title":"Read","instructions":"Discuss","due_at":4102444800_i64}),
            201,
        )
        .await;
    let attempts = format!("/api/courses/{first}/assignments/{id}/attempts");
    let homework = c
        .client
        .call(
            "POST",
            &attempts,
            &c.student,
            json!({"attempt":1,"answer":"Done"}),
            201,
        )
        .await;
    let mut fields = fields();
    fields["title"] = json!("Mock exams");
    c.course = c
        .client
        .call("POST", COURSES, &c.teacher, fields, 201)
        .await["id"]
        .as_i64()
        .unwrap();
    let api = &c.client;
    api.call(
        "POST",
        &format!("/api/courses/{}/enrollments", c.course),
        &c.teacher,
        json!({"email":"student@example.com"}),
        200,
    )
    .await;
    api.call(
        "PATCH",
        &format!("{COURSES}/{}", c.course),
        &c.teacher,
        json!({"action":"activate","version":0}),
        200,
    )
    .await;
    let path=c.publish(json!({"title":"Mixed","kind":"exam","minutes":30,"questions":[
        {"skill":"writing","format":"manual","prompt":"Discuss","points":5,"rubric":"Clarity"},
        {"skill":"reading","format":"short","prompt":"City","correct":"Paris","points":2}
    ]})).await;
    let student = c.dashboard(false).await;
    assert_eq!(student["activities"][0]["title"], "Mixed");
    assert!(!student.to_string().contains("Paris"));
    api.call("POST", &format!("{path}/start"), &c.student, json!({}), 200)
        .await;
    assert!(c.dashboard(false).await["activities"][0]["happened_at"].is_number());
    let sid = api
        .call(
            "POST",
            &format!("{path}/submissions"),
            &c.student,
            json!({"answers":["Essay","Paris"]}),
            201,
        )
        .await;
    let queue = c.dashboard(true).await;
    let rows = queue["work"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["course_id"], first);
    assert_eq!(rows[1]["course_id"], c.course);
    assert_eq!(rows[1]["skills"], json!(["reading", "writing"]));
    api.call(
        "PATCH",
        &format!("{path}/submissions/{sid}"),
        &c.teacher,
        json!({"marks":[4,null],"feedback":"Excellent"}),
        200,
    )
    .await;
    assert_eq!(c.dashboard(true).await["work"].as_array().unwrap().len(), 1);
    assert_eq!(
        c.dashboard(false).await["activities"][0]["feedback"],
        "Excellent"
    );
    api.call(
        "PATCH",
        &format!("{attempts}/{homework}"),
        &c.teacher,
        json!({"feedback":"Most recent","revision_requested":false}),
        200,
    )
    .await;
    let recent = c.dashboard(false).await;
    assert_eq!(recent["activities"][0]["feedback"], "Most recent");
    assert_eq!(recent["activities"][1]["feedback"], "Excellent");
    sqlx::query("UPDATE courses SET status='archived'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(c.dashboard(true).await["work"], json!([]));
    assert_eq!(c.dashboard(false).await["activities"], json!([]));
}

#[sqlx::test]
async fn student_dashboard_excludes_expired_and_auto_marked_work(pool: PgPool) {
    let c = class(&pool).await;
    let path = c
        .publish(
            json!({"title":"Timed","kind":"quiz","minutes":5,"questions":[
                {"skill":"reading","format":"short","prompt":"Where?","correct":"Rome","points":2}
            ]}),
        )
        .await;
    let api = &c.client;
    for student in [&c.student, &c.peer] {
        api.call("POST", &format!("{path}/start"), student, Value::Null, 200)
            .await;
    }
    api.call(
        "POST",
        &format!("{path}/submissions"),
        &c.peer,
        json!({"answers":["Rome"]}),
        201,
    )
    .await;
    assert_eq!(c.dashboard(true).await["work"], json!([]));
    assert_eq!(
        api.call("GET", STUDENT, &c.peer, Value::Null, 200).await["activities"],
        json!([])
    );
    assert_eq!(
        c.dashboard(false).await["activities"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    sqlx::query("UPDATE assessment_starts SET deadline=now()-interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(c.dashboard(false).await["activities"], json!([]));
}
