"""Local pilot tests. No network, voice packs, model weights or credentials required."""

import json
import os
import unittest
from types import SimpleNamespace
from unittest.mock import AsyncMock, Mock, patch

import pilot
from controls import controls
from space import app

TOKEN = "a" * 64


class PilotTests(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.enterContext(patch.dict(os.environ, PILOT_TOKEN=TOKEN))
        self.clips = controls()

    async def call(self, *chunks, token=TOKEN, content_type="audio/wav", path="/v1/pauses"):
        scope = {
            "method": "POST" if chunks else "GET",
            "path": path,
            "headers": [
                (b"x-pilot-token", token.encode()),
                (b"content-type", content_type.encode()),
            ],
        }
        receive = AsyncMock(
            side_effect=[
                {"type": "http.request", "body": data, "more_body": i + 1 < len(chunks)}
                for i, data in enumerate(chunks)
            ]
        )
        send = AsyncMock()
        await app.app(scope, receive, send)
        head, body = [call.args[0] for call in send.await_args_list]
        self.assertIn((b"cache-control", b"no-store"), head["headers"])
        return head["status"], json.loads(body["body"])

    async def test_secret_required(self):
        self.assertEqual(await self.call(path="/health"), (200, {"status": "ready"}))
        for secret in ("", "short", " " * 40):
            os.environ["PILOT_TOKEN"] = secret
            self.assertEqual((await self.call(path="/health"))[0], 503)
            self.assertEqual((await self.call(self.clips["pause"], token=secret))[0], 503)

    async def test_reject_before_analysis(self):
        clip = self.clips["pause"]
        with patch.object(app, "praat") as analyze:
            self.assertEqual((await self.call(clip, token="incorrect"))[0], 401)
            self.assertEqual((await self.call(clip, content_type="text/plain"))[0], 415)
            self.assertEqual((await self.call(bytes(app.LIMIT), b"!"))[0], 413)
            self.assertEqual((await self.call(clip[:-1] + b"!"))[0], 422)
            self.assertEqual((await self.call(b""))[0], 422)
            self.assertEqual(
                await self.call(self.clips["silent"]),
                (200, {"status": "withheld", "reason": "silence"}),
            )
            analyze.assert_not_called()

    async def test_only_internal_gaps(self):
        self.assertEqual(
            await self.call(self.clips["short"]), (200, {"status": "ok", "internal_gaps_s": []})
        )
        clip = self.clips["pause"]
        status, result = await self.call(clip[:128], clip[128:])
        self.assertEqual(status, 200)
        self.assertEqual(result.pop("status"), "ok")
        [(start, end)] = result.pop("internal_gaps_s")
        self.assertAlmostEqual(start, 1, delta=0.05)
        self.assertAlmostEqual(end, 2, delta=0.05)
        self.assertEqual(result, {})

    async def test_no_error_details(self):
        with patch.object(app, "praat", side_effect=ValueError("internal details")):
            self.assertEqual(await self.call(self.clips["pause"]), (503, {"error": "unavailable"}))


class HostingTests(unittest.TestCase):
    def setUp(self):
        self.api = Mock()
        self.repo = "owner/pilot"
        self.info = self.api.space_info.return_value = SimpleNamespace(
            id=self.repo,
            private=True,
            sdk="docker",
            sha="a" * 40,
            siblings=[SimpleNamespace(rfilename="README.md")],
        )
        self.runtime = self.api.get_space_runtime.return_value = SimpleNamespace(
            hardware=None, requested_hardware="cpu-basic", storage=None
        )

    def test_refuse_unsafe_targets(self):
        for target, field, value in (
            (self.info, "private", False),
            (self.info, "id", "other/space"),
            (self.info, "sdk", "gradio"),
            (self.runtime, "hardware", "cpu-upgrade"),
            (self.runtime, "requested_hardware", None),
            (self.runtime, "requested_hardware", "t4-small"),
            (self.runtime, "storage", "large"),
        ):
            with patch.object(target, field, value), self.assertRaises(SystemExit):
                pilot.preflight(self.api, self.repo)
        self.api.create_commit.assert_not_called()

    def test_install_only_on_blank_space(self):
        self.info.siblings.append(SimpleNamespace(rfilename="app.py"))
        with self.assertRaises(SystemExit):
            pilot.upload(self.api, self.info)
        self.api.create_commit.assert_not_called()

    def test_upload_only_service_files_on_checked_revision(self):
        with patch("builtins.print"):
            pilot.upload(self.api, pilot.preflight(self.api, self.repo))
        args = self.api.create_commit.call_args.kwargs
        self.assertEqual(args["parent_commit"], self.info.sha)
        self.assertEqual(
            {op.path_in_repo for op in args["operations"]},
            {
                ".dockerignore",
                "Dockerfile",
                "README.md",
                "app.py",
                "acoustics.py",
                "requirements.txt",
                "fixtures.json",
            },
        )

    def test_stop_before_sending_secrets_to_public_endpoint(self):
        with patch.object(pilot, "request", return_value=(200, b"")) as request:
            with self.assertRaises(SystemExit):
                pilot.smoke(None, TOKEN, "test")
            request.assert_called_once_with(None, "/health", {})
