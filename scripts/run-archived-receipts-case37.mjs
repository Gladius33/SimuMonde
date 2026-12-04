#!/usr/bin/env node
// Run only the hash-pinned historical receipt module, not World or backend.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { closeSync, constants, fstatSync, lstatSync, openSync, readSync } from 'node:fs';

const MODULE_SHA256 = 'a46c8c954e2f67ee589555d9544a2313b6e9c6a1d6f64b942b5e82abd66aac62';
const MAX_MODULE_BYTES = 64 * 1024;

function moduleBytes(path) {
  const prior = lstatSync(path);
  if (!prior.isFile() || prior.size < 1 || prior.size > MAX_MODULE_BYTES) {
    throw new Error('module must be a bounded regular file');
  }
  const flags = constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0);
  const fd = openSync(path, flags);
  try {
    const opened = fstatSync(fd);
    if (!opened.isFile() || opened.dev !== prior.dev || opened.ino !== prior.ino || opened.size !== prior.size) {
      throw new Error('module changed at open');
    }
    const raw = Buffer.alloc(opened.size + 1);
    let offset = 0;
    while (offset < raw.length) {
      const n = readSync(fd, raw, offset, raw.length - offset, null);
      if (n === 0) break;
      offset += n;
    }
    if (offset !== opened.size) throw new Error('module changed size while reading');
    const bytes = raw.subarray(0, offset);
    if (createHash('sha256').update(bytes).digest('hex') !== MODULE_SHA256) {
      throw new Error('module SHA-256 mismatch');
    }
    return bytes;
  } finally {
    closeSync(fd);
  }
}

async function main(args) {
  if (args.length !== 1) throw new Error('usage: run-archived-receipts-case37.mjs MODULE');
  const bytes = moduleBytes(args[0]);
  const { createReceipts, RECEIPT_LIMIT } = await import('data:text/javascript;base64,' + bytes.toString('base64'));
  if (RECEIPT_LIMIT !== 1024 || typeof createReceipts !== 'function') throw new Error('unexpected archived receipt API');
  const keyFor = (index) => 'transaction-' + String(index).padStart(8, '0');
  const owner = createReceipts();
  for (let i = 0; i <= RECEIPT_LIMIT; i += 1) {
    const key = keyFor(i);
    owner.record(key, owner.lookup(key, { i }).hash, { ok: true, result: i });
  }
  const stored = owner.snapshot();
  if (stored.length !== RECEIPT_LIMIT || owner.lookup(keyFor(0), { i: 0 }).response !== undefined) {
    throw new Error('retention or eviction mismatch');
  }
  // Suppress assertion data from failure output, including receipt hashes.
  try {
    assert.deepEqual(createReceipts(stored).snapshot(), stored);
    assert.throws(() => createReceipts([stored[0], stored[0]]));
  } catch {
    throw new Error('archived receipt roundtrip or duplicate rejection failed');
  }
  const lines = [
    'reference-case37-start',
    'schema=simumonde-receipt-case37-v1',
    'limit\t' + RECEIPT_LIMIT,
    'retained\t' + stored.length,
    'oldest-replays\tfalse',
    'roundtrip-equal\ttrue',
    'duplicate-rejected\ttrue',
  ];
  for (const [index, [key, , response]] of stored.entries()) {
    const expected = index + 1;
    if (key !== keyFor(expected) || response?.ok !== true || response.result !== expected) {
      throw new Error('archived receipt row or ordering mismatch');
    }
    lines.push(['row', key, response.result].join('\t'));
  }
  lines.push('reference-case37-end');
  process.stdout.write(lines.join('\n') + '\n');
}

main(process.argv.slice(2)).catch((error) => {
  console.error(`archived receipt case 37 refused: ${error.message}`);
  process.exitCode = 2;
});
