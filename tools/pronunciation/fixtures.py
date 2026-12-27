"""Generate a controlled, synthetic-only corpus using an installed macOS voice."""

import subprocess
import tempfile
from pathlib import Path

import numpy as np
import soundfile as sf

from models import ROOT

RATE = 16_000
TEXT = "I usually wear blue jeans because they are comfortable."
VOICES = ("Samantha", "Daniel")
VARIANTS = ("clean", "substitution", "pause", "noise", "silence")
CASES = tuple(f"{voice}-{variant}" for voice in VOICES for variant in VARIANTS)
# One possible US English reading. Each token group corresponds to one word in TEXT.
PHONES = (
    "AY1",
    "Y UW1 ZH AH0 L IY0",
    "W EH1 R",
    "B L UW1",
    "JH IY1 N Z",
    "B IH0 K AO1 Z",
    "DH EY1",
    "AA1 R",
    "K AH1 M F ER0 T AH0 B AH0 L",
)


def synthesize(voice, path, text):
    subprocess.run(
        [
            "say",
            "-v",
            voice,
            "-r",
            "135",
            "--file-format=WAVE",
            "--data-format=LEI16@16000",
            "-o",
            path,
            text,
        ],
        check=True,
    )
    x, rate = sf.read(path, dtype="float32")
    active = np.flatnonzero(np.abs(x) > 0.003)
    if rate != RATE or x.ndim != 1 or not active.size:
        raise ValueError(f"Expected nonempty 16 kHz mono speech. Check the {voice} voice.")
    return x[max(0, active[0] - 800) : active[-1] + 801]


def variants(jeans, beans, tail):
    def join(first, gap):
        return np.concatenate((first, np.zeros(round(RATE * gap)), tail))

    clean = join(jeans, 0.15)
    rng = np.random.default_rng(23)
    noise = rng.normal(size=len(clean))
    noise *= np.sqrt(np.mean(clean**2) / (10 * np.mean(noise**2)))  # +10 dB SNR
    return {
        "clean": clean,
        "substitution": join(beans, 0.15),
        "pause": join(jeans, 1.35),
        "noise": clean + noise,
        "silence": np.zeros_like(clean),
    }


def generate(voice):
    folder = ROOT / "fixtures"
    folder.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        parts = [
            synthesize(voice, Path(tmp) / f"{n}.wav", text)
            for n, text in enumerate(
                (
                    "I usually wear blue jeans",
                    "I usually wear blue beans",
                    "because they are comfortable.",
                )
            )
        ]
    corpus = variants(*parts)
    gain = 0.9 / max(np.max(np.abs(x)) for x in corpus.values())
    for name, data in corpus.items():
        sf.write(folder / f"{voice}-{name}.wav", data * gain, RATE, subtype="PCM_16")
        print(f"{voice}-{name}: {len(data) / RATE:.3f} s")


if __name__ == "__main__":
    for voice in VOICES:
        generate(voice)
