"""Offline gates for the signed showcase. No GitHub writes or signing secrets."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import site_channel as channel


class ChannelTests(unittest.TestCase):
    def setUp(self):
        self.enterContext(patch.object(channel.site, "VERSION", "6.3.0"))
        self.source = "a" * 40
        self.release = {"tag_name": "v6.3.0", "prerelease": False, "draft": False}
        self.run = {"conclusion": "success"}
        self.compare = {"status": "ahead", "files": [{"filename": "site/home.html"}]}
        self.routes = {
            "git/ref/heads/main": {"object": {"sha": self.source}},
            "releases/latest": self.release,
            f"actions/workflows/ci.yml/runs?event=push&branch=main&head_sha={self.source}&per_page=1":
                {"workflow_runs": [self.run]},
            f"compare/v6.3.0...{self.source}": self.compare,
        }
        self.enterContext(patch.object(channel, "api", side_effect=self.routes.__getitem__))

    def test_require_exact_stable_main_green_ci_and_application(self):
        self.assertTrue(channel.ready(self.source))
        self.assertFalse(channel.ready("b" * 40))
        for target, key, value in [(self.release, "tag_name", "v6.2.0"), (self.release, "draft", True),
                                   (self.release, "prerelease", True), (self.run, "conclusion", "failure"),
                                   (self.compare, "status", "diverged"),
                                   (self.compare, "files", [{"filename": "src/main.rs"}]),
                                   (self.compare, "files", [{"filename": "x", "previous_filename": "build.rs"}]),
                                   (self.compare, "files", [{"filename": "x"}] * 300)]:
            with self.subTest(key=key), patch.dict(target, {key: value}):
                self.assertFalse(channel.ready(self.source))
        with patch.object(channel.site, "VERSION", "6.4.0-preview.1"):
            self.assertFalse(channel.ready(self.source))
        with self.assertRaises(ValueError):
            channel.current(self.source, "v6.2.0")
        with self.assertRaises(ValueError):
            channel.current("b" * 40, "v6.3.0")

    def test_exact_images_and_public_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            for name, prefix in channel.SCREENS.items():
                for suffix in ("", "-dark"):
                    theme = "-light" if not suffix and name == "moniteur" else suffix
                    path = directory / f"{prefix}-1150{theme}-tiny-skia.png"
                    path.write_bytes((channel.site.SITE / f"media/{name}{suffix}.png").read_bytes())
            (directory / "secret").write_bytes(b"not for the site")
            files = channel.content(channel.screenshots(directory))
            self.assertEqual(len(files), 16)
            self.assertTrue(all(k.endswith((".html", ".css", ".png")) for k in files))
            self.assertEqual(channel.metadata(files, self.source, "b" * 40, 100)["tag"], "v6.3.0")
            for name, data in files.items():
                if name.endswith(".html"):
                    self.assertRegex(data, rb'data-page="[0-9a-f]{16}"')
                    self.assertIn(b'worker-src', data)
            path.write_bytes(b"corrupted")
            with self.assertRaises(ValueError):
                channel.screenshots(directory)

    def test_bootstrap_archive_is_an_explicit_opt_in(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "private.txt").write_text("private")
            files = channel.site.render()
            with ZipFile(channel.site.build(path, bootstrap=True)) as archive:
                self.assertEqual(set(archive.namelist()), set(files))
                self.assertEqual(len(files), 20)
                self.assertIn("sentinel-sw.js", files)
                for name, body in files.items():
                    self.assertEqual(archive.read(name), body)
                self.assertLess(sum(map(len, files.values())) + Path(archive.filename).stat().st_size,
                                9_000_000)
