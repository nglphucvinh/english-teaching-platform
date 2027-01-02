"""One continuous unscripted en-US assessment, fed bounded PCM on stdin by Axum."""

import json
import math
import os
import sys
import threading

MAX_SECONDS = 180
MAX_PHONEMES = 24
NBEST = 5
MAX_RESULT_BYTES = 1024 * 1024


def score(value):
    if type(value) not in (int, float) or not math.isfinite(value) or not 0 <= value <= 100:
        raise ValueError("Invalid score")
    return value


def symbol(value):
    if (not isinstance(value, str) or not value or not value.isprintable()
            or len(value.encode()) > 16 or any(c.isspace() for c in value)):
        raise ValueError("Invalid phoneme")
    return value


def top_matches(choices):
    """Keep only the leading sound(s). A candidate score is not accuracy."""
    if not isinstance(choices, list) or not 1 <= len(choices) <= NBEST:
        return []
    try:
        ranked = [(symbol(c["Phoneme"]), score(c["Score"])) for c in choices]
    except (TypeError, KeyError, ValueError, OverflowError):
        return []
    best = max(points for _, points in ranked)
    return list(dict.fromkeys(name for name, points in ranked if points == best))


def sound_evidence(phonemes):
    # Never present a partial word as its complete sound sequence.
    if not isinstance(phonemes, list):
        return None, []
    lowest = None
    sounds = []
    for item in phonemes:
        try:
            assessment = item["PronunciationAssessment"]
            accuracy = score(assessment["AccuracyScore"])
            name = symbol(item["Phoneme"])
        except (TypeError, KeyError, ValueError, OverflowError):
            continue
        if lowest is None or accuracy < lowest["accuracy"]:
            lowest = {"symbol": name, "accuracy": accuracy}
        if len(phonemes) <= MAX_PHONEMES:
            sounds.append({
                "symbol": name, "accuracy": accuracy,
                "top": top_matches(assessment.get("NBestPhonemes")),
            })
    return lowest, sounds if len(sounds) == len(phonemes) else []


def markers(results, length_ms):
    """Summarize all scored words. Keep all review occurrences in playback order."""
    candidates = []
    total = count = weighted_flow = flow_words = 0
    for row in results:
        previous = count
        for word in row["Words"]:
            assessment = word.get("PronunciationAssessment", {})
            if "AccuracyScore" not in assessment:
                continue
            accuracy = score(assessment["AccuracyScore"])
            count += 1
            total += accuracy
            flagged = assessment.get("ErrorType") == "Mispronunciation"
            # 75 is a listening prompt chosen by the app, never an IELTS boundary.
            if not flagged and accuracy >= 75:
                continue
            start = round(word["Offset"] / 10000)
            end = round((word["Offset"] + word["Duration"]) / 10000)
            if not 0 <= start < end <= length_ms:
                raise ValueError("Invalid word timing")
            lowest, sounds = sound_evidence(word.get("Phonemes"))
            candidates.append({
                "word": word["Word"], "start_ms": start, "end_ms": end,
                "accuracy": accuracy, "flagged": flagged,
                "sound": lowest,
                **({"sounds": sounds} if sounds else {}),
            })
        flow = row.get("PronunciationAssessment", {}).get("FluencyScore")
        if flow is not None and count > previous:
            weighted_flow += score(flow) * (count - previous)
            flow_words += count - previous
    if not count:
        raise ValueError("No word evidence")
    return {
        "accuracy": round(total / count, 1),
        "accuracy_sum": total,
        "fluency": round(weighted_flow / flow_words, 1) if flow_words == count else None,
        "words": count,
        "attention": len(candidates),
        "cues": sorted(candidates, key=lambda item: item["start_ms"]),
    }


def create_recognizer(sdk, key, region):
    """Initialize the actual SDK objects without starting a network session."""
    config = sdk.SpeechConfig(subscription=key, region=region)
    config.output_format = sdk.OutputFormat.Detailed
    stream = sdk.audio.PushAudioInputStream(
        stream_format=sdk.audio.AudioStreamFormat(samples_per_second=16000, bits_per_sample=16, channels=1)
    )
    recognizer = sdk.SpeechRecognizer(
        speech_config=config, audio_config=sdk.audio.AudioConfig(stream=stream), language="en-US"
    )
    assessment = sdk.PronunciationAssessmentConfig(
        reference_text="",
        grading_system=sdk.PronunciationAssessmentGradingSystem.HundredMark,
        granularity=sdk.PronunciationAssessmentGranularity.Phoneme,
        enable_miscue=False,
    )
    assessment.phoneme_alphabet = "IPA"
    assessment.nbest_phoneme_count = NBEST
    assessment.apply_to(recognizer)
    return recognizer, stream, assessment


class AssessmentCancelled(RuntimeError):
    """Only the exit code crosses the process boundary. See pronunciation.rs."""

    def __init__(self, code, sdk):
        super().__init__("Assessment unavailable")
        if code == sdk.CancellationErrorCode.AuthenticationFailure:
            self.exit_code = 40
        elif code in (sdk.CancellationErrorCode.TooManyRequests, sdk.CancellationErrorCode.Forbidden):
            # The Speech SDK uses Forbidden for exhausted subscription quota.
            self.exit_code = 41
        else:
            self.exit_code = 1


def recognize(pcm, sdk):
    if not 32000 <= len(pcm) <= MAX_SECONDS * 32000 or len(pcm) % 32 or not any(pcm):
        raise ValueError("Invalid clip")
    recognizer, stream, assessment = create_recognizer(
        sdk, os.environ["SPEECH_KEY"], os.environ["SPEECH_REGION"]
    )
    stopped = threading.Event()
    failed = threading.Event()
    cancellation = None
    rows = []

    def on_result(event):
        try:
            if event.result.reason == sdk.ResultReason.RecognizedSpeech:
                rows.append(json.loads(event.result.json)["NBest"][0])
        except (ValueError, KeyError, TypeError, IndexError):
            failed.set()

    def on_cancel(event):
        nonlocal cancellation
        details = event.cancellation_details
        if details.reason != sdk.CancellationReason.EndOfStream:
            cancellation = AssessmentCancelled(details.code, sdk)
            failed.set()
        stopped.set()

    recognizer.recognized.connect(on_result)
    recognizer.canceled.connect(on_cancel)
    recognizer.session_stopped.connect(lambda _: stopped.set())
    recognizer.start_continuous_recognition()
    try:
        try:
            stream.write(pcm)
        finally:
            stream.close()
        finished = stopped.wait(MAX_SECONDS + 45)
        if cancellation is not None:
            raise cancellation
        if not finished or failed.is_set():
            raise RuntimeError("Assessment unavailable")
    finally:
        recognizer.stop_continuous_recognition()
    return markers(rows, len(pcm) // 32)


def encode_result(result):
    # Preserve every review occurrence under the API's 1 MiB worker limit.
    data = json.dumps(result, ensure_ascii=False, separators=(",", ":")).encode()
    if len(data) > MAX_RESULT_BYTES:
        for cue in result["cues"]:
            cue.pop("sounds", None)
        data = json.dumps(result, ensure_ascii=False, separators=(",", ":")).encode()
        if len(data) > MAX_RESULT_BYTES:
            raise ValueError("Oversized assessment")
    return data


if __name__ == "__main__":
    try:
        import azure.cognitiveservices.speech as sdk

        pcm = sys.stdin.buffer.read(MAX_SECONDS * 32000 + 1)
        sys.stdout.buffer.write(encode_result(recognize(pcm, sdk)))
    except AssessmentCancelled as error:
        sys.exit(error.exit_code)
    except Exception:
        # Never forward raw diagnostics, credentials, transcripts or provider JSON.
        sys.exit(1)
