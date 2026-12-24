"""Static website: test the exact public package without any network requests."""
from html.parser import HTMLParser
from pathlib import Path
import tempfile
import unittest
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
                    self.assertIn(path[:-4] + "-dark.png", files)
        self.assertIn(b"Sentinel privacy notice", files["sentinel/privacy/en/index.html"])
        self.assertIn(b"support@mathmart.ch", files["sentinel/support/index.html"])
        for name in ("index.html", "sentinel/index.html"):
            downloads = {link for _, link in pages[name].links if link.startswith(site.DOWNLOAD)}
            self.assertEqual(downloads, {
                f"{site.DOWNLOAD}Sentinel-Setup-{site.VERSION}-x64.exe",
                f"{site.DOWNLOAD}Sentinel-{site.VERSION}-Windows-x64.zip",
                site.DOWNLOAD + "SHA256SUMS.txt",
            })

    def test_public_archive_is_scoped(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            (directory / "site").mkdir()
            (directory / "site/private.txt").write_bytes(b"not for the site")
            expected = site.render()
            root = expected.pop("index.html")
            with ZipFile(site.build(directory)) as package:
                self.assertIsNone(package.testzip())
                self.assertEqual(sorted(package.namelist()), sorted(expected))
                self.assertEqual(len(expected), 15)
                for name, data in expected.items():
                    self.assertTrue(name.startswith("sentinel/") and ".." not in name)
                    self.assertEqual(package.read(name), data)
                    self.assertEqual((directory / "site" / name).read_bytes(), data)
                self.assertLess(sum(map(len, expected.values())) +
                                Path(package.filename).stat().st_size + len(root), 9_000_000)
            self.assertEqual((directory / "site/index.html").read_bytes(), root)

    def test_notice_escapes_markup(self):
        rendered = site.privacy('# Notice\n\n<img src=x> [test](javascript:alert)', False)
        self.assertNotIn("<img", rendered)
        self.assertNotIn('href="javascript:', rendered)
