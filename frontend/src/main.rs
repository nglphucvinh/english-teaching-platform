use gloo_net::http::Request;
use leptos::{ev::SubmitEvent, prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};

const API_BASE_URL: &str = "http://localhost:3000";
const STYLES: &str = r#"
:root { font-family: Inter, ui-sans-serif, system-ui, -apple-system, sans-serif; color: #18212f; background: #f5f7fb; }
* { box-sizing: border-box; }
body { margin: 0; }
button, input, textarea { font: inherit; }
.page-shell { max-width: 1180px; margin: 0 auto; padding: 48px 24px 72px; }
.page-header, .section-heading, .course-item-topline, .token-row, .course-meta { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.page-header { margin-bottom: 28px; }
.eyebrow { margin: 0 0 8px; color: #5b6b82; font-size: 12px; font-weight: 700; letter-spacing: .12em; text-transform: uppercase; }
h1, h2, h3, p { margin-top: 0; }
h1 { margin-bottom: 8px; font-size: clamp(32px, 5vw, 52px); letter-spacing: -.04em; }
h2 { margin-bottom: 0; font-size: 22px; }
h3 { margin-bottom: 0; font-size: 17px; }
.subtitle { max-width: 620px; margin-bottom: 0; color: #5b6b82; font-size: 16px; }
.status-pill, .draft-label, .count-label { border-radius: 999px; padding: 6px 10px; color: #155e75; background: #cffafe; font-size: 12px; font-weight: 700; }
.draft-label { color: #854d0e; background: #fef3c7; }
.count-label { min-width: 30px; color: #334155; background: #e2e8f0; text-align: center; }
.access-panel, .card { border: 1px solid #e2e8f0; border-radius: 18px; background: #fff; box-shadow: 0 10px 30px rgb(15 23 42 / 5%); }
.access-panel { margin-bottom: 24px; padding: 18px 20px; }
.access-panel label, .course-form label { display: block; margin-bottom: 7px; color: #334155; font-size: 13px; font-weight: 700; }
.access-panel small { display: block; margin-top: 8px; color: #64748b; }
.token-row { align-items: stretch; }
.token-row input { flex: 1; }
.content-grid { display: grid; grid-template-columns: minmax(280px, .85fr) minmax(320px, 1.15fr); gap: 24px; }
.card { padding: 24px; }
.section-heading { align-items: flex-start; margin-bottom: 24px; }
.course-form { display: grid; gap: 10px; }
input, textarea { width: 100%; border: 1px solid #cbd5e1; border-radius: 10px; padding: 11px 12px; color: #18212f; background: #fff; outline: none; }
input:focus, textarea:focus { border-color: #0f766e; box-shadow: 0 0 0 3px rgb(20 184 166 / 15%); }
textarea { resize: vertical; }
.field-row { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin-top: 4px; }
.primary-button, .secondary-button { border: 0; border-radius: 10px; padding: 11px 15px; cursor: pointer; font-weight: 700; }
.primary-button { margin-top: 10px; color: #fff; background: #0f766e; }
.secondary-button { color: #0f766e; background: #ccfbf1; white-space: nowrap; }
button:disabled { cursor: wait; opacity: .65; }
.course-list { display: grid; gap: 12px; }
.course-item { border: 1px solid #e2e8f0; border-radius: 12px; padding: 16px; }
.course-item p { margin: 10px 0 14px; color: #64748b; line-height: 1.5; }
.course-meta { justify-content: flex-start; color: #475569; font-size: 13px; }
.empty-state { border: 1px dashed #cbd5e1; border-radius: 12px; padding: 30px 18px; color: #64748b; text-align: center; }
.success-message, .error-message { margin: 20px 0 0; border-radius: 10px; padding: 12px 14px; }
.success-message { color: #166534; background: #dcfce7; }
.error-message { color: #991b1b; background: #fee2e2; }
@media (max-width: 760px) { .page-shell { padding: 28px 16px 48px; } .page-header, .token-row { align-items: stretch; flex-direction: column; } .content-grid { grid-template-columns: 1fr; } }
"#;

#[derive(Debug, Clone, Deserialize)]
struct Course {
    id: i64,
    title: String,
    description: String,
    target_band: Option<String>,
    duration_months: Option<i32>,
    status: String,
}

#[derive(Debug, Serialize)]
struct CreateCourseRequest {
    title: String,
    description: String,
    target_band: Option<String>,
    duration_months: Option<i32>,
}

fn saved_token() -> String {
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item("auth_token").ok().flatten())
        .unwrap_or_default()
}

fn save_token(token: &str) {
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.set_item("auth_token", token);
    }
}

#[component]
fn TeacherCourseManagement() -> impl IntoView {
    let auth_token = RwSignal::new(saved_token());
    let courses = RwSignal::new(Vec::<Course>::new());
    let title = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let target_band = RwSignal::new(String::new());
    let duration_months = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let error = RwSignal::new(String::new());

    let load_courses = move |_| {
        let token = auth_token.get();
        if token.trim().is_empty() {
            error.set("Enter a teacher access token first.".to_owned());
            return;
        }

        save_token(&token);
        loading.set(true);
        error.set(String::new());
        message.set(String::new());

        spawn_local(async move {
            let result = Request::get(&format!("{API_BASE_URL}/api/teacher/courses"))
                .header("Authorization", &format!("Bearer {token}"))
                .send()
                .await;

            match result {
                Ok(response) if response.ok() => match response.json::<Vec<Course>>().await {
                    Ok(items) => courses.set(items),
                    Err(_) => error.set("The course response could not be read.".to_owned()),
                },
                Ok(response) if response.status() == 401 => {
                    error.set("This token is invalid or has expired.".to_owned())
                }
                Ok(response) if response.status() == 403 => {
                    error.set("This account does not have teacher access.".to_owned())
                }
                Ok(_) | Err(_) => error.set("Could not load courses.".to_owned()),
            }
            loading.set(false);
        });
    };

    let create_course = move |event: SubmitEvent| {
        event.prevent_default();
        let token = auth_token.get();
        let course_title = title.get().trim().to_owned();
        let course_description = description.get().trim().to_owned();
        let band = target_band.get().trim().to_owned();
        let months = duration_months.get().trim().to_owned();

        if token.trim().is_empty() {
            error.set("Enter a teacher access token first.".to_owned());
            return;
        }
        if course_title.is_empty() {
            error.set("A course title is required.".to_owned());
            return;
        }

        let duration = if months.is_empty() {
            None
        } else {
            match months.parse::<i32>() {
                Ok(value) if value > 0 => Some(value),
                _ => {
                    error.set("Duration must be a positive number of months.".to_owned());
                    return;
                }
            }
        };

        let request = CreateCourseRequest {
            title: course_title,
            description: course_description,
            target_band: (!band.is_empty()).then_some(band),
            duration_months: duration,
        };

        saving.set(true);
        error.set(String::new());
        message.set(String::new());
        save_token(&token);

        spawn_local(async move {
            let request_builder = Request::post(&format!("{API_BASE_URL}/api/teacher/courses"))
                .header("Authorization", &format!("Bearer {token}"))
                .json(&request);

            match request_builder {
                Ok(request) => match request.send().await {
                    Ok(response) if response.ok() => match response.json::<Course>().await {
                        Ok(course) => {
                            courses.update(|items| items.insert(0, course));
                            title.set(String::new());
                            description.set(String::new());
                            target_band.set(String::new());
                            duration_months.set(String::new());
                            message.set("Course created as a draft.".to_owned());
                        }
                        Err(_) => {
                            error.set("The created course response could not be read.".to_owned())
                        }
                    },
                    Ok(response) if response.status() == 403 => {
                        error.set("This account does not have teacher access.".to_owned())
                    }
                    Ok(_) | Err(_) => error.set("Could not create the course.".to_owned()),
                },
                Err(_) => error.set("The course request could not be prepared.".to_owned()),
            }
            saving.set(false);
        });
    };

    view! {
        <style>{STYLES}</style>
        <main class="page-shell">
            <header class="page-header">
                <div>
                    <p class="eyebrow">"Teacher workspace"</p>
                    <h1>"Course management"</h1>
                    <p class="subtitle">"Create and review IELTS courses before adding lessons and students."</p>
                </div>
                <span class="status-pill">"MVP"</span>
            </header>

            <section class="access-panel">
                <label for="teacher-token">"Teacher access token"</label>
                <div class="token-row">
                    <input
                        id="teacher-token"
                        type="password"
                        placeholder="Paste a teacher JWT"
                        prop:value=move || auth_token.get()
                        on:input=move |event| auth_token.set(event_target_value(&event))
                    />
                    <button class="secondary-button" on:click=load_courses disabled=move || loading.get()>
                        {move || if loading.get() { "Loading..." } else { "Load courses" }}
                    </button>
                </div>
                <small>"Temporary development access until the web login screen is implemented."</small>
            </section>

            <div class="content-grid">
                <section class="card">
                    <div class="section-heading">
                        <div>
                            <p class="eyebrow">"Course setup"</p>
                            <h2>"Create a course"</h2>
                        </div>
                        <span class="draft-label">"Draft"</span>
                    </div>

                    <form on:submit=create_course class="course-form">
                        <label for="course-title">"Course title"</label>
                        <input id="course-title" placeholder="e.g. IELTS Writing Task 2" prop:value=move || title.get() on:input=move |event| title.set(event_target_value(&event)) />

                        <label for="course-description">"Description"</label>
                        <textarea id="course-description" rows="4" placeholder="Describe the course outcomes and target learners." prop:value=move || description.get() on:input=move |event| description.set(event_target_value(&event))></textarea>

                        <div class="field-row">
                            <div>
                                <label for="target-band">"Target IELTS band"</label>
                                <input id="target-band" inputmode="decimal" placeholder="e.g. 6.5" prop:value=move || target_band.get() on:input=move |event| target_band.set(event_target_value(&event)) />
                            </div>
                            <div>
                                <label for="duration-months">"Duration (months)"</label>
                                <input id="duration-months" inputmode="numeric" placeholder="e.g. 16" prop:value=move || duration_months.get() on:input=move |event| duration_months.set(event_target_value(&event)) />
                            </div>
                        </div>

                        <button class="primary-button" type="submit" disabled=move || saving.get()>
                            {move || if saving.get() { "Saving..." } else { "Create draft course" }}
                        </button>
                    </form>
                </section>

                <section class="card">
                    <div class="section-heading">
                        <div>
                            <p class="eyebrow">"Your courses"</p>
                            <h2>"Course library"</h2>
                        </div>
                        <span class="count-label">{move || courses.get().len()}</span>
                    </div>

                    {move || if courses.get().is_empty() {
                        view! { <div class="empty-state">"No courses loaded yet. Use your teacher token to load the course library."</div> }.into_any()
                    } else {
                        view! {
                            <div class="course-list">
                                {move || courses.get().into_iter().map(|course| {
                                    let course_id = course.id;
                                    let band = course.target_band.clone().unwrap_or_else(|| "Not set".to_owned());
                                    let duration = course.duration_months.map(|months| format!("{months} months")).unwrap_or_else(|| "Flexible duration".to_owned());
                                    view! {
                                        <article class="course-item" data-course-id=course_id>
                                            <div class="course-item-topline">
                                                <h3>{course.title}</h3>
                                                <span class="draft-label">{course.status}</span>
                                            </div>
                                            <p>{course.description}</p>
                                            <div class="course-meta">
                                                <span>{format!("IELTS band: {band}")}</span>
                                                <span>{duration}</span>
                                            </div>
                                        </article>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </section>
            </div>

            <Show when=move || !message.get().is_empty()>
                <p class="success-message">{move || message.get()}</p>
            </Show>
            <Show when=move || !error.get().is_empty()>
                <p class="error-message">{move || error.get()}</p>
            </Show>
        </main>
    }
}

#[component]
fn App() -> impl IntoView {
    view! {
        <TeacherCourseManagement />
    }
}

fn main() {
    mount_to_body(App);
}
