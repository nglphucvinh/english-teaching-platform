use super::*;
use axum::body::{Body, to_bytes};

impl Class {
    fn assessments(&self) -> String {
        format!("/api/courses/{}/assessments", self.course)
    }
    async fn draft(&self, paper: Value, code: u16) -> String {
        let response = self
            .client
            .raw(
                "POST",
                &self.assessments(),
                &self.teacher,
                Body::from(paper.to_string()),
                Some(("Idempotency-Key", "draft")),
            )
            .await;
        assert_eq!(response.status(), code);
        if code != 201 {
            return String::new();
        }
        let id: i64 =
            serde_json::from_slice(&to_bytes(response.into_body(), 200).await.unwrap()).unwrap();
        format!("{}/{id}", self.assessments())
    }
    pub(super) async fn publish(&self, paper: Value) -> String {
        let path = self.draft(paper, 201).await;
        self.client
            .call(
                "PATCH",
                &path,
                &self.teacher,
                json!({"action":"publish","version":0}),
                200,
            )
            .await;
        path
    }
}

fn quiz() -> Value {
    json!({"title":"Practice","kind":"quiz","questions":[
        {"skill":"reading","format":"choice","prompt":"Which city?","options":["Rome","Paris"],"correct":"Paris","points":2},
        {"skill":"listening","format":"short","prompt":"What colour?","correct":"green","points":1}
    ]})
}

#[sqlx::test]
async fn publication_freezes_valid_draft_and_hides_keys(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let list = c.assessments();
    for (user, status) in [("", 401), (&c.admin, 403), (&other, 404)] {
        c.client.call("GET", &list, user, Value::Null, status).await;
    }
    c.client.call("POST", &list, &c.student, quiz(), 403).await;
    c.client.call("POST", &list, &c.teacher, quiz(), 400).await;
    for (field, value) in [
        ("skill", json!("writing")),
        ("skill", json!("speaking")),
        ("correct", json!("Madrid")),
        ("points", json!(0)),
        ("options", json!(["Paris", "PARIS"])),
    ] {
        let mut bad = quiz();
        bad["questions"][0][field] = value;
        c.draft(bad, 400).await;
    }
    let path = c.draft(quiz(), 201).await;
    assert_eq!(path, c.draft(quiz(), 201).await);
    let mut edited = quiz();
    edited["kind"] = json!("exam");
    c.draft(edited.clone(), 409).await;
    assert_eq!(
        c.client
            .call("GET", &list, &c.student, Value::Null, 200)
            .await,
        json!([])
    );
    c.client
        .call("GET", &path, &c.student, Value::Null, 404)
        .await;
    c.client
        .call(
            "POST",
            &format!("{path}/submissions"),
            &c.student,
            json!({"answers":[]}),
            404,
        )
        .await;
    let publish = json!({"action":"publish","version":1});
    c.client
        .call("PATCH", &path, &c.student, publish.clone(), 403)
        .await;
    c.client
        .call("PATCH", &path, &other, publish.clone(), 404)
        .await;
    c.client
        .call(
            "PATCH",
            &path,
            &c.teacher,
            json!({"action":"edit","version":0,"paper":edited}),
            200,
        )
        .await;
    c.client
        .call(
            "PATCH",
            &path,
            &c.teacher,
            json!({"action":"publish","version":0}),
            409,
        )
        .await;
    c.client
        .call("PATCH", &path, &c.teacher, publish, 200)
        .await;
    c.client
        .call(
            "PATCH",
            &path,
            &c.teacher,
            json!({"action":"edit","version":2,"paper":quiz()}),
            409,
        )
        .await;
    let visible = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert_eq!(visible["paper"]["kind"], "exam");
    assert!(!visible.to_string().contains("correct"));
    assert!(!visible.to_string().contains("green"));
    assert_eq!(
        c.client
            .call("GET", &path, &c.teacher, Value::Null, 200)
            .await["paper"]["questions"][1]["correct"],
        "green"
    );
}

#[sqlx::test]
async fn objective_scores_single_submission_and_enrollment(pool: PgPool) {
    let c = class(&pool).await;
    let path = c.publish(quiz()).await;
    let url = format!("{path}/submissions");
    let answers = json!({"answers":["Rome"," Green "]});
    for bad in [json!([]), json!(["Berlin", "yes"]), json!(["Rome", " "])] {
        c.client
            .call("POST", &url, &c.student, json!({"answers":bad}), 400)
            .await;
    }
    c.client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"answers":["Rome","Green"],"score":3}),
            422,
        )
        .await;
    c.client
        .call("POST", &url, &c.teacher, answers.clone(), 403)
        .await;
    let send = || {
        c.client
            .call("POST", &url, &c.student, answers.clone(), 201)
    };
    let (a, b) = tokio::join!(send(), send());
    assert_eq!(a, b);
    let other = json!({"answers":["Paris","red"]});
    c.client
        .call("POST", &url, &c.student, other.clone(), 409)
        .await;
    c.client.call("POST", &url, &c.peer, other, 201).await;
    let mine = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert_eq!(mine["submissions"].as_array().unwrap().len(), 1);
    assert_eq!(mine["submissions"][0]["marks"], json!([0, 1]));
    assert_eq!(mine["submissions"][0]["score"], 1);
    assert!(mine["submissions"][0]["student"].is_null());
    assert_eq!(
        c.client
            .call("GET", &c.assessments(), &c.peer, Value::Null, 200)
            .await[0]["score"],
        2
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
        .call("GET", &path, &c.student, Value::Null, 404)
        .await;
    c.client.call("POST", &url, &c.student, answers, 404).await;
    assert_eq!(
        c.client
            .call("GET", &path, &c.teacher, Value::Null, 200)
            .await["submissions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    sqlx::query("UPDATE courses SET status='completed' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    c.client.call("GET", &path, &c.peer, Value::Null, 200).await;
    c.client
        .call(
            "POST",
            &url,
            &c.peer,
            json!({"answers":["Paris","red"]}),
            409,
        )
        .await;
    sqlx::query("UPDATE courses SET status='archived' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    c.client.call("GET", &path, &c.peer, Value::Null, 404).await;
}

#[sqlx::test]
async fn rubric_grading_preserves_automatic_marks_and_private_feedback(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let mut paper = quiz();
    paper["kind"] = json!("mock_exam");
    for skill in ["writing", "speaking"] {
        paper["questions"].as_array_mut().unwrap().push(json!({"skill":skill,"format":"manual","prompt":"Describe your city","points":5,"rubric":"Fluency and structure"}));
    }
    let mut bad = paper.clone();
    bad["questions"][3]["rubric"] = json!(" ");
    c.draft(bad, 400).await;
    let path = c.publish(paper).await;
    let url = format!("{path}/submissions");
    let id = c
        .client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"answers":["Paris","green","Essay","Presented in class"]}),
            201,
        )
        .await;
    let grade_url = format!("{url}/{id}");
    let detail = c
        .client
        .call("GET", &path, &c.teacher, Value::Null, 200)
        .await;
    let work = &detail["submissions"][0];
    assert_eq!(work["marks"], json!([2, 1, null, null]));
    assert!(work["score"].is_null());
    assert_eq!(
        c.client
            .call("GET", &c.assessments(), &c.teacher, Value::Null, 200)
            .await[0]["pending"],
        1
    );
    let grade = json!({"marks":[null,null,4,3],"feedback":"Good examples","band":6.5});
    for (user, code) in [(&c.peer, 403), (&other, 404)] {
        c.client
            .call("PATCH", &grade_url, user, grade.clone(), code)
            .await;
    }
    for (field, value) in [
        ("marks", json!([null, null, 4, null])),
        ("marks", json!([0, null, 4, 3])),
        ("marks", json!([null, null, 4, 6])),
        ("band", json!(6.1)),
        ("feedback", json!(" ")),
    ] {
        let mut invalid = grade.clone();
        invalid[field] = value;
        c.client
            .call("PATCH", &grade_url, &c.teacher, invalid, 400)
            .await;
    }
    let save = || {
        c.client
            .request("PATCH", &grade_url, &c.teacher, grade.clone())
    };
    let (a, b) = tokio::join!(save(), save());
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let mine = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    assert!(!mine.to_string().contains("correct"));
    let result = &mine["submissions"][0];
    assert_eq!(result["marks"], json!([2, 1, 4, 3]));
    assert_eq!(result["score"], 10);
    assert_eq!(result["band"], "6.5");
    assert_eq!(result["feedback"], "Good examples");
    assert_eq!(
        c.client.call("GET", &path, &c.peer, Value::Null, 200).await["submissions"],
        json!([])
    );
    assert_eq!(
        c.client
            .call("GET", &c.assessments(), &c.teacher, Value::Null, 200)
            .await[0]["pending"],
        0
    );
}

#[sqlx::test]
async fn feedback_on_automatic_quiz_preserves_zero_score(pool: PgPool) {
    let c = class(&pool).await;
    let path = c.publish(quiz()).await;
    let url = format!("{path}/submissions");
    let id = c
        .client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"answers":["Rome","red"]}),
            201,
        )
        .await;
    let list = c
        .client
        .call("GET", &c.assessments(), &c.student, Value::Null, 200)
        .await;
    assert_eq!(list[0]["score"], 0);
    c.client
        .call(
            "PATCH",
            &format!("{url}/{id}"),
            &c.teacher,
            json!({"marks":[null,null],"feedback":"Practise this again."}),
            200,
        )
        .await;
    let detail = c
        .client
        .call("GET", &path, &c.student, Value::Null, 200)
        .await;
    let result = &detail["submissions"][0];
    assert_eq!(result["score"], 0);
    assert_eq!(result["marks"], json!([0, 0]));
    assert!(result["band"].is_null());
    assert_eq!(result["feedback"], "Practise this again.");
}
