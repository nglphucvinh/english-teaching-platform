use super::*;
use accounts::Api;
use leptos::leptos_dom::helpers::window_event_listener_untyped;
use serde_json::{Value, json};
use std::time::Duration;

pub(super) const CONFLICT: &str =
    "A different draft was saved. Copy any edits you want to keep before loading the saved draft.";
pub(super) const CLOSED: &str = "This work is closed. Reopen it to check its status.";
pub(super) const EXPIRED: &str = "Time has expired. This attempt is closed.";

#[derive(Deserialize)]
struct Saved {
    version: i64,
    saved_at: i64,
    content: Value,
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Loading,
    Ready,
    Restored,
    Pending,
    Saving,
    Failed(&'static str),
    Conflict,
    Closed(&'static str),
}

#[derive(Clone, Copy)]
pub(super) struct Draft {
    api: Api,
    url: StoredValue<String>,
    status: RwSignal<Status>,
    version: RwSignal<i64>,
    last: RwSignal<Option<i64>>,
    // Keep unsent changes in this mounted form only. Never persist text in browser storage.
    current: StoredValue<Value>,
    accepted: StoredValue<Value>,
    in_flight: StoredValue<Option<Value>>,
    restore: Callback<Value>,
    loaded: RwSignal<bool>,
}

impl Draft {
    pub fn connect(
        api: Api,
        course: impl Into<Option<i64>>,
        path: String,
        enabled: bool,
        read: impl Fn() -> Value + 'static,
        restore: impl Fn(Value) + Send + Sync + 'static,
    ) -> Self {
        let initial = untrack(&read);
        let draft = Self {
            api: api.with_conflict(CLOSED),
            url: StoredValue::new(format!("{}/drafts/{path}", workspace_url(course.into()))),
            status: RwSignal::new(Status::Loading),
            version: RwSignal::new(0),
            last: RwSignal::new(None),
            current: StoredValue::new(initial.clone()),
            accepted: StoredValue::new(initial),
            in_flight: StoredValue::new(None),
            restore: Callback::new(restore),
            loaded: RwSignal::new(false),
        };
        if !enabled {
            return draft;
        }
        draft.load();
        Effect::new(move |_| {
            if draft.loaded.get() {
                draft.current.set_value(read());
                if matches!(
                    draft.status.get_untracked(),
                    Status::Ready | Status::Restored | Status::Pending
                ) {
                    draft.schedule();
                }
            }
        });
        let online = window_event_listener_untyped("online", move |_| draft.retry());
        let visible = window_event_listener_untyped("visibilitychange", move |_| {
            if !document().hidden() {
                draft.retry();
            } else if draft.status.get_untracked() == Status::Pending {
                draft.save();
            }
        });
        let leaving = window_event_listener_untyped("beforeunload", move |e| {
            if draft.dirty() {
                e.prevent_default();
            }
        });
        on_cleanup(move || {
            online.remove();
            visible.remove();
            leaving.remove();
        });
        draft
    }

    fn dirty(self) -> bool {
        self.current
            .with_value(|current| self.accepted.with_value(|saved| current != saved))
            || self.in_flight.with_value(Option::is_some)
    }

    pub fn editable(self) -> bool {
        self.loaded.get() && !matches!(self.status.get(), Status::Closed(_) | Status::Loading)
    }

    pub fn ready(self) -> bool {
        matches!(self.status.get(), Status::Ready | Status::Restored)
    }

    pub fn version(self) -> i64 {
        self.version.get_untracked()
    }

    fn load(self) {
        self.status.set(Status::Loading);
        self.in_flight.set_value(None);
        spawn_local(async move {
            let response = self
                .api
                .send::<Option<Saved>>(Request::get(&self.url.get_value()), None)
                .await;
            if self.status.is_disposed() {
                return;
            }
            match response {
                Ok(saved) => {
                    if let Some(saved) = saved {
                        self.version.set(saved.version);
                        self.last.set(Some(saved.saved_at));
                        self.accepted.set_value(saved.content.clone());
                        self.restore.run(saved.content);
                        self.status.set(Status::Restored);
                    } else {
                        self.version.set(0);
                        self.last.set(None);
                        self.status.set(Status::Ready);
                    }
                    self.loaded.set(true);
                }
                Err(message) => self.failed(message),
            }
        });
    }

    // One writer per form. Keep typing while the previous snapshot is in flight.
    fn schedule(self) {
        if !self.dirty() {
            if self.status.get_untracked() == Status::Pending {
                self.status.set(Status::Ready);
            }
            return;
        }
        if self.status.get_untracked() == Status::Pending {
            return;
        }
        self.status.set(Status::Pending);
        set_timeout(
            move || {
                if self.status.try_get_untracked() == Some(Status::Pending) {
                    self.save();
                }
            },
            Duration::from_millis(850),
        );
    }

    fn save(self) {
        self.status.set(Status::Saving);
        // Retry the same snapshot if the response was lost. Subsequent edits
        // are queued until the server confirms the version of that write.
        let content = self
            .in_flight
            .get_value()
            .unwrap_or_else(|| self.current.get_value());
        self.in_flight.set_value(Some(content.clone()));
        let body = json!({"version":self.version(),"content":content});
        spawn_local(async move {
            let response = self
                .api
                .send::<Saved>(Request::put(&self.url.get_value()), Some(body))
                .await;
            if self.status.is_disposed() {
                return;
            }
            match response {
                Ok(saved) => {
                    self.version.set(saved.version);
                    self.last.set(Some(saved.saved_at));
                    self.in_flight.set_value(None);
                    self.accepted.set_value(saved.content);
                    self.status.set(Status::Ready);
                    self.schedule();
                }
                Err(message) => self.failed(message),
            }
        });
    }

    fn failed(self, message: &'static str) {
        if !matches!(
            message,
            accounts::DISCONNECTED | accounts::BUSY | "Could not read the response."
        ) {
            self.in_flight.set_value(None);
        }
        self.status.set(match message {
            CONFLICT => Status::Conflict,
            EXPIRED | CLOSED | accounts::UNAVAILABLE | accounts::FORBIDDEN => {
                Status::Closed(message)
            }
            _ => Status::Failed(message),
        });
        if matches!(message, accounts::DISCONNECTED | accounts::BUSY) {
            // Automatic retry also covers transient service failures that
            // never produce an online event. Avoid polling abandoned tabs.
            set_timeout(
                move || {
                    if self.status.try_get_untracked() == Some(Status::Failed(message))
                        && !document().hidden()
                        && window().navigator().on_line()
                    {
                        self.retry();
                    }
                },
                Duration::from_secs(10),
            );
        }
    }

    fn retry(self) {
        if matches!(self.status.get_untracked(), Status::Failed(_)) {
            if self.loaded.get_untracked() {
                self.save();
            } else {
                self.load();
            }
        }
    }

    pub fn notice(self) -> impl IntoView {
        view! {
            <div class="draft-status" data-unsaved=move||{
                let status=self.status.get();
                (matches!(status,Status::Pending|Status::Saving|Status::Conflict) ||
                    (matches!(status,Status::Failed(_)|Status::Closed(_)) && self.dirty())).then_some("true")
            }>
                <span role="status" aria-atomic="true">{move||{
                    let last=self.last.get().map(|t|format!("Last saved {}",assignments::local_time(t))).unwrap_or_default();
                    let message=match self.status.get(){
                        Status::Loading=>"Checking for a saved draft…",
                        Status::Ready if last.is_empty()=>"Drafts save automatically as you edit.",
                        Status::Ready=>"",
                        Status::Restored=>"Draft restored.",
                        Status::Pending=>"Unsaved changes.",
                        Status::Saving=>"Saving draft…",
                        Status::Conflict=>CONFLICT,
                        Status::Failed(accounts::DISCONNECTED)=>"Could not connect. Retrying when online.",
                        Status::Failed(accounts::BUSY)=>"Service busy. Retrying shortly.",
                        Status::Failed(error)|Status::Closed(error)=>error,
                    };
                    format!("{message} {last}")
                }}</span>
                <Show when=move||matches!(self.status.get(),Status::Failed(_))>
                    <strong>{move||if self.loaded.get(){"Changes are unsaved. Keep this page open."}else{"Could not load your draft."}}</strong>
                    <button class="secondary-button" type="button" on:click=move|_|self.retry()>"Retry now"</button>
                </Show>
                <Show when=move||self.status.get()==Status::Conflict>
                    <button class="secondary-button" type="button" on:click=move|_|{
                        if window().confirm_with_message("Replace edits in this tab with the saved draft?").unwrap_or(false){
                            self.loaded.set(false);
                            self.load();
                        }
                    }>"Load saved draft"</button>
                </Show>
            </div>
        }
    }
}

pub(super) fn can_leave() -> bool {
    document()
        .query_selector("[data-unsaved=true]")
        .ok()
        .flatten()
        .is_none()
        || window()
            .confirm_with_message(
                "Some changes are still unsaved. Leave and risk losing those edits?",
            )
            .unwrap_or(false)
}
