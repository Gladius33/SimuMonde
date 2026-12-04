#!/usr/bin/env node
// Differential instrumentation only; no historical scheduler code is copied.
import { closeSync, constants, fstatSync, lstatSync, openSync, readSync } from 'node:fs';
import { createHash } from 'node:crypto';

const MAX_REQUEST = 128 * 1024;
const MAX_MODULE = 64 * 1024;
const PINNED_MODULE = '2888100b4b9ec74a8e7710a0c51a7df1d242f87743f16e46ec3e39889012ed4b';
const MAX_ROWS = 1024;
const OPERATIONS = new Set(['advance', 'pause', 'freeze', 'reset']);

function require(condition, reason) {
  if (!condition) throw new Error(reason);
}

function boundedFile(path, limit, label) {
  const before = lstatSync(path);
  require(before.isFile() && before.size > 0 && before.size <= limit, label + ' must be a bounded regular file');
  const flags = constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0);
  const fd = openSync(path, flags);
  try {
    const opened = fstatSync(fd);
    require(opened.isFile() && before.dev === opened.dev && before.ino === opened.ino
      && opened.size === before.size, label + ' changed at open');
    const data = Buffer.alloc(opened.size + 1);
    let offset = 0;
    while (offset < data.length) {
      const count = readSync(fd, data, offset, data.length - offset, null);
      if (count === 0) break;
      offset += count;
    }
    const after = fstatSync(fd);
    require(offset === opened.size && after.size === opened.size && after.mtimeMs === opened.mtimeMs,
      label + ' changed during read');
    return data.subarray(0, offset);
  } finally {
    closeSync(fd);
  }
}

function nonnegative(value) {
  return Number.isFinite(value) && !Object.is(value, -0) && value >= 0 && value <= 1e15;
}

async function main(args) {
  require(args.length === 2, 'usage: run-archived-clock-reference.mjs MODULE REQUEST');
  const [modulePath, inputPath] = args;
  const requestBytes = boundedFile(inputPath, MAX_REQUEST, 'request');
  const request = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(requestBytes));
  require(request && typeof request === 'object' && !Array.isArray(request)
    && Object.keys(request).sort().join(',') === 'config,rows', 'invalid request keys');
  require(Array.isArray(request.config) && request.config.length === 4
    && request.config.every(nonnegative), 'invalid config');
  const [tickMs, maxCatchUpTicks, maxGapMs, maxDebtMs] = request.config;
  const quantum = tickMs / 1000;
  require(quantum > 0 && Number.isInteger(maxCatchUpTicks) && maxCatchUpTicks >= 1 && maxCatchUpTicks <= 64
    && maxGapMs >= tickMs && maxDebtMs >= tickMs, 'config outside clock domain');
  require(Array.isArray(request.rows) && request.rows.length >= 1 && request.rows.length <= MAX_ROWS, 'invalid row count');
  for (const row of request.rows) {
    require(Array.isArray(row) && row.length === 2 && OPERATIONS.has(row[0]) && nonnegative(row[1]),
      'invalid operation row');
  }

  // Import the verified snapshot itself rather than re-opening the path
  // between the digest comparison and execution.
  const source = boundedFile(modulePath, MAX_MODULE, 'scheduler source');
  require(createHash('sha256').update(source).digest('hex') === PINNED_MODULE,
    'scheduler source does not match the pinned archived module');
  const { FixedStepScheduler } = await import('data:text/javascript;base64,' + source.toString('base64'));
  const scheduler = new FixedStepScheduler({ tickMs, maxCatchUpTicks, maxGapMs, maxDebtMs });
  const result = ['schema=simumonde-clock-absolute-v1', 'op\tnow_ms\tbatch\tticks\tlast_batch\tdebt_ms\toverdue_ms\tdropped_ms\tgap_events\tcatch_up_events'];
  for (const [operation, now] of request.rows) {
    let calls = 0;
    let batch = 0;
    if (operation === 'freeze') {
      scheduler.freeze(now);
    } else if (operation === 'reset') {
      scheduler.reset(now);
    } else {
      batch = scheduler.advance(now, (delta) => {
        require(delta === quantum, 'unexpected callback quantum');
        calls += 1;
        require(calls <= maxCatchUpTicks, 'too many callbacks');
      }, operation === 'pause');
      require(calls === batch && (operation !== 'pause' || calls === 0), 'reported batch does not match callbacks');
    }
    const { ticks, lastBatch, debtMs, overdueMs, droppedMs, gapEvents, catchUpEvents } = scheduler.telemetry();
    require([batch, ticks, lastBatch, gapEvents, catchUpEvents].every((v) => Number.isSafeInteger(v) && v >= 0)
      && [debtMs, overdueMs, droppedMs].every(nonnegative), 'invalid returned counter');
    result.push([operation, now, batch, ticks, lastBatch, debtMs, overdueMs, droppedMs, gapEvents, catchUpEvents].join('\t'));
  }
  process.stdout.write(result.join('\n') + '\n');
}

main(process.argv.slice(2)).catch((error) => {
  console.error(`archived clock reference refused: ${error.message}`);
  process.exitCode = 2;
});
