"""Run the fixed synthetic corpus offline. One fresh process per analyzer."""

import argparse
import hashlib
import json
import os
import platform
import resource
import statistics
import subprocess
import sys
import time
from importlib.metadata import version

from models import ROOT, verify

ENGINES = {
    "praat": [],
    "whisper-ctc": ["whisper"],
    "open-reference": ["phones"],
    "open-free": ["phones", "asr"],
}


def worker(name, repeats):
    os.environ.update(
        HF_HUB_OFFLINE="1",
        HF_HUB_DISABLE_TELEMETRY="1",
        TORCH_FORCE_WEIGHTS_ONLY_LOAD="1",
        HF_HOME=str(ROOT / "hf"),
        NUMBA_CACHE_DIR=str(ROOT / "numba"),
        OMP_NUM_THREADS="2",
        OPENBLAS_NUM_THREADS="2",
        VECLIB_MAXIMUM_THREADS="2",
        OPENPRONOUNCE_TTS="disabled",
        OPENPRONOUNCE_MODELS_DIR="",
        OPENPRONOUNCE_DEVICE="cpu",
        OPENPRONOUNCE_G2P="lexicon",
        OPENPRONOUNCE_PHONEME_MODEL=str(ROOT / "phones"),
    )
    verify(ENGINES[name])
    import numpy as np
    import soundfile as sf

    import analyzers
    from fixtures import CASES, RATE

    if name != "praat":
        import torch

        torch.manual_seed(23)
        torch.set_num_threads(2)
    if name == "praat":
        from space.acoustics import praat

        analyze = praat
    elif name == "whisper-ctc":
        analyze = analyzers.whisper_ctc()
    else:
        analyze = analyzers.openpronounce(free=name == "open-free")

    results = {}
    for case in CASES:
        audio, rate = sf.read(ROOT / "fixtures" / f"{case}.wav", dtype="float32")
        if rate != RATE or audio.ndim != 1 or audio.size == 0 or not np.isfinite(audio).all():
            raise ValueError(f"Invalid fixture: {case}")
        silent = not audio.any()
        if silent != case.endswith("-silence"):
            raise ValueError(f"Unexpected silence control in {case}")
        if silent:
            results[case] = {"withheld": ["digital silence, skipped before inference"]}
            continue
        if case == CASES[0]:
            analyze(audio)  # warm up lazy model loading and JIT before measuring
        times = []
        for _ in range(repeats):
            start = time.perf_counter()
            output = analyze(audio)
            times.append(round((time.perf_counter() - start) * 1000, 2))
        results[case] = {
            "duration_s": round(len(audio) / RATE, 4),
            "ms": times,
            "median_ms": statistics.median(times),
            **output,
        }

    rss = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    peak = rss / (1024**2 if sys.platform == "darwin" else 1024)
    return {"peak_mib": round(peak, 1), "results": results}


def run(names, repeats):
    from fixtures import CASES

    report = {
        "platform": platform.platform(),
        "python": platform.python_version(),
        "versions": {
            p: version(p)
            for p in (
                "openpronounce",
                "openai-whisper",
                "torch",
                "torchaudio",
                "numpy",
                "praat-parselmouth",
                "transformers",
            )
        },
        "fixtures": {},
        "engines": {},
    }
    for case in CASES:
        path = ROOT / "fixtures" / f"{case}.wav"
        report["fixtures"][case] = hashlib.sha256(path.read_bytes()).hexdigest()
    for name in names:
        print(f"Running {name}", flush=True)
        cmd = [sys.executable, __file__, "--worker", name, "--repeats", str(repeats)]
        start = time.perf_counter()
        record = json.loads(subprocess.check_output(cmd, text=True))
        record["wall_s"] = round(time.perf_counter() - start, 2)
        report["engines"][name] = record
        print(f"  {record['peak_mib']} MiB peak, {record['wall_s']} s total")
    path = ROOT / ("report.json" if len(names) > 1 else f"{names[0]}.json")
    path.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    print(path)
    from summary import summarize

    summarize(report["engines"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--worker", choices=ENGINES, help=argparse.SUPPRESS)
    parser.add_argument("--only", choices=ENGINES)
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("Use at least one repeat")
    if args.worker:
        print(json.dumps(worker(args.worker, args.repeats), allow_nan=False))
    else:
        run([args.only] if args.only else list(ENGINES), args.repeats)
