//! Private state carried by the existing versioned speaking draft.
//! Only the two acoustic criteria participate. No scores are stored here.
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
