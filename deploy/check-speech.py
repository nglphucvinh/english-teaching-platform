"""Offline native runtime check. Use a generated signal and no Azure credentials."""

import platform
import runpy
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

import azure.cognitiveservices.speech as sdk


def decode(ffmpeg):
    # Keep half a second of padding on either side to verify the selected interval.
    signal = b"\x00\x10\x00\xf0" * 8000
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "signal.wav"
        with wave.open(str(path), "wb") as wav:
            wav.setparams((1, 2, 16000, 0, "NONE", ""))
            wav.writeframes(bytes(16000) + signal + bytes(16000))
        output = subprocess.check_output([
            ffmpeg, "-nostdin", "-v", "error", "-xerror", "-protocol_whitelist", "file",
            "-threads", "1", "-f", "wav", "-i", str(path), "-map", "0:a:0",
            "-ss", "500ms", "-t", "1000ms", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1",
        ], timeout=10)
    if output != signal:
        raise RuntimeError("FFmpeg clip mismatch")
    return output


def main(ffmpeg):
    if not Path(ffmpeg).is_absolute():
        raise RuntimeError("FFmpeg executable not found")
    version = subprocess.check_output([ffmpeg, "-version"], text=True, timeout=5).split()[2]
    samples = decode(ffmpeg)
    worker = runpy.run_path("backend/src/azure_speech.py")
    recognizer, stream, assessment = worker["create_recognizer"](sdk, "offline", "southeastasia")
    # Exercise the native push stream, without calling start_continuous_recognition.
    try:
        stream.write(samples)
    finally:
        stream.close()
    print(f"Speech runtime OK | {platform.machine()} | Python {platform.python_version()} | "
          f"Speech SDK {sdk.__version__} | FFmpeg {version} | {len(samples)} PCM bytes | offline")


if __name__ == "__main__":
    main(sys.argv[1])
