use super::*;
use accounts::Api;
use serde_json::json;

const COURSES: &str = "/api/teacher/courses";

#[derive(Clone, Deserialize)]
pub(super) struct TeacherCourse {
    #[serde(flatten)]
    details: Course,
    version: i64,
}

#[component]
pub(super) fn TeacherCourseManagement(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let api = Api::new(
        session.token.clone(),
        on_logout,
        "The title is already in use or the course changed elsewhere. Check the title or refresh the page for the latest version.",
    );
    let courses = RwSignal::new(Vec::<TeacherCourse>::new());
    let loading = RwSignal::new(false);
    let error = RwSignal::new("");
    let notice = RwSignal::new("");
    let load = move || {
        if loading.get_untracked() {
            return;
        }
        loading.set(true);
        error.set("");
        spawn_local(async move {
            let result = api
                .send::<Vec<TeacherCourse>>(Request::get(&format!("{API_BASE_URL}{COURSES}")), None)
                .await;
            if loading.is_disposed() {
                return;
            }
            match result {
                Ok(items) => courses.set(items),
                Err(message) => error.set(message),
            }
            loading.set(false);
        });
    };
    load();

    let changed = Callback::new(move |(course, message): (TeacherCourse, &'static str)| {
        courses.update(|items| {
            if let Some(item) = items.iter_mut().find(|c| c.details.id == course.details.id) {
                *item = course;
            } else {
                items.insert(0, course);
            }
        });
        notice.set(message);
    });

    view! {
        <main class="page-shell teacher-courses">
            <header class="page-header">
                <div>
                    <p class="eyebrow">"Teacher workspace"</p>
                    <h1>"Course management"</h1>
                    <p class="subtitle">{format!("Signed in as {}", session.user.email)}</p>
                </div>
                <button class="secondary-button" on:click=move |_| {clear_token(); on_logout.run(());}>"Sign out"</button>
            </header>
            <profile::ProfilePanel session=session on_logout=on_logout />
            <Show when=move || loading.get()><p role="status">"Loading courses…"</p></Show>
            <Show when=move || !error.get().is_empty()>
                <p role="alert" class="error-message">{move || error.get()}</p>
                <button class="secondary-button" on:click=move |_| load()>"Try again"</button>
            </Show>
            <Show when=move || !loading.get() && error.get().is_empty()>
                <communication::InboxPanel api=api />
                <calendar::CalendarPanel api=api manager=true />
                <curricula::Panel api=api on_course=changed />
                <div class="content-grid" on:input=move |_| notice.set("") on:submit=move |_| notice.set("")>
                    <section class="card">
                        <div class="section-heading"><h2>"Create a course"</h2></div>
                        <CourseEditor api=api initial=None changed=changed cancel=None />
                    </section>
                    <section class="card">
                        <div class="section-heading">
                            <h2>"Course library"</h2>
                            <span class="count-label">{move || courses.with(Vec::len)}</span>
                        </div>
                        <Show when=move || !notice.get().is_empty()>
                            <p role="status" class="success-message">{move || notice.get()}</p>
                        </Show>
                        <Show when=move || courses.with(Vec::is_empty)>
                            <p class="empty-state">"Create your first draft to get started."</p>
                        </Show>
                        <div class="course-list">
                            <For each=move || courses.get() key=|course| (course.details.id, course.version)
                                children=move |course| view! { <CourseCard api=api course=course changed=changed /> } />
                        </div>
                    </section>
                </div>
            </Show>
        </main>
    }
}

#[component]
fn CourseCard(
    api: Api,
    course: TeacherCourse,
    changed: Callback<(TeacherCourse, &'static str)>,
) -> impl IntoView {
    let details = &course.details;
    let description = details.description.clone();
    let id = details.id;
    let version = course.version;
    let editable = matches!(details.status.as_str(), "draft" | "active");
    let draft = details.status == "draft";
    let archived = details.status == "archived";
    let band = details
        .target_band
        .clone()
        .map_or_else(|| "No band set".into(), |n| format!("IELTS {n}"));
    let duration = details.duration_months.map_or_else(
        || "Flexible duration".into(),
        |m| match m {
            1 => "1 month".into(),
            _ => format!("{m} months"),
        },
    );
    let editing = RwSignal::new(false);
    let panel = RwSignal::new("");
    let toggle = move |name: &'static str| {
        panel.update(|open| *open = if *open == name { "" } else { name });
    };
    let confirming = RwSignal::new(false);
    let pending = RwSignal::new(false);
    let error = RwSignal::new("");
    let cancel = Callback::new(move |()| editing.set(false));
    let change_status = move |action: &'static str| {
        if pending.get_untracked() {
            return;
        }
        pending.set(true);
        error.set("");
        spawn_local(async move {
            let request = Request::patch(&format!("{API_BASE_URL}{COURSES}/{id}"));
            let result = api
                .with_conflict(
                    "This course changed elsewhere. Refresh the page before changing its status.",
                )
                .send::<TeacherCourse>(request, Some(json!({"version":version, "action":action})))
                .await;
            if pending.is_disposed() {
                return;
            }
            pending.set(false);
            match result {
                Ok(item) => changed.run((
                    item,
                    if action == "activate" {
                        "Course activated. Enrolled students can now open it."
                    } else {
                        "Course archived. Students can no longer open it."
                    },
                )),
                Err(message) => error.set(message),
            }
        });
    };

    view! {
        <article class="course-item" data-course-id=id>
            <div class="course-item-topline">
                <h3>{details.title.clone()}</h3>
                <span class="course-status" data-status=details.status.clone()>{details.status.clone()}</span>
            </div>
            <Show when=move || editing.get()>
                <CourseEditor api=api initial=Some(course.clone()) changed=changed cancel=Some(cancel) />
            </Show>
            <div hidden=move || editing.get()>
                <p>{description}</p>
                <div class="course-meta"><span>{band}</span><span>{duration}</span></div>
                <Show when=move || !archived && !confirming.get()>
                    <div class="course-actions">
                        {draft.then(|| view! {
                            <button class="primary-button" disabled=move || pending.get() on:click=move |_| change_status("activate")>"Activate"</button>
                        })}
                        {editable.then(|| view! {
                            <button class="secondary-button" disabled=move || pending.get() on:click=move |_| {
                                error.set(""); editing.set(true);
                            }>"Edit"</button>
                        })}
                        <button class="secondary-button" disabled=move || pending.get() aria-expanded=move || (panel.get() == "lessons").to_string()
                            on:click=move |_| toggle("lessons")>
                            {move || if panel.get() == "lessons" { "Close lessons" } else { "Lessons" }}
                        </button>
                        <button class="secondary-button" disabled=move || pending.get() aria-expanded=move || (panel.get() == "roster").to_string()
                            on:click=move |_| toggle("roster")>
                            {move || if panel.get() == "roster" { "Close roster" } else { "Students" }}
                        </button>
                        {(!draft).then(||view! {
                            <button class="secondary-button" disabled=move || pending.get() aria-expanded=move || (panel.get() == "assignments").to_string()
                                on:click=move |_| toggle("assignments")>
                                {move || if panel.get() == "assignments" { "Close assignments" } else { "Assignments" }}
                            </button>
                            <button class="secondary-button" disabled=move || pending.get() aria-expanded=move || (panel.get() == "assessments").to_string()
                                on:click=move |_| toggle("assessments")>
                                {move || if panel.get() == "assessments" { "Close assessments" } else { "Assessments" }}
                            </button>
                            <button class="secondary-button" disabled=move || pending.get() aria-expanded=move || (panel.get() == "progress").to_string()
                                on:click=move |_| toggle("progress")>
                                {move || if panel.get() == "progress" { "Close progress" } else { "Progress" }}
                            </button>
                        })}
                        <button class="link-button archive" disabled=move || pending.get() on:click=move |_| {
                            error.set(""); confirming.set(true);
                        }>"Archive"</button>
                    </div>
                </Show>
                <Show when=move || panel.get() == "lessons" && !confirming.get() && !editing.get()>
                    <lessons::LessonPanel api=api course=id editable=editable />
                </Show>
                <Show when=move || panel.get() == "assignments" && !confirming.get() && !editing.get()>
                    <assignments::Assignments api=api course=id teacher=true active=editable />
                </Show>
                <Show when=move || panel.get() == "assessments" && !confirming.get() && !editing.get()>
                    <assessments::Assessments api=api course=id teacher=true active=editable />
                </Show>
                <Show when=move || panel.get() == "progress" && !confirming.get() && !editing.get()>
                    <progress::Progress api=api course=id teacher=true active=editable />
                </Show>
                <Show when=move || panel.get() == "roster" && !confirming.get() && !editing.get()>
                    <enrollments::Roster api=api course=id />
                </Show>
                <Show when=move || confirming.get()>
                    <div class="archive-confirm">
                        <strong>"Archive this course?"</strong>
                        <p>"Students will lose access. Lessons and enrollments will be kept. You cannot undo this here."</p>
                        <div class="course-actions">
                            <button class="confirm-button" disabled=move || pending.get() on:click=move |_| change_status("archive")>"Confirm archive"</button>
                            <button class="secondary-button" disabled=move || pending.get() on:click=move |_| {
                                error.set(""); confirming.set(false);
                            }>"Cancel"</button>
                        </div>
                    </div>
                </Show>
                <Show when=move || pending.get()><p role="status">"Updating course…"</p></Show>
                <Show when=move || !error.get().is_empty()><p role="alert" class="error-message">{move || error.get()}</p></Show>
            </div>
        </article>
    }
}

#[component]
fn CourseEditor(
    api: Api,
    initial: Option<TeacherCourse>,
    changed: Callback<(TeacherCourse, &'static str)>,
    cancel: Option<Callback<()>>,
) -> impl IntoView {
    let editing = initial.as_ref().map(|c| (c.details.id, c.version));
    let fields = initial.map(|c| c.details).unwrap_or_default();
    let title = RwSignal::new(fields.title);
    let description = RwSignal::new(fields.description);
    let target_band = RwSignal::new(fields.target_band.unwrap_or_default());
    let duration_months = RwSignal::new(
        fields
            .duration_months
            .map(|m| m.to_string())
            .unwrap_or_default(),
    );
    let saving = RwSignal::new(false);
    let error = RwSignal::new("");
    let band_error = RwSignal::new("");
    let duration_error = RwSignal::new("");
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        if saving.get_untracked() {
            return;
        }
        error.set("");
        band_error.set("");
        duration_error.set("");
        let name = title.get().trim().to_owned();
        if name.is_empty() {
            error.set("A course title is required.");
            return;
        }
        let months = duration_months.get().trim().to_owned();
        let duration = if months.is_empty() {
            None
        } else {
            match months.parse::<i32>() {
                Ok(value) if value > 0 => Some(value),
                _ => {
                    duration_error.set("Enter a whole number greater than 0.");
                    return;
                }
            }
        };
        let band = target_band.get().trim().to_owned();
        if !band.is_empty()
            && !band
                .parse::<f64>()
                .is_ok_and(|n| (0.0..=9.0).contains(&n) && (n * 2.0).fract() == 0.0)
        {
            band_error.set("Enter a band from 0 to 9 in 0.5 steps (for example, 6.5).");
            return;
        }
        saving.set(true);
        let data = json!({"title": name, "description": description.get().trim(),
            "target_band": (!band.is_empty()).then_some(band), "duration_months": duration});
        spawn_local(async move {
            let (request, payload) = match editing {
                Some((id, version)) => (
                    Request::patch(&format!("{API_BASE_URL}{COURSES}/{id}")),
                    json!({"action":"edit","version":version,"fields":data}),
                ),
                None => (Request::post(&format!("{API_BASE_URL}{COURSES}")), data),
            };
            let api = if editing.is_none() {
                api.with_conflict(
                    "You already have a course with this title. Choose a different title.",
                )
            } else {
                api
            };
            let result = api.send::<TeacherCourse>(request, Some(payload)).await;
            if saving.is_disposed() {
                return;
            }
            saving.set(false);
            match result {
                Ok(item) if editing.is_some() => changed.run((item, "Course changes saved.")),
                Ok(item) => {
                    title.set(String::new());
                    description.set(String::new());
                    target_band.set(String::new());
                    duration_months.set(String::new());
                    changed.run((item, "Course created as a draft."));
                }
                Err(message) => error.set(message),
            }
        });
    };
    view! {
        <form on:submit=submit>
            <fieldset class="account-form course-editor" disabled=move || saving.get()>
                <label>"Course title"<input required placeholder="e.g. IELTS Writing Task 2" prop:value=move || title.get() on:input=move |e| title.set(event_target_value(&e)) /></label>
                <label>"Description"<textarea rows="4" placeholder="Describe the course outcomes and target learners." prop:value=move || description.get() on:input=move |e| description.set(event_target_value(&e))></textarea></label>
                <div class="field-row">
                    <div>
                        <label>"Target IELTS band"<input inputmode="decimal" placeholder="e.g. 6.5" prop:value=move || target_band.get() on:input=move |e| target_band.set(event_target_value(&e)) /></label>
                        <Show when=move || !band_error.get().is_empty()><p class="field-error" role="alert">{move || band_error.get()}</p></Show>
                    </div>
                    <div>
                        <label>"Duration (months)"<input inputmode="numeric" placeholder="e.g. 16" prop:value=move || duration_months.get() on:input=move |e| duration_months.set(event_target_value(&e)) /></label>
                        <Show when=move || !duration_error.get().is_empty()><p class="field-error" role="alert">{move || duration_error.get()}</p></Show>
                    </div>
                </div>
                <Show when=move || !error.get().is_empty()><p class="error-message" role="alert">{move || error.get()}</p></Show>
                <div class="course-actions">
                    <button class="primary-button" type="submit">{move || if saving.get() {"Saving…"} else if editing.is_some() {"Save changes"} else {"Create draft course"}}</button>
                    {cancel.map(|callback| view! {
                        <button class="secondary-button" type="button" on:click=move |_| callback.run(())>"Cancel"</button>
                    })}
                </div>
            </fieldset>
        </form>
    }
}
