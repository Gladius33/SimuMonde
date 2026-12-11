// Bounded data-only replay of the archived v0.4.126 persistence wire. This
// process consumes stdin bytes only, never an input path or archived program.
import { createHash } from 'node:crypto';

const LIMIT = 16 * 1024 * 1024;
const MAX_RECORDS = 63;
const MAX_RESIDENTS = 100_000;
const RECEIPT_LIMIT = 1024;
const HEX = /^[0-9a-f]{64}$/;
const ARRAYS = new Set((
  'activity agentIds employer energy energyAcc goalX goalY health homeX homeY hunger hungerAcc jobs ' +
  'lastUpdate nextDecision routeCount routeCursor routeNodes social socialAcc state wallet workSeconds x y'
).split(' '));
const FIELDS = new Set((
  'activeMod admissionWaiting businessCash capacity capacityOverrides causalEvents causalSeq ' +
  'centralDistressCycles centralSuspended closedRoads commandReceipts dissolvedFirms ' +
  'eastDistressCycles eastSuspended eastWageArrears eastWageCursor essentialAidSpent events ' +
  'externalRevenue extraMarketAccounts farmStock farmYield food foodAidSpent foodPrice foodRescueSpent ' +
  'householdTransfers householdTrust lastEconomyAt ledger ledgerSeq legacyWageArrears legacyWageCursor ' +
  'liquidatingFirms liquidationLosses medicine modName paused playerX playerY production publicBudgetDay ' +
  'routesBuilt runningCosts sales seed serviceWaiting speed supplyBlockedPeriods supplyCause ' +
  'taxDay taxRevenue temperature tickCount time treasury treated v wageRemainders wagesPaid weather'
).split(' '));

class ReplayError extends Error {}

function assert(condition, message) {
  if (!condition) throw new ReplayError(message);
}
function object(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}
function keys(value, expected) {
  return object(value) && Object.keys(value).length === expected.length &&
    expected.every(key => Object.hasOwn(value, key));
}
function hash(value) {
  return createHash('sha256').update(JSON.stringify(value), 'utf8').digest('hex');
}
function boundedTree(value, depth = 0) {
  assert(depth <= 16, 'legacy journal has excessive nesting');
  if (typeof value === 'number') {
    assert(Number.isFinite(value), 'legacy journal contains a nonfinite number');
  } else if (typeof value === 'string') {
    assert(value.length <= 65536, 'legacy journal contains an oversized string');
  } else if (Array.isArray(value)) {
    assert(value.length <= MAX_RESIDENTS * 12, 'legacy journal contains an oversized array');
    for (const item of value) boundedTree(item, depth + 1);
  } else if (object(value)) {
    const properties = Object.keys(value);
    assert(properties.length <= 128, 'legacy journal contains an oversized object');
    for (const key of properties) {
      assert(!['__proto__', 'constructor', 'prototype'].includes(key) && key.length <= 128,
        'legacy journal contains an unsupported field name');
      boundedTree(value[key], depth + 1);
    }
  }
}

function receiptEnvelope(value) {
  assert(Array.isArray(value) && value.length <= RECEIPT_LIMIT,
    'legacy journal has an invalid receipt envelope');
  const seen = new Set();
  for (const row of value) {
    assert(Array.isArray(row) && row.length === 3 &&
      typeof row[0] === 'string' && /^[a-zA-Z0-9_-]{16,128}$/.test(row[0]) &&
      !seen.has(row[0]) && typeof row[1] === 'string' && HEX.test(row[1]) &&
      object(row[2]) && row[2].ok === true, 'legacy journal has an invalid receipt envelope');
    seen.add(row[0]);
  }
}

function validateReceiptHandoff(current, next) {
  receiptEnvelope(next);
  // Successes append; a matching retry does not update the stored result or
  // move its key. The server keeps this owner even across a World reset.
  assert(next.length >= current.length, 'legacy journal replaces a shortened receipt envelope');
  if (current.length === 0) return;

  const oldKeys = new Map(current.map((row, index) => [row[0], index]));
  // Before reaching capacity the whole old sequence must remain. Once
  // full, any surviving prefix of next must be the exact old suffix.
  const start = next.length < RECEIPT_LIMIT
    ? 0
    : (oldKeys.get(next[0][0]) ?? current.length);
  const retained = current.length - start;
  for (let i = 0; i < retained; i++) {
    const [oldKey, oldDigest, oldResult] = current[start + i];
    const [newKey, newDigest, newResult] = next[i];
    assert(newKey === oldKey && newDigest === oldDigest &&
      JSON.stringify(newResult) === JSON.stringify(oldResult),
    'legacy journal rewrites or reorders a retained receipt');
  }
  for (let i = retained; i < next.length; i++) {
    // Reappearance of an old key outside the matching overlap is ambiguous:
    // this bounded snapshot alone cannot prove eviction then deliberate reuse.
    assert(!oldKeys.has(next[i][0]), 'legacy journal reuses a key outside the retained receipt overlap');
  }
  // With no overlap in a full FIFO, only shape (not ancestry) was checked.
}

function columnLength(field, capacity) {
  return field === 'routeNodes' ? 12 * capacity : capacity;
}
function validateBase(state) {
  assert(object(state) && state.v === 3 && Number.isSafeInteger(state.capacity) &&
    state.capacity >= 1 && state.capacity <= MAX_RESIDENTS, 'legacy journal needs a v3 base checkpoint');
  assert(Object.keys(state).every(field => field === 'arrays' || FIELDS.has(field)),
    'legacy journal base has an unsupported field');
  assert(keys(state.arrays, [...ARRAYS]), 'legacy journal base has an unsupported array inventory');
  if (Object.hasOwn(state, 'commandReceipts')) receiptEnvelope(state.commandReceipts);
  for (const field of ARRAYS) {
    const column = state.arrays[field];
    assert(Array.isArray(column) && column.length === columnLength(field, state.capacity) &&
      column.every(Number.isFinite), 'legacy journal base has an invalid resident column');
  }
  for (const [field, value] of Object.entries(state)) {
    if (field !== 'arrays') boundedTree(value);
  }
}

function apply(state, delta) {
  assert(keys(delta, ['fields', 'arrays']) && object(delta.fields) && object(delta.arrays),
    'legacy journal has an unsupported delta envelope');
  for (const [field, value] of Object.entries(delta.fields)) {
    assert(FIELDS.has(field) && field !== 'v' && field !== 'capacity',
      'legacy journal changes a fixed or unsupported field');
    boundedTree(value);
    if (field === 'commandReceipts') {
      validateReceiptHandoff(state.commandReceipts ?? [], value);
    }
    state[field] = value;
  }
  for (const [field, patch] of Object.entries(delta.arrays)) {
    assert(ARRAYS.has(field), 'legacy journal changes an unsupported resident column');
    const column = state.arrays[field];
    if (keys(patch, ['full'])) {
      assert(Array.isArray(patch.full) && patch.full.length === column.length &&
        patch.full.every(Number.isFinite), 'legacy journal has an invalid full resident column');
      state.arrays[field] = patch.full;
    } else {
      assert(keys(patch, ['changes']) && Array.isArray(patch.changes) &&
        patch.changes.length > 0 && patch.changes.length % 2 === 0 &&
        patch.changes.length <= column.length * 2, 'legacy journal has an invalid sparse resident column');
      let previous = -1;
      for (let i = 0; i < patch.changes.length; i += 2) {
        const [slot, value] = [patch.changes[i], patch.changes[i + 1]];
        assert(Number.isSafeInteger(slot) && slot > previous && slot < column.length &&
          Number.isFinite(value), 'legacy journal has an invalid sparse resident index or value');
        column[slot] = value;
        previous = slot;
      }
    }
  }
}

function forwardClock(state, previous) {
  const { tickCount: tick, time } = state;
  assert(Number.isSafeInteger(tick) && tick >= 0 && Number.isFinite(time) &&
    time >= 0 && time <= Number.MAX_SAFE_INTEGER && state.speed === 1 &&
    state.paused === false, 'legacy journal clock requires bounded unpaused 1x states');
  assert(previous === undefined || (tick >= previous.tick && time >= previous.time),
    'legacy journal clock regresses at an intermediate published boundary');
  return { tick, time };
}

async function replay() {
  const options = process.argv.slice(2);
  const compaction = options[0] === '--compaction-predecessor-record-limit';
  const strictClock = options[0] === '--resumed-forward-clock';
  assert(options.length === 0 || (options.length === 1 && (compaction || strictClock)),
    'legacy journal decoder option is invalid');
  const maxRecords = MAX_RECORDS + (compaction ? 1 : 0);
  const chunks = [];
  let length = 0;
  for await (const chunk of process.stdin) {
    length += chunk.length;
    assert(length <= 4 + LIMIT * 2, 'legacy journal input is too large');
    chunks.push(chunk);
  }
  const bytes = Buffer.concat(chunks, length);
  assert(bytes.length >= 4, 'legacy journal input frame is incomplete');
  const end = 4 + bytes.readUInt32LE(0);
  assert(end > 4 && end <= 4 + LIMIT && end <= bytes.length && bytes.length - end <= LIMIT,
    'legacy journal input frame has invalid lengths');
  const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
  const state = JSON.parse(utf8.decode(bytes.subarray(4, end)));
  const journal = utf8.decode(bytes.subarray(end));
  validateBase(state);
  assert(journal === '' || journal.endsWith('\n'), 'legacy journal has an incomplete line');
  const records = journal === '' ? [] : journal.slice(0, -1).split('\n');
  assert(records.length <= maxRecords, 'legacy journal has too many uncompacted records');

  let clock = strictClock ? forwardClock(state) : undefined;
  let previous = hash(state);
  let serialized;
  for (const [index, line] of records.entries()) {
    assert(line.length > 0, 'legacy journal has an empty record');
    const record = JSON.parse(line);
    assert(keys(record, ['seq', 'prev', 'delta', 'hash']) && record.seq === index + 1 &&
      record.prev === previous && typeof record.hash === 'string' && HEX.test(record.hash),
      'legacy journal sequence or predecessor mismatch');
    assert(record.hash === hash([record.seq, record.prev, record.delta]), 'legacy journal digest mismatch');
    apply(state, record.delta);
    if (strictClock) clock = forwardClock(state, clock);
    serialized = JSON.stringify(state);
    assert(Buffer.byteLength(serialized, 'utf8') <= LIMIT, 'legacy journal creates an oversized checkpoint');
    previous = record.hash;
  }
  process.stdout.write(serialized ?? JSON.stringify(state));
}

try {
  await replay();
} catch (error) {
  process.stderr.write(error instanceof ReplayError ? error.message + '\n' : 'legacy journal decoding failed\n');
  process.exitCode = 2;
}
