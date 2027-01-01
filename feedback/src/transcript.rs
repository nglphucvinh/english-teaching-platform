//! Private, versioned state for reviewing corrected speech. Draft metadata only.
use crate::refinement::Refinement;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Answer(usize),
    Coherence,
    Vocabulary,
    Grammar,
}

impl Target {
    pub const CRITERIA: [Self; 3] = [Self::Coherence, Self::Vocabulary, Self::Grammar];

    pub fn criterion(self) -> Option<usize> {
        Self::CRITERIA.iter().position(|&t| t == self)
    }

    pub fn key(self) -> String {
        match self {
            Self::Answer(i) => format!("answer_{}", i + 1),
            Self::Coherence => "coherence".into(),
            Self::Vocabulary => "vocabulary".into(),
            Self::Grammar => "grammar".into(),
        }
    }
}

// A fixed-size comparison key keeps repeated edits from copying long transcripts
// into every feedback history entry. Ignore incidental whitespace on paste.
type Basis = [u8; 32];
fn basis(text: &str) -> Basis {
    Sha256::digest(text.split_whitespace().collect::<Vec<_>>().join(" ")).into()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tracking {
    pub generated: bool,
    rows: Vec<Row>,
    criteria: [Option<Change>; 3],
    flow: Option<Refinement>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    original: String,
    replaced: Option<String>,
    reviewed: Basis,
    change: Option<Change>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    before: String,
    after: String,
    basis: Basis,
}

impl Tracking {
    pub fn new<'a>(texts: impl Iterator<Item = &'a str>, generated: bool) -> Self {
        Self {
            generated,
            rows: texts
                .map(|text| Row {
                    original: text.into(),
                    replaced: None,
                    reviewed: basis(text),
                    change: None,
                })
                .collect(),
            criteria: Default::default(),
            flow: None,
        }
    }

    pub fn valid(&self, count: usize) -> bool {
        let valid = |c: &Change| {
            [&c.before, &c.after]
                .iter()
                .all(|s| !s.contains('\0') && s.chars().count() <= 2000)
        };
        self.rows.len() == count
            && self.rows.iter().all(|r| {
                !r.original.contains('\0')
                    && r.replaced.as_ref().is_none_or(|s| !s.contains('\0'))
                    && r.change.as_ref().is_none_or(valid)
            })
            && self
                .rows
                .iter()
                .map(|r| r.original.chars().count())
                .sum::<usize>()
                <= 50000
            && self.undo_size() <= 50000
            && self.criteria.iter().flatten().all(valid)
            && self.flow.as_ref().is_none_or(Refinement::valid)
    }

    pub fn same_original(&self, other: &Self) -> bool {
        self.generated == other.generated
            && self
                .rows
                .iter()
                .map(|r| &r.original)
                .eq(other.rows.iter().map(|r| &r.original))
    }

    fn undo_size(&self) -> usize {
        self.rows
            .iter()
            .filter_map(|r| r.replaced.as_ref())
            .map(|s| s.chars().count())
            .sum()
    }

    pub fn original(&self, i: usize) -> &str {
        &self.rows[i].original
    }

    pub fn remember(&mut self, i: usize, before: String) {
        self.rows[i].replaced = Some(before);
        if self.undo_size() > 50000 {
            for (j, row) in self.rows.iter_mut().enumerate() {
                if j != i {
                    row.replaced = None;
                }
            }
        }
    }

    pub fn can_restore(&self, i: usize) -> bool {
        self.rows[i].replaced.is_some()
    }

    pub fn restore_size(&self, i: usize) -> usize {
        self.rows[i]
            .replaced
            .as_deref()
            .map_or(0, |text| text.chars().count())
    }

    pub fn restore(&mut self, i: usize) -> Option<String> {
        self.rows[i].replaced.take()
    }

    pub fn changed(&self, i: usize, text: &str) -> bool {
        self.rows[i].reviewed != basis(text)
    }

    pub fn keep(&mut self, i: usize, text: &str) {
        self.rows[i].reviewed = basis(text);
    }

    pub fn forget(&mut self, target: Target) {
        match target {
            Target::Answer(i) => self.rows[i].change = None,
            _ => {
                self.criteria[target.criterion().unwrap()] = None;
                if target == Target::Coherence {
                    self.flow = None;
                }
            }
        }
    }

    pub fn accept_note(&mut self, i: usize, transcript: &str, note: &mut String, next: String) {
        let row = &mut self.rows[i];
        if next != *note {
            row.change = Some(Change {
                before: std::mem::replace(note, next.clone()),
                after: next,
                basis: row.reviewed,
            });
        }
        row.reviewed = basis(transcript);
    }

    pub fn accept_criterion(
        &mut self,
        i: usize,
        current: &mut String,
        next: String,
        history: &Option<Refinement>,
    ) {
        if next != *current {
            if i == 0 {
                self.flow.clone_from(history);
            }
            self.criteria[i] = Some(Change {
                before: std::mem::replace(current, next.clone()),
                after: next,
                basis: [0; 32],
            });
        }
    }

    pub fn can_undo(&self, target: Target, current: &str) -> bool {
        let change = match target {
            Target::Answer(i) => &self.rows[i].change,
            _ => &self.criteria[target.criterion().unwrap()],
        };
        change.as_ref().is_some_and(|c| c.after == current)
    }

    pub fn undo(&mut self, target: Target, current: &mut String, history: &mut Option<Refinement>) {
        if !self.can_undo(target, current) {
            return;
        }
        let change = match target {
            Target::Answer(i) => {
                let row = &mut self.rows[i];
                let change = row.change.take().unwrap();
                row.reviewed = change.basis;
                change
            }
            _ => {
                if target == Target::Coherence
                    && let (Some(h), Some(old)) = (history.as_mut(), self.flow.take())
                {
                    h.restore_flow(old);
                }
                self.criteria[target.criterion().unwrap()].take().unwrap()
            }
        };
        *current = change.before;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_changes_acknowledgement_and_undo_are_independent() {
        let mut h = Tracking::new(["In pairs.", "I like it."].into_iter(), true);
        assert!(h.valid(2));
        assert!(!h.valid(1));
        assert!(!h.changed(0, " In  pairs.\n"));
        assert!(h.changed(0, "In groups."));
        h.remember(0, "In pairs.".into());
        let mut note = "Teacher comment".into();
        h.accept_note(0, "In groups.", &mut note, "New comment".into());
        assert!(!h.changed(0, "In groups."));
        assert!(!h.changed(1, "I like it."));
        let target = Target::Answer(0);
        assert!(!h.can_undo(target, "Manual edit"));
        h.undo(target, &mut note, &mut None);
        assert_eq!(note, "Teacher comment");
        assert!(h.changed(0, "In groups."));
        h.keep(0, "In groups.");
        assert!(!h.changed(0, "In groups."));
        assert_eq!(h.restore(0).as_deref(), Some("In pairs."));
        assert_eq!(h.original(0), "In pairs.");
    }

    #[test]
    fn coherence_keeps_pace_and_undo_leaves_later_pronunciation_alone() {
        let mut comments = [
            "Based on the transcript only. Connect ideas. Check pace and pauses on playback.",
            "Vocabulary.",
            "Grammar.",
            "Sounds.",
        ]
        .map(str::to_owned);
        let mut flow = Some(Refinement::from_preview(&comments));
        let mut h = Tracking::new(["Answer"].into_iter(), true);
        flow.as_mut()
            .unwrap()
            .apply(0, &mut comments[0], "Connect ideas. Pause briefly.");
        let mut next = flow.clone();
        let revised = Refinement::revise_flow(&mut next, &comments[0], "Give a reason.");
        assert_eq!(revised, "Give a reason. Pause briefly.");
        h.accept_criterion(0, &mut comments[0], revised, &flow);
        assert_eq!(
            next.as_ref().unwrap().with_coherence("Slow down."),
            "Give a reason. Slow down."
        );
        next.as_mut()
            .unwrap()
            .apply(3, &mut comments[3], "New sound.");
        h.undo(Target::Coherence, &mut comments[0], &mut next);
        assert_eq!(comments[0], "Connect ideas. Pause briefly.");
        let prior = next.as_mut().unwrap();
        assert!(prior.can_undo(3, "New sound."));
        assert!(prior.can_undo(0, &comments[0]));
        prior.protect(0);
        assert_eq!(
            Refinement::revise_flow(&mut next, "Manual pacing note.", "Use links."),
            "Manual pacing note.\nUse links."
        );
    }
}
