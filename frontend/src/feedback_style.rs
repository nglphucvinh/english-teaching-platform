//! A per-review choice. Unaccepted rewrites exist only in this editor.
use super::*;
use ielts_feedback::refinement::{BeforeRewrite, Comments, Overall, Style};

pub(super) fn label(simple: bool) -> &'static str {
    if simple {
        "Simple English (A2)"
    } else {
        "Standard English"
    }
}

#[component]
pub(super) fn OptionField(simple: RwSignal<bool>) -> impl IntoView {
    view! {
        <div class="feedback-style">
            <label class="toggle">
                <input type="checkbox" aria-describedby="simple-feedback-hint"
                    prop:checked=move||simple.get() on:change=move|e|simple.set(event_target_checked(&e)) />
                "Use simple English for feedback (A2)"
            </label>
            <small id="simple-feedback-hint">"Groq will use everyday words, short sentences and clear examples. The transcript and scores stay the same."</small>
            <details>
                <summary>"See an example"</summary>
                <p aria-live="polite"><strong>{move||label(simple.get())}</strong>" · "
                    {move||if simple.get() {
                        "Say what you like. Then say why. Try “I like jeans because they are comfortable.”"
                    }else{
                        "Expand your answer by giving a reason for your preference. For example, “I like jeans because they are comfortable.”"
                    }}
                </p>
            </details>
        </div>
    }
}

#[component]
pub(super) fn Change(
    desk: Desk,
    id: i64,
    draft: drafts::Draft,
    controls: refinement::Controls,
    answers: RwSignal<Vec<Answer>>,
    message: RwSignal<String>,
    overall: RwSignal<Option<Overall>>,
    style: RwSignal<Option<Style>>,
    switching: RwSignal<bool>,
    blocked: Signal<bool>,
) -> impl IntoView {
    let simple = move || style.with(|s| s.as_ref().is_some_and(|s| s.simple));
    let open = RwSignal::new(false);
    let target = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new("");
    let notice = RwSignal::new("");
    let request = StoredValue::new(0_u64);
    let suggestion = RwSignal::new(None::<(Comments, Comments)>);
    let selected = RwSignal::new(Vec::<bool>::new());
    let comparing = move || suggestion.with(Option::is_some);
    let ready = move || draft.ready() && !blocked.get() && !switching.get();
    let reset = move || {
        request.update_value(|n| *n += 1);
        open.set(false);
        busy.set(false);
        error.set("");
        suggestion.set(None);
    };
    // Invalidate immediately on edits, including before autosave changes state.
    Effect::new(move |_| {
        answers.track();
        controls.criteria.track();
        message.track();
        reset();
    });
    Effect::new(move |_| {
        if !draft.ready() || blocked.get() {
            reset();
        }
    });
    let current = move || Comments {
        notes: answers.with_untracked(|a| a.iter().map(|a| a.note.clone()).collect()),
        criteria: controls.criteria.get_untracked(),
        feedback: message.get_untracked(),
    };
    let generate = move |_| {
        if !ready() || busy.get() || simple() == target.get() {
            return;
        }
        let revision = request.get_value();
        let source = current();
        let body =
            json!({"version":draft.version(),"rewrite_simple_english":target.get_untracked()});
        let url = format!("{}/{id}/overall", desk.url());
        busy.set(true);
        error.set("");
        spawn_local(async move {
            let result = desk
                .api
                .with_conflict("This review changed. Reopen it to check.")
                .send::<Comments>(Request::post(&url), Some(body))
                .await;
            if request.try_get_value() != Some(revision) {
                return;
            }
            if source != current() {
                reset();
                return;
            }
            busy.set(false);
            match result {
                Ok(new) if new == source => {
                    error.set("The wording is already the same. Your feedback is unchanged.")
                }
                Ok(new) => {
                    selected.set(vec![false; new.notes.len() + 5]);
                    suggestion.set(Some((source, new)));
                }
                Err(accounts::USAGE_LIMIT) => {
                    error.set("Daily suggestion limit reached. Try again after 00:00 UTC.")
                }
                Err(accounts::EXTERNAL_FAILURE | accounts::BUSY) => error.set(
                    "Groq couldn’t rewrite the feedback. Try again or keep your current feedback.",
                ),
                Err(reason) => error.set(reason),
            }
        });
    };
    let replace = move |next: BeforeRewrite, previous: Option<BeforeRewrite>| {
        let simple = !simple();
        controls.invalidate.run(());
        controls.clear();
        switching.set(true);
        answers.update(|rows| {
            for (a, note) in rows.iter_mut().zip(next.comments.notes) {
                a.note = note;
            }
        });
        controls.criteria.set(next.comments.criteria);
        controls.history.set(next.refinement);
        overall.set(next.overall);
        message.set(next.comments.feedback);
        style.set(Some(Style { simple, previous }));
        reset();
    };
    let any = move || selected.with(|items| items.iter().any(|&v| v));
    let apply = move |_| {
        if !ready() || !any() {
            return;
        }
        let Some((source, new)) = suggestion.get_untracked() else {
            return;
        };
        // The click may run before an effect can close a stale comparison.
        if current() != source {
            reset();
            notice.set("Feedback changed. Preview the rewrite again.");
            return;
        }
        let previous = BeforeRewrite {
            comments: source,
            refinement: controls.history.get_untracked(),
            overall: overall.get_untracked(),
        };
        let mut comments = previous.comments.clone();
        for ((text, proposal), use_it) in comments
            .fields_mut()
            .zip(new.fields())
            .zip(selected.get_untracked())
        {
            if use_it {
                text.clone_from(proposal);
            }
        }
        // A teacher-curated mix may include earlier pacing advice. Future clip
        // checks offer replacements instead of appending to it automatically.
        let tracking = if comments.feedback == previous.comments.feedback {
            previous.overall.clone()
        } else {
            Some(Overall::new(&comments.criteria))
        };
        replace(
            BeforeRewrite {
                comments,
                refinement: None,
                overall: tracking,
            },
            Some(previous),
        );
        notice.set("Selected feedback updated. Review it before sharing.");
    };
    let undo = move |_| {
        if ready()
            && let Some(previous) = style.get_untracked().and_then(|s| s.previous)
        {
            replace(previous, None);
            notice.set("Previous feedback and style restored.");
        }
    };
    view! {
        <div class="feedback-style">
            <div class="course-actions">
                <strong>"Feedback style · "{move||label(simple())}</strong>
                <button type="button" class="link-button" aria-expanded=move||open.get().to_string()
                    disabled=move||!ready() on:click=move|_|{
                        if open.get_untracked(){reset();}else{target.set(!simple());notice.set("");open.set(true);}
                    }>"Change"</button>
                <button type="button" class="link-button" disabled=move||!ready() on:click=undo
                    hidden=move||open.get()||!style.with(|s|s.as_ref().is_some_and(|s|s.previous.is_some()))>"Undo feedback rewrite"</button>
            </div>
            <small hidden=move||!blocked.get()>"Finish the pronunciation check and save or dismiss pending changes first."</small>
            <div role="status">{move||if busy.get(){"Rewriting feedback…"}else if comparing(){"Compare the wording. Select only the changes you want."}else{notice.get()}}</div>
            <Show when=move||open.get()>
                <fieldset class="style-choices" disabled=move||busy.get()||comparing()>
                    <legend>"Choose a feedback style"</legend>
                    {[false,true].into_iter().map(|value|view!{
                        <label class="toggle"><input type="radio" name=format!("feedback-style-{id}") prop:checked=move||target.get()==value
                            on:change=move|_|target.set(value) />{label(value)}</label>
                    }).collect_view()}
                </fieldset>
                <small>"Groq receives the saved answer notes, IELTS comments and overall feedback, including your edits. No audio or transcript is sent again. A preview may incur charges."</small>
                <p role="alert" class="error-message" hidden=move||error.get().is_empty()>{move||error.get()}</p>
                {move||suggestion.get().map(|(old,new)|{
                    let names=(1..=old.notes.len()).map(|i|format!("Answer {i}"))
                        .chain(ielts_feedback::Rubric::Speaking.criteria().map(str::to_owned))
                        .chain(["Overall feedback".to_owned()]);
                    let rows=old.fields().zip(new.fields()).zip(names).enumerate()
                        .filter(|(_,((a,b),_))|a!=b)
                        .map(|(i,((a,b),name))|view!{
                            <article class="voice-card">
                                <label class="toggle"><input type="checkbox" prop:checked=move||selected.with(|v|v[i])
                                    on:change=move|e|selected.update(|v|v[i]=event_target_checked(&e)) />"Use rewrite for "{name}</label>
                                <div class="voice-grid">
                                    <p><strong>"Current"</strong>{a.clone()}</p>
                                    <p><strong>{label(target.get_untracked())}</strong>{b.clone()}</p>
                                </div>
                            </article>
                        }).collect_view();
                    let changed=old.fields().zip(new.fields()).map(|(a,b)|a!=b).collect::<Vec<_>>();
                    view!{
                        <div class="rewrite-comparison">
                            <button type="button" class="link-button" on:click=move|_|selected.set(changed.clone())>"Select all changes"</button>
                            {rows}
                            <small>"Unselected comments stay as written. Future suggestions use the new style. You can undo until your next text edit."</small>
                        </div>
                    }
                })}
                <div class="course-actions">
                    <button class="secondary-button" type="button" hidden=comparing disabled=move||!ready()||busy.get()||target.get()==simple()
                        on:click=generate>"Preview rewritten feedback"</button>
                    <button class="primary-button" type="button" hidden=move||!comparing() disabled=move||!ready()||!any()
                        on:click=apply>"Apply selected feedback"</button>
                    <button class="link-button" type="button" on:click=move|_|{reset();notice.set("Kept your feedback and style.");}>"Keep current feedback"</button>
                </div>
            </Show>
        </div>
    }
}
