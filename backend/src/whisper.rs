//! Optional, recording-relative word timings from the original Groq preview.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize)]
pub(super) struct Word {
    word: String,
    start_ms: i32,
    end_ms: i32,
}

// An unusable timing track must not turn a successful transcription into a failure.
// Preserve only bounded words and millisecond offsets, never raw provider metadata.
pub(super) fn timings(raw: &Value) -> Option<Vec<Word>> {
    let rows = raw.as_array()?;
    if !(1..=10_000).contains(&rows.len()) {
        return None;
    }
    let ms = |value: &Value| {
        let seconds = value.as_f64()?;
        (0.0..=86_400.0)
            .contains(&seconds)
            .then(|| (seconds * 1000.).round() as i32)
    };
    let mut previous_end = 0;
    let mut words = Vec::new();
    for row in rows {
        let start_ms = ms(&row["start"])?;
        let end_ms = ms(&row["end"])?;
        let word = row["word"].as_str()?.trim();
        if start_ms < previous_end
            || end_ms < start_ms
            || word.len() > 128
            || word.chars().any(char::is_control)
        {
            return None;
        }
        previous_end = end_ms;
        if start_ms < end_ms && !word.is_empty() {
            words.push(Word {
                word: word.into(),
                start_ms,
                end_ms,
            });
        }
    }
    (!words.is_empty()).then_some(words)
}

fn normalized(word: &str) -> Option<String> {
    let token = word.trim_matches(|c: char| !c.is_alphanumeric());
    (token.chars().any(char::is_alphabetic)
        && token
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-')))
    .then(|| token.replace('’', "'").to_lowercase())
}

// Require a single dominant overlap in both directions. Never guess from the
// nearest timestamp, spelling alone or the position in an edited transcript.
pub(super) fn difference(words: &[Word], start: i32, end: i32, azure: &str) -> Option<String> {
    let first = words.partition_point(|w| w.end_ms <= start);
    let mut matched = None;
    for w in words[first..].iter().take_while(|w| w.start_ms < end) {
        let overlap = end.min(w.end_ms) - start.max(w.start_ms);
        let longest = (end - start).max(w.end_ms - w.start_ms);
        if overlap >= 80 && overlap * 10 >= longest * 7 {
            matched = Some(w);
        } else if overlap >= 40 || overlap * 2 >= w.end_ms - w.start_ms {
            // A second token may mean the systems split a phrase differently.
            return None;
        }
    }
    let candidate = &matched?.word;
    (normalized(azure)? != normalized(candidate)?).then(|| candidate.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn word_comparison_uses_absolute_time_and_normalizes_punctuation() {
        let words = timings(&json!([
            {"start": 0.1, "end": 0.5, "word": "Awesome!"},
            {"start": 1.0, "end": 1.0, "word": "…"},
            {"start": 25.02, "end": 25.38, "word": " some ", "extra": "discard"},
            {"start": 26, "end": 26.4, "word": "Don’t."}
        ]))
        .unwrap();
        assert_eq!(difference(&words, 100, 500, "awesome"), None);
        assert_eq!(
            difference(&words, 25000, 25400, "awesome").as_deref(),
            Some("some")
        );
        assert_eq!(difference(&words, 26000, 26400, "don't"), None);
        assert_eq!(difference(&words, 27000, 27400, "awesome"), None);
        assert_eq!(
            serde_json::to_value(&words).unwrap()[1],
            json!({"word":"some","start_ms":25020,"end_ms":25380})
        );
    }

    #[test]
    fn comparisons_preserve_contractions_and_hyphens() {
        let words = timings(&json!([
            {"start": 0.1, "end": 0.5, "word": "We’re,"},
            {"start": 0.5, "end": 1.0, "word": "re-sign"}
        ]))
        .unwrap();
        assert_eq!(difference(&words, 100, 500, "we're"), None);
        assert_eq!(
            difference(&words, 100, 500, "were").as_deref(),
            Some("We’re,")
        );
        assert_eq!(
            difference(&words, 500, 1000, "resign").as_deref(),
            Some("re-sign")
        );
    }

    #[test]
    fn weak_split_merged_and_non_word_matches_are_suppressed() {
        let words = timings(&json!([
            {"start":0.0,"end":0.4,"word":"some"},
            {"start":0.4,"end":0.6,"word":"one"},
            {"start":1.0,"end":1.06,"word":"a"},
            {"start":2.0,"end":2.4,"word":"two words"}
        ]))
        .unwrap();
        for (start, end) in [
            (0, 200),
            (0, 500),
            (0, 600),
            (1000, 1060),
            (2000, 2400),
            (300, 510),
        ] {
            assert_eq!(difference(&words, start, end, "someone"), None);
        }
        assert_eq!(difference(&words, 0, 400, "42"), None);
    }

    #[test]
    fn malformed_timing_track_is_optional() {
        for raw in [
            Value::Null,
            json!([]),
            json!([{"word":"no times"}]),
            json!([{"word":"bad","start":-1,"end":0.1}]),
            json!([{"word":"bad","start":0.4,"end":0.2}]),
            json!([{"word":"x".repeat(129),"start":0.1,"end":0.3}]),
            json!([{"word":"a","start":0,"end":0.5},{"word":"b","start":0.4,"end":1}]),
        ] {
            assert!(timings(&raw).is_none());
        }
    }
}
