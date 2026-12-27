"""Deploy to a dedicated private Docker Space or verify the pilot with generated tones."""

import argparse
import http.client
import json
import os
import re
import time
from pathlib import Path

from controls import controls

SPACE = Path(__file__).with_name("space")
FILES = (
    ".dockerignore",
    "Dockerfile",
    "README.md",
    "acoustics.py",
    "app.py",
    "fixtures.json",
    "requirements.txt",
)


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def preflight(api, repo):
    info = api.space_info(repo)
    check(
        info.id == repo and info.private is True and info.sdk == "docker",
        "Expected the exact ID of a private Docker Space.",
    )
    runtime = api.get_space_runtime(repo)
    hardware = {runtime.hardware, runtime.requested_hardware} - {None}
    check(
        hardware == {"cpu-basic"} and runtime.storage is None,
        "Confirm CPU Basic and no persistent storage before proceeding.",
    )
    return info


def upload(api, info):
    from huggingface_hub import CommitOperationAdd

    check(info.sha and info.siblings is not None, "Missing repository metadata.")
    names = {file.rfilename for file in info.siblings}
    check(
        names <= {".gitattributes", "README.md"},
        "Use a fresh blank Space. This installer will not replace an existing app.",
    )
    operations = []
    for name in FILES:
        path = SPACE / name
        check(path.is_file() and not path.is_symlink(), f"Missing or unsafe file: {name}")
        operations.append(CommitOperationAdd(path_in_repo=name, path_or_fileobj=path))
    commit = api.create_commit(
        repo_id=info.id,
        repo_type="space",
        parent_commit=info.sha,
        operations=operations,
        commit_message="Install synthetic pause pilot",
    )
    print("Uploaded", commit.oid)


def request(connection, path, headers, body=None):
    start = time.monotonic()
    try:
        connection.request("GET" if body is None else "POST", path, body, headers)
        reply = connection.getresponse()
        data = reply.read(4096)
        print(path, reply.status, round(1000 * (time.monotonic() - start)), "ms")
        return reply.status, data
    finally:
        connection.close()


def smoke(connection, token, hf_token=None):
    headers = {}
    if hf_token:
        status, _ = request(connection, "/health", {})
        check(status in (401, 403, 404), "Expected anonymous access to be denied by the Space.")
        headers["Authorization"] = f"Bearer {hf_token}"
    status, body = request(connection, "/health", headers)
    check(status == 200 and json.loads(body) == {"status": "ready"}, "Pilot unavailable.")
    headers["Content-Type"] = "audio/wav"
    path = "/v1/pauses"
    samples = controls()
    status, body = request(connection, path, headers, samples["short"])
    check(
        status == 401 and json.loads(body) == {"error": "unauthorized"},
        "Expected application authentication.",
    )
    headers["X-Pilot-Token"] = token
    for sample, expected in (
        (b"invalid", 422),
        (bytes(320045), 413),
        (samples["silent"], 200),
        (samples["short"], 200),
        (samples["pause"], 200),
        (samples["pause"], 200),
    ):
        status, body = request(connection, path, headers, sample)
        check(status == expected, f"Expected HTTP {expected}.")
        if status != 200:
            continue
        result = json.loads(body)
        if sample == samples["silent"]:
            check(result == {"status": "withheld", "reason": "silence"}, "Expected abstention.")
        elif sample == samples["short"]:
            check(result == {"status": "ok", "internal_gaps_s": []}, "Unexpected short gap.")
        else:
            check(
                set(result) == {"status", "internal_gaps_s"} and result["status"] == "ok",
                "Unexpected response.",
            )
            [(start, end)] = result["internal_gaps_s"]
            check(abs(start - 1) < 0.05 and abs(end - 2) < 0.05, "Incorrect gap boundaries.")
            print("Gap (s)", start, end)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("smoke", "install"))
    parser.add_argument("--space", metavar="OWNER/NAME")
    args = parser.parse_args()
    token = os.environ.get("PILOT_TOKEN", "")
    if args.action == "smoke":
        check(token, "Set PILOT_TOKEN first.")
    if not args.space:
        check(args.action == "smoke", "Install requires --space OWNER/NAME.")
        return smoke(http.client.HTTPConnection("127.0.0.1", 7860, timeout=15), token)

    from huggingface_hub import HfApi, get_token

    hf_token = get_token()
    check(hf_token, "Sign in locally with hf auth login.")
    api = HfApi(endpoint="https://huggingface.co", token=hf_token)
    info = preflight(api, args.space)
    if args.action == "install":
        return upload(api, info)
    match = re.fullmatch(r"https://([a-z0-9-]+\.hf\.space)/?", info.host or "")
    check(match, "Expected an HTTPS Space host from the Hub.")
    smoke(http.client.HTTPSConnection(match[1], timeout=90), token, hf_token)


if __name__ == "__main__":
    main()
