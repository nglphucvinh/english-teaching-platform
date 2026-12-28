"""Synthetic-only ASGI endpoint for the private pause timing pilot."""

import asyncio
import hashlib
import hmac
import json
import os
from pathlib import Path

import numpy as np

from .acoustics import praat

ALLOWED = frozenset(json.loads(Path(__file__).with_name("fixtures.json").read_text()).values())
LIMIT = 320_044  # ten seconds of mono 16 kHz PCM16 plus a standard WAV header


def observations(data):
    # Only known, canonical WAV files can reach the decoder. No arbitrary file parser.
    if hashlib.sha256(data).hexdigest() not in ALLOWED:
        return 422, {"error": "unknown_fixture"}
    samples = np.frombuffer(data, dtype="<i2", offset=44) / 32768.0
    if not samples.any():
        return 200, {"status": "withheld", "reason": "silence"}
    result = praat(samples)
    return 200, {"status": "ok", "internal_gaps_s": result["internal_gaps_s"]}


async def handle(scope, receive):
    path, method = scope["path"], scope["method"]
    secret = os.environ.get("PILOT_TOKEN", "")
    if len(secret) < 32 or not secret.isascii() or not secret.isalnum():
        return 503, {"error": "unavailable"}
    if path in ("/", "/health") and method == "GET":
        return 200, {"status": "ready"}
    if path != "/v1/pauses" or method != "POST":
        return 404, {"error": "not_found"}
    headers = dict(scope["headers"])
    if not hmac.compare_digest(headers.get(b"x-pilot-token", b""), secret.encode()):
        return 401, {"error": "unauthorized"}
    if headers.get(b"content-type") != b"audio/wav":
        return 415, {"error": "expected_wav"}
    body = bytearray()
    async with asyncio.timeout(10):
        while True:
            event = await receive()
            if event["type"] == "http.disconnect":
                return None
            chunk = event["body"]
            if len(body) + len(chunk) > LIMIT:
                return 413, {"error": "too_large"}
            body.extend(chunk)
            if not event["more_body"]:
                break
    # Keep short, bounded Praat calls serial in the single worker.
    return observations(body)


async def app(scope, receive, send):
    try:
        result = await handle(scope, receive)
    except TimeoutError:
        result = 408, {"error": "timeout"}
    except (RuntimeError, ValueError):
        result = 503, {"error": "unavailable"}
    if result is None:
        return
    status, payload = result
    await send(
        {
            "type": "http.response.start",
            "status": status,
            "headers": [(b"content-type", b"application/json"), (b"cache-control", b"no-store")],
        }
    )
    await send({"type": "http.response.body", "body": json.dumps(payload).encode()})
