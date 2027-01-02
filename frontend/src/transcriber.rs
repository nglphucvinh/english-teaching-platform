use super::*;
use ielts_feedback::Released;
use workspace::{Icon, ReviewTarget};
#[path = "feedback_style.rs"]
mod feedback_style;
#[path = "speaking_folders.rs"]
mod folders;
#[path = "overall.rs"]
mod overall;
#[path = "part_one.rs"]
mod part_one;
#[path = "pronunciation.rs"]
mod pronunciation;
#[path = "refinement.rs"]
mod refinement;
#[path = "transcript_feedback.rs"]
mod transcript_feedback;
use ielts_feedback::transcript::{Target, Tracking};

#[component]
pub(crate) fn Shortcut(open: Callback<(i64, &'static str)>) -> impl IntoView {
    let courses = expect_context::<Signal<Vec<Course>>>();
    let selected = RwSignal::new(None::<i64>);
    view! {
        <div class="voice-shortcut">
            <label>"Speaking transcriber"
                <select aria-label="Speaking course" on:change=move|e|selected.set(event_target_value(&e).parse().ok())>
                    <option value="">"Choose an active course"</option>
                    {move||courses.get().into_iter().filter(|c|c.status=="active").map(|c|view!{
                        <option value=c.id.to_string()>{c.title}</option>
                    }).collect_view()}
                </select>
            </label>
            <button type="button" class="secondary-button" disabled=move||selected.get().is_none()
                on:click=move|_|if let Some(id)=selected.get_untracked(){open.run((id,"Speaking"))}>"Open transcriber"</button>
        </div>
    }
}

#[derive(Clone, Deserialize)]
struct Item {
    folder_id: Option<i64>,
    folder_version: Option<i64>,
    id: i64,
    version: Option<i64>,
    student: Option<String>,
    saved_at: Option<i64>,
    title: String,
    part: String,
    requested: bool,
    allowed: bool,
    #[serde(default)]
    ai_mode: String,
    #[serde(default)]
    speech_provider: SpeechProvider,
    ai_status: Option<String>,
    #[serde(default)]
    automatic: bool,
    auto_clip: Option<[i32; 2]>,
    auto_stage: Option<String>,
    auto_error: Option<u16>,
    pronunciation_state: Option<pronunciation::JobState>,
    #[serde(default)]
    returned: bool,
}
impl Item {
    fn status(&self) -> &'static str {
        if self.returned {
            "Feedback returned"
        } else if self.ai_status.as_deref() == Some("working") {
            if self.automatic {
                part_one::stage_label(self.auto_stage.as_deref())
            } else {
                "Preparing private preview"
            }
        } else if let Some(stage) = self.auto_stage.as_deref() {
            match stage {
                "complete" => "Ready for review",
                "select" => "Transcript ready · Select learner audio",
                "protected" => "Review your saved comments",
                _ => "Partial draft · Review and retry",
            }
        } else if self.ai_status.as_deref() == Some("ready") {
            "Private preview ready"
        } else if self.ai_status.as_deref() == Some("failed") {
            "Preview needs attention"
        } else if self.ai_status.as_deref() == Some("cancelled") {
            "Manual review"
        } else if self.allowed && self.ai_mode == "request" {
            "Processing permission granted"
        } else if self.allowed {
            "Transcription allowed"
        } else if self.requested {
            "Permission requested"
        } else {
            "Private draft"
        }
    }
    fn label(&self) -> String {
        let part = if self.part == "mock" {
            "Full mock".to_owned()
        } else {
            format!("Part {}", self.part)
        };
        match &self.student {
            Some(name) => format!("{name} · {part}"),
            None => self
                .saved_at
                .map(|at| format!("{part} · {}", local_time(at)))
                .unwrap_or(part),
        }
    }
}
#[derive(Clone, Deserialize)]
struct Index {
    #[serde(default)]
    folders: Vec<folders::Folder>,
    items: Vec<Item>,
    speech_provider: Option<SpeechProvider>,
}
#[derive(Clone, Default, Deserialize, Serialize)]
struct Answer {
    transcript: String,
    note: String,
    seconds: Option<i32>,
}
#[derive(Clone, Deserialize)]
struct ResultView {
    answers: Vec<Answer>,
    feedback: String,
    report: Option<Released>,
    #[serde(default)]
    criteria: [String; 4],
    #[serde(default)]
    assisted: bool,
}
#[derive(Clone, Deserialize)]
struct Detail {
    #[serde(flatten)]
    item: Item,
    questions: Vec<String>,
    generated: Option<String>,
    #[serde(default)]
    pronunciation: pronunciation::CheckStatus,
    consent_version: i64,
    generation: Option<i64>,
    preview_item: Option<String>,
    #[serde(default)]
    can_retry: bool,
    #[serde(default)]
    cancelled: bool,
    released: Option<ResultView>,
}
#[derive(Clone)]
enum Screen {
    List(Vec<Item>),
    Tools,
    New(Option<&'static str>),
    Review(Box<Detail>),
}
#[derive(Clone, Copy)]
struct Desk {
    library: folders::Library,
    nav: Navigation,
    api: Api,
    course: Option<i64>,
    teacher: bool,
    active: bool,
    provider: StoredValue<Option<SpeechProvider>>,
    page: RwSignal<Option<Screen>>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
}
impl Desk {
    fn leave_review(self, home: bool) {
        self.nav.leave_review(move || {
            if !drafts::can_leave() {
                return;
            }
            if home {
                self.error.set("");
                self.show(Screen::Tools);
            } else {
                self.load(None, None);
            }
        });
    }

    fn show(self, screen: Screen) {
        self.page.set(Some(screen));
        if self.course.is_none() && self.nav.page.get_untracked() == Page::Tools {
            self.nav.go(Page::Tools);
        }
    }

    fn url(self) -> String {
        format!("{}/transcriber", workspace_url(self.course))
    }
    fn load(self, id: Option<i64>, action: Option<(RequestBuilder, Value, Option<Attachment>)>) {
        self.load_review(id, action, None);
    }

    fn load_review(
        self,
        id: Option<i64>,
        action: Option<(RequestBuilder, Value, Option<Attachment>)>,
        target: Option<ReviewTarget>,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        spawn_local(async move {
            let result = async {
                let mut selected = id;
                if let Some((request, mut data, file)) = action {
                    if let Some(file) = file {
                        let staged = file.stage(self.api, self.course, None, true).await?;
                        if self.busy.is_disposed() {
                            return Err(accounts::UNAVAILABLE);
                        }
                        data["file_id"] = json!(staged.ok_or("Choose a recording first.")?);
                    }
                    selected = Some(self.api.send::<i64>(request, Some(data)).await?);
                    if self.busy.is_disposed() {
                        return Err(accounts::UNAVAILABLE);
                    }
                    if self.course.is_none() && file.is_some(){self.library.uploaded();}
                    self.page.set(None);
                }
                if let Some(id) = selected {
                    let mut data: Detail = self
                        .api
                        .send(Request::get(&format!("{}/{id}", self.url())), None)
                        .await?;
                    match target {
                        Some(ReviewTarget::Pronunciation(job)) => data.pronunciation.follow(job)?,
                        Some(ReviewTarget::Preview(generation)) if data.generation!=Some(generation) || data.preview_item.is_none() => {
                            return Err("This preview notification is out of date. Open the latest review from history.");
                        }
                        _ => {}
                    }
                    Ok(Screen::Review(Box::new(data)))
                } else {
                    let data = self
                        .api
                        .send::<Index>(Request::get(&self.url()), None)
                        .await?;
                    if !self.busy.is_disposed() {
                        self.library.refresh(data.folders);
                        self.provider.set_value(data.speech_provider)
                    }
                    Ok(Screen::List(data.items))
                }
            }
            .await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(page) => {
                    if matches!(&page,Screen::Review(d) if d.released.is_some() || d.item.ai_mode=="private")
                        && self.teacher
                    {
                        self.nav.refresh_checks();
                    }
                    if self.course.is_none()
                        && matches!(page, Screen::List(_))
                        && self
                            .page
                            .with_untracked(|p| matches!(p, Some(Screen::List(_))))
                    {
                        self.page.set(Some(page));
                    } else {
                        self.show(page)
                    }
                }
                Err(e) => self.error.set(e),
            }
        })
    }
}
#[component]
pub(crate) fn Reviews(api: Api, course: Option<i64>, teacher: bool, active: bool) -> impl IntoView {
    let desk = Desk {
        library: folders::Library::new(),
        nav: expect_context::<Navigation>(),
        api: api
            .with_conflict("This review changed. Refresh Speaking and reopen it.")
            .with_validation("Check the questions, answers and selected criteria."),
        course,
        teacher,
        active,
        provider: StoredValue::new(None),
        page: RwSignal::new(None),
        busy: RwSignal::new(false),
        error: RwSignal::new(""),
    };
    let private = course.is_none();
    if private {
        desk.page.set(Some(Screen::Tools));
    } else if !desk
        .nav
        .check_target
        .with_untracked(|target| target.is_some_and(|t| t.course == course))
    {
        desk.load(None, None);
    }
    if teacher {
        use workspace::SpeakingView;
        let view = desk.nav.speaking_view(course);
        Effect::new(move |_| {
            view.set(desk.page.with(|page| match page {
                Some(Screen::Review(detail)) => Some(SpeakingView::Review(detail.item.id)),
                Some(Screen::List(_)) => Some(SpeakingView::History),
                _ => None,
            }))
        });
        on_cleanup(move || {
            view.try_set(None);
        });
        Effect::new(move |_| {
            if let Some(target) = desk.nav.check_target.get()
                && target.course == course
                && desk.nav.speaking_visible(course)
                && !desk.busy.get()
            {
                desk.nav.check_target.set(None);
                desk.load_review(Some(target.review), None, Some(target.target));
            }
        });
    }
    let home = move || desk.page.with(|p| matches!(p, Some(Screen::Tools)));
    let listing = move || {
        desk.page
            .with(|p| matches!(p, None | Some(Screen::List(_))))
    };
    view! {
        <section class="assignments voice" class:teacher-tools=private>
            {private.then(||view!{
                <div class="tools-bar">
                    <div class="tools-trail">
                        <span class="eyebrow" hidden=move||!home()>"Teacher workspace"</span>
                        <button class="link-button" hidden=home disabled=move||desk.busy.get()
                            on:click=move|_|desk.leave_review(true)><Icon name="Back" />"Tools"</button>
                        <button class="link-button" hidden=move||home()||listing() disabled=move||desk.busy.get()
                            on:click=move|_|desk.leave_review(false)>"Speaking Assessment"</button>
                    </div>
                    <span class="tools-private"><Icon name="Lock" />"Only you"</span>
                </div>
                <h1>{move||desk.page.with(|p|match p {
                    Some(Screen::Tools)=>"Tools".to_owned(),
                    Some(Screen::New(Some(n)))=>format!("Speaking Part {n} · {}",part_name(n)),
                    Some(Screen::Review(detail)) if detail.item.automatic=>"Speaking Part 1 · Interview".to_owned(),
                    Some(Screen::Review(detail))=>format!("Speaking Part {}",detail.item.part),
                    _=>"Speaking Assessment".to_owned(),
                })}</h1>
                <Show when=move||!desk.error.get().is_empty() && (listing() || home())>
                    <button class="link-button" disabled=move||desk.busy.get() on:click=move|_|desk.load(None,None)>"Retry"</button>
                </Show>
            })}
            {(!private).then(||view!{<div class="side-heading">
                <h2>{if teacher{"Speaking transcriber"}else{"Speaking reviews"}}</h2>
                <button class="link-button" disabled=move||desk.busy.get() on:click=move|_|desk.leave_review(false)>
                    {move||desk.page.with(|p|if matches!(p,None|Some(Screen::List(_))){"Refresh speaking"}else{"Back to reviews"})}
                </button>
            </div>})}
            <Show when=move||desk.busy.get()><p role="status">"Working…"</p></Show>
            <Show when=move||!desk.error.get().is_empty()><p role="alert" class="error-message">{move||desk.error.get()}</p></Show>
            {private.then(||view!{<folders::Dialog desk=desk />})}
            {move||desk.page.get().map(|screen|match screen{
                Screen::List(items)=>view!{<History desk=desk items=items />}.into_any(),
                Screen::Tools=>view!{<Tools desk=desk />}.into_any(),
                Screen::New(part)=>view!{<Upload desk=desk selected_part=part />}.into_any(),
                Screen::Review(detail)=>view!{<Review desk=desk detail=*detail />}.into_any(),
            })}
        </section>
    }
}

#[component]
fn Tools(desk: Desk) -> impl IntoView {
    view! {
        <p class="subtitle">"Assess work privately without choosing a course or student."</p>
        <div class="tools-grid">
            <button class="card tool-option" disabled=move||desk.busy.get() on:click=move|_|desk.load(None,None)>
                <span class="tool-icon"><Icon name="Speaking" /></span>
                <strong>"Speaking Assessment"</strong>
                <span>"Transcribe a recording and review each answer against the IELTS speaking criteria."</span>
                <b>"Choose a speaking part"<Icon name="Next" /></b>
            </button>
            <div class="card tool-option upcoming-tool">
                <span class="tool-icon"><Icon name="Writing" /></span>
                <strong>"Writing Assessment"</strong>
                <span>"Review a written response against the IELTS writing criteria."</span>
                <b>"Coming soon"</b>
            </div>
        </div>
    }
}

fn part_name(part: &str) -> &'static str {
    match part {
        "1" => "Interview",
        "2" => "Long turn",
        _ => "Discussion",
    }
}

#[component]
fn SpeakingParts(desk: Desk) -> impl IntoView {
    view! {
        <p class="subtitle">"Which part would you like to assess?"</p>
        <div class="tools-grid speaking-parts">
            {[("1","Interview","Interview about familiar topics"),("2","Assessments","Long turn with a cue card"),("3","Discussion","Discussion and follow-up questions")].into_iter().map(|(n,icon,description)|view!{
                <button class="card tool-option" disabled=move||desk.busy.get() on:click=move|_|{
                    desk.error.set("");desk.library.start();desk.show(Screen::New(Some(n)))
                }>
                    <span class="tool-icon"><Icon name=icon /></span>
                    <strong>{format!("Speaking Part {n}")}</strong>
                    <span>{description}</span>
                    <b>{format!("Start Part {n}")}<Icon name="Next" /></b>
                </button>
            }).collect_view()}
        </div>
        <div class="side-heading">
            <h2>"Private review history"</h2>
            <button class="link-button" disabled=move||desk.busy.get() on:click=move|_|desk.load(None,None)>"Refresh history"</button>
        </div>
    }
}

#[derive(Clone, Copy)]
struct HistoryStatus {
    label: &'static str,
    preview_working: bool,
    pronunciation: Option<pronunciation::JobState>,
}

impl HistoryStatus {
    fn working(&self) -> bool {
        self.preview_working || self.pronunciation == Some(pronunciation::JobState::Working)
    }
}

#[component]
fn History(desk: Desk, items: Vec<Item>) -> impl IntoView {
    let labels = |items: &[Item]| {
        items
            .iter()
            .map(|item| {
                (
                    item.id,
                    HistoryStatus {
                        label: item.status(),
                        preview_working: item.ai_status.as_deref() == Some("working"),
                        pronunciation: item.pronunciation_state,
                    },
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let states = RwSignal::new(labels(&items));
    // Refresh only the labels so a focused row or open dialog stays intact.
    if states.with_untracked(|s| s.values().any(HistoryStatus::working)) {
        spawn_local(async move {
            let mut failures = 0;
            loop {
                gloo_timers::future::TimeoutFuture::new(4000).await;
                if states.is_disposed() {
                    return;
                }
                let visible = if desk.course.is_some() {
                    desk.nav.page.get_untracked() == Page::Course
                        && desk.nav.section.get_untracked() == "Speaking"
                } else {
                    desk.nav.page.get_untracked() == Page::Tools
                };
                if !visible || document().hidden() || desk.busy.get_untracked() {
                    continue;
                }
                match desk
                    .api
                    .send::<Index>(Request::get(&desk.url()), None)
                    .await
                {
                    Ok(index) => {
                        let next = labels(&index.items);
                        let working = next.values().any(HistoryStatus::working);
                        states.try_set(next);
                        if !working {
                            return;
                        }
                        failures = 0;
                    }
                    Err(_) if failures < 3 => failures += 1,
                    Err(_) => return,
                }
            }
        });
    }
    if desk.course.is_none() {
        return view!{<SpeakingParts desk=desk /><folders::LibraryView desk=desk items=items states=states/>}.into_any();
    }
    view! {
        {desk.course.is_some().then(||view!{<p>{if desk.teacher{"Review recordings from class. Speaking homework stays in Assignments. Practice estimates are separate from course grades."}else{"Listen to your recordings and read feedback from your teacher."}}</p>})}
        {(desk.course.is_some()&&desk.teacher&&desk.active).then(||view!{
            <button class="primary-button" disabled=move||desk.busy.get() on:click=move|_|{desk.error.set("");desk.page.set(Some(Screen::New(None)))}>"New speaking review"</button>
        })}
        {items.is_empty().then(||view!{<p class="empty-state">"No speaking reviews yet."</p>})}
        {items.into_iter().map(|item|{
            let id=item.id;
            view!{
                <article class="voice-row">
                    <ReviewSummary item=item.clone() states=states/>
                    <div class="course-actions">
                        <button class="secondary-button" disabled=move||desk.busy.get() on:click=move|_|desk.load(Some(id),None)>"Open review"</button>
                        {item.version.filter(|_|desk.teacher && desk.active).map(|version|view!{
                            <DeleteReview desk=desk item=item version=version />
                        })}
                    </div>
                </article>
            }
        }).collect_view()}
    }.into_any()
}

type HistoryStates = RwSignal<std::collections::BTreeMap<i64, HistoryStatus>>;

#[component]
fn ReviewSummary(item: Item, states: HistoryStates) -> impl IntoView {
    use pronunciation::JobState;
    let id = item.id;
    let name = item.label();
    let status = item.status();
    view! {
                    <div class="voice-summary"><small>{name}</small><h3>{item.title.clone()}</h3><span role="status">{move||states.with(|s|s.get(&id).map_or(status,|row|row.label))}</span>
                        <span class="check-state" role="status" class:failed=move||states.with(|s|s.get(&id).and_then(|row|row.pronunciation)==Some(JobState::Failed))>
                            {move||states.with(|s|s.get(&id).and_then(|row|row.pronunciation).map(JobState::label))}
                        </span>
                    </div>
    }
}

#[component]
fn DeleteReview(desk: Desk, item: Item, version: i64) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let error = RwSignal::new("");
    let id = item.id;
    let returned = item.returned;
    let folder_version = item.folder_version;
    let student = item.label();
    let description = format!("delete-review-{id}");
    let open = move |_| {
        error.set("");
        if let Some(dialog) = dialog.get_untracked()
            && dialog.show_modal().is_err()
        {
            desk.error.set("Could not open the confirmation dialog.");
        }
    };
    let delete = move |_| {
        if desk.busy.get_untracked() {
            return;
        }
        error.set("");
        desk.error.set("");
        desk.busy.set(true);
        spawn_local(async move {
            let mut url = format!("{}/{id}?version={version}&returned={returned}", desk.url());
            if let Some(v) = folder_version {
                url.push_str(&format!("&folder_version={v}"));
            }
            let result = desk.api.send::<i64>(Request::delete(&url), None).await;
            if desk.busy.is_disposed() {
                return;
            }
            desk.busy.set(false);
            match result {
                Ok(_) => {
                    if let Some(dialog) = dialog.get_untracked() {
                        dialog.close();
                    }
                    desk.nav.refresh_checks();
                    if desk.course.is_none() {
                        desk.library.clear_notice();
                        desk.load(None, None);
                        return;
                    }
                    desk.page.update(|page| {
                        if let Some(Screen::List(items)) = page {
                            items.retain(|item| item.id != id);
                        }
                    });
                }
                Err(message) => error.set(message),
            }
        });
    };
    view! {
        <button type="button" class="secondary-button voice-delete" aria-haspopup="dialog"
            disabled=move||desk.busy.get() on:click=open>"Delete"</button>
        <dialog class="voice-confirm" node_ref=dialog aria-label="Delete speaking review?"
            aria-describedby=description on:cancel=move|event: web_sys::Event|if desk.busy.get_untracked(){event.prevent_default()}>
            <h2>"Delete speaking review?"</h2>
            <div id=description.clone()>
                <p><strong>{item.title}</strong><br/>{student}</p>
                <p>"This permanently deletes the recording, transcript and feedback. "
                    {returned.then_some("The student will lose access to this review. ")}
                    "This cannot be undone."
                </p>
            </div>
            <Show when=move||!error.get().is_empty()><p role="alert" class="error-message">{move||error.get()}</p></Show>
            <div class="course-actions">
                <button type="button" class="secondary-button" autofocus disabled=move||desk.busy.get()
                    on:click=move|_|if let Some(dialog)=dialog.get_untracked(){dialog.close()}>"Cancel"</button>
                <button type="button" class="confirm-button" disabled=move||desk.busy.get() on:click=delete>
                    {move||if desk.busy.get(){"Deleting…"}else{"Delete"}}
                </button>
            </div>
        </dialog>
    }
}

fn questions(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
            if rest.len() < s.len()
                && let Some(prompt) = rest.strip_prefix(['.', ')'])
                && !prompt.trim().is_empty()
            {
                return prompt.trim().to_owned();
            }
            s.to_owned()
        })
        .collect()
}

#[component]
fn Upload(desk: Desk, selected_part: Option<&'static str>) -> impl IntoView {
    let students = RwSignal::new(Vec::<Member>::new());
    let student = RwSignal::new(None::<i64>);
    let title = RwSignal::new(String::new());
    let part = RwSignal::new(selected_part.unwrap_or("1").to_owned());
    let prompts = RwSignal::new(Vec::<String>::new());
    let file = Attachment::new();
    let provider = desk.provider.get_value().unwrap_or_default();
    let name = provider.name();
    let simple = RwSignal::new(false);
    let mode = RwSignal::new(if desk.provider.get_value().is_some() {
        "private"
    } else {
        "manual"
    });
    let part_one =
        desk.course.is_none() && selected_part == Some("1") && provider == SpeechProvider::Groq;
    let automatic = Signal::derive(move || part_one && mode.get() == "private");
    let plan = part_one::Upload::new(file);
    if let Some(course) = desk.course {
        spawn_local(async move {
            let url = format!("{API_BASE_URL}/api/courses/{course}/enrollments");
            let result = desk.api.send::<Roster>(Request::get(&url), None).await;
            if students.is_disposed() {
                return;
            }
            match result {
                Ok(data) => students.set(
                    data.students
                        .into_iter()
                        .filter(|m| m.eligible && m.status == "active")
                        .collect(),
                ),
                Err(e) => desk.error.set(e),
            }
        });
    }
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        let mut data = json!({"title":title.get_untracked().trim(),"part":part.get_untracked(),
            "questions":prompts.get_untracked(),
            "ai_mode":mode.get_untracked(),"speech_provider":provider});
        if provider == SpeechProvider::Groq && mode.get_untracked() == "private" {
            data["simple_english"] = json!(simple.get_untracked());
            if part_one {
                if !untrack(|| plan.ready()) {
                    return;
                }
                data["part_one"] = plan.plan();
            }
        }
        let folder = desk.library.upload.get_untracked();
        if desk.course.is_none() && folder > 0 {
            data["folder_id"] = json!(folder);
        }
        if let Some(id) = student.get_untracked() {
            data["student_id"] = json!(id);
        }
        desk.load(None, Some((Request::post(&desk.url()), data, Some(file))))
    };
    let ready = move || {
        (desk.course.is_none() || student.get().is_some())
            && file.audio.with(Option::is_some)
            && (!automatic.get() || plan.ready())
            && !title.with(|t| t.trim().is_empty())
            && prompts.with(|v| {
                (1..=30).contains(&v.len()) && v.iter().all(|q| q.chars().count() <= 2000)
            })
    };
    view! {
        <form class="account-form" class:p1-form=part_one on:submit=submit
            data-unsaved=move||(!title.with(String::is_empty) || !prompts.with(Vec::is_empty) || file.audio.with(Option::is_some)).then_some("true")>
            <fieldset disabled=move||desk.busy.get()>
                <legend>"New speaking review"</legend>
                {desk.course.is_some().then(||view!{<label>"Student"<select required on:change=move|e|{simple.set(false);student.set(event_target_value(&e).parse().ok());}>
                    <option value="">"Choose an enrolled student"</option>
                    {move||students.with(|v|v.iter().map(|m|view!{<option value=m.student_id.to_string()>{format!("{} · {}",m.display_name,m.email)}</option>}).collect_view())}
                </select></label>})}
                <part_one::Column guided=part_one>
                <div class:voice-grid=desk.course.is_some()>
                    <label>"Exercise title"<input required maxlength="200" placeholder="Exercise 5 · Fashion" on:input=move|e|title.set(event_target_value(&e)) /></label>
                    {desk.course.is_none().then(||view!{<folders::Picker desk=desk/>})}
                    {desk.course.is_some().then(||view!{<label>"Speaking part"<select on:change=move|e|part.set(event_target_value(&e))>
                        <option value="1">"Part 1 · Interview"</option><option value="2">"Part 2 · Long turn"</option>
                        <option value="3">"Part 3 · Discussion"</option><option value="mock">"Full mock"</option>
                    </select></label>})}
                </div>
                <label>{if selected_part==Some("2"){"Cue card"}else{"Exercise questions"}}<textarea required rows="4" placeholder=match selected_part {
                    Some("2")=>"Describe an item of clothing you often wear.",
                    Some("3")=>"How has fashion changed over the last decade?",
                    _=>"1. Are you interested in fashion?\n2. What kind of clothes do you usually wear?"
                }
                    on:input=move|e|prompts.set(questions(&event_target_value(&e)))></textarea>
                    <small>"One question or cue per line, up to 30. Each can have up to 2,000 characters."</small>
                </label>
                <ol class="voice-preview" hidden=part_one>{move||prompts.get().into_iter().map(|q|view!{<li>{q}</li>}).collect_view()}</ol>
                </part_one::Column>
                <part_one::Column guided=part_one>
                <speaking::AudioInput file=file recording=RwSignal::new(false) upload_only=true preview_audio=plan.audio timeline=part_one
                    on:durationchange:capture=move|ev|plan.measure(event_target::<web_sys::HtmlAudioElement>(&ev).duration()) />
                {part_one.then(||view!{<part_one::Options plan=plan file=file enabled=automatic />})}
                {if desk.provider.get_value().is_some(){
                    view!{<div class="voice-card voice-mode">
                        <label>"Prepare feedback"<select aria-label="Prepare feedback" on:change=move|e|{
                            simple.set(false);
                            mode.set(match event_target_value(&e).as_str(){"private"=>"private",_=>"manual"});
                        }>
                            <option value="private">{format!("{name} · Private preview")}</option>
                            <option value="manual">"Manual review"</option>
                        </select></label>
                        <Show when=move||mode.get()=="private">
                            {(provider==SpeechProvider::Groq).then(||view!{<feedback_style::OptionField simple=simple />})}
                            <small>{if part_one{"Groq transcribes the full recording. After Azure checks the selected speech, Groq updates fluency, pronunciation and overall feedback."}else{provider.preview_info()}}
                            {(!part_one).then_some(if desk.course.is_none(){" Saving starts processing immediately and may incur charges. Only you can access the review."}else{" Saving starts processing immediately and may incur charges. The preview stays private until you return feedback."})}</small>
                        </Show>
                        <Show when=move||mode.get()=="manual"><small>"Saving a manual review keeps the recording and questions on the platform."</small></Show>
                    </div>}.into_any()
                }else{view!{<small>"Automatic transcription is off. You can type the transcript and review the recording manually."</small>}.into_any()}}
                </part_one::Column>
                <div class="voice-submit">
                {part_one.then(||view!{<small>{move||if automatic.get(){"Only you can see this draft. Processing starts when you save and may incur charges."}else{"Only you can see this review."}}</small>})}
                <button class="primary-button" disabled=move||!ready()>{move||match mode.get(){
                    "private"=>"Save private preview",_=>"Save private review"
                }}</button>
                </div>
            </fieldset>
        </form>
    }
}

type Audio = NodeRef<leptos::html::Audio>;

fn play_at(audio: Audio, seconds: i32) {
    if let Some(player) = audio.get_untracked() {
        player.set_current_time(seconds as f64);
        speaking::play(&player);
    }
}

#[component]
fn Review(desk: Desk, detail: Detail) -> impl IntoView {
    let id = detail.item.id;
    let audio = Audio::new();
    let (duration, set_duration) = signal(f64::NAN);
    let allowed = detail.item.allowed;
    let requested = detail.item.requested;
    let version = detail.consent_version;
    let provider = detail.item.speech_provider;
    let name = provider.name();
    let available = desk.provider.get_value() == Some(provider);
    let combined = detail.item.ai_mode == "request";
    let pending = matches!(
        detail.item.ai_status.as_deref(),
        Some("working" | "failed" | "waiting")
    );
    let guided = detail.item.automatic && desk.teacher && desk.active;
    let permission = move |_| {
        let text = if allowed {
            "Withdraw permission for future requests? This cannot undo a request already sent."
                .to_owned()
        } else if combined {
            format!(
                "Send your recording and exercise questions to {name} for a transcript and feedback now? Your voice and spoken details may identify you."
            )
        } else {
            format!(
                "Allow this recording to be sent to {name} for transcription? Your voice and spoken details may identify you."
            )
        };
        if window().confirm_with_message(&text).unwrap_or(false) {
            desk.load(
                None,
                Some((
                    Request::put(&format!("{}/{id}/consent", desk.url())),
                    json!({"version":version,"allow":!allowed,"feedback":combined,"speech_provider":provider}),
                    None,
                )),
            );
        }
    };
    view! {
        {desk.course.is_some().then(||view!{<small class="eyebrow">{detail.item.label()}</small>})}
        {(!guided).then(||view!{
            <h3>{detail.item.title.clone()}</h3>
            <speaking::Playback api=desk.api course=desk.course id=id attempt=0 node=audio
                on:durationchange:capture=move |ev| set_duration.set(event_target::<web_sys::HtmlAudioElement>(&ev).duration()) />
        })}
        {if let Some(result)=detail.released{
            view!{<Summary questions=detail.questions result=result audio=audio provider=provider />}.into_any()
        }else if desk.teacher&&desk.active&&pending{
            view!{<Pending desk=desk detail=detail />}.into_any()
        }else if desk.teacher&&desk.active{
            view!{<Editor desk=desk detail=detail audio=audio duration=duration set_duration=set_duration />}.into_any()
        }else{
            view!{
                <ol>{detail.questions.into_iter().map(|q|view!{<li>{q}</li>}).collect_view()}</ol>
                {(!desk.teacher&&desk.active&&requested&&!detail.cancelled).then(||view!{
                    <article class="voice-card">
                        <h3>{if allowed{"Permission granted"}else{"Optional AI assistance"}}</h3>
                        <p>{if combined{format!("{} Processing starts as soon as you agree.",provider.preview_info())}else{format!("Your teacher can send this recording to {name} for a draft transcript only with your permission.")}}</p>
                        {(!available).then(||view!{<p>{format!("{name} is unavailable. Your teacher can continue manually.")}</p>})}
                        <p>"Your teacher can still review the recording manually. Withdrawal stops future requests and cannot undo audio already sent."</p>
                        <button class="secondary-button" disabled=move||desk.busy.get() on:click=permission>
                            {if allowed{"Withdraw permission"}else if combined{"Allow transcription and feedback"}else{"Allow transcription"}}
                        </button>
                    </article>
                })}
                <p>"Feedback has not been returned yet."</p>
            }.into_any()
        }}
    }
}

// The workspace keeps hidden tools mounted. Only acknowledge the preview
// once its draft or error is displayed on the active page.
fn read_preview_when_visible(
    desk: Desk,
    item: Option<String>,
    displayed: impl Fn() -> bool + 'static,
) {
    let Some(item) = item else {
        return;
    };
    let visible = RwSignal::new(!document().hidden());
    let listener =
        leptos::leptos_dom::helpers::window_event_listener_untyped("visibilitychange", move |_| {
            visible.set(!document().hidden())
        });
    on_cleanup(move || listener.remove());
    let mut unread = Some(item);
    Effect::new(move |_| {
        if visible.get()
            && desk.nav.speaking_visible(desk.course)
            && displayed()
            && let Some(item) = unread.take()
        {
            communication::read_item(desk.api, desk.nav, item);
        }
    });
}

#[component]
fn Pending(desk: Desk, detail: Detail) -> impl IntoView {
    let id = detail.item.id;
    let generation = detail.generation;
    let automatic = detail.item.automatic;
    let continuing = detail.item.auto_stage.is_some();
    let progress = RwSignal::new(detail.item.auto_stage.clone());
    let waiting = detail.item.ai_status.as_deref() == Some("waiting");
    let failed = detail.item.ai_status.as_deref() == Some("failed");
    let provider = detail.item.speech_provider;
    let retry = failed && detail.can_retry;
    if failed {
        read_preview_when_visible(desk, detail.preview_item, || true);
    }
    let stopped = RwSignal::new(false);
    // Keep the progress view mounted while waiting. Stop polling on navigation.
    if !failed {
        let nav = desk.nav;
        let current = detail.item.ai_status;
        spawn_local(async move {
            for _ in 0..if automatic { 300 } else { 80 } {
                gloo_timers::future::TimeoutFuture::new(if waiting { 6000 } else { 3000 }).await;
                if stopped.is_disposed() {
                    return;
                }
                let visible = if desk.course.is_none() {
                    nav.page.get_untracked() == Page::Tools
                } else {
                    nav.page.get_untracked() == Page::Course
                        && nav.section.get_untracked() == "Speaking"
                };
                if document().hidden() || !visible || desk.busy.get_untracked() {
                    continue;
                }
                let result = desk
                    .api
                    .send::<Detail>(Request::get(&format!("{}/{id}", desk.url())), None)
                    .await;
                if stopped.is_disposed() {
                    return;
                }
                if let Ok(ref value) = result
                    && automatic
                {
                    progress.set(value.item.auto_stage.clone());
                }
                if let Ok(value) = result
                    && (value.item.ai_status != current || value.released.is_some())
                {
                    if !desk.busy.get_untracked() {
                        desk.nav.refresh_checks();
                        desk.page.set(Some(Screen::Review(Box::new(value))))
                    }
                    return;
                }
            }
            stopped.try_set(true);
        });
    }
    let change = move |retry: bool| {
        let text = if retry {
            "Retry the private preview? This may incur a charge."
        } else {
            "Continue manually? Any pending AI response will be discarded. Audio already sent cannot be recalled."
        };
        if window().confirm_with_message(text).unwrap_or(false) {
            desk.load(
                None,
                Some((
                    Request::post(&format!("{}/{id}/preview", desk.url())),
                    json!({"generation":generation,"retry":retry}),
                    None,
                )),
            );
        }
    };
    view! {
        <article class="voice-card" class:voice-mode=!automatic class:p1-processing=automatic>
            {automatic.then(||view!{
                <div class="p1-success">"✓ Private preview saved"</div>
                <h2>{detail.item.title}</h2>
            })}
            <h4 role="status" class:p1-sr=automatic&&!failed>{move||if automatic&&!failed{part_one::stage_label(progress.get().as_deref())}else if waiting{"Waiting for student permission"}else if failed{"Private preview unavailable"}else{"Preparing your private preview…"}}</h4>
            <p>{if waiting{"The recording and questions are available to the student. Processing starts when they agree."}
                else if failed{"Your recording is saved. Check permission and API availability, or continue with a manual review."}
                else if automatic{"You can leave now. Processing continues in the background. Find this draft in Private review history."}else{provider.preview_info()}}</p>
            {(automatic && !failed).then(||view!{
                <small hidden=move||progress.get().is_some()>"If you chose to select timestamps later, the review pauses after transcription."</small>
                <ol class="part-one-progress" aria-label="Private review progress">
                    {["Transcribe the full recording","Check pronunciation and pace","Update fluency and pronunciation","Write overall feedback"].into_iter().enumerate().map(|(i,name)|view!{
                        <li aria-current=move|| (part_one::stage_index(progress.get().as_deref())==i).then_some("step")
                            class:done=move||i.lt(&part_one::stage_index(progress.get().as_deref()))>
                            <span aria-hidden="true">{move||if part_one::stage_index(progress.get().as_deref())>i{"✓".into()}else{(i+1).to_string()}}</span>
                            <strong>{move||if i==2 && progress.get().as_deref()==Some("transcripts"){"Update answer notes and IELTS comments"}else{name}}</strong>
                            <small>{move||match i.cmp(&part_one::stage_index(progress.get().as_deref())){
                                std::cmp::Ordering::Less=>"Done",
                                std::cmp::Ordering::Greater=>"Waiting",
                                _ if i==1=>"Azure…",
                                _=>"Groq…",
                            }}</small>
                        </li>
                    }).collect_view()}
                </ol>
            })}
            <Show when=move||stopped.get()><p>"Automatic updates paused. Check the latest status below."</p></Show>
            <div class="course-actions">
                {retry.then(||view!{<button class="primary-button" disabled=move||desk.busy.get() on:click=move|_|change(true)>"Retry preview"</button>})}
                <button class="secondary-button" disabled=move||desk.busy.get() on:click=move|_|desk.load(Some(id),None)>"Check status"</button>
                <button class="link-button" hidden=continuing disabled=move||desk.busy.get() on:click=move|_|change(false)>"Continue manually"</button>
            </div>
        </article>
    }
}

#[component]
fn Summary(
    provider: SpeechProvider,
    questions: Vec<String>,
    result: ResultView,
    audio: Audio,
    #[prop(optional)] private: bool,
) -> impl IntoView {
    view! {
        {questions.into_iter().zip(result.answers).enumerate().map(|(i,(q,a))|view!{
            <article class="voice-card">
                <h4>{format!("{}. {q}",i+1)}</h4>
                {a.seconds.map(|s|view!{<button class="link-button" disabled=move||audio.get().is_none() on:click=move|_|play_at(audio,s)>{format!("Play from {}:{:02}",s/60,s%60)}</button>})}
                {(!a.transcript.trim().is_empty()).then(||view!{<p class="task-copy">{a.transcript}</p>})}
                {(!a.note.trim().is_empty()).then(||view!{<p class="returned task-copy">{a.note}</p>})}
            </article>
        }).collect_view()}
        {result.assisted.then(||view!{<small>{format!("Prepared with {} and reviewed by your teacher.",provider.name())}</small>})}
        {ielts_feedback::Rubric::Speaking.criteria().into_iter().zip(result.criteria).filter(|(_,v)|!v.trim().is_empty()).map(|(name,v)|view!{
            <article class="voice-card"><h4>{name}</h4><p class="task-copy">{v}</p></article>
        }).collect_view()}
        {(!result.feedback.is_empty()).then(||view!{<h4>"Teacher feedback"</h4><p class="task-copy">{result.feedback}</p>})}
        {result.report.map(|released|view!{<feedback::Results released=released private=private />})}
    }
}

#[component]
fn Generated(
    provider: SpeechProvider,
    desk: Desk,
    id: i64,
    allowed: bool,
    requested: bool,
    initial: Option<String>,
    answers: RwSignal<Vec<Answer>>,
    share: RwSignal<bool>,
    editor: feedback::Editor,
) -> impl IntoView {
    let text = RwSignal::new(initial);
    let generate = move |_| {
        if desk.busy.get_untracked()
            || !window()
                .confirm_with_message(&format!(
                    "Send this recording to {} for a private draft? This may incur a charge.",
                    provider.name()
                ))
                .unwrap_or(false)
        {
            return;
        }
        desk.busy.set(true);
        desk.error.set("");
        spawn_local(async move {
            let result = desk
                .api
                .send::<String>(
                    Request::post(&format!("{}/{id}/transcript", desk.url())),
                    None,
                )
                .await;
            if desk.busy.is_disposed() {
                return;
            }
            desk.busy.set(false);
            match result {
                Ok(value) => text.set(Some(value)),
                Err(e) => desk.error.set(e),
            }
        })
    };
    let area = NodeRef::<leptos::html::Textarea>::new();
    let target = RwSignal::new(0usize);
    let status = RwSignal::new(String::new());
    let count = answers.with_untracked(Vec::len);
    let copy = move |_| {
        let Some(field) = area.get_untracked() else {
            return;
        };
        let raw = field.value();
        let offset = |n: u32| ielts_feedback::byte_offset(&raw, n as usize);
        let start = field.selection_start().ok().flatten().and_then(offset);
        let end = field.selection_end().ok().flatten().and_then(offset);
        let value = match start
            .zip(end)
            .and_then(|(a, b)| raw.get(a..b))
            .map(str::trim)
        {
            Some(s) if !s.is_empty() => s,
            _ if count == 1 => raw.trim(),
            _ => {
                status.set("Select an answer in the draft first.".into());
                return;
            }
        };
        let index = target.get_untracked();
        if answers.with_untracked(|a| !a[index].transcript.is_empty())
            && !window()
                .confirm_with_message("Replace the current transcript for this question?")
                .unwrap_or(false)
        {
            return;
        }
        answers.update(|a| a[index].transcript = value.to_owned());
        share.set(false);
        editor.approved.set(false);
        status.set(format!(
            "Copied to question {}. Check the wording below.",
            index + 1
        ));
    };
    view! {
        <div class="transcript-editor">
            <strong>"Transcript"</strong>
            <small>"Check the recording and keep only the speaker’s answers. Correct each answer below."</small>
            <Show when=move||text.with(Option::is_some)>
                <label>"Private generated draft"<textarea node_ref=area readonly rows="6" prop:value=move||text.get().unwrap_or_default()></textarea></label>
                <small>"Select an answer in the draft and copy it to a question. The original draft stays private."</small>
                <label>"Destination question"
                    <select on:change=move|e|target.set(event_target_value(&e).parse().unwrap_or(0))>
                        {(0..count).map(|i|view!{<option value=i.to_string()>{format!("Question {}",i+1)}</option>}).collect_view()}
                    </select>
                </label>
                <button type="button" class="secondary-button" on:click=copy>"Copy to question"</button>
                <span role="status">{move||status.get()}</span>
            </Show>
            {if allowed&&desk.provider.get_value()==Some(provider){
                view!{
                    <Show when=move||text.with(Option::is_none)>
                        <button type="button" class="secondary-button" disabled=move||desk.busy.get() on:click=generate>"Generate draft"</button>
                    </Show>
                }.into_any()
            }else{
                view!{<small>{if requested&&!allowed{"Waiting for student permission. Reopen this review to check. You can type the transcript now."}else{"Manual transcription · No audio will be sent for processing."}}</small>}.into_any()
            }}
        </div>
    }
}

#[component]
fn Editor(
    desk: Desk,
    detail: Detail,
    audio: Audio,
    duration: ReadSignal<f64>,
    set_duration: WriteSignal<f64>,
) -> impl IntoView {
    let private = desk.course.is_none();
    let id = detail.item.id;
    let count = detail.questions.len();
    let assisted = detail.item.ai_status.as_deref() == Some("ready");
    let provider = detail.item.speech_provider;
    let legacy = detail.item.ai_mode == "manual" && detail.item.requested;
    let criteria = RwSignal::new(<[String; 4]>::default());
    let history = RwSignal::new(None::<ielts_feedback::refinement::Refinement>);
    let overall = RwSignal::new(None::<ielts_feedback::refinement::Overall>);
    let style = RwSignal::new(None::<ielts_feedback::refinement::Style>);
    let tracking = RwSignal::new(None::<Tracking>);
    let edited_note = RwSignal::new(false);
    let switching = RwSignal::new(false);
    let can_suggest = assisted
        && provider == SpeechProvider::Groq
        && (desk.provider.get_value() == Some(provider)
            || (detail.item.automatic && detail.pronunciation.groq))
        && (!detail.item.requested || detail.item.allowed);
    let alternatives = RwSignal::new(<[Option<String>; 4]>::default());
    let checking = RwSignal::new(false);
    let assessing = RwSignal::new(false);
    let pending_words = RwSignal::new(false);
    let words = RwSignal::new(None::<Value>);
    let reviewed = RwSignal::new(false);
    let answers = RwSignal::new(vec![Answer::default(); count]);
    let message = RwSignal::new(String::new());
    let editor = feedback::Editor::new();
    let share = RwSignal::new(false);
    let preview = RwSignal::new(false);
    let draft = drafts::Draft::connect(
        desk.api,
        desk.course,
        format!("transcriber/{id}"),
        true,
        move || {
            let mut data = json!({"answers":answers.get(),"feedback":message.get(),"marking":editor.marking.get(),"criteria":criteria.get()});
            if let Some(saved) = words.get() {
                data["auto_words"] = saved;
            }
            if let Some(saved) = tracking.get() {
                data["transcripts"] = json!(saved);
            }
            if let Some(saved) = style.get() {
                data["style"] = json!(saved);
            }
            if let Some(tracked) = history.get() {
                data["refinement"] = json!(tracked);
            }
            if let Some(tracked) = overall.get() {
                data["overall"] = json!(tracked);
            }
            data
        },
        move |data| {
            if let Ok(saved) = serde_json::from_value::<Vec<Answer>>(data["answers"].clone())
                && saved.len() == count
            {
                answers.set(saved);
                words.set(data.get("auto_words").cloned());
                message.set(data["feedback"].as_str().unwrap_or_default().into());
                editor.restore(&data);
                criteria.set(serde_json::from_value(data["criteria"].clone()).unwrap_or_default());
                tracking
                    .set(serde_json::from_value(data["transcripts"].clone()).unwrap_or_default());
                style.set(serde_json::from_value(data["style"].clone()).unwrap_or_default());
                history.set(serde_json::from_value(data["refinement"].clone()).unwrap_or_default());
                overall.set(serde_json::from_value(data["overall"].clone()).unwrap_or_default());
                alternatives.set(Default::default());
                reviewed.set(false);
                share.set(false);
                preview.set(false);
            }
        },
    );
    Effect::new(move |_| {
        if draft.ready() {
            switching.set(false);
        }
    });
    read_preview_when_visible(desk, detail.preview_item, move || draft.ready());
    let ready = move || {
        draft.ready()
            && !checking.get()
            && !pending_words.get()
            && !desk.busy.get()
            && (if private {
                editor.marking.with(|m| m.complete())
            } else {
                editor.ready()
            })
            && (private || !assisted || reviewed.get())
            && (private || !message.with(|s| s.trim().is_empty()))
            && (!share.get() || answers.with(|v| v.iter().any(|a| !a.transcript.trim().is_empty())))
    };
    let release = move |_| {
        if private || !ready() || !preview.get_untracked() {
            return;
        }
        if window().confirm_with_message("Return this feedback and recording to the student? This is final. Unshared drafts will be discarded.").unwrap_or(false){
            let data=json!({"version":draft.version(),"approved":editor.approved.get_untracked(),"reviewed_ai":reviewed.get_untracked(),"share_transcript":share.get_untracked()});
            desk.load(None,Some((Request::post(&format!("{}/{id}",desk.url())),data,None)));
        }
    };
    let prompts = StoredValue::new(detail.questions.clone());
    let summary = move || {
        let mut rows = answers.get();
        if !private && !share.get() {
            for a in &mut rows {
                a.transcript.clear();
            }
        }
        let marking = editor.marking.get();
        let report = marking.has_rubric().then(|| Released {
            estimates: marking.estimates(),
            marking,
        });
        ResultView {
            answers: rows,
            feedback: message.get(),
            criteria: criteria.get(),
            assisted: assisted && !private,
            report,
        }
    };
    let invalidate = move || {
        reviewed.set(false);
        share.set(false);
        editor.approved.set(false);
        preview.set(false);
    };
    // A rewrite only restores text. Keep its undo step across timestamp,
    // rubric and pronunciation evidence changes that leave the text intact.
    let text_changed = move || {
        invalidate();
        if style.with_untracked(|s| s.as_ref().is_some_and(|s| s.previous.is_some())) {
            style.update(|s| {
                if let Some(s) = s {
                    s.previous = None;
                }
            });
        }
    };
    let refinement = refinement::Controls {
        enabled: assisted && provider == SpeechProvider::Groq,
        criteria,
        history,
        alternatives,
        editable: Signal::derive(move || draft.editable() && !desk.busy.get() && !preview.get()),
        invalidate: Callback::new(move |()| invalidate()),
        text_changed: Callback::new(move |()| text_changed()),
    };
    let generation = detail.generation;
    let managed = detail.item.auto_stage.is_some();
    let automatic = managed.then(|| part_one::Controls {
        clip: detail.item.auto_clip,
        resume: detail.item.auto_stage.as_deref() == Some("azure"),
        words,
        allowed: Signal::derive(move || {
            can_suggest && draft.ready() && !checking.get() && !switching.get() && !desk.busy.get()
        }),
        submit: Callback::new(move |mut data: Value| {
            if !untrack(|| draft.ready()) || desk.busy.get_untracked() {
                return;
            }
            data["version"] = json!(draft.version());
            data["generation"] = json!(generation);
            desk.load(
                None,
                Some((
                    Request::post(&format!("{}/{id}/regenerate", desk.url())),
                    data,
                    None,
                )),
            );
        }),
    });
    let changes = Signal::derive(move || {
        words.with(Option::is_some)
            || tracking.with(|h| {
                h.as_ref().is_some_and(|t| {
                    answers.with(|a| {
                        a.iter()
                            .enumerate()
                            .any(|(i, a)| t.changed(i, &a.transcript))
                    })
                })
            })
            || overall.with(|h| h.as_ref().is_some_and(|h| criteria.with(|c| h.changed(c))))
    });
    let updates = transcript_feedback::Updates {
        desk,
        id,
        draft,
        controls: refinement,
        answers,
        tracking,
        style,
        blocked: Signal::derive(move || {
            checking.get() || pending_words.get() || switching.get() || edited_note.get()
        }),
        enabled: can_suggest,
        session: Default::default(),
    };
    updates.watch();
    let remaining = Signal::derive(move || {
        if draft.editable() {
            criteria.with(|v| {
                2000usize.saturating_sub(v[3].chars().count() + usize::from(!v[3].is_empty()))
            })
        } else {
            0
        }
    });
    let append = Callback::new(move |text: String| {
        if text.is_empty() || text.chars().count() > remaining.get_untracked() {
            return;
        }
        text_changed();
        criteria.update(|v| {
            if !v[3].is_empty() {
                v[3].push('\n');
            }
            v[3].push_str(&text);
        });
    });
    let stage = detail.item.auto_stage.as_deref();
    let label = detail.item.status();
    let hint = match (stage, detail.item.auto_error) {
        (Some("select"), _) => {
            "Select 1–180 seconds of learner speech below. Groq has transcribed the full recording."
        }
        (Some("azure"), Some(429)) => {
            "Azure is busy or the monthly allowance is exhausted. Try later or check pauses locally."
        }
        (Some("azure"), Some(422)) => {
            "Check the timestamps and choose a section with audible learner speech."
        }
        (Some("azure"), _) => {
            "Azure couldn’t complete the check. Your transcript is saved. Retry with the selected timestamps below."
        }
        (Some("coaching"), _) => {
            "The Azure check is saved. Retry missing pronunciation or fluency feedback without another audio check."
        }
        (Some("overall" | "transcripts"), Some(429)) => {
            "Daily suggestion limit reached. Edit manually or retry after midnight UTC."
        }
        (Some("overall" | "transcripts"), _) => {
            "Groq couldn’t finish the feedback. Your saved work is available below."
        }
        (Some("protected"), _) => {
            "Your own comments were kept. Review them alongside the updated suggestions."
        }
        _ => {
            "Check the transcript and replay any uncertain words. Excluding a word only changes coaching."
        }
    };
    let retry = match stage {
        Some("coaching") => Some("Retry missing feedback"),
        Some("overall") => Some("Retry overall feedback"),
        Some("transcripts") => Some("Retry feedback updates"),
        _ => None,
    };
    let has_feedback = !matches!(stage, Some("select" | "azure"));
    let complete = matches!(stage, Some("complete" | "protected"));
    let protected = stage == Some("protected");
    let editing = RwSignal::new(!managed);
    let reading = move || managed && !editing.get();
    let title = detail.item.title.clone();
    let original_transcript = detail.generated.clone().unwrap_or_default();
    let panel=view!{
        <div hidden=move||preview.get()>
            <pronunciation::Panel automatic=automatic desk=desk id=id status=detail.pronunciation audio=audio duration=duration remaining=remaining append=append refinement=refinement checking=checking assessing=assessing pending=pending_words edited_note=edited_note switching=switching />
        </div>
    }.into_any();
    let (before, selection, after) = match (managed, has_feedback) {
        (false, _) => (Some(panel), None, None),
        (true, false) => (None, Some(panel), None),
        (true, true) => (None, None, Some(panel)),
    };
    let options = view! {
            <part_one::Extra compact=managed summary="Review options and original transcript">
            {assisted.then(||view!{
                <div class="voice-card voice-mode">
                    <small class="eyebrow" hidden=managed>{format!("Private preview · {} draft",provider.name())}</small>
                    {can_suggest.then(||view!{
                        <feedback_style::Change desk=desk id=id draft=draft controls=refinement answers=answers
                            message=message overall=overall style=style switching=switching
                            blocked=Signal::derive(move||checking.get()||pending_words.get()||edited_note.get()) />
                    })}
                    <h4 role="status" hidden=managed>"Check the transcript and feedback"</h4>
                    <p hidden=managed>"Listen for recognition errors and edit the answers and comments below. Recheck all four criteria after changing a transcript. Only you can see this draft."</p>
                </div>
            })}
            {(assisted&&provider==SpeechProvider::Groq).then(||view!{
                <p hidden=managed>"The first draft uses the transcript. A pronunciation check can update feedback on pacing and pronunciation. Listen to verify the suggestions."</p>
                <details><summary>"Original Whisper transcript"</summary><p class="task-copy">{original_transcript}</p></details>
            })}
            {can_suggest.then(||view!{<part_one::Extra compact=managed summary="Choose individual feedback updates"><transcript_feedback::Batch updates=updates /></part_one::Extra>})}
            </part_one::Extra>
    }.into_any();
    let (legacy_options, review_options) = if managed {
        (None, Some(options))
    } else {
        (Some(options), None)
    };
    view! {
        {managed.then(||view!{
            <div class="p1-row p1-title">
                <h2>{title}</h2>
                <span class="p1-pill" class:warning=!complete role="status">{label}</span>
            </div>
        })}
        {draft.notice()}
        {before}
        <fieldset class="voice-editor account-form" class:guided=managed class:previewing=move||managed&&preview.get()
            disabled=move||desk.busy.get()||!draft.editable() hidden=move||!managed&&preview.get()>
            {(managed && !complete).then(||view!{<div class="p1-alert" role="status">{hint}</div>})}
            {legacy_options}
            <div class="review-layout">
            <div class="review-pane p1-transcript">
            {managed.then(||view!{
                <div class="p1-row">
                    <h3>{if has_feedback{"Check transcript"}else{"Select learner speech"}}</h3>
                    <small>{move||duration.get().is_finite().then(||format!("Full audio · {}",part_one::clock(duration.get().floor() as i32 * 1000)))}</small>
                </div>
                <speaking::Playback api=desk.api course=desk.course id=id attempt=0 node=audio auto_load=true
                    on:durationchange:capture=move|ev|set_duration.set(event_target::<web_sys::HtmlAudioElement>(&ev).duration()) />
            })}
            {selection}
            {(managed&&!has_feedback).then(||view!{<h3>"Check transcript"</h3>})}
            {(legacy || (detail.cancelled && detail.generated.is_some())).then(||view!{<Generated provider=provider desk=desk id=id allowed=legacy&&detail.item.allowed requested=legacy initial=detail.generated answers=answers share=share editor=editor />})}
            {detail.questions.into_iter().enumerate().map(|(i,q)|{
                let seconds=move||answers.with(|a|a[i].seconds);
                let update_time=move|s|{invalidate();answers.update(|a|a[i].seconds=s)};
                view!{
                    <article class="voice-card answer-card">
                        <h4>{format!("{}. {q}",i+1)}</h4>
                        <transcript_feedback::AnswerFields updates=updates i=i private=private compact=managed>
                        <div class="course-actions">
                            <label>"Start in seconds (optional)"<input type="number" min="0" max="86400" step="1"
                                prop:value=move||seconds().map(|s|s.to_string()).unwrap_or_default()
                                on:input=move|e|update_time(event_target_value(&e).parse::<i32>().ok().filter(|s|(0..=86400).contains(s))) /></label>
                            <button class="link-button" disabled=move||audio.get().is_none() on:click=move|_|{
                                if let Some(player)=audio.get_untracked(){update_time(Some(player.current_time() as i32))}
                            }>"Mark current time"</button>
                            <button class="link-button" disabled=move||audio.get().is_none()||seconds().is_none()
                                on:click=move|_|if let Some(s)=seconds(){play_at(audio,s)}>"Play answer"</button>
                        </div>
                        </transcript_feedback::AnswerFields>
                    </article>
                }
            }).collect_view()}
            {after}
            </div>
            <div class="review-pane p1-feedback">
            {managed.then(||view!{
                <div class="p1-row">
                    <h3>"IELTS feedback"</h3>
                    <button class="link-button" type="button" aria-expanded=move||editing.get().to_string()
                        on:click=move|_|editing.update(|open| *open = !*open)>{move||if editing.get(){"Done"}else{"Edit"}}</button>
                </div>
                {(!has_feedback).then(||view!{<small>"Feedback from the transcript only. The pronunciation and pace check is pending."</small>})}
            })}
            {automatic.filter(|_|has_feedback).map(|auto|view!{
                <aside class="p1-update" class:needs-update=move||changes.get()||retry.is_some()>
                    <strong role="status">{move||if changes.get(){"Feedback may be out of date"}else if retry.is_some(){"Feedback incomplete"}else if protected{"Your edits were kept"}else{"✓ All four criteria and overall feedback ready"}}</strong>
                    <small hidden=move||!changes.get()>"Update affected comments and the overall goal together. Your edits stay in place."</small>
                    <div class="p1-row">
                        <button type="button" class:primary-button=move||changes.get()||retry.is_some() class:secondary-button=move||!changes.get()&&retry.is_none()
                            disabled=move||!auto.allowed.get()||(!changes.get()&&retry.is_none())
                            on:click=move|_|auto.submit.run(json!({}))>{move||if changes.get(){"Regenerate feedback"}else{retry.unwrap_or("Regenerate feedback")}}</button>
                        <small>"Uses saved Azure results. No new audio check."</small>
                    </div>
                </aside>
            })}
            {managed.then(||view!{
                <div class="p1-comments" hidden=move||editing.get()>
                    {ielts_feedback::Rubric::Speaking.criteria().into_iter().enumerate().map(|(i,name)|view!{
                        <div hidden=!has_feedback&&matches!(i,0|3)><h4>{name}</h4><p>{move||criteria.with(|v|v[i].clone())}</p></div>
                    }).collect_view()}
                    <div class="p1-goal" hidden=!has_feedback><h4>"Overall feedback"</h4><p>{move||message.get()}</p></div>
                </div>
            })}
            <div class="p1-edit" hidden=reading>
            <article class="voice-card">
                <h4 hidden=managed>"IELTS Speaking feedback"</h4>
                {ielts_feedback::Rubric::Speaking.criteria().into_iter().enumerate().map(|(i,name)|view!{
                    <label>{name}<textarea maxlength="2000" rows="3" prop:value=move||criteria.with(|v|v[i].clone())
                        on:input=move|e|{
                            if let Some(&target)=Target::CRITERIA.get(i) {
                                tracking.update(|h|if let Some(h)=h {h.forget(target);});
                            }
                            refinement.edit(i,event_target_value(&e));
                        }></textarea></label>
                    {refinement.actions(i,name)}
                    {Target::CRITERIA.get(i).map(|&target|updates.undo_button(target))}
                }).collect_view()}
            </article>
            <overall::Field desk=desk id=id draft=draft controls=refinement message=message history=overall enabled=can_suggest />
            </div>
            </div>
            </div>
            {review_options}
            <small>"Listen before scoring pronunciation and fluency. Leave Speaking unchecked for short samples or insufficient evidence."</small>
            <feedback::Rubrics editor=editor writing=false speaking=true private=private />
            {(assisted && !private).then(||view!{
                <label class="toggle"><input type="checkbox" prop:checked=move||reviewed.get() on:change=move|e|reviewed.set(event_target_checked(&e)) />
                    "I checked the transcript and feedback against the recording."</label>
            })}
            {(!private).then(||view!{<label class="toggle"><input type="checkbox" prop:checked=move||share.get()
                disabled=move||answers.with(|a|a.iter().all(|v|v.transcript.trim().is_empty()))
                on:change=move|e|share.set(event_target_checked(&e)) />"I reviewed the transcripts and want to share them."</label>
            <small>"Only the selected student will receive this recording, the exercise, timestamps and feedback. Sharing transcripts and estimates is optional."</small>})}
            <Show when=move||pending_words.get()>
                <small>{if managed{"Regenerate feedback or discard word changes before previewing."}else{"Save or discard your word choices in Pronunciation before previewing feedback."}}</small>
            </Show>
            <button type="button" class="primary-button" disabled=move||!ready() on:click=move|_|{
                preview.set(true);
                if private { desk.nav.go(Page::Tools); }
            }>{if private{"View saved review"}else{"Preview feedback"}}</button>
            {private.then(||view!{<button type="button" class="secondary-button" disabled=move||!draft.ready()||(checking.get()&&!assessing.get())||pending_words.get()||desk.busy.get() on:click=move|_|desk.leave_review(false)>"Assess another recording"</button>})}
        </fieldset>
        <Show when=move||preview.get()>
            <div class="voice-card">
                <h3>{if private{"Private review"}else{"Student preview"}}</h3>
                <Summary provider=provider questions=prompts.get_value() result=summary() audio=audio private=private />
                <div class="course-actions">
                    <button class="secondary-button" disabled=move||desk.busy.get() on:click=move|_|preview.set(false)>"Edit review"</button>
                    {if private {
                        view!{<button class="primary-button" disabled=move||!ready() on:click=move|_|desk.load(None,None)>"Assess another recording"</button>}.into_any()
                    } else {
                        view!{<button class="primary-button" disabled=move||!ready() on:click=release>"Return feedback"</button>}.into_any()
                    }}
                </div>
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn splits_numbered_exercises_without_dropping_plain_prompts() {
        assert_eq!(
            super::questions(" 1. Fashion?\r\n\n2) Why?\nYour example\n2026 plans"),
            ["Fashion?", "Why?", "Your example", "2026 plans"]
        );
    }
}
