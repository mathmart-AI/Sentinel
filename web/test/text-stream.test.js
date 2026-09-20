'use strict';

const assert = require('node:assert/strict');
const { test } = require('node:test');
const { TRUNCATED_SUFFIX, createTextStreamState, feedText, finishText } = require('../lib/text-stream');

function decode(chunks, limit = 64) {
  const stream = createTextStreamState(limit);
  const lines = [];
  const onLine = line => lines.push(line);
  for (const chunk of chunks) {
    feedText(stream, Buffer.from(chunk), onLine);
    assert.ok(stream.buffer.length <= limit);
  }
  finishText(stream, onLine);
  finishText(stream, onLine);
  return lines;
}

test('UTF-8 et CRLF restent intacts, même découpés octet par octet', () => {
  const bytes = Buffer.from('Santé 🎮\r\nPrêt\nfin');
  assert.deepEqual(decode([...bytes].map(byte => Buffer.from([byte]))), ['Santé 🎮', 'Prêt', 'fin']);
});

test('une ligne longue terminée dans un seul chunk est bornée', () => {
  assert.deepEqual(decode(['abcdefghi\nOK\n'], 4), [`abcd${TRUNCATED_SUFFIX}`, 'OK']);
});

test('une ligne longue fragmentée est tronquée une fois puis la lecture reprend', () => {
  assert.deepEqual(decode(['abcd', 'efgh', 'ijkl', '\r\nOK\n'], 4), [`abcd${TRUNCATED_SUFFIX}`, 'OK']);
});

test('les lignes vides, la limite exacte et la fin sans saut de ligne sont conservées', () => {
  assert.deepEqual(decode(['\n1234\n\nfin'], 4), ['', '1234', '', 'fin']);
});

test('une ligne tronquée à EOF ne produit pas de doublon', () => {
  assert.deepEqual(decode(['123456'], 4), [`1234${TRUNCATED_SUFFIX}`]);
});

test('le décodeur termine aussi une séquence UTF-8 incomplète', () => {
  assert.deepEqual(decode([Buffer.from([0x61, 0xc3])]), ['a�']);
});

test('le flux terminé ignore les données tardives', () => {
  const stream = createTextStreamState();
  const lines = [];
  finishText(stream, line => lines.push(line));
  feedText(stream, Buffer.from('late\n'), line => lines.push(line));
  assert.deepEqual(lines, []);
});
