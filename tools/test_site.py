"""Static website: test the exact public package without any network requests."""
from html.parser import HTMLParser
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch
from urllib.parse import urljoin, urlsplit
from zipfile import ZipFile

import site_build as site


class Links(HTMLParser):
    def __init__(self, content):
        super().__init__()
        self.links = []
        self.ids = set()
        self.headings = 0
        self.options = []
        self.feed(content.decode("utf-8"))

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            if attrs["id"] in self.ids:
                raise ValueError(f"Duplicate id: {attrs['id']}")
            self.ids.add(attrs["id"])
        if tag == "h1":
            self.headings += 1
        if tag == "option":
            self.options.append(attrs["value"])
        if tag == "img" and "alt" not in attrs:
            raise ValueError("Missing alternative text")
        for key in ("href", "src"):
            if key in attrs:
                self.links.append((tag, attrs[key]))


class SiteTests(unittest.TestCase):
    def setUp(self):
        # A preview must not generate a public page. Exercise the normal
        # render checks on the corresponding stable fixture as well.
        if re.fullmatch(r"\d+\.\d+\.\d+-preview\.[1-9]\d*", site.VERSION):
            with self.assertRaisesRegex(ValueError, "A stable release is required"):
                site.render()
            self.enterContext(patch.object(site, "VERSION", site.VERSION.partition("-")[0]))

    def test_pages_and_assets(self):
        files = site.render()
        pages = {name: Links(content) for name, content in files.items() if name.endswith(".html")}
        self.assertEqual(len(pages), 5)
        for name, page in pages.items():
            self.assertEqual(page.headings, 1)
            self.assertEqual(page.options, ["system", "light", "dark"])
            self.assertNotIn(b"@@", files[name])
            for tag, link in page.links:
                url = urlsplit(urljoin("https://mathmart.ch/" + name, link))
                if url.scheme == "mailto":
                    self.assertEqual(url.path, "support@mathmart.ch")
                    continue
                self.assertEqual(url.scheme, "https")
                if url.netloc != "mathmart.ch":
                    self.assertEqual(tag, "a", link)
                    continue
                path = url.path.removeprefix("/")
                if url.path.endswith("/"):
                    path += "index.html"
                self.assertIn(path, files, name)
                if url.fragment:
                    self.assertIn(url.fragment, pages[path].ids)
                if path.endswith(".png"):
                    stem = path[:-4].removesuffix("-dark")
                    self.assertIn(stem + ".png", files)
                    self.assertIn(stem + "-dark.png", files)
        self.assertIn(b"Sentinel privacy notice", files["sentinel/privacy/en/index.html"])
        self.assertIn(b"support@mathmart.ch", files["sentinel/support/index.html"])
        for name, page in pages.items():
            home = name in ("index.html", "sentinel/index.html")
            scripts = [url for tag, url in page.links if tag == "script"]
            self.assertEqual(any("release.js?" in url for url in scripts), home)
            self.assertEqual(b"connect-src " + site.CHANNEL.encode() in files[name], home)
            for url in scripts:
                self.assertRegex(url, r"\.js\?v=[a-f0-9]{12}$")
            self.assertNotIn(b"/releases/download/", files[name])
            if home:
                self.assertGreaterEqual(sum(link == site.LATEST for _, link in page.links), 4)
                self.assertTrue({"version", "setup", "zip", "hashes", "notes", "retry"} <= page.ids)
                self.assertNotIn(site.VERSION.encode(), files[name])
        self.assertIn(site.CHANNEL.encode(), files["sentinel/release.js"])

    def test_store_is_distinct_from_github_and_works_without_release_script(self):
        files = site.render()
        store = "https://apps.microsoft.com/detail/9ndd7xbrxpg6"
        for name in ("index.html", "sentinel/index.html", "sentinel/support/index.html"):
            page = files[name].decode()
            links = [url for tag, url in Links(files[name]).links
                     if tag == "a" and urlsplit(url).netloc == "apps.microsoft.com"]
            home = name != "sentinel/support/index.html"
            self.assertEqual(links, [store] * (2 if home else 1))
            self.assertIn("lecture seule", page)
            if home:
                self.assertIn(f'class="store" href="{store}"', page.split('</section>', 1)[0])
                for link_id in ("setup", "zip", "notes", "hashes"):
                    self.assertIn(f'id="{link_id}" href="{site.LATEST}"', page)

    def test_preview_cannot_generate_an_archive(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(site, "VERSION", "6.3.0-preview.1"):
            with self.assertRaisesRegex(ValueError, "A stable release is required"):
                site.build(Path(tmp))
            self.assertEqual(list(Path(tmp).iterdir()), [])

    def test_public_archive_is_scoped(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            (directory / "site").mkdir()
            (directory / "site/private.txt").write_bytes(b"not for the site")
            expected = site.render()
            root = expected.pop("index.html")
            bootstrap = expected.pop("sentinel-sw.js")
            with ZipFile(site.build(directory)) as package:
                self.assertIsNone(package.testzip())
                self.assertEqual(sorted(package.namelist()), sorted(expected))
                self.assertEqual(len(expected), 18)
                for name, data in expected.items():
                    self.assertTrue(name.startswith("sentinel/") and ".." not in name)
                    self.assertEqual(package.read(name), data)
                    self.assertEqual((directory / "site" / name).read_bytes(), data)
                self.assertLess(sum(map(len, expected.values())) +
                                Path(package.filename).stat().st_size + len(root), 9_000_000)
            self.assertEqual((directory / "site/index.html").read_bytes(), root)
            self.assertEqual((directory / "site/sentinel-sw.js").read_bytes(), bootstrap)

    def test_notice_escapes_markup(self):
        rendered = site.privacy('# Notice\n\n<img src=x> [test](javascript:alert)', False)
        self.assertNotIn("<img", rendered)
        self.assertNotIn('href="javascript:', rendered)
