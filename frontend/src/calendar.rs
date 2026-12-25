use super::*;
use accounts::Api;
use gloo_net::http::RequestBuilder;
use js_sys::{Array, Date, Intl::DateTimeFormat, Object, Reflect};
use serde_json::{Value, json};

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Deserialize)]
struct CourseOption {
    id: i64,
    title: String,
    teacher: String,
}

#[derive(Clone, Deserialize)]
struct Calendar {
    courses: Vec<CourseOption>,
    events: Vec<Event>,
}

#[derive(Clone, Deserialize)]
struct Event {
    id: i64,
    course: String,
    title: String,
    kind: String,
    starts_at: i64,
    ends_at: Option<i64>,
    recipient: Option<String>,
    location: String,
    notes: String,
    meet_url: Option<String>,
    reminder_minutes: Option<i32>,
    status: String,
    version: i64,
    editable: bool,
    attendance_available: bool,
    occurrence: i32,
    occurrences: i32,
}

fn now() -> i64 {
    (Date::now() / 1000.0) as i64
}
fn date(time: i64) -> Date {
    Date::new(&((time as f64) * 1000.0).into())
}
fn zone() -> Option<String> {
    let options = DateTimeFormat::new(&Array::new(), &Object::new()).resolved_options();
    Reflect::get(&options, &"timeZone".into()).ok()?.as_string()
}
// Calendar boundaries are local midnights, including 23- and 25-hour days.
fn day(time: i64, offset: i32) -> i64 {
    let d = date(time);
    (Date::new_with_year_month_day(
        d.get_full_year(),
        d.get_month() as i32,
        d.get_date() as i32 + offset,
    )
    .get_time()
        / 1000.0) as i64
}
fn monday(time: i64) -> i64 {
    day(time, -(((date(time).get_day() + 6) % 7) as i32))
}
fn short(time: i64) -> String {
    let d = date(time);
    format!("{} {}", d.get_date(), MONTHS[d.get_month() as usize])
}
fn clock(time: i64) -> String {
    let d = date(time);
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}
pub(super) fn iso(time: i64) -> String {
    let d = date(time);
    format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    )
}
fn local_input(time: i64) -> String {
    format!("{}T{}", iso(time), clock(time))
}
fn parse_time(value: &str) -> Option<i64> {
    let ms = Date::parse(value);
    let time = (ms / 1000.0) as i64;
    (ms.is_finite() && local_input(time) == value).then_some(time)
}

#[derive(Clone, Copy)]
struct Planner {
    api: Api,
    week: RwSignal<i64>,
    selected: RwSignal<Option<i64>>,
    data: RwSignal<Option<Calendar>>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
    notice: RwSignal<&'static str>,
    adding: RwSignal<bool>,
    current: RwSignal<i64>,
    stale: RwSignal<bool>,
}

impl Planner {
    fn load(self, week: i64) {
        if self.busy.get_untracked() {
            return;
        }
        self.stale.set(false);
        self.week.set(week);
        self.selected.set(None);
        self.busy.set(true);
        self.data.set(None);
        self.error.set("");
        let request = Request::get(&format!("{API_BASE_URL}/api/calendar"))
            .query([("from", week.to_string()), ("to", day(week, 7).to_string())]);
        spawn_local(async move {
            let result = self.api.send(request, None).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(data) => self.data.set(Some(data)),
                Err(reason) => self.error.set(reason),
            }
        });
    }
    fn save(self, request: RequestBuilder, data: Value, target: i64, message: &'static str) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.error.set("");
        self.notice.set("");
        spawn_local(async move {
            let result = self.api.send::<i64>(request, Some(data)).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(_) => {
                    self.adding.set(false);
                    self.notice.set(message);
                    self.load(monday(target));
                }
                Err(reason) => self.error.set(reason),
            }
        });
    }
}

#[component]
pub(super) fn CalendarPanel(api: Api, manager: bool) -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <section class="card calendar">
            <div class="section-heading">
                <div><p class="eyebrow">"Schedule"</p><h2>"Weekly calendar"</h2></div>
                <button class="secondary-button" aria-expanded=move||open.get().to_string()
                    on:click=move |_|open.update(|v| *v = !*v)>
                    {move||if open.get(){"Close calendar"}else{"Open calendar"}}
                </button>
            </div>
            <Show when=move||open.get()><Week api=api manager=manager /></Show>
        </section>
    }
}

// The calendar suppresses reminders for student assignments already turned in.
fn upcoming(event: &Event, current: i64, manager: bool) -> bool {
    matches!(event.status.as_str(), "scheduled" | "rescheduled" | "due")
        && event.ends_at.unwrap_or(event.starts_at) >= current
        && (manager || event.kind != "assignment" || event.reminder_minutes.is_some())
}

#[component]
pub(super) fn Upcoming(api: Api, nav: Navigation, manager: bool) -> impl IntoView {
    let result = RwSignal::new(None);
    let current = now();
    let request = Request::get(&format!("{API_BASE_URL}/api/calendar")).query([
        (
            "from",
            if manager { day(current, 0) } else { current }.to_string(),
        ),
        ("to", day(current, if manager { 1 } else { 7 }).to_string()),
    ]);
    spawn_local(async move {
        let data = api.send::<Calendar>(request, None).await;
        result.try_set(Some(data));
    });
    view! {
        <section class="card upcoming">
            <div class="campus" aria-hidden="true"></div>
            <div class="side-body">
                <div class="side-heading">
                    <h2>{if manager{"Today’s schedule"}else{"Upcoming lessons"}}</h2>
                    <button class="link-button" on:click=move |_|nav.go(Page::Calendar)>"Calendar"<workspace::Icon name="Next" /></button>
                </div>
                {move || match result.get() {
                    None=>view!{<p role="status">"Loading schedule…"</p>}.into_any(),
                    Some(Err(message))=>view!{<p role="alert">{message}</p>}.into_any(),
                    Some(Ok(data))=>{
                        let items = data.events.into_iter().filter(|e|{
                            if manager { e.status!="cancelled" } else {e.kind!="assignment" && upcoming(e,current,false)}
                        }).collect::<Vec<_>>();
                        if items.is_empty() {
                            view!{<p>{if manager{"Nothing scheduled today."}else{"No classes scheduled in the next seven days."}}</p>}.into_any()
                        } else {
                            items.into_iter().map(|item|{
                                let start=item.starts_at;
                                let d=date(start);
                                view!{
                                    <button class="next-event" on:click=move |_|{
                                        nav.calendar_day.set(Some(day(start,0)));
                                        nav.go(Page::Calendar);
                                    }>
                                        <span class="date-block">{MONTHS[d.get_month() as usize]}<b>{d.get_date()}</b></span>
                                        <span><small>{format!("{} · {}{}",kind_name(&item.kind),clock(start),if item.status=="completed"{" · Completed"}else{""})}</small>
                                            <strong>{item.title}</strong><small>{item.course}</small>
                                        </span>
                                    </button>
                                }
                            }).collect_view().into_any()
                        }
                    }
                }}
            </div>
        </section>
    }
}

#[component]
pub(super) fn Week(
    api: Api,
    manager: bool,
    #[prop(optional)] target: RwSignal<Option<i64>>,
) -> impl IntoView {
    let week = RwSignal::new(monday(now()));
    let selected = RwSignal::new(None);
    let api = api
        .with_conflict(
            "The event has changed or was already saved. Refresh the calendar before trying again.",
        )
        .with_validation(
            "Check the student and local time. A weekly time may fall in a daylight-saving gap.",
        );
    let nav = use_context::<Navigation>();
    let planner = Planner {
        api,
        week,
        selected,
        data: RwSignal::new(None),
        busy: RwSignal::new(false),
        error: RwSignal::new(""),
        notice: RwSignal::new(""),
        adding: RwSignal::new(false),
        current: RwSignal::new(now()),
        stale: nav.map(|nav| nav.calendar_stale).unwrap_or_default(),
    };
    if let Ok(timer) = set_interval_with_handle(
        move || {
            planner.current.try_set(now());
        },
        std::time::Duration::from_secs(30),
    ) {
        on_cleanup(move || timer.clear());
    }
    if target.get_untracked().is_none() {
        planner.load(week.get_untracked());
    }
    Effect::new(move |_| {
        if let Some(time) = target.get()
            && !planner.adding.get()
            && !planner.busy.get()
        {
            target.set(None);
            planner.notice.set("");
            planner.load(monday(time));
            selected.set(Some(time));
        }
    });
    // Reload a changed course list on return unless that could discard an event or attendance form.
    if let Some(nav) = nav {
        Effect::new(move |_| {
            if planner.stale.get()
                && nav.page.get() == Page::Calendar
                && !planner.busy.get()
                && !planner.adding.get()
                && planner.data.with(|data| {
                    data.as_ref().is_some_and(|calendar| {
                        calendar
                            .events
                            .iter()
                            .all(|event| !event.editable && !event.attendance_available)
                    })
                })
            {
                let day = selected.get_untracked();
                planner.load(week.get_untracked());
                selected.set(day);
            }
        });
    }
    let navigate = move |target| {
        planner.notice.set("");
        planner.load(monday(target));
    };
    let disabled = move || planner.busy.get() || planner.adding.get();
    view! {
        <div class="calendar-toolbar">
            <div class="week-controls">
                <button class="secondary-button" aria-label="Previous week" disabled=disabled
                    on:click=move |_|navigate(day(week.get_untracked(),-7))>"‹"</button>
                <strong>{move||{
                    let end=day(week.get(),6);
                    format!("{} – {} {}",short(week.get()),short(end),date(end).get_full_year())
                }}</strong>
                <button class="secondary-button" aria-label="Next week" disabled=disabled
                    on:click=move |_|navigate(day(week.get_untracked(),7))>"›"</button>
            </div>
            <div class="week-controls">
                <button class="link-button" disabled=disabled on:click=move |_|navigate(now())>"Today"</button>
                <input type="date" aria-label="Go to date" min="1970-01-05" max="9999-12-20" disabled=disabled
                    prop:value=move||iso(selected.get().unwrap_or(week.get()))
                    on:change=move |e|if let Some(time)=parse_time(&format!("{}T12:00",event_target_value(&e))){
                        navigate(time);selected.set(Some(day(time,0)));
                    } />
                <button class="link-button" disabled=disabled on:click=move |_|navigate(week.get_untracked())>"Refresh calendar"</button>
                {manager.then(||view!{
                    <button class="primary-button" disabled=move||disabled()||planner.data.with(|d|d.as_ref().is_none_or(|c|c.courses.is_empty()))
                        on:click=move |_|{planner.adding.set(true);planner.error.set("");planner.notice.set("");}>"New event"</button>
                })}
            </div>
        </div>
        <p class="calendar-zone">{format!("Local time · {}",zone().unwrap_or_default())}</p>
        {manager.then(||view!{
            <Show when=move||planner.stale.get() && !planner.busy.get()>
                <p role="status">"Your courses changed. Save any unfinished work, then choose Refresh calendar."</p>
            </Show>
            <Show when=move||!planner.stale.get() && planner.data.with(|d|d.as_ref().is_some_and(|c|c.courses.is_empty()))>
                <p>"Activate a course to schedule events."</p>
            </Show>
        })}
        <Show when=move||planner.adding.get()><Editor planner=planner /></Show>
        <Show when=move||planner.busy.get()><p role="status">"Updating calendar…"</p></Show>
        <Show when=move||!planner.error.get().is_empty()><p role="alert" class="error-message">{move||planner.error.get()}</p></Show>
        <Show when=move||!planner.notice.get().is_empty()><p role="status" class="success-message">{move||planner.notice.get()}</p></Show>
        {move||planner.data.get().map(|data|view!{<Agenda planner=planner events=data.events />})}
    }
}

#[component]
fn Agenda(planner: Planner, events: Vec<Event>) -> impl IntoView {
    let first = planner.week.get_untracked();
    let selected = planner.selected;
    let event_days = std::array::from_fn::<_, 7, _>(|n| {
        let from = day(first, n as i32);
        let to = day(first, n as i32 + 1);
        let items = events
            .iter()
            .filter(|e| e.starts_at < to && e.ends_at.map_or(e.starts_at >= from, |end| end > from))
            .cloned()
            .collect::<Vec<_>>();
        (from, items)
    });
    let empty = events.is_empty();
    view! {
        <div class="calendar-strip">
            {event_days.iter().enumerate().map(|(i,(from,items))|{
                let time=*from;
                let count=items.len();
                view!{
                    <button class:current=move||day(planner.current.get(),0)==time
                        aria-pressed=move||(selected.get()==Some(time)).to_string()
                        aria-label=format!("{} {}, {count} events",DAYS[i],short(time))
                        on:click=move |_|selected.update(|value|*value=if *value==Some(time){None}else{Some(time)})>
                        <span>{DAYS[i]}</span><strong>{date(time).get_date()}</strong>
                        <small>{if count==0{"–".to_owned()}else{count.to_string()}}</small>
                    </button>
                }
            }).collect_view()}
        </div>
        <Show when=move||selected.get().is_some()>
            <button class="link-button" on:click=move |_|selected.set(None)>"Show full week"</button>
        </Show>
        {event_days.into_iter().enumerate().map(|(i,(time,items))|{
            let has_items=!items.is_empty();
            view!{
                <div class="calendar-day" hidden=move||selected.get().map_or(!has_items,|value|value!=time)>
                    <h3>{format!("{} · {}",DAYS[i],short(time))}</h3>
                    {(!has_items).then(||view!{<p class="empty-state">"No events on this day."</p>})}
                    {items.into_iter().map(|event|view!{<EventRow planner=planner event=event />}).collect_view()}
                </div>
            }
        }).collect_view()}
        <Show when=move||empty && selected.get().is_none()>
            <p class="empty-state">"No events this week."</p>
        </Show>
    }
}

fn kind_name(kind: &str) -> &'static str {
    match kind {
        "lesson" => "Lesson",
        "exam" => "Exam",
        "mock_exam" => "Mock exam",
        "homework" | "assignment" => "Homework due",
        "availability" => "Availability",
        "break" => "Holiday or break",
        _ => "Activity",
    }
}

#[component]
fn EventRow(planner: Planner, event: Event) -> impl IntoView {
    let start = event.starts_at;
    let end = event.ends_at;
    let when = match end {
        Some(stop) if day(start, 0) != day(stop, 0) => format!(
            "{} {} – {} {}",
            short(start),
            clock(start),
            short(stop),
            clock(stop)
        ),
        Some(stop) => format!("{} – {}", clock(start), clock(stop)),
        None => clock(start),
    };
    let ongoing = matches!(event.status.as_str(), "scheduled" | "rescheduled" | "due");
    let label = kind_name(&event.kind);
    let reminder = move || {
        let left = start - planner.current.get();
        ongoing
            && event
                .reminder_minutes
                .is_some_and(|minutes| left >= 0 && left <= i64::from(minutes) * 60)
    };
    let info = if event.occurrences > 1 {
        format!(
            "{} · Week {} of {}",
            event.course, event.occurrence, event.occurrences
        )
    } else {
        event.course
    };
    let attendance_open = RwSignal::new(false);
    let editable = event.editable;
    let id = event.id;
    let version = event.version;
    view! {
        <article class="calendar-event" data-kind=event.kind.clone() data-state=event.status.clone()>
            <div class="event-time"><strong>{when}</strong><span>{label}</span></div>
            <div class="event-text">
                <h4>{event.title}</h4>
                <p>{info}</p>
                {event.recipient.map(|name|view!{<p>{name}</p>})}
                {(!event.location.is_empty()).then(||view!{<p><strong>"Location · "</strong>{event.location}</p>})}
                {(!event.notes.is_empty()).then(||view!{<p class="event-notes">{event.notes}</p>})}
                {event.meet_url.map(|url|view!{<a class="meeting" href=url target="_blank" rel="noopener noreferrer">"Join Google Meet ↗"</a>})}
                {event.reminder_minutes.filter(|_|ongoing).map(|minutes|view!{
                    <small>{format!("Reminder · {minutes} min before")}</small>
                })}
                <Show when=reminder><strong class="due-soon">{if end.is_some(){"Starting soon"}else{"Due soon"}}</strong></Show>
            </div>
            <div class="event-controls">
                <span class="course-status">{event.status.clone()}</span>
                {editable.then(||view!{<Controls planner=planner id=id version=version start=start end=end.unwrap_or(start) />})}
                {event.attendance_available.then(||view!{
                    <button class="link-button" aria-expanded=move||attendance_open.get().to_string()
                        on:click=move|_|attendance_open.update(|v| *v = !*v)>
                        {move||if attendance_open.get(){"Close attendance"}else{"Attendance"}}
                    </button>
                })}
            </div>
            <Show when=move||attendance_open.get()>
                <attendance::Attendance api=planner.api id=id />
            </Show>
        </article>
    }
}

#[component]
fn Controls(planner: Planner, id: i64, version: i64, start: i64, end: i64) -> impl IntoView {
    let mode = RwSignal::new("");
    let time = RwSignal::new(local_input(start));
    let minutes = RwSignal::new(((end - start) / 60).to_string());
    let disabled = move || planner.busy.get() || planner.adding.get();
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let action = mode.get_untracked();
        let mut data = json!({"action":action,"version":version});
        let (target, message) = match action {
            "complete" => (start, "Event completed."),
            "cancel" => (start, "Event cancelled."),
            "reschedule" => {
                let Some(when) = parse_time(&time.get_untracked()) else {
                    planner.error.set("Choose an existing local date and time.");
                    return;
                };
                data["starts_at"] = json!(when);
                data["duration_minutes"] =
                    json!(minutes.get_untracked().parse::<i32>().unwrap_or(0));
                (when, "Event rescheduled.")
            }
            _ => return,
        };
        planner.save(
            Request::patch(&format!("{API_BASE_URL}/api/calendar/{id}")),
            data,
            target,
            message,
        );
    };
    view! {
        <Show when=move||mode.get().is_empty()>
            <button class="link-button" disabled=disabled on:click=move |_|mode.set("reschedule")>"Reschedule"</button>
            <button class="link-button" disabled=disabled on:click=move |_|mode.set("complete")>"Complete"</button>
            <button class="link-button cancel-event" disabled=disabled on:click=move |_|mode.set("cancel")>"Cancel event"</button>
        </Show>
        <Show when=move||!mode.get().is_empty()>
            <form on:submit=save>
                <fieldset class="account-form" disabled=disabled>
                    <Show when=move||mode.get()=="reschedule">
                        <label>"New local start"<input required type="datetime-local" prop:value=move||time.get() on:input=move|e|time.set(event_target_value(&e))/></label>
                        <label>"Minutes"<input required type="number" min="1" max="1440" prop:value=move||minutes.get() on:input=move|e|minutes.set(event_target_value(&e))/></label>
                    </Show>
                    <small>"Only this occurrence will change."</small>
                    <button class="primary-button">{move||match mode.get(){"cancel"=>"Confirm cancellation","complete"=>"Confirm completion",_=>"Save new time"}}</button>
                    <button type="button" class="link-button" on:click=move |_|mode.set("")>"Back"</button>
                </fieldset>
            </form>
        </Show>
    }
}

#[derive(Deserialize)]
struct Member {
    student_id: i64,
    display_name: String,
    email: String,
    eligible: bool,
    status: String,
}
#[derive(Deserialize)]
struct Roster {
    students: Vec<Member>,
}

#[component]
fn Editor(planner: Planner) -> impl IntoView {
    let courses = planner
        .data
        .with_untracked(|d| d.as_ref().map(|c| c.courses.clone()).unwrap_or_default());
    let course = RwSignal::new(None::<i64>);
    let audience = RwSignal::new(String::new());
    let members = RwSignal::new(None::<Vec<Member>>);
    let request_number = RwSignal::new(0u64);
    let kind = RwSignal::new("lesson".to_owned());
    let title = RwSignal::new(String::new());
    let selected = planner.selected.get_untracked().unwrap_or_else(|| {
        if planner.week.get_untracked() == monday(now()) {
            day(now(), 0)
        } else {
            planner.week.get_untracked()
        }
    });
    let start = RwSignal::new(format!("{}T09:00", iso(selected)));
    let duration = RwSignal::new("60".to_owned());
    let occurrences = RwSignal::new("1".to_owned());
    let location = RwSignal::new(String::new());
    let notes = RwSignal::new(String::new());
    let meet = RwSignal::new(String::new());
    let reminder = RwSignal::new("30".to_owned());
    let lesson = move || kind.get() == "lesson";
    let private_lesson = move || lesson() && audience.with(|s| s.parse::<i64>().is_ok());
    let key = window().crypto().ok().map(|c| c.random_uuid());
    let load = move |value: String| {
        request_number.update(|n| *n += 1);
        let current = request_number.get_untracked();
        let id = value.parse::<i64>().ok();
        course.set(id);
        audience.set(String::new());
        meet.set(String::new());
        members.set(None);
        planner.error.set("");
        let Some(id) = id else {
            return;
        };
        spawn_local(async move {
            let result = planner
                .api
                .send::<Roster>(
                    Request::get(&format!("{API_BASE_URL}/api/courses/{id}/enrollments")),
                    None,
                )
                .await;
            if request_number.try_get_untracked() != Some(current) {
                return;
            }
            match result {
                Ok(roster) => members.set(Some(roster.students)),
                Err(reason) => planner.error.set(reason),
            }
        });
    };
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        let (Some(key), Some(time_zone)) = (key.as_deref(), zone()) else {
            planner
                .error
                .set("Use a secure browser connection with a local time zone.");
            return;
        };
        let Some(when) = parse_time(&start.get_untracked()) else {
            planner.error.set("Choose an existing local date and time.");
            return;
        };
        let Some(course_id) = course.get_untracked() else {
            planner.error.set("Select a course.");
            return;
        };
        let student_id = match audience.get_untracked().as_str() {
            "class" => None,
            value => match value.parse::<i64>() {
                Ok(id) => Some(id),
                Err(_) => {
                    planner.error.set("Select a student or the whole class.");
                    return;
                }
            },
        };
        let link = meet.get_untracked().trim().to_owned();
        let data = json!({
            "title":title.get_untracked(),"course_id":course_id,"student_id":student_id,"kind":kind.get_untracked(),
            "starts_at":when,"time_zone":time_zone,"duration_minutes":duration.get_untracked().parse::<i32>().unwrap_or(0),
            "occurrences":if lesson(){occurrences.get_untracked().parse::<i32>().unwrap_or(0)}else{1},
            "location":location.get_untracked(),"notes":notes.get_untracked(),
            "meet_url":(private_lesson()&&!link.is_empty()).then_some(link),
            "reminder_minutes":reminder.get_untracked().parse::<i32>().ok()
        });
        let request =
            Request::post(&format!("{API_BASE_URL}/api/calendar")).header("Idempotency-Key", key);
        planner.save(request, data, when, "Event scheduled.");
    };
    view! {
        <form class="calendar-editor" on:submit=submit>
            <fieldset class="account-form" disabled=move||planner.busy.get()>
                <h3>"Schedule an event"</h3>
                <div class="calendar-fields">
                    <label>"Course"
                        <select required on:change=move|e|load(event_target_value(&e))>
                            <option value="">"Select a course"</option>
                            {courses.into_iter().map(|c|view!{<option value=c.id.to_string()>{format!("{} · {}",c.title,c.teacher)}</option>}).collect_view()}
                        </select>
                    </label>
                    <label>"Participants"
                        <select required disabled=move||members.with(Option::is_none) prop:value=move||audience.get()
                            on:change=move|e|{audience.set(event_target_value(&e));meet.set(String::new());}>
                            <option value="">"Choose participants"</option>
                            <option value="class">"Whole class"</option>
                            {move||members.with(|rows|rows.as_ref().map(|list|list.iter().filter(|m|m.eligible && m.status=="active").map(|m|view!{
                                <option value=m.student_id.to_string()>{format!("{} · {}",m.display_name,m.email)}</option>
                            }).collect_view()))}
                        </select>
                    </label>
                    <label>"Event type"
                        <select on:change=move|e|{kind.set(event_target_value(&e));meet.set(String::new());}>
                            {["lesson","exam","mock_exam","homework","activity","availability","break"].into_iter().map(|k|view!{
                                <option value=k>{kind_name(k)}</option>
                            }).collect_view()}
                        </select>
                    </label>
                    <label>"Event title"<input required maxlength="200" on:input=move|e|title.set(event_target_value(&e))/></label>
                    <label>"Local start"<input required type="datetime-local" prop:value=move||start.get() on:input=move|e|start.set(event_target_value(&e))/></label>
                    <label>"Duration in minutes"<input required type="number" min="1" max="1440" value="60" on:input=move|e|duration.set(event_target_value(&e))/></label>
                    <Show when=lesson>
                        <label>"Weekly lessons (1 for a single lesson)"<input required type="number" min="1" max="104" prop:value=move||occurrences.get() on:input=move|e|occurrences.set(event_target_value(&e))/></label>
                    </Show>
                    <label>"Calendar reminder"
                        <select on:change=move|e|reminder.set(event_target_value(&e))>
                            <option value="30">"30 minutes before"</option>
                            <option value="15">"15 minutes before"</option>
                            <option value="60">"1 hour before"</option>
                            <option value="1440">"1 day before"</option>
                            <option value="">"None"</option>
                        </select>
                    </label>
                    <label>"Location (optional)"<input maxlength="300" on:input=move|e|location.set(event_target_value(&e))/></label>
                    <Show when=private_lesson>
                        <label>"Google Meet link (optional)"<input type="url" placeholder="https://meet.google.com/abc-defg-hij"
                            pattern="https://meet[.]google[.]com/[a-z]{3}-[a-z]{4}-[a-z]{3}" prop:value=move||meet.get() on:input=move|e|meet.set(event_target_value(&e))/></label>
                    </Show>
                </div>
                <label>"Notes for participants"<textarea maxlength="4000" rows="2" on:input=move|e|notes.set(event_target_value(&e)) /></label>
                <div class="week-controls">
                    <button type="submit" class="primary-button" disabled=move||members.with(Option::is_none)>"Schedule event"</button>
                    <button type="button" class="link-button" on:click=move |_|{planner.adding.set(false);planner.error.set("");}>"Discard"</button>
                </div>
            </fieldset>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_omits_finished_and_cancelled_events_and_submitted_student_work() {
        let mut event: Event = serde_json::from_value(json!({
            "id": 1, "course":"Speaking", "title":"Practice", "kind":"lesson",
            "starts_at":100, "ends_at":200, "location":"", "notes":"",
            "status":"scheduled", "version":0, "editable":false,
            "attendance_available":false, "occurrence":1, "occurrences":1
        }))
        .unwrap();
        assert!(upcoming(&event, 150, false));
        assert!(!upcoming(&event, 201, true));
        event.status = "cancelled".into();
        assert!(!upcoming(&event, 90, false));
        event.kind = "assignment".into();
        event.status = "due".into();
        event.ends_at = None;
        assert!(!upcoming(&event, 90, false));
        assert!(upcoming(&event, 90, true));
        event.reminder_minutes = Some(1440);
        assert!(upcoming(&event, 90, false));
    }
}
