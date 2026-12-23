use super::*;
use accounts::Api;
use courses::TeacherCourse;
use gloo_net::http::RequestBuilder;
use serde_json::{Value, json};

type CourseCreated = Callback<(TeacherCourse, &'static str)>;

#[derive(Clone, Default, Deserialize, Serialize)]
struct Lesson {
    title: String,
    objectives: String,
    instructions: String,
}

#[derive(Clone, Default, Deserialize)]
struct Plan {
    objectives: String,
    lessons: Vec<Lesson>,
}

#[derive(Clone, Default, Deserialize)]
struct Fields {
    title: String,
    description: String,
    duration_months: i32,
    plan: Plan,
}

#[derive(Clone, Deserialize)]
struct Proposal {
    id: i64,
    version: i64,
    teacher: String,
    status: String,
    review_notes: Option<String>,
    curriculum_id: Option<i64>,
    published: bool,
    #[serde(flatten)]
    fields: Fields,
}

#[derive(Clone, Deserialize)]
struct Curriculum {
    id: i64,
    #[serde(flatten)]
    fields: Fields,
}

#[derive(Default, Deserialize)]
struct Workspace {
    proposals: Vec<Proposal>,
    library: Vec<Curriculum>,
}

#[derive(Clone, Copy)]
struct Actions {
    api: Api,
    busy: RwSignal<bool>,
    notice: RwSignal<&'static str>,
    refresh: Callback<()>,
    composing: RwSignal<bool>,
}

impl Actions {
    fn save(
        self,
        request: RequestBuilder,
        data: Option<Value>,
        message: &'static str,
        error: RwSignal<&'static str>,
        close_editor: bool,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.notice.set("");
        error.set("");
        spawn_local(async move {
            let result = self.api.send::<i64>(request, data).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(_) => {
                    if close_editor {
                        self.composing.set(false);
                    }
                    self.notice.set(message);
                    self.refresh.run(());
                }
                Err(reason) => {
                    error.try_set(reason);
                }
            }
        });
    }
}

#[component]
pub(super) fn Panel(api: Api, #[prop(optional)] on_course: Option<CourseCreated>) -> impl IntoView {
    let open = RwSignal::new(on_course.is_some());
    let workspace = RwSignal::new(Workspace::default());
    let busy = RwSignal::new(false);
    let composing = RwSignal::new(false);
    let notice = RwSignal::new("");
    let error = RwSignal::new("");
    let loaded = RwSignal::new(false);
    let api = api
        .with_conflict("This proposal has changed. Refresh the list and review the latest plan.")
        .with_validation("Check the duration and teaching plan.");
    let refresh = Callback::new(move |()| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set("");
        spawn_local(async move {
            let result = api
                .send::<Workspace>(
                    Request::get(&format!("{API_BASE_URL}/api/curriculum-workspace")),
                    None,
                )
                .await;
            if busy.is_disposed() {
                return;
            }
            match result {
                Ok(data) => {
                    workspace.set(data);
                    loaded.set(true);
                }
                Err(reason) => error.set(reason),
            }
            busy.set(false);
        });
    });
    let actions = Actions {
        api,
        busy,
        notice,
        refresh,
        composing,
    };
    let teacher = on_course.is_some();
    if teacher {
        refresh.run(());
    }
    view! {
        <section class="card curricula">
            <div class="section-heading">
                <div><p class="eyebrow">"Curriculum"</p>
                    <h2>{if teacher {"Proposals and templates"} else {"Curriculum review"}}</h2>
                </div>
                <button hidden=teacher class="secondary-button" aria-expanded=move || open.get().to_string()
                    on:click=move |_| {
                        open.update(|v| *v = !*v);
                        if open.get_untracked() {refresh.run(());}
                    }>{move || if open.get() {"Close"} else if teacher {"Open curricula"} else {"Review proposals"}}</button>
            </div>
            <div hidden=move || !open.get()>
                <div class="course-actions">
                    {teacher.then(|| view! {
                        <button class="primary-button" disabled=move || busy.get() || composing.get()
                            on:click=move |_| {notice.set(""); composing.set(true);}>"New proposal"</button>
                    })}
                    <button class="link-button" disabled=move || busy.get() on:click=move |_| refresh.run(())>"Refresh list"</button>
                    <Show when=move || busy.get()><span role="status">"Updating…"</span></Show>
                </div>
                <Show when=move || !notice.get().is_empty()><p class="success-message" role="status">{move || notice.get()}</p></Show>
                <ErrorText error=error />
                <Show when=move || composing.get()><Editor actions=actions revision=None /></Show>
                <Show when=move || loaded.get()>
                    <div class="plan-columns" class:teacher-plans=teacher>
                        <div>
                            <h3>{if teacher {"My proposals"} else {"Teacher proposals"}}</h3>
                            <Show when=move || workspace.with(|w| w.proposals.is_empty())>
                                <p class="empty-state">"No proposals yet."</p>
                            </Show>
                            <For each=move || workspace.with(|w| w.proposals.clone())
                                key=|p| (p.id,p.version,p.published)
                                children=move |proposal| view! { <ProposalCard proposal=proposal actions=actions teacher=teacher /> } />
                        </div>
                        {on_course.map(|callback| view! {
                            <div>
                                <h3>"Published curricula"</h3>
                                <Show when=move || workspace.with(|w| w.library.is_empty())>
                                    <p class="empty-state">"Published plans will appear here for reuse."</p>
                                </Show>
                                <For each=move || workspace.with(|w| w.library.clone()) key=|c| c.id
                                    children=move |item| view! { <Template item=item actions=actions created=callback /> } />
                            </div>
                        })}
                    </div>
                </Show>
            </div>
        </section>
    }
}

#[component]
fn ErrorText(error: RwSignal<&'static str>) -> impl IntoView {
    view! { <Show when=move || !error.get().is_empty()>
        <p class="error-message" role="alert">{move || error.get()}</p>
    </Show> }
}

#[component]
fn Outline(fields: Fields) -> impl IntoView {
    let months = fields.duration_months;
    let count = fields.plan.lessons.len();
    view! {
        <p class="course-meta">{format!("{months} month{} · {count} lesson{}", if months==1 {""} else {"s"}, if count==1 {""} else {"s"})}</p>
        <p>{fields.description}</p>
        <strong>"Objectives"</strong><p>{fields.plan.objectives}</p>
        <ol>{fields.plan.lessons.into_iter().map(|lesson| view! {
            <li><strong>{lesson.title}</strong>
                {(!lesson.objectives.is_empty()).then(||view! {<p>{lesson.objectives}</p>})}
                {(!lesson.instructions.is_empty()).then(||view! {<p>{lesson.instructions}</p>})}
            </li>
        }).collect_view()}</ol>
    }
}

#[component]
fn ProposalCard(proposal: Proposal, actions: Actions, teacher: bool) -> impl IntoView {
    let error = RwSignal::new("");
    let notes = RwSignal::new(String::new());
    let busy = actions.busy;
    let id = proposal.id;
    let version = proposal.version;
    let submitted = proposal.status == "submitted";
    let incomplete = proposal.fields.plan.lessons.is_empty()
        || proposal.fields.plan.objectives.trim().is_empty();
    let needs_revision = proposal.status == "revision_requested";
    let status = if proposal.published {
        "Published"
    } else if needs_revision {
        "Changes requested"
    } else if submitted && version > 0 {
        "Resubmitted"
    } else if submitted {
        "Submitted"
    } else {
        "Approved"
    };
    let review = move |approve: bool| {
        let request = Request::patch(&format!("{API_BASE_URL}/api/admin/proposals/{id}"));
        let (body, message) = if approve {
            (
                json!({"action":"approve","version":version}),
                "Approved. Publish to make the curriculum available to teachers.",
            )
        } else {
            (
                json!({"action":"request_revision","version":version,"notes":notes.get_untracked()}),
                "Revision requested.",
            )
        };
        actions.save(request, Some(body), message, error, false);
    };
    view! {
        <details class="course-item">
            <summary>{proposal.fields.title.clone()}<span class="course-status" data-status=if needs_revision {"draft"} else if proposal.published {"active"} else {"pending"}>{status}</span></summary>
            {(!teacher).then(||view! {<p class="user-summary">{format!("Submitted by {} · Proposal #{id}",proposal.teacher)}</p>})}
            {proposal.review_notes.map(|text|view! {
                <div class="feedback"><strong>{if needs_revision {"Requested changes"} else {"Previous feedback"}}</strong><p>{text}</p></div>
            })}
            {if teacher && needs_revision {
                view! { <Editor actions=actions revision=Some((id,version,proposal.fields)) /> }.into_any()
            } else {
                view! { <Outline fields=proposal.fields /> }.into_any()
            }}
            {(!teacher && submitted).then(||view! {
                <fieldset class="account-form" disabled=move || busy.get()>
                    {incomplete.then(|| view! { <p>"This older proposal needs an updated lesson plan. Request a revision before approval."</p> })}
                    <label>"Feedback for revision"<textarea maxlength="4000" rows="3" placeholder="Describe the changes you need"
                        on:input=move |e| notes.set(event_target_value(&e)) /></label>
                    <div class="course-actions">
                        <button class="secondary-button" disabled=move || notes.with(|s|s.trim().is_empty())
                            on:click=move |_|review(false)>"Request revision"</button>
                        <button class="primary-button" disabled=move || incomplete || notes.with(|s|!s.trim().is_empty())
                            on:click=move |_|review(true)>"Approve curriculum"</button>
                    </div>
                </fieldset>
            })}
            {proposal.curriculum_id.filter(|_| !teacher && !proposal.published).map(|curriculum|view! {
                <button class="primary-button" disabled=move ||busy.get() on:click=move |_| {
                    let request=Request::post(&format!("{API_BASE_URL}/api/admin/curricula/{curriculum}/publish"));
                    actions.save(request,None,"Published for all teachers.",error,false);
                }>"Publish curriculum"</button>
            })}
            <ErrorText error=error />
        </details>
    }
}

#[component]
fn Template(item: Curriculum, actions: Actions, created: CourseCreated) -> impl IntoView {
    let title = RwSignal::new(item.fields.title.clone());
    let error = RwSignal::new("");
    let busy = actions.busy;
    let id = item.id;
    let create = move |e: SubmitEvent| {
        e.prevent_default();
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set("");
        actions.notice.set("");
        let data = json!({"title":title.get_untracked()});
        spawn_local(async move {
            let request = Request::post(&format!(
                "{API_BASE_URL}/api/teacher/curricula/{id}/courses"
            ));
            let result = actions
                .api
                .with_conflict("Choose a different course title. You already use this one.")
                .send::<TeacherCourse>(request, Some(data))
                .await;
            if busy.is_disposed() {
                return;
            }
            busy.set(false);
            match result {
                Ok(course) => {
                    actions.notice.set("Draft added to your course library.");
                    created.run((course, "Course created with draft lessons."));
                }
                Err(reason) => {
                    error.try_set(reason);
                }
            }
        });
    };
    view! {
        <details class="course-item">
            <summary>{item.fields.title.clone()}</summary>
            <Outline fields=item.fields />
            <form class="account-form" on:submit=create>
                <label>"New course title"<input required maxlength="200" prop:value=move || title.get()
                    disabled=move || busy.get() on:input=move |e|title.set(event_target_value(&e)) /></label>
                <button class="secondary-button" disabled=move ||busy.get()>"Create draft from curriculum"</button>
            </form>
            <ErrorText error=error />
        </details>
    }
}

#[component]
fn Editor(actions: Actions, revision: Option<(i64, i64, Fields)>) -> impl IntoView {
    let creation_key = window().crypto().ok().map(|crypto| crypto.random_uuid());
    let existing = revision.as_ref().map(|(id, version, _)| (*id, *version));
    let fields = revision.map(|(_, _, fields)| fields).unwrap_or_default();
    let title = RwSignal::new(fields.title);
    let months = RwSignal::new(if fields.duration_months > 0 {
        fields.duration_months.to_string()
    } else {
        String::new()
    });
    let description = RwSignal::new(fields.description);
    let objectives = RwSignal::new(fields.plan.objectives);
    let mut lessons = fields.plan.lessons;
    if lessons.is_empty() {
        lessons.push(Lesson::default());
    }
    let rows = RwSignal::new(lessons.into_iter().map(RwSignal::new).collect::<Vec<_>>());
    let busy = actions.busy;
    let error = RwSignal::new("");
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        let Ok(duration) = months.get_untracked().parse::<i32>() else {
            error.set("Enter a whole number of months.");
            return;
        };
        let lessons = rows.with_untracked(|list| {
            list.iter()
                .map(|row| row.get_untracked())
                .collect::<Vec<_>>()
        });
        let data = json!({"title":title.get_untracked(),"duration_months":duration,
            "description":description.get_untracked(),"plan":{"objectives":objectives.get_untracked(),"lessons":lessons}});
        let base = format!("{API_BASE_URL}/api/teacher/proposals");
        if let Some((id, version)) = existing {
            actions.save(
                Request::put(&format!("{base}/{id}")),
                Some(json!({"fields":data,"version":version})),
                "Revised proposal submitted.",
                error,
                false,
            );
        } else {
            let Some(key) = creation_key.as_deref() else {
                error.set("Use a secure browser connection to submit a proposal.");
                return;
            };
            let create = Actions {
                api: actions.api.with_conflict("This submission already succeeded with different content. Refresh the list before starting a new proposal."),
                ..actions
            };
            create.save(
                Request::post(&base).header("Idempotency-Key", key),
                Some(data),
                "Proposal submitted for review.",
                error,
                true,
            );
        }
    };
    view! {
        <form class="proposal-editor" on:submit=submit>
            <fieldset class="account-form" disabled=move || busy.get()>
                <h3>{if existing.is_some() {"Revise proposal"} else {"New proposal"}}</h3>
                <div class="plan-heading">
                    <label>"Curriculum title"<input required maxlength="200" prop:value=move ||title.get()
                        on:input=move |e|title.set(event_target_value(&e)) /></label>
                    <label>"Duration in months"<input type="number" min="1" step="1" required prop:value=move ||months.get()
                        on:input=move |e|months.set(event_target_value(&e)) /></label>
                </div>
                <label>"Course overview"<textarea required maxlength="4000" rows="3" prop:value=move ||description.get()
                    on:input=move |e|description.set(event_target_value(&e)) /></label>
                <label>"Learning objectives"<textarea required maxlength="4000" rows="3" prop:value=move ||objectives.get()
                    on:input=move |e|objectives.set(event_target_value(&e)) /></label>
                <h3>"Lesson sequence"</h3>
                <For each=move ||rows.get() key=|row|*row children=move |row| {
                    let position=move ||rows.with(|list|list.iter().position(|item|*item==row).unwrap_or_default());
                    let shift=move |delta:isize|rows.update(|list|{
                        if let Some(index)=list.iter().position(|item|*item==row)
                            && let Some(next)=index.checked_add_signed(delta).filter(|n|*n<list.len()) {
                            list.swap(index,next);
                        }
                    });
                    view! {
                        <div class="plan-lesson">
                            <div class="section-heading">
                                <strong>{move || format!("Lesson {}",position()+1)}</strong>
                                <div>
                                    <button type="button" class="link-button" disabled=move ||position()==0 on:click=move |_|shift(-1)>"Move up"</button>
                                    <button type="button" class="link-button" disabled=move || { position() + 1 >= rows.with(Vec::len) } on:click=move |_|shift(1)>"Move down"</button>
                                    <button type="button" class="link-button" disabled=move ||rows.with(Vec::len)==1
                                        on:click=move |_|rows.update(|list|list.retain(|item|*item!=row))>"Remove"</button>
                                </div>
                            </div>
                            <label>"Lesson title"<input required maxlength="200" prop:value=row.get_untracked().title
                                on:input=move |e|row.update(|l|l.title=event_target_value(&e)) /></label>
                            <label>"Lesson objectives (optional)"<textarea maxlength="4000" prop:value=row.get_untracked().objectives
                                on:input=move |e|row.update(|l|l.objectives=event_target_value(&e)) /></label>
                            <label>"Instructions (optional)"<textarea maxlength="20000" prop:value=row.get_untracked().instructions
                                on:input=move |e|row.update(|l|l.instructions=event_target_value(&e)) /></label>
                        </div>
                    }
                } />
                <div><button type="button" class="secondary-button" disabled=move || { rows.with(Vec::len) >= 200 }
                    on:click=move |_|rows.update(|list|list.push(RwSignal::new(Lesson::default())))>"+ Add lesson"</button></div>
                <ErrorText error=error />
                <div class="course-actions">
                    <button class="primary-button">{if existing.is_some() {"Resubmit proposal"} else {"Submit proposal"}}</button>
                    {existing.is_none().then(||view! {
                        <button type="button" class="link-button" on:click=move |_|actions.composing.set(false)>"Cancel"</button>
                    })}
                </div>
            </fieldset>
        </form>
    }
}
