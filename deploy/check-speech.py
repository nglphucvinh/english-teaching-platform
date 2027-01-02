"""Offline native runtime check. Use a generated signal and no Azure credentials."""

import json
import platform
import runpy
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

FFMPEG_TIMEOUT = 15


def probe_ffmpeg(stage, command):
    # Only the offline probe can retry. No audio or credentials go to Azure.
    for attempt in (1, 2):
        try:
            return subprocess.check_output(command, timeout=FFMPEG_TIMEOUT)
        except subprocess.TimeoutExpired as exc:
            reason = f"FFmpeg {stage} timed out after {FFMPEG_TIMEOUT}s (attempt {attempt}/2)"
            if attempt == 2:
                raise SystemExit(reason) from exc
            print(f"{reason}. Retrying once.", file=sys.stderr)
        except subprocess.CalledProcessError as exc:
            raise SystemExit(f"FFmpeg {stage} failed with exit code {exc.returncode}") from exc
        except OSError as exc:
            raise SystemExit(f"Cannot run FFmpeg for {stage}: {exc.strerror}") from exc


def decode(ffmpeg):
    # Keep half a second of padding on either side to verify the selected interval.
    signal = b"\x00\x10\x00\xf0" * 8000
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "signal.wav"
        with wave.open(str(path), "wb") as wav:
            wav.setparams((1, 2, 16000, 0, "NONE", ""))
            wav.writeframes(bytes(16000) + signal + bytes(16000))
        output = probe_ffmpeg("clip decode", [
            ffmpeg, "-nostdin", "-v", "error", "-xerror", "-protocol_whitelist", "file",
            "-threads", "1", "-f", "wav", "-i", str(path), "-map", "0:a:0",
            "-ss", "500ms", "-t", "1000ms", "-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1",
        ])
    if output != signal:
        raise SystemExit("FFmpeg clip mismatch")
    return output


def main(ffmpeg):
    if not Path(ffmpeg).is_absolute() or not Path(ffmpeg).is_file():
        raise SystemExit("FFmpeg executable not found")
    try:
        import azure.cognitiveservices.speech as sdk
    except (ImportError, OSError) as exc:
        raise SystemExit(f"Cannot load Azure Speech SDK: {exc}") from exc
    version_info = probe_ffmpeg("version check", [ffmpeg, "-version"]).split()
    if len(version_info) < 3 or version_info[:2] != [b"ffmpeg", b"version"]:
        raise SystemExit("Unrecognized FFmpeg version output")
    version = version_info[2].decode("ascii", errors="replace")
    samples = decode(ffmpeg)
    worker = runpy.run_path("backend/src/azure_speech.py")
    recognizer, stream, assessment = worker["create_recognizer"](sdk, "offline", "southeastasia")
    # Exercise the native push stream, without calling start_continuous_recognition.
    try:
        settings = json.loads(assessment.to_json())
        if settings.get("phonemeAlphabet") != "IPA" or settings.get("nbestPhonemeCount") != 5:
            raise SystemExit("Speech SDK sound configuration mismatch")
        stream.write(samples)
    finally:
        stream.close()
    print(f"Speech runtime OK | {platform.machine()} | Python {platform.python_version()} | "
          f"Speech SDK {sdk.__version__} | FFmpeg {version} | {len(samples)} PCM bytes | offline")


if __name__ == "__main__":
    main(sys.argv[1])
