//! Private state carried by the existing versioned speaking draft.
//! Only acoustic comments can change automatically. Overall feedback requires acceptance.
use serde::{Deserialize, Serialize};

pub const FLUENCY: usize = 0;
pub const PRONUNCIATION: usize = 3;
pub const TARGETS: [usize; 2] = [FLUENCY, PRONUNCIATION];

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Generated {
    current: String,
    previous: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refinement {
    coherence: String,
    tracked: [Option<Generated>; 2],
}

impl Refinement {
    /// The preview contains an exercise-specific comment on how ideas connect.
    /// Keep that comment across clips without accumulating old pacing advice.
    pub fn from_preview(criteria: &[String; 4]) -> Self {
        let initial = &criteria[FLUENCY];
        let coherence = initial
            .strip_prefix("Based on the transcript only. ")
            .and_then(|s| s.strip_suffix(" Check pace and pauses on playback."))
            .or_else(|| {
                initial
                    .strip_prefix("This uses only your words. ")
                    .and_then(|s| s.strip_suffix(" Listen to check your speed and pauses."))
            })
            .unwrap_or(initial)
            .trim()
            .to_owned();
        Self {
            coherence,
            tracked: TARGETS.map(|i| {
                Some(Generated {
                    current: criteria[i].clone(),
                    previous: None,
                })
            }),
        }
    }

    pub fn valid(&self) -> bool {
        let valid = |s: &str| !s.contains('\0') && s.chars().count() <= 2000;
        valid(&self.coherence)
            && self
                .tracked
                .iter()
                .flatten()
                .all(|c| valid(&c.current) && c.previous.as_deref().is_none_or(valid))
    }

    pub fn with_coherence(&self, fluency: &str) -> String {
        if self.coherence.is_empty() {
            return fluency.to_owned();
        }
        format!("{} {fluency}", self.coherence)
    }

    // Change only a known coherence span. A manually edited or rewritten
    // comment may include pacing anywhere, so leave it intact and append.
    pub fn revise_flow(history: &mut Option<Self>, current: &str, suggestion: &str) -> String {
        if let Some(h) = history
            && let Some(g) = h.tracked[0].as_mut()
            && g.current == current
            && !h.coherence.is_empty()
            && current.contains(&h.coherence)
        {
            let updated = current.replacen(&h.coherence, suggestion, 1);
            if updated != current {
                g.current.clone_from(&updated);
                g.previous = None;
                h.coherence = suggestion.to_owned();
            }
            return updated;
        }
        if current.ends_with(suggestion) {
            return current.to_owned();
        }
        if let Some(h) = history {
            h.coherence = suggestion.to_owned();
            h.protect(FLUENCY);
        }
        if current.is_empty() {
            return suggestion.to_owned();
        }
        format!("{current}\n{suggestion}")
    }

    pub(crate) fn restore_flow(&mut self, old: Self) {
        self.coherence = old.coherence;
        let [flow, _] = old.tracked;
        self.tracked[0] = flow;
    }

    fn slot(i: usize) -> Option<usize> {
        TARGETS.iter().position(|&target| target == i)
    }

    pub fn protect(&mut self, i: usize) {
        if let Some(slot) = Self::slot(i) {
            self.tracked[slot] = None;
        }
    }

    pub fn apply(&mut self, i: usize, current: &mut String, suggestion: &str) -> bool {
        let Some(slot) = Self::slot(i) else {
            return false;
        };
        let Some(tracked) = self.tracked[slot].as_mut() else {
            return false;
        };
        if tracked.current != *current
            || current == suggestion
            || suggestion.trim().is_empty()
            || suggestion.chars().count() > 2000
        {
            return false;
        }
        tracked.previous = Some(std::mem::replace(current, suggestion.to_owned()));
        tracked.current = current.clone();
        true
    }

    pub fn can_undo(&self, i: usize, current: &str) -> bool {
        Self::slot(i)
            .and_then(|slot| self.tracked[slot].as_ref())
            .is_some_and(|tracked| tracked.current == current && tracked.previous.is_some())
    }

    /// Undo is a teacher choice. Later checks may offer a replacement but must
    /// not silently reapply the comment the teacher just rejected.
    pub fn undo(&mut self, i: usize, current: &mut String) -> bool {
        if !self.can_undo(i, current) {
            return false;
        }
        let Some(slot) = Self::slot(i) else {
            return false;
        };
        let Some(previous) = self.tracked[slot].take().and_then(|t| t.previous) else {
            return false;
        };
        *current = previous;
        true
    }
}

/// Last criteria considered by the teacher and a single, private undo step.
/// Keep the old basis too so undo restores the correct reminder after reopening.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overall {
    basis: [String; 4],
    previous: Option<Previous>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Previous {
    feedback: String,
    basis: [String; 4],
}

impl Overall {
    pub fn new(criteria: &[String; 4]) -> Self {
        Self {
            basis: criteria.clone(),
            previous: None,
        }
    }

    pub fn valid(&self) -> bool {
        let valid = |values: &[String; 4]| {
            values
                .iter()
                .all(|v| !v.contains('\0') && v.chars().count() <= 2000)
        };
        valid(&self.basis)
            && self.previous.as_ref().is_none_or(|p| {
                valid(&p.basis) && !p.feedback.contains('\0') && p.feedback.chars().count() <= 5000
            })
    }

    pub fn changed(&self, criteria: &[String; 4]) -> bool {
        self.basis != *criteria
    }

    pub fn acknowledge(&mut self, criteria: &[String; 4]) {
        self.basis.clone_from(criteria);
    }

    pub fn accept(&mut self, criteria: &[String; 4], current: &mut String, suggestion: String) {
        if *current == suggestion {
            self.acknowledge(criteria);
            return;
        }
        self.previous = Some(Previous {
            feedback: std::mem::replace(current, suggestion),
            basis: std::mem::replace(&mut self.basis, criteria.clone()),
        });
    }

    pub fn can_undo(&self) -> bool {
        self.previous.is_some()
    }

    pub fn undo(&mut self) -> Option<String> {
        let previous = self.previous.take()?;
        self.basis = previous.basis;
        Some(previous.feedback)
    }
}

/// Only feedback fields travel through a style change. A snapshot never contains
/// the recording, transcripts, times, questions, marking or another style.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Comments {
    pub notes: Vec<String>,
    pub criteria: [String; 4],
    pub feedback: String,
}

impl Comments {
    pub fn fields(&self) -> impl Iterator<Item = &String> {
        self.notes
            .iter()
            .chain(&self.criteria)
            .chain([&self.feedback])
    }

    pub fn fields_mut(&mut self) -> impl Iterator<Item = &mut String> {
        self.notes
            .iter_mut()
            .chain(&mut self.criteria)
            .chain([&mut self.feedback])
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub simple: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<BeforeRewrite>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeforeRewrite {
    pub comments: Comments,
    pub refinement: Option<Refinement>,
    pub overall: Option<Overall>,
}

impl Style {
    pub fn valid(&self, count: usize) -> bool {
        self.previous.as_ref().is_none_or(|old| {
            let valid = |s: &str, max| !s.contains('\0') && s.chars().count() <= max;
            old.comments.notes.len() == count
                && old
                    .comments
                    .notes
                    .iter()
                    .chain(&old.comments.criteria)
                    .all(|s| valid(s, 2000))
                && valid(&old.comments.feedback, 5000)
                && old.refinement.as_ref().is_none_or(Refinement::valid)
                && old.overall.as_ref().is_none_or(Overall::valid)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> [String; 4] {
        [
            "Based on the transcript only. Link your ideas. Check pace and pauses on playback.",
            "Word choice.",
            "Grammar.",
            "Practice suggestion only.",
        ]
        .map(str::to_owned)
    }

    #[test]
    fn overall_undo_restores_the_original_reminder_and_handles_repeated_updates() {
        let mut comments = sample();
        let mut record = Overall::new(&comments);
        let mut feedback = String::new();
        comments[1] = "Use concrete examples.".into();
        assert!(record.changed(&comments));
        record.accept(&comments, &mut feedback, "First suggestion.".into());
        assert!(!record.changed(&comments));
        let mut copy = record.clone();
        assert_eq!(copy.undo().as_deref(), Some(""));
        assert!(copy.changed(&comments));
        assert!(copy.undo().is_none());
        comments[2] = "Check your verbs.".into();
        record.acknowledge(&comments);
        assert!(record.can_undo() && !record.changed(&comments));
        record.accept(&comments, &mut feedback, "Second suggestion.".into());
        assert_eq!(record.undo().as_deref(), Some("First suggestion."));
        assert!(!record.changed(&comments));
        comments[3] = "x".repeat(2001);
        assert!(!Overall::new(&comments).valid());
    }

    #[test]
    fn successive_clips_keep_coherence_and_undo_only_the_last_change() {
        let mut c = sample();
        let mut state = Refinement::from_preview(&c);
        let first = state.with_coherence("Read in phrases.");
        assert!(state.apply(0, &mut c[0], &first));
        assert_eq!(c[0], "Link your ideas. Read in phrases.");
        let next = state.with_coherence("Repeat slowly.");
        assert!(state.apply(0, &mut c[0], &next));
        assert!(!state.apply(0, &mut c[0], &next));
        assert_eq!(c[0], "Link your ideas. Repeat slowly.");
        assert!(state.undo(0, &mut c[0]));
        assert_eq!(c[0], first);
        assert!(!state.apply(0, &mut c[0], &next));
        assert!(state.apply(3, &mut c[3], "Practise jeans."));
        assert_eq!(c[1..3], sample()[1..3]);
    }

    #[test]
    fn manual_edits_and_other_criteria_are_never_replaced() {
        let mut c = sample();
        let mut state = Refinement::from_preview(&c);
        state.protect(3);
        assert!(!state.apply(3, &mut c[3], "Try this."));
        for i in [1, 2] {
            assert!(!state.apply(i, &mut c[i], "Try this."));
        }
        assert!(state.apply(0, &mut c[0], "Pacing."));
        c[0] = "My feedback.".to_owned();
        assert!(!state.undo(0, &mut c[0]));
        assert!(!state.apply(0, &mut c[0], "Other."));
        assert_eq!(c[0], "My feedback.");
    }
}
