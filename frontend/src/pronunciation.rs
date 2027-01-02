//! Teacher-only evidence. Eligible feedback updates the private draft for review.
#[path = "pronunciation/sounds.rs"]
mod sounds;

use super::*;
use leptos::leptos_dom::helpers::window_event_listener_untyped;
use std::collections::BTreeSet;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/clip.js")]
extern "C" {
    #[wasm_bindgen(js_name = playClip)]
    fn play_clip(audio: &web_sys::HtmlAudioElement, start: i32, end: i32);
    #[wasm_bindgen(catch, js_name = localPauses)]
    async fn local_pauses(
        audio: &web_sys::HtmlAudioElement,
        start: i32,
        end: i32,
    ) -> Result<JsValue, JsValue>;
}

#[derive(Clone, Default, Deserialize)]
pub(super) struct CheckStatus {
    enabled: bool,
    job: Option<Job>,
    #[serde(skip)]
    follow: bool,
    start_ms: Option<i32>,
    end_ms: Option<i32>,
    stale: bool,
    attempts: Option<i32>,
    pub(super) groq: bool,
    saved: Option<Vec<[i32; 2]>>,
}

impl CheckStatus {
    pub(super) fn follow(&mut self, job: i64) -> Result<(), &'static str> {
        if self.stale
            || self
                .job
                .is_none_or(|j| j.id != job || j.state == JobState::Working)
        {
            return Err("This notification is out of date. Reopen the review from history.");
        }
        self.follow = true;
        Ok(())
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(super) enum JobState {
    Working,
    Ready,
    Failed,
}

impl JobState {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Working => "Checking pronunciation…",
            Self::Ready => "Pronunciation assessment ready",
            Self::Failed => "Pronunciation check failed",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
struct Job {
    id: i64,
    state: JobState,
    start_ms: i32,
    end_ms: i32,
    elapsed: u32,
    error_status: Option<u16>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Submission {
    Accepted { job: i64 },
    Complete(Box<Findings>),
}

#[derive(Deserialize)]
struct Poll {
    state: JobState,
    error_status: Option<u16>,
    result: Option<Findings>,
}

const INVALID_CLIP: &str = "Could not read speech from this clip. Check that it plays, then try an earlier end time or a different section.";
const LIMIT: &str = "The service is busy or its usage limit was reached. Try again later or check pauses with Praat.";
const FAILED: &str = "The Azure check couldn’t finish. Try again later or use Praat to check pauses in this browser.";
const STATUS_UNKNOWN: &str =
    "Reopen the review to check progress before starting another assessment.";

fn failure(status: Option<u16>) -> &'static str {
    match status {
        Some(422) => INVALID_CLIP,
        Some(429) => LIMIT,
        Some(409) => "The review changed. Reopen it to see the latest results.",
        None => "The check was interrupted. Check saved clips before trying again.",
        _ => FAILED,
    }
}

#[derive(Clone, Deserialize)]
struct Cue {
    start_ms: i32,
    end_ms: i32,
    word: String,
}

#[derive(Deserialize)]
struct Findings {
    cached: bool,
    excluded: BTreeSet<usize>,
    revision: i32,
    evidence: Evidence,
    suggestion: Option<String>,
    fluency_suggestion: Option<String>,
    feedback_issue: Option<FeedbackIssue>,
}

#[derive(Deserialize)]
struct FeedbackIssue {
    code: String,
    attempts: u8,
    reference: String,
    #[serde(default)]
    reasons: FeedbackReasons,
}

#[derive(Default, Deserialize)]
struct FeedbackReasons {
    pronunciation: Option<String>,
    fluency: Option<String>,
}

impl FeedbackIssue {
    fn message(&self) -> String {
        // Browser console and Render API logs share only a one-use reference
        // and fixed diagnostic fields, never the recording or provider output.
        leptos::logging::warn!(
            "groq_pronunciation reference={} code={} attempts={} pronunciation_reason={} fluency_reason={}",
            self.reference,
            self.code,
            self.attempts,
            self.reasons.pronunciation.as_deref().unwrap_or("none"),
            self.reasons.fluency.as_deref().unwrap_or("none")
        );
        let reason = match self.code.as_str() {
            "busy" => "The feedback service is busy. Try again shortly.",
            "in_progress" => {
                "Feedback is already being prepared or the selection changed. Reopen the saved assessment."
            }
            "timeout" => "Groq timed out. Try again shortly.",
            "network" => "The server could not reach Groq. Try again shortly.",
            "authorization" => {
                "Groq denied access. Ask the administrator to check the API credentials."
            }
            "rate_limit" => "Groq reached a usage limit. Wait before trying again.",
            "too_large" => {
                "Groq could not accept this many examples. Exclude some words or use a shorter clip."
            }
            "provider_unavailable" => "Groq is temporarily unavailable. Try again later.",
            "request_rejected" => {
                "Groq rejected the request. Ask the administrator to check the service settings."
            }
            "incomplete" => "Groq stopped before completing the feedback.",
            "invalid_pronunciation" => {
                "The pronunciation comment did not pass the feedback checks."
            }
            "invalid_fluency" => "The fluency comment did not pass the feedback checks.",
            "invalid_both" => "Neither Groq comment passed the feedback checks.",
            _ => "The server could not read the Groq response.",
        };
        let retried = if self.attempts == 2 {
            " One automatic retry was made."
        } else {
            ""
        };
        format!(" {reason}{retried} Reference {}.", self.reference)
    }
}

#[derive(Clone, Deserialize)]
struct Evidence {
    accuracy: f64,
    fluency: Option<f64>,
    words: u32,
    attention: u32,
    cues: Vec<Word>,
}

#[derive(Clone, Deserialize)]
struct Word {
    #[serde(flatten)]
    cue: Cue,
    accuracy: f64,
    flagged: bool,
    sound: Option<Sound>,
    #[serde(default)]
    sounds: Vec<sounds::Detail>,
    whisper_word: Option<String>,
}

#[derive(Clone, Deserialize)]
struct Sound {
    symbol: String,
    accuracy: f64,
}

#[derive(Deserialize)]
struct Pauses {
    internal_gaps_s: Option<Vec<[f64; 2]>>,
}

fn label(start: i32, end: i32) -> String {
    format!("{:.3}–{:.3} s", start as f64 / 1000., end as f64 / 1000.)
}

pub(super) fn play(audio: Audio, start: i32, end: i32) {
    if let Some(player) = audio.get_untracked() {
        play_clip(&player, start, end);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Check,
    Resume(i64),
    Open(i64),
    Update,
    Refresh,
}

#[derive(Clone, Copy, PartialEq)]
enum Retry {
    Pronunciation,
    Fluency,
    Both,
}

impl Retry {
    fn label(self) -> &'static str {
        match self {
            Self::Pronunciation => "Retry pronunciation feedback",
            Self::Fluency => "Retry fluency feedback",
            Self::Both => "Retry Groq feedback",
        }
    }
}

enum Notice {
    Status(String),
    Failure {
        title: &'static str,
        detail: &'static str,
    },
}

#[derive(Clone, Copy)]
struct PanelState {
    automatic: Option<part_one::Controls>,
    status: RwSignal<CheckStatus>,
    refinement: refinement::Controls,
    busy: RwSignal<bool>,
    assessing: RwSignal<bool>,
    submitting: RwSignal<bool>,
    azure_failed: RwSignal<bool>,
    note: RwSignal<Notice>,
    updating: RwSignal<bool>,
    cues: RwSignal<Vec<Cue>>,
    evidence: RwSignal<Option<Evidence>>,
    suggestion: RwSignal<String>,
    defer: RwSignal<bool>,
    pending: RwSignal<bool>,
    excluded: RwSignal<BTreeSet<usize>>,
    original: StoredValue<BTreeSet<usize>>,
    revision: StoredValue<i32>,
    page: RwSignal<usize>,
    differences_only: RwSignal<bool>,
    edited_note: RwSignal<bool>,
    generated: RwSignal<bool>,
    retry: RwSignal<Option<Retry>>,
}

impl PanelState {
    fn inform(self, message: &str) {
        self.note.set(Notice::Status(message.into()));
    }

    // Keep live regions mounted. Only the group of controls that initiated
    // the action announces its result, even when the evidence is cleared.
    fn notice(self, by_words: bool) -> impl IntoView {
        let here = move || by_words == (self.updating.get() && self.evidence.with(Option::is_some));
        view! {
            <div role="alert" aria-atomic="true">{move || self.note.with(|notice| match notice {
                Notice::Failure {title, detail} if here() => Some(view! {
                    <div class="check-error">
                        <span aria-hidden="true">"!"</span>
                        <div><strong>{*title}</strong>{*detail}</div>
                    </div>
                }),
                _ => None,
            })}</div>
            <p role="status">{move || self.note.with(|notice| match notice {
                Notice::Status(text) if here() => text.clone(),
                _ => String::new(),
            })}</p>
        }
    }

    fn start(self, message: &str) {
        self.updating.set(false);
        self.busy.set(true);
        self.refinement.clear();
        self.cues.set(Vec::new());
        self.evidence.set(None);
        self.suggestion.set(String::new());
        self.page.set(0);
        self.differences_only.set(true);
        self.edited_note.set(false);
        self.inform(message);
    }

    fn finish(self, title: &'static str, result: Result<(String, Vec<Cue>), &'static str>) {
        if self.busy.is_disposed() {
            return;
        }
        self.submitting.set(false);
        self.assessing.set(false);
        self.busy.set(false);
        let (notice, cues) = match result {
            Ok((message, cues)) => (Notice::Status(message), cues),
            Err(detail) => (Notice::Failure { title, detail }, Vec::new()),
        };
        self.note.set(notice);
        self.cues.set(cues);
    }

    async fn poll(self, api: Api, url: &str, job: i64) -> Result<Findings, &'static str> {
        let path = format!("{url}/pronunciation?job={job}");
        let mut failures = 0;
        loop {
            if self.busy.is_disposed() {
                return Err(STATUS_UNKNOWN);
            }
            if document().hidden() {
                gloo_timers::future::TimeoutFuture::new(2000).await;
                continue;
            }
            match api.send::<Poll>(Request::get(&path), None).await {
                Ok(poll) => match poll.state {
                    JobState::Ready => return poll.result.ok_or(STATUS_UNKNOWN),
                    JobState::Failed => return Err(failure(poll.error_status)),
                    JobState::Working => failures = 0,
                },
                Err(accounts::DISCONNECTED | accounts::BUSY) if failures < 3 => failures += 1,
                Err(_) => return Err(STATUS_UNKNOWN),
            }
            gloo_timers::future::TimeoutFuture::new(2000).await;
        }
    }

    fn azure(self, desk: Desk, id: i64, start_ms: i32, end_ms: i32, action: Action) {
        if self.busy.get_untracked() {
            return;
        }
        let current = self.status.get_untracked();
        let url = format!("{}/{id}", desk.url());
        let api = desk.api.with_validation(INVALID_CLIP);
        let update = action == Action::Update;
        let refresh = action == Action::Refresh;
        let reopening = matches!(action, Action::Open(_))
            || action == Action::Check
                && current
                    .saved
                    .as_ref()
                    .is_some_and(|clips| clips.contains(&[start_ms, end_ms]));
        let defer = refresh || (action == Action::Check && self.defer.get_untracked());
        if update {
            if current.groq
                && (self.pending.get_untracked() || !self.generated.get_untracked())
                && self.edited_note.get_untracked()
                && !window()
                    .confirm_with_message("Replace your unsaved practice note with new feedback?")
                    .unwrap_or(false)
            {
                return;
            }
            self.updating.set(true);
            self.busy.set(true);
            if self.pending.get_untracked() {
                self.refinement.clear();
            }
            self.inform("Saving word choices and updating feedback…");
        } else if reopening {
            self.start("Opening saved assessment…");
        } else {
            self.start("");
            self.submitting.set(!matches!(action, Action::Resume(_)));
            self.assessing.set(true);
        }
        let selection_changed = self.pending.get_untracked();
        let revision = self.revision.get_value();
        let selection =
            update.then(|| json!({"revision":revision,"excluded":self.excluded.get_untracked()}));
        spawn_local(async move {
            let existing = match action {
                Action::Resume(job) | Action::Open(job) => Some(job),
                _ if reopening => current
                    .job
                    .filter(|j| {
                        j.state == JobState::Ready && (j.start_ms, j.end_ms) == (start_ms, end_ms)
                    })
                    .map(|j| j.id),
                _ => None,
            };
            let submission = if let Some(job) = existing {
                Ok(Submission::Accepted { job })
            } else {
                let body = json!({
                    "attempts": current.attempts,
                    "selection":selection,
                    "refresh_revision":refresh.then_some(revision),
                    "defer_feedback":defer,
                    "background": !update && !reopening,
                    "cached_only":reopening,
                    "start_ms": start_ms,
                    "end_ms": end_ms
                });
                api.send::<Submission>(Request::post(&format!("{url}/pronunciation")), Some(body))
                    .await
            };
            if self.busy.is_disposed() {
                return;
            }
            let mut polled = None;
            let response = match submission {
                Ok(Submission::Complete(data)) => Ok(*data),
                Ok(Submission::Accepted { job }) => {
                    // Only the short handoff needs a navigation guard.
                    self.submitting.set(false);
                    if existing.is_none() {
                        desk.nav.refresh_checks();
                    }
                    polled = Some(job);
                    self.poll(api, &url, job).await
                }
                Err(message) => Err(message),
            };
            if self.busy.is_disposed() {
                return;
            }
            if let Err(message) = &response {
                leptos::logging::warn!("pronunciation assessment request failed: {message}");
            }
            let updated = api.send::<Detail>(Request::get(&url), None).await;
            if self.busy.is_disposed() {
                return;
            }
            self.azure_failed
                .set(!update && (response.is_err() || updated.is_err()));
            let Ok(detail) = updated else {
                leptos::logging::warn!("pronunciation review refresh failed");
                self.finish(
                    "Couldn’t refresh the review",
                    Err("Reopen the review to check whether your changes were saved."),
                );
                return;
            };
            let latest = detail.pronunciation;
            let groq = latest.groq;
            let stale = latest.stale;
            let replaced = polled.is_some_and(|id| latest.job.is_none_or(|job| job.id != id));
            self.status.set(latest);
            if polled.is_some() && !reopening {
                desk.nav.refresh_checks();
            }
            if detail.released.is_some() || stale || replaced {
                self.pending.set(false);
                self.evidence.set(None);
                self.finish(
                    "The review changed",
                    Err("Reopen the review to see its current status."),
                );
                return;
            }
            let failure_title = if update {
                "Couldn’t confirm the update"
            } else if reopening {
                "Couldn’t open the saved assessment"
            } else {
                "Pronunciation check failed"
            };
            self.finish(failure_title, match response {
                Ok(mut data) => {
                    // A returning teacher gets suggestions, never an unsolicited
                    // overwrite of a restored or still-loading draft.
                    if existing.is_some() { data.cached = true; }
                    self.revision.set_value(data.revision);
                    self.original.set_value(data.excluded.clone());
                    let staged=self.automatic.and_then(|a|a.words.get_untracked())
                        .filter(|w|w["clip"]==json!([start_ms,end_ms]) && w["revision"]==data.revision)
                        .and_then(|w|serde_json::from_value(w["excluded"].clone()).ok());
                    self.pending.set(staged.is_some());
                    self.excluded.set(staged.unwrap_or(data.excluded));
                    let note = data.suggestion.as_deref();
                    let flow = data.fluency_suggestion.as_deref().filter(|_|data.evidence.fluency.is_some());
                    let retry = if update && !selection_changed { self.retry.get_untracked() } else { None };
                    let preserve_note = update && (!groq || retry == Some(Retry::Fluency));
                    if !preserve_note {
                        self.edited_note.set(false);
                        self.suggestion.set(note.unwrap_or_default().to_owned());
                    }
                    self.generated.set(note.is_some());
                    let partial = match (note.is_some(), flow.is_some(), data.evidence.fluency.is_some()) {
                        (true, false, true) => Some((Retry::Fluency, " Pronunciation feedback is saved. Check the existing fluency comment for accuracy.")),
                        (false, true, _) => Some((Retry::Pronunciation, " Fluency feedback is saved. Check the existing pronunciation comment for accuracy.")),
                        _ => None,
                    };
                    self.retry.set(partial.map(|(kind,_)| kind)
                        .or_else(|| data.feedback_issue.as_ref().map(|_| Retry::Both)));
                    let mut feedback = String::new();
                    if groq {
                        if note.is_some() || flow.is_some() {
                            feedback = self.refinement.receive(
                                note.filter(|_| retry != Some(Retry::Fluency)),
                                flow.filter(|_| retry != Some(Retry::Pronunciation)),
                                !data.cached || update,
                            );
                        }
                        if let Some((_,message)) = partial {
                            feedback.push_str(message);
                        }
                        if let Some(issue) = &data.feedback_issue {
                            feedback.push_str(&issue.message());
                        } else if note.is_none() && flow.is_none() {
                            feedback.push_str(if defer || (data.cached && !update) {
                                " Review the words, then generate Groq feedback."
                            } else {
                                " Groq feedback is unavailable. Check your existing comments for accuracy or try again."
                            });
                        }
                    }
                    self.evidence.set(Some(data.evidence));
                    let message = if update {
                        self.refinement.invalidate.run(());
                        "Word choices saved. No additional Azure usage."
                    } else if data.cached {
                        "Saved assessment · No additional Azure usage."
                    } else {
                        if refresh {
                            self.refinement.invalidate.run(());
                        }
                        "Assessment saved privately."
                    };
                    Ok((format!("{message}{feedback}"), vec![]))
                }
                Err(_) if update => {
                    Err("Try again, or discard changes and reopen the saved assessment.")
                }
                Err(accounts::USAGE_LIMIT) if !reopening => Err(LIMIT),
                Err(accounts::EXTERNAL_FAILURE) if !reopening => Err(FAILED),
                Err(message) => Err(message),
            });
        });
    }
}

// Keep the explanation and the control state in sync, independently of API notices.
pub(super) fn clip_issue(
    loaded: bool,
    duration: f64,
    start: i32,
    end: i32,
) -> Option<&'static str> {
    if !loaded {
        Some(
            "To enable playback and pronunciation checks, choose “Load recording” above and wait for the audio player.",
        )
    } else if duration.is_nan() {
        Some("Waiting for the recording length…")
    } else if duration < 1. {
        Some("This recording is shorter than 1 second.")
    } else if start < 0 || end < 0 {
        Some("Enter both times in seconds, starting at 0 or later.")
    } else if start == 0 && end == 0 && duration.is_infinite() {
        Some("The recording length is unknown. Enter an end time to select a clip.")
    } else if start == 0 && end == 0 && duration > 180. {
        Some("This recording exceeds 3 minutes. Choose up to 180 seconds of learner speech.")
    } else if start == 0 && end == 0 {
        Some("Use the whole recording or set an end time to select a shorter clip.")
    } else if end <= start {
        Some("Set End later than Start to select a clip.")
    } else if end > 86_400_000 {
        Some("Choose an end time within the first 24 hours of the recording.")
    } else if end - start < 1000 {
        Some("Select at least 1 second of speech.")
    } else if end - start > 180_000 {
        Some("This clip exceeds 3 minutes (180 seconds). Move Start forward or shorten End.")
    } else if end as f64 > duration * 1000. {
        Some("End is past the end of the recording. Choose an earlier time.")
    } else {
        None
    }
}

#[component]
pub(super) fn Panel(
    automatic: Option<part_one::Controls>,
    desk: Desk,
    id: i64,
    status: CheckStatus,
    audio: Audio,
    duration: ReadSignal<f64>,
    remaining: Signal<usize>,
    append: Callback<String>,
    refinement: refinement::Controls,
    checking: RwSignal<bool>,
    assessing: RwSignal<bool>,
    pending: RwSignal<bool>,
    edited_note: RwSignal<bool>,
    switching: RwSignal<bool>,
) -> impl IntoView {
    let guidance_id = if desk.course.is_none() {
        "tools-clip-guidance"
    } else {
        "clip-guidance"
    };
    let submitting = desk.nav.pronunciation_check(desk.course);
    on_cleanup(move || {
        submitting.try_set(false);
    });
    let state = PanelState {
        automatic,
        status: RwSignal::new(status.clone()),
        busy: checking,
        assessing,
        submitting,
        refinement,
        azure_failed: RwSignal::new(false),
        note: RwSignal::new(Notice::Status(String::new())),
        updating: RwSignal::new(false),
        cues: RwSignal::new(Vec::<Cue>::new()),
        evidence: RwSignal::new(None),
        suggestion: RwSignal::new(String::new()),
        defer: RwSignal::new(false),
        pending,
        excluded: RwSignal::new(BTreeSet::new()),
        original: StoredValue::new(BTreeSet::new()),
        revision: StoredValue::new(0),
        page: RwSignal::new(0),
        differences_only: RwSignal::new(true),
        edited_note,
        generated: RwSignal::new(false),
        retry: RwSignal::new(None),
    };
    Effect::new(move |_| {
        if switching.get() {
            state.evidence.set(None);
            state.suggestion.set(String::new());
            state.retry.set(None);
            state.inform("");
        }
    });
    let job = status.job.filter(|_| !status.stale);
    let start = RwSignal::new(job.map(|j| j.start_ms).or(status.start_ms).unwrap_or(0));
    let end = RwSignal::new(job.map(|j| j.end_ms).or(status.end_ms).unwrap_or(0));
    let choice = automatic.and_then(|a| a.clip);
    if let Some([a, b]) = choice {
        start.set(a);
        end.set(b);
    }
    let initial_saved = choice.is_some_and(|clip| {
        status
            .saved
            .as_ref()
            .is_some_and(|clips| clips.contains(&clip))
    });
    let resume = automatic.is_some_and(|a| a.resume);
    let advanced = RwSignal::new(!initial_saved || resume);
    let managed = automatic.is_some();
    let mut previous = 0;
    if let Some(job) = job {
        match job.state {
            JobState::Working => {
                previous = job.elapsed;
                state.azure(desk, id, job.start_ms, job.end_ms, Action::Resume(job.id));
            }
            JobState::Failed => {
                state.azure_failed.set(true);
                state.note.set(Notice::Failure {
                    title: "Pronunciation check failed",
                    detail: failure(job.error_status),
                });
            }
            JobState::Ready => {}
        }
    }
    let details = NodeRef::<leptos::html::Details>::new();
    let progress = NodeRef::<leptos::html::Div>::new();
    let expanded = RwSignal::new(false);
    if managed {
        let opened = StoredValue::new(false);
        Effect::new(move |_| {
            if let Some(el) = details.get()
                && !opened.get_value()
                && refinement.editable.get()
            {
                opened.set_value(true);
                el.set_open(true);
                if initial_saved {
                    state.azure(
                        desk,
                        id,
                        start.get_untracked(),
                        end.get_untracked(),
                        Action::Check,
                    );
                }
            }
        });
    }
    if status.follow
        && let Some(job) = job
    {
        // A notification can only read the matching job, never submit audio.
        let opened = StoredValue::new(false);
        Effect::new(move |_| {
            if let Some(el) = details.get()
                && !opened.get_value()
                && refinement.editable.get()
            {
                opened.set_value(true);
                el.set_open(true);
                if job.state == JobState::Ready {
                    state.azure(desk, id, job.start_ms, job.end_ms, Action::Open(job.id));
                }
                request_animation_frame(move || {
                    if !details.is_disposed() && desk.nav.speaking_visible(desk.course) {
                        el.scroll_into_view();
                        let _ = el.focus();
                    }
                });
            }
        });
    }
    // A mounted editor may be on a different page or in a hidden browser tab.
    let visible = RwSignal::new(!document().hidden());
    let visibility = window_event_listener_untyped("visibilitychange", move |_| {
        visible.set(!document().hidden())
    });
    on_cleanup(move || visibility.remove());
    let acknowledged = StoredValue::new(None::<i64>);
    Effect::new(move |_| {
        if !expanded.get()
            || !visible.get()
            || !desk.nav.speaking_visible(desk.course)
            || state.busy.get()
        {
            return;
        }
        let Some(job) = state.status.with(|s| s.job) else {
            return;
        };
        let displayed = match job.state {
            JobState::Working => false,
            JobState::Ready => state.evidence.with(Option::is_some),
            JobState::Failed => state.note.with(|n| matches!(n, Notice::Failure { .. })),
        };
        if displayed
            && acknowledged.get_value() != Some(job.id)
            && (job.start_ms, job.end_ms) == (start.get(), end.get())
        {
            acknowledged.set_value(Some(job.id));
            communication::read_item(desk.api, desk.nav, format!("pronunciation-{}", job.id));
        }
    });
    let compact = RwSignal::new(false);
    let seconds = RwSignal::new(previous);
    let elapsed = move || {
        let s = seconds.get();
        format!("{:02}:{:02}", s / 60, s % 60)
    };
    let position = move || {
        if assessing.get_untracked()
            && let Some(el) = progress.get_untracked()
        {
            let rect = el.get_bounding_client_rect();
            let height = window()
                .inner_height()
                .ok()
                .and_then(|h| h.as_f64())
                .unwrap_or_default();
            let offscreen = rect.bottom() <= 0. || rect.top() >= height || rect.height() == 0.;
            if compact.get_untracked() != offscreen {
                compact.set(offscreen);
            }
        }
    };
    Effect::new(move |_| {
        if !assessing.get() {
            compact.set(false);
            seconds.set(0);
            return;
        }
        // Background tabs throttle timers. Measure elapsed time independently of ticks.
        let clock = window().performance();
        let now = move || clock.as_ref().map_or_else(js_sys::Date::now, |p| p.now());
        let started = now() - seconds.get_untracked() as f64 * 1000.;
        position();
        if let Ok(interval) = set_interval_with_handle(
            move || {
                seconds.try_set(((now() - started) / 1000.) as u32);
                position();
            },
            std::time::Duration::from_secs(1),
        ) {
            on_cleanup(move || interval.clear());
        }
        let scroll = window_event_listener_untyped("scroll", move |_| position());
        let resize = window_event_listener_untyped("resize", move |_| position());
        on_cleanup(move || {
            scroll.remove();
            resize.remove();
        });
    });
    Effect::new(move |_| {
        if submitting.get() {
            let leave =
                window_event_listener_untyped("beforeunload", move |event| event.prevent_default());
            on_cleanup(move || leave.remove());
        }
    });
    let return_to_check = move |_| {
        if let Some(el) = details.get_untracked() {
            el.set_open(true);
        }
        if let Some(el) = progress.get_untracked() {
            el.scroll_into_view();
            let _ = el.focus();
        }
    };
    let update = move |target: RwSignal<i32>, ms: i32| {
        target.set(ms);
        refinement.clear();
        state.azure_failed.set(false);
        state.updating.set(false);
        state.inform("");
        state.cues.set(vec![]);
        state.evidence.set(None);
        state.suggestion.set(String::new());
    };
    // Only programmatic changes should rewrite the input while entering decimals.
    let start_field = NodeRef::<leptos::html::Input>::new();
    let end_field = NodeRef::<leptos::html::Input>::new();
    let set_time = move |input: NodeRef<leptos::html::Input>, target, ms| {
        if let Some(element) = input.get_untracked() {
            element.set_value(&(ms as f64 / 1000.).to_string());
        }
        update(target, ms);
    };
    let field = move |name: &'static str,
                      action: &'static str,
                      target: RwSignal<i32>,
                      input: NodeRef<leptos::html::Input>| {
        let use_time = move |_| {
            if let Some(player) = audio.get_untracked() {
                set_time(
                    input,
                    target,
                    (player.current_time() * 1000.).floor() as i32,
                );
            }
        };
        view! {
            <div class="clip-time">
                <label>{name}
                    <input node_ref=input type="number" min="0" step="0.001" max="86400"
                        value=(target.get_untracked() as f64 / 1000.).to_string()
                        on:input=move|ev| update(target, event_target_value(&ev).parse::<f64>()
                            .map(|s| (s * 1000.).round() as i32).unwrap_or(-1))/>
                </label>
                <button type="button" class="link-button" aria-label=action disabled=move||audio.get().is_none()
                    on:click=use_time>"Use current time"</button>
            </div>
        }
    };
    let issue = move || {
        clip_issue(
            audio.get().is_some(),
            duration.get(),
            start.get(),
            end.get(),
        )
    };
    let whole_end = move || {
        let seconds = duration.get();
        (1.0..=180.0)
            .contains(&seconds)
            .then(|| (seconds * 1000.).floor() as i32)
    };
    let whole_selected = move || start.get() == 0 && whole_end() == Some(end.get());
    let use_whole = move |_| {
        if let Some(ms) = whole_end() {
            set_time(start_field, start, 0);
            set_time(end_field, end, ms);
        }
    };
    let saved = move || {
        state.status.with(|p| {
            p.saved
                .as_ref()
                .is_some_and(|clips| clips.contains(&[start.get(), end.get()]))
        })
    };
    let azure_available = move || {
        let (enabled, stale) = state.status.with(|p| (p.enabled, p.stale));
        !stale && (enabled || saved())
    };
    let offer_praat = move || !azure_available() || state.azure_failed.get();
    let azure = move |_| {
        let (from, to) = (start.get_untracked(), end.get_untracked());
        if let Some(auto) = automatic
            && (resume || !untrack(saved) || Some([from, to]) != auto.clip)
        {
            auto.submit.run(json!({"clip":[from,to]}));
        } else {
            state.azure(desk, id, from, to, Action::Check);
        }
    };
    let local = move |_| {
        let Some(player) = audio.get_untracked() else {
            return;
        };
        let (from, to) = (start.get_untracked(), end.get_untracked());
        state.start("Loading Praat in this browser… The first download is about 25 MB.");
        spawn_local(async move {
            let result = local_pauses(&player, from, to)
                .await
                .ok()
                .and_then(|s| serde_json::from_str::<Pauses>(&s.as_string()?).ok());
            state.finish("Praat pause check failed", match result {
                Some(Pauses { internal_gaps_s: Some(gaps) }) => {
                    let message = if gaps.is_empty() {
                        "Praat found no internal pauses of at least 0.25 seconds."
                    } else {
                        "Praat · Replay quiet intervals in context. A pause can be normal thinking time."
                    };
                    let cues = gaps.into_iter().map(|[a, b]| Cue {
                        word: "Pause".into(),
                        start_ms: from + (a * 1000.).round() as i32,
                        end_ms: from + (b * 1000.).round() as i32,
                    }).collect();
                    Ok((message.into(), cues))
                }
                Some(_) => Err("This clip is silent. Select an answer with speech."),
                None => Err("Praat could not analyze this recording. Check the range, try a shorter file or listen manually."),
            });
        });
    };
    view! {
        <details node_ref=details class="voice-card pronunciation" tabindex="-1"
            data-unsaved=move||((!managed&&pending.get()) || state.edited_note.get()).then_some("true")
            on:toggle=move |_|{expanded.set(details.get_untracked().is_some_and(|d|d.open()));position()}>
            <summary>{if managed{"Pronunciation"}else{"Pronunciation · Private listening checks"}}
                <span class="check-state">{move||{
                    if assessing.get() {Some(JobState::Working.label())}
                    else if saved() && state.status.with(|p|p.job.is_some_and(|j|j.state==JobState::Ready)) {Some("Assessment ready")}
                    else {None}
                }}</span>
                <span class="check-error-flag">{move || state.note.with(|n| matches!(n, Notice::Failure {..}).then_some("Error"))}</span>
            </summary>
            {initial_saved.then(||view!{
                <div class="course-actions">
                    <small>{move||{
                        let [from,to]=choice.unwrap_or_default();
                        if from==0 && (duration.get()*1000.).floor()==to as f64 {"Whole recording".to_owned()}
                        else{format!("{} – {}",part_one::clock(from),part_one::clock(to))}
                    }}</small>
                    <button type="button" class="link-button" disabled=move||pending.get()||checking.get()||desk.busy.get()
                        on:click=move|_|advanced.update(|v| *v = !*v)>{move||if advanced.get(){"Hide timestamps"}else{"Change timestamps"}}</button>
                </div>
            })}
            <p hidden=move||!advanced.get()>"Select 1–180 seconds of learner speech. Listen first to exclude other speakers. Only you can see these results. Scores never change grades."</p>
            <fieldset hidden=move||!advanced.get() disabled=move||switching.get()||state.busy.get()||desk.busy.get()||pending.get()>
                {move||state.status.get().saved.map(|clips|view!{
                    <label>"Saved clips"
                        <select on:change=move|ev|{
                            if let Ok([a,b])=serde_json::from_str::<[i32;2]>(&event_target_value(&ev)){
                                set_time(start_field,start,a);set_time(end_field,end,b);
                            }
                        }>
                            <option value="">"Choose a saved interval"</option>
                            {clips.into_iter().map(|[a,b]|view!{
                                <option value=format!("[{a},{b}]") prop:selected=move||start.get()==a && end.get()==b>{label(a,b)}</option>
                            }).collect_view()}
                        </select>
                    </label>
                })}
                <div class="clip-controls">
                    {field("Start (seconds)","Use current time for start",start,start_field)}
                    {field("End (seconds)","Use current time for end",end,end_field)}
                    <div class="clip-actions">
                        <span aria-live="polite">{move || {
                            if issue().is_some() { return String::new(); }
                            let ms = end.get() - start.get();
                            format!("Selected · {}:{:02}.{:03}",ms/60000,ms/1000%60,ms%1000)
                        }}</span>
                        <button type="button" class="secondary-button" class:whole-selected=whole_selected on:click=use_whole
                            disabled=move||whole_end().is_none()||whole_selected() aria-describedby=guidance_id>
                            {move||if whole_selected(){"✓ Whole recording"}else{"Use whole recording"}}
                        </button>
                        <button type="button" class="secondary-button" aria-describedby=guidance_id disabled=move||issue().is_some()
                            on:click=move |_|play(audio,start.get_untracked(),end.get_untracked())>"Play selection"</button>
                    </div>
                </div>
                <p id=guidance_id class="clip-guidance" role="status">{move || {
                    if assessing.get() {
                        ""
                    } else if pending.get() {
                        "Save or discard your word choices below before changing clips."
                    } else if desk.busy.get() {
                        "Wait for the review to finish updating."
                    } else if saved() && audio.get().is_none() {
                        "To replay words, choose “Load recording” above. Saved results are available now."
                    } else {
                        issue().unwrap_or_default()
                    }
                }}</p>
                <p>{move||{
                    let p=state.status.get();
                    if p.stale{"Enrollment changed. Use Praat for this recording."}
                    else if saved(){"This clip has a saved assessment. Reopening it uses no Azure quota."}
                    else if !p.enabled{"Azure is unavailable. Praat can check pauses on this device."}
                    else if managed{"Azure checks the selected clip. Groq then updates the IELTS comments and overall feedback."}
                    else if p.groq && state.defer.get(){"Azure checks the selected clip. You choose when to send reviewed examples to Groq."}
                    else if p.groq && refinement.enabled{"Azure receives only this clip. Groq updates untouched Fluency and coherence and Pronunciation comments. Your edits stay in place."}
                    else if p.groq{"Azure receives only the clip. Groq uses the scores and selected words to draft feedback."}
                    else {"Azure receives only the selected clip."}
                }}</p>
                <Show when=move||!managed && state.status.with(|p|p.groq && p.enabled && !p.stale) && !saved()>
                    <label class="review-first">
                        <input type="checkbox" prop:checked=move||state.defer.get()
                            on:change=move|ev|state.defer.set(event_target_checked(&ev))/>
                        "Review words before sending examples to Groq"
                    </label>
                </Show>
                <div class="course-actions">
                    <Show when=azure_available>
                        <button type="button" class="primary-button" on:click=azure
                            aria-describedby=guidance_id disabled=move||(!saved()&&issue().is_some())||!refinement.editable.get()||automatic.is_some_and(|a|!a.allowed.get())>
                            {move||if assessing.get(){"Checking…"}else if saved()&&managed&&choice!=Some([start.get(),end.get()]){"Use saved assessment"}else if saved()&&resume{"Resume feedback"}else if saved(){"View saved assessment"}else if choice==Some([start.get(),end.get()]){"Retry Azure check"}else{"Check with Azure"}}
                        </button>
                    </Show>
                    <Show when=offer_praat>
                        <button type="button" class="secondary-button" on:click=local aria-describedby=guidance_id disabled=move||issue().is_some()>"Check pauses with Praat"</button>
                    </Show>
                </div>
                <div class="check-progress" node_ref=progress tabindex="-1" hidden=move||!assessing.get()>
                    <span class="check-spinner" aria-hidden="true"></span>
                    <div role="status" aria-atomic="true">
                        <strong>"Checking pronunciation…"</strong>
                        <div>{move || {
                            if !assessing.get() { return String::new(); }
                            let duration = (end.get() - start.get() + 999) / 1000;
                            format!("Analyzing a {}:{:02} clip. This may take a few minutes.",duration / 60,duration % 60)
                        }}</div>
                        {move||if submitting.get() {"Starting the check. Keep this review open for a moment."}
                            else {"You can leave now. Reopen this review later to see the result."}}
                    </div>
                    <span class="check-clock" role="timer">"Elapsed "{elapsed}</span>
                </div>
                {state.notice(false)}
                <small>"If Azure cannot run, Praat checks pause timing only in this browser. No recording goes to the public demo. "
                    <a href="/pronunciation/NOTICE.txt" target="_blank" rel="noopener noreferrer">"Praat source and license"</a>
                </small>
            </fieldset>
            <Show when=move||!advanced.get() && state.evidence.with(Option::is_none)>{state.notice(false)}</Show>
            {move||state.evidence.get().map(|data|{
                let submit=move |action| state.azure(desk,id,start.get_untracked(),end.get_untracked(),action);
                let locked=move||state.busy.get()||!refinement.editable.get();
                let groq=state.status.with_untracked(|p|p.groq);
                let truncated=data.cues.len()<data.attention as usize;
                let cost=(end.get_untracked()-start.get_untracked()+999)/1000;
                let can_refresh=state.status.with_untracked(|p|p.enabled);
                view!{
                    <article class="voice-card speech-results">
                        <part_one::Extra compact=managed summary="Azure assessment details">
                        <h4 hidden=managed>"Pronunciation assessment"</h4>
                        <dl>
                            <div><dt>"Word accuracy"</dt><dd>{format!("{}/100",data.accuracy)}</dd></div>
                            <div><dt>"Fluency"</dt><dd>{data.fluency.map(|n|format!("{n}/100")).unwrap_or_else(||"Unavailable".into())}</dd></div>
                            <div><dt>"Words assessed"</dt><dd>{data.words}</dd></div>
                            <div><dt>"Worth replaying"</dt><dd>{data.attention}</dd></div>
                        </dl>
                        <small>"These Azure scores describe the original clip. Exclusions apply to feedback only. IELTS bands stay unchanged."</small>
                        </part_one::Extra>
                        {truncated.then(||view!{
                            <div class="voice-card voice-mode">
                                <strong>{format!("This older check saved {} of {} words.",data.cues.len(),data.attention)}</strong>
                                <p>{format!("A new check replaces this assessment and its exclusions. It uses {cost} seconds of Azure quota. Review the new words before updating feedback.")}</p>
                                {can_refresh.then(||view!{
                                    <button type="button" class="secondary-button" disabled=move||locked()||pending.get()
                                        on:click=move |_|submit(Action::Refresh)>"Recheck with Azure for all words"</button>
                                })}
                            </div>
                        })}
                        <div class="replay-instructions">{if data.attention==0 {"No words were flagged or scored below 75. Listen for clarity, stress and rhythm across the answer."}
                         else if managed {"Listen before deciding. Exclude a misheard word from coaching. The transcript stays as written."}
                         else {"Listen for clarity in context. Exclude an example if Azure misheard it or you’re unsure. This leaves the transcript unchanged."}}</div>
                        {replay_list(state,audio,data.cues)}
                        <div class="word-review-actions" class:pending=move||pending.get()>
                            <span role="status">{move||{
                                let n=state.excluded.with(|s|s.len());
                                if pending.get()&&managed{format!("{n} excluded · Regenerate to update feedback")}else if pending.get(){format!("{n} excluded · Unsaved changes")}
                                else if n>0 {format!("{n} excluded from feedback")}
                                else {String::new()}
                            }}</span>
                            <Show when=move||pending.get()>
                                <button type="button" class="link-button" disabled=locked on:click=move |_|{
                                    if let Some(auto)=automatic{auto.words.set(None)}
                                    state.excluded.set(state.original.get_value());
                                    pending.set(false);
                                }>"Discard changes"</button>
                            </Show>
                            <Show when=move||!managed&&(pending.get()||(groq && (!state.generated.get() || state.retry.get().is_some())))>
                                <button type="button" class="primary-button" disabled=locked
                                    on:click=move |_|submit(Action::Update)>
                                    {move||if state.busy.get(){"Saving…"}else if !groq{"Save word choices"}
                                        else if !pending.get() && let Some(retry)=state.retry.get(){retry.label()}
                                        else if state.generated.get(){"Update Groq feedback"}else{"Generate Groq feedback"}}
                                </button>
                            </Show>
                        </div>
                        {state.notice(true)}
                        {(groq&&!managed).then(||view!{<small>"Groq reviews all included examples across every page for recurring patterns. Updating feedback keeps teacher edits and uses no Azure quota."</small>})}
                        {(!refinement.enabled).then(||view!{
                        <label>{move||if state.generated.get(){"Groq practice note · Edit before adding"}else{"Practice note"}}
                            <textarea rows="4" maxlength="1000" prop:value=move||state.suggestion.get()
                                disabled=move||state.busy.get() on:input=move|ev|{state.suggestion.set(event_target_value(&ev));state.edited_note.set(true)}></textarea>
                        </label>
                        <small>"Check the wording against the recording. Add the note to the Pronunciation field to save your edits. Your existing feedback stays in place."</small>
                        <div class="course-actions">
                            <button type="button" class="secondary-button" disabled=move||pending.get()||state.busy.get()||state.suggestion.with(|s|s.trim().is_empty()||s.trim().chars().count()>remaining.get())||desk.busy.get()
                                on:click=move |_|{append.run(state.suggestion.get_untracked().trim().to_owned());state.suggestion.set(String::new());state.edited_note.set(false);state.inform("Added to Pronunciation below. Review it for accuracy.")}>"Add to Pronunciation"</button>
                            <button type="button" class="link-button" disabled=move||state.busy.get() on:click=move |_|{state.suggestion.set(String::new());state.edited_note.set(false)}>"Dismiss note"</button>
                        </div>
                        <small>{move||if state.suggestion.with(|s|s.trim().chars().count())>remaining.get() {"Wait for the draft to load or shorten the note to fit the Pronunciation field."}else{""}}</small>
                        })}
                    </article>
                }
            })}

            <div class="course-actions">{move||state.cues.get().into_iter().map(|cue|{
                let text=format!("{} · {}",cue.word,label(cue.start_ms,cue.end_ms));
                view!{<button type="button" class="link-button" on:click=move |_|play(audio,(cue.start_ms-400).max(0),cue.end_ms+400)>{text}</button>}
            }).collect_view()}</div>
        </details>
        <button type="button" class="check-sticky" hidden=move||!assessing.get()||!compact.get()
            on:click=return_to_check aria-label="Return to pronunciation check">
            <span class="check-spinner" aria-hidden="true"></span>
            <span>"Checking pronunciation"</span>
            <span class="check-clock">{elapsed}</span>
            <span aria-hidden="true">"↗"</span>
        </button>
    }
}

fn replay_row(
    state: PanelState,
    audio: Audio,
    i: usize,
    word: &Word,
    expand: bool,
) -> impl IntoView + use<> {
    let cue = &word.cue;
    let (from, to) = (cue.start_ms, cue.end_ms);
    let name = format!("{} · {}", cue.word, label(from, to));
    let replay = format!("Replay {name}");
    let reason = if word.flagged {
        "Azure flag"
    } else {
        "Lower accuracy"
    };
    let details = (!word.sounds.is_empty()).then(|| sounds::details(word));
    let legacy = word
        .sound
        .as_ref()
        .filter(|_| details.is_none())
        .map(|s| format!("Lowest sound score · {} · {}/100", s.symbol, s.accuracy));
    let excluded = move || state.excluded.with(|s| s.contains(&i));
    let toggle = move |_| {
        state.excluded.update(|s| {
            if !s.remove(&i) {
                s.insert(i);
            }
            let changed = state.original.with_value(|original| s != original);
            state.pending.set(changed);
            if let Some(auto) = state.automatic {
                auto.words.set(changed.then(
                    || json!({"clip":auto.clip,"excluded":s,"revision":state.revision.get_value()}),
                ));
            }
            state.inform("");
        });
    };
    let action = move || if excluded() { "Restore" } else { "Exclude" };
    let comparison = word.whisper_word.as_ref().map(|other| {
        view! {
            <div class="word-comparison">
                <div>"Azure heard "<strong>{cue.word.clone()}</strong></div>
                <div>"Whisper heard "<strong>{other.clone()}</strong></div>
            </div>
        }
    });
    let time = from / 1000;
    view! {
        <div class="speech-word" class:excluded=excluded>
            <button type="button" class="replay-word" aria-label=replay disabled=move||audio.get().is_none()
                on:click=move |_|play(audio,(from-1200).max(0),to+1200)>
                <svg aria-hidden="true" width="18" height="18" viewBox="0 0 20 20"><path fill="currentColor" d="M5 3v14l12-7z"/></svg>
            </button>
            <details class="word-details" open=expand>
                <summary>
                    <span class="cue-word">{cue.word.clone()}</span><time>{format!("{:02}:{:02}",time/60,time%60)}</time>
                    <small class:word-difference=comparison.is_some()>
                        {if comparison.is_some() {"Wording differs"} else {reason}}
                    </small>
                    <strong hidden=move||!excluded()>"Excluded from feedback"</strong>
                </summary>
                <div class="word-evidence">
                    {comparison}
                    <small>{format!("{reason} · Word accuracy {}/100",word.accuracy)}</small>
                    {legacy.map(|text|view!{<small>{text}</small>})}
                    {details}
                </div>
            </details>
            <button type="button" class="link-button" disabled=move||state.busy.get()||!state.refinement.editable.get()
                aria-label=move||format!("{} {name}",action()) on:click=toggle>{action}</button>
        </div>
    }
}

fn replay_list(state: PanelState, audio: Audio, words: Vec<Word>) -> impl IntoView {
    const PAGE_SIZE: usize = 12;
    let count = words.len();
    // Exclusions always address the original occurrence, even in a filtered view.
    let differences = words.iter().filter(|w| w.whisper_word.is_some()).count();
    let filtered = move || differences > 0 && state.differences_only.get();
    let total = move || if filtered() { differences } else { count };
    let pages = move || total().div_ceil(PAGE_SIZE);
    let heading = NodeRef::<leptos::html::Div>::new();
    let turn = move |page| {
        state.page.set(page);
        if let Some(el) = heading.get_untracked() {
            let _ = el.focus();
            el.scroll_into_view();
        }
    };
    let filter = move |only| {
        state.page.set(0);
        state.differences_only.set(only);
    };
    let range = move || {
        let start = state.page.get() * PAGE_SIZE;
        let n = total();
        if n == 1 {
            return if filtered() { "1 difference" } else { "1 word" }.to_owned();
        }
        format!("Words {}–{} of {n}", start + 1, (start + PAGE_SIZE).min(n))
    };
    (count > 0).then(|| view! {
        <div class="replay-list">
            {(differences>0).then(||view!{
                <div class="word-filters" role="group" aria-label="Filter replay examples">
                    <button type="button" class="secondary-button" aria-pressed=move||filtered().to_string()
                        on:click=move |_|filter(true)>{format!("Wording differs ({differences})")}</button>
                    <button type="button" class="secondary-button" aria-pressed=move||(!filtered()).to_string()
                        on:click=move |_|filter(false)>{format!("All ({count})")}</button>
                </div>
                <small class="word-hint">"Compare Azure with the original Whisper transcript where timings match. Either can be wrong."</small>
            })}
            <small class="word-hint" hidden=move||audio.get().is_some()>"Choose Load recording to replay these examples."</small>
            <div class="replay-range" node_ref=heading tabindex="-1">
                <strong aria-live="polite">{range}</strong>
                <span>{move||state.excluded.with(|s|format!("{} included · {} excluded",count-s.len(),s.len()))}</span>
            </div>
            {move || {
                let only=filtered();
                let first=state.page.get()*PAGE_SIZE;
                words.iter().enumerate()
                    .filter(|(_,w)|!only || w.whisper_word.is_some())
                    .skip(first).take(PAGE_SIZE).enumerate()
                    .map(|(row,(i,word))|replay_row(state,audio,i,word,only && row==0))
                    .collect_view()
            }}
            <nav class="replay-nav" aria-label="Replay words" hidden=move||{pages()<=1}>
                <button type="button" class="secondary-button" disabled=move||state.page.get()==0
                    on:click=move |_|turn(state.page.get_untracked().saturating_sub(1))>"Previous"</button>
                <span>{move||format!("Page {} of {}",state.page.get()+1,pages())}</span>
                <button type="button" class="secondary-button" disabled=move||{state.page.get()+1>=pages()}
                    on:click=move |_|turn(state.page.get_untracked()+1)>"Next"</button>
            </nav>
        </div>
    })
}
