//! Teacher-only evidence. Eligible feedback updates the private draft for review.
use super::*;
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
    start_ms: Option<i32>,
    end_ms: Option<i32>,
    stale: bool,
    attempts: Option<i32>,
    groq: bool,
    saved: Option<Vec<[i32; 2]>>,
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
    evidence: Evidence,
    suggestion: Option<String>,
    fluency_suggestion: Option<String>,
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

fn play(audio: Audio, start: i32, end: i32) {
    if let Some(player) = audio.get_untracked() {
        play_clip(&player, start, end);
    }
}

#[derive(Clone, Copy)]
struct PanelState {
    status: RwSignal<CheckStatus>,
    refinement: refinement::Controls,
    busy: RwSignal<bool>,
    azure_failed: RwSignal<bool>,
    note: RwSignal<String>,
    cues: RwSignal<Vec<Cue>>,
    evidence: RwSignal<Option<Evidence>>,
    suggestion: RwSignal<String>,
    retry: RwSignal<bool>,
    generated: RwSignal<bool>,
}

impl PanelState {
    fn start(self, message: &str) {
        self.busy.set(true);
        self.refinement.clear();
        self.cues.set(Vec::new());
        self.evidence.set(None);
        self.suggestion.set(String::new());
        self.retry.set(false);
        self.note.set(message.into());
    }

    fn finish(self, result: Result<(String, Vec<Cue>), &'static str>) {
        if self.busy.is_disposed() {
            return;
        }
        self.busy.set(false);
        let (message, cues) = result.unwrap_or_else(|message| (message.to_owned(), Vec::new()));
        self.note.set(message);
        self.cues.set(cues);
    }

    fn azure(self, desk: Desk, id: i64, start_ms: i32, end_ms: i32, retry: bool) {
        let current = self.status.get_untracked();
        let url = format!("{}/{id}", desk.url());
        let api = desk.api.with_validation("Check the audio and clip length.");
        self.start(if retry {
            "Preparing feedback with Groq…"
        } else if current
            .saved
            .as_ref()
            .is_some_and(|clips| clips.contains(&[start_ms, end_ms]))
        {
            "Opening saved assessment…"
        } else {
            "Checking pronunciation… Keep this review open."
        });
        spawn_local(async move {
            let body = json!({
                "attempts": current.attempts,
                "retry_feedback":retry,
                "start_ms": start_ms,
                "end_ms": end_ms
            });
            let response = api
                .send::<Findings>(Request::post(&format!("{url}/pronunciation")), Some(body))
                .await;
            if self.busy.is_disposed() {
                return;
            }
            let updated = api.send::<Detail>(Request::get(&url), None).await;
            if self.busy.is_disposed() {
                return;
            }
            self.azure_failed.set(response.is_err() || updated.is_err());
            let Ok(detail) = updated else {
                self.finish(Err(
                    "Could not refresh this review. Reopen it or check pauses locally.",
                ));
                return;
            };
            let latest = detail.pronunciation;
            let groq = latest.groq;
            let stale = latest.stale;
            self.status.set(latest);
            if detail.released.is_some() || stale {
                self.finish(Err("The review changed. No result shown."));
                return;
            }
            self.finish(match response {
                Ok(data) => {
                    self.retry.set(groq && data.suggestion.is_none());
                    self.generated.set(data.suggestion.is_some());
                    let update = if groq && let Some(note) = data.suggestion.as_deref() {
                        let flow = data
                            .fluency_suggestion
                            .as_deref()
                            .filter(|_| data.evidence.fluency.is_some());
                        self.refinement.receive(note, flow, !data.cached || retry)
                    } else if groq {
                        " Groq feedback is unavailable. Your comments are unchanged.".to_owned()
                    } else {
                        String::new()
                    };
                    self.suggestion.set(data.suggestion.unwrap_or_default());
                    self.evidence.set(Some(data.evidence));
                    let message = if data.cached {
                        "Saved assessment · No additional Azure usage."
                    } else {
                        "Assessment saved privately until you return feedback."
                    };
                    Ok((format!("{message}{update}"), vec![]))
                }
                Err(_) if retry => {
                    Err("Feedback unavailable. Reopen the saved assessment to try again.")
                }
                Err(_) => Err(
                    "Azure could not complete this check. Try again later or use Praat locally.",
                ),
            });
        });
    }
}

// Keep the explanation and the control state in sync, independently of API notices.
fn clip_issue(loaded: bool, start: i32, end: i32) -> Option<&'static str> {
    if !loaded {
        Some(
            "To enable playback and pronunciation checks, choose “Load recording” above and wait for the audio player.",
        )
    } else if start < 0 || end < 0 {
        Some("Enter both times in seconds, starting at 0 or later.")
    } else if end <= start {
        Some("Set End later than Start to select a clip.")
    } else if end > 86_400_000 {
        Some("Choose an end time within the first 24 hours of the recording.")
    } else if end - start < 1000 {
        Some("Select at least 1 second of speech.")
    } else if end - start > 180_000 {
        Some("This clip exceeds 3 minutes (180 seconds). Move Start forward or shorten End.")
    } else {
        None
    }
}

#[component]
pub(super) fn Panel(
    desk: Desk,
    id: i64,
    status: CheckStatus,
    audio: Audio,
    remaining: Signal<usize>,
    append: Callback<String>,
    refinement: refinement::Controls,
    checking: RwSignal<bool>,
) -> impl IntoView {
    let state = PanelState {
        status: RwSignal::new(status.clone()),
        busy: checking,
        refinement,
        azure_failed: RwSignal::new(false),
        note: RwSignal::new(String::new()),
        cues: RwSignal::new(Vec::<Cue>::new()),
        evidence: RwSignal::new(None),
        suggestion: RwSignal::new(String::new()),
        retry: RwSignal::new(false),
        generated: RwSignal::new(false),
    };
    let start = RwSignal::new(status.start_ms.unwrap_or(0));
    let end = RwSignal::new(status.end_ms.unwrap_or(0));
    let update = move |target: RwSignal<i32>, ms: i32| {
        target.set(ms);
        refinement.clear();
        state.azure_failed.set(false);
        state.note.set(String::new());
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
    let field =
        move |name: &'static str, target: RwSignal<i32>, input: NodeRef<leptos::html::Input>| {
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
                <label>{name}
                    <input node_ref=input type="number" min="0" step="0.001" max="86400"
                        value=(target.get_untracked() as f64 / 1000.).to_string()
                        on:input=move|ev| update(target, event_target_value(&ev).parse::<f64>()
                            .map(|s| (s * 1000.).round() as i32).unwrap_or(-1))/>
                    <button type="button" class="link-button" disabled=move||audio.get().is_none()
                        on:click=use_time>"Use current time"</button>
                </label>
            }
        };
    let issue = move || clip_issue(audio.get().is_some(), start.get(), end.get());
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
        if !saved()
            && !audio
                .get_untracked()
                .is_some_and(|player| to as f64 <= player.duration() * 1000.)
        {
            state.finish(Err(
                "Wait for the recording to load and select a range within it.",
            ));
            return;
        }
        state.azure(desk, id, from, to, false);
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
            state.finish(match result {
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
        <details class="voice-card pronunciation">
            <summary>"Pronunciation · Private listening checks"</summary>
            <p>"Select 1–180 seconds (up to 3 minutes) of learner speech. Listen first to exclude other speakers. Results stay private until cleared on feedback release. Scores never change grades."</p>
            <fieldset disabled=move||state.busy.get()||desk.busy.get()>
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
                <div class="course-actions">
                    {field("Start (seconds)",start,start_field)}{field("End (seconds)",end,end_field)}
                    <button type="button" class="secondary-button" aria-describedby="clip-guidance" disabled=move||issue().is_some()
                        on:click=move |_|play(audio,start.get_untracked(),end.get_untracked())>"Play selection"</button>
                </div>
                <p>{move||{
                    let p=state.status.get();
                    if p.stale{"Enrollment changed. Use Praat for this recording."}
                    else if saved(){"This clip has a saved assessment. Reopening it uses no Azure quota."}
                    else if !p.enabled{"Azure is unavailable. Praat can check pauses on this device."}
                    else if p.groq && refinement.enabled{"Azure receives only this clip. Groq updates untouched Fluency and coherence and Pronunciation comments. Your edits stay in place."}
                    else if p.groq{"Azure receives only the clip. Groq uses the scores and selected words to draft feedback."}
                    else {"Azure receives only the selected clip."}
                }}</p>
                <p id="clip-guidance" class="clip-guidance" role="status">{move || {
                    if desk.busy.get() {
                        "Wait for the review to finish updating."
                    } else if saved() && audio.get().is_none() {
                        "To replay words, choose “Load recording” above. Saved results are available now."
                    } else {
                        issue().unwrap_or_default()
                    }
                }}</p>
                <div class="course-actions">
                    <Show when=azure_available>
                        <button type="button" class="primary-button" on:click=azure
                            aria-describedby="clip-guidance" disabled=move||(!saved()&&issue().is_some())||!refinement.editable.get()>
                            {move||if saved(){"View saved assessment"}else{"Check with Azure"}}
                        </button>
                    </Show>
                    <Show when=offer_praat>
                        <button type="button" class="secondary-button" on:click=local aria-describedby="clip-guidance" disabled=move||issue().is_some()>"Check pauses with Praat"</button>
                    </Show>
                </div>
                <small>"If Azure cannot run, Praat checks pause timing only in this browser. No recording goes to the public demo. "
                    <a href="/pronunciation/NOTICE.txt" target="_blank" rel="noopener noreferrer">"Praat source and license"</a>
                </small>
            </fieldset>
            <p role="status">{move||state.note.get()}</p>
            {move||state.evidence.get().map(|data|{
                let retry=move |_| state.azure(desk,id,start.get_untracked(),end.get_untracked(),true);
                view!{
                    <article class="voice-card speech-results">
                        <h4>"Pronunciation assessment"</h4>
                        <dl>
                            <div><dt>"Word accuracy"</dt><dd>{format!("{}/100",data.accuracy)}</dd></div>
                            <div><dt>"Fluency"</dt><dd>{data.fluency.map(|n|format!("{n}/100")).unwrap_or_else(||"Unavailable".into())}</dd></div>
                            <div><dt>"Words assessed"</dt><dd>{data.words}</dd></div>
                            <div><dt>"Worth replaying"</dt><dd>{data.attention}</dd></div>
                        </dl>
                        <small>"Accuracy averages scored words. Fluency weights each utterance by word count. These scores do not determine an IELTS band."</small>
                        {if data.attention==0 {"No words were flagged or scored below 75. Listen for clarity, stress and rhythm across the answer."}
                         else {"Listen before giving feedback. Azure flags and scores below 75 are prompts for review. Up to 12 examples appear below."}}
                        {data.cues.into_iter().map(|word|{
                            let cue=word.cue;
                            let dismissed=RwSignal::new(false);
                            let replay=format!("{} · {}",cue.word,label(cue.start_ms,cue.end_ms));
                            let sound=word.sound.map(|s|format!("Lowest sound score · {} · {}/100",s.symbol,s.accuracy));
                            view!{<div class="speech-word" hidden=move||dismissed.get()>
                                <button type="button" class="link-button" disabled=move||audio.get().is_none()
                                    on:click=move |_|play(audio,(cue.start_ms-400).max(0),cue.end_ms+400)>{replay}</button>
                                <span><strong>{format!("{}/100",word.accuracy)}</strong>
                                    {if word.flagged{" · Azure flag"}else{" · Lower accuracy"}}<small>{sound}</small>
                                </span>
                                <button type="button" class="link-button" on:click=move |_|dismissed.set(true)>"Hide"</button>
                            </div>}
                        }).collect_view()}
                        <Show when=move||state.retry.get()>
                            <button type="button" class="secondary-button" disabled=move||state.busy.get()||state.suggestion.with(|s|!s.is_empty()) on:click=retry>"Retry Groq feedback"</button>
                        </Show>
                        {(!refinement.enabled).then(||view!{
                        <label>{move||if state.generated.get(){"Groq practice note · Edit before adding"}else{"Practice note"}}
                            <textarea rows="4" maxlength="1000" prop:value=move||state.suggestion.get()
                                on:input=move|ev|state.suggestion.set(event_target_value(&ev))></textarea>
                        </label>
                        <small>"Check the wording against the recording. Add the note to the Pronunciation field to save your edits. Your existing feedback stays in place."</small>
                        <div class="course-actions">
                            <button type="button" class="secondary-button" disabled=move||state.suggestion.with(|s|s.trim().is_empty()||s.trim().chars().count()>remaining.get())||desk.busy.get()
                                on:click=move |_|{append.run(state.suggestion.get_untracked().trim().to_owned());state.suggestion.set(String::new());state.note.set("Added to Pronunciation below. Review it before sharing.".into())}>"Add to Pronunciation"</button>
                            <button type="button" class="link-button" on:click=move |_|state.suggestion.set(String::new())>"Dismiss note"</button>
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
    }
}
