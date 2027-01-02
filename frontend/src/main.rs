mod accounts;
mod assessments;
mod assignments;
mod attendance;
mod calendar;
mod communication;
mod courses;
mod curricula;
mod dashboard;
mod drafts;
mod enrollments;
mod feedback;
mod lessons;
mod library;
use courses::TeacherCourseManagement;
mod password_setup;
mod profile;
mod progress;
mod workspace;
use workspace::{Brand, CourseSections, CourseSummary, Library, Navigation, Page, Workspace};

use gloo_net::http::Request;
use leptos::{ev::SubmitEvent, prelude::*, task::spawn_local};
use serde::{Deserialize, Serialize};

const API_BASE_URL: &str = if option_env!("PLATFORM_SAME_ORIGIN").is_some() {
    ""
} else {
    "http://localhost:3000"
};
fn workspace_url(course: Option<i64>) -> String {
    match course {
        Some(id) => format!("{API_BASE_URL}/api/courses/{id}"),
        None => format!("{API_BASE_URL}/api/tools"),
    }
}

const AUTH_TOKEN_KEY: &str = "auth_token";
const STYLES: &str = include_str!("base.css");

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
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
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
    lessons: Vec<lessons::Lesson>,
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
    let reveal = RwSignal::new(false);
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
    view! { <main class="login-page">
        <div class="study-view" aria-hidden="true"></div>
        <section class="login-panel"><div class="login-inner">
        <Brand />
        <h1>{move || if registering.get() { "Create your account" } else { "Welcome back" }}</h1>
        <p class="subtitle">{move || if registering.get() { "Register as a student to join your teacher’s courses." } else { "Sign in to access your courses, calendar and messages." }}</p>
        <form class="auth-form" on:submit=submit>
            <Show when=move || registering.get()>
                <label for="signup-name">"Display name"</label>
                <input id="signup-name" required maxlength="100" autocomplete="name" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e)) />
            </Show>
            <label for="login-email">"Email"</label><input id="login-email" required maxlength="254" type="email" autocomplete="email" placeholder="you@example.com" prop:value=move || email.get() on:input=move |e| email.set(event_target_value(&e)) />
            <label for="login-password">"Password"</label><div class="password-control"><input id="login-password" required type=move || if reveal.get() {"text"} else {"password"} minlength=move || if registering.get() { "8" } else { "1" } autocomplete=move || if registering.get() { "new-password" } else { "current-password" } placeholder=move || if registering.get() {"At least 8 characters"} else {"Enter your password"} prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e)) />
                <button type="button" class="link-button" aria-controls="login-password" on:click=move |_| reveal.update(|value| *value = !*value)>
                    {move || if reveal.get() {"Hide"} else {"Show"}}
                </button>
            </div>
            <button class="primary-button" type="submit" disabled=move || loading.get()>{move || match (registering.get(), loading.get()) {
                    (true, true) => "Creating account…", (true, false) => "Create student account",
                    (false, true) => "Signing in…", (false, false) => "Sign in",
                }}</button>
            <div class="signup-link">{move || if registering.get() {"Already registered?"} else {"New here?"}}
            <button type="button" class="link-button" disabled=move || loading.get() on:click=move |_| {
                registering.update(|v| *v = !*v);
                reveal.set(false);
                password.set(String::new());
                error.set(String::new());
            }>{move || if registering.get() { "Back to sign in" } else { "Register as a student" }}</button></div>
        </form><Show when=move || !error.get().is_empty()><p class="error-message" role="alert">{move || error.get()}</p></Show>
    </div></section></main> }
}

#[component]
fn StudentWorkspace(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let files = accounts::Api::new(session.token.clone(), on_logout, "Refresh the course.");
    let nav = Navigation::new();
    let token = session.token.clone();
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
            let result = match result {
                Ok(response) if response.ok() => response
                    .json::<Vec<Course>>()
                    .await
                    .map_err(|_| "The course response could not be read."),
                Ok(response) if response.status() == 401 => {
                    logout_if_current.try_run(());
                    return;
                }
                Ok(_) | Err(_) => Err("Could not load your courses."),
            };
            if loading.is_disposed() {
                return;
            }
            match result {
                Ok(items) => {
                    courses.set(items);
                    course_load_succeeded.set(true);
                }
                Err(message) => error.set(message.to_owned()),
            }
            loading.set(false);
        });
    }

    let open_course = Callback::new({
        let token = token.clone();
        move |(course_id, section): (i64, &'static str)| {
            if nav.course.get_untracked() != Some(course_id) && !drafts::can_leave() {
                return;
            }
            nav.open(course_id, section);
            // Recheck enrollment on every open. Keep the same course's work mounted
            // during the request so refreshing its lessons doesn't clear draft answers.
            if selected_course.with_untracked(|detail| {
                detail
                    .as_ref()
                    .is_some_and(|current| current.course.id != course_id)
            }) {
                selected_course.set(None);
            }
            let request_id = detail_request_id.get_untracked().wrapping_add(1);
            detail_request_id.set(request_id);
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
                if detail_request_id.is_disposed() {
                    return;
                }
                match result {
                    Ok(response) if response.ok() => {
                        match response.json::<StudentCourseDetail>().await {
                            Ok(detail)
                                if detail_request_id.try_get_untracked() == Some(request_id) =>
                            {
                                selected_course.set(Some(detail))
                            }
                            Err(_) if detail_request_id.try_get_untracked() == Some(request_id) => {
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
                            selected_course.set(None);
                            courses.update(|items| items.retain(|course| course.id != course_id));
                            error.set("This course is no longer available.".to_owned())
                        }
                    }
                    Ok(response)
                        if response.status() == 503
                            && detail_request_id.get_untracked() == request_id =>
                    {
                        error.set(
                            "This course is busy. Please try again in a few seconds.".to_owned(),
                        )
                    }
                    Ok(_) | Err(_) if detail_request_id.try_get_untracked() == Some(request_id) => {
                        error.set("Could not load this course.".to_owned())
                    }
                    _ => {}
                }
                if detail_request_id.try_get_untracked() == Some(request_id) {
                    detail_loading.set(false);
                }
            });
        }
    });

    view! {
        <Workspace nav=nav session=session api=files on_logout=on_logout open=open_course>
            <div hidden=move ||nav.page.get()!=Page::Courses>
                <Show when=move ||loading.get()><p role="status">"Loading your courses…"</p></Show>
                <Show when=move ||course_load_succeeded.get()>
                    <Library courses=Signal::from(courses) teacher=false open=open_course />
                </Show>
            </div>
            <div hidden=move ||nav.page.get()!=Page::Course>
                <Show when=move ||detail_loading.get()><p role="status">"Loading lessons…"</p></Show>
                <div hidden=move ||detail_loading.get() || !error.get().is_empty()>
                    <For each=move || selected_course.with(|detail|detail.as_ref().map(|d|d.course.clone()))
                        key=|course|(course.id,course.status.clone())
                        children=move |course|view!{
                            <section class="card course-detail">
                                {move || selected_course.with(|detail|detail.as_ref().map(|d|view!{
                                    <h1 class="detail-heading"><CourseSummary course=d.course.clone() teacher=false /></h1>
                                    <p class="description">{d.course.description.clone()}</p>
                                }))}
                                <CourseSections api=files nav=nav course=course teacher=false>
                                    {move || selected_course.get().map(|detail|view!{
                                        <StudentLessons api=files lessons=detail.lessons />
                                    })}
                                </CourseSections>
                            </section>
                        } />
                </div>
            </div>
            <Show when=move || !error.get().is_empty()><p role="alert" class="error-message">{move || error.get()}</p></Show>
        </Workspace>
    }
}

#[component]
fn StudentLessons(api: accounts::Api, lessons: Vec<lessons::Lesson>) -> impl IntoView {
    if lessons.is_empty() {
        return view!{<p class="empty-state">"Your teacher has not published any lessons yet."</p>}.into_any();
    }
    view!{
        <div class="lesson-list">
            {lessons.into_iter().map(|lesson|view!{
                <details class="lesson-item">
                    <summary><span class="lesson-number">{lesson.lesson_number}</span>{lesson.title}</summary>
                    <div class="lesson-content">
                        <p>{lesson.objectives}</p>
                        <p>{lesson.instructions}</p>
                        {lesson.resources.into_iter().map(|data|view!{<library::Material data=data />}).collect_view()}
                        {lesson.materials.into_iter().map(|file|view!{<lessons::Download api=api file=file />}).collect_view()}
                    </div>
                </details>
            }).collect_view()}
        </div>
    }.into_any()
}

#[component]
fn UnsupportedRole(session: Session, on_logout: Callback<()>) -> impl IntoView {
    view! { <main class="auth-shell"><section class="auth-card"><p class="eyebrow">"Signed in"</p><h1>{format!("Hello, {}", session.user.display_name)}</h1><p class="subtitle">{format!("The {} workspace is coming next in the MVP.", session.user.role)}</p><button class="secondary-button" on:click=move |_| { clear_token(); on_logout.run(()); }>"Sign out"</button></section></main> }
}

#[component]
fn App() -> impl IntoView {
    if let Some(token) = password_setup::take_token() {
        return view! {
            <style>{STYLES}</style>
            <style>{include_str!("accounts.css")}</style>
            <style>{include_str!("workspace.css")}</style>
            <password_setup::PasswordSetup token=token />
        }
        .into_any();
    }
    let session = RwSignal::new(None::<Session>);
    // A login or logout in another tab must remove this account's private forms.
    let listener =
        leptos::leptos_dom::helpers::window_event_listener_untyped("storage", move |_| {
            if session.with_untracked(|current| {
                current.as_ref().is_some_and(|s| s.token != saved_token())
            }) {
                session.set(None);
            }
        });
    on_cleanup(move || listener.remove());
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
                    if let Ok(user) = response.json::<User>().await
                        && initial_token == saved_token()
                    {
                        session.set(Some(Session {
                            token: initial_token,
                            user,
                        }));
                    }
                }
                Ok(response) if response.status() == 401 && initial_token == saved_token() => {
                    clear_token()
                }
                _ => (),
            }
            checking_session.set(false);
        });
    }
    let on_login = Callback::new(move |new_session: Session| session.set(Some(new_session)));
    let on_logout = Callback::new(move |_: ()| session.set(None));
    view! {
        <style>{STYLES}</style>
        <style>{include_str!("accounts.css")}</style>
        <style>{include_str!("courses.css")}</style>
        <style>{include_str!("curricula.css")}</style>
        <style>{include_str!("lessons.css")}</style>
        <style>{include_str!("assignments.css")}</style>
        <style>{include_str!("transcriber.css")}</style>
        <style>{include_str!("part_one.css")}</style>
        <style>{include_str!("assessments.css")}</style>
        <style>{include_str!("practice.css")}</style>
        <style>{include_str!("library.css")}</style>
        <style>{include_str!("feedback.css")}</style>
        <style>{include_str!("calendar.css")}</style>
        <style>{include_str!("progress.css")}</style>
        <style>{include_str!("communication.css")}</style>
        <style>{include_str!("workspace.css")}</style>
        {move || if checking_session.get() {
            view! { <main class="auth-shell"><p role="status">"Checking your session…"</p></main> }.into_any()
        } else if let Some(current) = session.get() {
            match current.user.role.as_str() {
                "teacher" => view! { <TeacherCourseManagement session=current on_logout=on_logout /> }.into_any(),
                "student" => view! { <StudentWorkspace session=current on_logout=on_logout /> }.into_any(),
                "admin" => view! { <accounts::AdminWorkspace session=current on_logout=on_logout /> }.into_any(),
                _ => view! { <UnsupportedRole session=current on_logout=on_logout /> }.into_any(),
            }
        } else {
            view! { <LoginScreen on_login=on_login /> }.into_any()
        }}
    }.into_any()
}

fn main() {
    mount_to_body(App);
}
