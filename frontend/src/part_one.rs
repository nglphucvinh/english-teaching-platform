//! Automatic private previews are opt-in per new Tools upload. A missing
//! duration always falls back to timestamp selection, never an assumed clip.
use super::*;

fn duration_ms(seconds: f64) -> Option<i32> {
    if !seconds.is_finite() || seconds <= 0. {
        return None;
    }
    let ms = (seconds * 1000.).floor() as i32;
    // Do not round a recording just over three minutes into the automatic path.
    Some(if seconds > 180. { ms.max(180_001) } else { ms })
}

pub(super) fn clock(ms: i32) -> String {
    let base = format!("{}:{:02}", ms / 60000, ms / 1000 % 60);
    if ms % 1000 == 0 {
        base
    } else {
        format!("{base}.{:03}", ms % 1000)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Whole,
    Select,
    Later,
}

#[derive(Clone, Copy)]
pub(super) struct Upload {
    pub audio: Audio,
    duration: RwSignal<Option<i32>>,
    choice: RwSignal<Choice>,
    start: RwSignal<i32>,
    end: RwSignal<i32>,
    loaded: RwSignal<bool>,
}

impl Upload {
    pub fn new(file: Attachment) -> Self {
        let this = Self {
            audio: Audio::new(),
            duration: RwSignal::new(None),
            choice: RwSignal::new(Choice::Whole),
            start: RwSignal::new(0),
            end: RwSignal::new(0),
            loaded: RwSignal::new(false),
        };
        Effect::new(move |_| {
            let selected = file.audio.with(Option::is_some);
            this.duration.set(None);
            this.choice.set(Choice::Whole);
            this.loaded.set(false);
            this.start.set(0);
            this.end.set(0);
            if selected {
                let ready = this.loaded;
                if let Ok(timer) = set_timeout_with_handle(
                    move || {
                        ready.try_set(true);
                    },
                    std::time::Duration::from_secs(5),
                ) {
                    on_cleanup(move || timer.clear());
                }
            }
        });
        this
    }

    pub fn measure(self, seconds: f64) {
        if let Some(ms) = duration_ms(seconds) {
            self.duration.set(Some(ms));
            self.loaded.set(true);
        }
    }

    fn selected(self) -> Option<[i32; 2]> {
        let duration = self.duration.get()?;
        match self.choice.get() {
            Choice::Whole if (1000..=180_000).contains(&duration) => Some([0, duration]),
            Choice::Select => Some([self.start.get(), self.end.get()]),
            _ => None,
        }
    }

    pub fn ready(self) -> bool {
        self.loaded.get()
            && self.duration.get().is_none_or(|d| d >= 1000)
            && (self.choice.get() != Choice::Select
                || pronunciation::clip_issue(
                    true,
                    self.duration.get().unwrap_or_default() as f64 / 1000.,
                    self.start.get(),
                    self.end.get(),
                )
                .is_none())
    }

    pub fn plan(self) -> Value {
        json!({"duration_ms":self.duration.get_untracked(),"clip":untrack(||self.selected())})
    }
}

#[component]
pub(super) fn Options(plan: Upload, enabled: Signal<bool>, file: Attachment) -> impl IntoView {
    let modal = NodeRef::<leptos::html::Dialog>::new();
    let first = NodeRef::<leptos::html::Input>::new();
    let last = NodeRef::<leptos::html::Input>::new();
    let long = move || plan.duration.get().is_some_and(|d| d > 180_000);
    let shown = StoredValue::new(false);
    Effect::new(move |_| {
        if !long() {
            shown.set_value(false);
            return;
        }
        if enabled.get()
            && !shown.get_value()
            && let Some(dialog) = modal.get()
        {
            plan.choice.set(Choice::Later);
            if dialog.show_modal().is_ok() {
                shown.set_value(true)
            }
        }
    });
    let choose = move |next| {
        if let Some(dialog) = modal.get_untracked() {
            dialog.close()
        }
        plan.choice.set(next);
        if next == Choice::Select {
            request_animation_frame(move || {
                if let Some(el) = first.get_untracked() {
                    let _ = el.focus();
                }
            });
        }
    };
    let field = move |label: &'static str,
                      target: RwSignal<i32>,
                      node: NodeRef<leptos::html::Input>| {
        view! {<div class="clip-time">
            <label>{label}<input type="number" node_ref=node min="0" max="86400" step="0.001"
              value=(target.get_untracked() as f64 / 1000.).to_string()
              on:input=move|ev|target.set(event_target_value(&ev).parse::<f64>().map(|n|(n*1000.).round() as i32).unwrap_or(-1)) /></label>
            <button type="button" class="link-button" aria-label=format!("Use current time for {label}")
                on:click=move|_|if let (Some(audio),Some(el))=(plan.audio.get_untracked(),node.get_untracked()){
                    let ms=(audio.current_time()*1000.).floor() as i32;
                    el.set_value(&(ms as f64/1000.).to_string());target.set(ms);
                }>"Use current time"</button>
        </div>}
    };
    let selecting = move || plan.choice.get() == Choice::Select;
    view! {
        <dialog node_ref=modal class="voice-confirm part-one-dialog" aria-labelledby="part-one-title" aria-describedby="part-one-description">
            <h3 id="part-one-title">"Choose up to 3 minutes for pronunciation"</h3>
            <p id="part-one-description">{move||format!("This recording is {} long. Groq will transcribe the whole recording. Azure will check only the section you choose.",clock(plan.duration.get().unwrap_or_default()))}</p>
            <p>"Choose a section where only the learner speaks. You can also save now and choose timestamps later."</p>
            <div class="course-actions">
                <button class="primary-button" type="button" on:click=move|_|choose(Choice::Select)>"Select timestamps"</button>
                <button class="link-button" type="button" on:click=move|_|choose(Choice::Later)>"Choose after saving"</button>
            </div>
        </dialog>
        <Show when=move||enabled.get()&&file.audio.with(Option::is_some)>
            <div class="part-one-choice" class:deferred=move||!selecting()&&(long()||plan.duration.get().is_none())>
                <div class="p1-row" role="status">
                <strong>{move||match plan.duration.get(){
                    None if !plan.loaded.get()=>"Checking recording length…".to_owned(),
                    None=>"Unknown length · Choose timestamps after saving".to_owned(),
                    Some(d) if d<1000=>"Choose a recording at least one second long.".to_owned(),
                    Some(_) if selecting()=>"Check a selected clip".to_owned(),
                    Some(_) if long()=>"Choose a clip after saving".to_owned(),
                    Some(_)=>"Automatic pronunciation check".to_owned()
                }}</strong>
                <span class="p1-pill" hidden=move||selecting()||!plan.duration.get().is_some_and(|ms|(1000..=180000).contains(&ms))>"✓ Whole recording"</span>
                </div>
                <Show when=move||plan.duration.get().is_some_and(|d|d>=1000)>
                    <Show when=move||!selecting()>
                        <small>{move||if long(){"Groq will transcribe the full recording. Azure will wait for your selection.".to_owned()}
                            else{format!("Azure will check the full {} for pronunciation and pace. If the examiner also speaks, select only the learner’s speech.",clock(plan.duration.get().unwrap_or_default()))}}</small>
                        <button class="link-button" type="button" on:click=move|_|choose(Choice::Select)>"Select timestamps"</button>
                    </Show>
                    <Show when=selecting>
                        <small>"Select 1–180 seconds where only the learner speaks."</small>
                        <div class="clip-controls">
                            {field("Start (seconds)",plan.start,first)}
                            {field("End (seconds)",plan.end,last)}
                            <div class="clip-actions">
                                <span role="status">{move||if plan.ready(){format!("{} – {} · {} s",clock(plan.start.get()),clock(plan.end.get()),(plan.end.get()-plan.start.get()) as f64/1000.)}else{"Choose 1–180 seconds within the recording.".into()}}</span>
                                <button type="button" class="secondary-button" disabled=move||!plan.ready()
                                    on:click=move|_|pronunciation::play(plan.audio,plan.start.get_untracked(),plan.end.get_untracked())>"Play selection"</button>
                            </div>
                        </div>
                        <button type="button" class="link-button" on:click=move|_|choose(if long(){Choice::Later}else{Choice::Whole})>
                            {move||if long(){"Choose after saving"}else{"Use whole recording"}}
                        </button>
                    </Show>
                </Show>
            </div>
        </Show>
    }
}

pub(super) fn stage_index(stage: Option<&str>) -> usize {
    match stage {
        Some("azure") => 1,
        Some("coaching" | "transcripts") => 2,
        Some("overall") => 3,
        _ => 0,
    }
}

pub(super) fn stage_label(stage: Option<&str>) -> &'static str {
    match stage {
        Some("azure") => "Checking pronunciation and pace with Azure…",
        Some("coaching") => "Updating fluency and pronunciation…",
        Some("transcripts") => "Updating answer notes and IELTS comments…",
        Some("overall") => "Writing overall feedback…",
        _ => "Preparing the transcript and answer notes…",
    }
}

#[derive(Clone, Copy)]
pub(super) struct Controls {
    pub clip: Option<[i32; 2]>,
    pub resume: bool,
    pub words: RwSignal<Option<Value>>,
    pub submit: Callback<Value>,
    pub allowed: Signal<bool>,
}

#[component]
pub(super) fn Column(guided: bool, children: Children) -> impl IntoView {
    if guided {
        view! {<div class="p1-column">{children()}</div>}.into_any()
    } else {
        children().into_any()
    }
}

// Preserve the existing controls for manual and course reviews. The guided
// editor keeps secondary tools reachable without interrupting transcript review.
#[component]
pub(super) fn Extra(compact: bool, summary: &'static str, children: Children) -> impl IntoView {
    if compact {
        view! {<details class="review-extra"><summary>{summary}</summary>{children()}</details>}
            .into_any()
    } else {
        children().into_any()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn duration_threshold_uses_the_unrounded_value() {
        use super::duration_ms;
        assert_eq!(duration_ms(f64::NAN), None);
        assert_eq!(duration_ms(f64::INFINITY), None);
        assert_eq!(duration_ms(0.999), Some(999));
        assert_eq!(duration_ms(147.989), Some(147989));
        assert_eq!(duration_ms(180.), Some(180000));
        assert_eq!(duration_ms(180.00001), Some(180001));
    }
}
