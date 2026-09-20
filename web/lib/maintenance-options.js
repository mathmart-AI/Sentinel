'use strict';

const path = require('node:path');
const PROFILES = require('./profiles');

const VALID_PROFILES = new Set(PROFILES.map(profile => profile.id));
const VALID_GAMING_MODES = new Set(['Audit', 'Enable', 'Restore']);
const BOOLEAN_OPTIONS = new Set([
  'skipUpdates',
  'skipDefrag',
  'skipNetworkReset',
  'skipBrowserCache',
  'skipCis',
  'skipIoc',
  'forceRAMFlush',
  'dryRun',
  'autoFix',
  'AutoFix'
]);
function isPlainObject(value) {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value) && Object.getPrototypeOf(value) === Object.prototype;
}

function validateOptions(value, logDir) {
  if (value === undefined) return {};
  if (!isPlainObject(value) || Object.keys(value).length > BOOLEAN_OPTIONS.size + 2) {
    throw new Error('Options invalides.');
  }
  const normalized = {};
  for (const [key, optionValue] of Object.entries(value)) {
    if (BOOLEAN_OPTIONS.has(key)) {
      if (typeof optionValue !== 'boolean') throw new Error(`Valeur invalide pour l’option: ${key}`);
      normalized[key === 'AutoFix' ? 'autoFix' : key] = optionValue;
      continue;
    }
    if (key === 'gamingMode') {
      if (typeof optionValue !== 'string' || !VALID_GAMING_MODES.has(optionValue)) {
        throw new Error('gamingMode doit être Audit, Enable ou Restore.');
      }
      normalized.gamingMode = optionValue;
      continue;
    }
    if (key === 'gamingBackupFile') {
      normalized.gamingBackupFile = validateGamingBackupFile(optionValue, logDir);
      continue;
    }
    throw new Error(`Option non prise en charge: ${key}`);
  }
  return normalized;
}

function validateGamingBackupFile(value, logDir) {
  const reservedDosStem = typeof value === 'string' ? value.split('.', 1)[0].toUpperCase() : '';
  if (
    typeof value !== 'string' ||
    value.length < 6 ||
    value.length > 128 ||
    value.includes('..') ||
    !/^gaming_backup_\d{8}_\d{6}_\d{3}_[a-f0-9]{32}\.json$/i.test(value) ||
    path.win32.basename(value) !== value ||
    path.posix.basename(value) !== value ||
    /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/.test(reservedDosStem)
  ) {
    throw new Error('gamingBackupFile doit être un nom de sauvegarde Gaming généré par Sentinel.');
  }
  return path.join(logDir, 'GamingBackups', value);
}

function validateProfileOptions(profile, options) {
  if (Object.prototype.hasOwnProperty.call(options, 'autoFix') && profile !== 'Security') {
    throw new Error('AutoFix est uniquement accepté avec le profil Security.');
  }
  if (profile === 'Gaming') {
    const unsupported = Object.keys(options).filter((key) => !['gamingMode', 'gamingBackupFile'].includes(key));
    if (unsupported.length > 0) throw new Error(`Option incompatible avec Gaming: ${unsupported[0]}`);
    if (!options.gamingMode) options.gamingMode = 'Audit';
    if (options.gamingBackupFile && options.gamingMode !== 'Restore') {
      throw new Error('gamingBackupFile est uniquement accepté en mode Restore.');
    }
    return options;
  }
  if (options.gamingMode || options.gamingBackupFile) {
    throw new Error('Les options Gaming nécessitent le profil Gaming.');
  }
  return options;
}

function buildPowerShellArguments(profile, options, scriptDir) {
  const scriptPath = path.join(scriptDir, 'Windows-Maintenance-v4.ps1');
  const args = ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', scriptPath, '-WebEvents'];
  if (profile === 'DryRun') args.push('-Profile', 'Full', '-DryRun');
  else args.push('-Profile', profile);

  if (options.skipUpdates) args.push('-SkipUpdates');
  if (options.skipDefrag) args.push('-SkipDefrag');
  if (options.skipNetworkReset) args.push('-SkipNetworkReset');
  if (options.skipBrowserCache) args.push('-SkipBrowserCache');
  if (options.skipCis) args.push('-SkipCis');
  if (options.skipIoc) args.push('-SkipIoc');
  if (options.forceRAMFlush) args.push('-ForceRAMFlush');
  if (options.dryRun && profile !== 'DryRun') args.push('-DryRun');
  if (profile === 'Security' && options.autoFix) args.push('-AutoFix');
  if (profile === 'Gaming') {
    args.push('-GamingMode', options.gamingMode || 'Audit');
    if (options.gamingBackupFile) args.push('-GamingBackupFile', options.gamingBackupFile);
  }
  return args;
}

module.exports = { VALID_PROFILES, isPlainObject, validateOptions, validateProfileOptions, buildPowerShellArguments };
