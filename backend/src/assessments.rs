use super::*;
use accounts::database_error;
use courses::access;
use sqlx::types::Json as DbJson;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Paper {
    title: String,
    kind: String,
    #[serde(default)]
    instructions: String,
    questions: Vec<Question>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    skill: String,
    prompt: String,
    format: String,
    points: i32,
    #[serde(default)]
    options: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    correct: Option<String>,
    #[serde(default)]
    rubric: String,
}

fn valid_text(s: &str, limit: usize, required: bool) -> bool {
    !s.contains('\0') && (!required || !s.trim().is_empty()) && s.chars().count() <= limit
}

impl Question {
    fn valid(&self) -> bool {
        if !valid_text(&self.prompt, 8000, true)
            || !(1..=100).contains(&self.points)
            || !matches!(
                self.skill.as_str(),
                "reading"
                    | "listening"
                    | "writing"
                    | "speaking"
                    | "grammar"
                    | "vocabulary"
                    | "participation"
                    | "homework"
            )
        {
            return false;
        }
        if self.format == "manual" {
            return self.options.is_empty()
                && self.correct.is_none()
                && valid_text(&self.rubric, 4000, true);
        }
        if matches!(
            self.skill.as_str(),
            "writing" | "speaking" | "participation" | "homework"
        ) || !self.rubric.is_empty()
        {
            return false;
        }
        let Some(key) = &self.correct else {
            return false;
        };
        if !valid_text(key, 500, true) {
            return false;
        }
        match self.format.as_str() {
            "choice" => {
                (2..=8).contains(&self.options.len())
                    && self.options.contains(key)
                    && self.options.iter().enumerate().all(|(i, o)| {
                        valid_text(o, 500, true)
                            && o.trim() == o
                            && !self.options[..i]
                                .iter()
                                .any(|other| other.to_lowercase() == o.to_lowercase())
                    })
            }
            "short" => self.options.is_empty(),
            _ => false,
        }
    }

    fn mark(&self, answer: &str) -> Result<Option<i32>, StatusCode> {
        if !valid_text(
            answer,
            if self.format == "manual" { 20000 } else { 500 },
            true,
        ) || (self.format == "choice" && !self.options.iter().any(|o| o == answer))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(self.correct.as_ref().map(|key| {
            if answer.to_lowercase() == key.trim().to_lowercase() {
                self.points
            } else {
                0
            }
        }))
    }
}

impl Paper {
    fn validate(&self) -> Result<i32, StatusCode> {
        if !valid_text(&self.title, 200, true)
            || !valid_text(&self.instructions, 4000, false)
            || !matches!(
                self.kind.as_str(),
                "quiz" | "exam" | "mock_exam" | "mid_course" | "final"
            )
            || !(1..=100).contains(&self.questions.len())
            || !self.questions.iter().all(Question::valid)
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(self.questions.iter().map(|q| q.points).sum())
    }
}

#[derive(Serialize, FromRow)]
pub(super) struct Summary {
    id: i64,
    title: String,
    kind: String,
    published: bool,
    question_count: i32,
    max_points: i32,
    pending: i64,
    submitted: bool,
    score: Option<i32>,
    band: Option<String>,
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
) -> Result<Json<Vec<Summary>>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let items = sqlx::query_as(
        "SELECT a.id,a.paper->>'title' AS title,a.paper->>'kind' AS kind,
            a.published_at IS NOT NULL AS published,jsonb_array_length(a.paper->'questions') AS question_count,
            a.max_points,(SELECT count(*) FROM assessment_submissions t WHERE $2 AND t.assessment_id=a.id
                AND t.score IS NULL) AS pending,
            s.id IS NOT NULL AS submitted,s.score,s.band::text AS band
         FROM assessments a LEFT JOIN assessment_submissions s
           ON NOT $2 AND s.assessment_id=a.id AND s.student_id=$3
         WHERE a.course_id=$1 AND ($2 OR a.published_at IS NOT NULL)
         ORDER BY a.published_at DESC NULLS FIRST,a.id DESC",
    )
    .bind(course)
    .bind(user.role == "teacher")
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(items))
}

#[derive(Serialize, FromRow)]
struct Submission {
    id: i64,
    student: Option<String>,
    answers: DbJson<Vec<String>>,
    marks: DbJson<Vec<Option<i32>>>,
    score: Option<i32>,
    submitted_at: i64,
    feedback: Option<String>,
    band: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Detail {
    version: i64,
    published: bool,
    paper: Paper,
    submissions: Vec<Submission>,
}

pub(super) async fn detail(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
) -> Result<Json<Detail>, StatusCode> {
    let mut tx = access(&state.database, &user, course, false, false).await?;
    let teacher = user.role == "teacher";
    let (version, published, DbJson(mut paper)): (i64, bool, DbJson<Paper>) = sqlx::query_as(
        "SELECT version,published_at IS NOT NULL,paper FROM assessments
         WHERE course_id=$1 AND id=$2 AND ($3 OR published_at IS NOT NULL) FOR SHARE",
    )
    .bind(course)
    .bind(id)
    .bind(teacher)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    // The answer key stays private even after a student receives a grade.
    if !teacher {
        for q in &mut paper.questions {
            q.correct = None;
        }
    }
    let submissions = sqlx::query_as(
        "SELECT s.id,CASE WHEN $2 THEN u.display_name || ' · ' || u.email END AS student,
            s.answers,s.marks,s.score,extract(epoch FROM s.submitted_at)::bigint AS submitted_at,
            s.feedback,s.band::text AS band
         FROM assessment_submissions s JOIN app_users u ON u.id=s.student_id
         WHERE s.assessment_id=$1 AND ($2 OR s.student_id=$3)
         ORDER BY s.score IS NULL DESC,s.submitted_at DESC,s.id DESC",
    )
    .bind(id)
    .bind(teacher)
    .bind(user.id)
    .fetch_all(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(Json(Detail {
        version,
        published,
        paper,
        submissions,
    }))
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path(course): Path<i64>,
    headers: HeaderMap,
    Json(paper): Json<Paper>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "teacher")?;
    let key = creation_key(&headers)?;
    let max = paper.validate()?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO assessments(course_id,teacher_id,creation_key,paper,max_points)
         VALUES($1,$2,$3,$4,$5) ON CONFLICT (course_id,creation_key) DO NOTHING RETURNING id",
    )
    .bind(course)
    .bind(user.id)
    .bind(key)
    .bind(DbJson(&paper))
    .bind(max)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let id = if let Some(id) = inserted {
        id
    } else {
        sqlx::query_scalar(
            "SELECT id FROM assessments WHERE course_id=$1 AND creation_key=$2 AND paper=$3",
        )
        .bind(course)
        .bind(key)
        .bind(DbJson(&paper))
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::CONFLICT)?
    };
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(id)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, tag = "action", rename_all = "lowercase")]
pub(super) enum Change {
    Edit { version: i64, paper: Paper },
    Publish { version: i64 },
}

pub(super) async fn change(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(change): Json<Change>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let updated = match change {
        Change::Edit { version, paper } => {
            let max = paper.validate()?;
            sqlx::query(
                "UPDATE assessments SET paper=$4,max_points=$5,version=version+1
                WHERE course_id=$1 AND id=$2 AND version=$3 AND published_at IS NULL",
            )
            .bind(course)
            .bind(id)
            .bind(version)
            .bind(DbJson(paper))
            .bind(max)
            .execute(&mut *tx)
            .await
        }
        Change::Publish { version } => {
            sqlx::query(
                "UPDATE assessments SET published_at=clock_timestamp(),version=version+1
            WHERE course_id=$1 AND id=$2 AND version=$3 AND published_at IS NULL",
            )
            .bind(course)
            .bind(id)
            .bind(version)
            .execute(&mut *tx)
            .await
        }
    }
    .map_err(database_error)?;
    if updated.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answers {
    answers: Vec<String>,
}

pub(super) async fn submit(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id)): Path<(i64, i64)>,
    Json(mut input): Json<Answers>,
) -> Result<(StatusCode, Json<i64>), StatusCode> {
    require_role(&user, "student")?;
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let DbJson(paper): DbJson<Paper> = sqlx::query_scalar(
        "SELECT paper FROM assessments WHERE course_id=$1 AND id=$2 AND published_at IS NOT NULL",
    )
    .bind(course)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    .ok_or(StatusCode::NOT_FOUND)?;
    if input.answers.len() != paper.questions.len() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut marks = Vec::with_capacity(input.answers.len());
    for (q, a) in paper.questions.iter().zip(&mut input.answers) {
        *a = a.trim().to_owned();
        marks.push(q.mark(a)?);
    }
    let score: Option<i32> = marks.iter().copied().sum();
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO assessment_submissions(assessment_id,course_id,student_id,answers,marks,score)
         VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT (assessment_id,student_id) DO NOTHING RETURNING id",
    )
    .bind(id)
    .bind(course)
    .bind(user.id)
    .bind(DbJson(&input.answers))
    .bind(DbJson(marks))
    .bind(score)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?;
    let submission = if let Some(saved) = inserted {
        saved
    } else {
        sqlx::query_scalar(
            "SELECT id FROM assessment_submissions
             WHERE assessment_id=$1 AND student_id=$2 AND answers=$3",
        )
        .bind(id)
        .bind(user.id)
        .bind(DbJson(&input.answers))
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::CONFLICT)?
    };
    tx.commit().await.map_err(database_error)?;
    Ok((StatusCode::CREATED, Json(submission)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Grade {
    marks: Vec<Option<i32>>,
    feedback: String,
    band: Option<f64>,
}

pub(super) async fn grade(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState>,
    Path((course, id, submission)): Path<(i64, i64, i64)>,
    Json(grade): Json<Grade>,
) -> Result<Json<i64>, StatusCode> {
    require_role(&user, "teacher")?;
    if !valid_text(&grade.feedback, 4000, true) || grade.band.is_some_and(|b| !valid_band(b)) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut tx = access(&state.database, &user, course, true, false).await?;
    let (DbJson(paper), DbJson(mut marks)) =
        sqlx::query_as::<_, (DbJson<Paper>, DbJson<Vec<Option<i32>>>)>(
            "SELECT a.paper,s.marks FROM assessments a
         JOIN assessment_submissions s ON s.assessment_id=a.id
         WHERE a.course_id=$1 AND a.id=$2 AND s.id=$3 AND a.published_at IS NOT NULL",
        )
        .bind(course)
        .bind(id)
        .bind(submission)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    if grade.marks.len() != paper.questions.len() || marks.len() != paper.questions.len() {
        return Err(StatusCode::BAD_REQUEST);
    }
    for ((q, mark), input) in paper
        .questions
        .iter()
        .zip(marks.iter_mut())
        .zip(grade.marks)
    {
        match (q.format.as_str(), input) {
            ("manual", Some(points)) if (0..=q.points).contains(&points) => *mark = Some(points),
            ("manual", _) | (_, Some(_)) => return Err(StatusCode::BAD_REQUEST),
            (_, None) => (),
        }
    }
    let score: i32 = marks.iter().flatten().sum();
    let saved = sqlx::query(
        "UPDATE assessment_submissions SET marks=$2,score=$3,feedback=$4,band=$5::float8::numeric,
            graded_by=$6,graded_at=clock_timestamp() WHERE id=$1 AND graded_at IS NULL",
    )
    .bind(submission)
    .bind(DbJson(marks))
    .bind(score)
    .bind(grade.feedback.trim())
    .bind(grade.band)
    .bind(user.id)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if saved.rows_affected() == 0 {
        return Err(StatusCode::CONFLICT);
    }
    tx.commit().await.map_err(database_error)?;
    Ok(Json(submission))
}
