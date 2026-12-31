use super::*;
use gloo_net::http::RequestBuilder;
use serde_json::{Value, json};

pub(super) const DISCONNECTED: &str = "Could not connect. Please try again.";
pub(super) const BUSY: &str = "The service is busy. Please try again in a few seconds.";
pub(super) const USAGE_LIMIT: &str = "The service is busy or its usage limit was reached.";
pub(super) const EXTERNAL_FAILURE: &str = "An external service failed. Please try again.";
pub(super) const UNAVAILABLE: &str = "This item is no longer available. Refresh the page.";
pub(super) const FORBIDDEN: &str = "You do not have permission for this action.";

#[derive(Clone, Deserialize)]
struct Account {
    id: i64,
    email: String,
    display_name: String,
    role: String,
    is_active: bool,
    version: i64,
    #[serde(default)]
    needs_password: bool,
    invitation_sent: Option<bool>,
}

#[derive(Deserialize)]
struct Page {
    users: Vec<Account>,
    has_more: bool,
    #[serde(default)]
    teacher_invitations: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Api {
    token: StoredValue<String>,
    on_logout: Callback<()>,
    conflict: &'static str,
    validation: &'static str,
}

pub(super) enum Payload {
    Json(Value),
    File(web_sys::File),
}

impl Api {
    pub(super) fn new(token: String, on_logout: Callback<()>, conflict: &'static str) -> Self {
        Self {
            token: StoredValue::new(token),
            on_logout,
            conflict,
            validation: "Check your entries and try again.",
        }
    }

    pub(super) fn with_conflict(self, conflict: &'static str) -> Self {
        Self { conflict, ..self }
    }

    pub(super) fn with_validation(self, validation: &'static str) -> Self {
        Self { validation, ..self }
    }

    pub(super) async fn send<T: serde::de::DeserializeOwned>(
        self,
        request: RequestBuilder,
        data: Option<Value>,
    ) -> Result<T, &'static str> {
        self.fetch(request, data.map(Payload::Json))
            .await?
            .json()
            .await
            .map_err(|_| "Could not read the response.")
    }

    pub(super) async fn fetch(
        self,
        request: RequestBuilder,
        data: Option<Payload>,
    ) -> Result<gloo_net::http::Response, &'static str> {
        let token = self.token.get_value();
        let request = request.header("Authorization", &format!("Bearer {token}"));
        let file_upload = matches!(data, Some(Payload::File(_)));
        let response = match data {
            Some(Payload::File(file)) => {
                request
                    .body(file)
                    .map_err(|_| "Choose a file first.")?
                    .send()
                    .await
            }
            Some(Payload::Json(data)) => {
                request
                    .json(&data)
                    .map_err(|_| "Check the form values.")?
                    .send()
                    .await
            }
            None => request.send().await,
        }
        .map_err(|_| DISCONNECTED)?;
        match response.status() {
            200 | 201 => Ok(response),
            404 => Err(UNAVAILABLE),
            410 => Err(drafts::EXPIRED),
            412 => Err(drafts::CONFLICT),
            408 => Err("The upload timed out. Try again."),
            413 if file_upload => Err("Choose a file no larger than 200 MiB."),
            413 => Err("This form is too large. Shorten the content and try again."),
            415 => Err("Choose a supported file with a matching extension and a simple filename."),
            400 => Err("Check your entries and try again."),
            422 => Err(self.validation),
            401 => {
                if !self.token.is_disposed() {
                    if saved_token() == token {
                        clear_token();
                    }
                    self.on_logout.run(());
                }
                Err("Please sign in again.")
            }
            403 => Err(FORBIDDEN),
            409 => Err(self.conflict),
            507 => {
                Err("Course storage is full. Remove files or wait for pending removals to finish.")
            }
            429 => Err(USAGE_LIMIT),
            502 => Err(EXTERNAL_FAILURE),
            503 => Err(BUSY),
            _ => Err("The request failed. Please try again."),
        }
    }
}

#[component]
pub(super) fn AdminWorkspace(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let api = Api::new(
        session.token,
        on_logout,
        "This email is taken or the account has changed. Search again to refresh.",
    );
    let users = RwSignal::new(Vec::<Account>::new());
    let more = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let applied = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new("");
    let saving = RwSignal::new(false);
    let busy = move || loading.get() || saving.get();
    let error = RwSignal::new("");
    let notice = RwSignal::new("");
    let selected = RwSignal::new(None::<(i64, i64)>);
    let name = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let role = RwSignal::new("student".to_owned());
    let active = RwSignal::new(true);
    let editing = move || selected.get().is_some();
    let invitations = RwSignal::new(false);
    let pending = RwSignal::new(false);
    let inviting = move || !editing() && invitations.get() && role.get() == "teacher";

    let select = Callback::new(move |user: Option<Account>| {
        error.set("");
        notice.set("");
        password.set(String::new());
        pending.set(user.as_ref().is_some_and(|u| u.needs_password));
        selected.set(user.as_ref().map(|u| (u.id, u.version)));
        name.set(
            user.as_ref()
                .map(|u| u.display_name.clone())
                .unwrap_or_default(),
        );
        email.set(user.as_ref().map(|u| u.email.clone()).unwrap_or_default());
        active.set(user.as_ref().is_none_or(|u| u.is_active));
        role.set(user.map(|u| u.role).unwrap_or_else(|| "student".to_owned()));
    });
    let load = Callback::new(move |append: bool| {
        if loading.get_untracked() {
            return;
        }
        loading.set(true);
        load_error.set("");
        let after = if append {
            users.with_untracked(|rows| rows.last().map_or(0, |u| u.id))
        } else {
            users.set(vec![]);
            more.set(false);
            applied.set(query.get_untracked().trim().to_owned());
            0
        };
        let search = applied.get_untracked();
        spawn_local(async move {
            let request = Request::get(&format!("{API_BASE_URL}/api/admin/users"))
                .query([("q", search), ("after", after.to_string())]);
            let result = api.send::<Page>(request, None).await;
            if loading.is_disposed() {
                return;
            }
            match result {
                Ok(page) => {
                    users.update(|rows| rows.extend(page.users));
                    more.set(page.has_more);
                    invitations.set(page.teacher_invitations);
                }
                Err(message) => load_error.set(message),
            }
            loading.set(false);
        });
    });
    load.run(false);
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        if busy() {
            return;
        }
        let mut data = json!({"display_name":name.get(), "email":email.get(), "role":role.get()});
        let edit = selected.get();
        let url = format!("{API_BASE_URL}/api/admin/users");
        let request = if let Some((id, version)) = edit {
            data["version"] = json!(version);
            data["is_active"] = json!(active.get());
            Request::put(&format!("{url}/{id}"))
        } else {
            if !inviting() {
                data["password"] = json!(password.get());
            }
            Request::post(&url)
        };
        saving.set(true);
        error.set("");
        notice.set("");
        spawn_local(async move {
            let result = api.send::<Account>(request, Some(data)).await;
            if saving.is_disposed() {
                return;
            }
            saving.set(false);
            match result {
                Ok(account) => {
                    select.run(None);
                    match account.invitation_sent {
                        Some(true) => notice.set("Teacher account created. Password setup email sent."),
                        Some(false) => error.set("Account created, but the email could not be sent. Check the address and choose Resend link in the directory."),
                        None if edit.is_some() && account.needs_password && account.is_active =>
                            notice.set("Account updated. Choose Resend link to send a new invitation."),
                        None if edit.is_some() => notice.set("Account updated."),
                        None => notice.set("Account created."),
                    }
                    query.set(account.email);
                    load.run(false);
                }
                Err(message) => error.set(message),
            }
        });
    };

    let resend = move |id: i64, version: i64| {
        if busy() {
            return;
        }
        saving.set(true);
        error.set("");
        notice.set("");
        spawn_local(async move {
            let request = Request::post(&format!("{API_BASE_URL}/api/admin/users/{id}/invitation"));
            let result = api
                .with_conflict("This invitation is no longer current. Refresh the directory.")
                .send::<bool>(request, Some(json!({"version":version})))
                .await;
            if saving.is_disposed() {
                return;
            }
            saving.set(false);
            match result {
                Ok(_) => {
                    notice.set("New password setup email sent. The previous link has expired.")
                }
                Err(message) => error.set(message),
            }
        });
    };

    view! {
        <main class="page-shell">
            <header class="page-header">
                <div>
                    <p class="eyebrow">"Admin workspace"</p>
                    <h1>"User accounts"</h1>
                    <p class="subtitle">{format!("Signed in as {}", session.user.email)}</p>
                </div>
                <button class="secondary-button" on:click=move |_| { clear_token(); on_logout.run(()); }>"Sign out"</button>
            </header>
            <communication::Moderation api=api />
            <calendar::CalendarPanel api=api manager=true />
            <curricula::Panel api=api />
            <enrollments::AdminEnrollments api=api />
            <div class="account-grid">
                <section class="card">
                    <div class="section-heading">
                        <h2>"Directory"</h2>
                        <button class="link-button" disabled=busy on:click=move |_| { query.set(String::new()); load.run(false); }>"Show all"</button>
                    </div>
                    <form class="search-bar" on:submit=move |ev| { ev.prevent_default(); if !busy() { load.run(false); } }>
                        <input type="search" aria-label="Search by name or email" placeholder="Name or email" maxlength="100" disabled=busy
                            prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e)) />
                        <button type="submit" class="secondary-button" disabled=busy>"Search"</button>
                    </form>
                    <div class="directory">
                        <For each=move || users.get() key=|u| (u.id,u.version) children=move |user| {
                            let editable = user.role != "admin";
                            let id = user.id;
                            let row = user.clone();
                            let version = user.version;
                            let can_resend = user.needs_password && user.is_active;
                            view! {
                                <div class="person" class:chosen=move || selected.get().is_some_and(|(current,_)| current==id)>
                                    <div class="identity"><strong>{user.display_name}</strong><small>{user.email}</small>
                                        {user.needs_password.then(|| view! { <small>"Awaiting password setup"</small> })}
                                        <Show when=move || can_resend && invitations.get() && !editing()>
                                            <button class="link-button resend-link" disabled=busy on:click=move |_| resend(id, version)>"Resend link"</button>
                                        </Show>
                                    </div>
                                    <span class="role-name">{user.role}</span>
                                    <span class=if user.is_active { "status-pill" } else { "draft-label" }>{if user.is_active {"Active"} else {"Inactive"}}</span>
                                    {editable.then(|| view! {
                                        <button class="link-button" disabled=busy on:click=move |_| select.run(Some(row.clone()))>"Edit"</button>
                                    })}
                                </div>
                            }
                        }/>
                    </div>
                    <Show when=move || loading.get()><p role="status">"Loading accounts…"</p></Show>
                    <Show when=move || !load_error.get().is_empty()><p role="alert" class="error-message">{move || load_error.get()}</p></Show>
                    <Show when=move || !loading.get() && users.with(Vec::is_empty) && load_error.get().is_empty()>
                        <p class="empty-state">"No matching accounts."</p>
                    </Show>
                    <Show when=move || more.get()>
                        <button class="secondary-button" disabled=busy on:click=move |_| load.run(true)>"Load more"</button>
                    </Show>
                </section>
                <section class="card">
                    <div class="section-heading">
                        <h2>{move || if editing() {"Edit account"} else {"New account"}}</h2>
                        <Show when=editing>
                            <button class="link-button" disabled=busy on:click=move |_| select.run(None)>"Cancel"</button>
                        </Show>
                    </div>
                    <form on:submit=submit>
                        <fieldset class="account-form" disabled=busy>
                            <label>"Display name"<input required maxlength="100" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e)) /></label>
                            <label>"Email"<input type="email" required maxlength="254" autocomplete="off" prop:value=move || email.get() on:input=move |e| email.set(event_target_value(&e)) /></label>
                            <label>"Role"
                                <select disabled=move || pending.get() prop:value=move || role.get() on:change=move |e| role.set(event_target_value(&e))>
                                    <option value="student">"Student"</option>
                                    <option value="teacher">"Teacher"</option>
                                </select>
                            </label>
                            <Show when=inviting>
                                <small>"We’ll email the teacher a one-time link to set their password. It expires in 24 hours."</small>
                            </Show>
                            <Show when=move || !editing() && !inviting()>
                                <Show when=move || role.get() == "teacher">
                                    <small>"Email invitations are off. Set the teacher’s password here."</small>
                                </Show>
                                <label>"Password"<input type="password" minlength="8" required autocomplete="new-password" placeholder="At least 8 characters" prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e)) /></label>
                            </Show>
                            <Show when=editing>
                                <label class="toggle"><input type="checkbox" prop:checked=move || active.get() on:change=move |e| active.set(event_target_checked(&e)) />"Active account"</label>
                                <small>{move || if pending.get() {"Saving cancels the current link. You can resend it after saving."} else {"Saving changes signs this user out on all devices."}}</small>
                            </Show>
                            <button class="primary-button" type="submit">{move || if saving.get() {"Saving…"} else if editing() {"Save changes"} else if inviting() {"Create and email teacher"} else {"Create account"}}</button>
                        </fieldset>
                    </form>
                    <Show when=move || !error.get().is_empty()><p class="error-message" role="alert">{move || error.get()}</p></Show>
                    <Show when=move || !notice.get().is_empty()><p class="success-message" role="status">{move || notice.get()}</p></Show>
                </section>
            </div>
        </main>
    }
}
