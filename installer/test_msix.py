"""Portable Store manifest and container checks. No system changes."""
import re
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

import msix


class StoreTests(unittest.TestCase):
    def setUp(self):
        # Test both the refusal of the current preview and the complete
        # stable manifest on a fixture. No change to production packaging.
        if re.fullmatch(r"\d+\.\d+\.\d+-preview\.[1-9]\d*", msix.VERSION):
            with self.assertRaisesRegex(ValueError, "Version stable"):
                msix.manifest()
            self.enterContext(patch.object(msix, "VERSION", msix.VERSION.partition("-")[0]))

    def test_preview_cannot_generate_a_store_manifest(self):
        with patch.object(msix, "VERSION", "6.3.0-preview.1"):
            with self.assertRaisesRegex(ValueError, "Version stable"):
                msix.manifest()

    def test_only_stable_versions_with_revision_reserved_to_store(self):
        self.assertEqual(msix.version("6.0.1"), "6.0.1.0")
        for value in ("0.1.1", "1.02.3", "6.0", "6.0.0-beta", "6.0.1.1", "1.2.65536", "1.-1.0"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                msix.version(value)

    def test_partner_center_identity_and_least_privilege(self):
        xml = ET.fromstring(msix.manifest())
        ns = {"m": msix.NAMESPACE, "u": "http://schemas.microsoft.com/appx/manifest/uap/windows10"}
        self.assertEqual(xml.find("m:Identity", ns).attrib, {
            "Name": "mathmart.Sentinel-Maintenance",
            "Publisher": "CN=FD5F463B-8EFC-4ECE-AD56-8BA6401C9D93",
            "Version": msix.version(msix.VERSION),
            "ProcessorArchitecture": "x64",
        })
        self.assertEqual(xml.findtext("m:Properties/m:PublisherDisplayName", namespaces=ns), "mathmart")
        self.assertEqual(xml.findtext("m:Properties/m:DisplayName", namespaces=ns), "Sentinel-Maintenance")
        family = xml.find("m:Dependencies/m:TargetDeviceFamily", ns)
        self.assertEqual(family.get("Name"), "Windows.Desktop")
        self.assertEqual(family.get("MinVersion"), "10.0.19041.0")
        self.assertEqual([e.get("Name") for e in xml.find("m:Capabilities", ns)], ["runFullTrust"])
        self.assertEqual([e.get("Language") for e in xml.find("m:Resources", ns)], ["fr-FR"])
        self.assertEqual(len(xml.find("m:Applications", ns)), 1)
        app = xml.find("m:Applications/m:Application", ns)
        self.assertEqual(app.attrib, {
            "Id": "Sentinel", "Executable": "Sentinel.exe",
            f"{{{msix.UAP10}}}RuntimeBehavior": "packagedClassicApp",
            f"{{{msix.UAP10}}}TrustLevel": "mediumIL",
        })
        self.assertFalse(xml.findall(".//{*}Extension"))
        logos = app.find("u:VisualElements", ns)
        self.assertEqual(logos.get("DisplayName"), "Sentinel-Maintenance")
        self.assertEqual(len(list(msix.logos())), 9)
        for label in msix.ASSETS:
            ref = (xml.findtext("m:Properties/m:Logo", namespaces=ns)
                   if label == "StoreLogo" else logos.get(label))
            self.assertEqual(ref, f"Assets\\{label}.png")

    def test_disable_only_resource_pack_splitting(self):
        with tempfile.TemporaryDirectory() as root:
            config = Path(root) / "config.xml"
            config.write_text('<resources><index root="."/><packaging>'
                              '<autoResourcePackage qualifier="Scale"/></packaging></resources>',
                              encoding="utf-8")
            msix.single_index(config)
            self.assertEqual([e.tag for e in ET.parse(config).getroot()], ["index"])

    def test_refuse_unexpected_or_substituted_payload(self):
        with tempfile.TemporaryDirectory() as root:
            tmp = Path(root)
            payload = {"AppxManifest.xml": msix.manifest(), "Sentinel.exe": b"test",
                       "Licences.txt": b"notice", "resources.pri": b"index"}
            payload.update({path: b"pic" for path, _ in msix.logos()})
            (tmp / "Assets").mkdir()
            for name, data in payload.items():
                (tmp / name).write_bytes(data)
            package = tmp / "test.msix"
            with zipfile.ZipFile(package, "w") as archive:
                for name, data in payload.items():
                    archive.writestr(name, data)
                archive.writestr("AppxBlockMap.xml", b"test")
                archive.writestr("[Content_Types].xml", b"test")
            msix.validate_package(package, tmp)
            (tmp / "Sentinel.exe").write_bytes(b"other")
            with self.assertRaises(ValueError):
                msix.validate_package(package, tmp)
            (tmp / "Sentinel.exe").write_bytes(b"test")
            with zipfile.ZipFile(package, "a") as archive:
                archive.writestr("unexpected.exe", b"test")
            with self.assertRaises(ValueError):
                msix.validate_package(package, tmp)


if __name__ == "__main__":
    unittest.main()
