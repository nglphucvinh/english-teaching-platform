use super::*;
use accounts::{database_error, lock_session};
use serde_json::Value;
use sqlx::types::Json as DbJson;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    objectives: String,
    lessons: Vec<lessons::Fields>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Submission {
    title: String,
    description: String,
    duration_months: i32,
    plan: Plan,
}

fn required(text: &str, limit: usize) -> Result<&str, StatusCode> {
    if text.trim().is_empty() || text.contains('\0') || text.chars().count() > limit {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(text.trim())
}

impl Submission {
    fn validate(&self) -> Result<(), StatusCode> {
        required(&self.title, 200)?;
        required(&self.description, 4000)?;
        if self.duration_months < 1 {
            return Err(StatusCode::BAD_REQUEST);
        }
        self.plan.validate()
    }
}

impl Plan {
    fn validate(&self) -> Result<(), StatusCode> {
        required(&self.objectives, 4000)?;
        if !(1..=200).contains(&self.lessons.len()) {
            return Err(StatusCode::BAD_REQUEST);
        }
        for lesson in &self.lessons {
            lesson.validate()?;
        }
        Ok(())
    }
}

// Older rows may have arbitrary JSON (including the original {} default).
// Keep that JSON in the review history and return an editable empty outline
// until the author supplies a valid plan.
#[derive(Serialize)]
#[serde(transparent)]
struct StoredPlan {
    fields: Plan,
}

impl<'de> Deserialize<'de> for StoredPlan {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let fields = serde_json::from_value::<Plan>(value)
            .ok()
            .filter(|plan| plan.validate().is_ok())
            .unwrap_or_default();
        Ok(Self { fields })
    }
}

#[derive(Serialize, FromRow)]
struct Proposal {
    id: i64,
    version: i64,
    teacher: String,
    title: String,
    description: String,
    duration_months: i32,
    #[sqlx(json)]
    plan: StoredPlan,
    status: String,
    review_notes: Option<String>,
    curriculum_id: Option<i64>,
    published: bool,
}

#[derive(Serialize, FromRow)]
struct Curriculum {
    id: i64,
    title: String,
    description: String,
    duration_months: i32,
    plan: Value,
}

#[derive(Serialize)]
pub(super) struct Workspace {
    proposals: Vec<Proposal>,
    library: Vec<Curriculum>,
}

pub(super) async fn workspace(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
) -> Result<Json<Workspace>, StatusCode> {
    let admin = user.role == "admin";
    if !admin {
        require_role(&user, "teacher")?;
    }
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let proposals = sqlx::query_as(
        "SELECT p.id, p.version, u.display_name AS teacher, p.title, p.description,
                p.duration_months, p.proposal_data AS plan, p.status, p.review_notes,
                c.id AS curriculum_id, COALESCE(c.status='published', false) AS published
         FROM curriculum_proposals p JOIN app_users u ON u.id=p.teacher_id
         LEFT JOIN curricula c ON c.source_proposal_id=p.id
         WHERE ($1 OR p.teacher_id=$2) AND p.status IN ('submitted','revision_requested','approved')
         ORDER BY p.updated_at DESC, p.id DESC",
    )
    .bind(admin)
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    // Published plans never expose the author's private review notes.
    let library = if admin {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT id, title, description, duration_months, plan FROM curricula
             WHERE status='published' AND plan IS NOT NULL ORDER BY published_at DESC, id DESC",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(database_error)?
    };
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Workspace { proposals, library }))
}

pub(super) async fn submit(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<Submission>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "teacher")?;
    let key = creation_key(&headers)?;
    input.validate()?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let inserted = sqlx::query_scalar(
        "INSERT INTO curriculum_proposals
         (teacher_id,title,description,duration_months,proposal_data,submitted_at,creation_key)
         VALUES ($1,$2,$3,$4,$5,NOW(),$6)
         ON CONFLICT (teacher_id,creation_key) DO NOTHING RETURNING id",
    )
    .bind(user.id)
    .bind(input.title.trim())
    .bind(input.description.trim())
    .bind(input.duration_months)
    .bind(DbJson(&input.plan))
    .bind(key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let id = if let Some(id) = inserted {
        id
    } else {
        // Compare with the initial submission even if the teacher has since revised it.
        let original = serde_json::json!({
            "title":input.title.trim(), "description":input.description.trim(),
            "duration_months":input.duration_months, "plan":input.plan
        });
        sqlx::query_scalar(
            "SELECT p.id FROM curriculum_proposals p
             LEFT JOIN curriculum_reviews r ON r.proposal_id=p.id AND r.version=0
             WHERE p.teacher_id=$1 AND p.creation_key=$2
               AND COALESCE(r.submission, jsonb_build_object('title',p.title,
                 'description',p.description,'duration_months',p.duration_months,
                 'plan',p.proposal_data))=$3",
        )
        .bind(user.id)
        .bind(key)
        .bind(original)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::CONFLICT)?
    };
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Revision {
    version: i64,
    fields: Submission,
}

pub(super) async fn resubmit(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(Revision { version, fields }): Json<Revision>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    fields.validate()?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let current: (String, i64) = sqlx::query_as(
        "SELECT status, version FROM curriculum_proposals WHERE id=$1 AND teacher_id=$2 FOR UPDATE",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if current.0 != "revision_requested" || current.1 != version {
        return Err(StatusCode::CONFLICT);
    }
    sqlx::query(
        "UPDATE curriculum_proposals SET title=$2, description=$3, duration_months=$4,
         proposal_data=$5, status='submitted', version=version+1, submitted_at=NOW(),
         reviewed_at=NULL, reviewed_by_user_id=NULL, updated_at=NOW() WHERE id=$1",
    )
    .bind(id)
    .bind(fields.title.trim())
    .bind(fields.description.trim())
    .bind(fields.duration_months)
    .bind(DbJson(fields.plan))
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Review {
    RequestRevision { version: i64, notes: String },
    Approve { version: i64 },
}

pub(super) async fn review(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<Review>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "admin")?;
    let (version, status, notes) = match &input {
        Review::RequestRevision { version, notes } => {
            (*version, "revision_requested", Some(required(notes, 4000)?))
        }
        Review::Approve { version } => (*version, "approved", None),
    };
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let (current, revision, owner, plan): (String, i64, i64, DbJson<StoredPlan>) = sqlx::query_as(
        "SELECT status, version, teacher_id, proposal_data FROM curriculum_proposals WHERE id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if owner == user.id {
        return Err(StatusCode::FORBIDDEN);
    }
    if current != "submitted" || revision != version {
        return Err(StatusCode::CONFLICT);
    }
    if matches!(input, Review::Approve { .. }) {
        plan.fields.validate().map_err(|_| StatusCode::CONFLICT)?;
    }
    sqlx::query(
        "INSERT INTO curriculum_reviews (proposal_id,version,reviewer_id,decision,notes,submission)
         SELECT id,version,$2,$3,$4,jsonb_build_object('title',title,'description',description,
         'duration_months',duration_months,'plan',proposal_data) FROM curriculum_proposals WHERE id=$1",
    )
    .bind(id)
    .bind(user.id)
    .bind(status)
    .bind(notes)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    sqlx::query(
        "UPDATE curriculum_proposals SET status=$2, version=version+1, reviewed_at=NOW(),
         reviewed_by_user_id=$3, review_notes=$4, updated_at=NOW() WHERE id=$1",
    )
    .bind(id)
    .bind(status)
    .bind(user.id)
    .bind(notes)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if matches!(input, Review::Approve { .. }) {
        sqlx::query(
            "INSERT INTO curricula (source_proposal_id,title,description,duration_months,plan,
             created_by_user_id,approved_by_user_id)
             SELECT id,title,description,duration_months,$3,teacher_id,$2
             FROM curriculum_proposals WHERE id=$1",
        )
        .bind(id)
        .bind(user.id)
        .bind(plan)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

pub(super) async fn publish(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "admin")?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let result = sqlx::query(
        "UPDATE curricula SET status='published', published_by_user_id=$2, published_at=NOW(),
         updated_at=NOW() WHERE id=$1 AND status='draft' AND approved_by_user_id IS NOT NULL
         AND plan IS NOT NULL AND created_by_user_id<>$2",
    )
    .bind(id)
    .bind(user.id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if result.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CourseTitle {
    title: String,
}

pub(super) async fn reuse(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<CourseTitle>,
) -> Result<(StatusCode, Json<courses::Course>), StatusCode> {
    require_role(&user, "teacher")?;
    let title = required(&input.title, 200)?;
    let mut tx = courses::begin(&state.database).await?;
    lock_session(&mut tx, &user).await?;
    let course = sqlx::query_as::<_,courses::Course>(
        "INSERT INTO courses (teacher_id,curriculum_id,title,description,duration_months)
         SELECT $1,id,$3,description || E'\\n\\nObjectives\\n' || (plan->>'objectives'),duration_months
         FROM curricula WHERE id=$2 AND status='published' AND plan IS NOT NULL FOR SHARE
         RETURNING id,title,description,target_band::text AS target_band,duration_months,status,version",
    )
    .bind(user.id)
    .bind(id)
    .bind(title)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    sqlx::query(
        "INSERT INTO lessons (course_id,lesson_number,title,objectives,instructions)
         SELECT $2,n,trim(item->>'title'),trim(item->>'objectives'),trim(item->>'instructions')
         FROM curricula, jsonb_array_elements(plan->'lessons') WITH ORDINALITY AS sequence(item,n)
         WHERE id=$1",
    )
    .bind(id)
    .bind(course.id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(course)))
}
