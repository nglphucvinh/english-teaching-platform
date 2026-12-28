"""Check the publishing boundary without a Hub login or network access."""

import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

from publish_static import STARTER, publish, release, sources


class StaticUploadTests(unittest.TestCase):
    def setUp(self):
        self.api = Mock()
        self.repo = "owner/demo"
        self.info = self.api.space_info.return_value = SimpleNamespace(
            id=self.repo,
            private=False,
            sdk="static",
            sha="b" * 40,
            siblings=[SimpleNamespace(rfilename="README.md")],
        )

    def test_public_sources_only(self):
        files = list(sources())
        publish(self.api, self.repo, files)
        self.assertEqual(self.api.create_commit.call_args.kwargs["parent_commit"], self.info.sha)
        self.assertEqual(
            {op.path_in_repo for op in files},
            {
                "README.md",
                "package.json",
                "package-lock.json",
                "build.mjs",
                "src/index.html",
                "src/style.css",
                "src/controls.js",
                "src/analysis.js",
                "src/ui.js",
                "src/worker.js",
            },
        )

    def test_reject_stale_prebuilt_page_and_unverified_runtime(self):
        page = SimpleNamespace(path_in_repo="src/index.html", path_or_fileobj=b"current")
        for content, error in [(b"stale", "Stale build"), (b"current", "Unexpected runtime")]:
            with (
                patch("publish_static.sources", return_value=[page]),
                patch("pathlib.Path.read_bytes", return_value=content),
                self.assertRaisesRegex(SystemExit, error),
            ):
                list(release())

    def test_only_replace_exact_starter_page(self):
        self.info.siblings.extend(
            SimpleNamespace(rfilename=name, blob_id=blob) for name, blob in STARTER.items()
        )
        self.info.siblings[-1].blob_id = "changed"
        with self.assertRaises(SystemExit):
            publish(self.api, self.repo, list(sources()))
        self.api.create_commit.assert_not_called()
        self.info.siblings[-1].blob_id = STARTER["style.css"]
        publish(self.api, self.repo, list(sources()))
        changes = self.api.create_commit.call_args.kwargs["operations"]
        self.assertEqual({op.path_in_repo for op in changes[-2:]}, set(STARTER))

    def test_updates_require_the_reviewed_revision_and_only_known_files(self):
        self.info.siblings.append(SimpleNamespace(rfilename="src/index.html"))
        files = list(sources())
        with self.assertRaises(SystemExit):
            publish(self.api, self.repo, files, "a" * 40)
        self.info.siblings.append(SimpleNamespace(rfilename="unexpected.js"))
        with self.assertRaises(SystemExit):
            publish(self.api, self.repo, files, self.info.sha)
        self.api.create_commit.assert_not_called()
        self.info.siblings.pop()
        publish(self.api, self.repo, files, self.info.sha)
        self.assertEqual(self.api.create_commit.call_args.kwargs["parent_commit"], self.info.sha)

    def test_reject_unexpected_target_or_existing_app(self):
        for field, value in [
            ("id", "other/demo"),
            ("sdk", "docker"),
            ("private", True),
            ("sha", None),
            ("siblings", None),
            ("siblings", [SimpleNamespace(rfilename="index.html")]),
        ]:
            with self.subTest(field=field):
                original = getattr(self.info, field)
                setattr(self.info, field, value)
                with self.assertRaises(SystemExit):
                    publish(self.api, self.repo, [])
                self.api.create_commit.assert_not_called()
                setattr(self.info, field, original)
