"""Fast tests with no model downloads, network, macOS voices or credentials."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import numpy as np

import analyzers
import fixtures
import models
from space.acoustics import praat


class BenchmarkTests(unittest.TestCase):
    def test_controls(self):
        rate = fixtures.RATE
        t = np.arange(rate) / rate
        tone = np.sin(2 * np.pi * 180 * t)
        clips = fixtures.variants(tone, tone / 2, tone)
        self.assertEqual(tuple(clips), fixtures.VARIANTS)
        self.assertEqual(len(clips["pause"]) - len(clips["clean"]), round(1.2 * rate))
        np.testing.assert_array_equal(clips["pause"][-rate:], clips["clean"][-rate:])
        np.testing.assert_array_equal(clips["substitution"][:rate], tone / 2)
        self.assertFalse(clips["silence"].any())
        noise = clips["noise"] - clips["clean"]
        self.assertAlmostEqual(np.mean(clips["clean"] ** 2) / np.mean(noise**2), 10)
        np.testing.assert_array_equal(
            clips["noise"], fixtures.variants(tone, tone / 2, tone)["noise"]
        )

    def test_pitch_and_gap(self):
        t = np.arange(fixtures.RATE) / fixtures.RATE
        tone = np.sin(2 * np.pi * 200 * t)
        audio = np.concatenate([tone, np.zeros(fixtures.RATE), tone])
        result = praat(audio)
        self.assertAlmostEqual(result["median_hz"], 200, delta=2)
        [(start, end)] = result["internal_gaps_s"]
        self.assertAlmostEqual(start, 1, delta=0.05)
        self.assertAlmostEqual(end, 2, delta=0.05)

    def test_verify_never_fetches_during_inference(self):
        with (
            TemporaryDirectory() as tmp,
            patch.object(models, "ROOT", Path(tmp)),
            patch("models.subprocess.run") as fetch,
        ):
            with self.assertRaises(ValueError):
                models.verify(["whisper"])
            fetch.assert_not_called()

    def test_reject_corrupt_download(self):
        with (
            TemporaryDirectory() as tmp,
            patch.object(models, "ROOT", Path(tmp)),
            patch("models.subprocess.run") as fetch,
        ):
            fetch.side_effect = lambda args, **kwargs: Path(args[-1]).write_bytes(b"broken")
            with self.assertRaisesRegex(ValueError, "Checksum mismatch"):
                models.verify(["whisper"], download=True)
            self.assertEqual(list((Path(tmp) / "whisper").iterdir()), [])

    def test_openpronounce_withholds_unreliable_output(self):
        with patch(
            "openpronounce.assess",
            return_value={"reliable": False, "reasons": ["too short"], "scores": {"total": 91}},
        ) as assess:
            x = np.zeros(16_000)
            self.assertEqual(analyzers.openpronounce(False)(x), {"withheld": ["too short"]})
            self.assertFalse(assess.call_args.kwargs["acoustic"])


if __name__ == "__main__":
    unittest.main()
