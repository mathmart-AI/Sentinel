'use strict';

const assert = require('node:assert/strict');
const path = require('node:path');
const { test } = require('node:test');
const PROFILES = require('../lib/profiles');
const { VALID_PROFILES, validateOptions, validateProfileOptions, buildPowerShellArguments } = require('../lib/maintenance-options');
const logDir = path.resolve('test-logs');
const scriptDir = path.resolve('test-scripts');
const backup = 'gaming_backup_20260920_120000_000_0123456789abcdef0123456789abcdef.json';
const validate = (profile, value) => validateProfileOptions(profile, validateOptions(value, logDir));

test('chaque profil proposé produit une invocation PowerShell explicite', () => {
  assert.equal(VALID_PROFILES.size, PROFILES.length);
  for (const profile of PROFILES) {
    const args = buildPowerShellArguments(profile.id, validate(profile.id, {}), scriptDir);
    assert.ok(args.includes('-WebEvents'));
    assert.equal(args[args.indexOf('-File') + 1], path.join(scriptDir, 'Windows-Maintenance-v4.ps1'));
    assert.equal(args[args.indexOf('-Profile') + 1], profile.id === 'DryRun' ? 'Full' : profile.id);
  }
});

test('DryRun ne duplique pas son switch', () => {
  const args = buildPowerShellArguments('DryRun', validate('DryRun', { dryRun: true }), scriptDir);
  assert.equal(args.filter(value => value === '-DryRun').length, 1);
});

test('AutoFix reste réservé à Security et accepte son ancien alias', () => {
  assert.deepEqual(validate('Security', { AutoFix: true }), { autoFix: true });
  assert.throws(() => validate('Full', { autoFix: true }));
  assert.throws(() => validate('Gaming', { AutoFix: true }));
});

test('Gaming utilise Audit par défaut et sépare strictement ses options', () => {
  assert.deepEqual(validate('Gaming', {}), { gamingMode: 'Audit' });
  assert.throws(() => validate('Quick', { gamingMode: 'Enable' }));
  assert.throws(() => validate('Gaming', { skipUpdates: true }));
  assert.throws(() => validate('Gaming', { gamingMode: 'Enable', gamingBackupFile: backup }));
  assert.throws(() => validate('Gaming', { gamingMode: 'anything' }));
});

test('une restauration ne peut viser que le dossier des sauvegardes Gaming', () => {
  const options = validate('Gaming', { gamingMode: 'Restore', gamingBackupFile: backup });
  assert.equal(options.gamingBackupFile, path.join(logDir, 'GamingBackups', backup));
  for (const invalid of [`../${backup}`, `..\\${backup}`, `/tmp/${backup}`, `C:\\${backup}`, 'CON.json']) {
    assert.throws(() => validate('Gaming', { gamingMode: 'Restore', gamingBackupFile: invalid }));
  }
});

test('les types, propriétés inconnues et objets non simples sont refusés', () => {
  for (const options of [null, [], { skipUpdates: 'true' }, { command: 'whoami' }, Object.create({ dryRun: true })]) {
    assert.throws(() => validateOptions(options, logDir));
  }
});
