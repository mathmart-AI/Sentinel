"""Offline distribution checks. No live network, downloads or executable code."""
import io
import unittest
from unittest.mock import patch
from urllib.request import Request
import zipfile

import release_channel as channel


TAG = "v5.7.0"
SETUP, ZIP = channel.filenames(TAG)
SUMS = "SHA256SUMS.txt"


def fixture(inside=None, extra=False):
    data = {SETUP: b"fixture" * 15000}
    line = f"{channel.sha(data[SETUP])}  {SETUP}\n".encode()
    raw = io.BytesIO()
    with zipfile.ZipFile(raw, "w") as archive:
        archive.writestr(SETUP, data[SETUP] if inside is None else inside)
        archive.writestr("Licences.txt", "licences")
        archive.writestr("Lisez-moi.txt", "instructions")
        archive.writestr(SUMS, line)
        if extra:
            archive.writestr("surprise", "extra")
    data[ZIP] = raw.getvalue()
    data[SUMS] = line + f"{channel.sha(data[ZIP])}  {ZIP}\n".encode()
    return data


def metadata(data):
    assets = [
        {"id": i, "name": name, "size": len(raw), "state": "uploaded",
         "digest": "sha256:" + channel.sha(raw),
         "url": f"https://api.github.com/repos/{channel.REPO}/releases/assets/{i}",
         "browser_download_url": f"https://github.com/{channel.REPO}/releases/download/{TAG}/{name}"}
        for i, (name, raw) in enumerate(data.items(), 1)
    ]
    return {"tag_name": TAG, "draft": False, "prerelease": False, "assets": assets}


class ChannelTests(unittest.TestCase):
    def test_roundtrip(self):
        data = fixture()
        files = channel.validate_assets(metadata(data), TAG)
        with patch.object(channel, "fetch", side_effect=data.values()) as fetch:
            self.assertEqual(channel.download(TAG, files), data)
            self.assertEqual(fetch.call_count, 3)

    def test_rejects_unexpected_or_invalid_versions(self):
        for tag in ("v5.07.0", "v5.7", "v5.7.0-rc", "5.7.0", "v5.7.4294967296", None):
            with self.subTest(tag=tag), self.assertRaises(channel.ReleaseError):
                channel.version(tag)
        doc = metadata(fixture())
        with self.assertRaises(channel.ReleaseError):
            channel.validate_assets(doc, "v5.8.0")
        for field in ("draft", "prerelease"):
            with self.assertRaises(channel.ReleaseError):
                channel.validate_assets({**doc, field: True}, "")

    def test_missing_duplicate_or_invalid(self):
        doc = metadata(fixture())
        assets = doc["assets"]
        for bad in [assets[1:], assets[:-1], assets + assets[:1]]:
            with self.assertRaises(channel.ReleaseError):
                channel.validate_assets({**doc, "assets": bad}, TAG)
        for key, value in (("id", True), ("state", "new"), ("size", 10**9),
                           ("url", "https://example.org"), ("browser_download_url", ""),
                           ("digest", None)):
            broken = [{**assets[0], key: value}, *assets[1:]]
            with self.subTest(key=key), self.assertRaises(channel.ReleaseError):
                channel.validate_assets({**doc, "assets": broken}, TAG)

    def test_modified_bytes_or_archive(self):
        data = fixture()
        files = channel.validate_assets(metadata(data), TAG)
        with patch.object(channel, "fetch", return_value=b"x" * len(data[SETUP])):
            with self.assertRaises(channel.ReleaseError):
                channel.download(TAG, files)
        for bad in (fixture(inside=b"different"), fixture(extra=True), {**data, SUMS: b""}):
            with self.assertRaises(channel.ReleaseError):
                channel.verify_files(TAG, bad)

    def test_public_download_only(self):
        redirect = channel.AssetRedirect().redirect_request
        asset = Request(f"{channel.API}/releases/assets/123")
        dest = channel.CDN + "asset"
        self.assertEqual(redirect(asset, None, 302, "", {}, dest).full_url, dest)
        for req, url in ((asset, "https://example.org/"), (Request(dest), dest),
                         (Request(channel.API + "/releases/latest"), dest),
                         (asset, dest.replace(str(channel.REPO_ID), "456"))):
            with self.assertRaises(channel.ReleaseError):
                redirect(req, None, 302, "", {}, url)

    def test_both_attestations_must_match_source(self):
        commit = "ab" * 20
        with patch.object(channel, "fetch", return_value=commit.encode()) as fetch, \
                patch.object(channel.subprocess, "run") as verify:
            channel.verify_provenance(TAG, fixture())
            fetch.assert_called_once_with(f"/commits/{TAG}", 41, accept="application/vnd.github.sha")
            self.assertEqual(verify.call_count, 2)
            for call, name in zip(verify.call_args_list, (SETUP, ZIP), strict=True):
                args = call.args[0]
                self.assertTrue(args[3].endswith(name))
                self.assertEqual(args[args.index("--source-digest") + 1], commit)
                self.assertIn("refs/heads/main", args)
                self.assertIn("--deny-self-hosted-runners", args)
                self.assertTrue(call.kwargs["check"])


    def test_incomplete_or_unexpected_tag_cannot_authorize_either_asset(self):
        for raw in [b"0" * 39, b"a" * 41, b"g" * 40, b"c" * 40 + b" ", b'{"sha":"abc"}']:
            with self.subTest(raw=raw), patch.object(channel, "fetch", return_value=raw), \
                    patch.object(channel.subprocess, "run") as verify:
                with self.assertRaises(channel.ReleaseError):
                    channel.verify_provenance(TAG, fixture())
                verify.assert_not_called()

    def test_incomplete_transfer_restarts_the_whole_check_with_a_hard_limit(self):
        with patch("sys.argv", ["check", "--attempts=2", "--expected-tag=" + TAG]), \
                patch.object(channel.time, "sleep") as pause, \
                patch.object(channel, "verify_latest") as verify:
            verify.side_effect = [channel.IncompleteRead(b"short"), None]
            channel.main()
            self.assertEqual(verify.call_count, 2)
            pause.assert_called_once_with(15)
            verify.reset_mock()
            verify.side_effect = channel.IncompleteRead(b"short")
            with self.assertRaises(channel.IncompleteRead):
                channel.main()
            self.assertEqual(verify.call_count, 2)


if __name__ == "__main__":
    unittest.main()
