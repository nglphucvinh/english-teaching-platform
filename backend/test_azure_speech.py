"""Offline checks for the worker embedded by the Rust API."""

import json
import os
import unittest
from types import SimpleNamespace
from unittest.mock import MagicMock, patch

from src.azure_speech import AssessmentCancelled, encode_result, markers, recognize


def phone(name, accuracy, *matches):
    return {"Phoneme": name, "PronunciationAssessment": {
        "AccuracyScore": accuracy,
        "NBestPhonemes": [{"Phoneme": label, "Score": value} for label, value in matches],
    }}


def word(ms=200, error="Mispronunciation", accuracy=53):
    return {
        "Word": "comfortable",
        "Duration": 2000000,
        "Offset": ms * 10000,
        "PronunciationAssessment": {"AccuracyScore": accuracy, "ErrorType": error},
    }


@patch.dict(os.environ, SPEECH_KEY="dummy", SPEECH_REGION="southeastasia")
class SpeechTests(unittest.TestCase):
    def setUp(self):
        self.sdk = MagicMock()
        self.recognizer = self.sdk.SpeechRecognizer.return_value
        self.stream = self.sdk.audio.PushAudioInputStream.return_value
        self.stream.close.side_effect = self.complete
        self.pcm = bytes([1]) * 32000 * 180

    def emit(self, offset):
        result = SimpleNamespace(
            reason=self.sdk.ResultReason.RecognizedSpeech,
            json=json.dumps({"NBest": [{"PronunciationAssessment": {"FluencyScore": 82}, "Words": [word(offset), word(error="None", accuracy=95)]}]}),
        )
        self.recognizer.recognized.connect.call_args.args[0](SimpleNamespace(result=result))

    def complete(self):
        self.emit(200)
        self.emit(179500)
        self.recognizer.session_stopped.connect.call_args.args[0](None)

    def test_continuous_finals_only_return_bounded_replay_data(self):
        result = recognize(self.pcm, self.sdk)
        self.assertEqual(result["accuracy"], 74)
        self.assertEqual(result["fluency"], 82)
        self.assertEqual(result["words"], 4)
        self.assertEqual(result["attention"], 2)
        self.assertEqual([c["start_ms"] for c in result["cues"]], [200, 179500])
        self.assertTrue(all(c["flagged"] for c in result["cues"]))
        self.stream.write.assert_called_once_with(self.pcm)
        self.assertEqual(self.sdk.PronunciationAssessmentConfig.call_args.kwargs["reference_text"], "")
        config = self.sdk.PronunciationAssessmentConfig.return_value
        self.assertEqual(config.phoneme_alphabet, "IPA")
        self.assertEqual(config.nbest_phoneme_count, 5)
        config.apply_to.assert_called_once_with(self.recognizer)
        self.sdk.PronunciationAssessmentConfig.return_value.enable_prosody_assessment.assert_not_called()
        self.recognizer.stop_continuous_recognition.assert_called_once()

    def test_cancellation_discards_partial_results(self):
        def cancel():
            self.emit(200)
            self.recognizer.canceled.connect.call_args.args[0](
                SimpleNamespace(cancellation_details=SimpleNamespace(
                    reason=self.sdk.CancellationReason.Error, code=code, error_details="private"
                ))
            )

        self.stream.close.side_effect = cancel
        codes = self.sdk.CancellationErrorCode
        for code, expected in [(codes.AuthenticationFailure, 40), (codes.TooManyRequests, 41),
                               (codes.Forbidden, 41), (codes.ConnectionFailure, 1)]:
            with self.assertRaises(AssessmentCancelled) as caught:
                recognize(self.pcm, self.sdk)
            self.assertEqual(caught.exception.exit_code, expected)
            self.assertNotIn("private", str(caught.exception))
        self.assertEqual(self.recognizer.stop_continuous_recognition.call_count, 4)

    def test_normal_end_of_stream_is_not_a_failure(self):
        def end():
            self.emit(200)
            details = SimpleNamespace(reason=self.sdk.CancellationReason.EndOfStream)
            self.recognizer.canceled.connect.call_args.args[0](SimpleNamespace(cancellation_details=details))

        self.stream.close.side_effect = end
        self.assertEqual(recognize(self.pcm, self.sdk)["words"], 2)

    def test_reject_invalid_input_before_connecting(self):
        for pcm in (b"", bytes(32000), b"x" * 31999, self.pcm + bytes(32)):
            with self.assertRaises(ValueError):
                recognize(pcm, self.sdk)
        self.sdk.SpeechRecognizer.assert_not_called()

    def test_no_evidence_and_out_of_clip(self):
        for rows in ([], [{"Words": [{}]}], [{"Words": [word(900)]}]):
            with self.assertRaises(ValueError):
                markers(rows, 1000)
        result = markers([{"Words": [word(error="None", accuracy=95)]}], 1000)
        self.assertEqual(result["cues"], [])
        self.assertEqual(result["accuracy"], 95)
        self.assertIsNone(result["fluency"])

    def test_retains_every_candidate_in_playback_order(self):
        words = [word(ms=i * 250, accuracy=40 + i) for i in reversed(range(26))]
        result = markers([{"Words": words}], 7000)
        self.assertEqual(result["accuracy_sum"], sum(range(40, 66)))
        self.assertEqual(result["attention"], 26)
        self.assertEqual([c["start_ms"] for c in result["cues"]], list(range(0, 6500, 250)))

    def test_only_review_words_keep_ordered_sounds_and_top_ties(self):
        phones = [
            phone("w", 44, ("w", 100), ("v", 60)),
            phone("i", 100, ("e", 62), ("ɪ", 100), ("i", 100), ("i", 100)),
            phone("w", 80, ("v", 90), ("w", 55)),
        ]
        result = markers([{"Words": [
            dict(word(error="None", accuracy=75), Phonemes=phones),
            dict(word(ms=31000, accuracy=85), Phonemes=phones),
        ]}], 35000)
        self.assertEqual(result["attention"], 1)
        cue = result["cues"][0]
        self.assertEqual(cue["start_ms"], 31000)
        self.assertTrue(cue["flagged"])
        self.assertEqual(cue["accuracy"], 85)
        self.assertEqual(cue["sound"], {"symbol": "w", "accuracy": 44})
        self.assertEqual(cue["sounds"], [
            {"symbol": "w", "accuracy": 44, "top": ["w"]},
            {"symbol": "i", "accuracy": 100, "top": ["ɪ", "i"]},
            {"symbol": "w", "accuracy": 80, "top": ["v"]},
        ])
        self.assertEqual(json.loads(encode_result(result)), result)

    def test_incomplete_or_excessive_sound_data_keeps_the_word(self):
        def cue(phones):
            return markers([{"Words": [dict(word(), Phonemes=phones)]}], 1000)["cues"][0]

        one = phone("i", 80)
        for invalid in [None, {}, phone(" ", 53), phone("k", -1), phone("k", True)]:
            partial = cue([one, invalid])
            self.assertNotIn("sounds", partial)
            self.assertEqual(partial["sound"]["symbol"], "i")
        self.assertNotIn("sounds", cue([one] * 25))
        for choices in [None, [], {}, [None], [{}], [{"Score": 80, "Phoneme": "a"}] * 6,
                        [{"Score": 80, "Phoneme": "i"}, {"Score": False, "Phoneme": "k"}]]:
            one["PronunciationAssessment"]["NBestPhonemes"] = choices
            self.assertEqual(cue([one])["sounds"][0]["top"], [])

    def test_output_budget_falls_back_to_every_original_cue(self):
        phones = [phone("ə", 64, ("ə", 95), ("ʌ", 95))] * 24
        rows = [{"Words": [dict(word(i * 180), Phonemes=phones) for i in range(950)]}]
        result = markers(rows, 180000)
        data = encode_result(result)
        self.assertLessEqual(len(data), 1024 * 1024)
        cues = json.loads(data)["cues"]
        self.assertEqual(len(cues), 950)
        self.assertTrue(all("sounds" not in cue and cue["sound"]["symbol"] == "ə" for cue in cues))

    def test_lower_scores_sounds_and_weighted_fluency(self):
        low = word(ms=50, error="None", accuracy=73)
        low["Phonemes"] = [
            {"Phoneme": "k", "PronunciationAssessment": {"AccuracyScore": 88}},
            {"Phoneme": "m", "PronunciationAssessment": {"AccuracyScore": 67}},
        ]
        result = markers([
            {"Words": [low], "PronunciationAssessment": {"FluencyScore": 60}},
            {"Words": [word(), word()], "PronunciationAssessment": {"FluencyScore": 90}},
        ], 1000)
        self.assertEqual(result["fluency"], 80)
        self.assertFalse(result["cues"][0]["flagged"])
        self.assertEqual(result["cues"][0]["sound"], {"symbol": "m", "accuracy": 67})
        for invalid in (-1, 101, float("nan"), True):
            with self.assertRaises(ValueError):
                markers([{"Words": [word(accuracy=invalid)]}], 1000)
