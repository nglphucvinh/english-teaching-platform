"""One continuous unscripted en-US assessment, fed bounded PCM on stdin by Axum."""

import json
import os
import sys
import threading


def markers(results, length_ms):
    cues = []
    count = 0
    for row in results:
        for word in row["Words"]:
            assessment = word.get("PronunciationAssessment", {})
            if "AccuracyScore" not in assessment:
                continue
            count += 1
            if assessment.get("ErrorType") != "Mispronunciation":
                continue
            start = round(word["Offset"] / 10000)
            end = round((word["Offset"] + word["Duration"]) / 10000)
            if not 0 <= start < end <= length_ms:
                raise ValueError("Invalid word timing")
            if len(cues) < 12:
                cues.append({"word": word["Word"], "start_ms": start, "end_ms": end})
    if not count:
        raise ValueError("No word evidence")
    return cues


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
    if not 32000 <= len(pcm) <= 60 * 32000 or len(pcm) % 32 or not any(pcm):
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
        if not stopped.wait(85) or failed.is_set():
            raise RuntimeError("Assessment unavailable")
    finally:
        recognizer.stop_continuous_recognition()
    return markers(rows, len(pcm) // 32)


if __name__ == "__main__":
    try:
        import azure.cognitiveservices.speech as sdk

        print(json.dumps(recognize(sys.stdin.buffer.read(60 * 32000 + 1), sdk)))
    except Exception:
        # Never forward raw diagnostics, credentials, transcripts or provider JSON.
        sys.exit(1)
