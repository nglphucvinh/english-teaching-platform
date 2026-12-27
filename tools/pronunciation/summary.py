"""Summarize the controls without converting diagnostic values into learner scores."""

import json
from statistics import median

from fixtures import VOICES
from models import ROOT


def summarize(engines):
    for name, run in engines.items():
        values = [r["median_ms"] for r in run["results"].values() if "median_ms" in r]
        print(f"{name}: median {median(values):.1f} ms, peak {run['peak_mib']:.1f} MiB")
    for voice in VOICES:
        print(voice)
        for variant in ("clean", "substitution", "pause", "noise"):
            case = f"{voice}-{variant}"
            rows = {name: run["results"][case] for name, run in engines.items()}
            fields = [variant]
            if "praat" in rows:
                p = rows["praat"]
                gaps = [round(end - start, 3) for start, end in p["internal_gaps_s"]]
                fields.append(f"{p['median_hz']} Hz, gaps {gaps} s")
            if "whisper-ctc" in rows:
                spans = rows["whisper-ctc"]["alignment"]
                target = next(s for s in spans if s["word"] == "jeans" and s["phone"] == "JH")
                low = sum(s["margin"] < 0 for s in spans)
                fields.append(f"JH {target['margin']:+.3f}, {low}/{len(spans)} negative")
            for name, field in (("open-reference", "flags"), ("open-free", "recognized")):
                if name in rows:
                    row = rows[name]
                    value = row[field] if field in row else f"withheld: {row['withheld']}"
                    fields.append(f"{field} {value}")
            print("  " + " | ".join(fields))


if __name__ == "__main__":
    summarize(json.loads((ROOT / "report.json").read_text())["engines"])
