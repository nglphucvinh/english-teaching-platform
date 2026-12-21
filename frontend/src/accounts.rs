use super::*;
use gloo_net::http::RequestBuilder;
use serde_json::{Value, json};

#[derive(Clone, Deserialize)]
struct Account {
    id: i64,
    email: String,
    display_name: String,
    role: String,
    is_active: bool,
    version: i64,
}

#[derive(Deserialize)]
struct Page {
    users: Vec<Account>,
    has_more: bool,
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
        .map_err(|_| "Could not connect. Please try again.")?;
        match response.status() {
            200 | 201 => Ok(response),
            404 => Err("This item is no longer available. Refresh the page."),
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
            403 => Err("You do not have permission for this action."),
            409 => Err(self.conflict),
            507 => {
                Err("Course storage is full. Remove files or wait for pending removals to finish.")
            }
            502 => Err("An external service failed. Please try again."),
            503 => Err("The service is busy. Please try again in a few seconds."),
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

    let select = Callback::new(move |user: Option<Account>| {
        error.set("");
        notice.set("");
        password.set(String::new());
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
            data["password"] = json!(password.get());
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
                    notice.set(if edit.is_some() {
                        "Account updated."
                    } else {
                        "Account created."
                    });
                    query.set(account.email);
                    load.run(false);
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
                            view! {
                                <div class="person" class:chosen=move || selected.get().is_some_and(|(current,_)| current==id)>
                                    <div class="identity"><strong>{user.display_name}</strong><small>{user.email}</small></div>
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
                                <select prop:value=move || role.get() on:change=move |e| role.set(event_target_value(&e))>
                                    <option value="student">"Student"</option>
                                    <option value="teacher">"Teacher"</option>
                                </select>
                            </label>
                            <Show when=move || !editing()>
                                <label>"Password"<input type="password" minlength="8" required autocomplete="new-password" placeholder="At least 8 characters" prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e)) /></label>
                            </Show>
                            <Show when=editing>
                                <label class="toggle"><input type="checkbox" prop:checked=move || active.get() on:change=move |e| active.set(event_target_checked(&e)) />"Active account"</label>
                                <small>"Saving changes signs this user out on all devices."</small>
                            </Show>
                            <button class="primary-button" type="submit">{move || if saving.get() {"Saving…"} else if editing() {"Save changes"} else {"Create account"}}</button>
                        </fieldset>
                    </form>
                    <Show when=move || !error.get().is_empty()><p class="error-message" role="alert">{move || error.get()}</p></Show>
                    <Show when=move || !notice.get().is_empty()><p class="success-message" role="status">{move || notice.get()}</p></Show>
                </section>
            </div>
        </main>
    }
}
