//! An unaccepted suggestion exists only in this mounted editor.
use super::*;
use ielts_feedback::refinement::Overall;

#[derive(Clone, Default)]
enum State {
    #[default]
    Idle,
    Loading,
    Suggested(String),
    Failed(&'static str),
    Kept,
    Restored,
}

#[component]
pub(super) fn Field(
    desk: Desk,
    id: i64,
    draft: drafts::Draft,
    controls: refinement::Controls,
    message: RwSignal<String>,
    history: RwSignal<Option<Overall>>,
    enabled: bool,
) -> impl IntoView {
    let criteria = controls.criteria;
    let state = RwSignal::new(State::Idle);
    let request = StoredValue::new(0_u64);
    let limited = RwSignal::new(false);
    let reset = move || {
        request.update_value(|n| *n += 1);
        state.set(State::Idle);
    };
    // Covers typed comments, automatic updates, per-criterion undo, appended
    // practice notes and restoring a different revision after a save conflict.
    Effect::new(move |_| {
        criteria.track();
        reset();
    });
    let incomplete = move || criteria.with(|v| v.iter().any(|s| s.trim().is_empty()));
    let loading = move || state.with(|s| matches!(s, State::Loading));
    let suggested = move || state.with(|s| matches!(s, State::Suggested(_)));
    let changed =
        move || history.with(|h| h.as_ref().is_some_and(|h| criteria.with(|c| h.changed(c))));
    let available =
        move || enabled && !limited.get() && !loading() && draft.ready() && !incomplete();
    let generate = move |_| {
        if !available() {
            return;
        }
        let revision = request.get_value();
        let body = json!({"version":draft.version()});
        let url = format!("{}/{id}/overall", desk.url());
        state.set(State::Loading);
        spawn_local(async move {
            let response = desk
                .api
                .with_conflict("This review changed or is no longer available. Reopen it to check.")
                .send::<String>(Request::post(&url), Some(body))
                .await;
            if request.try_get_value() != Some(revision) {
                return;
            }
            state.set(match response {
                Ok(text) => State::Suggested(text),
                Err(accounts::USAGE_LIMIT) => {
                    limited.set(true);
                    State::Idle
                }
                Err(accounts::EXTERNAL_FAILURE | accounts::BUSY) => {
                    State::Failed("Groq couldn’t draft an update. Your feedback is unchanged.")
                }
                Err(reason) => State::Failed(reason),
            });
        });
    };
    let apply = move |_| {
        if let State::Suggested(text) = state.get_untracked() {
            let mut record = history
                .get_untracked()
                .unwrap_or_else(|| Overall::new(&criteria.get_untracked()));
            message.update(|current| record.accept(&criteria.get_untracked(), current, text));
            history.set(Some(record));
            controls.text_changed.run(());
            reset();
        }
    };
    let keep = move |_| {
        history.update(|h| {
            if let Some(h) = h {
                h.acknowledge(&criteria.get_untracked())
            }
        });
        state.set(State::Kept);
    };
    let undo = move |_| {
        if let Some(mut record) = history.get_untracked()
            && let Some(previous) = record.undo()
        {
            history.set(Some(record));
            message.set(previous);
            controls.text_changed.run(());
            reset();
            state.set(State::Restored);
        }
    };
    let edit = move |e| {
        reset();
        controls.text_changed.run(());
        if history.with_untracked(Option::is_some) {
            history.set(Some(Overall::new(&criteria.get_untracked())));
        }
        message.set(event_target_value(&e));
    };
    let helper = move || {
        if !enabled {
            return "";
        }
        if suggested() {
            return "Compare your feedback with the suggestion below.";
        }
        if incomplete() {
            return "Complete all four IELTS comments to get a suggestion.";
        }
        if changed() {
            return "IELTS comments changed. Your overall feedback is unchanged.";
        }
        "Groq uses your four saved IELTS comments to suggest a practice goal."
    };
    view! {
        <div class="overall-feedback">
            <div class="course-actions">
                <label for=format!("speaking-overall-{id}")>{if desk.course.is_none(){"Overall feedback and practice goal"}else{"Overall feedback (required)"}}</label>
                {enabled.then(||view!{
                    <button class="secondary-button overall-generate" type="button" on:click=generate
                        hidden=move||suggested()||limited.get() disabled=move||!available() aria-describedby=format!("overall-hint-{id}")>
                        <Icon name="Suggest" />
                        {move||match state.get(){
                            State::Loading=>"Drafting…",
                            State::Failed(_)=>"Retry",
                            _ if message.with(|m|m.trim().is_empty())=>"Suggest feedback",
                            _=>"Suggest update",
                        }}
                    </button>
                })}
            </div>
            <small id=format!("overall-hint-{id}") hidden=!enabled class:overall-changed=move||enabled&&!suggested()&&changed()>{helper}</small>
            <textarea id=format!("speaking-overall-{id}") aria-describedby=format!("overall-hint-{id}") rows="4" maxlength="5000"
                prop:value=move||message.get() on:input=edit></textarea>
            <div role="status" aria-atomic="true" class="overall-status">{move||match state.get(){
                State::Loading=>"Using the four saved IELTS comments…",
                State::Kept=>"Kept your feedback.",
                State::Restored=>"Previous feedback restored.",
                _=>"",
            }}</div>
            <Show when=move||limited.get()>
                <p class="error-message" role="alert">"Daily suggestion limit reached for this review. Edit manually or reopen after 00:00 UTC."</p>
            </Show>
            <Show when=move||state.with(|s| matches!(s,State::Failed(_)))>
                <p class="error-message" role="alert">{move||if let State::Failed(reason)=state.get(){reason}else{""}}</p>
            </Show>
            <div aria-live="polite">
            <Show when=suggested>
                <div class="overall-suggestion">
                    <strong>"AI suggestion"</strong>
                    <p>{move||if let State::Suggested(text)=state.get(){text}else{String::new()}}</p>
                    <div class="course-actions">
                        <button class="primary-button" type="button" on:click=apply>"Use suggestion"</button>
                        <button class="secondary-button" type="button" on:click=keep>{move||if message.with(|m|m.trim().is_empty()){"Dismiss"}else{"Keep mine"}}</button>
                        <button class="link-button" type="button" on:click=generate disabled=move||!available()>"Try again"</button>
                    </div>
                </div>
            </Show>
            </div>
            <Show when=move||!suggested()&&!loading()&&history.with(|h| h.as_ref().is_some_and(Overall::can_undo))>
                <div class="course-actions refinement-change">
                    <small>"Overall feedback updated"</small>
                    <button class="link-button" type="button" on:click=undo>"Undo overall feedback update"</button>
                </div>
            </Show>
        </div>
    }
}
