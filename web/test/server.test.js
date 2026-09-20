'use strict';

const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { once } = require('node:events');
const net = require('node:net');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { before, after, test } = require('node:test');
const WebSocket = require('ws');

const token = crypto.randomBytes(32).toString('hex');
let child;
let origin;

before(async () => {
  const probe = net.createServer();
  probe.listen(0, '127.0.0.1');
  await once(probe, 'listening');
  const port = probe.address().port;
  await new Promise(resolve => probe.close(resolve));
  origin = `http://127.0.0.1:${port}`;
  child = spawn(process.execPath, [path.join(__dirname, '../server.js')], {
    env: { ...process.env, SENTINEL_TOKEN: token, SENTINEL_PORT: String(port), SENTINEL_OPEN_BROWSER: '0' },
    stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true
  });
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('Le serveur de test ne démarre pas.')), 10000);
    child.once('error', error => { clearTimeout(timer); reject(error); });
    child.once('exit', code => { clearTimeout(timer); reject(new Error(`Arrêt du serveur: ${code}`)); });
    let output = '';
    child.stdout.on('data', chunk => {
      output += chunk.toString();
      if (output.includes(origin)) { clearTimeout(timer); resolve(); }
    });
  });
});

after(async () => {
  if (child && child.exitCode === null) {
    const closed = once(child, 'close');
    child.kill();
    await closed;
  }
});

test('HTTP exige un jeton et une origine locale autorisée', async () => {
  assert.equal((await fetch(`${origin}/api/profiles`)).status, 403);
  assert.equal((await fetch(`${origin}/api/profiles?token=${token}`, { headers: { Origin: 'https://example.com' } })).status, 403);
  const response = await fetch(`${origin}/api/profiles`, { headers: { Authorization: `Bearer ${token}` } });
  assert.equal(response.status, 200);
  assert.deepEqual((await response.json()).map(profile => profile.id), ['Full', 'Quick', 'Security', 'Gaming', 'DryRun', 'Custom']);
  assert.equal(response.headers.get('cache-control'), 'no-store');
});

test('les scripts extraits restent servis avec les protections HTTP', async () => {
  const response = await fetch(`${origin}/console-view.js`);
  assert.equal(response.status, 200);
  assert.ok((await response.text()).includes('class SentinelConsole'));
  assert.equal(response.headers.get('x-content-type-options'), 'nosniff');
  assert.ok(response.headers.get('content-security-policy').includes("script-src 'self'"));
});

test('WebSocket refuse les origines externes', async () => {
  const socket = new WebSocket(`${origin.replace('http:', 'ws:')}/ws?token=${token}`, { origin: 'https://example.com' });
  socket.on('error', () => {});
  const status = await new Promise((resolve, reject) => {
    socket.once('unexpected-response', (request, response) => {
      response.resume();
      request.destroy();
      resolve(response.statusCode);
    });
    socket.once('open', () => { socket.close(); reject(new Error('Origine externe acceptée.')); });
  });
  assert.equal(status, 403);
});

test('WebSocket répond et rejette les options invalides sans lancer PowerShell', async t => {
  const socket = new WebSocket(`${origin.replace('http:', 'ws:')}/ws?token=${token}`, { origin });
  t.after(() => socket.terminate());
  const [connected] = await once(socket, 'message');
  assert.equal(JSON.parse(connected).type, 'connected');
  let reply = once(socket, 'message');
  socket.send(JSON.stringify({ type: 'ping' }));
  assert.equal(JSON.parse((await reply)[0]).type, 'pong');
  reply = once(socket, 'message');
  socket.send(JSON.stringify({ type: 'start', profile: 'Gaming', options: { skipUpdates: true } }));
  const error = JSON.parse((await reply)[0]);
  assert.equal(error.type, 'error');
  assert.equal(error.code, 'INVALID_REQUEST');
});
