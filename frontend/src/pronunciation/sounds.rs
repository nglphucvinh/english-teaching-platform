//! Listening prompts for the owning teacher. Selection never changes the draft.
use super::*;

#[derive(Clone, Deserialize)]
pub(super) struct Detail {
    symbol: String,
    accuracy: f64,
    top: Vec<String>,
}

impl Detail {
    fn explanation(&self) -> String {
        let expected = &self.symbol;
        match self.top.as_slice() {
            [] => format!("Expected /{expected}/. No match estimate available."),
            [only] if only == expected => format!(
                "Azure ranked the expected /{expected}/ first. Replay the phrase to check clarity."
            ),
            [other] => format!(
                "Expected /{expected}/. Azure ranked /{other}/ first. Listen for a possible difference."
            ),
            tied => format!(
                "Expected /{expected}/. Azure tied /{}/ for first. No single match stands out.",
                tied.join("/ and /")
            ),
        }
    }
}

fn unique_lowest(sounds: &[Detail]) -> Option<usize> {
    let (index, lowest) = sounds
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.accuracy.total_cmp(&b.accuracy))?;
    sounds
        .iter()
        .enumerate()
        .all(|(i, s)| i == index || s.accuracy > lowest.accuracy)
        .then_some(index)
}

pub(super) fn details(word: &Word) -> impl IntoView + use<> {
    let differs = word.whisper_word.is_some();
    let initial = if differs {
        None
    } else {
        unique_lowest(&word.sounds)
    };
    let selected = RwSignal::new(initial);
    let prompt = if differs {
        "Check the wording first. These sounds follow Azure’s word."
    } else {
        "Several sounds share the lowest score. Listen to the whole word."
    };
    let notes = word
        .sounds
        .iter()
        .map(Detail::explanation)
        .collect::<Vec<_>>();
    let buttons = word
        .sounds
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let symbol = format!("/{}/", s.symbol);
            let label = format!(
                "Sound {} · {symbol} · accuracy {} out of 100",
                i + 1,
                s.accuracy
            );
            view! {
                <button type="button" aria-label=label
                    aria-pressed=move || (selected.get()==Some(i)).to_string()
                    on:click=move |_| selected.set(Some(i))>
                    {symbol}<small>{s.accuracy}</small>
                </button>
            }
        })
        .collect_view();
    view! {
        <details class="sound-details">
            <summary>"Sound details"</summary>
            <div class="sound-body">
                <small>"Azure sound accuracy · out of 100"</small>
                <div class="sound-options" role="group" aria-label="Sounds in word order">{buttons}</div>
                <div class="sound-note" aria-live="polite">
                    {move || selected.get().map_or_else(|| prompt.to_owned(), |i| notes[i].clone())}
                </div>
            </div>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_only_a_unique_low_score_in_word_order() {
        let sound = |accuracy| Detail {
            symbol: "ə".into(),
            accuracy,
            top: vec![],
        };
        assert_eq!(unique_lowest(&[sound(59.), sound(59.)]), None);
        assert_eq!(unique_lowest(&[sound(59.), sound(80.), sound(59.)]), None);
        assert_eq!(
            unique_lowest(&[sound(72.), sound(44.), sound(72.)]),
            Some(1)
        );
    }
}
