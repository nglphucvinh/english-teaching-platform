//! Shared practice estimates and text anchors for the reviewer and grading API.
use serde::{Deserialize, Serialize};

pub mod refinement;
pub mod transcript;

pub type Scores = [Option<f64>; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rubric {
    Task1,
    Task2,
    Speaking,
}

impl Rubric {
    pub const ALL: [Self; 3] = [Self::Task1, Self::Task2, Self::Speaking];

    pub fn label(self) -> &'static str {
        match self {
            Self::Task1 => "Writing Task 1",
            Self::Task2 => "Writing Task 2",
            Self::Speaking => "Speaking",
        }
    }

    pub fn criteria(self) -> [&'static str; 4] {
        let lexical = "Lexical resource";
        let grammar = "Grammatical range and accuracy";
        match self {
            Self::Task1 => [
                "Task achievement",
                "Coherence and cohesion",
                lexical,
                grammar,
            ],
            Self::Task2 => ["Task response", "Coherence and cohesion", lexical, grammar],
            Self::Speaking => ["Fluency and coherence", lexical, grammar, "Pronunciation"],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Annotation {
    pub source: i64,
    pub answer: usize,
    // Half-open UTF-8 byte range in the submitted text with LF line endings.
    pub start: usize,
    pub end: usize,
    pub quote: String,
    pub category: String,
    pub comment: String,
}

pub const CATEGORIES: [&str; 7] = [
    "Grammar",
    "Vocabulary",
    "Coherence",
    "Task response",
    "Spelling",
    "Punctuation",
    "Other",
];
pub const MAX_NOTES: usize = 50;
pub const MAX_QUOTE: usize = 500;

pub fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// Textarea selection offsets count UTF-16 code units, not bytes.
pub fn byte_offset(text: &str, units: usize) -> Option<usize> {
    let mut left = units;
    for (index, ch) in text.char_indices() {
        if left == 0 {
            return Some(index);
        }
        left = left.checked_sub(ch.len_utf16())?;
    }
    (left == 0).then_some(text.len())
}

#[derive(Default, Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Marking {
    pub task1: Option<Scores>,
    pub task2: Option<Scores>,
    pub speaking: Option<Scores>,
    pub annotations: Vec<Annotation>,
}

#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Estimates {
    pub task1: Option<f64>,
    pub task2: Option<f64>,
    pub writing: Option<f64>,
    pub speaking: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Released {
    pub marking: Marking,
    pub estimates: Estimates,
}

fn mean(scores: Option<Scores>) -> Option<f64> {
    Some(scores?.into_iter().sum::<Option<f64>>()? / 4.)
}

fn half(value: f64) -> f64 {
    (value * 2.).round() / 2.
}

impl Marking {
    pub fn scores_mut(&mut self, kind: Rubric) -> &mut Option<Scores> {
        match kind {
            Rubric::Task1 => &mut self.task1,
            Rubric::Task2 => &mut self.task2,
            Rubric::Speaking => &mut self.speaking,
        }
    }

    pub fn scores(&self, kind: Rubric) -> Option<Scores> {
        match kind {
            Rubric::Task1 => self.task1,
            Rubric::Task2 => self.task2,
            Rubric::Speaking => self.speaking,
        }
    }

    pub fn has_rubric(&self) -> bool {
        self.task1.is_some() || self.task2.is_some() || self.speaking.is_some()
    }

    pub fn estimates(&self) -> Estimates {
        let first = mean(self.task1);
        let second = mean(self.task2);
        Estimates {
            task1: first.map(half),
            task2: second.map(half),
            // Round once after weighting the raw criterion means.
            writing: first.zip(second).map(|(a, b)| half((a + 2. * b) / 3.)),
            speaking: mean(self.speaking).map(half),
        }
    }

    pub fn complete(&self) -> bool {
        Rubric::ALL
            .into_iter()
            .filter_map(|kind| self.scores(kind))
            .flatten()
            .all(|v| v.is_some())
            && self
                .annotations
                .iter()
                .all(|n| !n.comment.trim().is_empty())
    }

    pub fn valid_for(
        &self,
        source: i64,
        writing: bool,
        speaking: bool,
        answers: &[Option<&str>],
    ) -> bool {
        if (!writing && (self.task1.is_some() || self.task2.is_some()))
            || (!speaking && self.speaking.is_some())
            || self.annotations.len() > MAX_NOTES
            || Rubric::ALL
                .into_iter()
                .filter_map(|kind| self.scores(kind))
                .flatten()
                .flatten()
                .any(|v| !(0.0..=9.0).contains(&v) || (v * 2.).fract() != 0.)
        {
            return false;
        }
        self.annotations.iter().enumerate().all(|(i, n)| {
            n.source == source
                && n.start < n.end
                && !n.quote.trim().is_empty()
                && n.quote.chars().count() <= MAX_QUOTE
                && CATEGORIES.contains(&n.category.as_str())
                && !n.comment.contains('\0')
                && n.comment.chars().count() <= 1000
                && answers
                    .get(n.answer)
                    .copied()
                    .flatten()
                    .is_some_and(|text| {
                        normalize(text).get(n.start..n.end) == Some(n.quote.as_str())
                    })
                && !self.annotations[..i].iter().any(|other| {
                    other.answer == n.answer && other.start < n.end && n.start < other.end
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weight_before_rounding_and_do_not_average_skills() {
        let mut m = Marking {
            task1: Some([Some(6.); 4]),
            task2: Some([Some(7.5); 4]),
            speaking: Some([Some(8.); 4]),
            ..Default::default()
        };
        assert_eq!(m.estimates().writing, Some(7.));
        assert_eq!(m.estimates().speaking, Some(8.));
        m.task1 = Some([Some(6.), Some(6.), Some(6.5), Some(6.5)]);
        m.task2 = Some([Some(7.); 4]);
        assert_eq!(m.estimates().writing, Some(7.));
        // Rounding the first task to 6.5 before weighting would give 6.5.
        m.task2 = Some([Some(6.), Some(6.), Some(6.), Some(6.5)]);
        assert_eq!(m.estimates().writing, Some(6.0));
        m.task2 = Some([Some(7.), None, Some(6.), Some(6.)]);
        assert!(!m.complete());
        assert_eq!(m.estimates().writing, None);
        m.task2 = None;
        assert!(m.complete());
        assert_eq!(m.estimates().writing, None);
        assert_eq!(m.estimates().task1, Some(6.5));
    }
    #[test]
    fn browser_selection_matches_unicode_and_normalized_line_endings() {
        let text = normalize("📝\r\nHà Nội");
        assert_eq!(byte_offset(&text, 1), None);
        assert_eq!(
            &text[byte_offset(&text, 3).unwrap()..byte_offset(&text, 5).unwrap()],
            "Hà"
        );
        assert_eq!(byte_offset(&text, 9), Some(text.len()));
        assert_eq!(byte_offset(&text, 10), None);
    }
}
