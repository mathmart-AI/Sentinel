'use strict';

const { StringDecoder } = require('node:string_decoder');

const MAX_LINE_CHARS = 256 * 1024;
const TRUNCATED_SUFFIX = '… [ligne tronquée]';

function createTextStreamState(maxLineChars = MAX_LINE_CHARS) {
  if (!Number.isInteger(maxLineChars) || maxLineChars < 1) {
    throw new RangeError('La limite de ligne doit être un entier positif.');
  }
  return { decoder: new StringDecoder('utf8'), buffer: '', discarding: false, ended: false, maxLineChars };
}

function consumeText(stream, text, onLine) {
  let offset = 0;
  while (offset < text.length) {
    const newline = text.indexOf('\n', offset);
    const end = newline === -1 ? text.length : newline;
    if (!stream.discarding) {
      const remaining = stream.maxLineChars - stream.buffer.length;
      stream.buffer += text.slice(offset, Math.min(end, offset + remaining));
      if (end - offset > remaining) {
        onLine(stream.buffer.replace(/\r$/, '') + TRUNCATED_SUFFIX);
        stream.buffer = '';
        stream.discarding = true;
      }
    }
    if (newline === -1) return;
    if (!stream.discarding) onLine(stream.buffer.replace(/\r$/, ''));
    stream.buffer = '';
    stream.discarding = false;
    offset = newline + 1;
  }
}

function feedText(stream, chunk, onLine) {
  if (stream.ended) return;
  consumeText(stream, stream.decoder.write(chunk), onLine);
}

function finishText(stream, onLine) {
  if (stream.ended) return;
  stream.ended = true;
  consumeText(stream, stream.decoder.end(), onLine);
  if (!stream.discarding && stream.buffer) onLine(stream.buffer.replace(/\r$/, ''));
  stream.buffer = '';
}

module.exports = { MAX_LINE_CHARS, TRUNCATED_SUFFIX, createTextStreamState, feedText, finishText };
