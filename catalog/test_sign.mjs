// Exercise the exact publication validator, offline and without any signing key.
import {readFileSync, mkdtempSync, writeFileSync, unlinkSync, rmdirSync} from "node:fs";
import {spawnSync} from "node:child_process";
import assert from "node:assert/strict";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {fileURLToPath} from "node:url";
const source=name=>readFileSync(new URL(name,import.meta.url),"utf8");
const {rule,...fields}=JSON.parse(source("apps.json"))[0];
const issued=Math.floor(Date.now()/1000);
const rows=source("../assets/driver-models.txt").split(/\r?\n/).map(s=>s.trim().split(/\s+/));
const valid={schema:1,issued,expires:issued+72*3600,apps:[{
    ...fields,version:"7.4.2",bytes:46352648,sha256:"5".repeat(64),
    location:{site:"github",repository:rule.repository,asset:470110570}
}],drivers:JSON.parse(source("drivers.json")).map(r=>({...r,models:rows
    .filter(([component])=>component===r.family)
    .flatMap(([,prefix,...suffix])=>suffix.map(s=>prefix+s)).sort()}))};
const dir=mkdtempSync(join(tmpdir(),"sentinel-policy-"));
const file=join(dir,"input.json");
function check(modify,ok=false){
    const data=structuredClone(valid);
    modify(data);
    writeFileSync(file,JSON.stringify(data));
    const r=spawnSync(process.execPath,[fileURLToPath(new URL("sign.mjs",import.meta.url)),file],
                      {encoding:"utf8",timeout:10000});
    assert.ifError(r.error);
    assert.equal(r.status,ok?0:1,ok?r.stderr:String(modify));
}
try {
    check(()=>{},true);
    check(x=>x.apps[0].args="arbitrary");
    check(x=>x.apps[0].location.repository++);
    check(x=>x.apps[0].engine="script");
    check(x=>x.apps[0].signer="Other");
    check(x=>x.expires++);
    check(x=>x.drivers[0].date="31/02/2027");
    check(x=>x.drivers[0].models.push(x.drivers[0].models[0]));
    check(x=>x.drivers.at(-1).models.push("USB\\VID_0955&PID_ABCD"));
    check(x=>x.drivers[0].path="//untrusted.example/file.zip");
    check(x=>x.drivers[0].version="1.2.3.4");
    console.log("Publication policy: accepted a valid catalog and rejected 10 invalid variants.");
} finally {
    unlinkSync(file);
    rmdirSync(dir);
}
