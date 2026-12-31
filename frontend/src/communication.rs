use super::*;
use accounts::Api;
use assignments::local_time;
use leptos::leptos_dom::helpers::window_event_listener_untyped;
use serde_json::{Value, json};
use workspace::{CheckLink, ReviewTarget, SpeakingView};

const INBOX: &str = "/api/inbox";
const REPORTS: &str = "/api/admin/message-reports";

#[derive(Clone, Deserialize, PartialEq)]
struct Course {
    id: i64,
    title: String,
    active: bool,
}
#[derive(Clone, Deserialize, PartialEq)]
struct Alert {
    course_id: Option<i64>,
    review_id: Option<i64>,
    job_id: Option<i64>,
    preview_generation: Option<i64>,
    #[serde(default)]
    failed: bool,
    #[serde(default)]
    announce: bool,
    item: String,
    label: String,
    occurred: i64,
    thread: Option<String>,
    unread: bool,
}
#[derive(Clone, Deserialize, PartialEq)]
struct Block {
    course_id: i64,
    blocked_id: i64,
    name: String,
}
#[derive(Clone, Deserialize, PartialEq, Default)]
struct Inbox {
    courses: Vec<Course>,
    alerts: Vec<Alert>,
    unread: i64,
    blocks: Vec<Block>,
    messages: bool,
    activity: bool,
    #[serde(default)]
    pronunciation: bool,
    #[serde(default)]
    private_previews: bool,
    #[serde(default)]
    checking: bool,
}
#[derive(Clone, Deserialize)]
struct Topic {
    thread: String,
    label: String,
    can_post: bool,
    blocked: bool,
}
#[derive(Clone, Deserialize)]
struct Message {
    id: i64,
    author: String,
    mine: bool,
    body: String,
    sent_at: i64,
    reported: bool,
}
#[derive(Clone, Deserialize)]
struct Conversation {
    topics: Vec<Topic>,
    thread: String,
    posts: Vec<Message>,
    older: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Alerts,
    Messages,
    Settings,
}

// A tab left open overnight should not keep the API or database awake.
// Manual refresh remains available regardless of recent activity.
const REFRESH_MS: f64 = 60_000.0;
const IDLE_MS: f64 = 3.0 * 60_000.0;

fn refresh_due(now: f64, activity: f64, last_request: f64, hidden: bool, alerts: bool) -> bool {
    alerts && !hidden && now - activity < IDLE_MS && now - last_request >= REFRESH_MS
}

enum Action {
    Refresh,
    Update(Value),
    Open(i64, String, Option<i64>),
    Send(String, String),
    Safety(i64, Value),
}

#[derive(Clone, Copy)]
struct Panel {
    api: Api,
    last_request: RwSignal<f64>,
    tab: RwSignal<Tab>,
    data: RwSignal<Inbox>,
    conversation: RwSignal<Option<Conversation>>,
    course: RwSignal<i64>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
    notice: RwSignal<&'static str>,
    draft: RwSignal<String>,
    key: RwSignal<Option<String>>,
}

fn messages(course: i64) -> String {
    format!("{API_BASE_URL}/api/courses/{course}/messages")
}

impl Panel {
    fn run(self, action: Action) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.last_request.set(js_sys::Date::now());
        self.notice.set("");
        self.error.set("");
        spawn_local(async move {
            let result = self.request(action).await;
            if self.busy.is_disposed() {
                return;
            }
            if let Err(message) = result {
                self.error.set(message)
            }
            self.busy.set(false);
        });
    }

    fn open(self, course: i64, thread: String, before: Option<i64>) {
        let changed = self.course.get_untracked() != course
            || self
                .conversation
                .with_untracked(|v| v.as_ref().is_none_or(|v| v.thread != thread));
        if changed
            && !self.draft.with_untracked(String::is_empty)
            && !window()
                .confirm_with_message("Discard this unsent message and switch conversations?")
                .unwrap_or(false)
        {
            // Restore the selected option after cancelling the switch.
            self.conversation.update(|_| {});
            return;
        }
        if changed {
            self.draft.set(String::new());
            self.key.set(None);
        }
        self.run(Action::Open(course, thread, before));
    }

    async fn request(self, action: Action) -> Result<(), &'static str> {
        let mut course = self.course.get_untracked();
        let mut thread = self
            .conversation
            .with_untracked(|v| v.as_ref().map(|v| v.thread.clone()));
        let mut before = None;
        let mut load = false;
        let inbox = format!("{API_BASE_URL}{INBOX}");
        match action {
            Action::Refresh => {}
            Action::Update(data) => {
                self.api
                    .send::<bool>(Request::patch(&inbox), Some(data))
                    .await?;
                if self.busy.is_disposed() {
                    return Ok(());
                }
                self.notice.set("Inbox updated.");
            }
            Action::Open(id, topic, cursor) => {
                course = id;
                thread = Some(topic);
                before = cursor;
                load = true;
            }
            Action::Send(body, key) => {
                let data = json!({"thread":thread,"body":body});
                self.api
                    .send::<i64>(
                        Request::post(&messages(course)).header("Idempotency-Key", &key),
                        Some(data),
                    )
                    .await?;
                if self.busy.is_disposed() {
                    return Ok(());
                }
                self.draft.set(String::new());
                self.key.set(None);
                self.notice.set("Message sent.");
                load = true;
            }
            Action::Safety(id, data) => {
                let report = data["action"] == "report";
                self.api
                    .send::<bool>(
                        Request::post(&format!("{}/{id}", messages(course))),
                        Some(data),
                    )
                    .await?;
                if self.busy.is_disposed() {
                    return Ok(());
                }
                self.notice.set(if report {
                    "Report sent to administrators."
                } else {
                    "Sender blocked in this course."
                });
                load = true;
            }
        }
        if load && let Some(topic) = thread {
            let mut request = Request::get(&messages(course)).query([("thread", topic)]);
            if let Some(id) = before {
                request = request.query([("before", id.to_string())]);
            }
            let response = self.api.send::<Conversation>(request, None).await;
            if self.busy.is_disposed() {
                return Ok(());
            }
            let conversation = match response {
                Ok(v) => v,
                Err(e) => {
                    self.conversation.set(None);
                    return Err(e);
                }
            };
            let items = conversation
                .posts
                .iter()
                .filter(|p| !p.mine)
                .map(|p| format!("message-{}", p.id))
                .collect::<Vec<_>>();
            self.course.set(course);
            self.conversation.set(Some(conversation));
            self.tab.set(Tab::Messages);
            if !items.is_empty() {
                self.api
                    .send::<bool>(
                        Request::patch(&inbox),
                        Some(json!({"action":"read","items":items})),
                    )
                    .await?;
                if self.busy.is_disposed() {
                    return Ok(());
                }
            }
        }
        let data = self.api.send::<Inbox>(Request::get(&inbox), None).await?;
        if self.busy.is_disposed() {
            return Ok(());
        }
        if !data.courses.iter().any(|c| c.id == course) {
            self.conversation.set(None);
        }
        self.data.set(data);
        Ok(())
    }
}

impl Alert {
    fn link(&self) -> Option<CheckLink> {
        Some(CheckLink {
            course: self.course_id,
            review: self.review_id?,
            target: match (self.job_id, self.preview_generation) {
                (Some(job), None) => ReviewTarget::Pronunciation(job),
                (None, Some(generation)) => ReviewTarget::Preview(generation),
                _ => return None,
            },
        })
    }
    fn action(&self) -> &'static str {
        if self.failed {
            "Review and retry"
        } else if self.preview_generation.is_some() {
            "Open preview"
        } else {
            "View results"
        }
    }
    fn context(&self, courses: &[Course]) -> String {
        self.course_id
            .map(|c| course_name(courses, c))
            .unwrap_or_else(|| "Teacher Tools".to_owned())
    }
}

pub(super) fn read_item(api: Api, nav: Navigation, item: String) {
    spawn_local(async move {
        if api
            .send::<bool>(
                Request::patch(&format!("{API_BASE_URL}{INBOX}")),
                Some(json!({"action":"read","items":[item]})),
            )
            .await
            .is_ok()
        {
            nav.refresh_checks();
        }
    });
}

fn toast_candidates(panel: Panel, nav: Navigation, jobs: &[String]) -> Vec<Alert> {
    if jobs.is_empty() || (nav.page.get() == Page::Inbox && panel.tab.get() == Tab::Alerts) {
        return Vec::new();
    }
    panel.data.with(|data| {
        data.alerts
            .iter()
            .filter(|a| {
                let Some(link) = a.link() else {
                    return false;
                };
                if !a.unread || !jobs.contains(&a.item) {
                    return false;
                }
                if !nav.speaking_visible(link.course) {
                    return true;
                }
                match nav.speaking_view(link.course).get() {
                    Some(SpeakingView::History) => false,
                    Some(SpeakingView::Review(id)) => id != link.review,
                    None => true,
                }
            })
            .cloned()
            .collect()
    })
}

fn group_title(count: usize, failed: usize, previews: usize) -> String {
    if previews > 0 {
        let category = if previews == count {
            "private previews"
        } else {
            "speaking tasks"
        };
        return match failed {
            0 => format!("{count} {category} ready"),
            n if n == count => format!("{count} {category} failed"),
            n => format!("{count} {category} · {} ready, {n} failed", count - n),
        };
    }
    match failed {
        0 => format!("{count} pronunciation assessments ready"),
        n if n == count => format!("{count} pronunciation checks failed"),
        n => format!(
            "Pronunciation assessments · {} ready, {n} failed",
            count - n
        ),
    }
}

// Toast claims are atomic across tabs. Reading or dismissing an item removes
// it from the current group without acknowledging other results.
#[component]
fn CheckToasts(panel: Panel, nav: Navigation) -> impl IntoView {
    let ids = RwSignal::new(Vec::<String>::new());
    let visible = RwSignal::new(!document().hidden());
    let listener = window_event_listener_untyped("visibilitychange", move |_| {
        visible.set(!document().hidden())
    });
    on_cleanup(move || listener.remove());
    Effect::new(move |_| {
        if !visible.get() {
            return;
        }
        let jobs = panel.data.with(|data| {
            data.alerts
                .iter()
                .filter(|a| a.unread && a.announce)
                .map(|a| a.item.clone())
                .collect::<Vec<_>>()
        });
        if jobs.is_empty() {
            return;
        }
        spawn_local(async move {
            if let Ok(claimed) = panel
                .api
                .send::<Vec<String>>(
                    Request::post(&format!("{API_BASE_URL}{INBOX}/announcements")),
                    Some(json!(jobs)),
                )
                .await
                && !claimed.is_empty()
            {
                if ids.is_disposed() {
                    return;
                }
                let display = untrack(|| toast_candidates(panel, nav, &claimed));
                ids.update(|list| list.extend(display.iter().map(|a| a.item.clone())));
            }
        });
    });
    let group = Memo::new(move |_| ids.with(|current| toast_candidates(panel, nav, current)));
    // Suppressed items should not reappear after leaving the review or Inbox.
    Effect::new(move |_| {
        let keep = group.with(|items| items.iter().map(|a| a.item.clone()).collect::<Vec<_>>());
        if ids.with_untracked(|current| current != &keep) {
            ids.set(keep);
        }
    });
    view! {
        <div class="check-notices" aria-live="polite" aria-atomic="true">
            {move||{
                let alerts=group.get();
                let first=alerts.first()?;
                let failed=alerts.iter().filter(|a|a.failed).count();
                let previews=alerts.iter().filter(|a|a.preview_generation.is_some()).count();
                let dismiss=if previews==0 {"Dismiss pronunciation notification"} else if previews==alerts.len() {"Dismiss private preview notification"} else {"Dismiss speaking notifications"};
                let target=(alerts.len()==1).then(||first.link()).flatten();
                let (title,action)=if target.is_some(){
                    (first.label.clone(),first.action())
                } else {
                    (group_title(alerts.len(),failed,previews),"View notifications")
                };
                Some(view!{
                    <div class="check-toast" class:failed=(failed>0)>
                        <span class="check-symbol" aria-hidden="true">{if failed>0 {"!"}else{"✓"}}</span>
                        <div>
                            <strong>{title}</strong>
                            <button type="button" class="link-button" on:click=move |_|{
                                if let Some(target)=target { nav.open_check(target); }
                                else { panel.tab.set(Tab::Alerts); nav.go(Page::Inbox); }
                            }>{action}</button>
                        </div>
                        <button class="dismiss-check" type="button" aria-label=dismiss
                            on:click=move |_|ids.set(Vec::new())>"×"</button>
                    </div>
                })
            }}
        </div>
    }
}

#[component]
pub(super) fn InboxPanel(api: Api, nav: Navigation, teacher: bool) -> impl IntoView {
    let panel = Panel {
        api: api.with_conflict("This message changed. Refresh the conversation and try again."),
        last_request: RwSignal::new(0.0),
        data: RwSignal::new(Inbox::default()),
        conversation: RwSignal::new(None),
        course: RwSignal::new(0),
        tab: RwSignal::new(Tab::Alerts),
        busy: RwSignal::new(false),
        error: RwSignal::new(""),
        notice: RwSignal::new(""),
        draft: RwSignal::new(String::new()),
        key: RwSignal::new(None),
    };
    let expanded = move || nav.page.get() == Page::Inbox;
    Effect::new(move |_| nav.unread.set(panel.data.with(|d| d.unread)));
    let busy = move || panel.busy.get();
    let activity = RwSignal::new(js_sys::Date::now());
    // Refresh silently while a job is active. Never disable a message editor
    // or let an earlier background snapshot overwrite an interactive request.
    let pending = RwSignal::new(false);
    let syncing = RwSignal::new(false);
    let refresh = move || {
        let now = js_sys::Date::now();
        if teacher
            && !document().hidden()
            && (pending.get_untracked()
                || panel.data.with_untracked(|i| i.checking)
                    && now - panel.last_request.get_untracked() >= 5000.)
        {
            if syncing.get_untracked() || panel.busy.get_untracked() {
                return;
            }
            pending.set(false);
            syncing.set(true);
            panel.last_request.set(now);
            spawn_local(async move {
                let snapshot = api
                    .send::<Inbox>(Request::get(&format!("{API_BASE_URL}{INBOX}")), None)
                    .await;
                if syncing.is_disposed() {
                    return;
                }
                syncing.set(false);
                if panel.last_request.get_untracked() == now
                    && let Ok(data) = snapshot
                    && panel.data.with_untracked(|d| *d != data)
                {
                    panel.data.set(data);
                }
            });
        } else if refresh_due(
            js_sys::Date::now(),
            activity.get_untracked(),
            panel.last_request.get_untracked(),
            document().hidden(),
            nav.page.get_untracked() != Page::Inbox || panel.tab.get_untracked() == Tab::Alerts,
        ) {
            panel.run(Action::Refresh);
        }
    };
    refresh();
    Effect::new(move |_| {
        if nav.check_refresh.get() != 0 {
            pending.set(true);
            refresh();
        }
    });
    // Avoid starting requests on pointerdown or keydown. That could disable
    // an inbox button before the corresponding click reaches it.
    for event in [
        "visibilitychange",
        "focus",
        "keydown",
        "pointerdown",
        "wheel",
    ] {
        let listener = window_event_listener_untyped(event, move |_| {
            if !document().hidden() {
                activity.set(js_sys::Date::now());
                if event == "visibilitychange" {
                    pending.set(teacher);
                    refresh();
                }
            }
        });
        on_cleanup(move || listener.remove());
    }
    // Regular Inbox requests stay a minute apart.
    if let Ok(interval) = set_interval_with_handle(refresh, std::time::Duration::from_secs(6)) {
        on_cleanup(move || interval.clear());
    }
    let select = move |tab: Tab| {
        panel.tab.set(tab);
        panel.notice.set("");
        panel.error.set("");
        if tab == Tab::Messages {
            let id = panel.course.get_untracked();
            if let Some(course) = panel.data.with_untracked(|d| {
                d.courses
                    .iter()
                    .find(|c| c.id == id)
                    .or_else(|| d.courses.first())
                    .map(|c| c.id)
            }) {
                let topic = panel.conversation.with_untracked(|c| {
                    c.as_ref()
                        .map_or_else(|| "announcements".into(), |v| v.thread.clone())
                });
                panel.open(course, topic, None);
            }
        } else {
            panel.run(Action::Refresh)
        }
    };
    // Background checks must not reset unsaved notification preferences.
    let settings = Memo::new(move |_| {
        panel.data.with(|d| {
            (
                d.messages,
                d.activity,
                d.pronunciation,
                d.private_previews,
                d.blocks.clone(),
                d.courses.clone(),
            )
        })
    });
    let show_alerts = move || {
        panel.tab.set(Tab::Alerts);
        nav.go(Page::Inbox);
    };
    view! {
        {teacher.then(||view!{<CheckToasts panel=panel nav=nav />})}
        <section class="card recent side-body" hidden=move ||nav.page.get()!=Page::Courses>
            <div class="side-heading">
                <h2>"Recent activity"</h2>
                <button class="link-button" on:click=move |_| show_alerts()>"Inbox"<workspace::Icon name="Next" /></button>
            </div>
            {move ||panel.data.with(|data|{
                data.alerts.iter().take(3).map(|alert|{
                    let course=alert.context(&data.courses);
                    let link=alert.link();
                    view!{<button class="recent-item" class:unread=alert.unread on:click=move |_|if let Some(link)=link{nav.open_check(link)}else{show_alerts()}>
                        <strong>{alert.label.clone()}</strong><small>{course}</small>
                    </button>}
                }).collect_view()
            })}
            <Show when=move ||panel.data.with(|data|data.alerts.is_empty())>
                <p>{move|| if busy() {"Checking inbox…"}else if !panel.error.get().is_empty() {"Open the inbox to retry."}else{"No notifications yet."}}</p>
            </Show>
        </section>
        <section class="card inbox" hidden=move ||!expanded()>
            <div class="section-heading">
                <div><p class="eyebrow">"Communication"</p><h2>"Inbox"
                    <span class="inbox-count" aria-live="polite">{move||panel.data.with(|d|format!("{} unread",d.unread))}</span>
                </h2></div>
            </div>
            <div class="inbox-tabs">
                {[(Tab::Alerts,"Notifications"),(Tab::Messages,"Messages"),(Tab::Settings,"Settings")].into_iter().map(|(tab,label)|view!{
                    <button class="link-button" aria-pressed=move||(panel.tab.get()==tab).to_string() disabled=busy on:click=move|_|select(tab)>{label}</button>
                }).collect_view()}
                <button class="link-button" disabled=busy on:click=move|_|select(panel.tab.get_untracked())>"Refresh inbox"</button>
            </div>
            <Show when=move||!panel.notice.get().is_empty()><p class="success-message" role="status">{move||panel.notice.get()}</p></Show>
            <Show when=move||panel.tab.get()==Tab::Alerts>{move||view!{<Alerts panel=panel data=panel.data.get() nav=nav />}}</Show>
            <Show when=move||panel.tab.get()==Tab::Settings>{move||{settings.track(); view!{<Settings panel=panel data=panel.data.get_untracked() teacher=teacher />}}}</Show>
            <Show when=move||panel.tab.get()==Tab::Messages>
                {move||panel.conversation.get().map(|v|view!{<ConversationView panel=panel conversation=v />})}
                <Show when=move||panel.data.with(|v|v.courses.is_empty())><p>"No courses available for messaging."</p></Show>
            </Show>
            <Show when=busy><p role="status">"Updating inbox…"</p></Show>
            <Show when=move||!panel.error.get().is_empty()><p role="alert" class="error-message">{move||panel.error.get()}</p></Show>
        </section>
    }
}

fn course_name(courses: &[Course], id: i64) -> String {
    courses
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.title.clone())
        .unwrap_or_default()
}

#[component]
fn Alerts(panel: Panel, data: Inbox, nav: Navigation) -> impl IntoView {
    let items = data
        .alerts
        .iter()
        .filter(|a| a.unread)
        .map(|a| a.item.clone())
        .collect::<Vec<_>>();
    let busy = move || panel.busy.get();
    view! {
        {data.alerts.is_empty().then(||view!{<p class="empty-state">"No notifications."</p>})}
        {(!items.is_empty()).then(||view!{
            <button class="link-button" disabled=busy on:click=move|_|panel.run(Action::Update(json!({"action":"read","items":items})))>"Mark visible as read"</button>
        })}
        <div class="inbox-list">
            {data.alerts.into_iter().map(|alert|{
                let title=alert.context(&data.courses);
                let link=alert.link();
                let action=alert.action();
                view!{
                    <article class="alert-row" class:unread=alert.unread>
                        <div><strong>{alert.label}</strong><small>{format!("{title} · {}",local_time(alert.occurred))}</small></div>
                        <div class="course-actions">
                            {link.map(|target|view!{
                                <button class="link-button" on:click=move|_|nav.open_check(target)>{action}</button>
                            })}
                            {alert.thread.zip(alert.course_id).map(|(thread,course)|view!{
                                <button class="link-button" disabled=busy on:click=move|_|panel.open(course,thread.clone(),None)>"Open thread"</button>
                            })}
                            {alert.unread.then(||view!{
                                <button class="link-button" disabled=busy on:click=move|_|panel.run(Action::Update(json!({"action":"read","items":[alert.item]})))>"Mark read"</button>
                            })}
                        </div>
                    </article>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
fn Settings(panel: Panel, data: Inbox, teacher: bool) -> impl IntoView {
    let messages = RwSignal::new(data.messages);
    let activity = RwSignal::new(data.activity);
    let pronunciation = RwSignal::new(data.pronunciation);
    let private_previews = RwSignal::new(data.private_previews);
    let busy = move || panel.busy.get();
    view! {
        <div class="account-form">
            <h3>"In-app notifications"</h3>
            <label class="toggle"><input type="checkbox" prop:checked=data.messages on:change=move|e|messages.set(event_target_checked(&e)) />"Messages and discussions"</label>
            <label class="toggle"><input type="checkbox" prop:checked=data.activity on:change=move|e|activity.set(event_target_checked(&e)) />"Assignments, grades and calendar reminders"</label>
            {teacher.then(||view!{
                <label class="toggle"><input type="checkbox" prop:checked=data.private_previews on:change=move|e|private_previews.set(event_target_checked(&e)) />"Private preview processing"</label>
                <label class="toggle"><input type="checkbox" prop:checked=data.pronunciation on:change=move|e|pronunciation.set(event_target_checked(&e)) />"Pronunciation assessments"</label>
            })}
            <small>"Turning off a category hides its alerts and unread count. You can still open conversations."</small>
            <button class="secondary-button" disabled=busy on:click=move|_|panel.run(Action::Update(json!({"action":"preferences","messages":messages.get_untracked(),"activity":activity.get_untracked(),"pronunciation":teacher.then(||pronunciation.get_untracked()),"private_previews":teacher.then(||private_previews.get_untracked())})))>"Save preferences"</button>
            <h3>"Blocked senders"</h3>
            {data.blocks.is_empty().then(||view!{<small>"No blocked senders."</small>})}
            {data.blocks.into_iter().map(|block|view!{
                <div class="alert-row">
                    <span>{format!("{} · {}",block.name,course_name(&data.courses,block.course_id))}</span>
                    <button class="link-button" disabled=busy on:click=move|_|panel.run(Action::Update(json!({"action":"unblock","course_id":block.course_id,"blocked_id":block.blocked_id})))>"Unblock"</button>
                </div>
            }).collect_view()}
        </div>
    }
}

#[component]
fn ConversationView(panel: Panel, conversation: Conversation) -> impl IntoView {
    let course = panel.course.get_untracked();
    let busy = move || panel.busy.get();
    let active = panel.data.with_untracked(|d| {
        d.courses
            .iter()
            .any(|item| item.id == course && item.active)
    });
    let topic = conversation
        .topics
        .iter()
        .find(|t| t.thread == conversation.thread);
    let blocked = topic.is_some_and(|t| t.blocked);
    let writable = topic.is_some_and(|t| t.can_post) && !blocked;
    let shared =
        conversation.thread == "announcements" || conversation.thread.starts_with("lesson-");
    let earliest = conversation.posts.first().map(|p| p.id);
    let thread = conversation.thread;
    let latest = thread.clone();
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        let body = panel.draft.get_untracked();
        if body.trim().is_empty() {
            panel.error.set("Enter a message.");
            return;
        }
        let Some(key) = panel
            .key
            .get_untracked()
            .or_else(|| window().crypto().ok().map(|c| c.random_uuid()))
        else {
            panel.error.set("Use a secure connection to send messages.");
            return;
        };
        panel.key.set(Some(key.clone()));
        panel.run(Action::Send(body, key));
    };
    view! {
        <div class="thread-options account-form">
            <label>"Course"<select disabled=busy on:change=move|e|{
                if let Ok(id)=event_target_value(&e).parse(){panel.open(id,"announcements".into(),None)}
            }>
                {panel.data.with_untracked(|data|data.courses.iter().map(|c|view!{
                    <option value=c.id prop:selected=c.id==course>{c.title.clone()}</option>
                }).collect_view())}
            </select></label>
            <label>"Conversation"<select disabled=busy on:change=move|e|panel.open(course,event_target_value(&e),None)>
                {conversation.topics.into_iter().map(|t|view!{
                    <option prop:selected=t.thread==thread value=t.thread>{t.label}</option>
                }).collect_view()}
            </select></label>
        </div>
        <p class="thread-audience">{if !active{"Completed course · Read only"}else if blocked{"Private messages are blocked in this course."}else if shared{"Visible to the whole class"}else{"Private to the student and course teacher"}}</p>
        {writable.then(||view!{
            <form class="account-form" on:submit=submit>
                <label>"Message"<textarea rows="3" required maxlength="4000" disabled=busy
                    prop:value=panel.draft.get_untracked() on:input=move|e|{
                        panel.draft.set(event_target_value(&e));panel.key.set(None);panel.notice.set("");panel.error.set("");
                    } /></label>
                <button class="primary-button" disabled=busy>{if thread=="announcements"{"Post announcement"}else{"Send message"}}</button>
            </form>
        })}
        {conversation.posts.is_empty().then(||view!{<p class="empty-state">"No messages here yet."</p>})}
        <div class="inbox-list">
            {conversation.posts.into_iter().rev().map(|post|view!{<PostCard panel=panel post=post />}).collect_view()}
        </div>
        <div class="course-actions">
            {conversation.older.then(||view!{
                <button class="link-button" disabled=busy on:click=move|_|panel.open(course,thread.clone(),earliest)>"Older messages"</button>
            })}
            <button class="link-button" disabled=busy on:click=move|_|panel.open(course,latest.clone(),None)>"Latest messages"</button>
        </div>
    }
}

#[component]
fn PostCard(panel: Panel, post: Message) -> impl IntoView {
    let reporting = RwSignal::new(false);
    let reason = RwSignal::new(String::new());
    let busy = move || panel.busy.get();
    let id = post.id;
    let report = move |e: SubmitEvent| {
        e.prevent_default();
        if reason.with_untracked(|s| s.trim().is_empty()) {
            panel.error.set("Explain the reason for reporting.");
            return;
        }
        panel.run(Action::Safety(
            id,
            json!({"action":"report","reason":reason.get_untracked()}),
        ));
    };
    view! {
        <article class="message-row" class:mine=post.mine>
            <div class="section-heading">
                <strong>{if post.mine{"You".into()}else{post.author}}</strong>
                <small>{local_time(post.sent_at)}</small>
            </div>
            <p class="message-body">{post.body}</p>
            {(!post.mine).then(||view!{
                <div class="course-actions">
                    {if post.reported{view!{<small>"Reported"</small>}.into_any()}else{view!{
                        <button class="link-button" disabled=busy on:click=move|_|reporting.update(|v|*v = !*v)>
                            {move||if reporting.get(){"Cancel report"}else{"Report"}}
                        </button>
                    }.into_any()}}
                    <button class="link-button" disabled=busy on:click=move|_|{
                        if window().confirm_with_message("Block this sender in this course? This hides each other’s posts, including announcements, and stops private messages. You can unblock in Settings.").unwrap_or(false){
                            panel.run(Action::Safety(id,json!({"action":"block"})));
                        }
                    }>"Block sender"</button>
                </div>
                <Show when=move||reporting.get()>
                    <form class="account-form" on:submit=report>
                        <small>"Administrators will see this message, your email, the sender’s email and your reason."</small>
                        <label>"Reason for reporting"<textarea required rows="2" maxlength="1000" prop:value=reason.get_untracked() on:input=move|e|reason.set(event_target_value(&e)) /></label>
                        <button class="secondary-button" disabled=busy>"Send report"</button>
                    </form>
                </Show>
            })}
        </article>
    }
}

#[derive(Clone, Deserialize)]
struct Report {
    id: i64,
    course: String,
    author: String,
    reporter: String,
    reason: String,
    body: String,
    reported_at: i64,
}

#[component]
pub(super) fn Moderation(api: Api) -> impl IntoView {
    let api = api.with_conflict("This report has already been resolved. Refresh the queue.");
    let data = RwSignal::new(None::<Vec<Report>>);
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let load = Callback::new(move |decision: Option<(i64, bool)>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set("");
        spawn_local(async move {
            let url = format!("{API_BASE_URL}{REPORTS}");
            if let Some((id, hide)) = decision {
                let saved = api
                    .send::<bool>(
                        Request::patch(&format!("{url}/{id}")),
                        Some(json!({"hide":hide})),
                    )
                    .await;
                if busy.is_disposed() {
                    return;
                }
                if let Err(e) = saved {
                    error.set(e);
                    busy.set(false);
                    return;
                }
            }
            let result = api.send::<Vec<Report>>(Request::get(&url), None).await;
            if busy.is_disposed() {
                return;
            }
            match result {
                Ok(items) => data.set(Some(items)),
                Err(e) => error.set(e),
            }
            busy.set(false);
        });
    });
    view! {
        <section class="card inbox">
            <div class="section-heading">
                <h2>"Reported messages"</h2>
                <button class="secondary-button" disabled=move||busy.get() on:click=move|_|load.run(None)>"Review reports"</button>
            </div>
            <Show when=move||!error.get().is_empty()><p class="error-message" role="alert">{move||error.get()}</p></Show>
            {move||data.get().map(|items|view!{
                {items.is_empty().then(||view!{<p>"No open reports."</p>})}
                {items.into_iter().map(|report|view!{
                    <article class="message-row">
                        <strong>{report.course}</strong>
                        <small>{format!("Reported by {} · {}",report.reporter,local_time(report.reported_at))}</small>
                        <p class="message-body">{report.reason}</p>
                        <strong>{format!("Message from {}",report.author)}</strong>
                        <p class="message-body">{report.body}</p>
                        <div class="course-actions">
                            <button class="confirm-button" disabled=move||busy.get() on:click=move|_|{
                                if window().confirm_with_message("Hide this message from the conversation and resolve all reports about it?").unwrap_or(false){
                                    load.run(Some((report.id,true)))
                                }
                            }>"Hide message"</button>
                            <button class="link-button" disabled=move||busy.get() on:click=move|_|load.run(Some((report.id,false)))>"Dismiss report"</button>
                        </div>
                    </article>
                }).collect_view()}
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaking_notifications_distinguish_preview_and_mixed_groups() {
        assert_eq!(group_title(2, 0, 2), "2 private previews ready");
        assert_eq!(group_title(2, 2, 2), "2 private previews failed");
        assert_eq!(group_title(3, 1, 1), "3 speaking tasks · 2 ready, 1 failed");
    }

    #[test]
    fn pronunciation_group_summarizes_success_failure_and_mixed_outcomes() {
        assert_eq!(group_title(2, 0, 0), "2 pronunciation assessments ready");
        assert_eq!(group_title(2, 2, 0), "2 pronunciation checks failed");
        assert_eq!(
            group_title(3, 1, 0),
            "Pronunciation assessments · 2 ready, 1 failed"
        );
    }

    #[test]
    fn background_and_abandoned_tabs_stop_refreshing_until_active() {
        let now = 600_000.0;
        assert!(refresh_due(now, now, 0.0, false, true));
        assert!(!refresh_due(now, now, 0.0, true, true));
        assert!(!refresh_due(now, now - IDLE_MS, 0.0, false, true));
        assert!(!refresh_due(now, now, 0.0, false, false));
        assert!(!refresh_due(now, now, now - REFRESH_MS + 1.0, false, true));
        assert!(refresh_due(now, now, now - REFRESH_MS, false, true));
    }
}
