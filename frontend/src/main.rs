mod accounts;
mod profile;

use gloo_net::http::Request;
use leptos::{ev::SubmitEvent, prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};

const API_BASE_URL: &str = "http://localhost:3000";
const AUTH_TOKEN_KEY: &str = "auth_token";
const STYLES: &str = r#"
:root { font-family: Inter, system-ui, sans-serif; color: #18212f; background: #f5f7fb; }
* { box-sizing: border-box; } body { margin: 0; } button, input, textarea { font: inherit; }
.page-shell { max-width: 1180px; margin: 0 auto; padding: 48px 24px 72px; }
.auth-shell { min-height: 100vh; display: grid; place-items: center; padding: 24px; }
.auth-card, .card { border: 1px solid #e2e8f0; border-radius: 18px; background: #fff; box-shadow: 0 10px 30px #0f172a0d; }
.auth-card { width: min(100%, 450px); padding: 32px; }
.page-header, .section-heading, .course-item-topline, .course-meta { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.page-header { margin-bottom: 28px; } .eyebrow { margin: 0 0 8px; color: #5b6b82; font-size: 12px; font-weight: 700; letter-spacing: .12em; text-transform: uppercase; }
h1, h2, h3, p { margin-top: 0; } h1 { margin-bottom: 8px; font-size: clamp(32px, 5vw, 52px); letter-spacing: -.04em; }
h2 { margin-bottom: 0; font-size: 22px; } h3 { margin-bottom: 0; font-size: 17px; }
.subtitle { max-width: 620px; margin-bottom: 0; color: #5b6b82; font-size: 16px; } .auth-card .subtitle { margin-bottom: 26px; }
.status-pill, .draft-label, .count-label { border-radius: 999px; padding: 6px 10px; color: #155e75; background: #cffafe; font-size: 12px; font-weight: 700; }
.draft-label { color: #854d0e; background: #fef3c7; } .count-label { min-width: 30px; color: #334155; background: #e2e8f0; text-align: center; }
.auth-form, .course-form { display: grid; gap: 10px; } label { display: block; margin-bottom: 7px; color: #334155; font-size: 13px; font-weight: 700; }
input, textarea { width: 100%; border: 1px solid #cbd5e1; border-radius: 10px; padding: 11px 12px; color: #18212f; background: #fff; outline: none; }
input:focus, textarea:focus { border-color: #0f766e; box-shadow: 0 0 0 3px #14b8a426; } textarea { resize: vertical; }
.field-row { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin-top: 4px; }
.field-error { margin: 6px 0 0; border: 1px solid #fca5a5; border-radius: 8px; padding: 8px 10px; color: #991b1b; background: #fee2e2; font-size: 12px; }
.primary-button, .secondary-button { border: 0; border-radius: 10px; padding: 11px 15px; cursor: pointer; font-weight: 700; }
.primary-button { margin-top: 10px; color: #fff; background: #0f766e; } .secondary-button { color: #0f766e; background: #ccfbf1; }
button:disabled { cursor: wait; opacity: .65; } .content-grid { display: grid; grid-template-columns: minmax(280px, .85fr) minmax(320px, 1.15fr); gap: 24px; }
.card { padding: 24px; } .section-heading { align-items: flex-start; margin-bottom: 24px; } .course-list { display: grid; gap: 12px; }
.course-item { border: 1px solid #e2e8f0; border-radius: 12px; padding: 16px; } .course-item p { margin: 10px 0 14px; color: #64748b; line-height: 1.5; }
.course-meta { justify-content: flex-start; color: #475569; font-size: 13px; } .empty-state { border: 1px dashed #cbd5e1; border-radius: 12px; padding: 30px 18px; color: #64748b; text-align: center; }
.success-message, .error-message { margin: 20px 0 0; border-radius: 10px; padding: 12px 14px; } .success-message { color: #166534; background: #dcfce7; } .error-message { color: #991b1b; background: #fee2e2; }
.user-summary { color: #5b6b82; font-size: 14px; } @media (max-width: 760px) { .page-shell { padding: 28px 16px 48px; } .page-header { align-items: stretch; flex-direction: column; } .content-grid { grid-template-columns: 1fr; } }
.student-grid { display: grid; grid-template-columns: minmax(260px, .8fr) minmax(360px, 1.2fr); gap: 24px; }
.student-course-list { display: grid; gap: 12px; }
.student-course-card { width: 100%; border: 1px solid #e2e8f0; border-radius: 12px; padding: 16px; color: inherit; background: #fff; text-align: left; cursor: pointer; }
.student-course-card:hover, .student-course-card.selected { border-color: #14b8a6; box-shadow: 0 0 0 3px #14b8a41a; }
.student-course-card h3 { margin-bottom: 8px; }
.student-course-card p { margin-bottom: 12px; color: #64748b; line-height: 1.5; }
.lesson-list { display: grid; gap: 10px; margin-top: 20px; }
.lesson-item { display: grid; grid-template-columns: 38px 1fr; gap: 12px; align-items: start; border-top: 1px solid #e2e8f0; padding: 14px 0 4px; }
.lesson-number { display: grid; width: 30px; height: 30px; place-items: center; border-radius: 50%; color: #0f766e; background: #ccfbf1; font-size: 13px; font-weight: 800; }
.lesson-item h3 { margin-bottom: 5px; }
.lesson-item p { margin-bottom: 0; color: #64748b; line-height: 1.5; }
.detail-placeholder { display: grid; min-height: 250px; place-items: center; border: 1px dashed #cbd5e1; border-radius: 12px; padding: 24px; color: #64748b; text-align: center; }
@media (max-width: 760px) { .student-grid { grid-template-columns: 1fr; } }
"#;

#[derive(Debug, Clone, Deserialize)]
struct User {
    email: String,
    display_name: String,
    role: String,
}
#[derive(Debug, Clone, Deserialize)]
struct AuthResponse {
    token: String,
    user: User,
}
#[derive(Debug, Clone)]
struct Session {
    token: String,
    user: User,
}
#[derive(Debug, Serialize)]
struct LoginRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    email: String,
    password: String,
}
#[derive(Debug, Clone, Deserialize)]
struct Course {
    id: i64,
    title: String,
    description: String,
    target_band: Option<String>,
    duration_months: Option<i32>,
    status: String,
    #[serde(default)]
    lesson_count: i64,
}
#[derive(Debug, Clone, Deserialize)]
struct StudentCourseDetail {
    course: Course,
    lessons: Vec<StudentLesson>,
}
#[derive(Debug, Clone, Deserialize)]
struct StudentLesson {
    lesson_number: i32,
    title: String,
    objectives: String,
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
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(AUTH_TOKEN_KEY).ok().flatten())
        .unwrap_or_default()
}
fn save_token(token: &str) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(AUTH_TOKEN_KEY, token);
    }
}
fn clear_token() {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.remove_item(AUTH_TOKEN_KEY);
    }
}

#[component]
fn LoginScreen(on_login: Callback<Session>) -> impl IntoView {
    let registering = RwSignal::new(false);
    let name = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        if loading.get() {
            return;
        }
        let signup = registering.get();
        let display_name = signup.then(|| name.get().trim().to_owned());
        let email_value = email.get().trim().to_owned();
        let password_value = password.get();
        if email_value.is_empty() || password_value.is_empty() {
            error.set("Enter your email and password.".to_owned());
            return;
        }
        loading.set(true);
        error.set(String::new());
        spawn_local(async move {
            let action = if signup { "register" } else { "login" };
            let request =
                Request::post(&format!("{API_BASE_URL}/api/auth/{action}")).json(&LoginRequest {
                    display_name,
                    email: email_value,
                    password: password_value,
                });
            match request {
                Ok(request) => match request.send().await {
                    Ok(response) if response.ok() => match response.json::<AuthResponse>().await {
                        Ok(auth) => {
                            save_token(&auth.token);
                            on_login.run(Session {
                                token: auth.token,
                                user: auth.user,
                            });
                        }
                        Err(_) => error.set("The login response could not be read.".to_owned()),
                    },
                    Ok(response) if response.status() == 409 => {
                        error.set("This email is already registered. Try signing in.".into())
                    }
                    Ok(response) if response.status() == 400 => {
                        error.set("Check your name, email and password.".into())
                    }
                    Ok(response) if response.status() == 401 => {
                        error.set("Incorrect email or password.".to_owned())
                    }
                    Ok(_) | Err(_) => {
                        error.set("Could not connect to the login service.".to_owned())
                    }
                },
                Err(_) => error.set("The login request could not be prepared.".to_owned()),
            }
            loading.set(false);
        });
    };
    view! { <main class="auth-shell"><section class="auth-card">
        <p class="eyebrow">"IELTS learning platform"</p>
        <h1>{move || if registering.get() { "Student signup" } else { "Welcome back" }}</h1>
        <p class="subtitle">{move || if registering.get() { "Create your student account to start learning." } else { "Sign in to continue to your workspace." }}</p>
        <form class="auth-form" on:submit=submit>
            <Show when=move || registering.get()>
                <label for="signup-name">"Display name"</label>
                <input id="signup-name" required maxlength="100" autocomplete="name" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e)) />
            </Show>
            <label for="login-email">"Email"</label><input id="login-email" required maxlength="254" type="email" autocomplete="email" placeholder="you@example.com" prop:value=move || email.get() on:input=move |e| email.set(event_target_value(&e)) />
            <label for="login-password">"Password"</label><input id="login-password" required type="password" minlength=move || if registering.get() { "8" } else { "1" } autocomplete=move || if registering.get() { "new-password" } else { "current-password" } placeholder="At least 8 characters" prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e)) />
            <button class="primary-button" type="submit" disabled=move || loading.get()>{move || match (registering.get(), loading.get()) {
                    (true, true) => "Creating account…", (true, false) => "Create student account",
                    (false, true) => "Signing in…", (false, false) => "Sign in",
                }}</button>
            <button type="button" class="link-button" disabled=move || loading.get() on:click=move |_| {
                registering.update(|v| *v = !*v);
                password.set(String::new());
                error.set(String::new());
            }>{move || if registering.get() { "Back to sign in" } else { "Register as a student" }}</button>
        </form><Show when=move || !error.get().is_empty()><p class="error-message">{move || error.get()}</p></Show>
    </section></main> }
}

#[component]
fn TeacherCourseManagement(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let profile = session.clone();
    let token = session.token;
    let courses = RwSignal::new(Vec::<Course>::new());
    let title = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let target_band = RwSignal::new(String::new());
    let duration_months = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let error = RwSignal::new(String::new());
    let band_error = RwSignal::new(String::new());
    let duration_error = RwSignal::new(String::new());
    let load_courses = {
        let token = token.clone();
        move |_| {
            loading.set(true);
            error.set(String::new());
            let token = token.clone();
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
                        clear_token();
                        on_logout.run(());
                    }
                    Ok(response) if response.status() == 403 => {
                        error.set("This account does not have teacher access.".to_owned())
                    }
                    Ok(_) | Err(_) => error.set("Could not load courses.".to_owned()),
                }
                loading.set(false);
            });
        }
    };
    load_courses(());
    let create_course = {
        let token = token.clone();
        move |event: SubmitEvent| {
            event.prevent_default();
            let course_title = title.get().trim().to_owned();
            let course_description = description.get().trim().to_owned();
            let band = target_band.get().trim().to_owned();
            let months = duration_months.get().trim().to_owned();
            band_error.set(String::new());
            duration_error.set(String::new());
            error.set(String::new());
            message.set(String::new());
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
                        duration_error.set("Enter a whole number greater than 0.".to_owned());
                        return;
                    }
                }
            };
            if !band.is_empty() {
                match band.parse::<f64>() {
                    Ok(value) if (0.0..=9.0).contains(&value) && (value * 2.0).fract() == 0.0 => {}
                    _ => {
                        band_error.set(
                            "Enter a band from 0 to 9 in 0.5 steps (for example, 6.5).".to_owned(),
                        );
                        return;
                    }
                }
            }
            saving.set(true);
            let request = CreateCourseRequest {
                title: course_title,
                description: course_description,
                target_band: (!band.is_empty()).then_some(band),
                duration_months: duration,
            };
            let token = token.clone();
            spawn_local(async move {
                let result = Request::post(&format!("{API_BASE_URL}/api/teacher/courses"))
                    .header("Authorization", &format!("Bearer {token}"))
                    .json(&request);
                match result {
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
                            Err(_) => error
                                .set("The created course response could not be read.".to_owned()),
                        },
                        Ok(response) if response.status() == 401 => {
                            clear_token();
                            on_logout.run(());
                        }
                        Ok(response) if response.status() == 403 => {
                            error.set("This account does not have teacher access.".to_owned())
                        }
                        Ok(_) | Err(_) => error.set("Could not create the course.".to_owned()),
                    },
                    Err(_) => error.set("The course request could not be prepared.".to_owned()),
                }
                saving.set(false);
            });
        }
    };
    view! { <main class="page-shell"><header class="page-header"><div><p class="eyebrow">"Teacher workspace"</p><h1>"Course management"</h1><p class="subtitle">"Create and review IELTS courses before adding lessons and students."</p><p class="user-summary">{format!("Signed in as {}", session.user.email)}</p></div><div><span class="status-pill">"MVP"</span><button class="secondary-button" on:click=move |_| { clear_token(); on_logout.run(()); }>"Sign out"</button></div></header>
        <profile::ProfilePanel session=profile on_logout=on_logout />
        <div class="content-grid"><section class="card"><div class="section-heading"><div><p class="eyebrow">"Course setup"</p><h2>"Create a course"</h2></div><span class="draft-label">"Draft"</span></div>
            <form on:submit=create_course class="course-form"><label for="course-title">"Course title"</label><input id="course-title" placeholder="e.g. IELTS Writing Task 2" prop:value=move || title.get() on:input=move |e| title.set(event_target_value(&e)) />
                <label for="course-description">"Description"</label><textarea id="course-description" rows="4" placeholder="Describe the course outcomes and target learners." prop:value=move || description.get() on:input=move |e| description.set(event_target_value(&e))></textarea>
                <div class="field-row"><div><label for="target-band">"Target IELTS band"</label><input id="target-band" inputmode="decimal" placeholder="e.g. 6.5" prop:value=move || target_band.get() on:input=move |e| target_band.set(event_target_value(&e)) />{move || (!band_error.get().is_empty()).then(|| view! { <p class="field-error" role="alert">{band_error.get()}</p> })}</div><div><label for="duration-months">"Duration (months)"</label><input id="duration-months" inputmode="numeric" placeholder="e.g. 16" prop:value=move || duration_months.get() on:input=move |e| duration_months.set(event_target_value(&e)) />{move || (!duration_error.get().is_empty()).then(|| view! { <p class="field-error" role="alert">{duration_error.get()}</p> })}</div></div>
                <button class="primary-button" type="submit" disabled=move || saving.get()>{move || if saving.get() { "Saving..." } else { "Create draft course" }}</button></form></section>
            <section class="card"><div class="section-heading"><div><p class="eyebrow">"Your courses"</p><h2>"Course library"</h2></div><span class="count-label">{move || courses.get().len()}</span></div>
                {move || if courses.get().is_empty() { view! { <div class="empty-state">"No courses found. Create your first draft course."</div> }.into_any() } else { view! { <div class="course-list">{move || courses.get().into_iter().map(|course| { let band = course.target_band.clone().unwrap_or_else(|| "Not set".to_owned()); let duration = course.duration_months.map(|m| format!("{m} months")).unwrap_or_else(|| "Flexible duration".to_owned()); view! { <article class="course-item" data-course-id=course.id><div class="course-item-topline"><h3>{course.title}</h3><span class="draft-label">{course.status}</span></div><p>{course.description}</p><div class="course-meta"><span>{format!("IELTS band: {band}")}</span><span>{duration}</span></div></article> } }).collect_view()}</div> }.into_any() }}</section></div>
        <Show when=move || !message.get().is_empty()><p class="success-message">{move || message.get()}</p></Show><Show when=move || !error.get().is_empty()><p class="error-message">{move || error.get()}</p></Show>
    </main> }
}

#[component]
fn StudentWorkspace(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let profile = session.clone();
    let token = session.token;
    let courses = RwSignal::new(Vec::<Course>::new());
    let selected_course = RwSignal::new(None::<StudentCourseDetail>);
    let loading = RwSignal::new(true);
    let course_load_succeeded = RwSignal::new(false);
    let detail_loading = RwSignal::new(false);
    let detail_request_id = RwSignal::new(0_u64);
    let error = RwSignal::new(String::new());
    let logout_if_current = {
        let token = token.clone();
        Callback::new(move |_: ()| {
            if saved_token() == token {
                clear_token();
                on_logout.run(());
            }
        })
    };

    {
        let token = token.clone();
        spawn_local(async move {
            let result = Request::get(&format!("{API_BASE_URL}/api/student/courses"))
                .header("Authorization", &format!("Bearer {token}"))
                .send()
                .await;
            match result {
                Ok(response) if response.ok() => match response.json::<Vec<Course>>().await {
                    Ok(items) => {
                        courses.set(items);
                        course_load_succeeded.set(true);
                    }
                    Err(_) => error.set("The course response could not be read.".to_owned()),
                },
                Ok(response) if response.status() == 401 => {
                    logout_if_current.run(());
                }
                Ok(_) | Err(_) => error.set("Could not load your courses.".to_owned()),
            }
            loading.set(false);
        });
    }

    let open_course = Callback::new({
        let token = token.clone();
        move |course_id: i64| {
            let request_id = detail_request_id.get_untracked().wrapping_add(1);
            detail_request_id.set(request_id);
            selected_course.set(None);
            detail_loading.set(true);
            error.set(String::new());
            let token = token.clone();
            let logout_if_current = logout_if_current;
            spawn_local(async move {
                let result =
                    Request::get(&format!("{API_BASE_URL}/api/student/courses/{course_id}"))
                        .header("Authorization", &format!("Bearer {token}"))
                        .send()
                        .await;
                match result {
                    Ok(response) if response.ok() => {
                        match response.json::<StudentCourseDetail>().await {
                            Ok(detail) if detail_request_id.get_untracked() == request_id => {
                                selected_course.set(Some(detail))
                            }
                            Err(_) if detail_request_id.get_untracked() == request_id => {
                                error.set("The lesson response could not be read.".to_owned())
                            }
                            _ => {}
                        }
                    }
                    Ok(response) if response.status() == 401 => {
                        if detail_request_id.get_untracked() == request_id {
                            logout_if_current.run(());
                        }
                    }
                    Ok(response) if response.status() == 404 => {
                        if detail_request_id.get_untracked() == request_id {
                            error.set("You are no longer enrolled in this course.".to_owned())
                        }
                    }
                    Ok(_) | Err(_) if detail_request_id.get_untracked() == request_id => {
                        error.set("Could not load this course.".to_owned())
                    }
                    _ => {}
                }
                if detail_request_id.get_untracked() == request_id {
                    detail_loading.set(false);
                }
            });
        }
    });

    view! { <main class="page-shell">
        <header class="page-header"><div><p class="eyebrow">"Student workspace"</p><h1>"Your learning journey"</h1><p class="subtitle">"Pick up where you left off and work through your published lessons."</p><p class="user-summary">{format!("Signed in as {}", session.user.email)}</p></div><div><span class="status-pill">"IELTS"</span><button class="secondary-button" on:click=move |_| { clear_token(); on_logout.run(()); } >"Sign out"</button></div></header>
        <profile::ProfilePanel session=profile on_logout=on_logout />
        <div class="student-grid">
            <section class="card"><div class="section-heading"><div><p class="eyebrow">"My courses"</p><h2>"Course library"</h2></div><span class="count-label">{move || courses.get().len()}</span></div>
                {move || if loading.get() { view! { <div class="empty-state">"Loading your courses..."</div> }.into_any() } else if !course_load_succeeded.get() { view! { <div class="empty-state">"Your courses could not be loaded. Please try again later."</div> }.into_any() } else if courses.get().is_empty() { view! { <div class="empty-state">"You do not have an active enrollment yet. Your teacher will add your course here."</div> }.into_any() } else { view! { <div class="student-course-list">{move || courses.get().into_iter().map(|course| { let id = course.id; let band = course.target_band.clone().unwrap_or_else(|| "Not set".to_owned()); let duration = course.duration_months.map(|m| format!("{m} months")).unwrap_or_else(|| "Flexible duration".to_owned()); view! { <button class="student-course-card" on:click=move |_| open_course.run(id)><h3>{course.title}</h3><p>{course.description}</p><div class="course-meta"><span>{format!("Band {band}")}</span><span>{duration}</span></div></button> } }).collect_view()}</div> }.into_any() }}
            </section>
            <section class="card"><div class="section-heading"><div><p class="eyebrow">"Course overview"</p><h2>{move || selected_course.get().map(|detail| detail.course.title).unwrap_or_else(|| "Select a course".to_owned())}</h2></div></div>
                {move || if detail_loading.get() { view! { <div class="detail-placeholder">"Loading lessons..."</div> }.into_any() } else if let Some(detail) = selected_course.get() { view! { <div><p class="subtitle">{detail.course.description}</p><div class="course-meta"><span>{format!("{} published lessons", detail.course.lesson_count)}</span><span>{format!("Status: {}", detail.course.status)}</span></div>{if detail.lessons.is_empty() { view! { <div class="empty-state" style="margin-top:20px;">"Your teacher has not published any lessons yet."</div> }.into_any() } else { view! { <div class="lesson-list">{detail.lessons.into_iter().map(|lesson| view! { <article class="lesson-item"><span class="lesson-number">{lesson.lesson_number}</span><div><h3>{lesson.title}</h3><p>{lesson.objectives}</p></div></article> }).collect_view()}</div> }.into_any() }}</div> }.into_any() } else { view! { <div class="detail-placeholder">"Choose a course to see its lesson sequence and objectives."</div> }.into_any() }}
            </section>
        </div>
        <Show when=move || !error.get().is_empty()><p class="error-message">{move || error.get()}</p></Show>
    </main> }
}

#[component]
fn UnsupportedRole(session: Session, on_logout: Callback<()>) -> impl IntoView {
    view! { <main class="auth-shell"><section class="auth-card"><p class="eyebrow">"Signed in"</p><h1>{format!("Hello, {}", session.user.display_name)}</h1><p class="subtitle">{format!("The {} workspace is coming next in the MVP.", session.user.role)}</p><button class="secondary-button" on:click=move |_| { clear_token(); on_logout.run(()); }>"Sign out"</button></section></main> }
}

#[component]
fn App() -> impl IntoView {
    let session = RwSignal::new(None::<Session>);
    let initial_token = saved_token();
    let checking_session = RwSignal::new(!initial_token.is_empty());
    if !initial_token.is_empty() {
        spawn_local(async move {
            let result = Request::get(&format!("{API_BASE_URL}/api/auth/me"))
                .header("Authorization", &format!("Bearer {initial_token}"))
                .send()
                .await;
            match result {
                Ok(response) if response.ok() => {
                    if let Ok(user) = response.json::<User>().await {
                        session.set(Some(Session {
                            token: initial_token,
                            user,
                        }));
                    } else {
                        clear_token();
                    }
                }
                _ => clear_token(),
            }
            checking_session.set(false);
        });
    }
    let on_login = Callback::new(move |new_session: Session| session.set(Some(new_session)));
    let on_logout = Callback::new(move |_: ()| session.set(None));
    view! { <style>{STYLES}</style><style>{include_str!("accounts.css")}</style>{move || if checking_session.get() { view! { <main class="auth-shell"><p>"Checking your session..."</p></main> }.into_any() } else if let Some(current) = session.get() { if current.user.role == "teacher" { view! { <TeacherCourseManagement session=current on_logout=on_logout /> }.into_any() } else if current.user.role == "student" { view! { <StudentWorkspace session=current on_logout=on_logout /> }.into_any() } else if current.user.role == "admin" { view! { <accounts::AdminWorkspace session=current on_logout=on_logout /> }.into_any() } else { view! { <UnsupportedRole session=current on_logout=on_logout /> }.into_any() } } else { view! { <LoginScreen on_login=on_login /> }.into_any() }} }
}

fn main() {
    mount_to_body(App);
}
