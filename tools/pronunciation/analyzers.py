"""CPU-only analyzers. Import heavy dependencies in their own worker processes."""

import dataclasses
import itertools
import json
from statistics import median

from fixtures import PHONES, RATE, TEXT
from models import ROOT


def praat(x):
    import parselmouth
    from parselmouth.praat import call

    sound = parselmouth.Sound(x, sampling_frequency=RATE)
    pitch = sound.to_pitch(pitch_floor=75, pitch_ceiling=500).selected_array["frequency"]
    voiced = pitch[pitch > 0]
    grid = call(sound, "To TextGrid (silences)", 100, 0.01, -25, 0.25, 0.1, "gap", "speech")
    gaps = []
    # Exclude leading and trailing silence.
    for index in range(2, call(grid, "Get number of intervals", 1)):
        if call(grid, "Get label of interval", 1, index) == "gap":
            start = call(grid, "Get start time of interval", 1, index)
            end = call(grid, "Get end time of interval", 1, index)
            gaps.append([round(start, 3), round(end, 3)])
    return {
        "median_hz": round(float(median(voiced)), 1) if voiced.size else None,
        "internal_gaps_s": gaps,
    }


def openpronounce(free):
    import openpronounce as op

    # Point the pinned English registry entry at the verified local ASR snapshot.
    if free:
        op.LANGUAGES["en"] = dataclasses.replace(op.LANGUAGES["en"], asr_model=str(ROOT / "asr"))

    def analyze(x):
        # acoustic=False disables the reference TTS request. Free mode never uses TTS.
        result = (
            op.assess(x)
            if free
            else op.assess(x, TEXT, acoustic=False, transcription=False, prosody=False)
        )
        if not result["reliable"]:
            return {"withheld": result["reasons"]}
        if free:
            return {
                "scores": result["scores"],
                "recognized": result["transcribe"],
                "unclear": result["unclear_words"],
            }
        return {
            "scores": result["scores"],
            "flags": [
                [w["word"], w["start"], w["end"]]
                for w in result["differences"]["words"]
                if w["mispronounced"]
            ],
        }

    return analyze


def whisper_ctc():
    """Raw acoustic evidence only. Never import Hub code or unpickle a regressor."""
    import torch
    import whisper
    from safetensors.torch import load_file
    from torch import nn
    from torchaudio.functional import forced_align, merge_tokens

    folder = ROOT / "whisper"
    config = json.loads((folder / "config.json").read_text())
    model = nn.Module()
    model.encoder = whisper.model.AudioEncoder(
        config["n_mels"],
        config["n_audio_ctx"],
        config["n_audio_state"],
        config["n_audio_head"],
        config["n_audio_layer"],
    )
    layers = []
    width = config["n_audio_state"]
    for hidden in config["head_hidden_sizes"]:
        layers.extend([nn.Linear(width, hidden), nn.GELU(), nn.Dropout(0.1)])
        width = hidden
    model.phoneme_head = nn.Sequential(*layers, nn.Linear(width, config["output_dim"]))
    model.load_state_dict(load_file(folder / "model.safetensors"), strict=True)
    model.eval()
    sequence = [
        (word, phone)
        for word, group in zip(TEXT.rstrip(".").split(), PHONES, strict=True)
        for phone in group.split()
    ]
    # SpeechOcean primarily uses the 0 suffix. Do not infer stress from this alignment.
    sequence = [(word, phone.replace("1", "0")) for word, phone in sequence]
    ids = [config["vocab"].index(phone) for _, phone in sequence]
    targets = torch.tensor([ids], dtype=torch.int32)
    blank = config["blank_id"]

    @torch.inference_mode()
    def analyze(x):
        frames = len(x) // 320  # one encoder frame per 20 ms at 16 kHz
        if len(x) > RATE * 30 or frames < len(ids) + sum(
            a == b for a, b in itertools.pairwise(ids)
        ):
            raise ValueError("CTC input too short to align or longer than 30 seconds")
        mel = whisper.log_mel_spectrogram(whisper.pad_or_trim(torch.from_numpy(x)))
        logits = model.phoneme_head(model.encoder(mel[None]))
        probs = logits[:, :frames].log_softmax(-1).contiguous()
        path, weights = forced_align(probs, targets, blank=blank)
        spans = merge_tokens(path[0], weights[0], blank=blank)
        if [s.token for s in spans] != ids:
            raise ValueError("CTC alignment incomplete")
        evidence = []
        for span, (word, phone) in zip(spans, sequence, strict=True):
            block = probs[0, span.start : span.end]
            alternatives = block.clone()
            alternatives[:, [blank, span.token]] = -torch.inf
            margin = (block[:, span.token] - alternatives.amax(dim=1)).mean().item()
            evidence.append(
                {
                    "word": word,
                    "phone": phone,
                    "start": span.start / 50,
                    "end": span.end / 50,
                    "margin": round(margin, 3),
                }
            )
        return {"alignment": evidence}

    return analyze
