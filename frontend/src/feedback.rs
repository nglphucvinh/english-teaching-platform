use super::*;
use ielts_feedback::{
    Annotation, CATEGORIES, Estimates, MAX_NOTES, MAX_QUOTE, Marking, Released, Rubric,
    byte_offset, normalize,
};
use serde_json::Value;

#[derive(Clone, Copy)]
pub(super) struct Editor {
    pub marking: RwSignal<Marking>,
    pub approved: RwSignal<bool>,
}

impl Editor {
    pub fn new() -> Self {
        Self {
            marking: RwSignal::new(Marking::default()),
            approved: RwSignal::new(false),
        }
    }
    // Merely opening a pre-rubric draft must not change its version or retention.
    pub fn draft(self, mut fields: Value) -> Value {
        self.marking.with(|m| {
            if m.has_rubric() || !m.annotations.is_empty() {
                fields["marking"] = serde_json::json!(m);
            }
        });
        fields
    }

    pub fn restore(self, data: &Value) {
        self.approved.set(false);
        self.marking
            .set(serde_json::from_value(data["marking"].clone()).unwrap_or_default());
    }
    pub fn ready(self) -> bool {
        self.marking
            .with(|m| m.complete() && (!m.has_rubric() || self.approved.get()))
    }
}

fn estimates(e: &Estimates) -> String {
    [
        ("Task 1", e.task1),
        ("Task 2", e.task2),
        ("Writing", e.writing),
        ("Speaking", e.speaking),
    ]
    .into_iter()
    .filter_map(|(name, score)| score.map(|v| format!("{name} {v:.1}")))
    .collect::<Vec<_>>()
    .join(" · ")
}

#[component]
pub(super) fn Rubrics(
    editor: Editor,
    writing: bool,
    speaking: bool,
    #[prop(optional)] private: bool,
) -> impl IntoView {
    let marking = editor.marking;
    view! {
        <fieldset class="ielts">
            <legend>"IELTS practice estimates (optional)"</legend>
            <small>{if private{"Enter your own scores. Each criterion has equal weight."}else{"Choose the tasks you assessed. Each criterion has equal weight. Course points stay separate."}}</small>
            {Rubric::ALL.into_iter().filter(|kind|if *kind==Rubric::Speaking{speaking}else{writing}).map(|kind|{
                let enabled=move||marking.with(|m|m.scores(kind).is_some());
                view!{
                    <label class="toggle"><input type="checkbox" prop:checked=enabled on:change=move|ev|{
                        editor.approved.set(false);
                        marking.update(|m|*m.scores_mut(kind)=event_target_checked(&ev).then_some([None;4]));
                    }/>{kind.label()}</label>
                    <Show when=enabled>
                        <div class="criteria">
                            {kind.criteria().into_iter().enumerate().map(|(index,label)|{
                                let score=move||marking.with(|m|m.scores(kind).and_then(|scores|scores[index]));
                                view!{
                                    <label>{label}
                                        <select aria-label=format!("{} · {label}",kind.label()) on:change=move|e|{
                                            editor.approved.set(false);
                                            marking.update(|m|if let Some(scores)=m.scores_mut(kind){
                                                scores[index]=event_target_value(&e).parse().ok();
                                            });
                                        }>
                                            <option value="" prop:selected=move||score().is_none()>"Unmarked"</option>
                                            {(0..=18).map(|n|{
                                                let value=n as f64/2.;
                                                view!{<option value=value.to_string() prop:selected=move||score()==Some(value)>{format!("{value:.1}")}</option>}
                                            }).collect_view()}
                                        </select>
                                    </label>
                                }
                            }).collect_view()}
                        </div>
                    </Show>
                }
            }).collect_view()}
            <Show when=move||marking.with(Marking::has_rubric)>
                <Show when=move||marking.with(|m|m.task1.is_some() && m.task2.is_some())>
                    <small>"Writing combines both tasks. Task 2 counts twice."</small>
                </Show>
                <div class="estimate" role="status">{move||marking.with(|m|estimates(&m.estimates()))}</div>
                {(!private).then(||view!{<label class="toggle"><input type="checkbox" disabled=move||!marking.with(Marking::complete)
                    prop:checked=move||editor.approved.get() on:change=move|e|editor.approved.set(event_target_checked(&e)) />
                    "I approve these practice estimates for release."</label>})}
            </Show>
            <Show when=move||!marking.with(Marking::complete)>
                <small role="status">{if private{"Complete all four scores for a practice estimate."}else{"Complete all selected criteria and inline comments before returning feedback."}}</small>
            </Show>
        </fieldset>
    }
}

#[component]
pub(super) fn Results(released: Released, #[prop(optional)] private: bool) -> impl IntoView {
    let marking = released.marking;
    view! {
        {marking.has_rubric().then(||view!{
            <section class="ielts">
                <strong>{if private{"IELTS practice estimate"}else{"Teacher-approved IELTS practice estimates"}}</strong>
                <div class="estimate">{estimates(&released.estimates)}</div>
                {Rubric::ALL.into_iter().filter_map(|kind|marking.scores(kind).map(|scores|view!{
                    <strong>{kind.label()}</strong>
                    <dl>{kind.criteria().into_iter().zip(scores).map(|(name,value)|view!{
                        <div><dt>{name}</dt><dd>{value.map(|v|format!("{v:.1}"))}</dd></div>
                    }).collect_view()}</dl>
                })).collect_view()}
            </section>
        })}
    }
}

fn highlighted(text: &str, notes: &[Annotation]) -> impl IntoView + use<> {
    let mut offset = 0;
    let mut parts = Vec::new();
    for (i, n) in notes.iter().enumerate() {
        if let Some(plain) = text.get(offset..n.start)
            && text.get(n.start..n.end) == Some(n.quote.as_str())
        {
            parts.push(view!{<span>{plain.to_owned()}</span><mark>{n.quote.clone()}<sup>{i+1}</sup></mark>});
            offset = n.end;
        }
    }
    let rest = text[offset..].to_string();
    view! {<p class="essay-text">{parts.collect_view()}{rest}</p>}
}

fn notes_for(marking: &Marking, answer: usize) -> Vec<Annotation> {
    let mut notes = marking
        .annotations
        .iter()
        .filter(|n| n.answer == answer)
        .cloned()
        .collect::<Vec<_>>();
    notes.sort_by_key(|n| n.start);
    notes
}

#[component]
pub(super) fn ReturnedText(
    text: String,
    answer: usize,
    released: Option<Released>,
) -> impl IntoView {
    let notes = released
        .map(|r| notes_for(&r.marking, answer))
        .unwrap_or_default();
    view! {
        {highlighted(&normalize(&text),&notes)}
        {(!notes.is_empty()).then(||view!{
            <ol class="review-notes">{notes.into_iter().map(|n|view!{
                <li><strong>{n.category}</strong>" · “"{n.quote}"”"<p>{n.comment}</p></li>
            }).collect_view()}</ol>
        })}
    }
}

#[component]
pub(super) fn Annotate(editor: Editor, source: i64, answer: usize, text: String) -> impl IntoView {
    let text = StoredValue::new(normalize(&text));
    let area = NodeRef::<leptos::html::Textarea>::new();
    let error = RwSignal::new("");
    let notes = Memo::new(move |_| editor.marking.with(|m| notes_for(m, answer)));
    let add = move |_| {
        let Some(el) = area.get_untracked() else {
            return;
        };
        let offsets = el
            .selection_start()
            .ok()
            .flatten()
            .zip(el.selection_end().ok().flatten());
        let Some((start, end)) = offsets.and_then(|(a, b)| {
            text.with_value(|s| byte_offset(s, a as usize).zip(byte_offset(s, b as usize)))
        }) else {
            error.set("Select a complete word or phrase.");
            return;
        };
        let quote = text.with_value(|s| s[start..end].to_owned());
        if quote.trim().is_empty() || quote.chars().count() > MAX_QUOTE {
            error.set("Select 1–500 characters in the submitted text.");
        } else if notes.with_untracked(|ns| ns.iter().any(|n| start < n.end && end > n.start)) {
            error.set("This selection overlaps an existing comment. Edit that comment or choose another passage.");
        } else if editor
            .marking
            .with_untracked(|m| m.annotations.len() >= MAX_NOTES)
        {
            error.set("You can add up to 50 comments per submission.");
        } else {
            error.set("");
            editor.marking.update(|m| {
                m.annotations.push(Annotation {
                    source,
                    answer,
                    start,
                    end,
                    quote,
                    category: "Grammar".into(),
                    comment: String::new(),
                })
            });
        }
    };
    view! {
        <div class="annotate">
            <label>"Select text for an inline comment"
                <textarea readonly rows="6" node_ref=area prop:value=text.get_value() />
            </label>
            <button type="button" class="secondary-button" on:click=add>"Comment on selection"</button>
            <Show when=move||!error.get().is_empty()><p role="alert" class="field-error">{move||error.get()}</p></Show>
            <Show when=move||!notes.with(Vec::is_empty)>
                {move||notes.with(|ns|text.with_value(|s|highlighted(s,ns)))}
            </Show>
            <For each=move||notes.get() key=|n|(n.start,n.end) children=move|note|view!{
                <NoteEditor editor=editor note=note />
            }/>
        </div>
    }
}

#[component]
fn NoteEditor(editor: Editor, note: Annotation) -> impl IntoView {
    let matches = move |n: &Annotation| n.start == note.start && n.answer == note.answer;
    let marking = editor.marking;
    let ordinal = move || {
        marking.with(|m| {
            1 + m
                .annotations
                .iter()
                .filter(|n| n.answer == note.answer && n.start < note.start)
                .count()
        })
    };
    let category = move || {
        marking.with(|m| {
            m.annotations
                .iter()
                .find(|n| matches(n))
                .map(|n| n.category.clone())
                .unwrap_or_default()
        })
    };
    let comment = move || {
        marking.with(|m| {
            m.annotations
                .iter()
                .find(|n| matches(n))
                .map(|n| n.comment.clone())
                .unwrap_or_default()
        })
    };
    let insert = Callback::new(move |text: String| {
        marking.update(|m| {
            if let Some(n) = m.annotations.iter_mut().find(|n| matches(n)) {
                if !n.comment.is_empty() {
                    n.comment.push('\n');
                }
                n.comment.push_str(&text);
            }
        });
    });
    view! {
        <div class="inline-note">
            <strong>{ordinal}". “"{note.quote}"”"</strong>
            <label>"Error category"
                <select on:change=move|e|marking.update(|m|if let Some(n)=m.annotations.iter_mut().find(|n|matches(n)){n.category=event_target_value(&e);})>
                    {CATEGORIES.into_iter().map(|name|view!{<option value=name prop:selected=move||category()==name>{name}</option>}).collect_view()}
                </select>
            </label>
            <dashboard::CommentPicker comment=Signal::derive(comment) insert=insert />
            <label>"Inline comment"
                <textarea required maxlength="1000" rows="2" prop:value=comment
                    on:input=move|e|marking.update(|m|if let Some(n)=m.annotations.iter_mut().find(|n|matches(n)){n.comment=event_target_value(&e);}) />
            </label>
            <button type="button" class="link-button" on:click=move |_|marking.update(|m|m.annotations.retain(|n|!matches(n)))>"Remove comment"</button>
        </div>
    }
}
