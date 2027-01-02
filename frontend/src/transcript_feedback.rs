//! Teacher-initiated comparisons live only in the mounted editor. Accepted edits use normal draft autosave.
use super::*;
use ielts_feedback::refinement::{Refinement, Style};

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Answer(usize),
    Batch,
}

#[derive(Clone, Copy)]
pub(super) struct Updates {
    pub desk: Desk,
    pub id: i64,
    pub draft: drafts::Draft,
    pub controls: refinement::Controls,
    pub answers: RwSignal<Vec<Answer>>,
    pub tracking: RwSignal<Option<Tracking>>,
    pub style: RwSignal<Option<Style>>,
    pub blocked: Signal<bool>,
    pub enabled: bool,
    pub session: Session,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Session {
    scope: RwSignal<Option<Scope>>,
    selected: RwSignal<Vec<Target>>,
    comparison: RwSignal<Vec<Proposal>>,
    apply: RwSignal<Vec<Target>>,
    busy: RwSignal<bool>,
    error: RwSignal<&'static str>,
    limited: RwSignal<bool>,
    request: StoredValue<u64>,
    version: StoredValue<i64>,
    overall: RwSignal<bool>,
}

#[derive(Clone)]
struct Proposal {
    target: Target,
    before: String,
    after: String,
    flow: Option<Refinement>,
}

fn name(target: Target) -> String {
    match target {
        Target::Answer(i) => format!("Answer {}", i + 1),
        Target::Coherence => "Fluency and coherence · organization only".into(),
        Target::Vocabulary => "Lexical resource".into(),
        Target::Grammar => "Grammatical range and accuracy".into(),
    }
}

impl Updates {
    fn style_name(self) -> &'static str {
        feedback_style::label(self.style.with(|s| s.as_ref().is_some_and(|s| s.simple)))
    }

    fn ready(self) -> bool {
        self.enabled
            && self.tracking.with(Option::is_some)
            && self.draft.ready()
            && self.controls.editable.get()
            && !self.blocked.get()
    }

    fn reset(self) {
        let s = self.session;
        s.request.update_value(|n| *n += 1);
        s.scope.set(None);
        s.busy.set(false);
        s.error.set("");
        s.comparison.set(vec![]);
        s.overall.set(false);
    }

    pub fn watch(self) {
        // No comparison survives edits, conflicts, audio checks or restores.
        Effect::new(move |_| {
            self.answers.track();
            self.controls.criteria.track();
            self.style.track();
            self.ready();
            self.reset();
        });
    }

    fn changed(self, i: usize) -> bool {
        self.tracking.with(|t| {
            t.as_ref()
                .is_some_and(|t| self.answers.with(|a| t.changed(i, &a[i].transcript)))
        })
    }

    fn current(self, target: Target) -> String {
        match target {
            Target::Answer(i) => self.answers.with(|a| a[i].note.clone()),
            _ => self
                .controls
                .criteria
                .with(|c| c[target.criterion().unwrap()].clone()),
        }
    }

    fn proposal(self, target: Target, suggestion: String) -> Proposal {
        let before = self.current(target);
        let mut flow = None;
        let after = if target == Target::Coherence {
            flow = self.controls.history.get_untracked();
            Refinement::revise_flow(&mut flow, &before, &suggestion)
        } else {
            suggestion
        };
        Proposal {
            target,
            before,
            after,
            flow,
        }
    }

    fn generate(self) {
        let s = self.session;
        let targets = s.selected.get_untracked();
        if !self.ready()
            || targets.is_empty()
            || s.limited.get_untracked()
            || s.busy.get_untracked()
        {
            return;
        }
        let revision = s.request.get_value();
        let version = self.draft.version();
        s.version.set_value(version);
        let url = format!("{}/{}/overall", self.desk.url(), self.id);
        let body = json!({"version":version,"transcript_update":targets});
        s.busy.set(true);
        s.error.set("");
        s.comparison.set(vec![]);
        spawn_local(async move {
            let result = self
                .desk
                .api
                .with_conflict("This review changed. Reopen it to check.")
                .send::<Vec<String>>(Request::post(&url), Some(body))
                .await;
            if s.request.try_get_value() != Some(revision) {
                return;
            }
            if !self.ready() || version != self.draft.version() {
                self.reset();
                return;
            }
            s.busy.set(false);
            match result {
                Ok(values) if values.len() == targets.len() => {
                    let proposals: Vec<_> = targets
                        .into_iter()
                        .zip(values)
                        .map(|(target, v)| self.proposal(target, v))
                        .collect();
                    // Choosing what to generate never opts a teacher into
                    // replacing a batch of already edited comments.
                    s.apply.set(match s.scope.get_untracked() {
                        Some(Scope::Answer(i)) => vec![Target::Answer(i)],
                        _ => Vec::new(),
                    });
                    s.comparison.set(proposals);
                }
                Err(accounts::USAGE_LIMIT) => {
                    s.limited.set(true);
                    s.error.set(
                        "Daily suggestion limit reached. Edit manually or reopen after 00:00 UTC.",
                    );
                }
                Err(accounts::EXTERNAL_FAILURE | accounts::BUSY) | Ok(_) => s
                    .error
                    .set("Groq couldn’t suggest an update. Your feedback is unchanged."),
                Err(reason) => s.error.set(reason),
            }
        });
    }

    // Only notes shown in the comparison can be acknowledged. Other
    // transcripts are evidence for the criteria, not reviewed answer notes.
    fn compares_notes(self) -> bool {
        self.session
            .comparison
            .with(|rows| rows.iter().any(|p| matches!(p.target, Target::Answer(_))))
    }

    fn finish(self, keep: bool) {
        let s = self.session;
        let rows = s.comparison.get_untracked();
        if !self.ready()
            || s.version.get_value() != self.draft.version()
            || rows.iter().any(|p| p.before != self.current(p.target))
        {
            self.reset();
            return;
        }
        let Some(mut history) = self.tracking.get_untracked() else {
            return;
        };
        let selected = s.apply.get_untracked();
        let jump = s.overall.get_untracked();
        for p in rows {
            if keep {
                if let Target::Answer(i) = p.target {
                    self.answers
                        .with_untracked(|a| history.keep(i, &a[i].transcript));
                }
            } else if selected.contains(&p.target) && p.fits() {
                match p.target {
                    Target::Answer(i) => self.answers.update(|a| {
                        let row = &mut a[i];
                        history.accept_note(i, &row.transcript, &mut row.note, p.after);
                    }),
                    target => {
                        let i = target.criterion().unwrap();
                        self.controls.criteria.update(|c| {
                            history.accept_criterion(
                                i,
                                &mut c[i],
                                p.after,
                                &self.controls.history.get_untracked(),
                            )
                        });
                        if target == Target::Coherence {
                            self.controls.history.set(p.flow);
                            self.controls.alternatives.update(|a| a[0] = None);
                        }
                    }
                }
            }
        }
        if !keep || self.compares_notes() {
            self.tracking.set(Some(history));
        }
        if !keep {
            self.controls.text_changed.run(());
        }
        self.reset();
        if jump
            && let Some(field) =
                document().get_element_by_id(&format!("speaking-overall-{}", self.id))
        {
            field.scroll_into_view_with_bool(false);
        }
    }

    fn undo(self, target: Target) {
        let Some(mut history) = self.tracking.get_untracked() else {
            return;
        };
        let mut flow = self.controls.history.get_untracked();
        match target {
            Target::Answer(i) => self
                .answers
                .update(|a| history.undo(target, &mut a[i].note, &mut flow)),
            _ => {
                self.controls.criteria.update(|c| {
                    history.undo(target, &mut c[target.criterion().unwrap()], &mut flow)
                });
                if target == Target::Coherence {
                    self.controls.history.set(flow);
                    self.controls.alternatives.update(|a| a[0] = None);
                }
            }
        }
        self.tracking.set(Some(history));
        self.controls.text_changed.run(());
    }

    pub fn undo_button(self, target: Target) -> impl IntoView {
        view! {
            <Show when=move|| self.tracking.with(|h|h.as_ref().is_some_and(|h|h.can_undo(target,&self.current(target))))>
                <div class="course-actions refinement-change">
                    <small>"Updated from corrected transcript"</small>
                    <button class="link-button" type="button" on:click=move|_|self.undo(target)>
                        {format!("Undo {} feedback update",match target {Target::Coherence=>"organization".to_owned(), _=>name(target)})}
                    </button>
                </div>
            </Show>
        }
    }
}

impl Proposal {
    fn fits(&self) -> bool {
        self.after.chars().count() <= 2000
    }
}

fn choice(
    items: RwSignal<Vec<Target>>,
    target: Target,
    label: String,
    disabled: bool,
) -> impl IntoView {
    view! {
        <label class="toggle"><input type="checkbox" disabled=disabled
            prop:checked=move||items.with(|v|v.contains(&target))
            on:change=move|e|items.update(|v|{
                v.retain(|&t|t!=target);
                if event_target_checked(&e){v.push(target);}
            }) />{label}</label>
    }
}

#[component]
fn Compare(updates: Updates, batch: bool) -> impl IntoView {
    let s = updates.session;
    let comparing = move || s.comparison.with(|v| !v.is_empty());
    let failed = move || !s.error.get().is_empty();
    view! {
        <div class="feedback-style transcript-comparison">
            <div role="status">{move||if s.busy.get(){"Drafting feedback from saved transcripts…"}else{""}}</div>
            <p class="error-message" role="alert" hidden=move||!failed()>{move||s.error.get()}</p>
            <Show when=comparing>
                <strong aria-live="polite">{move||format!("AI suggestion · {}",updates.style_name())}</strong>
                {batch.then(||view!{
                    <small>"Choose the updates to apply. Unchecked comments stay as written."</small>
                    <button type="button" class="link-button" on:click=move|_|s.apply.set(s.comparison.with_untracked(|v|
                        v.iter().filter(|p|p.fits()).map(|p|p.target).collect()))>"Select all updates"</button>
                })}
                {move||s.comparison.get().into_iter().map(|p|{
                    let fits=p.fits();
                    view!{
                        <div class="overall-suggestion">
                            {batch.then(||choice(s.apply,p.target,format!("Use update for {}",name(p.target)),!fits))}
                            <div class="voice-grid">
                                <p><strong>"Current"</strong>{p.before}</p>
                                <p><strong>"Suggested"</strong>{p.after}</p>
                            </div>
                            {(!fits).then(||view!{<small>"This would exceed the field limit. Copy the part you want into your comment."</small>})}
                        </div>
                    }
                }).collect_view()}
                {batch.then(||view!{
                    <small>{move||if updates.compares_notes(){
                        "Keep current feedback clears reminders only for the answer notes shown here."
                    }else{
                        "Only IELTS comments are shown. Answer reminders will stay until you review those notes."
                    }}</small>
                })}
                <div class="course-actions">
                    <button class="primary-button" type="button" disabled=move||!updates.ready()||s.apply.with(Vec::is_empty)
                        on:click=move|_|updates.finish(false)>{if batch{"Apply selected updates"}else{"Use suggestion"}}</button>
                    <button class="secondary-button" type="button" on:click=move|_|updates.finish(true)>
                        {move||if !batch{"Keep mine"}else if updates.compares_notes(){"Keep current feedback"}else{"Keep current IELTS comments"}}
                    </button>
                    <button class="link-button" type="button" on:click=move|_|updates.generate()>"Try again"</button>
                </div>
            </Show>
            <div class="course-actions" hidden=comparing>
                <button class="secondary-button" type="button" hidden=move||s.busy.get()||s.limited.get()||(!batch&&!failed())
                    disabled=move||s.selected.with(Vec::is_empty)||!updates.ready() on:click=move|_|updates.generate()>
                    {move||if failed(){"Retry"}else{"Preview feedback updates"}}
                </button>
                <button class="link-button" type="button" on:click=move|_|updates.reset()>"Cancel"</button>
            </div>
        </div>
    }
}

#[component]
pub(super) fn Batch(updates: Updates) -> impl IntoView {
    let s = updates.session;
    let open = move || s.scope.get() == Some(Scope::Batch);
    let count = updates.answers.with_untracked(Vec::len);
    let empty = move |i: usize| updates.answers.with(|a| a[i].transcript.trim().is_empty());
    let changed = Memo::new(move |_| {
        (0..count)
            .filter(|&i| updates.changed(i))
            .collect::<Vec<_>>()
    });
    let summary = move || {
        let rows = changed.get();
        match rows.len() {
            0 => "Review answer feedback and IELTS comments".to_owned(),
            1 => format!("Transcript changed for answer {}", rows[0] + 1),
            n => format!(
                "{n} transcripts changed · Review feedback for answers {}",
                rows.iter()
                    .map(|i| (i + 1).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    };
    let start = move |_| {
        s.selected.set(
            changed
                .get_untracked()
                .into_iter()
                .filter(|&i| !empty(i))
                .map(Target::Answer)
                .collect(),
        );
        s.scope.set(Some(Scope::Batch));
    };
    view! {
        <div class="feedback-style transcript-batch">
            <div class="course-actions">
                <strong>{summary}</strong>
                <button class="secondary-button" type="button" aria-expanded=move||open().to_string()
                    hidden=open disabled=move||!updates.ready()||s.scope.get().is_some()||s.limited.get()||(0..count).all(empty)
                    on:click=start>"Review feedback updates"</button>
            </div>
            <small>{move||format!("{} · Suggestions send saved questions and transcripts to Groq and may incur charges. No audio is sent.",updates.style_name())}</small>
            <Show when=move||s.limited.get()><small>"Daily limit reached. Reopen after 00:00 UTC for more suggestions."</small></Show>
            <Show when=open>
                <Show when=move||!s.busy.get()&&s.comparison.with(Vec::is_empty)>
                    <fieldset class="style-choices">
                        <legend>"Answer feedback"</legend>
                        {(0..count).map(|i|choice(s.selected,Target::Answer(i),
                            format!("Answer {}{}",i+1,if empty(i){" · No transcript"}else{""}),empty(i))).collect_view()}
                    </fieldset>
                    <fieldset class="style-choices">
                        <legend>"IELTS comments · Uses all nonempty answers"</legend>
                        {Target::CRITERIA.map(|t|choice(s.selected,t,name(t),false)).into_iter().collect_view()}
                    </fieldset>
                    <small>"Pronunciation and pace need audio and stay unchanged. If your fluency comment was edited, new advice is added below it."</small>
                    <label class="toggle"><input type="checkbox" prop:checked=move||s.overall.get()
                        on:change=move|e|s.overall.set(event_target_checked(&e)) />"Review overall feedback next"</label>
                    <small>"After choosing updates, you can request a separate practice goal from your four saved IELTS comments."</small>
                </Show>
                <Compare updates=updates batch=true/>
            </Show>
        </div>
    }
}

#[component]
pub(super) fn AnswerFields(
    updates: Updates,
    i: usize,
    private: bool,
    compact: bool,
    children: Children,
) -> impl IntoView {
    let s = updates.session;
    let answers = updates.answers;
    let tracking = updates.tracking;
    let target = Target::Answer(i);
    let transcript = move || answers.with(|a| a[i].transcript.clone());
    let original = move || {
        tracking.with(|t| {
            t.as_ref()
                .map(|h| h.original(i).to_owned())
                .unwrap_or_default()
        })
    };
    let paste = RwSignal::new(false);
    let replacement = RwSignal::new(String::new());
    let first_input = StoredValue::new(true);
    let edit = move |text: String, remember: bool| {
        if remember && tracking.with_untracked(Option::is_some) {
            tracking.update(|h| {
                if let Some(h) = h {
                    h.remember(i, transcript());
                }
            });
        }
        updates.controls.text_changed.run(());
        answers.update(|a| a[i].transcript = text);
    };
    let close = move || {
        paste.set(false);
        replacement.set(String::new());
    };
    let remaining = move || {
        50000usize.saturating_sub(answers.with(|a| {
            a.iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, r)| r.transcript.chars().count())
                .sum::<usize>()
        }))
    };
    let too_long = move || replacement.with(|t| t.chars().count()) > remaining();
    let cannot_restore =
        move || transcript() == original() || original().chars().count() > remaining();
    let showing = move || s.scope.get() == Some(Scope::Answer(i));
    let suggest = move |_| {
        s.scope.set(Some(Scope::Answer(i)));
        s.selected.set(vec![target]);
        updates.generate();
    };
    let note_id = format!("answer-note-{}-{i}", updates.id);
    let (before, tools) = if compact {
        (None, Some(children()))
    } else {
        (Some(children()), None)
    };
    view! {
        {before}
        <label class="answer-transcript"><span class:p1-sr=compact>{if private{"Transcript"}else{"Student transcript"}}</span><textarea rows=if compact{"3"}else{"4"} maxlength="50000"
            prop:value=transcript on:focus=move|_|first_input.set_value(true)
            on:input=move|e|{edit(event_target_value(&e),first_input.get_value());first_input.set_value(false);} /></label>
        <part_one::Extra compact=compact summary="Answer note and transcript tools">
        {tools}
        <Show when=move||tracking.with(Option::is_some)>
            <div class="feedback-style transcript-tools">
                <div class="course-actions">
                    <button class="link-button" type="button" aria-expanded=move||paste.get().to_string()
                        on:click=move|_|if paste.get_untracked(){close()}else{paste.set(true)}>"Paste transcript"</button>
                    <button class="link-button" type="button" hidden=move||!tracking.with(|t|t.as_ref().is_some_and(|h|h.can_restore(i)))
                        disabled=move||tracking.with(|t|t.as_ref().is_some_and(|h|h.restore_size(i)>remaining()))
                        on:click=move|_|{
                            let previous=tracking.try_update(|t|t.as_mut()?.restore(i)).flatten();
                            if let Some(text)=previous { edit(text,false);close(); }
                        }>"Undo transcript change"</button>
                </div>
                <Show when=move||paste.get()>
                    <div class="overall-suggestion">
                        <label>"Replacement transcript"<textarea rows="4" prop:value=move||replacement.get()
                            on:input=move|e|replacement.set(event_target_value(&e)) /></label>
                        <small>"Check against the recording. Keep the words as spoken, including grammar mistakes. Correct transcription errors only."</small>
                        <small role="alert" hidden=move||!too_long()>"All transcripts together can contain up to 50,000 characters."</small>
                        <div class="course-actions">
                            <button type="button" class="secondary-button" disabled=move||too_long()||replacement.with(|v|v.trim().is_empty()||*v==transcript())
                                on:click=move|_|{edit(replacement.get_untracked(),true);close();}>"Replace transcript"</button>
                            <button type="button" class="link-button" on:click=move|_|close()>"Cancel"</button>
                        </div>
                    </div>
                </Show>
                <details>
                    <summary>{move||if tracking.with(|h|h.as_ref().is_some_and(|t|t.generated)){"View original transcript"}else{"View saved version"}}</summary>
                    <p class="task-copy">{original}</p>
                    <button type="button" class="link-button" disabled=cannot_restore on:click=move|_|{edit(original(),true);close();}>"Restore this version"</button>
                </details>
            </div>
        </Show>
        <div class="answer-feedback">
            <div class="course-actions">
                <label for=note_id.clone()>"Feedback on this answer"</label>
                {updates.enabled.then(||view!{
                    <button class="secondary-button overall-generate" type="button" hidden=showing
                        aria-label=format!("Suggest update for answer {}",i+1)
                        disabled=move||!updates.ready()||s.scope.get().is_some()||s.limited.get()||transcript().trim().is_empty()||paste.get()
                        on:click=suggest><Icon name="Suggest"/>"Suggest update"</button>
                })}
            </div>
            {updates.enabled.then(||view!{
                <small class="overall-changed" role="status" hidden=move||!updates.changed(i)>"Transcript changed. Your feedback may need updating."</small>
                <small>{move||format!("{} · Groq uses this saved question and transcript. Charges may apply.",updates.style_name())}</small>
            })}
            <textarea id=note_id rows="2" maxlength="2000" prop:value=move||answers.with(|a|a[i].note.clone())
                on:input=move|e|{
                    updates.controls.text_changed.run(());
                    tracking.update(|h|if let Some(h)=h {h.forget(target);});
                    answers.update(|a|a[i].note=event_target_value(&e));
                } />
            <Show when=showing><Compare updates=updates batch=false /></Show>
            {updates.undo_button(target)}
        </div>
        </part_one::Extra>
    }
}
