#!/usr/bin/env python3
"""Verify the bounded historical interface inventory; never import a user's save."""

import argparse
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

REFERENCE = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
MAX_ARCHIVE_BYTES = 2 * 1024 * 1024
PREFIX = "SimuMonde-v0.4.126/"
CATALOG = Path(__file__).resolve().parents[1] / "docs" / "legacy-interface-catalog.tsv"
CONTRACTS = CATALOG.with_name("legacy-http-contracts.tsv")
FORMATS = CATALOG.with_name("legacy-format-shapes.tsv")
DECISIONS = CATALOG.with_name("legacy-format-decisions.tsv")
NESTED = CATALOG.with_name("legacy-nested-format-shapes.tsv")
NESTED_BOUNDARIES = {
    ("closed-road-v3", "closedRoads"): "navigation-decode-known-edge",
    ("default-v3", "householdTrust"): "pair-state-projection-only",
    ("journal-sparse-array-representation", "changes"): "paired-journal-not-standalone",
    ("journal-full-array-representation", "full"): "paired-journal-not-standalone",
    ("queued-v3", "admissionWaiting"): "typed-venue-first-and-last",
    ("queued-v3", "capacityOverrides"): "typed-venue-capacity",
    ("queued-v3", "serviceWaiting"): "not-an-admission-queue",
}
RECEIVING_BOUNDARIES = {
    "archived-observation-only": {"none"},
    "conditional-source": {"navigation", "neutral-projections", "pinned-lineage"},
    "paired-evidence": {"pinned-lineage"},
    "shape-only": {"none"},
}
NODE = r"""
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { openPersistence } from './outils/persistence.mjs';
const source = await readFile('outils/backend.mjs', 'utf8');
const { createSimulationBackend } = await import('./outils/backend.mjs');
const service = await createSimulationBackend({
  count: 4, seed: 7341, startClock: false, savePath: 'synthetic.json'
});
const base = new URL(service.url);
assert.equal(base.hostname, '127.0.0.1');
const request = (path, init = {}) => {
  const target = new URL(path, base);
  assert.equal(target.origin, base.origin);
  return fetch(target, { ...init, redirect: 'error', signal: AbortSignal.timeout(3000) });
};
const auth = { authorization: `Bearer ${service.token}` };
const routes = [...new Set([...source.matchAll(/url\.pathname===['"](\/api\/v1\/[a-z-]+)['"]/g)]
  .map(match => match[1]))].sort();
const posts = ['/api/v1/save', '/api/v1/command'];
const rows = [];
const contracts = [];
const formats = [];
const nestedFormats = [];
const suffix = name => '/api/v1/' + name;
const safeReads = {
  admissions: ['?threshold=12', '?threshold=-1', 'buildings'],
  ledger: ['', '', 'entries'],
  'liquidation-inventory': ['', '', 'firms'],
  'liquidation-losses': ['?firm=1', '', ''],
  'liquidation-plan': ['?firm=1', '?firm=0', ''],
  'market-accounts': ['', '', 'accounts'],
  mods: ['', '', ''],
  'payroll-solvency': ['', '', 'firms'],
  places: ['', '', 'places'],
  render: ['?limit=2', '?limit=0', 'entities'],
  'render-stream': ['?limit=4', '?base=0', ''],
  schema: ['', '', 'idempotency,renderAdapters,economicDurability'],
  snapshot: ['?limit=2', '', 'agents,runtime'],
  status: ['', '', 'runtime'],
  'wage-arrears': ['', '', 'claims'],
};
const staticReads = new Map([...source.matchAll(/if\(url\.pathname==='(\/api\/v1\/[a-z-]+)'\)/g)]
  .map((match, index, matches) => [
    match[1], source.substring(match.index, matches[index + 1]?.index ?? source.length),
  ]));
const names = values => [...new Set(values)].sort().join(',') || '-';
const type = value => value === null ? 'null' : Array.isArray(value) ? 'array' : typeof value;
const shape = object => {
  assert(object !== null && type(object) === 'object');
  return Object.keys(object).sort().map(key => {
    assert.match(key, /^[A-Za-z][A-Za-z0-9_]*$/);
    return key + ':' + type(object[key]);
  }).join(',');
};
const sample = (object, key) => {
  const value = object[key];
  if (Array.isArray(value)) {
    if (!value.length) return 'empty';
    const structures = new Set(value.map(x => type(x) === 'object' ? shape(x) : type(x)));
    return [...structures].sort().join("/");
  }
  return shape(value);
};
const json = async (response, status) => {
  assert.equal(response.status, status);
  assert.match(response.headers.get('content-type'), /^application\/json(?:;|$)/);
  assert.equal(response.headers.get('cache-control'), 'no-store');
  assert.equal(response.headers.get('x-content-type-options'), 'nosniff');
  const data = await response.json();
  assert.equal(type(data), 'object');
  return data;
};
const collect = (category, keys) => keys.forEach(key => rows.push([category, key]));
const observeShape = (profile, object) => formats.push([profile, shape(object)]);
// These are shapes of explicitly selected, small synthetic rows, not
// population-size summaries. Fixed array positions matter: a queue row
// with renewal time must not be confused with the older two-cell row.
const nestedShape = (value, depth=0) => {
  assert(depth <= 6);
  if (Array.isArray(value)) {
    assert(value.length <= 8);
    return '[' + value.map(item => nestedShape(item, depth + 1)).join(',') + ']';
  }
  assert(['string', 'number', 'boolean', 'null'].includes(type(value)));
  if (typeof value === 'number') assert(Number.isFinite(value));
  return type(value);
};
const observeNested = (profile, field, value) =>
  nestedFormats.push([profile, field, nestedShape(value)]);


const hashBytes = bytes => createHash('sha256').update(bytes).digest('hex');
const interruptedCompaction = async (worldClass, phase) => {
  const subject = new worldClass(4, 7341);
  const former = subject.serialize();
  subject.setPlayer(123,456);
  const later = subject.serialize();
  const basePath = phase + '.json';
  const store = await openPersistence(basePath, {
    compactAfter:1,
    onPhase: observed => { if (observed === phase) throw Error('catalog synthetic interruption'); },
  });
  assert.equal((await store.save(former)).mode, 'checkpoint');
  await assert.rejects(store.save(later), /catalog synthetic interruption/);
  const rawBase = await readFile(basePath);
  const rawJournal = await readFile(basePath + '.journal');
  const rawIntent = await readFile(basePath + '.compact');
  const intent = JSON.parse(rawIntent);
  assert.match(intent.journal, /^[a-f0-9]{64}$/);
  assert.equal(intent.previous, hashBytes(JSON.stringify(former)));
  assert.equal(intent.next, hashBytes(JSON.stringify(later)));
  assert.notEqual(intent.previous, intent.next);
  return {basePath, rawBase, rawJournal, rawIntent, intent, later};
};


try {
  assert.deepEqual([...Object.keys(safeReads).map(suffix), ...posts].sort(), routes);
  for (const [name, [query, badQuery, nested]] of Object.entries(safeReads)) {
    const route = suffix(name);
    const body = await json(await request(route + query), 200);
    const queries = names([...staticReads.get(route).matchAll(/url\.searchParams\.get\('([a-z]+)'\)/g)]
      .map(match => match[1]));
    let success = shape(body);
    for (const key of nested ? nested.split(',') : []) success += '|' + key + '=' + sample(body, key);
    let evidence = 'live-200';
    if (badQuery) {
      const bad = await json(await request(route + badQuery), 400);
      assert.equal(typeof bad.error, 'string');
      evidence += '|400=' + shape(bad);
    }
    if (name === 'schema') {
      assert.equal(body.version, 1);
      assert.equal(body.idempotency.requiresPersistence, true);
      assert.equal(body.idempotency.header, 'Idempotency-Key');
      assert(body.idempotency.commands.every(command => body.commands.includes(command)));
      collect('command', body.commands);
      collect('durable_command', body.idempotency.commands);
      const commandSource = staticReads.get('/api/v1/command');
      assert.match(commandSource, /const response=\{ok:true,result,tick:world\.tickCount,time:world\.time\}/);
      const dispatch = [...commandSource
        .matchAll(/case '([A-Za-z]+)':([\s\S]*?)(?=case '|\n    }\n    const response=)/g)];
      assert.deepEqual(dispatch.map(row => row[1]).sort(), [...body.commands].sort());
      for (const [, command, branch] of dispatch) {
        const members = names(['type', ...[...branch.matchAll(/\bmsg\.([A-Za-z]+)\b/g)]
          .map(match => match[1])]);
        contracts.push(['command', command, members,
          command === 'pause' ? 'ok:boolean,result:boolean,tick:number,time:number' :
            'ok:boolean,result:command-result,tick:number,time:number',
          command === 'pause' ? 'live-synthetic' :
            body.idempotency.commands.includes(command) ? 'schema-durable-not-executed' : 'schema-not-executed']);
      }
    }
    if (name === 'snapshot') assert.equal(body.agents.ids.length, 2);
    if (name === 'render') assert.equal(body.entities.length, 2);
    if (name === 'admissions') assert.equal(body.threshold, 12);
    if (name === 'render-stream') {
      assert.equal(body.full.entities.length, 3);
      const next = await json(await request(route + '?limit=4&base=' + body.full.revision), 200);
      assert.equal(next.baseRevision, body.full.revision);
      assert(next.revision > next.baseRevision);
      assert.deepEqual(next.upsert, []);
      assert.deepEqual(next.remove, []);
      assert.deepEqual(next.order, body.full.entities.map(item => item.id));
      success += '|full=' + shape(body.full) + '|delta=' + shape(next);
      evidence += '|live-delta';
    }
    contracts.push(['http', 'GET ' + route, queries, success, evidence]);
    collect('http', [`GET ${route}`]);
  }
  const rejected = new Map();
  for (const route of posts) {
    const body = await json(await request(route, { method: 'POST' }), 401);
    assert.equal(typeof body.error, 'string');
    rejected.set(route, 'live-200|401=' + shape(body));
    collect('http', [`POST ${route}`]);
  }
  const save = async mode => {
    const response = await request('/api/v1/save', { method: 'POST', headers: auth });
    const data = await json(response, 200);
    assert.equal(data.mode, mode);
    assert.equal(data.persisted, true);
    assert(data.bytes > 0);
    return shape(data);
  };
  const saveShape = await save('checkpoint');
  const checkpoint = async () => JSON.parse(await readFile('synthetic.json', 'utf8'));
  const central = await checkpoint();
  assert.equal(central.v, 3);
  assert(!Object.hasOwn(central, 'extraMarketAccounts'));
  const world = service.world();
  const bare = world.serialize();
  assert(!Object.hasOwn(bare, 'commandReceipts'));
  observeShape('world-v3-bare', bare);
  const larger = new world.constructor(7, 7341).serialize();
  const widths = shapeSample => Object.keys(shapeSample.arrays).sort().map(key => {
    const cells = shapeSample.arrays[key], residents = shapeSample.capacity;
    assert(Number.isSafeInteger(residents) && residents > 0);
    assert(cells.length > 0 && cells.length % residents === 0);
    assert(cells.every(Number.isFinite));
    return key + ':number-x' + (cells.length / residents);
  }).join(',');
  assert.equal(widths(bare), widths(larger));
  formats.push(['world-v3-column-widths', widths(bare)]);
  const oldest = {...bare, v:1, arrays:Object.fromEntries(
    'x y goalX goalY health energy hunger jobs state agentIds wallet'.split(' ').map(key => [key, bare.arrays[key]])
  )};
  const restoredOldest = world.constructor.deserialize(oldest).serialize();
  assert.equal(restoredOldest.v, 3);
  assert.deepEqual(restoredOldest.arrays.agentIds, oldest.arrays.agentIds);
  assert(restoredOldest.arrays.lastUpdate.every(clock => clock === oldest.time));
  assert(restoredOldest.arrays.nextDecision.every(clock => clock === oldest.time));
  const incompleteOldest = {...oldest, arrays:{...oldest.arrays}};
  delete incompleteOldest.arrays.wallet;
  assert.throws(() => world.constructor.deserialize(incompleteOldest));
  observeShape('reader-v1-bounded-input', oldest);
  formats.push(['reader-v1-column-widths', widths(oldest)]);
  const earlySocial = {...oldest, v:2, arrays:{...oldest.arrays}};
  for (const key of 'homeX homeY social activity nextDecision lastUpdate employer hungerAcc energyAcc socialAcc'.split(' ')) {
    earlySocial.arrays[key] = [...bare.arrays[key]];
  }
  earlySocial.arrays.homeX[0] = 217;
  earlySocial.arrays.lastUpdate[0] = earlySocial.time - 1;
  const restoredSocial = world.constructor.deserialize(earlySocial).serialize();
  assert.equal(restoredSocial.v, 3);
  assert.deepEqual(restoredSocial.arrays.homeX, earlySocial.arrays.homeX);
  assert.deepEqual(restoredSocial.arrays.lastUpdate, earlySocial.arrays.lastUpdate);
  assert(restoredSocial.arrays.routeCount.every(value => value === 0));
  const incompleteSocial = {...earlySocial, arrays:{...earlySocial.arrays}};
  delete incompleteSocial.arrays.employer;
  assert.throws(() => world.constructor.deserialize(incompleteSocial));
  observeShape('reader-v2-bounded-input', earlySocial);
  formats.push(['reader-v2-column-widths', widths(earlySocial)]);
  collect('world_v3_field', Object.keys(bare));
  collect('world_v3_column', Object.keys(bare.arrays));
  assert(Object.values(bare.arrays).every(column =>
    Array.isArray(column) && column.length >= 4 && column.every(Number.isFinite)));
  world.openMarketAccount('market-east');
  const regional = world.serialize();
  observeShape('world-v3-regional', regional);
  observeShape('backend-v3-checkpoint', central);
  assert(Object.hasOwn(regional, 'extraMarketAccounts'));
  collect('world_v3_field', Object.keys(regional).filter(key => !Object.hasOwn(bare, key)));
  collect('backend_checkpoint_field', Object.keys(central).filter(key => !Object.hasOwn(bare, key)));
  const response = await request('/api/v1/command', {
    method: 'POST', headers: { ...auth, 'content-type': 'application/json' },
    body: JSON.stringify({ type: 'pause' })
  });
  const paused = await json(response, 200);
  assert.equal(paused.ok, true);
  assert.equal(paused.result, true);
  assert.equal(paused.tick, 0);
  assert.equal((await save('delta')), saveShape);
  contracts.push(['http', 'POST /api/v1/save', '-', saveShape,
    rejected.get('/api/v1/save') + '|live-checkpoint-and-delta']);
  contracts.push(['http', 'POST /api/v1/command', 'type,dispatch-members', shape(paused),
    rejected.get('/api/v1/command') + '|live-synthetic-pause']);
  const journal = (await readFile('synthetic.json.journal', 'utf8')).trimEnd();
  assert(!journal.includes('\n'));
  const entry = JSON.parse(journal);
  assert.equal(entry.seq, 1);
  assert.equal(entry.delta.fields.paused, true);
  observeShape('journal-entry', entry);
  observeShape('journal-pause-delta', entry.delta);
  observeShape('journal-pause-fields', entry.delta.fields);
  collect('journal_entry_field', Object.keys(entry));
  collect('journal_delta_field', Object.keys(entry.delta));
  const syntheticColumn = world.hunger;
  syntheticColumn[1] = syntheticColumn[1] === 68 ? 67 : 68;
  assert.equal((await service.save()).mode, 'delta');
  // An all-resident update selects the complete-array variant rather than pairs.
  world.wallet.fill(77);
  assert.equal((await service.save()).mode, 'delta');
  const records = (await readFile('synthetic.json.journal', 'utf8')).trimEnd().split('\n').map(JSON.parse);
  assert.deepEqual(records.map(record => record.seq), [1, 2, 3]);
  assert.equal(records[1].prev, records[0].hash);
  assert.equal(records[2].prev, records[1].hash);
  assert.deepEqual(records[1].delta.arrays.hunger, {changes:[1, syntheticColumn[1]]});
  assert.deepEqual(records[2].delta.arrays.wallet, {full:[77, 77, 77, 77]});
  observeShape('journal-sparse-array-representation', records[1].delta.arrays.hunger);
  observeShape('journal-full-array-representation', records[2].delta.arrays.wallet);
  observeNested('journal-sparse-array-representation', 'changes', records[1].delta.arrays.hunger.changes);
  observeNested('journal-full-array-representation', 'full', records[2].delta.arrays.wallet.full);
  // The format inventory describes a replay chain, not two import formats.
  // Read an exact copy using the archived reader, never changing the source.
  const journalCopyBase = await readFile('synthetic.json');
  const journalCopyDeltas = await readFile('synthetic.json.journal');
  await writeFile('reopen-sparse-full.json', journalCopyBase, {flag:'wx'});
  await writeFile('reopen-sparse-full.json.journal', journalCopyDeltas, {flag:'wx'});
  const journalCopy = await openPersistence('reopen-sparse-full.json');
  assert.deepEqual(journalCopy.state.arrays.hunger, Array.from(world.hunger));
  assert.deepEqual(journalCopy.state.arrays.wallet, Array.from(world.wallet));
  assert.equal(journalCopy.state.paused, true);
  assert.deepEqual(await readFile('reopen-sparse-full.json'), journalCopyBase);
  assert.deepEqual(await readFile('reopen-sparse-full.json.journal'), journalCopyDeltas);
  assert.deepEqual(await readFile('synthetic.json'), journalCopyBase);
  assert.deepEqual(await readFile('synthetic.json.journal'), journalCopyDeltas);
  // Exercise old neutral control contracts without promising a native HTTP
  // match. Frozen clock and private synthetic data keep observations exact.
  const submitControl = async (control, status=200) => json(await request('/api/v1/command', {
    method: 'POST', headers: { ...auth, 'content-type': 'application/json' },
    body: JSON.stringify(control)
  }), status);
  const markControl = (name, success, failure, label) => {
    const row = contracts.find(row => row[0] === 'command' && row[1] === name);
    assert(row && row[4] === 'schema-not-executed');
    row[3] = shape(success);
    row[4] = 'live-synthetic|400=' + shape(failure) + '|' + label;
  };
  const stationary = { tick: world.tickCount, time: world.time };
  let speed;
  for (const value of [0.25, 8, 0.75]) {
    const before = world.serialize();
    speed = await submitControl({type:'speed', value});
    assert.deepEqual(speed, {ok:true, result:true, ...stationary});
    assert.equal(world.speed, value);
    assert.deepEqual(world.serialize(), {...before, speed:value});
  }
  const exactFiles = async name => Promise.all([name, name + '.journal'].map(path => readFile(path)));
  const frozen = await exactFiles('synthetic.json');
  const speedState = world.serialize();
  let badSpeed;
  for (const value of [0.249, 8.001, '0.75', null]) {
    badSpeed = await submitControl({type:'speed', value}, 400);
    assert.equal(badSpeed.ok, false);
    assert.equal(typeof badSpeed.error, 'string');
    assert.deepEqual(world.serialize(), speedState);
    assert.deepEqual(await exactFiles('synthetic.json'), frozen);
  }
  markControl('speed', speed, badSpeed, 'bounded-fractional-control');
  const beforeRoad = world.serialize();
  const closed = await submitControl({type:'road', a:0, b:1, closed:true});
  assert.deepEqual(closed, {ok:true, result:true, ...stationary});
  const afterRoad = world.serialize();
  assert.equal(afterRoad.closedRoads.length, beforeRoad.closedRoads.length + 1);
  assert.equal(afterRoad.causalSeq, beforeRoad.causalSeq + 1);
  const alreadyClosed = await submitControl({type:'road', a:1, b:0, closed:true});
  assert.deepEqual(alreadyClosed, {ok:true, result:false, ...stationary});
  assert.deepEqual(world.serialize(), afterRoad);
  let badRoad;
  for (const control of [{a:0,b:0,closed:true}, {a:0,b:1,closed:'true'}]) {
    badRoad = await submitControl({type:'road',...control}, 400);
    assert.equal(badRoad.ok, false);
    assert.equal(typeof badRoad.error, 'string');
    assert.deepEqual(world.serialize(), afterRoad);
    assert.deepEqual(await exactFiles('synthetic.json'), frozen);
  }
  markControl('road', closed, badRoad, 'repeat-unchanged');
  const markNoopControl = (name, success, label) => {
    const row = contracts.find(row => row[0] === 'command' && row[1] === name);
    assert(row && row[4] === 'schema-not-executed');
    row[3] = shape(success);
    row[4] = 'live-synthetic|' + label;
  };
  // Observe the legacy wrapper's successful no-op separately from validation.
  const beforePlayer = world.serialize();
  const moved = await submitControl({type:'player', x:-1, y:7});
  assert.deepEqual(moved, {ok:true, result:true, ...stationary});
  assert.deepEqual(world.serialize(), {...beforePlayer, playerX:0, playerY:7});
  const playerState = world.serialize();
  const invalidPlayer = await submitControl({type:'player', x:'6', y:4});
  assert.deepEqual(invalidPlayer, moved);
  assert.deepEqual(world.serialize(), playerState);
  assert.deepEqual(await exactFiles('synthetic.json'), frozen);
  markNoopControl('player', moved, 'clamp-coordinate|invalid-noop-200');
  // Restore the archived observer before the separate speed/road replay.
  await submitControl({type:'player', x:beforePlayer.playerX, y:beforePlayer.playerY});
  assert.deepEqual(world.serialize(), afterRoad);
  observeNested('default-v3', 'householdTrust', bare.householdTrust);
  observeNested('closed-road-v3', 'closedRoads', afterRoad.closedRoads);
  // Only test serializer/deserializer structure, not runtime queue order.
  // Time and occupant placements in this synthetic input are not user data.
  const queuedV3 = {...bare, time:2,
    capacityOverrides:[['clinic',1]],
    admissionWaiting:[['clinic',[[0,0],[1,0,1]]]],
    serviceWaiting:[[2,1]]};
  const reserialized = world.constructor.deserialize(queuedV3).serialize();
  for (const field of ['capacityOverrides','admissionWaiting','serviceWaiting']) {
    assert.deepEqual(reserialized[field], queuedV3[field]);
    observeNested('queued-v3', field, reserialized[field]);
  }
  for (const patch of [
    {admissionWaiting:[['clinic',[[0,1,0]]]]},
    {admissionWaiting:[['clinic',[[0,0],[0,1]]]]},
    {serviceWaiting:[[2,1],[2,2]]},
    {capacityOverrides:[['clinic',1],['clinic',2]]},
  ]) assert.throws(() => world.constructor.deserialize({...queuedV3,...patch}));

  // The commands are not durable by themselves. Capture both in the
  // explicit save's next delta, then reopen only a copy of the exact pair.
  assert.deepEqual(await exactFiles('synthetic.json'), frozen);
  assert.equal((await service.save()).mode, 'delta');
  const written = await exactFiles('synthetic.json');
  assert.deepEqual(written[0], frozen[0]);
  const retained = written[1].toString('utf8').trimEnd().split('\n').map(JSON.parse);
  const controlDelta = retained.at(-1);
  assert.equal(controlDelta.seq, 4);
  assert.equal(controlDelta.prev, records.at(-1).hash);
  assert.equal(controlDelta.delta.fields.speed, 0.75);
  assert.deepEqual(controlDelta.delta.fields.closedRoads, afterRoad.closedRoads);
  const path = 'control-reopen-copy.json';
  await writeFile(path, written[0], {flag:'wx', mode:0o600});
  await writeFile(path + '.journal', written[1], {flag:'wx', mode:0o600});
  const reopened = await createSimulationBackend({
    count:4, seed:7341, port:0, savePath:path, startClock:false,
  });
  try {
    assert.deepEqual(reopened.world().serialize(), afterRoad);
    assert.deepEqual(await exactFiles(path), written);
    assert.deepEqual(await exactFiles('synthetic.json'), written);
  } finally {
    await reopened.close();
  }
  observeShape('archived-neutral-control-reopen', {
    noWriteBeforeSave: true, exactCopiedState: true, originalsUnchanged: true,
  });




  // Weather's success envelope is not a promise that an arbitrary value applied.
  const beforeWeather = world.serialize();
  assert.notEqual(beforeWeather.weather, 'pluie');
  const weather = await submitControl({type:'weather', value:'pluie'});
  assert.deepEqual(weather, {ok:true, result:true, ...stationary});
  const weatherState = world.serialize();
  assert.equal(weatherState.weather, 'pluie');
  assert.deepEqual(await submitControl({type:'weather', value:'invalid-weather'}), weather);
  assert.deepEqual(world.serialize(), weatherState);
  assert.deepEqual(await exactFiles('synthetic.json'), written);
  markNoopControl('weather', weather, 'known-label-applied|invalid-noop-200');

  // A positive override and its reset are occupancy operations here.
  // A zero limit can also close workplaces; do not infer domain equivalence.
  const beforeCapacity = world.serialize();
  assert(!beforeCapacity.capacityOverrides.some(([id]) => id === 'clinic'));
  const defaultClinic = world.buildingOccupancy().find(row => row.id === 'clinic').capacity;
  assert.notEqual(defaultClinic, 1);
  const capacitySet = await submitControl({type:'buildingCapacity', id:'clinic', value:1});
  assert.deepEqual(capacitySet, {ok:true, result:true, ...stationary});
  const capacityState = world.serialize();
  assert.deepEqual(capacityState, {...beforeCapacity,
    capacityOverrides:[...beforeCapacity.capacityOverrides, ['clinic', 1]]});
  assert.equal(world.buildingOccupancy().find(row => row.id === 'clinic').capacity, 1);
  let invalidCapacity;
  for (const control of [{id:'clinic', value:-1}, {id:'clinic'}, {id:'unknown', value:1}]) {
    invalidCapacity = await submitControl({type:'buildingCapacity', ...control}, 400);
    assert.equal(invalidCapacity.ok, false);
    assert.equal(typeof invalidCapacity.error, 'string');
    assert.deepEqual(world.serialize(), capacityState);
  }
  const capacityReset = await submitControl({type:'buildingCapacity', id:'clinic', value:null});
  assert.deepEqual(capacityReset, capacitySet);
  assert.deepEqual(world.serialize(), beforeCapacity);
  assert.equal(world.buildingOccupancy().find(row => row.id === 'clinic').capacity, defaultClinic);
  assert.deepEqual(await exactFiles('synthetic.json'), written);
  markControl('buildingCapacity', capacitySet, invalidCapacity, 'positive-override|null-resets');

  const firstCut = await interruptedCompaction(world.constructor, 'intent-synced');
  assert.equal(hashBytes(firstCut.rawBase), firstCut.intent.previous);
  assert(firstCut.rawJournal.length > 0);
  assert.equal(hashBytes(firstCut.rawJournal), firstCut.intent.journal);
  observeShape('compaction-intent-before-checkpoint', firstCut.intent);

  const publishedCut = await interruptedCompaction(world.constructor, 'checkpoint-synced');
  assert.equal(hashBytes(publishedCut.rawBase), publishedCut.intent.next);
  assert.equal(hashBytes(publishedCut.rawJournal), publishedCut.intent.journal);
  assert(publishedCut.rawJournal.length > 0);
  observeShape('compaction-intent-after-checkpoint', publishedCut.intent);
  const clearedCut = await interruptedCompaction(world.constructor, 'journal-cleared');
  assert.equal(hashBytes(clearedCut.rawBase), clearedCut.intent.next);
  assert.equal(clearedCut.rawJournal.length, 0);
  assert.notEqual(hashBytes(clearedCut.rawJournal), clearedCut.intent.journal);
  observeShape('compaction-intent-after-journal-clear', clearedCut.intent);

  const materialize = async (path, cut, journalOverride) => {
    await writeFile(path, cut.rawBase, {flag:'wx'});
    await writeFile(path + '.journal', journalOverride ?? cut.rawJournal, {flag:'wx'});
    await writeFile(path + '.compact', cut.rawIntent, {flag:'wx'});
  };
  for (const cut of [firstCut, publishedCut, clearedCut]) {
    const copy = 'restore-copy-' + cut.basePath;
    await materialize(copy, cut);
    const reopened = await openPersistence(copy);
    assert.deepEqual(reopened.state, cut.later);
    await assert.rejects(readFile(copy + '.compact'), {code:'ENOENT'});
    const survivingJournal = await readFile(copy + '.journal');
    assert.deepEqual(survivingJournal, cut === firstCut ? firstCut.rawJournal : Buffer.alloc(0));
    assert.deepEqual(await readFile(cut.basePath), cut.rawBase);
    assert.deepEqual(await readFile(cut.basePath + '.journal'), cut.rawJournal);
    assert.deepEqual(await readFile(cut.basePath + '.compact'), cut.rawIntent);
  }
  const rejectedCopy = 'restore-copy-invalid.json';
  const corrupt = Buffer.concat([firstCut.rawJournal, Buffer.from('\n')]);
  await materialize(rejectedCopy, firstCut, corrupt);
  await assert.rejects(openPersistence(rejectedCopy), /Compaction incohérente/);
  assert.deepEqual(await readFile(rejectedCopy + '.journal'), corrupt);
  assert.deepEqual(await readFile(rejectedCopy + '.compact'), firstCut.rawIntent);
  observeShape('archived-compaction-copy-recovery', {
    originalsUnchanged: true, threeCopyStatesEqual: true, wrongJournalRefused: true,
  });
} finally {
  await service.close();
}
process.stdout.write(JSON.stringify({ rows, contracts, formats, nestedFormats }));
"""


def catalog(path):
    with path.open(encoding="utf-8", newline="") as stream:
        reader = csv.reader(stream, delimiter="\t")
        if next(reader, None) != ["category", "name", "disposition", "decision"]:
            raise ValueError("invalid catalog header")
        rows = {}
        for row in reader:
            if len(row) != 4:
                raise ValueError(f"invalid catalog row {reader.line_num}")
            category, name, disposition, decision = row
            if (not re.fullmatch(r"[a-z0-9_]+", category)
                    or not re.fullmatch(r"[A-Za-z0-9_ /-]+", name)
                    or disposition not in {"projected", "different", "unsupported"}
                    or not decision.strip()):
                raise ValueError(f"invalid decision at catalog row {reader.line_num}")
            if (category, name) in rows:
                raise ValueError(f"duplicate catalog row {reader.line_num}")
            rows[category, name] = disposition
        return rows


def contract_matrix(path):
    with path.open(encoding="utf-8", newline="") as stream:
        text = stream.read(65_537)
        if len(text) > 65_536:
            raise ValueError("legacy HTTP contract matrix exceeds its read bound")
        reader = csv.reader(io.StringIO(text, newline=""), delimiter="\t")
        if next(reader, None) != ["category", "name", "disposition", "request", "response", "evidence"]:
            raise ValueError("invalid legacy HTTP contract header")
        rows = {}
        for row in reader:
            if len(row) != 6:
                raise ValueError(f"invalid legacy HTTP contract row {reader.line_num}")
            category, name, disposition, request, response, evidence = row
            if (category not in {"http", "command"}
                    or not re.fullmatch(r"[A-Za-z0-9_ /-]{1,60}", name)
                    or disposition not in {"different", "unsupported"}
                    or any(not re.fullmatch(r"[A-Za-z0-9_,:|=/-]{1,2500}", text)
                           for text in (request, response, evidence))
                    or (category, name) in rows):
                raise ValueError(f"invalid legacy HTTP contract row {reader.line_num}")
            rows[category, name] = (disposition, request, response, evidence)
        return rows


def format_matrix(path):
    with path.open(encoding="ascii", newline="") as stream:
        text = stream.read(16385)
    if len(text) > 16384:
        raise ValueError("legacy format matrix exceeds its read bound")
    reader = csv.reader(io.StringIO(text, newline=""), delimiter="\t")
    if next(reader, None) != ["profile", "members"]:
        raise ValueError("invalid legacy format matrix header")
    rows = {}
    for row in reader:
        if len(row) != 2:
            raise ValueError(f"invalid legacy format row {reader.line_num}")
        profile, members = row
        names = []
        for field in members.split(","):
            key, sep, kind = field.partition(":")
            if (not sep or not re.fullmatch(r"[A-Za-z][A-Za-z0-9_]{0,80}", key)
                    or not re.fullmatch(
                        r"number-x(?:[1-9]|[1-9][0-9])" if profile.endswith("-column-widths")
                        else r"array|boolean|null|number|object|string", kind)):
                raise ValueError(f"invalid legacy format row {reader.line_num}")
            names.append(key)
        if (names != sorted(set(names)) or profile in rows
                or not re.fullmatch(r"[a-z][a-z0-9-]{0,60}", profile)):
            raise ValueError(f"invalid legacy format row {reader.line_num}")
        rows[profile] = members
    return rows


def format_decisions(path):
    with path.open(encoding="ascii", newline="") as stream:
        text = stream.read(16385)
    if len(text) > 16384:
        raise ValueError("legacy format decisions exceed their read bound")
    reader = csv.reader(io.StringIO(text, newline=""), delimiter="\t")
    if next(reader, None) != ["profile", "disposition", "receiving_boundary", "decision"]:
        raise ValueError("invalid legacy format decision header")
    rows = {}
    for row in reader:
        if len(row) != 4:
            raise ValueError(f"invalid legacy format decision row {reader.line_num}")
        profile, disposition, boundary, reason = row
        if (not re.fullmatch(r"[a-z][a-z0-9-]{0,60}", profile)
                or profile in rows
                or boundary not in RECEIVING_BOUNDARIES.get(disposition, set())
                or not re.fullmatch(r"[ -~]{16,220}", reason)
                or reason != reason.strip()):
            raise ValueError(f"invalid legacy format decision row {reader.line_num}")
        rows[profile] = disposition
    return rows


def nested_matrix(path):
    with path.open("rb") as stream:
        raw = stream.read(4097)
    if len(raw) > 4096:
        raise ValueError("nested matrix exceeds its read bound")
    reader = csv.reader(io.StringIO(raw.decode("ascii")), delimiter="\t")
    if next(reader, None) != ["profile", "field", "sample_shape", "receiving_boundary"]:
        raise ValueError("invalid legacy nested format header")
    rows = {}
    for row in reader:
        if len(row) != 4:
            raise ValueError("invalid legacy nested format row")
        profile, field, shape, boundary = row
        key = (profile, field)
        if (len(rows) >= 24 or key in rows or not re.fullmatch(r"[a-z0-9-]{1,48}", profile)
                or not re.fullmatch(r"[A-Za-z][A-Za-z0-9]{0,47}", field)
                or not re.fullmatch(r"(?:[\[\],]|number|string|boolean|null){1,96}", shape)
                or NESTED_BOUNDARIES.get(key) != boundary):
            raise ValueError("invalid legacy nested format row")
        rows[key] = (shape, boundary)
    if not rows:
        raise ValueError("empty legacy nested format matrix")
    return rows


def observe(path, node):
    with path.open("rb") as stream:
        data = stream.read(MAX_ARCHIVE_BYTES + 1)
    if len(data) > MAX_ARCHIVE_BYTES or hashlib.sha256(data).hexdigest() != REFERENCE:
        raise ValueError("archive does not match pinned v0.4.126 SHA-256")
    with zipfile.ZipFile(io.BytesIO(data)) as archive, tempfile.TemporaryDirectory(
        prefix="simumonde-legacy-interface-"
    ) as directory:
        extracted = set()
        for member in archive.infolist():
            if not member.filename.startswith(PREFIX):
                continue
            relative = member.filename[len(PREFIX):]
            if not re.fullmatch(r"(?:src|outils)/[a-z][a-z0-9-]*\.mjs", relative):
                continue
            if relative in extracted or member.file_size > 256 * 1024:
                raise ValueError("invalid historical module inventory")
            extracted.add(relative)
            target = Path(directory, relative)
            target.parent.mkdir(exist_ok=True)
            target.write_bytes(archive.read(member))
        node_path = Path(node)
        if node_path.parent != Path(".") or node.startswith("."):
            node = str(node_path.resolve())
        result = subprocess.run(
            [node, "--input-type=module", "-e", NODE], cwd=directory,
            capture_output=True, timeout=20, check=False,
            env={key: value for key, value in os.environ.items()
                 if not key.upper().startswith("NODE_")},
        )
        if result.returncode or len(result.stdout) > 32768:
            raise ValueError("historical runtime probe failed (Node.js 24 and loopback required)")
        report = json.loads(result.stdout)
        rows = [tuple(row) for row in report["rows"]]
        if len(set(rows)) != len(rows):
            raise ValueError("historical runtime reported duplicate inventory keys")
        return set(rows), report["contracts"], report["formats"], report["nestedFormats"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--catalog", type=Path, default=CATALOG)
    parser.add_argument("--contracts", type=Path, default=CONTRACTS)
    parser.add_argument("--formats", type=Path, default=FORMATS)
    parser.add_argument("--format-decisions", type=Path, default=DECISIONS)
    parser.add_argument("--nested-formats", type=Path, default=NESTED)
    parser.add_argument("--observe-format-shapes", action="store_true",
                        help="include historical format names and types, never values")
    parser.add_argument("--node", default="node", help="Node.js 24 executable")
    args = parser.parse_args()
    try:
        expected = catalog(args.catalog)
        matrix = contract_matrix(args.contracts)
        format_expectation = format_matrix(args.formats)
        decisions = format_decisions(args.format_decisions)
        nested_expectation = nested_matrix(args.nested_formats)
        observed, contracts, formats, nested = observe(args.archive, args.node)
        live_nested = {(profile, field): signature for profile, field, signature in nested}
        if len(live_nested) != len(nested):
            raise ValueError("historical runtime probe has duplicate nested evidence")
        changed_nested = sorted(key for key in nested_expectation.keys() | live_nested.keys()
                                if key not in nested_expectation or key not in live_nested
                                or nested_expectation[key][0] != live_nested[key])
        if changed_nested:
            print(json.dumps({"nested_format_drift": changed_nested}), file=sys.stderr)
            return 2

        missing = sorted(observed - expected.keys())
        extra = sorted(expected.keys() - observed)
        if missing or extra:
            print(json.dumps({"missing_decisions": missing, "unobserved_decisions": extra}),
                  file=sys.stderr)
            return 2
        live = {(category, name): tuple(details) for category, name, *details in contracts}
        required = {key for key in expected if key[0] in {"http", "command"}}
        if len(live) != len(contracts) or live.keys() != required:
            raise ValueError("historical runtime probe has incomplete or duplicate HTTP evidence")
        contract_drift = sorted(key for key in required | matrix.keys()
                                if key not in live or key not in matrix
                                or matrix[key] != (expected[key], *live[key]))
        if contract_drift:
            print(json.dumps({"contract_drift": contract_drift}), file=sys.stderr)
            return 2
        live_formats = dict(formats)
        if len(live_formats) != len(formats):
            raise ValueError("historical runtime probe has duplicate format evidence")
        changed_formats = sorted(key for key in format_expectation.keys() | live_formats.keys()
                                 if format_expectation.get(key) != live_formats.get(key))
        if changed_formats:
            print(json.dumps({"format_drift": changed_formats}), file=sys.stderr)
            return 2
        missing = sorted(live_formats.keys() - decisions.keys())
        extra = sorted(decisions.keys() - live_formats.keys())
        if missing or extra:
            print(json.dumps({"missing_format_decisions": missing,
                              "unobserved_format_decisions": extra}), file=sys.stderr)
            return 2
        dispositions = {name: sum(mode == name for mode in decisions.values())
                        for name in sorted(RECEIVING_BOUNDARIES)}
        counts = {category: sum(1 for c, _ in observed if c == category)
                  for category in sorted({c for c, _ in observed})}
        live_commands = sum(1 for (category, _), details in live.items()
                            if category == "command" and details[-1].split("|", 1)[0] == "live-synthetic")
        report = {"status": "catalog_matches", "reference": "v0.4.126",
                          "counts": counts,
                          "contracts": {"http": counts["http"], "commands": counts["command"],
                                        "live_commands": live_commands},
                          "format_decisions": dispositions,
                          "nested_format_checks": len(live_nested),
                          "rust_behavior_verified": False,
                          "v1_scope_approved": False}
        if args.observe_format_shapes:
            report["observed_format_shapes"] = live_formats
            report["observed_nested_format_shapes"] = [
                [profile, field, live_nested[(profile, field)], nested_expectation[(profile, field)][1]]
                for profile, field in sorted(live_nested)
            ]
        print(json.dumps(report, sort_keys=True))
        return 0
    except (OSError, ValueError, subprocess.TimeoutExpired, zipfile.BadZipFile) as error:
        print(f"legacy interface audit: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
