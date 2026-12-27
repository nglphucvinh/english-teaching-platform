"""Explicit model download step. Inference only calls verify()."""

import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path

MANIFEST = json.loads(Path(__file__).with_name("models.json").read_text())
ROOT = Path(os.environ.get("PRON_BENCH_DIR", Path(__file__).parent / ".local")).resolve()


def matches(path, expected):
    if not path.is_file():
        return False
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest() == expected


def verify(groups, *, download=False):
    for group in groups:
        model = MANIFEST[group]
        for name, digest in model["files"].items():
            path = ROOT / group / name
            if matches(path, digest):
                continue
            if not download:
                raise ValueError(f"Missing or changed {path}. Run python models.py first.")
            path.parent.mkdir(parents=True, exist_ok=True)
            print(f"Getting {group}/{name}", flush=True)
            with tempfile.TemporaryDirectory(dir=path.parent) as staging:
                tmp = Path(staging) / name
                subprocess.run(
                    [
                        "curl",
                        "-q",
                        "--proto",
                        "=https",
                        "-fsSL",
                        "--retry",
                        "2",
                        "--retry-all-errors",
                        "--max-time",
                        "600",
                        f"{model['url']}/{name}",
                        "-o",
                        tmp,
                    ],
                    check=True,
                )
                if not matches(tmp, digest):
                    raise ValueError(f"Checksum mismatch for {name}")
                os.replace(tmp, path)


if __name__ == "__main__":
    verify(MANIFEST, download=True)
    print("Model files verified.")
