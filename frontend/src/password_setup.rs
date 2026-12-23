use super::*;

pub(super) fn take_token() -> Option<String> {
    let window = web_sys::window()?;
    let hash = window.location().hash().ok()?;
    let token = hash.strip_prefix("#set-password=")?;
    if let Ok(history) = window.history() {
        let _ =
            history.replace_state_with_url(&web_sys::wasm_bindgen::JsValue::NULL, "", Some("/"));
    }
    Some(token.to_owned())
}

#[component]
pub(super) fn PasswordSetup(token: String) -> impl IntoView {
    let password = RwSignal::new(String::new());
    let confirm = RwSignal::new(String::new());
    let saving = RwSignal::new(false);
    let done = RwSignal::new(false);
    let error = RwSignal::new("");
    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        if saving.get() {
            return;
        }
        if password.get() != confirm.get() {
            error.set("Passwords don’t match. Enter the same password twice.");
            return;
        }
        if !(8..=1024).contains(&password.get().len()) {
            error.set("Use at least 8 characters and no more than 1,024 bytes.");
            return;
        }
        let Ok(request) = Request::post(&format!("{API_BASE_URL}/api/auth/set-password"))
            .json(&serde_json::json!({"token": token, "password": password.get()}))
        else {
            error.set("Could not prepare the request. Please try again.");
            return;
        };
        saving.set(true);
        error.set("");
        spawn_local(async move {
            match request.send().await {
                Ok(response) if response.ok() => {
                    password.set(String::new());
                    confirm.set(String::new());
                    done.set(true);
                }
                Ok(response) if response.status() == 400 => error.set(
                    "This link is invalid or has expired. Open your latest email or ask your administrator for a new link.",
                ),
                _ => error.set("Could not save your password. Please try again."),
            }
            saving.set(false);
        });
    };

    view! { <main class="login-page">
        <div class="study-view" aria-hidden="true"></div>
        <section class="login-panel"><div class="login-inner"><Brand />
        <p class="eyebrow">"Teacher account"</p>
        <h1>{move || if done.get() { "Password set" } else { "Set your password" }}</h1>
        <Show when=move || done.get()>
            <p class="subtitle" role="status">"Sign in with the email address that received your invitation and your new password."</p>
            <button class="primary-button" on:click=move |_| {
                clear_token();
                let _ = window().location().replace("/");
            }>"Go to sign in"</button>
        </Show>
        <form class="auth-form" style:display=move || if done.get() {"none"} else {"grid"} on:submit=submit>
            <label for="new-password">"New password"</label>
            <input id="new-password" type="password" required minlength="8" autocomplete="new-password" placeholder="At least 8 characters"
                prop:value=move || password.get() on:input=move |e| password.set(event_target_value(&e)) />
            <label for="confirm-password">"Confirm password"</label>
            <input id="confirm-password" type="password" required minlength="8" autocomplete="new-password"
                prop:value=move || confirm.get() on:input=move |e| confirm.set(event_target_value(&e)) />
            <button class="primary-button" type="submit" disabled=move || saving.get()>{move || if saving.get() {"Saving…"} else {"Set password"}}</button>
            <Show when=move || !error.get().is_empty()><p class="error-message" role="alert">{move || error.get()}</p></Show>
        </form>
    </div></section></main> }
}
