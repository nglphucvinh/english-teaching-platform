use super::*;
use calendar_tests::{create, events, lesson};

impl Class {
    fn progress(&self) -> String {
        format!("/api/courses/{}/progress", self.course)
    }
    async fn report(&self, user: &str) -> Value {
        self.client
            .call("GET", &self.progress(), user, Value::Null, 200)
            .await
    }
    async fn remove_student(&self) {
        self.client
            .call(
                "DELETE",
                &format!(
                    "/api/courses/{}/enrollments/{}?version=0",
                    self.course, self.student_id
                ),
                &self.teacher,
                Value::Null,
                200,
            )
            .await;
    }
}

fn mark(student: &Value, status: &str) -> Value {
    json!({"student_id":student["student_id"],"enrollment_version":student["enrollment_version"],"status":status})
}

#[sqlx::test]
async fn attendance_is_atomic_versioned_and_scoped_to_one_occurrence(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "another@example.com").await;
    let mut data = lesson(&c);
    data["occurrences"] = json!(2);
    create(&c, &c.teacher, "weekly", &data, 201).await;
    let week = events(&c, &c.teacher).await;
    let event = format!("/api/calendar/{}", week[0]["id"]);
    let url = format!("{event}/attendance");
    c.client
        .call("GET", &url, &c.teacher, Value::Null, 404)
        .await;
    c.client
        .call(
            "PATCH",
            &event,
            &c.teacher,
            json!({"action":"complete","version":0}),
            200,
        )
        .await;
    assert_eq!(
        events(&c, &c.teacher).await[0]["attendance_available"],
        true
    );
    assert_eq!(
        events(&c, &c.student).await[0]["attendance_available"],
        false
    );
    for (user, code) in [("", 401), (&c.student, 403), (&other, 404)] {
        c.client.call("GET", &url, user, Value::Null, code).await;
    }
    let roster = c.client.call("GET", &url, &c.admin, Value::Null, 200).await;
    let rows = roster["students"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let first = mark(&rows[0], "absent");
    let second = mark(&rows[1], "late");
    for (invalid, code) in [
        (first.clone(), 409),
        (mark(&rows[1], "cancelled_by_teacher"), 400),
    ] {
        c.client
            .call(
                "PATCH",
                &url,
                &c.teacher,
                json!({"version":1,"entries":[first,invalid]}),
                code,
            )
            .await;
        assert_eq!(c.report(&c.peer).await[0]["attendance"], json!([]));
    }
    let batch = json!({"version":1,"entries":[first,second]});
    c.client
        .call("PATCH", &url, &c.student, batch.clone(), 403)
        .await;
    let (a, b) = tokio::join!(
        c.client.request("PATCH", &url, &c.teacher, batch.clone()),
        c.client.request("PATCH", &url, &c.admin, batch)
    );
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let mine = c.report(&c.student).await;
    assert_eq!(mine[0]["attendance"].as_array().unwrap().len(), 1);
    assert_eq!(mine[0]["attendance"][0]["status"], "late");
    assert_eq!(
        c.report(&c.peer).await[0]["attendance"][0]["status"],
        "absent"
    );
    c.client
        .call(
            "PATCH",
            &url,
            &c.admin,
            json!({"version":2,"entries":[mark(&rows[1],"excused"),mark(&rows[0],"unmarked")]}),
            200,
        )
        .await;
    assert_eq!(c.report(&c.peer).await[0]["attendance"], json!([]));
    assert_eq!(
        c.report(&c.student).await[0]["attendance"][0]["status"],
        "excused"
    );
    c.remove_student().await;
    c.client
        .call(
            "PATCH",
            &url,
            &c.teacher,
            json!({"version":3,"entries":[second]}),
            409,
        )
        .await;
    c.client
        .call("GET", &c.progress(), &c.student, Value::Null, 404)
        .await;
    assert_eq!(c.report(&c.teacher).await.as_array().unwrap().len(), 1);
    c.client
        .call(
            "POST",
            &format!("/api/courses/{}/enrollments", c.course),
            &c.teacher,
            json!({"email":"student@example.com"}),
            200,
        )
        .await;
    c.client
        .call(
            "PATCH",
            &url,
            &c.teacher,
            json!({"version":3,"entries":[second]}),
            409,
        )
        .await;
}

#[sqlx::test]
async fn cancelled_private_session_restricts_audience_and_marks(pool: PgPool) {
    let c = class(&pool).await;
    let mut data = lesson(&c);
    data["student_id"] = json!(c.student_id);
    create(&c, &c.admin, "private", &data, 201).await;
    let url = format!("/api/calendar/{}", events(&c, &c.teacher).await[0]["id"]);
    c.client
        .call(
            "PATCH",
            &url,
            &c.admin,
            json!({"action":"cancel","version":0}),
            200,
        )
        .await;
    let path = format!("{url}/attendance");
    let register = c
        .client
        .call("GET", &path, &c.teacher, Value::Null, 200)
        .await;
    assert_eq!(register["students"].as_array().unwrap().len(), 1);
    let student = &register["students"][0];
    assert_eq!(student["student_id"], c.student_id);
    let mut forged = mark(student, "cancelled_by_student");
    forged["student_id"] = c.report(&c.peer).await[0]["student_id"].clone();
    c.client
        .call(
            "PATCH",
            &path,
            &c.admin,
            json!({"version":1,"entries":[forged]}),
            409,
        )
        .await;
    for (status, version, code) in [
        ("present", 1, 400),
        ("cancelled_by_teacher", 1, 200),
        ("cancelled_by_student", 2, 200),
    ] {
        c.client
            .call(
                "PATCH",
                &path,
                &c.admin,
                json!({"version":version,"entries":[mark(student,status)]}),
                code,
            )
            .await;
    }
    assert_eq!(
        c.report(&c.student).await[0]["attendance"][0]["status"],
        "cancelled_by_student"
    );
    assert_eq!(c.report(&c.peer).await[0]["attendance"], json!([]));
}

#[sqlx::test]
async fn students_track_published_lessons_privately(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "another@example.com").await;
    let ids: Vec<i64> = sqlx::query_scalar(
        "INSERT INTO lessons(course_id,lesson_number,title,status)
        VALUES ($1,1,'Reading','published'),($1,2,'Hidden','draft') RETURNING id",
    )
    .bind(c.course)
    .fetch_all(&pool)
    .await
    .unwrap();
    let path = format!("{}/lessons/{}", c.progress(), ids[0]);
    let update = json!({"version":0,"completed":true,"vocabulary":"cohesion"});
    c.client
        .call("GET", &c.progress(), &c.admin, Value::Null, 403)
        .await;
    c.client
        .call("GET", &c.progress(), &other, Value::Null, 404)
        .await;
    c.client
        .call("PATCH", &path, &c.teacher, update.clone(), 403)
        .await;
    c.client
        .call(
            "PATCH",
            &format!("{}/lessons/{}", c.progress(), ids[1]),
            &c.student,
            update.clone(),
            404,
        )
        .await;
    c.client
        .call("PATCH", &path, &c.student, update.clone(), 200)
        .await;
    c.client
        .call("PATCH", &path, &c.student, update.clone(), 409)
        .await;
    let mine = c.report(&c.student).await;
    assert_eq!(mine.as_array().unwrap().len(), 1);
    assert_eq!(mine[0]["lessons"].as_array().unwrap().len(), 1);
    assert_eq!(mine[0]["lessons"][0]["vocabulary"], "cohesion");
    assert_eq!(mine[0]["lessons"][0]["completed"], true);
    assert_eq!(c.report(&c.peer).await[0]["lessons"][0]["completed"], false);
    let class = c.report(&c.teacher).await;
    assert!(!class.to_string().contains("cohesion"));
    assert_eq!(class[1]["lessons"][0]["completed"], true);
    sqlx::query("UPDATE courses SET status='completed' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(c.report(&c.student).await, mine);
    c.client.call("PATCH", &path, &c.student, update, 409).await;
    sqlx::query("UPDATE courses SET status='archived' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    c.client
        .call("GET", &c.progress(), &c.student, Value::Null, 404)
        .await;
}

#[sqlx::test]
async fn reports_use_latest_attempt_private_assignments_and_final_marks(pool: PgPool) {
    let c = class(&pool).await;
    let task=c.assign(json!({"title":"Essay","instructions":"Write","student_id":c.student_id,"due_at":4102444800_i64}),201).await;
    let url = format!("/api/courses/{}/assignments/{task}/attempts", c.course);
    let first = c
        .client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"attempt":1,"answer":"first"}),
            201,
        )
        .await;
    c.client
        .call(
            "PATCH",
            &format!("{url}/{first}"),
            &c.teacher,
            json!({"feedback":"Revise","revision_requested":true,"score":30}),
            200,
        )
        .await;
    sqlx::query("UPDATE assignments SET due_at=NOW()-INTERVAL '1 day'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        c.report(&c.student).await[0]["homework"][0]["overdue"],
        true
    );
    c.client
        .call(
            "POST",
            &url,
            &c.student,
            json!({"attempt":2,"answer":"updated"}),
            201,
        )
        .await;
    let paper = json!({"kind":"exam","title":"Final","questions":[
        {"format":"short","prompt":"Where?","skill":"reading","correct":"privatekey","points":3},
        {"format":"manual","prompt":"Write","skill":"writing","rubric":"accuracy","points":5}
    ]});
    let path = c.publish(paper).await;
    let submit = format!("{path}/submissions");
    let id = c
        .client
        .call(
            "POST",
            &submit,
            &c.student,
            json!({"answers":["privatekey","Private essay"]}),
            201,
        )
        .await;
    let pending = c.report(&c.student).await;
    assert_eq!(pending[0]["assessments"][0]["questions"], json!([]));
    assert_eq!(pending[0]["homework"].as_array().unwrap().len(), 1);
    assert_eq!(pending[0]["homework"][0]["overdue"], false);
    assert!(pending[0]["homework"][0]["score"].is_null());
    c.client
        .call(
            "PATCH",
            &format!("{submit}/{id}"),
            &c.teacher,
            json!({"marks":[null,4],"feedback":"Well done","band":7.5}),
            200,
        )
        .await;
    let mine = c.report(&c.student).await;
    let grade = &mine[0]["assessments"][0];
    assert_eq!(grade["score"], 7);
    assert_eq!(grade["questions"][1]["mark"], 4);
    assert_eq!(grade["questions"][0]["skill"], "reading");
    assert_eq!(grade["band"], "7.5");
    assert_eq!(grade["feedback"], "Well done");
    assert!(!mine.to_string().contains("privatekey"));
    assert!(!mine.to_string().contains("Private essay"));
    let peer = c.report(&c.peer).await;
    assert_eq!(peer[0]["homework"], json!([]));
    assert!(peer[0]["assessments"][0]["score"].is_null());
}
