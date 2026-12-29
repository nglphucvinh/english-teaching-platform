"""One continuous unscripted en-US assessment, fed bounded PCM on stdin by Axum."""

import json
import math
import os
import sys
import threading

MAX_SECONDS = 180


def score(value):
    if type(value) not in (int, float) or not math.isfinite(value) or not 0 <= value <= 100:
        raise ValueError("Invalid score")
    return value


def markers(results, length_ms):
    """Summarize all scored words. Keep only the most useful replay evidence."""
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
            sounds = [
                {"symbol": item["Phoneme"], "accuracy": score(item["PronunciationAssessment"]["AccuracyScore"])}
                for item in word.get("Phonemes", [])
                if item.get("Phoneme") and "AccuracyScore" in item.get("PronunciationAssessment", {})
            ]
            candidates.append({
                "word": word["Word"], "start_ms": start, "end_ms": end,
                "accuracy": accuracy, "flagged": flagged,
                "sound": min(sounds, key=lambda sound: sound["accuracy"], default=None),
            })
        flow = row.get("PronunciationAssessment", {}).get("FluencyScore")
        if flow is not None and count > previous:
            weighted_flow += score(flow) * (count - previous)
            flow_words += count - previous
    if not count:
        raise ValueError("No word evidence")
    candidates.sort(key=lambda item: (not item["flagged"], item["accuracy"]))
    return {
        "accuracy": round(total / count, 1),
        "fluency": round(weighted_flow / flow_words, 1) if flow_words == count else None,
        "words": count,
        "attention": len(candidates),
        "cues": sorted(candidates[:12], key=lambda item: item["start_ms"]),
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
    assessment.apply_to(recognizer)
    return recognizer, stream, assessment


def recognize(pcm, sdk):
    if not 32000 <= len(pcm) <= MAX_SECONDS * 32000 or len(pcm) % 32 or not any(pcm):
        raise ValueError("Invalid clip")
    recognizer, stream, assessment = create_recognizer(
        sdk, os.environ["SPEECH_KEY"], os.environ["SPEECH_REGION"]
    )
    stopped = threading.Event()
    failed = threading.Event()
    rows = []

    def on_result(event):
        try:
            if event.result.reason == sdk.ResultReason.RecognizedSpeech:
                rows.append(json.loads(event.result.json)["NBest"][0])
        except (ValueError, KeyError, TypeError, IndexError):
            failed.set()

    def on_cancel(event):
        if event.reason != sdk.CancellationReason.EndOfStream:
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
        if not stopped.wait(MAX_SECONDS + 45) or failed.is_set():
            raise RuntimeError("Assessment unavailable")
    finally:
        recognizer.stop_continuous_recognition()
    return markers(rows, len(pcm) // 32)


if __name__ == "__main__":
    try:
        import azure.cognitiveservices.speech as sdk

        print(json.dumps(recognize(sys.stdin.buffer.read(MAX_SECONDS * 32000 + 1), sdk)))
    except Exception:
        # Never forward raw diagnostics, credentials, transcripts or provider JSON.
        sys.exit(1)
