"""Shared timing measurements for 16 kHz mono synthetic controls."""

from statistics import median

import parselmouth
from parselmouth.praat import call

RATE = 16_000


def praat(x):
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
