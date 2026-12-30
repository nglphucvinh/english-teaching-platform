//! Check one generated coaching comment. Never retain or echo rejected text.
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub(super) struct Rejections {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pronunciation: Option<Reason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fluency: Option<Reason>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    MissingField,
    WrongType,
    EmptyField,
    ControlCharacter,
    TooLong,
    BandReference,
    ScoreReference,
    NumericContent,
}

impl Reason {
    // Only fixed instructions enter retries, even if the rejected comment
    // contained text that looked like an instruction.
    pub fn correction(self) -> &'static str {
        match self {
            Self::MissingField => "Include this required field as a JSON string.",
            Self::WrongType => "Use a plain JSON string for this field.",
            Self::EmptyField => "Write a nonempty observation and one practical exercise.",
            Self::ControlCharacter => "Use plain text without control characters.",
            Self::TooLong => "Shorten this comment to two concise sentences.",
            Self::BandReference => {
                "Remove all band references and estimates. Give qualitative advice only."
            }
            Self::ScoreReference => {
                "Remove all scores, grades, percentages and ratings. Give qualitative advice only."
            }
            Self::NumericContent => "Remove numerical values. Describe the exercise in words.",
        }
    }
}

// Allow quantities only when tied to a practice unit. Any other numeral,
// including either part of a decimal score, ratio or timestamp, fails closed.
static PRACTICE_QUANTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b[1-9][0-9]*(?:(?: ?[-–] ?| or | to )[1-9][0-9]*)?",
        r"[ -](?:short |slow |clear )?",
        r"(?:seconds?|minutes?|times?|repetitions?|rounds?|breaths?|beats?|",
        r"words?|syllables?|sounds?|phrases?|sentences?|pauses?)\b"
    ))
    .unwrap()
});

static SCORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)%|\b(?:percent(?:age)?|scored|graded|rated|",
        r"(?:scores?|grades?|ratings?) (?:is|was|of|[0-9]+|one|two|three|four|five|six|seven|eight|nine|ten)|",
        r"out of (?:nine|ten|a hundred|one hundred))\b"
    ))
    .unwrap()
});

pub(super) fn validate(value: Option<&Value>) -> Result<String, Reason> {
    let raw = value
        .ok_or(Reason::MissingField)?
        .as_str()
        .ok_or(Reason::WrongType)?;
    if raw
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
    {
        return Err(Reason::ControlCharacter);
    }
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err(Reason::EmptyField);
    }
    if text.chars().count() > 1000 {
        return Err(Reason::TooLong);
    }
    if text
        .split(|c: char| !c.is_alphabetic())
        .any(|word| word.eq_ignore_ascii_case("band") || word.eq_ignore_ascii_case("bands"))
    {
        return Err(Reason::BandReference);
    }
    if SCORE.is_match(&text) {
        return Err(Reason::ScoreReference);
    }
    if PRACTICE_QUANTITY
        .replace_all(&text, "")
        .chars()
        .any(char::is_numeric)
    {
        return Err(Reason::NumericContent);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn practice_quantities_and_harmless_spacing_are_allowed() {
        for text in [
            "Repeat this sentence 3 times.",
            "Practise for 30 seconds.",
            "Try a 30-second drill with 2–3 short phrases.",
            "Read 2 or 3 sentences, then pause for 1 to 2 seconds.",
            "Replay “score” and listen for the final sound.",
            "Listen to the word abandoned.",
        ] {
            assert_eq!(validate(Some(&json!(text))).as_deref(), Ok(text));
        }
        assert_eq!(
            validate(Some(&json!(
                " \r\nSpeak\t for  30\u{a0}seconds.\nThen  pause. "
            )))
            .unwrap(),
            "Speak for 30 seconds. Then pause."
        );
        assert!(validate(Some(&json!("é".repeat(1000)))).is_ok());
    }

    #[test]
    fn rejection_codes_distinguish_shape_format_and_semantics() {
        assert_eq!(validate(None), Err(Reason::MissingField));
        for (value, reason) in [
            (json!(null), Reason::WrongType),
            (json!(["go"]), Reason::WrongType),
            (json!(" \r\n\t"), Reason::EmptyField),
            (json!("say\u{0} it"), Reason::ControlCharacter),
            (json!("é".repeat(1001)), Reason::TooLong),
            (json!("IELTS BAND7."), Reason::BandReference),
            (json!("Between bands six and seven."), Reason::BandReference),
            (json!("You scored seven."), Reason::ScoreReference),
            (
                json!("Your score is 7 times higher."),
                Reason::ScoreReference,
            ),
            (json!("Seven out of nine."), Reason::ScoreReference),
            (json!("85%. Try 3 times."), Reason::ScoreReference),
            (json!("Fluency 85/100."), Reason::NumericContent),
            (json!("At 00:12 seconds."), Reason::NumericContent),
            (json!("6.5 seconds."), Reason::NumericContent),
            (json!("7/9 times."), Reason::NumericContent),
            (json!("Repeat 3 times. Fluency 89."), Reason::NumericContent),
            (json!("Fluency ７."), Reason::NumericContent),
        ] {
            assert_eq!(validate(Some(&value)), Err(reason), "{value}");
        }
    }
}
