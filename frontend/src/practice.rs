use super::*;
use ielts_feedback::byte_offset;

const TYPES: &[(&str, &str)] = &[
    ("choice", "Multiple choice"),
    ("matching", "Matching"),
    ("completion", "Completion"),
    ("tfng", "True / False / Not Given"),
    ("ynng", "Yes / No / Not Given"),
    ("academic1", "Academic Task 1"),
    ("academic2", "Academic Task 2"),
    ("general1", "General Training Task 1"),
    ("general2", "General Training Task 2"),
];

#[derive(Clone, Deserialize)]
struct Listing {
    id: i64,
    title: String,
    mode: String,
    skill: String,
    minutes: Option<i32>,
    attempts: i32,
    count: usize,
    started: i32,
    finished: bool,
    paused: bool,
}

#[derive(Clone, Deserialize)]
struct Section {
    title: String,
    mode: String,
    passage: String,
    tasks: Vec<Task>,
}

#[derive(Clone, Deserialize)]
struct Task {
    question: Question,
    kind: String,
    hint: String,
    review: String,
}

#[derive(Clone, Deserialize, Serialize)]
struct Work {
    answers: Vec<String>,
    flags: Vec<bool>,
    notes: String,
    highlights: Vec<(usize, usize)>,
    current: usize,
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
struct Attempt {
    section: Option<Section>,
    number: i32,
    version: i64,
    finished: bool,
    automatic: bool,
    paused: bool,
    seconds: Option<i64>,
    title: String,
    attempts: i32,
    score: Option<i32>,
    marks: Option<Vec<Option<i32>>>,
    work: Option<Work>,
}

#[derive(Clone)]
enum Screen {
    List(Vec<Listing>),
    Create,
    Open(i64, Box<Attempt>),
}

#[derive(Clone, Copy)]
struct PracticePanel {
    api: Api,
    course: i64,
    teacher: bool,
    active: bool,
    screen: RwSignal<Option<Screen>>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
}

impl PracticePanel {
    fn url(self) -> String {
        format!("{API_BASE_URL}/api/courses/{}/practice", self.course)
    }
    fn fetch(self, id: Option<i64>, number: Option<i32>, post: Option<(RequestBuilder, Value)>) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        spawn_local(async move {
            let result = async {
                if let Some((request, data)) = post {
                    self.api.send::<i64>(request, Some(data)).await?;
                    if self.screen.is_disposed() {
                        return Err(accounts::UNAVAILABLE);
                    }
                    self.screen.set(None);
                }
                if let Some(id) = id {
                    let mut req = Request::get(&format!("{}/{id}", self.url()));
                    if let Some(n) = number {
                        req = req.query([("number", n.to_string())]);
                    }
                    self.api.send(req, None).await.map(|a| Screen::Open(id, a))
                } else {
                    self.api
                        .send(Request::get(&self.url()), None)
                        .await
                        .map(Screen::List)
                }
            }
            .await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(page) => self.screen.set(Some(page)),
                Err(e) => self.error.set(e),
            }
        });
    }
    fn action(self, id: i64, number: i32, version: i64, action: &str) {
        self.fetch(
            Some(id),
            Some(number),
            Some((
                Request::post(&format!("{}/{id}", self.url())),
                json!({"action":action,"number":number,"version":version}),
            )),
        );
    }
}

#[component]
pub(crate) fn Practice(api: Api, course: i64, teacher: bool, active: bool) -> impl IntoView {
    let panel = PracticePanel {
        api: api
            .with_conflict(
                "The attempt or source version changed. Refresh Practice and reopen the section.",
            )
            .with_validation("Check the section, task types, time limit and number of attempts."),
        course,
        teacher,
        active,
        screen: RwSignal::new(None),
        busy: RwSignal::new(false),
        error: RwSignal::new(""),
    };
    panel.fetch(None, None, None);
    view! {
        <section class="assessments practice">
            <div class="section-heading">
                <h2>"IELTS practice"</h2>
                <button class="link-button" disabled=move||panel.busy.get() on:click=move|_|{
                    if drafts::can_leave(){panel.fetch(None,None,None);}
                }>{move||panel.screen.with(|s|if matches!(s,None|Some(Screen::List(_))){"Refresh practice"}else{"Back to practice"})}</button>
            </div>
            <Show when=move||panel.busy.get()><p role="status">"Loading practice…"</p></Show>
            <p class="error-message" role="alert">{move||panel.error.get()}</p>
            {move||panel.screen.get().map(|screen|match screen{
                Screen::List(items)=>view!{<List panel=panel items=items />}.into_any(),
                Screen::Create=>view!{<Builder panel=panel />}.into_any(),
                Screen::Open(id,a)=>view!{<SessionView panel=panel id=id attempt=*a />}.into_any(),
            })}
        </section>
    }
}

#[component]
fn List(panel: PracticePanel, items: Vec<Listing>) -> impl IntoView {
    view! {
        <p>"Reading and Writing sections are separate from course grades. Timed sections submit your last saved work when time runs out."</p>
        {(panel.teacher&&panel.active).then(||view!{
            <button class="primary-button" disabled=move||panel.busy.get() on:click=move|_|panel.screen.set(Some(Screen::Create))>"New section"</button>
        })}
        {items.is_empty().then(||view!{<p class="empty-state">"No practice sections yet."</p>})}
        {items.into_iter().map(|item|{
            let mock=item.mode=="mock";
            let id=item.id;
            let number=item.started;
            let running=number>0&&!item.finished;
            let can_start=panel.active&&!panel.teacher&&!running&&number<item.attempts;
            let available=if panel.teacher{item.attempts}else{item.attempts-number};
            let timing=item.minutes.map_or("Untimed".to_owned(),|m|format!("{m} min + extra time"));
            let busy=move||panel.busy.get();
            let history=if running{number-1}else{number};
            view!{
                <article class="exam-card">
                    <small class="eyebrow">{format!("{} · {}",if mock{"Timed mock"}else{"Practice"},label(SKILLS,&item.skill))}</small>
                    <h3>{item.title}</h3>
                    <span>{format!("{} {} · {timing} · {available} {} {}",item.count,if item.count==1{"task"}else{"tasks"},
                        if available==1{"attempt"}else{"attempts"},if panel.teacher{"allowed"}else{"left"})}</span>
                    <small>{if mock{"No pauses. Review explanations after the last attempt."}else{"Pause and resume. Review any released explanations after each attempt."}}</small>
                    <div class="course-actions">
                        {panel.teacher.then(||view!{<button class="secondary-button" disabled=busy on:click=move|_|panel.fetch(Some(id),None,None)>"Preview section"</button>})}
                        {can_start.then(||view!{
                            <button class="primary-button" disabled=busy on:click=move|_|panel.action(id,number+1,0,"start")>
                                {if number>0{"Try again"}else if mock{"Start mock"}else{"Start practice"}}
                            </button>
                        })}
                        {(panel.active&&running).then(||view!{
                            <button class="primary-button" disabled=busy on:click=move|_|panel.fetch(Some(id),None,None)>
                                {if item.paused{"Open paused attempt"}else{"Continue attempt"}}
                            </button>
                        })}
                        {(history>0).then(||{
                            let selected=RwSignal::new(history);
                            view!{
                                <label>"Attempt "<select on:change=move|e|selected.set(event_target_value(&e).parse().unwrap_or(history))>
                                    {(1..=history).rev().map(|n|view!{<option value=n.to_string()>{n}</option>}).collect_view()}
                                </select></label>
                                <button class="secondary-button" disabled=busy on:click=move|_|panel.fetch(Some(id),Some(selected.get_untracked()),None)>"Review attempt"</button>
                            }
                        })}
                    </div>
                </article>
            }
        }).collect_view()}
    }
}

#[derive(Clone)]
struct Selected {
    item: i64,
    revision: i64,
    q: Question,
    kind: String,
    hint: String,
    review: String,
}

fn kinds(q: &Question) -> Vec<&'static str> {
    match (q.skill.as_str(), q.format.as_str()) {
        ("reading", "choice") => {
            let mut list = vec!["choice", "matching"];
            if q.options == ["True", "False", "Not Given"] {
                list.insert(0, "tfng");
            }
            if q.options == ["Yes", "No", "Not Given"] {
                list.insert(0, "ynng");
            }
            list
        }
        ("reading", "short") => vec!["completion"],
        ("writing", "manual") => vec!["academic1", "academic2", "general1", "general2"],
        _ => vec![],
    }
}

#[component]
fn Builder(panel: PracticePanel) -> impl IntoView {
    let key = window().crypto().ok().map(|c| c.random_uuid());
    let title = RwSignal::new(String::new());
    let mock = RwSignal::new(false);
    let minutes = RwSignal::new(None::<i32>);
    let attempts = RwSignal::new(3);
    let passage = RwSignal::new(String::new());
    let items = RwSignal::new(Vec::<Selected>::new());
    let add = Callback::new(move |entry: library::Entry| {
        let Some(q) = entry.content.question else {
            return;
        };
        let Some(&kind) = kinds(&q).first() else {
            panel
                .error
                .set("Choose an objective Reading question or a Writing rubric.");
            return;
        };
        if items.with_untracked(|v| v.iter().any(|t| t.item == entry.id || t.q.skill != q.skill)) {
            panel
                .error
                .set("Choose different questions from the same skill for this section.");
            return;
        }
        items.update(|v| {
            v.push(Selected {
                item: entry.id,
                revision: entry.version,
                q,
                kind: kind.into(),
                hint: String::new(),
                review: String::new(),
            })
        });
        panel.error.set("");
    });
    let copy = Callback::new(move |entry: library::Entry| {
        if let Some(text) = entry
            .content
            .passage()
            .filter(|s| s.encode_utf16().count() <= 20000)
        {
            passage.set(text);
            panel.error.set("");
        } else {
            panel.error.set(
                "Select a passage or document with text and attribution up to 20,000 characters.",
            );
        }
    });
    let publish = move |event: SubmitEvent| {
        event.prevent_default();
        let Some(key) = &key else {
            panel.error.set("Use a secure browser connection.");
            return;
        };
        if items.with_untracked(Vec::is_empty) {
            panel.error.set("Add at least one question from your bank.");
            return;
        }
        let message = "Publish this section to the whole course? The questions and review rules will be fixed.";
        if !window().confirm_with_message(message).unwrap_or(false) {
            return;
        }
        let timed_mock = mock.get_untracked();
        let tasks = items.with_untracked(|items| {
            items
                .iter()
                .map(|task| {
                    json!({
                        "item": task.item,
                        "revision": task.revision,
                        "kind": task.kind,
                        "hint": if timed_mock { "" } else { task.hint.as_str() },
                        "review": task.review,
                    })
                })
                .collect::<Vec<_>>()
        });
        let body = json!({
            "title": title.get_untracked(),
            "mode": if timed_mock { "mock" } else { "practice" },
            "attempts": attempts.get_untracked(),
            "minutes": minutes.get_untracked(),
            "passage": passage.get_untracked(),
            "tasks": tasks,
        });
        let request = Request::post(&panel.url()).header("Idempotency-Key", key);
        panel.fetch(None, None, Some((request, body)));
    };
    view! {
        <h3>"New Reading or Writing section"</h3>
        <p>"Select up to 40 published questions for one skill. Copy a passage into the empty text field or write your own. Include required attribution."</p>
        <div class="course-actions">
            <library::Picker api=panel.api question=true busy=Signal::derive(move||panel.busy.get()||items.with(Vec::len)>=40) choose=add />
            <library::Picker api=panel.api question=false busy=Signal::derive(move||panel.busy.get()||!passage.with(String::is_empty)) choose=copy />
        </div>
        <form class="account-form" on:submit=publish>
            <fieldset class="account-form" disabled=move||panel.busy.get()>
                <label>"Section title"<input required maxlength="200" on:input=move|e|title.set(event_target_value(&e)) /></label>
                <div class="practice-settings">
                    <label>"Mode"<select on:change=move|e|mock.set(event_target_value(&e)=="mock")>
                        <option value="practice">"Practice"</option><option value="mock">"Timed mock"</option>
                    </select></label>
                    <label>"Time limit in minutes"<input type="number" min="1" max="480" required=move||mock.get() placeholder="Untimed" on:input=move|e|minutes.set(event_target_value(&e).parse().ok()) /></label>
                    <label>"Attempts allowed"<input type="number" min="1" max="100" required value="3" on:input=move|e|attempts.set(event_target_value(&e).parse().unwrap_or(0)) /></label>
                </div>
                <small>{move||if mock.get(){"A timer is required. No pauses or hints. Explanations appear only after the final attempt."}else{"Optional timer. Students may pause and use hints. Explanations appear after each attempt."}}</small>
                <label>"Passage or task context"<textarea rows="6" maxlength="20000" prop:value=move||passage.get() on:input=move|e|passage.set(event_target_value(&e)) /></label>
                <For each=move||items.get() key=|t|t.item children=move|task|{
                    let id=task.item;
                    let update=move|field:&str,value:String|items.update(|v|if let Some(row)=v.iter_mut().find(|t|t.item==id){
                        match field{"hint"=>row.hint=value,"review"=>row.review=value,_=>row.kind=value}
                    });
                    view!{
                        <div class="exam-card">
                            <strong>{task.q.prompt.clone()}</strong>
                            <label>"Task type"<select on:change=move|e|update("kind",event_target_value(&e))>
                                {kinds(&task.q).into_iter().map(|k|view!{<option value=k>{label(TYPES,k).to_owned()}</option>}).collect_view()}
                            </select></label>
                            <label hidden=move||mock.get()>"Practice hint (optional)"<input maxlength="500" on:input=move|e|update("hint",event_target_value(&e)) /></label>
                            <label>"Explanation for students (optional)"<textarea maxlength="2000" on:input=move|e|update("review",event_target_value(&e)) /></label>
                            <button type="button" class="link-button" on:click=move|_|items.update(|v|v.retain(|t|t.item!=id))>"Remove task"</button>
                        </div>
                    }
                }/>
                <small>"Bank explanations and marking notes stay private. Only the hints and explanations entered here are shared."</small>
                <button class="primary-button" disabled=move||items.with(Vec::is_empty)>"Publish section"</button>
            </fieldset>
        </form>
    }
}

fn time(seconds: i64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[component]
fn SessionView(panel: PracticePanel, id: i64, attempt: Attempt) -> impl IntoView {
    let number = attempt.number;
    let version = attempt.version;
    if attempt.paused {
        return view!{
            <article class="exam-card">
                <small class="eyebrow">"Practice paused"</small>
                <h3>{attempt.title}</h3>
                <p>{attempt.seconds.map(|s|format!("{} remaining",time(s)))}</p>
                <button class="primary-button" disabled=move||panel.busy.get() on:click=move|_|panel.action(id,number,version,"resume")>"Resume practice"</button>
            </article>
        }.into_any();
    }
    let Some(s) = attempt.section else {
        return ().into_any();
    };
    if panel.teacher || attempt.finished {
        let total = s.tasks.iter().map(|t| t.question.points).sum::<i32>();
        let writing = s.tasks[0].question.skill == "writing";
        let ranges = attempt
            .work
            .as_ref()
            .map(|w| w.highlights.clone())
            .unwrap_or_default();
        return view!{
            <h3>{s.title}</h3>
            {panel.teacher.then(||view!{<p>"Teacher preview · Keys stay private."</p>})}
            {(!panel.teacher).then(||view!{
                <div class="practice-bar">
                    <strong>{if attempt.automatic{"Time expired · Last saved work submitted"}else{"Attempt submitted"}}</strong>
                    <span>{format!("Attempt {number} of {}",attempt.attempts)}</span>
                    {attempt.score.map(|score|view!{<strong>{format!("{score} / {total} points")}</strong>})}
                    {writing.then(||view!{<span>"Writing self-review · No grade or band estimate"</span>})}
                </div>
            })}
            {(!s.passage.is_empty()).then(||passage_view(&s.passage,&ranges))}
            {s.tasks.into_iter().enumerate().map(|(i,t)|{
                let answer=attempt.work.as_ref().map(|w|w.answers[i].clone());
                let mark=attempt.marks.as_ref().and_then(|m|m[i]);
                view!{
                    <article class="exam-card">
                        <small class="eyebrow">{label(TYPES,&t.kind).to_owned()}</small>
                        <Prompt index=i q=t.question.clone() />
                        {t.question.correct.map(|key|view!{<strong>{format!("Key · {key}")}</strong>})}
                        {answer.map(|value|view!{<p class="exam-copy"><strong>"Your response · "</strong>{if value.trim().is_empty(){"Unanswered".to_owned()}else{value}}</p>})}
                        {mark.map(|v|view!{<strong>{format!("{v} / {} points",t.question.points)}</strong>})}
                        {(panel.teacher&&!t.hint.is_empty()).then(||view!{<p>{format!("Hint · {}",t.hint)}</p>})}
                        {(!t.review.is_empty()).then(||view!{<p class="exam-copy"><strong>"Explanation · "</strong>{t.review}</p>})}
                    </article>
                }
            }).collect_view()}
            {attempt.work.filter(|w|!w.notes.is_empty()).map(|w|view!{<p class="exam-copy"><strong>"Your notes · "</strong>{w.notes}</p>})}
        }.into_any();
    }
    view! {<Run panel=panel id=id number=number section=s seconds=attempt.seconds />}.into_any()
}

fn passage_view(text: &str, ranges: &[(usize, usize)]) -> impl IntoView + use<> {
    let mut start = 0;
    let mut fragments = vec![];
    for &(a, b) in ranges {
        if let (Some(plain), Some(highlight)) = (text.get(start..a), text.get(a..b)) {
            fragments
                .push(view! {<span>{plain.to_owned()}</span><mark>{highlight.to_owned()}</mark>});
            start = b;
        }
    }
    view! {<p class="exam-copy reading-copy">{fragments.collect_view()}{text[start..].to_owned()}</p>}
}

#[component]
fn Passage(text: String, work: RwSignal<Work>) -> impl IntoView {
    let text = StoredValue::new(text);
    let area = NodeRef::<leptos::html::Textarea>::new();
    let error = RwSignal::new("");
    let selecting = RwSignal::new(false);
    let ranges = Memo::new(move |_| work.with(|w| w.highlights.clone()));
    let highlight = move |_| {
        let Some(el) = area.get_untracked() else {
            return;
        };
        let offsets = el
            .selection_start()
            .ok()
            .flatten()
            .zip(el.selection_end().ok().flatten());
        let Some((a, b)) = offsets.and_then(|(a, b)| {
            text.with_value(|s| byte_offset(s, a as usize).zip(byte_offset(s, b as usize)))
        }) else {
            return;
        };
        if text.with_value(|s| s[a..b].trim().is_empty())
            || ranges.with_untracked(|v| v.len() >= 50 || v.iter().any(|&(l, r)| a < r && b > l))
        {
            error.set("Select a new passage without overlapping another highlight. Up to 50 highlights are allowed.");
            return;
        }
        work.update(|w| {
            w.highlights.push((a, b));
            w.highlights.sort_unstable();
        });
        error.set("");
        selecting.set(false);
    };
    view! {
        <div class="practice-passage">
            <div hidden=move||selecting.get()>
                {move||ranges.with(|r|text.with_value(|s|passage_view(s,r)))}
                <button type="button" class="link-button" on:click=move|_|selecting.set(true)>"Add highlight"</button>
                <button type="button" class="link-button" hidden=move||ranges.with(Vec::is_empty)
                    on:click=move|_|work.update(|w|w.highlights.clear())>"Clear highlights"</button>
            </div>
            <div hidden=move||!selecting.get()>
                <label>"Select a passage"<textarea rows="12" readonly node_ref=area prop:value=text.get_value() /></label>
                <p role="alert">{move||error.get()}</p>
                <button type="button" class="secondary-button" on:click=highlight>"Highlight selection"</button>
                <button type="button" class="link-button" on:click=move|_|{selecting.set(false);error.set("");}>"Cancel"</button>
            </div>
        </div>
    }
}

#[component]
fn Run(
    panel: PracticePanel,
    id: i64,
    number: i32,
    section: Section,
    seconds: Option<i64>,
) -> impl IntoView {
    let n = section.tasks.len();
    let work = RwSignal::new(Work {
        answers: vec![String::new(); n],
        flags: vec![false; n],
        notes: String::new(),
        highlights: vec![],
        current: 0,
    });
    let draft = drafts::Draft::connect(
        panel.api,
        panel.course,
        format!("practice/{id}/{number}"),
        true,
        move || work.with(|w| json!(w)),
        move |data| {
            if let Ok(saved) = serde_json::from_value::<Work>(data)
                && saved.answers.len() == n
                && saved.flags.len() == n
                && saved.current < n
            {
                work.set(saved)
            }
        },
    );
    let remaining = RwSignal::new(seconds);
    if let Some(duration) = seconds {
        let start = js_sys::Date::now();
        let tick = move || {
            if remaining
                .try_get_untracked()
                .flatten()
                .is_none_or(|v| v == 0)
            {
                return;
            }
            let left =
                (duration - ((js_sys::Date::now() - start) / 1000.) as i64).clamp(0, duration);
            remaining.set(Some(left));
            if left == 0 && !panel.busy.get_untracked() {
                panel.fetch(Some(id), Some(number), None);
            }
        };
        if let Ok(interval) = set_interval_with_handle(tick, std::time::Duration::from_secs(1)) {
            on_cleanup(move || interval.clear());
        }
    }
    let expired = move || remaining.get() == Some(0);
    let blocked = move || !draft.ready() || panel.busy.get() || expired();
    let current = Memo::new(move |_| work.with(|w| w.current));
    let answered = move || work.with(|w| w.answers.iter().filter(|s| !s.trim().is_empty()).count());
    let finish = move |_| {
        if blocked() {
            return;
        }
        let message = format!(
            "Submit this attempt with {} of {n} answered? Unanswered items receive no credit.",
            answered()
        );
        if window().confirm_with_message(&message).unwrap_or(false) {
            panel.action(id, number, draft.version(), "submit")
        }
    };
    let has_passage = !section.passage.is_empty();
    view! {
        <h3>{section.title}</h3>
        <div class="practice-bar">
            <strong>{format!("{} · Attempt {number}",if section.mode=="mock"{"Timed mock"}else{"Practice"})}</strong>
            <span>{move||format!("{} / {n} answered",answered())}</span>
            <strong role="timer">{move||remaining.get().map(|s|format!("{} remaining",time(s)))}</strong>
            {(section.mode=="practice").then(||view!{
                <button type="button" class="secondary-button" disabled=blocked on:click=move|_|panel.action(id,number,draft.version(),"pause")>"Pause practice"</button>
            })}
        </div>
        {draft.notice()}
        <Show when=expired>
            <p role="alert">"Time is up. Only saved answers count."</p>
            <button type="button" class="secondary-button" disabled=move||panel.busy.get() on:click=move|_|panel.fetch(Some(id),Some(number),None)>"View saved result"</button>
        </Show>
        <fieldset class="account-form" disabled=move||panel.busy.get()||!draft.editable()||expired()>
            <div class="question-map" role="group" aria-label="Question navigation">
                {(0..n).map(|i|{
                    let status=move||work.with(|w|format!("{}{}",if w.answers[i].trim().is_empty(){"Unanswered"}else{"Answered"},if w.flags[i]{" · Flagged"}else{""}));
                    view!{<button type="button" aria-current=move||(current.get()==i).then_some("step")
                        aria-label=move||format!("Question {} · {}",i+1,status()) title=status
                        on:click=move|_|work.update(|w|w.current=i)>
                        {i+1}{move||work.with(|w|if w.flags[i]{" ⚑"}else if w.answers[i].trim().is_empty(){""}else{" ✓"})}
                    </button>}
                }).collect_view()}
            </div>
            <div class="task-layout" class:with-passage=has_passage>
                {has_passage.then(||view!{<Passage text=section.passage work=work />})}
                <div>
                    {section.tasks.into_iter().enumerate().map(|(i,t)|{
                        let value=move||work.with(|w|w.answers[i].clone());
                        let update=move|v|work.update(|w|w.answers[i]=v);
                        let q=t.question;
                        view!{
                            <div class="exam-card" hidden=move||current.get()!=i>
                                <small class="eyebrow">{label(TYPES,&t.kind).to_owned()}</small>
                                <Prompt index=i q=q.clone() />
                                {match q.format.as_str(){
                                    "choice"=>view!{
                                        <label>"Your answer"<select on:change=move|e|update(event_target_value(&e))>
                                            <option value="" prop:selected=move||value().is_empty()>"Select an answer"</option>
                                            {q.options.into_iter().map(|o|{let choice=o.clone();view!{<option value=o.clone() prop:selected=move||value()==choice>{o.clone()}</option>}}).collect_view()}
                                        </select></label>
                                    }.into_any(),
                                    "short"=>view!{<label>"Your answer"<input maxlength="500" prop:value=value on:input=move|e|update(event_target_value(&e)) /></label>}.into_any(),
                                    _=>view!{
                                        <label>"Your response"<textarea rows="12" maxlength="20000" prop:value=value on:input=move|e|update(event_target_value(&e)) /></label>
                                        <small>{move||format!("Word count · {}",value().split_whitespace().count())}</small>
                                    }.into_any()
                                }}
                                <label class="toggle"><input type="checkbox" prop:checked=move||work.with(|w|w.flags[i])
                                    on:change=move|e|work.update(|w|w.flags[i]=event_target_checked(&e)) />"Flag for review"</label>
                                {(!t.hint.is_empty()).then(||view!{<details><summary>"Show hint"</summary><p>{t.hint}</p></details>})}
                            </div>
                        }
                    }).collect_view()}
                    <div class="course-actions">
                        <button type="button" class="secondary-button" disabled=move||current.get()==0 on:click=move|_|work.update(|w|w.current=w.current.saturating_sub(1))>"Previous"</button>
                        <button type="button" class="secondary-button" disabled=move||current.get()+1==n on:click=move|_|work.update(|w|w.current=(w.current+1).min(n-1))>"Next"</button>
                    </div>
                    <label>"Private notes"<textarea maxlength="4000" rows="3" prop:value=move||work.with(|w|w.notes.clone()) on:input=move|e|work.update(|w|w.notes=event_target_value(&e)) /></label>
                </div>
            </div>
            <button type="button" class="primary-button" disabled=blocked on:click=finish>"Submit attempt"</button>
        </fieldset>
    }
}
