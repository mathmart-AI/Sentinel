// ============================================================
// Sentinel Dashboard — local, authenticated Node.js backend
// Windows-Maintenance v4.2 Web Interface
// ============================================================

'use strict';

const crypto = require('crypto');
const express = require('express');
const fs = require('fs');
const http = require('http');
const os = require('os');
const path = require('path');
const { spawn } = require('child_process');
const { StringDecoder } = require('string_decoder');
const { WebSocketServer, WebSocket } = require('ws');

const HOST = '127.0.0.1';
const PORT = Number.parseInt(process.env.SENTINEL_PORT || '3847', 10);
const SCRIPT_DIR = path.resolve(__dirname, '..');
const LOG_DIR = process.env.SystemDrive
  ? path.join(process.env.SystemDrive, 'MaintenanceLogs')
  : 'C:\\MaintenanceLogs';
const PUBLIC_DIR = path.join(__dirname, 'public');
const ALLOWED_ORIGIN = `http://${HOST}:${PORT}`;
const MAX_EVENT_CHARS = 256 * 1024;
const MAX_LINE_CHARS = 256 * 1024;
const MAX_RUN_EVENTS = 1500;
const RUN_RETENTION_MS = 10 * 60 * 1000;
const VALID_PROFILES = new Set(['Full', 'Quick', 'Security', 'Gaming', 'DryRun', 'Custom']);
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
const POWER_SHELL_EVENTS = new Set([
  'section',
  'log',
  'step_start',
  'step_end',
  'result',
  'finding',
  'finding_duplicate',
  'done'
]);

if (!Number.isInteger(PORT) || PORT < 1024 || PORT > 65535) {
  throw new Error('SENTINEL_PORT doit être un port valide entre 1024 et 65535.');
}

const configuredToken = process.env.SENTINEL_TOKEN;
if (configuredToken && !/^[a-f0-9]{64}$/i.test(configuredToken)) {
  throw new Error('SENTINEL_TOKEN doit contenir exactement 64 caractères hexadécimaux.');
}
const ACCESS_TOKEN = (configuredToken || crypto.randomBytes(32).toString('hex')).toLowerCase();
const ACCESS_URL = `${ALLOWED_ORIGIN}/?token=${ACCESS_TOKEN}`;

const app = express();
app.disable('x-powered-by');
const server = http.createServer(app);
const wss = new WebSocketServer({
  noServer: true,
  maxPayload: 16 * 1024,
  perMessageDeflate: false
});

let activeRun = null;
let shuttingDown = false;
const clients = new Set();
const completedRuns = new Map();

function stripBom(value) {
  return value.charCodeAt(0) === 0xFEFF ? value.slice(1) : value;
}

function readJsonSafe(filePath) {
  const stat = fs.statSync(filePath);
  if (!stat.isFile() || stat.size > 20 * 1024 * 1024) {
    throw new Error('Le rapport JSON est absent ou dépasse 20 Mo.');
  }
  return JSON.parse(stripBom(fs.readFileSync(filePath, 'utf8')));
}

function safeEqualToken(candidate) {
  if (typeof candidate !== 'string' || !/^[a-f0-9]{64}$/i.test(candidate)) return false;
  const supplied = Buffer.from(candidate.toLowerCase(), 'ascii');
  const expected = Buffer.from(ACCESS_TOKEN, 'ascii');
  return supplied.length === expected.length && crypto.timingSafeEqual(supplied, expected);
}

function tokenFromRequest(req) {
  if (typeof req.query?.token === 'string') return req.query.token;
  const authorization = req.get?.('authorization');
  if (authorization?.startsWith('Bearer ')) return authorization.slice(7);
  return '';
}

function isAllowedHttpOrigin(req) {
  const origin = req.get('origin');
  return !origin || origin === ALLOWED_ORIGIN;
}

function authenticateApi(req, res, next) {
  if (!isAllowedHttpOrigin(req) || !safeEqualToken(tokenFromRequest(req))) {
    res.status(403).json({ error: 'Accès refusé.' });
    return;
  }
  res.set('Cache-Control', 'no-store');
  next();
}

function securityHeaders(req, res, next) {
  res.set({
    'Content-Security-Policy': `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' ws://${HOST}:${PORT}; font-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    'Cross-Origin-Opener-Policy': 'same-origin',
    'Cross-Origin-Resource-Policy': 'same-origin',
    'Permissions-Policy': 'camera=(), microphone=(), geolocation=(), payment=(), usb=()',
    'Referrer-Policy': 'no-referrer',
    'X-Content-Type-Options': 'nosniff',
    'X-Frame-Options': 'DENY'
  });
  next();
}

app.use(securityHeaders);
app.use('/api', authenticateApi);
app.use(express.json({ limit: '8kb', strict: true }));
app.use(express.static(PUBLIC_DIR, {
  etag: true,
  fallthrough: true,
  index: 'index.html',
  maxAge: 0,
  setHeaders: (res) => res.setHeader('Cache-Control', 'no-cache')
}));

app.get('/api/profiles', (req, res) => {
  res.json([
    {
      id: 'Full', name: 'Full', icon: '🔥', color: '#f59e0b',
      description: 'Maintenance générale complète, hors profil Gaming',
      details: 'DISM, SFC, SMART, CIS, IOC, Updates, Cleanup, Defrag, Network',
      estimate: '20-60 min'
    },
    {
      id: 'Quick', name: 'Quick', icon: '⚡', color: '#00d4aa',
      description: 'Analyse rapide sans MAJ ni défrag',
      details: 'Intégrité, SMART, Sécurité, Performance, Nettoyage',
      estimate: '5-15 min'
    },
    {
      id: 'Security', name: 'Security', icon: '🛡️', color: '#ef4444',
      description: 'Audit de sécurité ciblé',
      details: 'CIS Benchmark, IOC Detection, Defender, Firewall, Tâches planifiées',
      estimate: '3-10 min'
    },
    {
      id: 'Gaming', name: 'Gaming', icon: '🎮', color: '#22d3ee',
      description: 'Audit, optimisation réversible ou restauration',
      details: 'Game Mode, plan d’alimentation et capture — Defender, VBS, HAGS et Xbox non modifiés',
      estimate: '1-5 min'
    },
    {
      id: 'DryRun', name: 'Dry Run', icon: '🧪', color: '#a78bfa',
      description: 'Simulation complète, aucune modification',
      details: 'Exécute tout sans rien modifier — idéal pour tester',
      estimate: '5-15 min'
    },
    {
      id: 'Custom', name: 'Custom', icon: '⚙️', color: '#60a5fa',
      description: 'Choix manuel des options',
      details: 'Configurez exactement ce que vous voulez exécuter',
      estimate: 'Variable'
    }
  ]);
});

app.get('/api/history', (req, res) => {
  const historyFile = path.join(LOG_DIR, 'history.json');
  try {
    if (!fs.existsSync(historyFile)) return res.json([]);
    const data = readJsonSafe(historyFile);
    return res.json(Array.isArray(data) ? data : [data]);
  } catch (error) {
    console.error('[History] Lecture impossible:', error.message);
    return res.json([]);
  }
});

app.get('/api/system-info', (req, res) => {
  res.json({
    hostname: os.hostname(),
    platform: os.platform(),
    arch: os.arch(),
    totalMemGB: (os.totalmem() / 1073741824).toFixed(1),
    freeMemGB: (os.freemem() / 1073741824).toFixed(1),
    cpus: os.cpus().length,
    cpuModel: os.cpus()[0]?.model || 'Unknown',
    uptime: os.uptime()
  });
});

app.use('/api', (req, res) => res.status(404).json({ error: 'Route inconnue.' }));
app.use((error, req, res, next) => {
  if (!error) return next();
  console.error('[HTTP] Requête rejetée:', error.message);
  return res.status(400).json({ error: 'Requête invalide.' });
});

function sendJson(ws, data) {
  if (ws.readyState !== WebSocket.OPEN) return;
  try {
    ws.send(JSON.stringify(data));
  } catch (error) {
    console.error('[WS] Envoi impossible:', error.message);
  }
}

function sendSocketError(ws, message, code = 'INVALID_REQUEST') {
  sendJson(ws, { type: 'error', code, message, timestamp: new Date().toISOString() });
}

function broadcast(data) {
  const serialized = JSON.stringify(data);
  for (const client of clients) {
    if (client.readyState !== WebSocket.OPEN) continue;
    try {
      client.send(serialized);
    } catch (error) {
      console.error('[WS] Broadcast impossible:', error.message);
    }
  }
}

function emitRunEvent(run, data) {
  const event = {
    ...data,
    runId: run.id,
    seq: ++run.sequence
  };
  run.events.push(event);
  if (run.events.length > MAX_RUN_EVENTS) run.events.splice(0, run.events.length - MAX_RUN_EVENTS);
  broadcast(event);
  return event;
}

function replayRun(ws, run) {
  for (const event of run.events) sendJson(ws, event);
}

server.on('upgrade', (req, socket, head) => {
  try {
    const requestUrl = new URL(req.url, ALLOWED_ORIGIN);
    const origin = req.headers.origin;
    if (
      requestUrl.pathname !== '/ws' ||
      origin !== ALLOWED_ORIGIN ||
      !safeEqualToken(requestUrl.searchParams.get('token') || '')
    ) {
      socket.write('HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n');
      socket.destroy();
      return;
    }
    const resume = requestUrl.searchParams.get('resume');
    req.sentinelResume = typeof resume === 'string' && /^[a-f0-9-]{1,64}$/i.test(resume)
      ? resume
      : null;
    wss.handleUpgrade(req, socket, head, (ws) => wss.emit('connection', ws, req));
  } catch {
    socket.destroy();
  }
});

wss.on('connection', (ws, req) => {
  clients.add(ws);
  console.log(`[WS] Client connecté (${clients.size})`);

  const retainedRun = req.sentinelResume ? completedRuns.get(req.sentinelResume) : null;
  const replay = activeRun || retainedRun || null;
  sendJson(ws, {
    type: 'connected',
    running: Boolean(activeRun),
    runId: activeRun?.id || retainedRun?.id || null,
    profile: activeRun?.profile || retainedRun?.profile || null,
    gamingMode: activeRun?.options?.gamingMode || retainedRun?.options?.gamingMode || null,
    startedAt: activeRun?.startedAt || retainedRun?.startedAt || null,
    timestamp: new Date().toISOString()
  });
  if (replay) replayRun(ws, replay);

  ws.on('message', (data, isBinary) => {
    if (isBinary) {
      sendSocketError(ws, 'Les messages binaires ne sont pas acceptés.');
      return;
    }
    try {
      const message = JSON.parse(data.toString('utf8'));
      handleMessage(ws, message);
    } catch (error) {
      sendSocketError(ws, `Message invalide: ${error.message}`);
    }
  });

  ws.on('close', () => {
    clients.delete(ws);
    console.log(`[WS] Client déconnecté (${clients.size})`);
  });

  ws.on('error', (error) => console.error('[WS] Erreur client:', error.message));
});

function isPlainObject(value) {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value) && Object.getPrototypeOf(value) === Object.prototype;
}

function validateOptions(value) {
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
      normalized.gamingBackupFile = validateGamingBackupFile(optionValue);
      continue;
    }
    throw new Error(`Option non prise en charge: ${key}`);
  }
  return normalized;
}

function validateGamingBackupFile(value) {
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
  return path.join(LOG_DIR, 'GamingBackups', value);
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

function handleMessage(ws, message) {
  if (!isPlainObject(message) || typeof message.type !== 'string' || message.type.length > 32) {
    throw new Error('Format de message invalide.');
  }
  switch (message.type) {
    case 'start': {
      validateMessageKeys(message, new Set(['type', 'profile', 'options']));
      if (typeof message.profile !== 'string' || !VALID_PROFILES.has(message.profile)) {
        throw new Error('Profil inconnu.');
      }
      const options = validateProfileOptions(message.profile, validateOptions(message.options));
      startMaintenance(ws, message.profile, options);
      break;
    }
    case 'stop': {
      validateMessageKeys(message, new Set(['type', 'runId']));
      if (message.runId !== undefined && (typeof message.runId !== 'string' || message.runId.length > 64)) {
        throw new Error('runId invalide.');
      }
      stopMaintenance(ws, message.runId);
      break;
    }
    case 'ping':
      validateMessageKeys(message, new Set(['type']));
      sendJson(ws, { type: 'pong', timestamp: new Date().toISOString() });
      break;
    default:
      throw new Error('Type de message inconnu.');
  }
}

function validateMessageKeys(message, allowed) {
  for (const key of Object.keys(message)) {
    if (!allowed.has(key)) throw new Error(`Champ non pris en charge: ${key}`);
  }
}

function buildPowerShellArguments(profile, options) {
  const scriptPath = path.join(SCRIPT_DIR, 'Windows-Maintenance-v4.ps1');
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

function startMaintenance(ws, profile, options) {
  if (shuttingDown) {
    sendSocketError(ws, 'Le serveur est en cours d’arrêt.', 'SERVER_STOPPING');
    return;
  }
  if (activeRun) {
    sendSocketError(ws, 'Une maintenance est déjà en cours.', 'RUN_ACTIVE');
    return;
  }

  const run = {
    id: crypto.randomUUID(),
    profile,
    options,
    startedAt: new Date().toISOString(),
    child: null,
    sequence: 0,
    events: [],
    doneEvent: null,
    finalReport: null,
    requestedStop: false,
    stopReason: null,
    finalized: false,
    recentStructuredLogs: [],
    stdout: createTextStreamState(),
    stderr: createTextStreamState()
  };
  activeRun = run;

  const args = buildPowerShellArguments(profile, options);
  console.log(`[PS][${run.id}] Lancement du profil ${profile}`);
  run.child = spawn('powershell.exe', args, {
    cwd: SCRIPT_DIR,
    env: {
      ...process.env,
      MAINTENANCE_DEBUG: '1',
      SENTINEL_RUN_ID: run.id
    },
    stdio: ['ignore', 'pipe', 'pipe'],
    windowsHide: true
  });

  emitRunEvent(run, {
    type: 'started',
    profile,
    options,
    timestamp: run.startedAt
  });

  run.child.stdout.on('data', (chunk) => feedText(run, run.stdout, chunk, (line) => processLine(run, line)));
  run.child.stderr.on('data', (chunk) => feedText(run, run.stderr, chunk, (line) => processStderrLine(run, line)));
  run.child.stdout.on('end', () => finishText(run, run.stdout, (line) => processLine(run, line)));
  run.child.stderr.on('end', () => finishText(run, run.stderr, (line) => processStderrLine(run, line)));

  run.child.once('error', (error) => {
    run.spawnError = error;
    console.error(`[PS][${run.id}] Erreur de lancement:`, error.message);
    emitRunEvent(run, {
      type: 'error',
      code: 'SPAWN_FAILED',
      message: `Erreur de lancement PowerShell: ${error.message}`,
      timestamp: new Date().toISOString()
    });
  });

  run.child.once('close', (code, signal) => finalizeRun(run, code, signal));
}

function createTextStreamState() {
  return { decoder: new StringDecoder('utf8'), buffer: '', discarding: false, ended: false };
}

function feedText(run, stream, chunk, onLine) {
  let text = stream.decoder.write(chunk);
  if (stream.discarding) {
    const newline = text.indexOf('\n');
    if (newline === -1) return;
    text = text.slice(newline + 1);
    stream.discarding = false;
  }
  stream.buffer += text;
  let newline;
  while ((newline = stream.buffer.indexOf('\n')) !== -1) {
    const line = stream.buffer.slice(0, newline).replace(/\r$/, '');
    stream.buffer = stream.buffer.slice(newline + 1);
    onLine(line);
  }
  if (stream.buffer.length > MAX_LINE_CHARS) {
    onLine(`${stream.buffer.slice(0, MAX_LINE_CHARS)}… [ligne tronquée]`);
    stream.buffer = '';
    stream.discarding = true;
  }
}

function finishText(run, stream, onLine) {
  if (stream.ended) return;
  stream.ended = true;
  const tail = stream.decoder.end();
  if (!stream.discarding) stream.buffer += tail;
  if (stream.buffer) onLine(stream.buffer.replace(/\r$/, ''));
  stream.buffer = '';
}

function normalizeLogMessage(message) {
  return String(message || '')
    .replace(/^[\s╔╚║═►→•]+|[\s╔╚║═]+$/g, '')
    .replace(/^\[[^\]]+\]\s*/, '')
    .replace(/\s+/g, ' ')
    .trim();
}

function rememberStructuredLog(run, event) {
  run.recentStructuredLogs.push({
    normalized: normalizeLogMessage(event.message),
    createdAt: Date.now()
  });
  if (run.recentStructuredLogs.length > 40) run.recentStructuredLogs.shift();
}

function isDuplicateLog(run, message) {
  const normalized = normalizeLogMessage(message);
  if (!normalized) return true;
  const cutoff = Date.now() - 3000;
  run.recentStructuredLogs = run.recentStructuredLogs.filter((item) => item.createdAt >= cutoff);
  const index = run.recentStructuredLogs.findIndex((item) => item.normalized === normalized);
  if (index === -1) return false;
  run.recentStructuredLogs.splice(index, 1);
  return true;
}

function processLine(run, rawLine) {
  const line = rawLine.trim();
  if (!line) return;
  process.stdout.write(`${rawLine}\n`);

  const marker = '##WEB_EVENT##';
  const markerIndex = line.indexOf(marker);
  if (markerIndex !== -1) {
    const json = line.slice(markerIndex + marker.length);
    if (json.length > MAX_EVENT_CHARS) {
      console.error(`[PS][${run.id}] Événement Web trop volumineux ignoré.`);
      return;
    }
    try {
      const event = JSON.parse(json);
      if (!isPlainObject(event) || !POWER_SHELL_EVENTS.has(event.type)) {
        throw new Error('type inconnu');
      }
      if (event.runId && event.runId !== run.id) {
        throw new Error('runId incohérent');
      }
      if (event.type === 'log') rememberStructuredLog(run, event);
      if (event.type === 'done') handleDoneEvent(run, event);
      else emitRunEvent(run, event);
    } catch (error) {
      console.error(`[PS][${run.id}] Événement Web invalide: ${error.message}`);
    }
    return;
  }

  const logMatch = line.match(/^\[(\d{2}:\d{2}:\d{2}(?:\.\d+)?)\]\[(\w+)\]\s*(.*)$/);
  if (logMatch) {
    if (isDuplicateLog(run, logMatch[3])) return;
    emitRunEvent(run, {
      type: 'log',
      timestamp: logMatch[1],
      level: logMatch[2],
      message: logMatch[3]
    });
    return;
  }

  if (/^[\s═╔╚║]+$/.test(line) || isDuplicateLog(run, line)) return;
  emitRunEvent(run, {
    type: 'log',
    level: 'INFO',
    message: line.slice(0, MAX_LINE_CHARS),
    timestamp: new Date().toISOString()
  });
}

function processStderrLine(run, rawLine) {
  const message = rawLine.trim();
  if (!message) return;
  process.stderr.write(`${rawLine}\n`);
  if (isDuplicateLog(run, message)) return;
  emitRunEvent(run, {
    type: 'log',
    level: 'ERROR',
    message: message.slice(0, MAX_LINE_CHARS),
    timestamp: new Date().toISOString()
  });
}

function isExactReportPath(filePath) {
  if (typeof filePath !== 'string' || !/\.json$/i.test(filePath) || filePath.length > 1024) return false;
  const base = path.win32.resolve(LOG_DIR).toLowerCase();
  const candidate = path.win32.resolve(filePath).toLowerCase();
  return candidate.startsWith(`${base}${path.win32.sep}`);
}

function loadExactFinalReport(run, jsonFile) {
  if (!isExactReportPath(jsonFile)) {
    throw new Error('Le chemin jsonFile est absent ou hors de MaintenanceLogs.');
  }
  const report = readJsonSafe(jsonFile);
  if (!isPlainObject(report)) throw new Error('Le rapport JSON ne contient pas un objet valide.');
  const reportRunId = report.runId ?? report.RunId;
  if (typeof reportRunId !== 'string' || reportRunId !== run.id) {
    throw new Error('Le runId du rapport JSON ne correspond pas à l’exécution active.');
  }
  run.finalReport = report;
  emitRunEvent(run, {
    type: 'final_report',
    report,
    jsonFile,
    timestamp: new Date().toISOString()
  });
}

function handleDoneEvent(run, event) {
  if (run.doneEvent) {
    console.error(`[PS][${run.id}] Événement done dupliqué ignoré.`);
    return;
  }
  const done = {
    ...event,
    success: typeof event.success === 'boolean' ? event.success : true,
    partial: event.partial === true,
    timestamp: event.timestamp || new Date().toISOString()
  };
  run.doneEvent = done;
  emitRunEvent(run, done);
  try {
    loadExactFinalReport(run, done.jsonFile);
  } catch (error) {
    run.reportError = error;
    console.error(`[Report][${run.id}] ${error.message}`);
    emitRunEvent(run, {
      type: 'error',
      code: 'REPORT_UNAVAILABLE',
      message: `Rapport final indisponible: ${error.message}`,
      timestamp: new Date().toISOString()
    });
  }
}

function finalizeRun(run, code, signal) {
  if (run.finalized) return;
  run.finalized = true;
  finishText(run, run.stdout, (line) => processLine(run, line));
  finishText(run, run.stderr, (line) => processStderrLine(run, line));

  const exitCode = Number.isInteger(code) ? code : null;
  const hasDone = Boolean(run.doneEvent);
  const reportLoaded = Boolean(run.finalReport);
  const partial = Boolean(run.doneEvent?.partial);
  const timedOut = run.doneEvent?.timedOut === true || exitCode === 124;
  const reportedExitCode = Number.isInteger(run.doneEvent?.exitCode) ? run.doneEvent.exitCode : null;
  const exitCodeMatches = reportedExitCode === null || reportedExitCode === exitCode;
  const completeSuccess = (
    exitCode === 0 &&
    !run.requestedStop &&
    !run.spawnError &&
    hasDone &&
    reportLoaded &&
    exitCodeMatches &&
    run.doneEvent.success !== false &&
    !partial &&
    !timedOut
  );
  const partialSuccess = (
    !run.requestedStop &&
    !run.spawnError &&
    hasDone &&
    reportLoaded &&
    exitCodeMatches &&
    (timedOut || (exitCode === 0 && partial))
  );
  const status = run.requestedStop
    ? 'stopped'
    : !exitCodeMatches
      ? 'failed'
      : completeSuccess
        ? 'success'
        : timedOut
          ? 'timedout'
          : partialSuccess
            ? 'partial'
            : 'failed';

  console.log(`[PS][${run.id}] Fin: ${status} (code=${exitCode}, signal=${signal || 'none'}, done=${hasDone})`);
  if (activeRun === run) activeRun = null;
  const exitEvent = emitRunEvent(run, {
    type: 'process_exit',
    code: exitCode,
    signal: signal || null,
    success: completeSuccess,
    partial: partialSuccess,
    timedOut,
    status,
    stopped: run.requestedStop,
    doneReceived: hasDone,
    reportLoaded,
    reportedExitCode,
    exitCodeMatches,
    message: status === 'success'
      ? 'Maintenance terminée avec succès.'
      : status === 'partial'
        ? 'Maintenance terminée avec un résultat partiel.'
        : status === 'timedout'
          ? (partialSuccess
            ? 'Délai maximal atteint; le rapport partiel est disponible.'
            : 'Délai maximal atteint sans rapport final fiable.')
        : status === 'stopped'
          ? 'Maintenance arrêtée par l’utilisateur.'
          : !exitCodeMatches
            ? `Échec: PowerShell a annoncé le code ${reportedExitCode}, mais le processus a quitté avec ${exitCode}.`
            : !hasDone
              ? 'Échec: aucun événement done reçu de PowerShell.'
              : `Échec de la maintenance (code de sortie ${exitCode ?? 'inconnu'}).`,
    timestamp: new Date().toISOString()
  });
  run.exitEvent = exitEvent;
  run.completedAt = Date.now();
  completedRuns.set(run.id, run);
  pruneCompletedRuns();

  if (shuttingDown) finishShutdown();
}

function stopProcessTree(run) {
  if (!run.child || run.child.exitCode !== null || run.child.killed) return;
  if (process.platform === 'win32' && run.child.pid) {
    const killer = spawn('taskkill.exe', ['/PID', String(run.child.pid), '/T'], {
      windowsHide: true,
      stdio: 'ignore'
    });
    killer.once('error', () => run.child.kill('SIGTERM'));
  } else {
    run.child.kill('SIGTERM');
  }
  const timer = setTimeout(() => {
    if (!run.finalized && run.child.exitCode === null) {
      if (process.platform === 'win32' && run.child.pid) {
        spawn('taskkill.exe', ['/PID', String(run.child.pid), '/T', '/F'], {
          windowsHide: true,
          stdio: 'ignore'
        }).once('error', () => run.child.kill('SIGKILL'));
      } else {
        run.child.kill('SIGKILL');
      }
    }
  }, 5000);
  timer.unref();
}

function stopMaintenance(ws, requestedRunId) {
  const run = activeRun;
  if (!run) {
    sendSocketError(ws, 'Aucune maintenance n’est en cours.', 'NO_ACTIVE_RUN');
    return;
  }
  if (requestedRunId && requestedRunId !== run.id) {
    sendSocketError(ws, 'Cette exécution n’est plus active.', 'STALE_RUN');
    return;
  }
  if (run.requestedStop) return;
  run.requestedStop = true;
  run.stopReason = 'user';
  emitRunEvent(run, {
    type: 'stopping',
    message: 'Arrêt demandé, fermeture de PowerShell…',
    timestamp: new Date().toISOString()
  });
  stopProcessTree(run);
}

function pruneCompletedRuns() {
  const cutoff = Date.now() - RUN_RETENTION_MS;
  for (const [id, run] of completedRuns) {
    if (run.completedAt < cutoff) completedRuns.delete(id);
  }
  while (completedRuns.size > 3) {
    completedRuns.delete(completedRuns.keys().next().value);
  }
}

let shutdownTimer = null;
function beginShutdown(signal) {
  if (shuttingDown) return;
  shuttingDown = true;
  console.log(`\n[Server] Arrêt volontaire (${signal}).`);
  for (const client of clients) client.close(1001, 'Server shutdown');
  wss.close();
  if (activeRun) {
    activeRun.requestedStop = true;
    activeRun.stopReason = 'server-shutdown';
    stopProcessTree(activeRun);
  }
  server.close(() => {
    if (!activeRun) finishShutdown();
  });
  shutdownTimer = setTimeout(finishShutdown, 6000);
  shutdownTimer.unref();
}

function finishShutdown() {
  if (shutdownTimer) clearTimeout(shutdownTimer);
  process.exit(0);
}

process.once('SIGINT', () => beginShutdown('SIGINT'));
process.once('SIGTERM', () => beginShutdown('SIGTERM'));

server.on('error', (error) => {
  console.error(`[Server] ${error.message}`);
  process.exitCode = 1;
});

server.listen(PORT, HOST, () => {
  console.log('');
  console.log('  ╔════════════════════════════════════════════════╗');
  console.log('  ║   ⚡ SENTINEL Dashboard v4.2                  ║');
  console.log('  ║   Interface locale authentifiée               ║');
  console.log(`  ║   ${ACCESS_URL}`);
  console.log('  ╚════════════════════════════════════════════════╝');
  console.log('');

  if (!configuredToken) {
    console.log('  Jeton généré automatiquement pour cette session npm.');
  }

  if (process.env.SENTINEL_OPEN_BROWSER === '1' && process.platform === 'win32') {
    const opener = spawn('cmd.exe', ['/d', '/c', 'start', '', ACCESS_URL], {
      detached: true,
      stdio: 'ignore',
      windowsHide: true
    });
    opener.unref();
    opener.once('error', (error) => console.error('[Browser] Ouverture impossible:', error.message));
  }
});
