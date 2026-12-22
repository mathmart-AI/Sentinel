"""Public driver providers. Queries are fixed policy samples, never PC inventories."""
import base64
import datetime as dt
import hashlib
import html
import json
import re
import subprocess
import tempfile
import urllib.parse
from pathlib import Path

CATALOG = "https://www.catalog.update.microsoft.com/"
NVIDIA = ("https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php"
          "?func=DriverManualLookup&psid=101&pfid=817&osID=57&languageCode=1033&beta=0&isWHQL=1"
          "&dltype=-1&dch=1&sort1=0&numberOfResults=5")
MS = {
    # Query seed, exact INF component, model string, class, fallback update ID.
    "bluetooth": (r"USB\VID_8087&PID_0AAA&REV_0002", "ibtusb.inf", "Intel(R) Wireless Bluetooth(R)",
                  "Bluetooth", "b9b1babd-e79a-45ff-949a-fe5dc7a14753"),
    "ethernet": (r"PCI\VEN_8086&DEV_15BC", "e1d.inf", "Intel(R) Ethernet Connection (7) I219-V",
                 "Net", "a9290182-c860-4817-9271-73a9922480d1"),
    "mei": (r"PCI\VEN_8086&DEV_A360", "heci.inf", "Intel(R) Management Engine Interface",
            "System", "1b7f4c09-3b9c-468c-86f7-e300d29f3605"),
}
NV = {"gpu": ("Display.Driver/nv_dispi.inf", "Display"),
      "audio": ("HDAudio/nvhda.inf", "MEDIA"), "vad": ("NvVAD/nvvad.inf", "MEDIA")}


def version(v):
    if not re.fullmatch(r"\d{1,5}(?:\.\d{1,5}){3}", v):
        raise ValueError("Invalid driver version")
    return tuple(map(int, v.split(".")))


def reviewed(family):
    lines = (Path(__file__).resolve().parents[1] / "assets/driver-models.txt").read_text().splitlines()
    return {entry[1] + suffix for line in lines if (entry := line.split())
            and entry[0] == family for suffix in entry[2:]}


def microsoft_candidates(baseline, page):
    family = baseline["family"]
    fallback = MS[family][-1]
    result = {}
    pattern = (r"""onclick='goToDetails\("([a-f0-9-]{36})"\);'[^>]*>\s*([^\r\n]+)"""
               r"""[\s\S]*?_C2_R\d+">\s*([^\r\n]+)[\s\S]*?_C5_R\d+">\s*([^\r\n]+)""")
    minimum = version(baseline["version"])
    for uid, title, products, v in re.findall(pattern, page, re.I):
        if not title.lower().startswith("intel") or not products.startswith("Windows 10,"):
            continue
        if not re.fullmatch(r"\d{1,5}(?:\.\d{1,5}){3}", v):
            continue
        parts = version(v)
        if parts <= minimum or (family == "ethernet" and parts[:2] != minimum[:2]):
            continue
        if family == "mei" and parts[0] >= 5000:
            continue
        result[uid] = parts
    return sorted(result, key=result.get, reverse=True)[:3] + [fallback]


def compatible(uid, family, page):
    hw, _, model, _, _ = MS[family]
    def field(name):
        m = re.search(r'id="ScopedViewHandler_' + name + r'">\s*([^<>]+?)\s*<', page)
        return m[1] if m else ""
    if (field("UpdateID") != uid or not field("manufacturer").lower().startswith("intel")
            or model not in field("driverModel")
            or not re.search(r'labelArchitecture_Separator"[^>]*>Architecture:</span>\s*AMD64\s*<', page)
            or not re.search(r'labelSupportedProducts_Separator"[^>]*>Supported products:</span>\s*Windows 10,', page)
            or hw not in html.unescape(page).upper()):
        raise ValueError("Wrong device or Windows edition")
    date = dt.datetime.strptime(field("versionDate"), "%m/%d/%Y")
    return field("version"), date.strftime("%d/%m/%Y")


def ms_file(uid, text):
    if f"downloadInformation[0].updateID ='{uid}'" not in text:
        raise ValueError("Wrong update")
    def field(name):
        item, = re.findall(r"downloadInformation\[0\]\.files\[\d+\]\." + name + r"\s*=\s*'([^']+)';", text)
        return item
    url = field("url")
    if not re.fullmatch(r"https://catalog\.s\.download\.windowsupdate\.com/d/msdownload/update/driver/"
                        r"[a-z0-9/]+/[0-9a-f-]{36}_[a-f0-9]{40}\.cab", url):
        raise ValueError("Unexpected CAB location")
    sha = base64.b64decode(field("sha256"), validate=True).hex()
    if len(sha) != 64:
        raise ValueError("Missing Microsoft SHA-256")
    return url, sha


def verify_catalog(inf, driver_class, family):
    raw = inf.read_bytes()
    text = raw.decode("utf-16") if raw.startswith(b"\xff\xfe") else raw.decode("ascii", "replace")
    cls, = re.findall(r"^Class[ \t]*=[ \t]*([a-z]+)", text, re.I | re.M)
    name, = re.findall(r"^CatalogFile[ \t]*=[ \t]*([\w-]+\.cat)", text, re.I | re.M)
    (date, v), = re.findall(r"^DriverVer[ \t]*=[ \t]*([\d/]+),[ \t]*([\d.]+)", text, re.I | re.M)
    models = {field.strip().upper() for line in text.splitlines() if line.strip().startswith("%")
              for field in line.split(";")[0].split(",")[1:]}
    ids = reviewed(family)
    if cls.lower() != driver_class.lower() or not ids or not ids.issubset(models):
        raise ValueError("Package model list changed; review required")
    if not re.fullmatch(r"[a-z0-9_-]+\.cat", name, re.I):
        raise ValueError("Invalid catalog name")
    subprocess.run(["pwsh.exe", "-NoProfile", "-NonInteractive", "-Command",
                    "$ErrorActionPreference='Stop'; $c=Get-AuthenticodeSignature -LiteralPath '"+name+"'; "
                    "if ($c.Status -ne 'Valid' -or $c.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation,') { exit 1 }"],
                   cwd=inf.parent, timeout=70, check=True)
    return v, dt.datetime.strptime(date, "%m/%d/%Y").strftime("%d/%m/%Y")


def ms_update(baseline, get):
    family = baseline["family"]
    query, name, _, cls, fallback = MS[family]
    search = CATALOG + "Search.aspx?q=" + urllib.parse.quote_plus(query) + "&scol=DateComputed&sdir=desc"
    for uid in microsoft_candidates(baseline, get(search).decode("utf-8", "replace")):
        try:
            page = get(CATALOG + "ScopedViewInline.aspx?updateid=" + uid).decode("utf-8", "replace")
            v, date = compatible(uid, family, page)
            if version(v) < version(baseline["version"]):
                raise ValueError("Older driver")
            msg = [{"size": 0, "languages": "", "uidInfo": uid, "updateID": uid}]
            form = urllib.parse.urlencode({"updateIDs": json.dumps(msg)}).encode()
            url, digest = ms_file(uid, get(CATALOG+"DownloadDialog.aspx", body=form).decode("utf-8"))
            data = get(url, 20_000_000)
            if hashlib.sha256(data).hexdigest() != digest or not data.startswith(b"MSCF"):
                raise ValueError("Microsoft digest mismatch")
            if uid == fallback and digest != baseline["sha256"]:
                raise ValueError("Reviewed file changed")
            with tempfile.TemporaryDirectory() as work:
                source = Path(work) / "download.cab"
                source.write_bytes(data)
                subprocess.run(["expand.exe", str(source), "-F:*.inf", work], check=True,
                               stdout=subprocess.DEVNULL, timeout=35)
                subprocess.run(["expand.exe", str(source), "-F:*.cat", work], check=True,
                               stdout=subprocess.DEVNULL, timeout=35)
                if verify_catalog(Path(work) / name, cls, family) != (v, date):
                    raise ValueError("INF doesn't match Microsoft metadata")
            print("Microsoft Update", family, uid, v, flush=True)
            return [dict(baseline, version=v, date=date, path=urllib.parse.urlsplit(url).path, bytes=len(data), sha256=digest)]
        except (ValueError, OSError, subprocess.SubprocessError) as e:
            print("Rejected Microsoft candidate", family, uid, type(e).__name__, flush=True)
    raise ValueError("No matching Microsoft driver")


def nvidia_path(data):
    for entry in data["IDS"]:
        info = entry["downloadInfo"]
        v = info["Version"]
        if (info["IsWHQL"] != "1" or info["IsBeta"] != "0" or info["IsFeaturePreview"] != "0"
                or info["IsActive"] != "1" or info["IsDC"] != "1"
                or urllib.parse.unquote(info["Name"]) != "GeForce Security Update Driver"
                or not re.fullmatch(r"\d{3}\.\d{2}", v)):
            continue
        path = f"/Windows/{v}/{v}-desktop-win10-win11-64bit-international-dch-whql.exe"
        if info["DownloadURL"] == "https://us.download.nvidia.com" + path:
            return path
    raise ValueError("No WHQL desktop security update")


def nvidia_updates(baseline, get, check_pinned, check_signer):
    path = nvidia_path(json.loads(get(NVIDIA)))
    if path == baseline[0]["path"]:
        check_pinned(baseline[0])
        print("NVIDIA WHQL", path.split("/")[2], "unchanged")
        return baseline
    # Only download the 900 MB installer on a change; never launch it.
    data = get("https://us.download.nvidia.com"+path, 1_500_000_000)
    if data[1_100_324:1_100_330] != b"7z\xbc\xaf'\x1c":
        raise ValueError("New NVIDIA archive layout; review required")
    check_signer(data, "NVIDIA Corporation")
    digest = hashlib.sha256(data).hexdigest()
    updates = []
    with tempfile.TemporaryDirectory() as work:
        source = Path(work) / "download.7z"
        source.write_bytes(data[1_100_324:])
        patterns = [f for name, _ in NV.values() for f in (name, name.split("/")[0]+"/*.cat")]
        subprocess.run(["7z.exe", "x", "-bd", "-aos", str(source), *patterns], cwd=work, timeout=160,
                       stdout=subprocess.DEVNULL, check=True)
        for record in baseline:
            name, cls = NV[record["family"]]
            v, date = verify_catalog(Path(work) / name, cls, record["family"])
            if version(v) < version(record["version"]):
                raise ValueError("Component downgrade")
            updates.append(dict(record, version=v, date=date, path=path, sha256=digest, bytes=len(data)))
    return updates
