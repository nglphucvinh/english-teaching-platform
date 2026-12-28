"""Portable 16 kHz mono WAVs for the pilot. No microphone or input files."""

import io
import wave


def controls():
    tone = (b"\x00\x20" * 40 + b"\x00\xe0" * 40) * 200  # 200 Hz, one second
    silence = bytes(len(tone))
    return {
        "short": wav(tone + silence[:3200] + tone),
        "pause": wav(tone + silence + tone),
        "silent": wav(silence),
    }


def wav(pcm):
    data = io.BytesIO()
    with wave.open(data, "wb") as writer:
        writer.setparams((1, 2, 16000, 0, "NONE", ""))
        writer.writeframes(pcm)
    return data.getvalue()
