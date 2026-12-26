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

// A teacher can create a course from scratch or a template before the initial
// library request finishes. Preserve those changes ahead of the older snapshot.
fn merge_library(current: &mut Vec<TeacherCourse>, snapshot: Vec<TeacherCourse>) {
    if current.is_empty() {
        *current = snapshot;
        return;
    }
    let local_ids: std::collections::HashSet<_> =
        current.iter().map(|course| course.details.id).collect();
    current.extend(
        snapshot
            .into_iter()
            .filter(|course| !local_ids.contains(&course.details.id)),
    );
}

#[component]
pub(super) fn TeacherCourseManagement(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let api = Api::new(
        session.token.clone(),
        on_logout,
        "The title is already in use or the course changed elsewhere. Check the title or refresh the page for the latest version.",
    );
    let nav = Navigation::new();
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
                Ok(items) => courses.update(|current| merge_library(current, items)),
                Err(message) => error.set(message),
            }
            loading.set(false);
        });
    };
    load();

    let changed = Callback::new(move |(course, message): (TeacherCourse, &'static str)| {
        let id = course.details.id;
        if matches!(course.details.status.as_str(), "active" | "archived") {
            nav.calendar_stale.set(true);
        }
        courses.update(|items| {
            if let Some(item) = items.iter_mut().find(|c| c.details.id == course.details.id) {
                *item = course;
            } else {
                items.insert(0, course);
            }
        });
        if nav.page.get_untracked() != Page::Course || nav.course.get_untracked() == Some(id) {
            notice.set(message);
        }
    });
    let open = Callback::new(move |(id, section)| {
        notice.set("");
        if nav.course.get_untracked() != Some(id) && !drafts::can_leave() {
            return;
        }
        nav.open(id, section);
    });
    let editor_key = RwSignal::new(0u64);
    let cancel = Callback::new(move |()| {
        editor_key.update(|key| *key += 1);
        nav.go(Page::Courses);
    });
    let created = Callback::new(move |(course, message): (TeacherCourse, &'static str)| {
        let id = course.details.id;
        changed.run((course, message));
        if nav.page.get_untracked() == Page::Create {
            nav.open(id, "Lessons");
        }
    });
    let library = Signal::derive(move || {
        courses.with(|items| items.iter().map(|item| item.details.clone()).collect())
    });
    provide_context(library);
    let selected = move || {
        let id = nav.course.get();
        courses.with(|items| items.iter().find(|c| Some(c.details.id) == id).cloned())
    };
    view! {
        <Workspace nav=nav session=session api=api on_logout=on_logout on_course=changed open=open>
            <Show when=move ||loading.get()><p role="status">"Loading courses…"</p></Show>
            <Show when=move || !error.get().is_empty()>
                <p role="alert" class="error-message">{move || error.get()}</p>
                <button class="secondary-button" on:click=move |_| load()>"Try again"</button>
            </Show>
            <div on:input=move |_| notice.set("") on:submit=move |_| notice.set("")>
                <Show when=move || !notice.get().is_empty()>
                    <p role="status" class="success-message">{move || notice.get()}</p>
                </Show>
                <div hidden=move ||nav.page.get()!=Page::Courses>
                    <Show when=move || !loading.get() && error.get().is_empty()>
                        <Library courses=library teacher=true open=open />
                    </Show>
                </div>
                <div hidden=move ||nav.page.get()!=Page::Create>
                    <section class="card new-course-form">
                        <h2>"Create a course"</h2>
                        <p class="subtitle">"Start with a draft. You can add lessons and enroll students before activating it."</p>
                        {move || {
                            editor_key.track();
                            view!{<CourseEditor api=api initial=None changed=created cancel=Some(cancel) />}
                        }}
                    </section>
                </div>
                <article class="card course-detail" hidden=move ||nav.page.get()!=Page::Course
                    data-course-id=move ||nav.course.get()>
                    <For each=selected key=|course| (course.details.id,course.version)
                        children=move |course|view!{<CourseHeader api=api course=course changed=changed />} />
                    // A title or description edit changes the version but must not reset unfinished work.
                    <For each=move ||selected().map(|c|c.details).filter(|c|c.status!="archived")
                        key=|course| (course.id,course.status.clone())
                        children=move |course|{
                            let id=course.id;
                            let editable=matches!(course.status.as_str(),"draft"|"active");
                            view!{
                                <CourseSections api=api nav=nav course=course teacher=true>
                                    <workspace::Tool visible=Signal::derive(move ||nav.section.get()=="Lessons")>
                                        <lessons::LessonPanel api=api course=id editable=editable />
                                    </workspace::Tool>
                                </CourseSections>
                            }
                        } />
                </article>
            </div>
        </Workspace>
    }
}

#[component]
fn CourseHeader(
    api: Api,
    course: TeacherCourse,
    changed: Callback<(TeacherCourse, &'static str)>,
) -> impl IntoView {
    let details = course.details.clone();
    let id = details.id;
    let version = course.version;
    let editable = matches!(details.status.as_str(), "draft" | "active");
    let draft = details.status == "draft";
    let archived = details.status == "archived";
    let editing = RwSignal::new(false);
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
            // The library can outlive this header if another course was opened.
            pending.try_set(false);
            match result {
                Ok(item) => {
                    let message = if action == "activate" {
                        "Course activated. Enrolled students can now open it."
                    } else {
                        "Course archived. Students can no longer open it."
                    };
                    changed.try_run((item, message));
                }
                Err(message) => {
                    error.try_set(message);
                }
            }
        });
    };

    view! {
        <header>
            <h1 class="detail-heading"><CourseSummary course=details.clone() teacher=true /></h1>
            <Show when=move || editing.get()>
                <CourseEditor api=api initial=Some(course.clone()) changed=changed cancel=Some(cancel) />
            </Show>
            <div hidden=move || editing.get()>
                <p class="description">{details.description.clone()}</p>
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
                        <button class="link-button archive" disabled=move || pending.get() on:click=move |_| {
                            error.set(""); confirming.set(true);
                        }>"Archive"</button>
                    </div>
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
        </header>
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
            saving.try_set(false);
            match result {
                Ok(item) if editing.is_some() => {
                    changed.try_run((item, "Course changes saved."));
                }
                Ok(item) if !title.is_disposed() => {
                    title.set(String::new());
                    description.set(String::new());
                    target_band.set(String::new());
                    duration_months.set(String::new());
                    changed.run((item, "Course created as a draft."));
                }
                Ok(_) => {}
                Err(message) => {
                    error.try_set(message);
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_library_load_keeps_local_courses_without_duplicates() {
        let course = |id, version| TeacherCourse {
            details: Course {
                id,
                ..Course::default()
            },
            version,
        };
        let mut current = vec![course(3, 0), course(2, 1)];
        merge_library(&mut current, vec![course(2, 0), course(1, 0)]);
        assert_eq!(
            current
                .iter()
                .map(|c| (c.details.id, c.version))
                .collect::<Vec<_>>(),
            [(3, 0), (2, 1), (1, 0)]
        );
    }
}
