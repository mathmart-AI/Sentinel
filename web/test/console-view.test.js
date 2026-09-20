'use strict';

const assert = require('node:assert/strict');
const { test } = require('node:test');
const SentinelConsole = require('../public/console-view');

function createView() {
  const callbacks = new Map();
  let nextId = 0;
  let appends = 0;
  let heightReads = 0;
  const body = {
    children: [], scrollTop: 0, clientHeight: 100,
    get scrollHeight() { heightReads++; return this.children.length * 20; },
    get firstChild() { return this.children[0]; },
    appendChild(fragment) { appends++; this.children.push(...fragment.children); },
    removeChild(child) { this.children.splice(this.children.indexOf(child), 1); },
    replaceChildren() { this.children = []; },
    ownerDocument: {
      createElement() { return {}; },
      createDocumentFragment() { return { children: [], appendChild(child) { this.children.push(child); } }; }
    }
  };
  const view = new SentinelConsole(body, {
    schedule(callback) { callbacks.set(++nextId, callback); return nextId; },
    cancel(id) { callbacks.delete(id); }
  });
  function frame() {
    const pending = [...callbacks.values()];
    callbacks.clear();
    for (const callback of pending) callback();
  }
  return { view, body, callbacks, frame, metrics: () => ({ appends, heightReads }) };
}

const entry = message => ({ level: 'INFO', timestamp: '12:00:00', message });

test('1500 logs de reconnexion sont bornés et ajoutés en un seul lot de 500', () => {
  const { view, body, callbacks, frame, metrics } = createView();
  for (let index = 0; index < 1500; index++) view.append(entry(String(index)));
  assert.equal(callbacks.size, 1);
  assert.equal(body.children.length, 0);
  frame();
  assert.equal(body.children.length, 500);
  assert.equal(body.firstChild.textContent, '[12:00:00] 1000');
  assert.equal(body.children[499].textContent, '[12:00:00] 1499');
  assert.deepEqual(metrics(), { appends: 1, heightReads: 1 });
});

test('le défilement suit la fin mais respecte la lecture des lignes précédentes', () => {
  const { view, body, frame } = createView();
  for (let index = 0; index < 20; index++) view.append(entry(String(index)));
  frame();
  body.scrollTop = 0;
  view.append(entry('<script>texte uniquement</script>'));
  frame();
  assert.equal(body.scrollTop, 0);
  assert.equal(body.children.at(-1).textContent, '[12:00:00] <script>texte uniquement</script>');
  body.scrollTop = body.scrollHeight - body.clientHeight;
  view.append(entry('nouvelle ligne'));
  frame();
  assert.equal(body.scrollTop, body.scrollHeight);
});

test('un nouveau run annule les lignes encore en attente du précédent', () => {
  const { view, body, frame, callbacks } = createView();
  view.append(entry('ancien run'));
  view.clear();
  assert.equal(callbacks.size, 0);
  view.append(entry('nouveau run'));
  frame();
  assert.deepEqual(body.children.map(line => line.textContent), ['[12:00:00] nouveau run']);
});

test('la limite de 500 lignes reste appliquée entre plusieurs lots', () => {
  const { view, body, frame } = createView();
  for (let index = 0; index < 500; index++) view.append(entry(String(index)));
  frame();
  view.append(entry('500'));
  frame();
  assert.equal(body.children.length, 500);
  assert.equal(body.firstChild.textContent, '[12:00:00] 1');
});
