use super::*;
use leptos::wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    BlobEvent, File, FilePropertyBag, MediaRecorder, MediaRecorderOptions, MediaStream,
    MediaStreamConstraints, MediaStreamTrack, Url,
};

const LIMIT: f64 = 24_000_000.0;
const RECORD_ERROR: &str =
    "Could not record. Allow microphone access over HTTPS or upload audio instead.";

#[wasm_bindgen::prelude::wasm_bindgen(module = "/src/clip.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn waveform(player: &web_sys::HtmlAudioElement) -> Result<js_sys::Uint8Array, JsValue>;
}

fn elapsed(seconds: f64) -> String {
    let total = seconds as u32;
    format!("{}:{:02}", total / 60, total % 60)
}

pub(super) fn play(player: &web_sys::HtmlAudioElement) {
    if let Ok(started) = player.play() {
        // Pausing or changing recordings before playback starts rejects this promise.
        spawn_local(async move {
            let _ = JsFuture::from(started).await;
        });
    }
}

#[component]
fn Player(
    url: String,
    label: String,
    #[prop(optional)] timeline: bool,
    #[prop(optional)] node: NodeRef<leptos::html::Audio>,
) -> impl IntoView {
    let cleanup = url.clone();
    on_cleanup(move || {
        let _ = Url::revoke_object_url(&cleanup);
    });
    if !timeline {
        return view! {<audio node_ref=node controls src=url preload="metadata" aria-label=label></audio>}.into_any();
    }
    let bars = RwSignal::new(Vec::<u8>::new());
    let playing = RwSignal::new(false);
    let time = RwSignal::new(0.);
    let total = RwSignal::new(0.);
    let custom = move || bars.with(|v| !v.is_empty());
    let load = move |_| {
        if let Some(player) = node.get_untracked() {
            total.set(player.duration());
            spawn_local(async move {
                if let Ok(samples) = waveform(&player).await {
                    bars.try_set(samples.to_vec());
                }
            });
        }
    };
    let toggle = move |_| {
        if let Some(player) = node.get_untracked() {
            if player.paused() {
                play(&player);
            } else {
                let _ = player.pause();
            }
        }
    };
    view! {
        <audio node_ref=node controls hidden=custom src=url preload="metadata" aria-label=label
            on:loadedmetadata=load on:play=move |_|playing.set(true) on:error=move |_|bars.set(Vec::new()) on:pause=move |_|playing.set(false)
            on:timeupdate=move|ev|time.set(event_target::<web_sys::HtmlAudioElement>(&ev).current_time())></audio>
        <div class="p1-player" aria-live="off" hidden=move||!custom()>
            <button type="button" on:click=toggle aria-label=move||if playing.get(){"Pause recording"}else{"Play recording"}>
                <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
                    <path fill="currentColor" d=move||if playing.get(){"M5 3h4v14H5zm7 0h4v14h-4z"}else{"M6 3v14l11-7z"} />
                </svg>
            </button>
            <div class="p1-wave">
                {move||bars.with(|values| values.iter().enumerate().map(|(i,h)|{
                    let fraction = i as f64 / values.len() as f64;
                    view!{<span aria-hidden="true" style:height=format!("{h}px") class:heard=move||time.get().gt(&(total.get()*fraction))></span>}
                }).collect_view())}
                <input aria-label="Playback position" type="range" min="0" step="0.1"
                    max=move||total.get() prop:value=move||time.get() aria-valuetext=move||elapsed(time.get())
                    on:input=move|ev|if let Some(player)=node.get_untracked(){
                        let seconds=event_target::<HtmlInputElement>(&ev).value_as_number();
                        player.set_current_time(seconds);
                        time.set(seconds);
                    } />
            </div>
            <span>{move||format!("{} / {}",elapsed(time.get()),elapsed(total.get()))}</span>
        </div>
    }.into_any()
}

#[component]
pub(super) fn Playback(
    api: Api,
    course: Option<i64>,
    id: i64,
    attempt: i32,
    #[prop(optional)] auto_load: bool,
    #[prop(optional)] node: NodeRef<leptos::html::Audio>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let audio = RwSignal::new(None::<String>);
    let load = move || {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set("");
        spawn_local(async move {
            let url = format!("{}/assignment-files/{id}", workspace_url(course));
            let result = lessons::file_blob(api, &url).await;
            if busy.is_disposed() {
                return;
            }
            busy.set(false);
            match result.and_then(|blob| {
                Url::create_object_url_with_blob(&blob)
                    .map_err(|_| "Unable to play this recording.")
            }) {
                Ok(url) => audio.set(Some(url)),
                Err(message) => error.set(message),
            }
        });
    };
    if auto_load {
        load();
    }
    view! {
        <div class="audio-player" aria-live="polite">
            <Show when=move||audio.with(Option::is_none)>
                <button type="button" class="secondary-button" disabled=move||busy.get() on:click=move|_|load()>
                    {move||if busy.get(){"Loading audio…"}else{"Load recording"}}
                </button>
            </Show>
            {move||audio.get().map(|url|view!{<Player node=node url=url timeline=auto_load label=if attempt==0{"Speaking exercise recording".to_owned()}else{format!("Submitted recording for attempt {attempt}")} />})}
            <Show when=move||!error.get().is_empty()><p role="alert" class="error-message">{move||error.get()}</p></Show>
        </div>
    }
}

// Own the browser resources for exactly as long as the answer form is mounted.
struct Microphone(MediaStream);
impl Drop for Microphone {
    fn drop(&mut self) {
        stop_tracks(&self.0);
    }
}
fn stop_tracks(stream: &MediaStream) {
    for track in stream.get_tracks().iter() {
        track.unchecked_into::<MediaStreamTrack>().stop();
    }
}

struct Session {
    recorder: MediaRecorder,
    _mic: Microphone,
    _data: Closure<dyn FnMut(BlobEvent)>,
    _stop: Closure<dyn FnMut()>,
    _error: Closure<dyn FnMut()>,
    timeout: leptos::leptos_dom::helpers::TimeoutHandle,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.timeout.clear();
        self.recorder.set_ondataavailable(None);
        self.recorder.set_onstop(None);
        self.recorder.set_onerror(None);
        let _ = self.recorder.stop();
    }
}

#[derive(Clone, Copy)]
struct Capture {
    file: Attachment,
    recording: RwSignal<bool>,
    error: RwSignal<&'static str>,
    session: StoredValue<Option<Session>, LocalStorage>,
    request: RwSignal<u64>,
    consent: Option<RwSignal<bool>>,
}
impl Capture {
    fn choose(self, selected: Option<File>) {
        if let Some(consent) = self.consent {
            consent.set(false);
        }
        self.file.key.set(None);
        self.file.uploaded.set(None);
        self.file.audio.set(None);
        self.error.set("");
        if let Some(file) = selected {
            let name = file.name().to_ascii_lowercase();
            if ![".wav", ".mp3", ".webm", ".m4a"]
                .iter()
                .any(|ext| name.ends_with(ext))
                || file.size() == 0.0
                || file.size() > LIMIT
            {
                self.error
                    .set("Choose a non-empty WAV, MP3, WebM or M4A file up to 24 MB.");
            } else {
                self.file.audio.set(Some(file));
            }
        }
    }

    fn stop(self) {
        self.session.with_value(|s| {
            if let Some(session) = s {
                let _ = session.recorder.stop();
                stop_tracks(&session.recorder.stream());
            }
        });
    }

    async fn start(self, request: u64) -> Result<(), JsValue> {
        if !js_sys::Reflect::has(&window(), &JsValue::from_str("MediaRecorder"))? {
            return Err(JsValue::NULL);
        }
        let (mime, name) = [
            ("audio/webm;codecs=opus", "recording.webm"),
            ("audio/mp4", "recording.m4a"),
        ]
        .into_iter()
        .find(|(mime, _)| MediaRecorder::is_type_supported(mime))
        .ok_or(JsValue::NULL)?;
        let constraints = MediaStreamConstraints::new();
        constraints.set_audio_bool(true);
        let devices = window().navigator().media_devices()?;
        let stream = JsFuture::from(devices.get_user_media_with_constraints(&constraints)?).await?;
        let mic = Microphone(stream.dyn_into()?);
        // Permission can resolve after the student cancels or leaves this form.
        // Dropping the late stream immediately stops every track.
        if self.request.try_get_untracked() != Some(request) {
            return Ok(());
        }
        let options = MediaRecorderOptions::new();
        options.set_mime_type(mime);
        options.set_audio_bits_per_second(96_000);
        let recorder =
            MediaRecorder::new_with_media_stream_and_media_recorder_options(&mic.0, &options)?;
        let chunks = js_sys::Array::new();
        let pieces = chunks.clone();
        let data = Closure::<dyn FnMut(BlobEvent)>::new(move |event: BlobEvent| {
            if let Some(blob) = event.data() {
                pieces.push(&blob);
            }
        });
        let source = mic.0.clone();
        let stop = Closure::<dyn FnMut()>::new(move || {
            stop_tracks(&source);
            if self.recording.is_disposed() {
                return;
            }
            self.recording.set(false);
            if !self.error.get_untracked().is_empty() {
                return;
            }
            let opts = FilePropertyBag::new();
            opts.set_type(mime);
            match File::new_with_blob_sequence_and_options(&chunks, name, &opts) {
                Ok(file) => self.choose(Some(file)),
                Err(_) => self.error.set(RECORD_ERROR),
            }
        });
        let source = mic.0.clone();
        let error = Closure::<dyn FnMut()>::new(move || {
            stop_tracks(&source);
            self.recording.try_set(false);
            self.error.try_set(RECORD_ERROR);
        });
        recorder.set_ondataavailable(Some(data.as_ref().unchecked_ref()));
        recorder.set_onstop(Some(stop.as_ref().unchecked_ref()));
        recorder.set_onerror(Some(error.as_ref().unchecked_ref()));
        let timeout =
            set_timeout_with_handle(move || self.stop(), std::time::Duration::from_secs(600))?;
        let session = Session {
            recorder,
            _mic: mic,
            _data: data,
            _stop: stop,
            _error: error,
            timeout,
        };
        session.recorder.start()?;
        self.session.set_value(Some(session));
        Ok(())
    }
}

#[component]
pub(super) fn AudioInput(
    file: Attachment,
    recording: RwSignal<bool>,
    #[prop(optional)] consent: Option<RwSignal<bool>>,
    #[prop(optional)] upload_only: bool,
    #[prop(optional)] timeline: bool,
    #[prop(optional)] preview_audio: NodeRef<leptos::html::Audio>,
) -> impl IntoView {
    let error = RwSignal::new("");
    let capture = Capture {
        file,
        recording,
        error,
        session: StoredValue::new_local(None),
        request: RwSignal::new(0),
        consent,
    };
    let ready = RwSignal::new(false);
    // Hidden classroom tools keep answers mounted. Release the microphone on navigation.
    let stop = move || {
        if ready.get_untracked() {
            capture.stop();
        } else {
            capture.request.update(|id| *id += 1);
            recording.set(false);
        }
    };
    if let Some(nav) = use_context::<Navigation>() {
        Effect::new(move |_| {
            if (nav.page.get() != Page::Course || nav.section.get() != "Assignments")
                && recording.get_untracked()
            {
                stop();
            }
        });
    }
    let start = move |_| {
        capture.session.set_value(None);
        capture.request.update(|id| *id += 1);
        let request = capture.request.get_untracked();
        error.set("");
        ready.set(false);
        recording.set(true);
        spawn_local(async move {
            let result = capture.start(request).await;
            if capture.request.try_get_untracked() != Some(request) {
                return;
            }
            if result.is_err() {
                recording.set(false);
                error.set(RECORD_ERROR)
            } else {
                ready.set(true)
            }
        });
    };
    view! {
        <div class="audio-input">
            {if timeline {
                view!{<div class="p1-row">
                    <strong>"Speaking recording"</strong>
                    <span class="p1-success" hidden=move||file.audio.with(Option::is_none)>"✓ Ready"</span>
                </div>}.into_any()
            } else {
                view!{<strong>"Speaking recording"</strong>}.into_any()
            }}
            <small hidden=move||timeline&&file.audio.with(Option::is_some)>{if upload_only{"Upload WAV, MP3, WebM or M4A up to 24 MB. Check the recording before saving."}else{"Record up to 10 minutes or upload WAV, MP3, WebM or M4A up to 24 MB. Preview before submitting."}}</small>
            <div class="course-actions" hidden=upload_only>
                <Show when=move||recording.get() fallback=move||view!{
                    <button class="secondary-button" type="button" on:click=start disabled=move||file.audio.with(Option::is_some)>"Record audio"</button>
                }>
                    <button class="confirm-button" type="button" on:click=move|_|stop()>
                        {move||if ready.get(){"Stop recording"}else{"Cancel microphone request"}}
                    </button>
                </Show>
            </div>
            <label hidden=move||upload_only && file.audio.with(Option::is_some)>"Upload audio"<input type="file" disabled=move||recording.get() || file.audio.with(Option::is_some) accept=".wav,.mp3,.webm,.m4a"
                on:change=move|e|{
                    let input=event_target::<HtmlInputElement>(&e);
                    capture.choose(input.files().and_then(|files|files.get(0)));
                    input.set_value("");
                } /></label>
            <For each=move||file.audio.get() key=|file| (file.name(),file.last_modified() as i64,file.size() as i64)
                children=move|file| {
                    let url=Url::create_object_url_with_blob(&file);
                    let player=url.ok().map(|url|view!{<Player node=preview_audio timeline=timeline url=url label="Preview your speaking recording".to_owned() />});
                    let remove=view!{<button type="button" class="link-button" on:click=move|_|capture.choose(None)>"Remove recording"</button>};
                    if timeline {
                        view!{<div class="p1-row audio-name"><span>{file.name()}</span>{remove}</div>{player}}.into_any()
                    } else {
                        view!{<strong>{file.name()}</strong>{player}{remove}}.into_any()
                    }
                } />
            <Show when=move||!error.get().is_empty()><p class="error-message" role="alert">{move||error.get()}</p></Show>
        </div>
    }
}

#[component]
pub(super) fn Transcript(
    panel: Panel,
    id: i64,
    attempt: i64,
    allowed: bool,
    provider: Option<SpeechProvider>,
    has_draft: bool,
    text: RwSignal<String>,
    include: RwSignal<bool>,
    generating: RwSignal<bool>,
) -> impl IntoView {
    let error = RwSignal::new("");
    let saved = RwSignal::new(has_draft);
    let generate = move |_| {
        if generating.get_untracked() || !text.with_untracked(String::is_empty) {
            return;
        }
        generating.set(true);
        error.set("");
        let url = format!("{}/{attempt}/transcript", panel.history(id));
        spawn_local(async move {
            let response = panel
                .api
                .with_conflict("A draft is already in progress. Refresh assignments shortly.")
                .send::<String>(Request::post(&url), None)
                .await;
            if generating.is_disposed() {
                return;
            }
            generating.set(false);
            match response {
                Ok(draft) => {
                    text.set(draft);
                    saved.set(true);
                }
                Err(message) => error.set(message),
            }
        });
    };
    view! {
        <div class="transcript-editor">
            <strong>"Transcript review"</strong>
            {if !allowed{
                view!{<small>"The student did not opt in to AI transcription. You can write a transcript manually."</small>}.into_any()
            }else if provider.is_none() && !has_draft{
                view!{<small>"Automatic transcription is unavailable. You can write a transcript manually."</small>}.into_any()
            }else{
                view!{
                    <Show when=move||!saved.get()>
                        <small>{format!("Generate a draft by sending this recording to {}. Check it against the audio before sharing.",provider.unwrap_or_default().name())}</small>
                        <button type="button" class="secondary-button" disabled=move||generating.get() || !text.with(String::is_empty)
                            on:click=generate>{move||if generating.get(){"Generating draft…"}else{"Generate draft"}}</button>
                    </Show>
                    <Show when=move||saved.get()><small>"Private AI draft. Check the wording against the recording and correct any mistakes."</small></Show>
                }.into_any()
            }}
            <Show when=move||!error.get().is_empty()><p role="alert" class="error-message">{move||error.get()}" You can still enter a transcript manually."</p></Show>
            <label>"Transcript (optional)"<textarea rows="6" maxlength="50000" disabled=move||generating.get()
                prop:value=move||text.get() on:input=move|e|{text.set(event_target_value(&e));include.set(false);} /></label>
            <label class="toggle"><input type="checkbox" prop:checked=move||include.get()
                disabled=move||generating.get() || text.with(|v|v.trim().is_empty())
                on:change=move|e|include.set(event_target_checked(&e)) />"I reviewed this transcript. Share it with feedback."</label>
            <small>"Edits autosave privately. Confirm sharing again after reopening. Unchecked transcripts are discarded when you return feedback."</small>
        </div>
    }
}
