//! Merge completed clip coaching into the mounted teacher draft, never a server-side
//! copy that could be behind a pending autosave or an edit still in the textarea.
use super::*;
use ielts_feedback::refinement::{FLUENCY, PRONUNCIATION, Refinement, TARGETS};

#[derive(Clone, Copy)]
pub(super) struct Controls {
    pub enabled: bool,
    pub history: RwSignal<Option<Refinement>>,
    pub criteria: RwSignal<[String; 4]>,
    pub alternatives: RwSignal<[Option<String>; 4]>,
    pub editable: Signal<bool>,
    pub invalidate: Callback<()>,
    pub text_changed: Callback<()>,
}

impl Controls {
    pub fn clear(self) {
        self.alternatives.set(Default::default());
    }

    pub fn receive(
        self,
        pronunciation: Option<&str>,
        flow: Option<&str>,
        automatic: bool,
    ) -> String {
        if !self.enabled || !self.editable.get_untracked() {
            return String::new();
        }
        let mut history = self.history.get_untracked();
        let mut comments = self.criteria.get_untracked();
        let mut alternatives = self.alternatives.get_untracked();
        let mut updated = Vec::new();
        for i in TARGETS {
            let next = if i == FLUENCY {
                let Some(pace) = flow else {
                    continue;
                };
                history
                    .as_ref()
                    .map_or_else(|| pace.to_owned(), |h| h.with_coherence(pace))
            } else {
                let Some(note) = pronunciation else {
                    continue;
                };
                note.to_owned()
            };
            alternatives[i] = None;
            if next.is_empty() || next == comments[i] || next.chars().count() > 2000 {
                continue;
            }
            if automatic
                && history
                    .as_mut()
                    .is_some_and(|h| h.apply(i, &mut comments[i], &next))
            {
                updated.push(ielts_feedback::Rubric::Speaking.criteria()[i]);
            } else {
                alternatives[i] = Some(next);
            }
        }
        let mut message = String::new();
        if !updated.is_empty() {
            self.text_changed.run(());
            self.history.set(history);
            self.criteria.set(comments);
            message = format!(
                " Updated {} in your private draft. Review or undo below.",
                updated.join(" and ")
            );
        }
        if alternatives.iter().any(Option::is_some) {
            message
                .push_str(" Suggested replacements are available under IELTS Speaking feedback.");
        }
        self.alternatives.set(alternatives);
        message
    }

    pub fn edit(self, i: usize, value: String) {
        self.text_changed.run(());
        if TARGETS.contains(&i) {
            self.history.update(|h| {
                if let Some(h) = h {
                    h.protect(i)
                }
            });
        }
        self.criteria.update(|v| v[i] = value);
    }

    fn undo(self, i: usize) {
        let mut comments = self.criteria.get_untracked();
        let mut history = self.history.get_untracked();
        let prior = comments[i].clone();
        if history
            .as_mut()
            .is_some_and(|h| h.undo(i, &mut comments[i]))
        {
            self.text_changed.run(());
            self.history.set(history);
            self.criteria.set(comments);
            self.alternatives.update(|a| a[i] = Some(prior));
        }
    }

    pub fn actions(self, i: usize, name: &'static str) -> impl IntoView {
        let dismiss = move || self.alternatives.update(|v| v[i] = None);
        let use_note = move |_| {
            if let Some(note) = self.alternatives.with_untracked(|v| v[i].clone()) {
                self.edit(i, note);
                dismiss();
            }
        };
        (self.enabled && matches!(i,FLUENCY|PRONUNCIATION)).then(||view!{
            <Show when=move||self.history.with(|h|h.as_ref().is_some_and(|h|self.criteria.with(|v|h.can_undo(i,&v[i]))))>
                <div class="course-actions refinement-change">
                    <small>"Updated from a pronunciation check"</small>
                    <button type="button" class="link-button" on:click=move|_|self.undo(i)>
                        {format!("Undo {name} update")}
                    </button>
                </div>
            </Show>
            <Show when=move||self.alternatives.with(|v|v[i].is_some())>
                <div class="voice-card voice-mode">
                    <strong>{format!("Suggested {name} replacement")}</strong>
                    <p>{move||self.alternatives.with(|v|v[i].clone().unwrap_or_default())}</p>
                    <div class="course-actions">
                        <button class="secondary-button" type="button" on:click=use_note>{format!("Replace {name}")}</button>
                        <button class="link-button" type="button" on:click=move |_|dismiss()>"Keep my comment"</button>
                    </div>
                </div>
            </Show>
        })
    }
}
