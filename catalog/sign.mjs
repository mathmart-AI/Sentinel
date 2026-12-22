// Isolated Ubuntu signing job. No scripts or command-line fragments from the
// candidate are evaluated. Pin recipe identities independently of discovery.
import { createPrivateKey, createPublicKey, sign, verify } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import assert from "node:assert/strict";

const json = name => JSON.parse(readFileSync(new URL(name, import.meta.url), "utf8"));
const apps = json("apps.json");
const drivers = json("drivers.json");
const root = readFileSync(new URL("public-key.hex", import.meta.url), "utf8").trim();
const hardware = readFileSync(new URL("../assets/driver-models.txt",import.meta.url), "utf8")
    .split(/\r?\n/).filter(line=>line.trim() && !line.startsWith("#"))
    .map(line=>line.trim().split(/\s+/));
const reviewed = family => hardware.filter(([name])=>name===family)
    .flatMap(([,prefix,...suffixes])=>suffixes.map(id=>prefix+id)).sort();
const byVersion = version => {
    assert.match(version, /^\d{1,9}(\.\d{1,9}){1,4}$/);
    return (version + ".0.0.0.0").split(".").slice(0,5).map(n=>n.padStart(9,"0")).join("");
};
const stamp = date => {
    assert.match(date, /^\d\d\/\d\d\/\d{4}$/);
    const iso=date.split("/").reverse().join("-");
    assert.equal(new Date(iso+"T00:00:00Z").toISOString().slice(0,10),iso);
    return iso;
};
function validate(index) {
    const {schema, issued, expires, apps: offers, drivers: components, ...extra} = index;
    assert.deepEqual(extra, {});
    assert.equal(schema, 1);
    assert.ok(Number.isSafeInteger(issued) && Math.abs(issued - Date.now()/1000) < 3600);
    assert.equal(expires, issued + 72*3600);
    assert.ok(offers.length && offers.length<=apps.length);
    assert.ok(components.length && components.length<=drivers.length);
    assert.ok(Array.isArray(offers) && Array.isArray(components));
    const used = new Set();
    for (const {location, bytes, sha256, version, ...identity} of offers) {
        const expected = apps.find(a=> ["id","scope","arch","language"].every(k => a[k]===identity[k]));
        assert.ok(expected && !used.has(expected));
        used.add(expected);
        const {rule, ...fields} = expected;
        assert.deepEqual(identity,fields);
        assert.ok(["inno","nullsoft","geforce","winrar"].includes(identity.engine));
        assert.equal(identity.arch,"x64");
        assert.equal(identity.scope,rule.site==="nvidia"?"user":"machine");
        byVersion(version);
        assert.match(sha256,/^[a-f0-9]{64}$/);
        assert.ok(Number.isSafeInteger(bytes) && bytes>=32768 && bytes<=600000000);
        assert.equal(rule.site,location.site);
        if (rule.site==="github") {
            assert.ok(Number.isSafeInteger(location.asset) && location.asset>0);
            assert.deepEqual(location,{site:rule.site,repository:rule.repository,asset:location.asset});
        } else if (rule.site==="nvidia") {
            assert.match(location.path,/^\/ota\/GeForceNOW-release_[a-zA-Z0-9]+\.exe$/);
            assert.deepEqual(location,{site:rule.site,path:location.path});
        } else {
            assert.equal(rule.site,"rarlab");
            assert.match(version,/^\d{1,2}\.\d\d\.0$/);
            const number=version.split(".").slice(0,2).join("");
            assert.deepEqual(location,{site:rule.site,path:"/rar/winrar-x64-"+number+rule.suffix+".exe"});
        }
    }
    const ids = new Set();
    const shared = new Map();
    for (const record of components) {
        const base=drivers.find(d=>d.family===record.family);
        assert.ok(base && !used.has(base));
        used.add(base);
        const {family, date, path, sha256, version, bytes, models, ...unknown} = record;
        assert.deepEqual(unknown,{});
        assert.match(version,/^\d{1,5}(\.\d{1,5}){3}$/);
        assert.ok(version.split(".").every(n=>Number(n)<=65535));
        assert.match(sha256,/^[a-f0-9]{64}$/);
        assert.ok(Number.isSafeInteger(bytes) && bytes>10000 && bytes<=1500000000);
        assert.ok(byVersion(version)>=byVersion(base.version) && stamp(date)>=stamp(base.date));
        if(path===base.path || sha256===base.sha256) assert.deepEqual({family,date,path,sha256,version,bytes},base);
        const group=["gpu","audio","vad"].includes(family)?"nvidia":["wifi","wifi6"].includes(family)?"intel":family;
        if (shared.has(group)) assert.deepEqual(shared.get(group),{path,bytes,sha256});
        shared.set(group,{path,bytes,sha256});
        assert.ok(Array.isArray(models) && models.length && models.length<=4096);
        for(const id of models) {
            assert.ok(!ids.has(id));
            ids.add(id);
        }
        if(group!=="intel"){
            assert.deepEqual(models, reviewed(family));
            if(group==="nvidia"){
                assert.match(path,/^\/Windows\/(\d{3}\.\d{2})\/\1-desktop-win10-win11-64bit-international-dch-whql\.exe$/);
            }else{
                assert.match(path,/^\/d\/msdownload\/update\/driver\/[a-z0-9/]+\/[a-z0-9-]{36}_[a-f0-9]{40}\.cab$/);
                assert.ok(bytes<=20000000);
            }
            continue;
        }
        assert.match(path,/^\/\d+\/WiFi-\d+(\.\d+){1,4}-Driver64-Win10-Win11\.zip$/);
        assert.ok(bytes<=180000000);
        for (const id of models) {
            assert.match(id,/^PCI\\VEN_8086&DEV_[0-9A-F]{4}&SUBSYS_[0-9A-F]{8}$/);
        }
    }
}

const [,,input, output, previous] = process.argv;
const bytes=readFileSync(input);
assert.ok(bytes.length<2*1024*1024-140);
const index=JSON.parse(bytes.toString("utf8"));
validate(index);
if (output) {
    const key=createPrivateKey({type:"pkcs8",format:"der",key:Buffer.from(process.env.CATALOG_ED25519_V1,"base64")});
    const publicKey=createPublicKey(key);
    assert.equal(publicKey.export({type:"spki",format:"der"}).subarray(-32).toString("hex"),root);
    if (previous) {
        const old=readFileSync(previous);
        const header=old.subarray(0,140).toString("ascii");
        assert.match(header,/^SENTINEL-1 [a-f0-9]{128}\n$/);
        assert.ok(verify(null,old.subarray(140),publicKey,Buffer.from(header.slice(11,139),"hex")));
        const past=JSON.parse(old.subarray(140));
        assert.ok(index.issued>past.issued);
        for (const app of index.apps) {
            const row=past.apps.find(a=> ["id","scope","arch","language"].every(k => a[k]===app[k]));
            if (row) assert.ok(byVersion(app.version)>=byVersion(row.version));
        }
        for(const driver of index.drivers) {
            const row=past.drivers.find(d=>d.family===driver.family);
            if(row) assert.ok(byVersion(driver.version)>=byVersion(row.version) && stamp(driver.date)>=stamp(row.date));
        }
    }
    const signature=sign(null,bytes,key);
    assert.ok(verify(null,bytes,publicKey,signature));
    writeFileSync(output,Buffer.concat([Buffer.from("SENTINEL-1 "+signature.toString("hex")+"\n"),bytes]),{flag:"wx"});
}
console.log("Validated catalog",index.issued,index.apps.length,index.drivers.length);
