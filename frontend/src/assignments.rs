use super::*;
use accounts::{Api, Payload};
use gloo_net::http::RequestBuilder;
use js_sys::Date;
use lessons::{Download, Material};
use serde_json::{Value, json};
use web_sys::HtmlInputElement;

#[path = "speaking.rs"]
mod speaking;
#[path = "transcriber.rs"]
pub(crate) mod transcriber;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize, Default)]
enum SpeechProvider {
    #[default]
    OpenAI,
    Groq,
}

impl SpeechProvider {
    fn name(self) -> &'static str {
        match self {
            Self::OpenAI => "OpenAI",
            Self::Groq => "Groq",
        }
    }

    fn preview_info(self) -> &'static str {
        match self {
            Self::OpenAI => {
                "OpenAI uses the recording and questions to draft a transcript and comments on all four Speaking criteria."
            }
            Self::Groq => {
                "Groq transcribes the recording, then uses the transcript and questions for feedback. Check pronunciation and pace by listening."
            }
        }
    }
}

#[derive(Clone, Deserialize)]
struct Task {
    id: i64,
    title: String,
    instructions: String,
    due_at: i64,
    recipient: Option<String>,
    resource: Option<Material>,
    pending: i64,
    latest: Option<String>,
    speaking: bool,
    #[serde(default)]
    skill: String,
    speech_provider: Option<SpeechProvider>,
}

impl Task {
    fn action_count(&self, teacher: bool) -> i64 {
        if teacher {
            self.pending
        } else {
            i64::from(matches!(
                self.latest.as_deref(),
                None | Some("Correction requested")
            ))
        }
    }
}

#[derive(Clone, Deserialize)]
struct Attempt {
    id: i64,
    attempt: i32,
    student_id: Option<i64>,
    student: Option<String>,
    answer: String,
    file: Option<Material>,
    submitted_at: i64,
    late: bool,
    feedback: Option<String>,
    score: Option<i32>,
    revision_requested: bool,
    reviewed_at: Option<i64>,
    ielts_feedback: Option<ielts_feedback::Released>,
    allow_transcription: bool,
    #[serde(default)]
    speech_provider: SpeechProvider,
    draft_transcript: Option<String>,
    transcript: Option<String>,
}

pub(super) fn local_time(seconds: i64) -> String {
    Date::new(&((seconds as f64) * 1000.0).into())
        .to_locale_string("en-GB", &leptos::wasm_bindgen::JsValue::UNDEFINED)
        .into()
}

#[derive(Clone, Copy)]
struct Panel {
    board: dashboard::Board,
    focus: RwSignal<Option<dashboard::Target>>,
    api: Api,
    course: i64,
    teacher: bool,
    active: bool,
    now: RwSignal<f64>,
    tasks: RwSignal<Option<Vec<Task>>>,
    selected: RwSignal<Option<i64>>,
    attempts: RwSignal<Option<Vec<Attempt>>>,
    composing: RwSignal<bool>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
    notice: RwSignal<&'static str>,
}

impl Panel {
    fn url(self) -> String {
        format!("{API_BASE_URL}/api/courses/{}/assignments", self.course)
    }
    fn history(self, id: i64) -> String {
        format!("{}/{id}/attempts", self.url())
    }
    fn refresh(self, selected: Option<i64>) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        if selected != self.selected.get_untracked() {
            self.attempts.set(None);
        }
        self.selected.set(selected);
        self.now.set(Date::now());
        spawn_local(async move {
            let result = self
                .api
                .send::<Vec<Task>>(Request::get(&self.url()), None)
                .await;
            if self.busy.is_disposed() {
                return;
            }
            match result {
                Ok(mut items) => {
                    // Preserve deadline order inside each group.
                    if self.active {
                        items.sort_by_key(|task| task.action_count(self.teacher) == 0);
                    }
                    self.tasks.set(Some(items));
                    if let Some(id) = selected {
                        let response = self.api.send(Request::get(&self.history(id)), None).await;
                        if self.busy.is_disposed() {
                            return;
                        }
                        match response {
                            Ok(attempts) => self.attempts.set(Some(attempts)),
                            Err(error) => self.error.set(error),
                        }
                    }
                }
                Err(error) => {
                    // A connection failure must leave unsent edits mounted for retry.
                    if matches!(error, accounts::UNAVAILABLE | accounts::FORBIDDEN) {
                        self.tasks.set(None);
                    }
                    self.error.set(error);
                }
            }
            self.busy.set(false);
        });
    }

    fn save(
        self,
        request: RequestBuilder,
        mut data: Value,
        upload: Option<Attachment>,
        id: Option<i64>,
        message: &'static str,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        self.notice.set("");
        spawn_local(async move {
            if let Some(file) = upload {
                let result = file.stage(self.api, Some(self.course), id, false).await;
                if self.busy.is_disposed() {
                    return;
                }
                match result {
                    Ok(value) => {
                        data[if id.is_some() {
                            "file_id"
                        } else {
                            "resource_id"
                        }] = json!(value)
                    }
                    Err(reason) => {
                        self.busy.set(false);
                        self.error.set(reason);
                        return;
                    }
                }
            }
            let result = self.api.send::<i64>(request, Some(data)).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(_) => {
                    self.notice.set(message);
                    if self.teacher {
                        self.board.refresh();
                    }
                    self.composing.set(false);
                    // Do not reopen the previous attempt while its history reloads.
                    if !self.teacher {
                        self.attempts.set(None);
                    }
                    self.refresh(id);
                }
                Err(reason) => self.error.set(reason),
            }
        });
    }
}

#[component]
pub(super) fn Assignments(api: Api, course: i64, teacher: bool, active: bool) -> impl IntoView {
    let now = RwSignal::new(Date::now());
    if !teacher
        && active
        && let Ok(timer) = set_interval_with_handle(
            move || {
                now.try_set(Date::now());
            },
            std::time::Duration::from_secs(60),
        )
    {
        on_cleanup(move || timer.clear());
    }
    let api=api
        .with_conflict("This work changed or the upload expired. Refresh assignments or choose the file again.")
        .with_validation("Choose a future deadline and an active student or the whole class.");
    let board = expect_context::<dashboard::Board>();
    let panel = Panel {
        board,
        focus: RwSignal::new(None),
        api,
        course,
        teacher,
        active,
        now,
        tasks: RwSignal::new(None),
        selected: RwSignal::new(None),
        attempts: RwSignal::new(None),
        composing: RwSignal::new(false),
        busy: RwSignal::new(false),
        error: RwSignal::new(""),
        notice: RwSignal::new(""),
    };
    board.on_link(course, false, panel.busy, move |target| {
        panel.notice.set("");
        panel.focus.set(target);
        panel.refresh(target.map(|t| t.item));
    });
    let action_count = Memo::new(move |_| {
        panel.tasks.with(|data| {
            data.as_ref().map_or(0, |items| {
                items
                    .iter()
                    .map(|task| task.action_count(teacher))
                    .sum::<i64>()
            })
        })
    });
    let tasks = move || {
        let focus = panel.focus.get();
        panel
            .tasks
            .get()
            .unwrap_or_default()
            .into_iter()
            .filter(move |task| focus.is_none_or(|t| t.item == task.id))
    };
    let busy = move || panel.busy.get();
    view! {
        <section class="assignments">
            {move||panel.focus.get().filter(|t|t.submission.is_some()).map(|target|view!{<dashboard::ReviewNavigation target=target />})}
            <div class="section-heading">
                <h2>"Assignments"
                    <Show when=move ||active && action_count.get()!=0>
                        <span class="action-count">{move ||format!("{} {}",action_count.get(), if teacher {"to review"} else {"to do"})}</span>
                    </Show>
                </h2>
                <button type="button" class="link-button" disabled=busy on:click=move |_| {
                    if drafts::can_leave(){panel.notice.set(""); panel.focus.set(None);panel.refresh(panel.selected.get_untracked());}
                }>{move||if panel.focus.get().is_some(){"Show all assignments"}else{"Refresh assignments"}}</button>
            </div>
            {(teacher && active).then(||view!{
                <button class="secondary-button" disabled=move ||busy() || panel.composing.get()
                    on:click=move |_|{if !drafts::can_leave(){return;}panel.focus.set(None);panel.composing.set(true);panel.error.set("");panel.notice.set("");panel.selected.set(None);}>"New assignment"</button>
            })}
            <Show when=move || panel.composing.get()><TaskEditor panel=panel /></Show>
            <Show when=busy><p role="status">"Updating assignments…"</p></Show>
            <Show when=move || !panel.notice.get().is_empty()><p class="success-message" role="status">{move|| panel.notice.get()}</p></Show>
            <Show when=move || !panel.error.get().is_empty()><p class="error-message" role="alert">{move||panel.error.get()}</p></Show>
            <Show when=move ||panel.tasks.with(|tasks|tasks.as_ref().is_some_and(Vec::is_empty))>
                <p class="empty-state">"No assignments yet."</p>
            </Show>
            <Show when=move ||!busy() && panel.focus.get().is_some_and(|target|panel.tasks.with(|ts|ts.as_ref().is_some_and(|ts|!ts.iter().any(|t|t.id==target.item))))>
                <p role="status">"This assignment is no longer available."</p>
            </Show>
            <For each=tasks key=|t|(t.id,t.latest.clone(),t.recipient.clone(),t.speech_provider)
                children=move |task|view!{<TaskCard panel=panel task=task />} />
        </section>
    }
}

#[component]
fn TaskCard(panel: Panel, task: Task) -> impl IntoView {
    let id = task.id;
    let speaking = task.speaking;
    let writing = !speaking && matches!(task.skill.as_str(), "writing" | "homework");
    let provider = task.speech_provider;
    let open = move || panel.selected.get() == Some(id);
    // New submissions can change the count during a refresh. Keep the feedback form mounted.
    let count = Memo::new(move |_| {
        panel.tasks.with(|tasks| {
            tasks
                .as_ref()
                .and_then(|list| list.iter().find(|item| item.id == id))
                .map_or(0, |item| item.action_count(panel.teacher))
        })
    });
    let attention = move || panel.active && count.get() > 0;
    let needs_work = !panel.teacher && panel.active && task.action_count(false) > 0;
    let status = move || {
        if panel.teacher {
            match count.get() {
                0 => "No pending reviews".to_owned(),
                pending => format!("{pending} to review"),
            }
        } else {
            task.latest.clone().unwrap_or_else(|| "Not started".into())
        }
    };
    // Show this learner's correction history alongside the selected attempt.
    let attempts = move || {
        let focus = panel.focus.get();
        panel
            .attempts
            .get()
            .unwrap_or_default()
            .into_iter()
            .filter(move |a| {
                focus.is_none_or(|t| {
                    t.student_id.is_none()
                        || (t.student_id == a.student_id
                            && (t.submission.is_none_or(|id| id == a.id)
                                || a.reviewed_at.is_some()))
                })
            })
    };
    let deadline = local_time(task.due_at);
    let reminder = move || {
        let seconds = task.due_at as f64 - panel.now.get() / 1000.0;
        if !needs_work {
            ""
        } else if seconds < 0.0 {
            " · Overdue"
        } else if seconds <= 86400.0 {
            " · Due within 24 hours"
        } else {
            ""
        }
    };
    view! {
        <article class="homework">
            <button class="task-summary" disabled=move||panel.busy.get() || panel.composing.get()
                aria-expanded=move ||open().to_string() on:click=move |_|{
                    panel.notice.set("");
                    if !drafts::can_leave(){return;}
                    if open(){panel.focus.set(None);panel.selected.set(None);}else{panel.refresh(Some(id));}
                }>
                <span class="task-title">{task.title}</span>
                {speaking.then(||view!{<span class="course-status">"Speaking"</span>})}
                <span class="course-status" class:attention=attention>{status}</span>
                <span class="task-date">{format!("Due {deadline}")}<strong>{reminder}</strong></span>
                {panel.teacher.then(||view!{<span class="task-date">{task.recipient.unwrap_or_else(||"Whole class".into())}</span>})}
            </button>
            <div hidden=move||!open()>
                <p class="task-copy">{task.instructions}</p>
                {task.resource.map(|file|view!{<Download api=panel.api file=file assignment_course=panel.course />})}
                <Show when=open>
                    <Show when=move ||panel.attempts.with(Option::is_some)>
                        {(!panel.teacher && panel.active).then(||view!{
                            <For each=move ||panel.attempts.with(|items|match items.as_ref()?.first(){
                                None=>Some(1),
                                Some(last) if last.revision_requested=>last.attempt.checked_add(1),
                                _=>None,
                            }) key=|n|*n children=move|attempt|view!{<Answer panel=panel id=id attempt=attempt speaking=speaking provider=provider />} />
                        })}
                        <Show when=move ||attempts().next().is_none()>
                            {panel.teacher.then(||view!{<p>"No submissions yet."</p>})}
                        </Show>
                        <Show when=move ||attempts().next().is_some()>
                            <h3>{if panel.teacher {"Submissions"}else{"Submission history"}}</h3>
                        </Show>
                        <For each=attempts key=|a|(a.id,a.reviewed_at,a.draft_transcript.is_some())
                            children=move |item|view!{<AttemptCard panel=panel id=id item=item speaking=speaking writing=writing provider=provider />} />
                    </Show>
                </Show>
            </div>
        </article>
    }
}

// A retry after a lost form response must use the same private upload ID.
#[derive(Clone, Copy)]
struct Attachment {
    input: NodeRef<leptos::html::Input>,
    uploaded: RwSignal<Option<i64>>,
    key: RwSignal<Option<String>>,
    audio: RwSignal<Option<web_sys::File>, LocalStorage>,
}

impl Attachment {
    fn new() -> Self {
        Self {
            input: NodeRef::new(),
            uploaded: RwSignal::new(None),
            key: RwSignal::new(None),
            audio: RwSignal::new_local(None),
        }
    }
    fn file(self) -> Option<web_sys::File> {
        self.audio.get_untracked().or_else(|| {
            self.input
                .get_untracked()
                .and_then(|e: HtmlInputElement| e.files())
                .and_then(|files| files.get(0))
        })
    }
    async fn stage(
        self,
        api: Api,
        course: Option<i64>,
        id: Option<i64>,
        teacher_audio: bool,
    ) -> Result<Option<i64>, &'static str> {
        if let Some(saved) = self.uploaded.get_untracked() {
            return Ok(Some(saved));
        }
        let Some(file) = self.file() else {
            return Ok(None);
        };
        if file.size() == 0.0 || file.size() > 209715200.0 {
            return Err("Choose a non-empty file up to 200 MiB.");
        }
        let key = match self.key.get_untracked() {
            Some(key) => key,
            None => {
                let key = window()
                    .crypto()
                    .map_err(|_| "Use a secure connection to upload files.")?
                    .random_uuid();
                self.key.set(Some(key.clone()));
                key
            }
        };
        let mut request = Request::post(&format!("{}/assignment-files", workspace_url(course)))
            .header("Idempotency-Key", &key)
            .header(
                "X-Material-Name",
                &percent_encoding::utf8_percent_encode(
                    &file.name(),
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string(),
            );
        if let Some(assignment) = id {
            request = request.query([("assignment_id", assignment.to_string())]);
        }
        if teacher_audio {
            request = request.query([("speaking", "true")]);
        }
        let response = api.fetch(request, Some(Payload::File(file))).await?;
        let saved = response
            .json::<i64>()
            .await
            .map_err(|_| "Upload interrupted. Please retry.")?;
        self.uploaded.try_set(Some(saved));
        Ok(Some(saved))
    }
}

#[component]
fn FileField(file: Attachment, label: &'static str) -> impl IntoView {
    view! {<label>{label}
        <input type="file" node_ref=file.input accept=".pdf,.docx,.pptx,.jpg,.jpeg,.png,.wav,.mp3,.mp4"
            on:change=move |_|{file.key.set(None);file.uploaded.set(None);}/>
        <small>"PDF, DOCX, PPTX, JPEG, PNG, WAV, MP3 or MP4 · up to 200 MiB"</small>
    </label>}
}

#[derive(Deserialize)]
struct Roster {
    students: Vec<Member>,
}
#[derive(Deserialize)]
struct Member {
    student_id: i64,
    display_name: String,
    email: String,
    status: String,
    eligible: bool,
}

#[component]
fn TaskEditor(panel: Panel) -> impl IntoView {
    let members = RwSignal::new(None::<Vec<Member>>);
    let recipient = RwSignal::new(String::new());
    let title = RwSignal::new(String::new());
    let instructions = RwSignal::new(String::new());
    let due = RwSignal::new(String::new());
    let speaking = RwSignal::new(false);
    let skill = RwSignal::new("homework".to_string());
    let key = window().crypto().ok().map(|c| c.random_uuid());
    let file = Attachment::new();
    spawn_local(async move {
        let result = panel
            .api
            .send::<Roster>(
                Request::get(&format!(
                    "{API_BASE_URL}/api/courses/{}/enrollments",
                    panel.course
                )),
                None,
            )
            .await;
        if members.is_disposed() {
            return;
        }
        match result {
            Ok(roster) => members.set(Some(roster.students)),
            Err(message) => panel.error.set(message),
        }
    });
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let Some(key) = key.as_deref() else {
            panel
                .error
                .set("Use a secure connection to create assignments.");
            return;
        };
        let student_id = match recipient.get_untracked().as_str() {
            "class" => None,
            value => match value.parse::<i64>() {
                Ok(id) => Some(id),
                Err(_) => {
                    panel.error.set("Select the whole class or one student.");
                    return;
                }
            },
        };
        let timestamp = Date::parse(&due.get_untracked());
        if !timestamp.is_finite() {
            panel.error.set("Choose a valid deadline.");
            return;
        }
        let data = json!({"title":title.get_untracked(),"instructions":instructions.get_untracked(),
            "due_at":(timestamp/1000.0) as i64,"student_id":student_id,"speaking":speaking.get_untracked(),"skill":if speaking.get_untracked(){"homework".to_string()}else{skill.get_untracked()}});
        panel.save(
            Request::post(&panel.url()).header("Idempotency-Key", key),
            data,
            Some(file),
            None,
            "Assignment shared.",
        );
    };
    view! {
        <form on:submit=submit>
            <fieldset class="account-form" disabled=move||panel.busy.get()>
                <label>"Assignment title"<input required maxlength="200" on:input=move|e|title.set(event_target_value(&e)) /></label>
                <label>"Instructions"<textarea required rows="4" maxlength="20000" on:input=move|e|instructions.set(event_target_value(&e)) /></label>
                <label>"Assign to"
                    <select required on:change=move|e|{
                        let value=event_target_value(&e);
                        recipient.set(value);
                    }>
                        <option value="">"Choose recipients"</option>
                        <option value="class">"Whole class"</option>
                        {move||members.with(|v|v.as_ref().map(|list|list.iter().filter(|m|m.eligible && m.status=="active")
                            .map(|m|view!{<option value=m.student_id.to_string()>{format!("{} · {}",m.display_name,m.email)}</option>}).collect_view()))}
                    </select>
                </label>
                <label>"Due date and time (local)"<input type="datetime-local" required on:input=move|e|due.set(event_target_value(&e)) /></label>
                <label class="toggle"><input type="checkbox" on:change=move|e|speaking.set(event_target_checked(&e)) />"Speaking homework (audio required)"</label>
                <label hidden=move||speaking.get()>"Skill"
                    <select on:change=move|e|skill.set(event_target_value(&e))>
                        {assessments::SKILLS.iter().filter(|(id,_)|*id!="speaking").map(|&(id,name)|view!{
                            <option value=id selected=id=="homework">{name}</option>
                        }).collect_view()}
                    </select>
                </label>
                <FileField file=file label="Resource (optional)" />
                <div class="course-actions">
                    <button class="primary-button">"Assign work"</button>
                    <button class="link-button" type="button" on:click=move |_|{panel.composing.set(false);panel.error.set("");}>"Cancel"</button>
                </div>
            </fieldset>
        </form>
    }
}

#[component]
fn Answer(
    panel: Panel,
    id: i64,
    attempt: i32,
    speaking: bool,
    provider: Option<SpeechProvider>,
) -> impl IntoView {
    let consent = RwSignal::new(false);
    let recording = RwSignal::new(false);
    let answer = RwSignal::new(String::new());
    let draft = drafts::Draft::connect(
        panel.api,
        panel.course,
        format!("homework/{id}/{attempt}"),
        true,
        move || json!({"answer":answer.get()}),
        move |data| answer.set(data["answer"].as_str().unwrap_or_default().into()),
    );
    let file = Attachment::new();
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        if !draft.ready() {
            return;
        }
        if speaking && (recording.get_untracked() || file.audio.get_untracked().is_none()) {
            panel.error.set("Record or choose an audio file first.");
            return;
        }
        if answer.with_untracked(|a| a.trim().is_empty()) && file.file().is_none() {
            panel.error.set("Write an answer or attach a file.");
            return;
        }
        panel.save(
            Request::post(&panel.history(id)),
            json!({"draft_version":draft.version(),"attempt":attempt,"answer":answer.get_untracked(),"allow_transcription":consent.get_untracked(),"speech_provider":provider}),
            Some(file),
            Some(id),
            "Work submitted.",
        );
    };
    view! {
        <form on:submit=submit>
            {draft.notice()}
            <fieldset class="account-form" disabled=move || panel.busy.get() || !draft.editable()>
                <small>"Only your text is autosaved. Attach files or recordings again after reopening."</small>
                {(attempt>1 && !speaking).then(||view!{
                    <button class="link-button" type="button" disabled=move||!answer.with(String::is_empty) on:click=move |_|{
                        if let Some(previous)=panel.attempts.with_untracked(|items|items.as_ref()?.first().map(|a|a.answer.clone())){
                            answer.set(previous);
                        }
                    }>"Start with my previous answer"</button>
                })}
                <label>"Your answer"<textarea prop:value=move||answer.get() rows="5" maxlength="20000" on:input=move|e|answer.set(event_target_value(&e)) /></label>
                {if speaking{
                    view!{
                        <speaking::AudioInput file=file recording=recording consent=consent />
                        {provider.map(|service|view!{
                            <label class="toggle"><input type="checkbox" prop:checked=move||consent.get() disabled=move||file.audio.with(Option::is_none) on:change=move|e|consent.set(event_target_checked(&e)) />
                                {format!("Allow my teacher to send this recording to {} for a draft transcript (optional).",service.name())}</label>
                            <small>"You can submit without transcription. Your teacher reviews and grades your work."</small>
                        })}
                    }.into_any()
                }else{view!{<FileField file=file label="Your file (optional)" />}.into_any()}}
                <button class="primary-button" disabled=move||recording.get() || !draft.ready()>{if attempt==1 {"Submit work"}else{"Submit correction"}}</button>
            </fieldset>
        </form>
    }
}

#[component]
fn AttemptCard(
    panel: Panel,
    id: i64,
    item: Attempt,
    speaking: bool,
    writing: bool,
    provider: Option<SpeechProvider>,
) -> impl IntoView {
    let transcript = RwSignal::new(item.draft_transcript.clone().unwrap_or_default());
    let include = RwSignal::new(false);
    let generating = RwSignal::new(false);
    let allowed = item.allow_transcription;
    let provider = provider.filter(|p| *p == item.speech_provider);
    let has_draft = item.draft_transcript.is_some();
    let feedback = RwSignal::new(String::new());
    let score = RwSignal::new(String::new());
    let revision = RwSignal::new(false);
    let attempt = item.id;
    let grading = panel.teacher && panel.active && item.reviewed_at.is_none();
    let editor = feedback::Editor::new();
    let annotate = grading && writing && !item.answer.is_empty();
    let original = if writing && item.attempt > 1 && !item.answer.is_empty() {
        panel.attempts.with_untracked(|data| {
            data.as_ref()?
                .iter()
                .find(|a| a.student_id == item.student_id && a.attempt == 1 && !a.answer.is_empty())
                .cloned()
        })
    } else {
        None
    };
    let draft = drafts::Draft::connect(
        panel.api,
        panel.course,
        format!("review/{id}/{attempt}"),
        grading,
        move || {
            editor.draft(json!({"feedback":feedback.get(),"score":score.get(),"revision_requested":revision.get(),"transcript":transcript.get()}))
        },
        move |data| {
            editor.restore(&data);
            feedback.set(data["feedback"].as_str().unwrap_or_default().into());
            score.set(data["score"].as_str().unwrap_or_default().into());
            revision.set(data["revision_requested"].as_bool().unwrap_or_default());
            transcript.set(data["transcript"].as_str().unwrap_or_default().into());
            include.set(false);
        },
    );
    let review = move |e: SubmitEvent| {
        e.prevent_default();
        if !draft.ready() || !editor.ready() {
            return;
        }
        let points = match score.get_untracked().as_str() {
            "" => None,
            value => match value.parse::<i32>() {
                Ok(n) if (0..=100).contains(&n) => Some(n),
                _ => {
                    panel.error.set("Enter a whole score from 0 to 100.");
                    return;
                }
            },
        };
        if generating.get_untracked() {
            return;
        }
        let reviewed = include.get_untracked().then(|| transcript.get_untracked());
        if reviewed.as_ref().is_some_and(|text| text.trim().is_empty()) {
            panel
                .error
                .set("Enter a reviewed transcript or uncheck the sharing option.");
            return;
        }
        let data = json!({"draft_version":draft.version(),"marking":editor.marking.get_untracked(),"approve_estimates":editor.approved.get_untracked(),"transcript":reviewed,"feedback":feedback.get_untracked(),"score":points,"revision_requested":revision.get_untracked()});
        panel.save(
            Request::patch(&format!("{}/{attempt}", panel.history(id))),
            data,
            None,
            Some(id),
            "Feedback returned.",
        );
    };
    view! {
        <article class="work-attempt">
            {item.student.map(|name|view!{<strong>{name}</strong>})}
            <p class="task-date">{format!("Attempt {} · {}{}",item.attempt,local_time(item.submitted_at),if item.late{" · Late"}else{""})}</p>
            {original.map(|first|view!{
                <details class="compare">
                    <summary>"Compare with original"</summary>
                    <div class="versions">
                        <div><strong>"Original · Attempt 1"</strong>
                            <feedback::ReturnedText text=first.answer answer=0 released=first.ielts_feedback />
                        </div>
                        <div><strong>{format!("Revision · Attempt {}",item.attempt)}</strong>
                            <feedback::ReturnedText text=item.answer.clone() answer=0 released=item.ielts_feedback.clone() />
                        </div>
                    </div>
                </details>
            })}
            {(!annotate).then(||view!{<feedback::ReturnedText text=item.answer.clone() answer=0 released=item.ielts_feedback.clone() />})}
            {item.ielts_feedback.map(|released|view!{<feedback::Results released=released />})}
            {item.file.map(|file|view!{
                {speaking.then(||view!{<speaking::Playback api=panel.api course=Some(panel.course) id=file.id attempt=item.attempt />})}
                <Download file=file api=panel.api assignment_course=panel.course />
            })}
            {item.transcript.map(|text|view!{
                <strong>"Reviewed transcript"</strong><p class="task-copy">{text}</p>
            })}
            {item.feedback.map(|comment|view!{
                <div class="returned">
                    <strong>{if item.revision_requested {"Correction requested"} else {"Reviewed"}}</strong>
                    {item.score.map(|s|view!{<strong>{format!(" · {s}/100")}</strong>})}
                    <p class="task-copy">{comment}</p>
                    {item.reviewed_at.map(|date|view!{<small>{local_time(date)}</small>})}
                </div>
            })}
            {grading.then(||view!{
                <form on:submit=review>
                    {draft.notice()}
                    <fieldset class="account-form" disabled=move||panel.busy.get() || !draft.editable()>
                        <legend>{format!("Private feedback for attempt {}", item.attempt)}</legend>
                        {speaking.then(||view!{
                            <speaking::Transcript panel=panel id=id attempt=attempt allowed=allowed provider=provider has_draft=has_draft
                                text=transcript include=include generating=generating />
                        })}
                        {annotate.then(||view!{<feedback::Annotate editor=editor source=attempt answer=0 text=item.answer />})}
                        {(writing || speaking).then(||view!{<feedback::Rubrics editor=editor writing=writing speaking=speaking />})}
                        <dashboard::SavedComments feedback=feedback />
                        <label>"Feedback"<textarea required maxlength="4000" rows="3" prop:value=move||feedback.get() on:input=move|e|feedback.set(event_target_value(&e)) /></label>
                        <label>"Score out of 100 (optional)"<input type="number" min="0" max="100" step="1" prop:value=move||score.get() on:input=move|e|score.set(event_target_value(&e)) /></label>
                        <label class="toggle"><input type="checkbox" prop:checked=move||revision.get() on:change=move|e|revision.set(event_target_checked(&e)) />"Request correction"</label>
                        <button class="primary-button" disabled=move||generating.get() || !draft.ready() || !editor.ready()>"Return feedback"</button>
                    </fieldset>
                </form>
            })}
        </article>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_depends_on_role_and_latest_attempt() {
        let mut task: Task = serde_json::from_value(json!({
            "id":1, "title":"Writing", "instructions":"", "due_at":100, "pending":0,
            "speaking":false, "transcription_enabled":false
        }))
        .unwrap();
        assert_eq!(task.action_count(false), 1);
        assert_eq!(task.action_count(true), 0);
        task.pending = 2;
        assert_eq!(task.action_count(true), 2);
        for state in ["Submitted", "Submitted late", "Reviewed"] {
            task.latest = Some(state.to_owned());
            assert_eq!(task.action_count(false), 0);
        }
        task.latest = Some("Correction requested".to_owned());
        assert_eq!(task.action_count(false), 1);
    }
}
