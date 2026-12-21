use super::*;
use axum::body::{Body, to_bytes};

const WINDOW: &str = "/api/calendar?from=1804000000&to=1806000000";
const MEET: &str = "https://meet.google.com/abc-defg-hij";

pub(super) fn lesson(c: &Class) -> Value {
    json!({"course_id":c.course,"title":"Speaking clinic","kind":"lesson",
        "starts_at":1804431600,"duration_minutes":60,"time_zone":"America/New_York",
        "occurrences":1,"location":"Room 1","notes":"Bring your workbook","reminder_minutes":30})
}

pub(super) async fn create(
    c: &Class,
    token: &str,
    key: &str,
    data: &Value,
    expected: u16,
) -> Value {
    let r = c
        .client
        .raw(
            "POST",
            "/api/calendar",
            token,
            Body::from(data.to_string()),
            Some(("Idempotency-Key", key)),
        )
        .await;
    assert_eq!(r.status(), expected, "{data}");
    if expected != 201 {
        return Value::Null;
    }
    serde_json::from_slice(&to_bytes(r.into_body(), 100).await.unwrap()).unwrap()
}

pub(super) async fn events(c: &Class, token: &str) -> Value {
    c.client.call("GET", WINDOW, token, Value::Null, 200).await["events"].take()
}

#[sqlx::test]
async fn private_calendar_access_and_enrollment_revocation(pool: PgPool) {
    let c = class(&pool).await;
    let other = teacher(&c.client, &c.admin, "other@example.com").await;
    let mut data = lesson(&c);
    c.client.call("GET", WINDOW, "", Value::Null, 401).await;
    create(&c, &c.student, "test", &data, 403).await;
    create(&c, &other, "test", &data, 404).await;
    data["meet_url"] = json!(MEET);
    create(&c, &c.teacher, "test", &data, 400).await;
    data["student_id"] = json!(-1);
    create(&c, &c.teacher, "test", &data, 422).await;
    data["student_id"] = json!(c.student_id);
    for url in [
        "https://meet.google.com.attacker.example/abc-defg-hij",
        "https://meet.google.com/abc-defg-hij?redirect=foo",
        "http://meet.google.com/abc-defg-hij",
        "javascript:alert(1)",
    ] {
        data["meet_url"] = json!(url);
        create(&c, &c.teacher, "test", &data, 400).await;
    }
    data["meet_url"] = json!(MEET);
    data["kind"] = json!("exam");
    create(&c, &c.teacher, "test", &data, 400).await;
    data["kind"] = json!("lesson");
    create(&c, &c.teacher, "test", &data, 201).await;
    let mine = events(&c, &c.student).await;
    assert_eq!(mine[0]["meet_url"], MEET);
    assert!(mine[0]["recipient"].is_null());
    assert_eq!(mine[0]["editable"], false);
    assert_eq!(mine[0]["notes"], "Bring your workbook");
    assert_eq!(mine[0]["reminder_minutes"], 30);
    assert_eq!(events(&c, &c.peer).await, json!([]));
    assert_eq!(events(&c, &other).await, json!([]));
    let path = format!("/api/calendar/{}", mine[0]["id"]);
    let cancel = json!({"action":"cancel","version":0});
    c.client
        .call("PATCH", &path, &c.student, cancel.clone(), 403)
        .await;
    c.client
        .call("PATCH", &path, &other, cancel.clone(), 404)
        .await;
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
    assert_eq!(events(&c, &c.student).await, json!([]));
    c.client.call("PATCH", &path, &c.admin, cancel, 200).await;
    let cancelled = events(&c, &c.teacher).await;
    assert_eq!(cancelled[0]["status"], "cancelled");
    assert!(cancelled[0]["meet_url"].is_null());
}

#[sqlx::test]
async fn weekly_wall_time_retries_and_occurrence_changes(pool: PgPool) {
    let c = class(&pool).await;
    let mut series = lesson(&c);
    series["occurrences"] = json!(3);
    // 02:30 local does not exist on the second Sunday.
    series["starts_at"] = json!(1804404600);
    create(&c, &c.teacher, "series", &series, 422).await;
    assert_eq!(events(&c, &c.student).await, json!([]));
    series["starts_at"] = json!(1804431600);
    let first = create(&c, &c.teacher, "series", &series, 201).await;
    assert_eq!(create(&c, &c.teacher, "series", &series, 201).await, first);
    let mut changed = series.clone();
    changed["title"] = json!("Changed");
    create(&c, &c.teacher, "series", &changed, 409).await;
    let before = events(&c, &c.peer).await;
    assert_eq!(before.as_array().unwrap().len(), 3);
    assert_eq!(before[1]["starts_at"], 1805032800);
    assert_eq!(before[1]["occurrence"], 2);
    let path = format!("/api/calendar/{}", before[1]["id"]);
    let edit =
        json!({"action":"reschedule","version":0,"starts_at":1805068800,"duration_minutes":30});
    c.client
        .call("PATCH", &path, &c.teacher, edit.clone(), 200)
        .await;
    c.client.call("PATCH", &path, &c.teacher, edit, 409).await;
    let after = events(&c, &c.student).await;
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);
    assert_eq!(after[1]["status"], "rescheduled");
    assert_eq!(after[1]["ends_at"], 1805070600);
    let complete = json!({"version":1,"action":"complete"});
    let cancel = json!({"version":1,"action":"cancel"});
    let (a, b) = tokio::join!(
        c.client.request("PATCH", &path, &c.teacher, complete),
        c.client.request("PATCH", &path, &c.admin, cancel)
    );
    let mut codes = [a.status().as_u16(), b.status().as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    c.client
        .call(
            "PATCH",
            &path,
            &c.teacher,
            json!({"version":2,"action":"cancel"}),
            409,
        )
        .await;
    assert_eq!(events(&c, &c.student).await[1]["version"], 2);
    let edge = c
        .client
        .call(
            "GET",
            "/api/calendar?from=1804435200&to=1805068800",
            &c.student,
            Value::Null,
            200,
        )
        .await;
    assert_eq!(edge["events"], json!([]));
}

#[sqlx::test]
async fn deadlines_follow_assignment_audiences_and_course_status(pool: PgPool) {
    let c = class(&pool).await;
    let mut data = lesson(&c);
    for kind in [
        "exam",
        "mock_exam",
        "homework",
        "break",
        "availability",
        "activity",
    ] {
        data["kind"] = json!(kind);
        create(&c, &c.admin, &kind.replace("_", "-"), &data, 201).await;
    }
    for (key, recipient) in [("class", None), ("private", Some(c.student_id))] {
        let body = json!({"title":key,"student_id":recipient,"instructions":"Private details","due_at":1804500000});
        let r = c
            .client
            .raw(
                "POST",
                &format!("/api/courses/{}/assignments", c.course),
                &c.teacher,
                Body::from(body.to_string()),
                Some(("Idempotency-Key", key)),
            )
            .await;
        assert_eq!(r.status(), 201);
    }
    let mine = events(&c, &c.student).await;
    assert_eq!(mine.as_array().unwrap().len(), 8);
    assert_eq!(mine[6]["kind"], "assignment");
    assert_eq!(mine[6]["editable"], false);
    assert!(mine[6]["id"].as_i64().unwrap() < 0);
    assert!(!mine.to_string().contains("Private details"));
    let peer = events(&c, &c.peer).await;
    assert_eq!(peer.as_array().unwrap().len(), 7);
    assert_eq!(peer[6]["title"], "class");
    assert_eq!(events(&c, &c.admin).await.as_array().unwrap().len(), 6);
    assert_eq!(events(&c, &c.teacher).await.as_array().unwrap().len(), 8);
    let class_id = -peer[6]["id"].as_i64().unwrap();
    let path = format!("/api/courses/{}/assignments/{class_id}/attempts", c.course);
    c.client
        .call(
            "POST",
            &path,
            &c.peer,
            json!({"attempt":1,"answer":"Done"}),
            201,
        )
        .await;
    assert!(events(&c, &c.peer).await[6]["reminder_minutes"].is_null());
    let unfinished = events(&c, &c.student).await;
    assert_eq!(unfinished[6]["reminder_minutes"], 1440);
    sqlx::query("UPDATE assignments SET due_at=to_timestamp(1806000000)")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(events(&c, &c.student).await.as_array().unwrap().len(), 6);
    sqlx::query("UPDATE courses SET status='completed' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(events(&c, &c.teacher).await[0]["editable"], false);
    create(&c, &c.teacher, "another", &data, 404).await;
    sqlx::query("UPDATE courses SET status='archived' WHERE id=$1")
        .bind(c.course)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(events(&c, &c.student).await, json!([]));
    c.client
        .call(
            "GET",
            "/api/calendar?from=2&to=1",
            &c.student,
            Value::Null,
            400,
        )
        .await;
}

#[sqlx::test]
async fn invalid_schedules_and_concurrent_creation(pool: PgPool) {
    let c = class(&pool).await;
    let mut fields = lesson(&c);
    for (name, value) in [
        ("duration_minutes", json!(0)),
        ("duration_minutes", json!(1441)),
        ("occurrences", json!(0)),
        ("occurrences", json!(105)),
        ("starts_at", json!(i64::MAX)),
        ("title", json!("   ")),
        ("kind", json!("assignment")),
        ("time_zone", json!("Unknown/Zone")),
        ("reminder_minutes", json!(-5)),
    ] {
        let mut invalid = fields.clone();
        invalid[name] = value;
        create(&c, &c.teacher, "one", &invalid, 400).await;
    }
    fields["occurrences"] = json!(2);
    let (a, b) = tokio::join!(
        create(&c, &c.teacher, "one", &fields, 201),
        create(&c, &c.teacher, "one", &fields, 201)
    );
    assert_eq!(a, b);
    assert_eq!(events(&c, &c.student).await.as_array().unwrap().len(), 2);
}
