"""Offline checks for the worker embedded by the Rust API."""

import json
import os
import unittest
from types import SimpleNamespace
from unittest.mock import MagicMock, patch

from src.azure_speech import markers, recognize


def word(ms=200, error="Mispronunciation"):
    return {
        "Word": "comfortable",
        "Duration": 2000000,
        "Offset": ms * 10000,
        "PronunciationAssessment": {"AccuracyScore": 53, "ErrorType": error},
    }


@patch.dict(os.environ, SPEECH_KEY="dummy", SPEECH_REGION="southeastasia")
class SpeechTests(unittest.TestCase):
    def setUp(self):
        self.sdk = MagicMock()
        self.recognizer = self.sdk.SpeechRecognizer.return_value
        self.stream = self.sdk.audio.PushAudioInputStream.return_value
        self.stream.close.side_effect = self.complete
        self.pcm = bytes([1]) * 32000 * 40

    def emit(self, offset):
        result = SimpleNamespace(
            reason=self.sdk.ResultReason.RecognizedSpeech,
            json=json.dumps({"NBest": [{"Words": [word(offset), word(error="None")]}]}),
        )
        self.recognizer.recognized.connect.call_args.args[0](SimpleNamespace(result=result))

    def complete(self):
        self.emit(200)
        self.emit(38000)
        self.recognizer.session_stopped.connect.call_args.args[0](None)

    def test_continuous_finals_only_return_bounded_replay_data(self):
        self.assertEqual(recognize(self.pcm, self.sdk), [
            {"word": "comfortable", "start_ms": 200, "end_ms": 400},
            {"word": "comfortable", "start_ms": 38000, "end_ms": 38200},
        ])
        self.stream.write.assert_called_once_with(self.pcm)
        self.assertEqual(self.sdk.PronunciationAssessmentConfig.call_args.kwargs["reference_text"], "")
        self.sdk.PronunciationAssessmentConfig.return_value.enable_prosody_assessment.assert_not_called()
        self.recognizer.stop_continuous_recognition.assert_called_once()

    def test_cancellation_discards_partial_results(self):
        def cancel():
            self.emit(200)
            self.recognizer.canceled.connect.call_args.args[0](
                SimpleNamespace(reason=self.sdk.CancellationReason.Error)
            )

        self.stream.close.side_effect = cancel
        with self.assertRaises(RuntimeError):
            recognize(self.pcm, self.sdk)
        self.recognizer.stop_continuous_recognition.assert_called_once()

    def test_reject_invalid_input_before_connecting(self):
        for pcm in (b"", bytes(32000), b"x" * 31999, self.pcm + self.pcm):
            with self.assertRaises(ValueError):
                recognize(pcm, self.sdk)
        self.sdk.SpeechRecognizer.assert_not_called()

    def test_no_evidence_and_out_of_clip(self):
        for rows in ([], [{"Words": [{}]}], [{"Words": [word(900)]}]):
            with self.assertRaises(ValueError):
                markers(rows, 1000)
        self.assertEqual(markers([{"Words": [word(error="None")]}], 1000), [])
        self.assertEqual(len(markers([{"Words": [word()] * 15}], 1000)), 12)
