//! Optional teacher-only review cues. The draft and released report never include these results.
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

#[derive(Clone, Copy, Default, Deserialize)]
pub(super) struct Permission {
    enabled: bool,
    version: i64,
    start_ms: Option<i32>,
    end_ms: Option<i32>,
    allowed: bool,
    attempts: Option<i32>,
}

#[derive(Clone, Deserialize)]
struct Cue {
    start_ms: i32,
    end_ms: i32,
    word: String,
}

#[derive(Deserialize)]
struct Findings {
    cues: Vec<Cue>,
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

#[component]
pub(super) fn Student(desk: Desk, id: i64, permission: Permission, audio: Audio) -> impl IntoView {
    let grant = permission.allowed;
    let change = move |_| {
        desk.load(
            None,
            Some((
                Request::put(&format!("{}/{id}/pronunciation/consent", desk.url())),
                json!({"version":permission.version,"allow":!grant}),
                None,
            )),
        );
    };
    permission.start_ms.zip(permission.end_ms).map(|(start,end)|view!{
        <article class="voice-card">
            <h4>"Microsoft Azure · Pronunciation only"</h4>
            <p>{format!("Your teacher selected {} of the recording. If you agree, they can send this clip to Microsoft Azure Speech for private pronunciation review. Your voice and words may identify you.", label(start,end))}</p>
            <p>"This is optional and separate from transcription. You can leave it unapproved or withdraw it later. Withdrawal stops future checks but cannot recall audio already sent."</p>
            <div class="course-actions">
                <button type="button" class="link-button" disabled=move||audio.get().is_none()
                    on:click=move |_|play(audio,start,end)>"Play selected clip"</button>
                <button type="button" class="secondary-button" disabled=move||desk.busy.get()||(!grant&&(!permission.enabled||!desk.active))
                    on:click=change>{if grant{"Withdraw Azure permission"}else{"Allow Azure for this clip"}}</button>
            </div>
        </article>
    })
}

#[derive(Clone, Copy)]
struct PanelState {
    permission: RwSignal<Permission>,
    busy: RwSignal<bool>,
    azure_failed: RwSignal<bool>,
    note: RwSignal<String>,
    cues: RwSignal<Vec<Cue>>,
}

impl PanelState {
    fn start(self, message: &str) {
        self.busy.set(true);
        self.cues.set(Vec::new());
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

    fn azure(self, desk: Desk, id: i64, action: Action) {
        let grant = self.permission.get_untracked();
        let url = format!("{}/{id}", desk.url());
        let endpoint = format!("{url}/pronunciation");
        let api = desk
            .api
            .with_validation("Check clip length, audio and remaining attempts.");
        self.start(match action {
            Action::Ask(..) => "Requesting permission…",
            Action::Refresh => "Checking permission…",
            Action::Assess => "Checking with Azure… Keep this review open.",
        });
        spawn_local(async move {
            let response = match action {
                Action::Ask(start, end) => {
                    let body = json!({"start_ms": start, "end_ms": end, "version": grant.version});
                    api.send::<i64>(Request::put(&endpoint), Some(body))
                        .await
                        .map(|_| {
                            (
                                "Permission requested. Check again after the student responds."
                                    .into(),
                                vec![],
                            )
                        })
                }
                Action::Refresh => Ok(("Permission refreshed.".into(), vec![])),
                Action::Assess => {
                    let body = json!({
                        "version": grant.version,
                        "attempts": grant.attempts,
                        "learner_only": true
                    });
                    api.send::<Findings>(Request::post(&endpoint), Some(body)).await.map(|data| {
                        let message = if data.cues.is_empty() {
                            "Azure suggested no words to replay. Check the recording yourself."
                        } else {
                            "Azure · Replay these words to check clarity. The recognized words can be wrong."
                        };
                        (message.into(), data.cues)
                    })
                }
            };
            if self.busy.is_disposed() {
                return;
            }
            let updated = api.send::<Detail>(Request::get(&url), None).await;
            if self.busy.is_disposed() {
                return;
            }
            if matches!(action, Action::Assess) {
                self.azure_failed.set(response.is_err() || updated.is_err());
            }
            let Ok(detail) = updated else {
                self.finish(Err(
                    "Could not confirm permission. Reopen the review or check pauses locally.",
                ));
                return;
            };
            let latest = detail.pronunciation;
            self.permission.set(latest);
            if detail.released.is_some()
                || (matches!(action, Action::Assess)
                    && (!latest.allowed || latest.version != grant.version))
            {
                self.finish(Err("The review or permission changed. No result shown."));
            } else {
                self.finish(response.map_err(|message| {
                    if matches!(action, Action::Assess) {
                        "Azure could not complete this check. Check permission and limits, or use Praat locally."
                    } else {
                        message
                    }
                }));
            }
        });
    }
}

#[derive(Clone, Copy)]
enum Action {
    Ask(i32, i32),
    Refresh,
    Assess,
}

#[component]
pub(super) fn Panel(desk: Desk, id: i64, permission: Permission, audio: Audio) -> impl IntoView {
    let state = PanelState {
        permission: RwSignal::new(permission),
        busy: RwSignal::new(false),
        azure_failed: RwSignal::new(false),
        note: RwSignal::new(String::new()),
        cues: RwSignal::new(Vec::<Cue>::new()),
    };
    let start = RwSignal::new(permission.start_ms.unwrap_or(0));
    let end = RwSignal::new(permission.end_ms.unwrap_or(0));
    let update = move |target: RwSignal<i32>, ms: i32| {
        target.set(ms);
        state.azure_failed.set(false);
        state.note.set(String::new());
        state.cues.set(vec![]);
    };
    let field = move |name: &'static str, target: RwSignal<i32>| {
        view! {
            <label>{name}
                <input type="number" min="0" step="0.001" max="86400"
                    prop:value=move||if target.get()<0{String::new()}else{(target.get() as f64/1000.).to_string()}
                    on:change=move|ev|update(target,event_target_value(&ev).parse::<f64>().map(|s|(s*1000.).round() as i32).unwrap_or(-1))/>
                <button type="button" class="link-button" disabled=move||audio.get().is_none()
                    on:click=move |_|if let Some(player)=audio.get_untracked(){update(target,(player.current_time()*1000.).floor() as i32)}>
                    "Use current time"</button>
            </label>
        }
    };
    let valid = move || {
        start.get() >= 0
            && end.get() <= 86_400_000
            && (1000..=60_000).contains(&end.get().saturating_sub(start.get()))
    };
    let selected = move || {
        let grant = state.permission.get();
        (grant.start_ms, grant.end_ms) == (Some(start.get()), Some(end.get()))
    };
    let azure_available = move || {
        let grant = state.permission.get();
        grant.enabled && grant.attempts.unwrap_or(3) < 3
    };
    let offer_praat = move || {
        !azure_available()
            || !selected()
            || !state.permission.get().allowed
            || state.azure_failed.get()
    };
    let azure = move |_| {
        let (from, to) = (start.get_untracked(), end.get_untracked());
        if !audio
            .get_untracked()
            .is_some_and(|player| to as f64 <= player.duration() * 1000.)
        {
            state.finish(Err(
                "Wait for the recording to load and select a range within it.",
            ));
            return;
        }
        let grant = state.permission.get_untracked();
        let check = grant.allowed && (grant.start_ms, grant.end_ms) == (Some(from), Some(to));
        let prompt = if check {
            format!(
                "I listened to {} and confirmed only this learner speaks. Send this clip to Microsoft Azure Speech now? Each check consumes quota.",
                label(from, to)
            )
        } else {
            format!(
                "Ask this student to allow Microsoft Azure Speech to check {}? They will see the questions and can play the entire recording. Any earlier clip permission will be reset.",
                label(from, to)
            )
        };
        if window().confirm_with_message(&prompt).unwrap_or(false) {
            state.azure(
                desk,
                id,
                if check {
                    Action::Assess
                } else {
                    Action::Ask(from, to)
                },
            );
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
            <p>"Load the recording and select 1–60 seconds of learner speech. Listen first to exclude other speakers. These temporary cues are visible only to you and never affect grades."</p>
            <fieldset disabled=move||state.busy.get()||desk.busy.get()>
                <div class="course-actions">
                    {field("Start (seconds)",start)}{field("End (seconds)",end)}
                    <button type="button" class="secondary-button" disabled=move||!valid()||audio.get().is_none()
                        on:click=move |_|play(audio,start.get_untracked(),end.get_untracked())>"Play selection"</button>
                </div>
                <p>{move||{
                    let p=state.permission.get();
                    if !p.enabled{"Azure is unavailable. Praat can check pauses on this device.".to_owned()}
                    else if p.attempts.unwrap_or_default()>=3{"Azure check limit reached for this recording.".to_owned()}
                    else if let Some((a,b))=p.start_ms.zip(p.end_ms){
                        format!("Azure · {} for {}. {} of 3 checks used.",if p.allowed{"Permission granted"}else{"Waiting for permission"},label(a,b),p.attempts.unwrap_or_default())
                    }else{"Azure checks pronunciation after the student approves this clip.".to_owned()}
                }}</p>
                <div class="course-actions">
                    <Show when=azure_available>
                        <button type="button" class="primary-button" on:click=azure
                            disabled=move||!valid()||audio.get().is_none()||(selected()&&!state.permission.get().allowed)>
                            {move||if selected()&&state.permission.get().allowed{"Check with Azure"}else{"Ask for Azure permission"}}
                        </button>
                        <button type="button" class="link-button" on:click=move |_|state.azure(desk,id,Action::Refresh)>"Refresh permission"</button>
                    </Show>
                    <Show when=offer_praat>
                        <button type="button" class="secondary-button" on:click=local disabled=move||!valid()||audio.get().is_none()>"Check pauses with Praat"</button>
                    </Show>
                </div>
                <small>"If Azure cannot run, Praat checks pause timing only in this browser. No recording goes to the public demo. "
                    <a href="/pronunciation/NOTICE.txt" target="_blank" rel="noopener noreferrer">"Praat source and license"</a>
                </small>
            </fieldset>
            <p role="status">{move||state.note.get()}</p>
            <div class="course-actions">{move||state.cues.get().into_iter().map(|cue|{
                let text=format!("{} · {}",cue.word,label(cue.start_ms,cue.end_ms));
                view!{<button type="button" class="link-button" on:click=move |_|play(audio,(cue.start_ms-400).max(0),cue.end_ms+400)>{text}</button>}
            }).collect_view()}</div>
        </details>
    }
}
