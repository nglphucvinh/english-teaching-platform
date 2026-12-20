use super::*;
use accounts::Api;

#[derive(Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "lowercase")]
enum Profile {
    Teacher {
        biography: String,
        teaching_experience_years: Option<i32>,
        certifications: String,
    },
    Student {
        learning_goals: String,
        target_band: Option<f64>,
        current_band: Option<f64>,
    },
}

#[component]
pub(super) fn ProfilePanel(session: Session, on_logout: Callback<()>) -> impl IntoView {
    let api = Api::new(session.token, on_logout);
    let teacher = session.user.role == "teacher";
    let open = RwSignal::new(false);
    let ready = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let saved = RwSignal::new(false);
    let bio = RwSignal::new(String::new());
    let experience = RwSignal::new(String::new());
    let certifications = RwSignal::new(String::new());
    let goals = RwSignal::new(String::new());
    let target = RwSignal::new(String::new());
    let current = RwSignal::new(String::new());
    let toggle = move |_| {
        open.update(|value| *value = !*value);
        saved.set(false);
        if !open.get() || ready.get() || busy.get() {
            return;
        }
        busy.set(true);
        error.set("");
        spawn_local(async move {
            let request = Request::get(&format!("{API_BASE_URL}/api/profile"));
            let result = api.send::<Profile>(request, None).await;
            if busy.is_disposed() {
                return;
            }
            busy.set(false);
            match result {
                Ok(Profile::Teacher {
                    biography,
                    teaching_experience_years,
                    certifications: certs,
                }) => {
                    bio.set(biography);
                    experience.set(
                        teaching_experience_years
                            .map(|n| n.to_string())
                            .unwrap_or_default(),
                    );
                    certifications.set(certs);
                }
                Ok(Profile::Student {
                    learning_goals,
                    target_band,
                    current_band,
                }) => {
                    goals.set(learning_goals);
                    target.set(target_band.map(|n| n.to_string()).unwrap_or_default());
                    current.set(current_band.map(|n| n.to_string()).unwrap_or_default());
                }
                Err(message) => {
                    error.set(message);
                    return;
                }
            }
            ready.set(true);
        });
    };
    let save = move |event: SubmitEvent| {
        event.prevent_default();
        if busy.get() || !ready.get() {
            return;
        }
        let profile = if teacher {
            Profile::Teacher {
                biography: bio.get(),
                teaching_experience_years: experience.get().parse().ok(),
                certifications: certifications.get(),
            }
        } else {
            Profile::Student {
                learning_goals: goals.get(),
                target_band: target.get().parse().ok(),
                current_band: current.get().parse().ok(),
            }
        };
        busy.set(true);
        error.set("");
        saved.set(false);
        spawn_local(async move {
            let request = Request::put(&format!("{API_BASE_URL}/api/profile"));
            let result = api
                .send::<Profile>(request, Some(serde_json::json!(profile)))
                .await;
            if busy.is_disposed() {
                return;
            }
            busy.set(false);
            match result {
                Ok(_) => saved.set(true),
                Err(message) => error.set(message),
            }
        });
    };
    view! {
        <section class="profile-panel">
            <button class="secondary-button" aria-expanded=move || open.get().to_string() on:click=toggle>
                {move || if open.get() {"Close profile"} else {"My profile"}}
            </button>
            <Show when=move || open.get()>
                <div class="card">
                    <h2>{if teacher {"Teaching profile"} else {"Learning profile"}}</h2>
                    <Show when=move || !ready.get() && busy.get()><p>"Loading profile…"</p></Show>
                    <Show when=move || ready.get()>
                        <form on:submit=save on:input=move |_| saved.set(false)>
                            <fieldset class="account-form" disabled=move || busy.get()>
                                <Show when=move || teacher>
                                    <label>"Biography"<textarea rows="3" maxlength="2000" prop:value=move || bio.get() on:input=move |e| bio.set(event_target_value(&e)) /></label>
                                    <label>"Years of teaching experience"<input type="number" min="0" max="2147483647" step="1" prop:value=move || experience.get() on:input=move |e| experience.set(event_target_value(&e)) /></label>
                                    <label>"Certifications"<textarea rows="2" maxlength="2000" prop:value=move || certifications.get() on:input=move |e| certifications.set(event_target_value(&e)) /></label>
                                </Show>
                                <Show when=move || !teacher>
                                    <label>"Learning goals"<textarea rows="3" maxlength="2000" prop:value=move || goals.get() on:input=move |e| goals.set(event_target_value(&e)) /></label>
                                    <div class="field-row">
                                        <label>"Current IELTS band"<input type="number" min="0" max="9" step="0.5" prop:value=move || current.get() on:input=move |e| current.set(event_target_value(&e)) /></label>
                                        <label>"Target IELTS band"<input type="number" min="0" max="9" step="0.5" prop:value=move || target.get() on:input=move |e| target.set(event_target_value(&e)) /></label>
                                    </div>
                                </Show>
                                <button type="submit" class="primary-button">{move || if busy.get() {"Saving…"} else {"Save profile"}}</button>
                            </fieldset>
                        </form>
                    </Show>
                    <Show when=move || !error.get().is_empty()><p class="error-message" role="alert">{move || error.get()}</p></Show>
                    <Show when=move || saved.get()><p class="success-message" role="status">"Profile saved."</p></Show>
                </div>
            </Show>
        </section>
    }
}
