use super::*;
use accounts::Api;
use serde_json::json;

#[derive(Clone, Deserialize)]
struct CourseOption {
    id: i64,
    title: String,
    teacher_email: String,
    status: String,
}

#[component]
pub(super) fn AdminEnrollments(api: Api) -> impl IntoView {
    let open = RwSignal::new(false);
    view! {
        <section class="card admin-enrollment">
            <div class="section-heading">
                <h2>"Student enrollment"</h2>
                <button class="secondary-button" aria-expanded=move || open.get().to_string()
                    on:click=move |_| open.update(|v| *v = !*v)>
                    {move || if open.get() { "Close" } else { "Manage courses" }}
                </button>
            </div>
            <Show when=move || open.get()>
                <CoursePicker api=api />
            </Show>
        </section>
    }
}

#[component]
fn CoursePicker(api: Api) -> impl IntoView {
    let courses = RwSignal::new(Vec::<CourseOption>::new());
    let selected = RwSignal::new(None::<i64>);
    let loading = RwSignal::new(true);
    let error = RwSignal::new("");
    spawn_local(async move {
        let request = Request::get(&format!("{API_BASE_URL}/api/admin/courses"));
        let result = api.send(request, None).await;
        if loading.is_disposed() {
            return;
        }
        match result {
            Ok(items) => courses.set(items),
            Err(message) => error.set(message),
        }
        loading.set(false);
    });

    view! {
        <Show when=move || loading.get()><p role="status">"Loading courses…"</p></Show>
        <Show when=move || !error.get().is_empty()><p class="error-message" role="alert">{move || error.get()}</p></Show>
        <Show when=move || !loading.get() && error.get().is_empty()>
            <Show when=move || !courses.with(Vec::is_empty) fallback=|| view! {
                <p class="empty-state">"No courses available. A teacher can create a course in their workspace."</p>
            }>
                <div class="account-form">
                    <label>"Course and teacher"
                        <select on:change=move |e| selected.set(event_target_value(&e).parse().ok())>
                            <option value="">"Choose a course"</option>
                            {move || courses.get().into_iter().map(|c| view! {
                                <option value=c.id.to_string()>{format!("{} · {} ({})",c.title,c.teacher_email,c.status)}</option>
                            }).collect_view()}
                        </select>
                    </label>
                </div>
                {move || selected.get().map(|id| view! { <Roster api=api course=id /> })}
            </Show>
        </Show>
    }
}

#[derive(Clone, Deserialize)]
struct Member {
    student_id: i64,
    status: String,
    display_name: String,
    email: String,
    eligible: bool,
    #[serde(default)]
    extra_minutes: i32,
    version: i64,
}

#[derive(Deserialize)]
struct RosterData {
    status: String,
    students: Vec<Member>,
}

enum Action {
    Load,
    Enroll(String),
    Remove(i64, i64),
    Timing(i64, i64, i32),
}

#[component]
pub(super) fn Roster(api: Api, course: i64) -> impl IntoView {
    let api = api.with_conflict("The enrollment or course status changed, or this student is already enrolled. Refresh the roster.")
        .with_validation("Enter the email address of an active student account.");
    let students = RwSignal::new(Vec::<Member>::new());
    let status = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let confirming = RwSignal::new(None::<i64>);
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let notice = RwSignal::new("");
    let update = Callback::new(move |action: Action| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set("");
        notice.set("");
        confirming.set(None);
        let url = format!("{API_BASE_URL}/api/courses/{course}/enrollments");
        let (request, data, message) = match &action {
            Action::Load => (Request::get(&url), None, ""),
            Action::Enroll(address) => (
                Request::post(&url),
                Some(json!({"email":address})),
                "Student enrolled.",
            ),
            Action::Timing(id, version, minutes) => (
                Request::patch(&format!("{url}/{id}")),
                Some(json!({"version":version,"extra_minutes":minutes})),
                "Extra time saved for future attempts.",
            ),
            Action::Remove(id, version) => (
                Request::delete(&format!("{url}/{id}?version={version}")),
                None,
                "Student removed.",
            ),
        };
        spawn_local(async move {
            let result = api.send::<RosterData>(request, data).await;
            if busy.is_disposed() {
                return;
            }
            match result {
                Ok(roster) => {
                    status.set(roster.status);
                    students.set(roster.students);
                    if matches!(action, Action::Enroll(_)) {
                        email.set(String::new());
                    }
                    notice.set(message);
                }
                Err(message) => {
                    if matches!(action, Action::Load) {
                        status.set(String::new());
                        students.set(vec![]);
                    }
                    error.set(message);
                }
            }
            busy.set(false);
        });
    });
    update.run(Action::Load);
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        update.run(Action::Enroll(email.get_untracked().trim().to_owned()));
    };
    view! {
        <section class="roster">
            <div class="section-heading">
                <h3>"Enrolled students" {move || (!status.get().is_empty()).then(|| format!(" ({})",students.with(Vec::len)))}</h3>
                <button class="link-button" disabled=move || busy.get() on:click=move |_| update.run(Action::Load)>"Refresh roster"</button>
            </div>
            <Show when=move || status.get()=="draft"><p>"Students can open this course once it’s active."</p></Show>
            <Show when=move || status.get()=="completed"><p>"This course is complete. You can still remove students."</p></Show>
            <Show when=move || matches!(status.get().as_str(), "draft" | "active")>
                <form class="course-actions" on:submit=submit>
                    <label>"Student email"
                        <input type="email" autocomplete="off" required maxlength="254" placeholder="student@example.com"
                            disabled=move || busy.get() prop:value=move || email.get()
                            on:input=move |e| {email.set(event_target_value(&e)); notice.set(""); error.set(""); confirming.set(None);} />
                    </label>
                    <button class="primary-button" type="submit" disabled=move || busy.get()>"Enroll student"</button>
                </form>
            </Show>
            <Show when=move || busy.get()><p role="status">"Loading roster…"</p></Show>
            <Show when=move || !error.get().is_empty()><p role="alert" class="error-message">{move || error.get()}</p></Show>
            <Show when=move || !notice.get().is_empty()><p role="status" class="success-message">{move || notice.get()}</p></Show>
            <Show when=move || !status.get().is_empty() && students.with(Vec::is_empty)>
                <p>"No students enrolled."</p>
            </Show>
            <Show when=move||matches!(status.get().as_str(),"draft"|"active") && !students.with(Vec::is_empty)>
                <p>"Extra minutes apply to timed assessments started after you save. Enter 0 for standard time."</p>
            </Show>
            <For each=move || students.get() key=|m| (m.student_id,m.version,m.status.clone(),m.email.clone(),m.display_name.clone(),m.eligible)
                children=move |m| {
                    let id = m.student_id;
                    let version = m.version;
                    let active = m.status == "active";
                    let minutes=RwSignal::new(Some(m.extra_minutes));
                    let timing_label=format!("Extra minutes for {} ({})",m.display_name,m.email);
                    view! {
                        <div class="roster-member">
                            <div class="identity">
                                <strong>{m.display_name}</strong><small>{m.email}</small>
                                {(!active).then(|| view! {
                                    <small>{format!("Enrollment {}. Remove before enrolling again.",m.status)}</small>
                                })}
                                {(!m.eligible).then(|| view! { <small>"No active student account"</small> })}
                            </div>
                            {(active && m.eligible).then(||view!{
                                <Show when=move||matches!(status.get().as_str(),"draft"|"active")>
                                    <form class="timing-form" on:submit=move|e:SubmitEvent|{
                                        e.prevent_default();
                                        if let Some(value)=minutes.get_untracked(){update.run(Action::Timing(id,version,value));}
                                    }>
                                        <label>"Extra minutes"<input aria-label=timing_label.clone() type="number" min="0" max="240" required
                                            prop:value=m.extra_minutes disabled=move||busy.get() on:input=move|e|minutes.set(event_target_value(&e).parse().ok()) /></label>
                                        <button class="secondary-button" disabled=move||busy.get() || minutes.get()==Some(m.extra_minutes)>"Save time"</button>
                                    </form>
                                </Show>
                            })}
                            <Show when=move || confirming.get()!=Some(id)>
                                <button class="link-button archive" disabled=move || busy.get()
                                    on:click=move |_| {confirming.set(Some(id)); notice.set(""); error.set("");}>"Remove"</button>
                            </Show>
                            <Show when=move || confirming.get()==Some(id)>
                                <div class="archive-confirm">
                                    <strong>{if active { "Remove this student and revoke course access?" } else { "Remove this enrollment from the roster?" }}</strong>
                                    <div class="course-actions">
                                        <button class="confirm-button" on:click=move |_| update.run(Action::Remove(id, version))>"Confirm removal"</button>
                                        <button class="secondary-button" on:click=move |_| confirming.set(None)>"Cancel"</button>
                                    </div>
                                </div>
                            </Show>
                        </div>
                    }
                } />
        </section>
    }
}
