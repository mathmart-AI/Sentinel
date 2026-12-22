import json
import unittest
from unittest.mock import patch

import build
import providers


class Providers(unittest.TestCase):
    def test_config(self):
        apps = json.loads((build.HERE / "apps.json").read_text())
        self.assertEqual(len(apps), len({(a["id"], a["arch"], a["scope"], a["language"]) for a in apps}))
        self.assertTrue(all(a["rule"]["site"] in ("github", "rarlab", "nvidia") and a["signer"] and a["product"] for a in apps))
        self.assertEqual(build.numeric("2.0.10"), build.numeric("2.0.10.0"))
        self.assertGreater(build.numeric("2.0.10"), build.numeric("2.0.9"))
        for bad in ["beta", "1.0rc", "", "2.3.4.5.6.7", "../7"]:
            with self.assertRaises(ValueError):
                build.numeric(bad)

    def test_stable_windows_installer_without_wrong_variant(self):
        rule = {"format": "ivcam", "repository": 256907860, "asset": "iVCam_x64_v{version}.exe"}
        def asset(name):
            return {"name": name, "id": 101, "state": "uploaded", "digest": "sha256:" + "a"*64}
        release = {"draft": False, "prerelease": False, "name": "Release v7.4.2", "tag_name": "v7.4",
                   "assets": [asset("iVCam_x86_v7.4.2.exe"), asset("iVCam_x64_v7.4.1.exe"),
                              asset("iVCam_x64_v7.4.2b.exe"), asset("iVCam_x64_v7.4.2.exe")]}
        v, loc, selected = build.github_version(rule, release)
        self.assertEqual(v, "7.4.2")
        self.assertEqual(loc["repository"], 256907860)
        self.assertEqual(selected, release["assets"][-1])
        for changes in ({"assets": release["assets"][:-1]}, {"assets": [selected, selected]},
                        {"draft": True}, {"prerelease": True}, {"name": "Release v7.4.2-beta"}):
            with self.assertRaises(ValueError):
                build.github_version(rule, dict(release, **changes))

    def test_hash_required(self):
        with self.assertRaises(ValueError):
            build.get("http://example.org")
        with patch.object(build, "github", return_value={
            "draft": False, "prerelease": False, "name": "Release v7.4.2", "tag_name": "v7.4",
            "assets": [{"name": "iVCam_x64_v7.4.2.exe", "state": "uploaded", "digest": "sha256:" + "0"*64,
                        "id": 101, "size": 32768, "browser_download_url": "https://github.com/x/y/iVCam_x64_v7.4.2.exe"}]
        }), patch.object(build, "get", return_value=b"MZ"*16384), patch.object(build, "check_signer") as verify:
            with self.assertRaisesRegex(ValueError, "digest mismatch"):
                build.application(json.loads((build.HERE/"apps.json").read_text())[0])
            verify.assert_not_called()

    def test_locales_independent(self):
        html = 'href="/rar/winrar-x64-730.exe" href="/rar/winrar-x64-723fr.exe"'
        self.assertEqual(build.winrar({"suffix": "fr"}, html)[0], "7.23.0")
        self.assertEqual(build.winrar({"suffix": ""}, html)[0], "7.30.0")
        with self.assertRaises(ValueError):
            build.winrar({"suffix": "it"}, html)

    def test_microsoft_does_not_match_an_unrelated_driver_or_wrong_platform(self):
        hw, _, model, _, uid = providers.MS["mei"]
        html = ('<span id="ScopedViewHandler_UpdateID">'+uid+'</span>'
                '<span id="ScopedViewHandler_driverModel">'+model+'</span>'
                '<span id="ScopedViewHandler_manufacturer">Intel</span>'
                '<span id="ScopedViewHandler_versionDate">1/13/2026</span>'
                '<span id="ScopedViewHandler_version">2603.9.4.0</span>'
                '<span id="ScopedViewHandler_labelArchitecture_Separator">Architecture:</span>AMD64</div>'
                '<span id="ScopedViewHandler_labelSupportedProducts_Separator">Supported products:</span>Windows 10,'+hw)
        self.assertEqual(providers.compatible(uid, "mei", html), ("2603.9.4.0", "13/01/2026"))
        for old, new in (("Windows 10","Windows 11"),("AMD64","ARM64"),(model,"Intel HECI"),(hw,"USB")):
            with self.assertRaises(ValueError):
                providers.compatible(uid, "mei", html.replace(old,new))

    def test_driver_model_extraction_and_version(self):
        inf = ("DriverVer = 10/25/2026,24.90.0.3 ; comment\r\nCatalogFile = netwtw08.cat\r\n"
               "%model%=inst, PCI\\VEN_8086&DEV_2526&SUBSYS_00108086 ; ok\r\n"
               "; PCI\\VEN_8086&DEV_2526&SUBSYS_00208086\r\n")
        self.assertEqual(build.parse_inf(inf.encode("utf-16")), ("25/10/2026","24.90.0.3",
                         [r"PCI\VEN_8086&DEV_2526&SUBSYS_00108086"]))
        with self.assertRaises(ValueError):
            build.parse_inf(inf.replace("CatalogFile","Other").encode())
        self.assertTrue(all(providers.reviewed(k) for k in (*providers.MS, *providers.NV)))

    def test_whql_only(self):
        path = "/Windows/582.78/582.78-desktop-win10-win11-64bit-international-dch-whql.exe"
        base = dict(Version="582.78", IsWHQL="1", IsBeta="0", IsFeaturePreview="0", IsActive="1",
                    IsDC="1", Name="GeForce Security Update Driver", DownloadURL="https://us.download.nvidia.com"+path)
        self.assertEqual(providers.nvidia_path({"IDS":[{"downloadInfo":base}]}), path)
        for kwargs in (dict(IsWHQL="0"),dict(IsBeta="1"),dict(IsFeaturePreview="1"),dict(DownloadURL="https://example.com")):
            with self.assertRaises(ValueError):
                providers.nvidia_path({"IDS":[{"downloadInfo":dict(base, **kwargs)}]})
