#[path = "practice.rs"]
pub(crate) mod practice;
use super::*;
use accounts::Api;
use gloo_net::http::RequestBuilder;
use serde_json::{Value, json};

const KINDS: &[(&str, &str)] = &[
    ("quiz", "Quiz"),
    ("exam", "IELTS exam"),
    ("mock_exam", "Mock exam"),
    ("mid_course", "Mid-course assessment"),
    ("final", "Final assessment"),
];
pub(super) const SKILLS: &[(&str, &str)] = &[
    ("reading", "Reading"),
    ("listening", "Listening"),
    ("writing", "Writing"),
    ("speaking", "Speaking"),
    ("grammar", "Grammar"),
    ("vocabulary", "Vocabulary"),
    ("participation", "Participation"),
    ("homework", "Homework completion"),
];

fn label<'a>(options: &'a [(&str, &str)], value: &'a str) -> &'a str {
    options
        .iter()
        .find(|(key, _)| *key == value)
        .map_or(value, |(_, name)| name)
}

#[derive(Clone, Deserialize)]
struct Summary {
    id: i64,
    title: String,
    kind: String,
    published: bool,
    question_count: i32,
    max_points: i32,
    pending: i64,
    submitted: bool,
    #[serde(default)]
    expired: bool,
    score: Option<i32>,
    band: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Paper {
    title: String,
    kind: String,
    instructions: String,
    minutes: Option<i32>,
    questions: Vec<Question>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub(super) struct Question {
    skill: String,
    format: String,
    prompt: String,
    points: i32,
    options: Vec<String>,
    correct: Option<String>,
    rubric: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    explanation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    marking_notes: String,
}
impl Default for Question {
    fn default() -> Self {
        Self {
            skill: "reading".into(),
            format: "choice".into(),
            prompt: String::new(),
            points: 1,
            options: vec![],
            correct: None,
            rubric: String::new(),
            explanation: String::new(),
            marking_notes: String::new(),
        }
    }
}
#[derive(Clone, Deserialize)]
struct Detail {
    version: i64,
    published: bool,
    paper: Paper,
    submissions: Vec<Submission>,
    timing: Option<Timing>,
}

#[derive(Clone, Copy, Deserialize)]
struct Timing {
    minutes: i32,
    deadline: Option<i64>,
    server_time: i64,
}
#[derive(Clone, Deserialize)]
struct Submission {
    id: i64,
    student: Option<String>,
    answers: Vec<String>,
    marks: Vec<Option<i32>>,
    score: Option<i32>,
    submitted_at: i64,
    feedback: Option<String>,
    ielts_feedback: Option<ielts_feedback::Released>,
    band: Option<String>,
}

#[derive(Clone)]
enum Page {
    List(Vec<Summary>),
    Paper(i64, Detail),
    Edit(Option<(i64, i64)>, Paper),
}

#[derive(Clone, Copy)]
struct Panel {
    board: dashboard::Board,
    focus: RwSignal<Option<dashboard::Target>>,
    api: Api,
    course: i64,
    teacher: bool,
    active: bool,
    page: RwSignal<Option<Page>>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
    notice: RwSignal<&'static str>,
}

impl Panel {
    fn url(self) -> String {
        format!("{API_BASE_URL}/api/courses/{}/assessments", self.course)
    }
    fn item(self, id: i64) -> String {
        format!("{}/{id}", self.url())
    }
    fn open(self, page: Page) {
        self.notice.set("");
        self.error.set("");
        self.page.set(Some(page));
    }
    fn load(self, id: Option<i64>) {
        self.notice.set("");
        self.fetch(id, None);
    }
    fn fetch(self, id: Option<i64>, save: Option<(RequestBuilder, Value, &'static str)>) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        spawn_local(async move {
            let mut selected = id;
            if let Some((request, data, message)) = save {
                let result = self.api.send::<i64>(request, Some(data)).await;
                if self.busy.is_disposed() {
                    return;
                }
                match result {
                    Ok(saved) => {
                        selected = Some(id.unwrap_or(saved));
                        self.notice.set(message);
                        if self.teacher {
                            self.board.refresh();
                        }
                        self.page.set(None);
                    }
                    Err(e) => {
                        self.error.set(e);
                        self.busy.set(false);
                        return;
                    }
                }
            }
            let result = if let Some(id) = selected {
                self.api
                    .send(Request::get(&self.item(id)), None)
                    .await
                    .map(|detail| Page::Paper(id, detail))
            } else {
                self.api
                    .send(Request::get(&self.url()), None)
                    .await
                    .map(Page::List)
            };
            if self.busy.is_disposed() {
                return;
            }
            match result {
                Ok(page) => self.page.set(Some(page)),
                Err(e) => self.error.set(e),
            }
            self.busy.set(false);
        });
    }
}

#[component]
pub(super) fn Assessments(api: Api, course: i64, teacher: bool, active: bool) -> impl IntoView {
    let board = expect_context::<dashboard::Board>();
    let panel=Panel{board,focus:RwSignal::new(None),api:api.with_conflict("This assessment changed or the course is closed. Reopen the assessment to see the latest work.")
        .with_validation("Check the questions, answers and points. Complete every required field."),
        course,teacher,active,page:RwSignal::new(None),busy:RwSignal::new(false),error:RwSignal::new(""),notice:RwSignal::new("")};
    board.on_link(course, true, panel.busy, move |target| {
        panel.focus.set(target);
        panel.page.set(None);
        panel.load(target.map(|t| t.item));
    });
    view! {
        <section class="assessments">
            {move||panel.focus.get().filter(|t|t.submission.is_some()).map(|target|view!{<dashboard::ReviewNavigation target=target />})}
            <div class="section-heading">
                <h2>{if teacher{"Assessments"}else{"Assessments and grades"}}</h2>
                <button class="link-button" disabled=move||panel.busy.get() on:click=move|_|{if drafts::can_leave(){panel.focus.set(None);panel.load(None);}}>
                    {move||panel.page.with(|page|if matches!(page,Some(Page::Paper(..)|Page::Edit(..))){"Back to assessments"}else{"Refresh assessments"})}
                </button>
            </div>
            <Show when=move||panel.busy.get()><p role="status">"Updating assessments…"</p></Show>
            <Show when=move||!panel.notice.get().is_empty()><p role="status" class="success-message">{move||panel.notice.get()}</p></Show>
            {move||panel.page.get().map(|page|match page{
                Page::List(items)=>view!{<Library panel=panel items=items />}.into_any(),
                Page::Paper(id,detail)=>view!{<Assessment panel=panel id=id detail=detail />}.into_any(),
                Page::Edit(draft,paper)=>view!{<Editor panel=panel draft=draft paper=paper />}.into_any(),
            })}
            <Show when=move||!panel.error.get().is_empty()><p class="error-message" role="alert">{move||panel.error.get()}</p></Show>
        </section>
    }
}

fn result(score: Option<i32>, total: i32, band: Option<String>) -> String {
    let Some(points) = score else {
        return "Awaiting teacher review".into();
    };
    let band = band
        .map(|b| format!(" · Indicative IELTS band {b}"))
        .unwrap_or_default();
    format!("{points} / {total} points{band}")
}

#[component]
fn Library(panel: Panel, items: Vec<Summary>) -> impl IntoView {
    view! {
        {(panel.teacher && panel.active).then(||view!{
            <button class="secondary-button" disabled=move||panel.busy.get() on:click=move|_|{
                panel.open(Page::Edit(None,Paper{kind:"quiz".into(),title:String::new(),instructions:String::new(),minutes:None,questions:vec![Question::default()]}));
            }>"New assessment"</button>
        })}
        {items.is_empty().then(||view!{<p class="empty-state">"No assessments yet."</p>})}
        {items.into_iter().map(|item|{
            let status=if panel.teacher{
                if !item.published {"Draft".into()}else if item.pending>0{format!("{} awaiting review",item.pending)}else{"Published".into()}
            }else if item.submitted{result(item.score,item.max_points,item.band)}else if item.expired{"Time expired".into()}else if panel.active{"Open".into()}else{"Closed".into()};
            view!{
                <button class="exam-row" disabled=move||panel.busy.get() on:click=move|_|panel.load(Some(item.id))>
                    <strong>{item.title}</strong>
                    <span>{format!("{} · {} {} · {} points",label(KINDS,&item.kind),item.question_count,if item.question_count==1{"question"}else{"questions"},item.max_points)}</span>
                    <b>{status}</b>
                </button>
            }
        }).collect_view()}
    }
}

fn manual_only(skill: &str) -> bool {
    matches!(skill, "writing" | "speaking" | "participation" | "homework")
}

pub(super) fn prepare(mut q: Question) -> Result<Question, &'static str> {
    if q.format == "manual" {
        q.correct = None;
    } else {
        q.rubric.clear();
        q.correct = q.correct.map(|v| v.trim().to_owned());
    }
    if q.format == "choice" {
        q.options = q
            .options
            .iter()
            .map(|o| o.trim().to_owned())
            .filter(|o| !o.is_empty())
            .collect();
        if !(2..=8).contains(&q.options.len())
            || !q.correct.as_ref().is_some_and(|k| q.options.contains(k))
            || q.options.iter().enumerate().any(|(i, s)| {
                s.chars().count() > 500
                    || q.options[..i]
                        .iter()
                        .any(|o| o.to_lowercase() == s.to_lowercase())
            })
        {
            return Err(
                "Use 2–8 distinct choices of up to 500 characters each. Copy one choice exactly into Correct answer.",
            );
        }
    } else {
        q.options.clear();
    }

    Ok(q)
}

#[component]
pub(super) fn QuestionPreview(q: Question) -> impl IntoView {
    view! {
        <p class="exam-copy">{q.prompt}</p>
        <p>{q.options.join(" · ")}</p>
        <strong>{q.correct.map(|key|format!("Answer key · {key}")).unwrap_or_else(||format!("Student rubric · {}",q.rubric))}</strong>
        <PrivateNotes q_explanation=q.explanation notes=q.marking_notes />
    }
}

#[component]
fn PrivateNotes(q_explanation: String, notes: String) -> impl IntoView {
    view! {
        {(!q_explanation.is_empty()).then(||view!{<p class="exam-copy"><strong>"Explanation · "</strong>{q_explanation}</p>})}
        {(!notes.is_empty()).then(||view!{<p class="exam-copy"><strong>"Marking notes · "</strong>{notes}</p>})}
    }
}

#[component]
fn Editor(panel: Panel, draft: Option<(i64, i64)>, paper: Paper) -> impl IntoView {
    let key = window().crypto().ok().map(|c| c.random_uuid());
    // A copied row must outlive the picker that created it.
    let editor = Owner::current().expect("assessment editor owner");
    let title = RwSignal::new(paper.title);
    let kind = RwSignal::new(paper.kind);
    let instructions = RwSignal::new(paper.instructions);
    let minutes = RwSignal::new(paper.minutes);
    let rows = RwSignal::new(
        paper
            .questions
            .into_iter()
            .map(RwSignal::new)
            .collect::<Vec<_>>(),
    );
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let mut questions = Vec::new();
        for row in rows.get_untracked() {
            let q = match prepare(row.get_untracked()) {
                Ok(q) => q,
                Err(message) => {
                    panel.error.set(message);
                    return;
                }
            };
            questions.push(q);
        }
        let paper = Paper {
            title: title.get_untracked().trim().to_owned(),
            kind: kind.get_untracked(),
            instructions: instructions.get_untracked(),
            minutes: minutes.get_untracked(),
            questions,
        };
        if let Some((id, version)) = draft {
            panel.fetch(
                Some(id),
                Some((
                    Request::patch(&panel.item(id)),
                    json!({"action":"edit","version":version,"paper":paper}),
                    "Draft updated.",
                )),
            );
        } else if let Some(key) = &key {
            panel.fetch(
                None,
                Some((
                    Request::post(&panel.url()).header("Idempotency-Key", key),
                    json!(paper),
                    "Draft saved.",
                )),
            );
        } else {
            panel
                .error
                .set("Use a secure browser connection to save your draft.");
        }
    };
    view! {
        <library::Picker api=panel.api question=true busy=Signal::derive(move||panel.busy.get() || rows.with(Vec::len)>=100)
            choose=Callback::new(move|entry:library::Entry|{
                if let Some(q)=entry.content.question{
                    rows.update(|v|{
                        if v.len()==1 && v[0].get_untracked()==Question::default(){v.clear();}
                        if v.len()<100 {v.push(editor.with(||RwSignal::new(q)));}
                    });
                    panel.notice.set("Question copied. Changes here apply only to this paper.");
                }
            }) />
        <form class="account-form" on:submit=save>
            <label>"Assessment title"<input required maxlength="200" prop:value=title.get_untracked() on:input=move|e|title.set(event_target_value(&e)) /></label>
            <label>"Assessment type"<select on:change=move|e|kind.set(event_target_value(&e))>
                {KINDS.iter().map(|&(value,name)|view!{<option value=value selected=kind.get_untracked()==value>{name}</option>}).collect_view()}
            </select></label>
            <label>"Time limit in minutes (optional)"<input type="number" min="1" max="480" prop:value=minutes.get_untracked().map(|n|n.to_string()).unwrap_or_default()
                on:input=move|e|minutes.set(event_target_value(&e).parse().ok()) /></label>
            <small>"Leave blank for untimed work. Set individual extra minutes in Students before the learner starts. Expired work is not submitted automatically."</small>
            <label>"Instructions (optional)"<textarea maxlength="4000" prop:value=instructions.get_untracked() on:input=move|e|instructions.set(event_target_value(&e)) /></label>
            <For each=move||rows.get() key=|q|*q children=move|row|view!{<QuestionEditor row=row rows=rows />} />
            <div class="course-actions">
                <button type="button" class="secondary-button" disabled=move||{rows.with(Vec::len)>=100 || panel.busy.get()}
                    on:click=move|_|rows.update(|v|v.push(RwSignal::new(Question::default())))>"Add question"</button>
                <button class="primary-button" disabled=move||panel.busy.get()>"Save draft"</button>
            </div>
        </form>
    }
}

#[component]
pub(super) fn QuestionEditor(
    row: RwSignal<Question>,
    rows: RwSignal<Vec<RwSignal<Question>>>,
) -> impl IntoView {
    let initial = row.get_untracked();
    let show_notes = !initial.explanation.is_empty() || !initial.marking_notes.is_empty();
    let manual = move || row.with(|q| q.format == "manual");
    let choice = move || row.with(|q| q.format == "choice");
    view! {
        <fieldset class="account-form exam-card">
            <legend>{move||format!("Question {}",1+rows.with(|v|v.iter().position(|r|*r==row).unwrap_or_default()))}</legend>
            <div class="exam-fields">
                <label>"Skill"<select on:change=move|e|row.update(|q|{
                    q.skill=event_target_value(&e);
                    if manual_only(&q.skill){q.format="manual".into();}
                })>
                    {SKILLS.iter().map(|&(value,name)|view!{<option value=value selected=initial.skill==value>{name}</option>}).collect_view()}
                </select></label>
                <label>"Points"<input type="number" required min="1" max="100" prop:value=initial.points
                    on:input=move|e|row.update(|q|q.points=event_target_value(&e).parse().unwrap_or_default()) /></label>
            </div>
            <label>"Scoring"<select disabled=move||row.with(|q|manual_only(&q.skill))
                on:change=move|e|row.update(|q|q.format=event_target_value(&e))>
                <option value="choice" prop:selected=choice>"Multiple choice"</option>
                <option value="short" prop:selected=move||row.with(|q|q.format=="short")>"Short answer"</option>
                <option value="manual" prop:selected=manual>"Teacher rubric"</option>
            </select></label>
            <label>"Prompt"<textarea required maxlength="8000" prop:value=initial.prompt on:input=move|e|row.update(|q|q.prompt=event_target_value(&e)) /></label>
            <Show when=choice>
                <label>"Choices (one per line)"<textarea required rows="4" prop:value=row.with_untracked(|q|q.options.join("\n"))
                    on:input=move|e|row.update(|q|q.options=event_target_value(&e).split('\n').map(str::to_owned).collect()) /></label>
            </Show>
            <Show when=manual fallback=move||view!{
                <label>"Correct answer"<input required maxlength="500" prop:value=row.with_untracked(|q|q.correct.clone().unwrap_or_default())
                    on:input=move|e|row.update(|q|q.correct=Some(event_target_value(&e))) /></label>
                <small>{move||if choice(){"Copy one of the choices exactly."}else{"Short answers ignore capitalization and spaces at the ends."}}</small>
            }>
                <label>"Rubric"<textarea required maxlength="4000" prop:value=row.with_untracked(|q|q.rubric.clone())
                    on:input=move|e|row.update(|q|q.rubric=event_target_value(&e)) /></label>
                <small>"Students see this rubric before answering."</small>
            </Show>
            <details class="private-notes" open=show_notes>
                <summary>"Private teacher notes"</summary>
                <label>"Explanation"<textarea maxlength="4000" prop:value=initial.explanation on:input=move|e|row.update(|q|q.explanation=event_target_value(&e)) /></label>
                <label>"Marking notes"<textarea maxlength="4000" prop:value=initial.marking_notes on:input=move|e|row.update(|q|q.marking_notes=event_target_value(&e)) /></label>
            </details>
            <Show when=move||{rows.with(Vec::len)>1}>
                <button type="button" class="link-button" on:click=move|_|rows.update(|v|v.retain(|r|*r!=row))>"Remove question"</button>
            </Show>
        </fieldset>
    }
}

#[component]
fn Assessment(panel: Panel, id: i64, detail: Detail) -> impl IntoView {
    let Detail {
        paper,
        published,
        version,
        mut submissions,
        timing,
    } = detail;
    let selected = panel.focus.get_untracked().and_then(|t| t.submission);
    if let Some(sid) = selected {
        submissions.retain(|s| s.id == sid);
    }
    let total = paper.questions.iter().map(|q| q.points).sum::<i32>();
    let name = label(KINDS, &paper.kind).to_owned();
    let questions = paper.questions.clone();
    let current = RwSignal::new(0usize);
    view! {
        <p class="eyebrow">{if total>0 {format!("{name} · {total} points")}else{name}}</p>
        {panel.teacher.then(||paper.minutes.map(|m|view!{<p>{format!("Time limit · {m} minutes plus individual extra time")}</p>}))}
        <h3>{paper.title.clone()}</h3>
        <p class="exam-copy">{paper.instructions.clone()}</p>
        {if panel.teacher || (!panel.active && submissions.is_empty()){
            view!{
                <details open=!published || submissions.is_empty()>
                    <summary>"Questions and scoring"</summary>
                    {paper.questions.iter().enumerate().map(|(index,q)|view!{
                        <div class="exam-card">
                            <Prompt index=index q=q.clone() />
                            {(!q.options.is_empty()).then(||view!{<p>{q.options.join(" · ")}</p>})}
                            {q.correct.clone().map(|key|view!{<strong>{format!("Answer key · {key}")}</strong>})}
                            <PrivateNotes q_explanation=q.explanation.clone() notes=q.marking_notes.clone() />
                        </div>
                    }).collect_view()}
                </details>
                {(!published && panel.active).then(||view!{
                    <p>"Publishing shares this assessment with the class and locks the questions and scoring."</p>
                    <div class="course-actions">
                        <button class="secondary-button" disabled=move||panel.busy.get()
                            on:click=move|_|panel.open(Page::Edit(Some((id,version)),paper.clone()))>"Edit draft"</button>
                        <button class="primary-button" disabled=move||panel.busy.get() on:click=move|_|{
                            if window().confirm_with_message("Publish to the whole class? You cannot change this paper afterward.").unwrap_or(false){
                                panel.fetch(Some(id),Some((Request::patch(&panel.item(id)),json!({"action":"publish","version":version}),"Published to the class.")));
                            }
                        }>"Publish assessment"</button>
                    </div>
                })}
                {(panel.teacher && published && submissions.is_empty()).then(||view!{<p class="empty-state">"No submissions yet."</p>})}
            }.into_any()
        }else if let Some(clock)=timing && clock.deadline.is_none(){
            view!{
                <p>{format!("You have {} minutes from the moment you start. Time continues if you leave or disconnect. Submit before time runs out. Drafts are not submitted automatically.",clock.minutes)}</p>
                <button class="primary-button" disabled=move||panel.busy.get() on:click=move|_|panel.fetch(Some(id),Some((Request::post(&format!("{}/start",panel.item(id))),json!({}),"Attempt started.")))>"Start assessment"</button>
            }.into_any()
        }else if submissions.is_empty() && paper.questions.is_empty(){
            view!{<p role="status">{drafts::EXPIRED}</p>}.into_any()
        }else if submissions.is_empty(){
            view!{<AnswerForm panel=panel id=id questions=paper.questions timing=timing />}.into_any()
        }else{().into_any()}}
        {(!submissions.is_empty()).then(||view!{
            {selected.and_then(|_|submissions.first()?.student.clone()).map(|name|view!{<h4>{name}</h4>})}
            {(panel.teacher && selected.is_none()).then(||view!{
                <div class="account-form">
                    <label>"Student submission"<select disabled=move||panel.busy.get() on:change=move|e|{if drafts::can_leave(){current.set(event_target_value(&e).parse().unwrap_or_default());}else{event_target::<web_sys::HtmlSelectElement>(&e).set_selected_index(current.get_untracked() as i32);}}>
                        {submissions.iter().enumerate().map(|(i,s)|view!{
                            <option value=i>{format!("{} · {}",s.student.as_deref().unwrap_or_default(),result(s.score,total,s.band.clone()))}</option>
                        }).collect_view()}
                    </select></label>
                    <small>"Draft feedback stays private until you return the grade."</small>
                </div>
            })}
            <For each=move||submissions.get(current.get()).cloned() key=|work|work.id
                children=move|work|view!{<Review panel=panel id=id questions=questions.clone() work=work total=total />} />
        })}
    }
}

#[component]
fn Prompt(index: usize, q: Question) -> impl IntoView {
    view! {
        <strong>{format!("{}. {} · {} {}",index+1,label(SKILLS,&q.skill),q.points,if q.points==1{"point"}else{"points"})}</strong>
        <p class="exam-copy">{q.prompt}</p>
        {(!q.rubric.is_empty()).then(||view!{<div class="rubric"><strong>"Rubric"</strong><p class="exam-copy">{q.rubric}</p></div>})}
    }
}

#[component]
fn AnswerForm(
    panel: Panel,
    id: i64,
    questions: Vec<Question>,
    timing: Option<Timing>,
) -> impl IntoView {
    let count = questions.len();
    let answers = RwSignal::new(vec![String::new(); count]);
    let draft = drafts::Draft::connect(
        panel.api,
        panel.course,
        format!("answers/{id}/1"),
        true,
        move || json!({"answers":answers.get()}),
        move |mut data| {
            if let Ok(values) = serde_json::from_value::<Vec<String>>(data["answers"].take())
                && values.len() == count
            {
                answers.set(values);
            }
        },
    );
    let remaining = RwSignal::new(None::<i64>);
    if let Some(clock) = timing
        && let Some(deadline) = clock.deadline
    {
        let start = js_sys::Date::now();
        let tick = move || {
            let elapsed = ((js_sys::Date::now() - start) / 1000.) as i64;
            remaining.try_set(Some((deadline - clock.server_time - elapsed).max(0)));
        };
        tick();
        if let Ok(interval) = set_interval_with_handle(tick, std::time::Duration::from_secs(1)) {
            on_cleanup(move || interval.clear());
        }
    }
    let expired = move || remaining.get() == Some(0);
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        if !draft.ready() || expired() {
            return;
        }
        if answers.with_untracked(|v| v.iter().any(|s| s.trim().is_empty())) {
            panel.error.set("Answer every question before submitting.");
            return;
        }
        if window()
            .confirm_with_message("Submit these answers? This is your only attempt.")
            .unwrap_or(false)
        {
            panel.fetch(
                Some(id),
                Some((
                    Request::post(&format!("{}/submissions", panel.item(id))),
                    json!({"draft_version":draft.version(),"answers":answers.get_untracked()}),
                    "Answers submitted.",
                )),
            );
        }
    };
    view! {
        <form class="account-form" on:submit=submit>
            <p>"You have one attempt. Only Submit answers makes your work final."</p>
            <div class="attempt-status">
            {timing.and_then(|clock|clock.deadline).map(|d|view!{
                <strong role="timer">{move||remaining.get().map(|s|format!("{}:{:02} remaining · Submit by {}",s/60,s%60,assignments::local_time(d)))}</strong>
                <span role="alert">{move||match remaining.get(){
                    Some(0)=>drafts::EXPIRED,
                    Some(1..=60)=>"One minute or less remaining. Submit soon.",
                    Some(61..=300)=>"Five minutes or less remaining.",
                    _=>"",
                }}</span>
            })}
            {draft.notice()}
            </div>
            <fieldset class="account-form" disabled=move||panel.busy.get() || !draft.editable() || expired()>
            {questions.into_iter().enumerate().map(|(i,q)|{
                let update=move|value|answers.update(|v|v[i]=value);
                let value=move||answers.with(|v|v[i].clone());
                let name=format!("{} · Question {} · {}",if q.format=="manual"{"Your response"}else{"Your answer"},i+1,q.prompt);
                view!{
                    <div class="exam-card">
                        <Prompt index=i q=q.clone() />
                        {match q.format.as_str(){
                            "choice"=>view!{
                                <label>"Your answer"<select required aria-label=name prop:value=value on:change=move|e|update(event_target_value(&e))>
                                    <option value="">"Select an answer"</option>
                                    {q.options.into_iter().map(|o|view!{<option value=o>{o.clone()}</option>}).collect_view()}
                                </select></label>
                            }.into_any(),
                            "short"=>view!{<label>"Your answer"<input required aria-label=name prop:value=value maxlength="500" on:input=move|e|update(event_target_value(&e)) /></label>}.into_any(),
                            _=>view!{
                                {(q.skill=="speaking").then(||view!{<p>"Speak to your teacher in class and add notes about your response here."</p>})}
                                <label>"Your response"<textarea aria-label=name prop:value=value rows="6" required maxlength="20000" on:input=move|e|update(event_target_value(&e)) /></label>
                            }.into_any()
                        }}
                    </div>
                }
            }).collect_view()}
            <button class="primary-button" disabled=move||!draft.ready()>"Submit answers"</button>
            </fieldset>
        </form>
    }
}

fn breakdown(questions: &[Question], marks: &[Option<i32>]) -> String {
    SKILLS
        .iter()
        .filter_map(|(skill, name)| {
            let mut total = 0;
            let mut earned = 0;
            for (q, mark) in questions
                .iter()
                .zip(marks)
                .filter(|(q, _)| q.skill == *skill)
            {
                total += q.points;
                earned += mark.unwrap_or_default();
            }
            (total > 0).then(|| format!("{name} {earned}/{total}"))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[component]
fn Review(
    panel: Panel,
    id: i64,
    questions: Vec<Question>,
    work: Submission,
    total: i32,
) -> impl IntoView {
    let grading = panel.teacher && panel.active && work.feedback.is_none();
    let writing = questions.iter().any(|q| q.skill == "writing");
    let speaking = questions.iter().any(|q| q.skill == "speaking");
    let editor = feedback::Editor::new();
    let marks = RwSignal::new(vec![None::<i32>; questions.len()]);
    let feedback = RwSignal::new(String::new());
    let band = RwSignal::new(String::new());
    let count = questions.len();
    let draft = drafts::Draft::connect(
        panel.api,
        panel.course,
        format!("grade/{id}/{}", work.id),
        grading,
        move || {
            editor.draft(json!({"feedback":feedback.get(),"marks":marks.get(),"band":band.get()}))
        },
        move |mut data| {
            editor.restore(&data);
            feedback.set(data["feedback"].as_str().unwrap_or_default().into());
            band.set(data["band"].as_str().unwrap_or_default().into());
            if let Ok(values) = serde_json::from_value::<Vec<Option<i32>>>(data["marks"].take())
                && values.len() == count
            {
                marks.set(values);
            }
        },
    );
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        if !grading || !draft.ready() || !editor.ready() {
            return;
        }
        if feedback.with_untracked(|s| s.trim().is_empty()) {
            panel.error.set("Add feedback before returning this grade.");
            return;
        }
        if window()
            .confirm_with_message("Share this final grade and feedback with the student?")
            .unwrap_or(false)
        {
            let body = json!({"draft_version":draft.version(),"marking":editor.marking.get_untracked(),"approve_estimates":editor.approved.get_untracked(),"marks":marks.get_untracked(),"feedback":feedback.get_untracked(),"band":band.get_untracked().parse::<f64>().ok()});
            let url = format!("{}/submissions/{}", panel.item(id), work.id);
            panel.fetch(
                Some(id),
                Some((Request::patch(&url), body, "Grade and feedback returned.")),
            );
        }
    };
    view! {
        <section class="exam-result">
            <small>{format!("Submitted {}",assignments::local_time(work.submitted_at))}</small>
            <h4>{result(work.score,total,work.band)}</h4>
            {work.score.map(|_|view!{<p>{breakdown(&questions,&work.marks)}</p>})}
            {work.ielts_feedback.clone().map(|released|view!{<feedback::Results released=released />})}
            {work.feedback.map(|f|view!{<strong>"Teacher feedback"</strong><p class="exam-copy">{f}</p>})}
        </section>
        <form class="account-form" on:submit=submit>
            {grading.then(||draft.notice())}
            <fieldset class="account-form" disabled=move||grading && (panel.busy.get() || !draft.editable())>
            {questions.into_iter().enumerate().map(|(i,q)|view!{
                <div class="exam-card">
                    <Prompt index=i q=q.clone() />
                    <strong>"Submitted answer"</strong>
                    {work.answers.get(i).cloned().map(|text|if grading && q.skill=="writing" {
                        view!{<feedback::Annotate editor=editor source=work.id answer=i text=text />}.into_any()
                    }else{
                        view!{<feedback::ReturnedText text=text answer=i released=work.ielts_feedback.clone() />}.into_any()
                    })}
                    <PrivateNotes q_explanation=q.explanation notes=q.marking_notes />
                    {q.correct.map(|key|view!{<p>{format!("Answer key · {key}")}</p>})}
                    {if let Some(Some(points))=work.marks.get(i){
                        view!{<strong>{format!("{points} / {} points",q.points)}</strong>}.into_any()
                    }else if grading{
                        view!{<label>{format!("Question {} · Award points (0–{})",i+1,q.points)}<input type="number" required min="0" max=q.points prop:value=move||marks.with(|v|v[i].map(|n|n.to_string()).unwrap_or_default())
                            on:input=move|e|marks.update(|v|v[i]=event_target_value(&e).parse().ok()) /></label>}.into_any()
                    }else{view!{<small>"Awaiting teacher review"</small>}.into_any()}}
                </div>
            }).collect_view()}
            {grading.then(||view!{
                {(writing || speaking).then(||view!{<feedback::Rubrics editor=editor writing=writing speaking=speaking />})}
                <dashboard::SavedComments feedback=feedback />
                <label>"Feedback"<textarea required maxlength="4000" prop:value=move||feedback.get() on:input=move|e|feedback.set(event_target_value(&e)) /></label>
                <label>"Indicative IELTS band (optional)"<input type="number" min="0" max="9" step="0.5" prop:value=move||band.get() on:input=move|e|band.set(event_target_value(&e)) /></label>
                <small>"Use half steps from 0 to 9. Grades and feedback are final."</small>
                <button class="primary-button" disabled=move||!draft.ready() || !editor.ready()>"Return grade"</button>
            })}
            </fieldset>
        </form>
    }
}
