use super::*;
use accounts::database_error;
use courses::access;
use serde_json::Value;
use sqlx::PgConnection;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Answers,
    Homework,
    Grade,
    Review,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Answers => "answers",
            Self::Homework => "homework",
            Self::Grade => "grade",
            Self::Review => "review",
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Target {
    course: i64,
    kind: Kind,
    item: i64,
    // Attempt number for students, submission ID for teachers.
    part: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Save {
    version: i64,
    content: Value,
}

#[derive(FromRow, Serialize)]
pub(super) struct Draft {
    version: i64,
    saved_at: i64,
    content: Value,
}

impl Target {
    pub(super) fn new(course: i64, kind: Kind, item: i64, part: i64) -> Self {
        Self {
            course,
            kind,
            item,
            part,
        }
    }

    // Serialize even the first save with final submission, when no row exists.
    pub(super) async fn lock(&self, db: &mut PgConnection, owner: i64) -> Result<(), StatusCode> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
            .bind(format!(
                "draft:{}:{}:{}:{owner}",
                self.kind.name(),
                self.item,
                self.part
            ))
            .execute(db)
            .await
            .map_err(database_error)?;
        Ok(())
    }

    async fn current(
        &self,
        db: &mut PgConnection,
        owner: i64,
    ) -> Result<Option<Draft>, StatusCode> {
        sqlx::query_as("SELECT version,extract(epoch FROM saved_at)::bigint AS saved_at,content
            FROM work_drafts WHERE owner_id=$1 AND course_id=$2 AND kind=$3 AND item_id=$4 AND part=$5
            AND saved_at > clock_timestamp()-interval '30 days' FOR UPDATE")
            .bind(owner).bind(self.course).bind(self.kind.name()).bind(self.item).bind(self.part)
            .fetch_optional(db).await.map_err(database_error)
    }

    // Caller holds the same target lock as save(). Roll back on a stale final form.
    pub(super) async fn finish(
        &self,
        db: &mut PgConnection,
        owner: i64,
        version: i64,
    ) -> Result<(), StatusCode> {
        let deleted: Option<i64> = sqlx::query_scalar("DELETE FROM work_drafts
            WHERE owner_id=$1 AND course_id=$2 AND kind=$3 AND item_id=$4 AND part=$5
            RETURNING CASE WHEN saved_at > clock_timestamp()-interval '30 days' THEN version ELSE 0 END")
            .bind(owner).bind(self.course).bind(self.kind.name()).bind(self.item).bind(self.part)
            .fetch_optional(db).await.map_err(database_error)?;
        if deleted.unwrap_or_default() != version {
            return Err(StatusCode::CONFLICT);
        }
        Ok(())
    }

    async fn check(
        &self,
        db: &mut PgConnection,
        user: &AuthenticatedUser,
        content: Option<&Value>,
    ) -> Result<(), StatusCode> {
        let teacher = matches!(self.kind, Kind::Review | Kind::Grade);
        require_role(user, if teacher { "teacher" } else { "student" })?;
        self.lock(db, user.id).await?;
        match self.kind {
            Kind::Answers | Kind::Grade => {
                assessments::check_draft(db, self.course, self.item, self.part, user, content).await
            }
            Kind::Homework | Kind::Review => {
                assignments::check_draft(db, self.course, self.item, self.part, user, content).await
            }
        }
    }
}

pub(super) async fn read(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(target): Path<Target>,
) -> Result<Json<Option<Draft>>, StatusCode> {
    let mut tx = access(&state.database, &user, target.course, true, false).await?;
    target.check(&mut tx, &user, None).await?;
    let draft = target.current(&mut tx, user.id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(draft))
}

pub(super) async fn save(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(target): Path<Target>,
    Json(input): Json<Save>,
) -> Result<Json<Draft>, StatusCode> {
    let mut tx = access(&state.database, &user, target.course, true, false).await?;
    target.check(&mut tx, &user, Some(&input.content)).await?;
    let previous = target.current(&mut tx, user.id).await?;
    let version = previous.as_ref().map_or(0, |d| d.version);
    if let Some(draft) = previous.filter(|draft| draft.content == input.content) {
        // A retry after a lost response must not create another revision.
        tx.commit().await.map_err(database_error)?;
        return Ok(Json(draft));
    }
    if version != input.version {
        return Err(StatusCode::PRECONDITION_FAILED);
    }
    let draft = sqlx::query_as(
        "INSERT INTO work_drafts(owner_id,course_id,kind,item_id,part,content)
        VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(owner_id,course_id,kind,item_id,part)
        DO UPDATE SET content=EXCLUDED.content,version=EXCLUDED.version,saved_at=EXCLUDED.saved_at
        RETURNING version,extract(epoch FROM saved_at)::bigint AS saved_at,content",
    )
    .bind(user.id)
    .bind(target.course)
    .bind(target.kind.name())
    .bind(target.item)
    .bind(target.part)
    .bind(input.content)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(draft))
}

pub(super) async fn cleanup(pool: PgPool) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(6 * 3600));
    loop {
        tick.tick().await;
        if let Err(error) = sqlx::query(
            "DELETE FROM work_drafts WHERE saved_at <= statement_timestamp()-interval '30 days'",
        )
        .execute(&pool)
        .await
        {
            tracing::warn!(%error,"Could not remove expired work drafts");
        }
    }
}
