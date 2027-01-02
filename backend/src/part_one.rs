//! Server-owned continuation for opt-in Tools Part 1 Groq previews.
//! Each checkpoint saves the private draft before the next provider request.
//! A read, page reload or expired worker can never dispatch more audio.
use super::*;
use ielts_feedback::refinement::{FLUENCY, Overall, PRONUNCIATION};
use std::time::Duration;

const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const CONFLICT: StatusCode = StatusCode::CONFLICT;

// Hold the review lock through quota reservation and commit before network I/O.
// Each dispatch gets a fresh lease longer than the provider timeout (at most
// 240 seconds). An expired worker must never revive itself, even if the retry
// has not yet claimed a new generation.
pub(crate) async fn renew(
    tx: &mut sqlx::PgConnection,
    id: i64,
    generation: i64,
    stage: &str,
) -> Result<(), StatusCode> {
    let claim = sqlx::query(
        "UPDATE speaking_reviews SET auto_until=clock_timestamp()+interval '10 minutes'
         WHERE file_id=$1 AND draft_generation=$2 AND auto_stage=$3
           AND auto_until>clock_timestamp() AND ai_status='ready' AND released IS NULL",
    )
    .bind(id)
    .bind(generation)
    .bind(stage)
    .execute(tx)
    .await
    .map_err(database_error)?;
    if claim.rows_affected() != 1 {
        return Err(CONFLICT);
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    duration_ms: Option<i32>,
    pub(super) clip: Option<[i32; 2]>,
}

fn valid_clip([start, end]: [i32; 2], duration: Option<i32>) -> bool {
    start >= 0
        && end <= duration.unwrap_or(86_400_000).min(86_400_000)
        && (1000..=180_000).contains(&end.saturating_sub(start))
}

impl Plan {
    pub(super) fn valid(&self) -> bool {
        self.duration_ms.is_none_or(|d| d >= 1000)
            && self
                .clip
                .is_none_or(|clip| self.duration_ms.is_some() && valid_clip(clip, self.duration_ms))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    version: i64,
    generation: i64,
    // Only an explicit clip permits a new Azure dispatch.
    clip: Option<[i32; 2]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Words {
    clip: [i32; 2],
    revision: i32,
    excluded: Vec<i32>,
}

pub(super) async fn validate_words(
    tx: &mut sqlx::PgConnection,
    id: i64,
    words: &Words,
) -> Result<(), StatusCode> {
    let [start, end] = words.clip;
    let count: i32 = sqlx::query_scalar(
        "SELECT jsonb_array_length(p.evidence->'cues') FROM pronunciation_results p
         JOIN speaking_reviews r USING(file_id)
         WHERE file_id=$1 AND p.start_ms=$2 AND p.end_ms=$3 AND p.revision=$4
           AND r.auto_clip=ARRAY[$2,$3] FOR UPDATE OF p",
    )
    .bind(id)
    .bind(start)
    .bind(end)
    .bind(words.revision)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(CONFLICT)?;
    if words.excluded.iter().any(|&i| i < 0 || i >= count)
        || words.excluded.windows(2).any(|p| p[0] >= p[1])
    {
        return Err(INVALID);
    }
    Ok(())
}

async fn save_words(tx: &mut sqlx::PgConnection, id: i64, words: &Words) -> Result<(), StatusCode> {
    validate_words(tx, id, words).await?;
    let [start, end] = words.clip;
    sqlx::query(
        "UPDATE pronunciation_results SET excluded=$4,revision=revision+1,
        suggestion=NULL,fluency_suggestion=NULL,generating_until=NULL,feedback_rejections='{}'
        WHERE file_id=$1 AND start_ms=$2 AND end_ms=$3 AND excluded<>$4",
    )
    .bind(id)
    .bind(start)
    .bind(end)
    .bind(&words.excluded)
    .execute(tx)
    .await
    .map_err(database_error)?;
    Ok(())
}

pub(crate) async fn regenerate(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(ItemPath { course, id }): Path<ItemPath>,
    Json(input): Json<Request>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    if course.is_some() {
        return Err(INVALID);
    }
    if state.speech_provider() != Some("Groq") {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let mut tx = access(&state.database, &user, None, true, false).await?;
    lock_owner(&mut tx, None, id, user.id).await?;
    type Saved = (DbJson<Plan>, Option<Vec<i32>>, String, DbJson<Review>);
    let (DbJson(plan), prior, stage, DbJson(draft)) = sqlx::query_as::<_, Saved>(
        "SELECT auto_plan,auto_clip,auto_stage,content FROM speaking_reviews
         WHERE file_id=$1 AND auto_stage IS NOT NULL AND version=$2 AND draft_generation=$3
           AND ai_status='ready' AND released IS NULL AND ai_authorized_at IS NOT NULL
           AND (auto_until IS NULL OR auto_until<=now()) AND (az_sync_until IS NULL OR az_sync_until<=now())")
    .bind(id)
    .bind(input.version)
    .bind(input.generation)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(CONFLICT)?;
    let next = if let Some(clip) = input.clip {
        if draft.auto_words.is_some() {
            return Err(CONFLICT);
        }
        if !valid_clip(clip, plan.duration_ms) {
            return Err(INVALID);
        }
        "azure"
    } else if let Some(words) = &draft.auto_words {
        if !valid_clip(words.clip, plan.duration_ms) {
            return Err(INVALID);
        }
        save_words(&mut tx, id, words).await?;
        "coaching"
    } else if matches!(stage.as_str(), "azure" | "select") {
        return Err(CONFLICT);
    } else if stage == "coaching" {
        "coaching"
    } else if draft.changed_answers().is_empty() {
        "overall"
    } else {
        "transcripts"
    };
    let clip = input.clip.map(Vec::from).or(prior).ok_or(CONFLICT)?;
    let generation = sqlx::query_scalar(
        "UPDATE speaking_reviews SET draft_generation=draft_generation+1, auto_clip=$2,
           auto_suggestion=CASE WHEN auto_stage=$3 AND auto_clip=$2 AND NOT (content ? 'auto_words')
                                THEN auto_suggestion END,
           version=version+CASE WHEN content ? 'auto_words' THEN 1 ELSE 0 END,
           content=content-'auto_words',auto_stage=$3, auto_error=NULL, auto_until=clock_timestamp()+interval '10 minutes',
           preview_finished_at=NULL,preview_announced=false WHERE file_id=$1 RETURNING draft_generation")
    .bind(id)
    .bind(clip)
    .bind(next)
    .fetch_one(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    tokio::spawn(run(
        preview::Job {
            course: None,
            id,
            generation,
        },
        state,
        user,
    ));
    Ok(Json(id))
}

impl Review {
    pub(super) fn comments(&self) -> Comments {
        Comments {
            notes: self.answers.iter().map(|a| a.note.clone()).collect(),
            criteria: self.criteria.clone(),
            feedback: self.feedback.clone(),
        }
    }

    fn changed_answers(&self) -> Vec<usize> {
        let Some(history) = &self.transcripts else {
            return vec![];
        };
        self.answers
            .iter()
            .enumerate()
            .filter_map(|(i, a)| history.changed(i, &a.transcript).then_some(i))
            .collect()
    }
}

#[derive(FromRow)]
struct Draft {
    version: i64,
    az_tries: i32,
    auto_clip: Vec<i32>,
    auto_stage: String,
    #[sqlx(json)]
    content: Review,
    #[sqlx(json)]
    auto_generated: Comments,
}

impl Draft {
    // Match each field against the last machine-written version. Never adopt
    // teacher-authored wording as a new machine baseline.
    fn apply_coaching(&mut self, data: &Value) -> Result<(), StatusCode> {
        let c = &mut self.content;
        let h = c.refinement.as_mut().ok_or(CONFLICT)?;
        let note = data["suggestion"].as_str().ok_or(StatusCode::BAD_GATEWAY)?;
        let pace = data["fluency_suggestion"].as_str();
        if !data["evidence"]["fluency"].is_null() && pace.is_none() {
            return Err(StatusCode::BAD_GATEWAY);
        }
        for (i, next) in [
            (PRONUNCIATION, Some(note.to_owned())),
            (FLUENCY, pace.map(|v| h.with_coherence(v))),
        ] {
            if let Some(text) = next
                && self.auto_generated.criteria[i] == c.criteria[i]
                && h.apply(i, &mut c.criteria[i], &text)
            {
                self.auto_generated.criteria[i].clone_from(&c.criteria[i]);
                if i == FLUENCY
                    && let Some(t) = &mut c.transcripts
                {
                    t.forget(Target::Coherence)
                }
            }
        }
        Ok(())
    }

    fn targets(&self, changed: &[usize]) -> Vec<Target> {
        let mut targets: Vec<_> = changed
            .iter()
            .copied()
            .filter(|&i| {
                let a = &self.content.answers[i];
                !a.transcript.trim().is_empty() && a.note == self.auto_generated.notes[i]
            })
            .map(Target::Answer)
            .collect();
        targets.extend(Target::CRITERIA.into_iter().filter(|t| {
            let i = t.criterion().unwrap();
            self.content.criteria[i] == self.auto_generated.criteria[i]
        }));
        targets
    }

    fn apply_text(
        &mut self,
        changed: &[usize],
        targets: Vec<Target>,
        values: Value,
    ) -> Result<(), StatusCode> {
        let c = &mut self.content;
        let tracking = c.transcripts.as_mut().ok_or(CONFLICT)?;
        for (n, target) in targets.into_iter().enumerate() {
            let text = values[n]
                .as_str()
                .ok_or(StatusCode::BAD_GATEWAY)?
                .to_owned();
            if let Target::Answer(i) = target {
                let a = &mut c.answers[i];
                tracking.accept_note(i, &a.transcript, &mut a.note, text);
                self.auto_generated.notes[i].clone_from(&a.note);
            } else {
                let i = target.criterion().unwrap();
                let prior = c.refinement.clone();
                let next = if target == Target::Coherence {
                    Refinement::revise_flow(&mut c.refinement, &c.criteria[i], &text)
                } else {
                    text
                };
                tracking.accept_criterion(i, &mut c.criteria[i], next, &prior);
                self.auto_generated.criteria[i].clone_from(&c.criteria[i]);
            }
        }
        for &i in changed {
            let a = &mut c.answers[i];
            if a.transcript.trim().is_empty() && a.note == self.auto_generated.notes[i] {
                tracking.accept_note(i, &a.transcript, &mut a.note, String::new());
                self.auto_generated.notes[i].clear();
            }
            tracking.keep(i, &a.transcript);
        }
        Ok(())
    }

    async fn checkpoint(
        &mut self,
        state: &AppState,
        job: preview::Job,
        next: &str,
        original: &Comments,
    ) -> Result<(), StatusCode> {
        let c = &mut self.content;
        // A style undo restores all comments together. Do not let it erase
        // subsequent field updates, including a partially completed run.
        if c.comments() != *original
            && let Some(style) = &mut c.style
        {
            style.previous = None;
        }
        if !c.valid_for(self.auto_generated.notes.len()) {
            return Err(INVALID);
        }

        self.version = sqlx::query_scalar(
            "UPDATE speaking_reviews SET version=version+CASE WHEN content=$4 THEN 0 ELSE 1 END,
             content=$4,auto_generated=$5,auto_stage=$6,auto_suggestion=NULL,saved_at=clock_timestamp()
             WHERE file_id=$1 AND draft_generation=$2 AND version=$3 AND auto_until>clock_timestamp()
               AND ai_status='ready' AND released IS NULL RETURNING version",
        )
        .bind(job.id)
        .bind(job.generation)
        .bind(self.version)
        .bind(DbJson(&*c))
        .bind(DbJson(&self.auto_generated))
        .bind(next)
        .fetch_optional(&state.database)
        .await
        .map_err(database_error)?
        .ok_or(CONFLICT)?;
        self.auto_stage = next.into();
        Ok(())
    }
}

async fn process(
    job: preview::Job,
    state: &AppState,
    user: &AuthenticatedUser,
) -> Result<(), StatusCode> {
    let id = job.id;
    let mut draft: Draft = sqlx::query_as(
        "SELECT version,az_tries,auto_stage,auto_clip,content,auto_generated FROM speaking_reviews
         WHERE file_id=$1 AND private_owner=$2 AND draft_generation=$3 AND auto_until>clock_timestamp()",
    )
    .bind(id)
    .bind(user.id)
    .bind(job.generation)
    .fetch_optional(&state.database)
    .await
    .map_err(database_error)?
    .ok_or(CONFLICT)?;
    let original = draft.content.comments();
    let clip: [i32; 2] = draft
        .auto_clip
        .as_slice()
        .try_into()
        .map_err(|_| CONFLICT)?;
    if draft.auto_stage == "azure" {
        let data =
            pronunciation::part_one(user, state, id, job.generation, clip, draft.az_tries, false)
                .await?;
        if data["cached"] == false {
            draft.az_tries += 1
        }
        draft.checkpoint(state, job, "coaching", &original).await?;
    }
    let changes = draft.content.changed_answers();
    if draft.auto_stage == "coaching" {
        let data =
            pronunciation::part_one(user, state, id, job.generation, clip, draft.az_tries, true)
                .await?;
        draft.apply_coaching(&data)?;
        draft
            .checkpoint(
                state,
                job,
                if changes.is_empty() {
                    "overall"
                } else {
                    "transcripts"
                },
                &original,
            )
            .await?;
    }
    let suggest = async |version, targets| {
        let Json(output) = overall::suggest(
            Extension(user.clone()),
            State(state.clone()),
            Path(ItemPath { course: None, id }),
            Json(overall::Request::for_review(
                version,
                job.generation,
                targets,
            )),
        )
        .await?;
        Ok::<_, StatusCode>(output)
    };
    if !changes.is_empty() {
        let targets = draft.targets(&changes);
        let values = if targets.is_empty() {
            Value::Null
        } else {
            suggest(draft.version, Some(targets.clone())).await?
        };
        draft.apply_text(&changes, targets, values)?;
        draft.checkpoint(state, job, "overall", &original).await?;
    }
    let c = &mut draft.content;
    if c.feedback == draft.auto_generated.feedback {
        let goal = suggest(draft.version, None).await?;
        let history = c.overall.get_or_insert_with(|| Overall::new(&c.criteria));
        history.accept(
            &c.criteria,
            &mut c.feedback,
            goal.as_str().ok_or(StatusCode::BAD_GATEWAY)?.into(),
        );
        draft.auto_generated.feedback.clone_from(&c.feedback);
    } else if let Some(history) = &mut c.overall {
        history.acknowledge(&c.criteria);
    }
    let stage = if c.comments() == draft.auto_generated {
        "complete"
    } else {
        "protected"
    };
    draft.checkpoint(state, job, stage, &original).await
}

pub(super) async fn run(job: preview::Job, state: AppState, user: AuthenticatedUser) {
    let result = tokio::time::timeout(Duration::from_secs(570), process(job, &state, &user))
        .await
        .unwrap_or(Err(StatusCode::GATEWAY_TIMEOUT));
    let error = result.err().map(|s| i32::from(s.as_u16()));
    let finished = sqlx::query(
        "UPDATE speaking_reviews SET auto_until=NULL,auto_error=$3,
        preview_finished_at=clock_timestamp() WHERE file_id=$1 AND draft_generation=$2 AND auto_until IS NOT NULL")
    .bind(job.id)
    .bind(job.generation)
    .bind(error)
    .execute(&state.database)
    .await;
    if finished.is_err() {
        tracing::error!("failed to finish private Part 1 review")
    }
}
