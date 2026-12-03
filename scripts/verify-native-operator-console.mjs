#!/usr/bin/env node
// Run the actual operator page in Chromium. The debugger is test-only and loopback.
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const [browser, binDir, ...options] = process.argv.slice(2);
const withPaired = options.length === 1 && options[0] === '--paired-market';
if (!browser || !binDir || (options.length && !withPaired)) {
    console.error('Usage: node scripts/verify-native-operator-console.mjs <chromium> <bin-dir> [--paired-market]');
    process.exit(2);
}
const root = await mkdtemp(join(tmpdir(), 'simumonde-console-'));
const profile = join(root, 'profile');
const path = join(root, 'navigation');
const pairedPath = join(root, 'synthetic-paired-market.bin');
const downloads = join(root, 'downloads');
const exportedPath = join(downloads, 'simumonde-navigation.bin');
const suffix = process.platform === 'win32' ? '.exe' : '';
const executable = name => resolve(binDir, name + suffix);
const children = [];
let ws;

function start(exe, args) {
    const child = spawn(exe, args, {stdio: ['ignore', 'pipe', 'inherit']});
    const ended = once(child, 'close').catch(() => undefined);
    children.push([child, ended]);
    return child;
}

async function stop() {
    ws?.close();
    for (const [child, ended] of children.reverse()) {
        child.kill();
        await Promise.race([ended, delay(2500, undefined, {ref: false})]);
    }
    await rm(root, {recursive: true, force: true, maxRetries: 5});
}

async function until(fn, label) {
    for (const deadline = Date.now() + 7000; Date.now() < deadline;) {
        const value = await fn();
        if (value) return value;
        await delay(50);
    }
    throw Error('Timed out: ' + label);
}

try {
    execFileSync(executable('simumonde-mobility'),
        ['session-init', path, '--population', '250'], {timeout: 8000, stdio: 'ignore'});
    const before = await readFile(path);
    if (withPaired) {
        execFileSync(executable('simumonde-paired-market'),
            ['demo', pairedPath], {timeout: 8000, stdio: 'ignore'});
    }
    async function launchServer(source = path, allowFresh = false, port = '0') {
        const options = [source, port, '--population', '250', '--operator-console'];
        if (allowFresh) options.push('--allow-new-sessions');
        if (withPaired && source === path) options.push('--observe-paired-market', pairedPath);
        const child = start(executable('simumonde-navigation-http'), options);
        let address = '';
        child.stdout.setEncoding('ascii').on('data', chunk => { address += chunk; });
        const base = await until(() => /^127[.]0[.]0[.]1:[1-9][0-9]{0,4}\r?\n$/.test(address)
            && ('http://' + address.trim()), 'native readiness');
        return {child, base};
    }
    async function engineTiming(server) {
        const response = await fetch(server.base + '/timing', {signal: AbortSignal.timeout(3000)});
        assert.equal(response.status, 200);
        const timing = await response.json();
        assert.equal(timing.sample_limit, 128);
        return timing;
    }
    async function observerStatus(server) {
        const response = await fetch(server.base + '/observer', {signal: AbortSignal.timeout(3000)});
        assert.equal(response.status, 200);
        return response.json();
    }
    async function roadStatus(server) {
        const response = await fetch(server.base + '/route/1/2', {signal: AbortSignal.timeout(3000)});
        assert.equal(response.status, 200);
        return response.json();
    }
    const server = await launchServer(path, true);
    start(resolve(browser), ['--headless', '--disable-background-networking',
        '--no-first-run', '--no-default-browser-check', '--remote-debugging-address=127.0.0.1',
        '--remote-debugging-port=0', '--user-data-dir=' + profile, 'about:blank']);
    const port = await until(async () => {
        const contents = await readFile(join(profile, 'DevToolsActivePort'), 'ascii')
            .catch(error => { if (error.code !== 'ENOENT') throw error; });
        const candidate = contents?.split('\n')[0];
        return /^[1-9][0-9]{0,4}$/.test(candidate) && candidate;
    }, 'Chromium debugger readiness');
    const tabs = await (await fetch('http://127.0.0.1:' + port + '/json/list',
        {signal: AbortSignal.timeout(3000)})).json();
    const debuggerUrl = new URL(tabs.find(tab => tab.type === 'page').webSocketDebuggerUrl);
    assert.equal(debuggerUrl.origin, 'ws://127.0.0.1:' + port);
    ws = new WebSocket(debuggerUrl);
    await Promise.race([once(ws, 'open'), delay(5000, undefined, {ref: false}).then(() => {
        throw Error('Timed out opening the Chromium debugger');
    })]);
    let counter = 0;
    const pending = new Map();
    ws.addEventListener('message', event => {
        const message = JSON.parse(event.data);
        pending.get(message.id)?.(message);
    });
    async function cdp(method, params) {
        const id = ++counter;
        try {
            const response = await Promise.race([
                new Promise(resolve => {
                    pending.set(id, resolve);
                    ws.send(JSON.stringify({id, method, params}));
                }),
                delay(4000, undefined, {ref: false}).then(() => { throw Error('Debugger timeout'); }),
            ]);
            if (response.error) throw Error(response.error.message);
            return response.result;
        } finally {
            pending.delete(id);
        }
    }
    async function evalPage(expression) {
        const result = await cdp('Runtime.evaluate', {expression, returnByValue: true});
        if (result.exceptionDetails) throw Error(result.exceptionDetails.text);
        return result.result.value;
    }
    const element = id => 'document.getElementById(' + JSON.stringify(id) + ')';
    const text = id => element(id) + '?.textContent';
    const expect = (predicate, label) => until(() => evalPage(predicate), label);
    const click = id => evalPage(element(id) + '.click()');
    await cdp('Page.navigate', {url: server.base + '/console'});
    await expect(text('population') + " === 'Agents 1 à 25 sur 250'", 'first page');
    assert.deepEqual(await readFile(path), before, 'loading the page must not write');
    if (withPaired) {
        const marketBefore = await readFile(pairedPath);
        await expect('!' + element('paired-market-section') + '.hidden && !'
            + element('paired-market-refresh') + '.disabled', 'paired economic observation is opt-in');
        await click('paired-market-refresh');
        await expect(text('paired-market-central') + ".includes('stock 3 · ventes 1 · séquence ') && "
            + text('paired-market-east') + ".includes('stock 5 · ventes 2 · séquence ')",
        'actual native paired stock and completed sales');
        const receipt = await fetch(server.base + '/paired-market-observe', {
            method: 'POST',
            headers: {Origin: server.base, 'Content-Type': 'application/vnd.simumonde.paired-market-observe'},
            body: 'published',
        });
        assert.equal(receipt.status, 200);
        const economic = await receipt.json();
        assert.equal(economic.last_period, '29100');
        assert.equal(await evalPage(text('paired-market-period')), economic.last_period + ' s');
        assert((await evalPage(text('paired-market-central'))).endsWith('séquence ' + economic.central.ledger_seq));
        assert((await evalPage(text('paired-market-east'))).endsWith('séquence ' + economic.east.ledger_seq));
        const corrupted = Buffer.from(marketBefore);
        corrupted[corrupted.length - 1] ^= 0x80;
        await writeFile(pairedPath, corrupted);
        try {
            await click('paired-market-refresh');
            await expect(text('paired-market-result') + ".includes('Aucun ancien chiffre affiché.') && "
                + element('paired-market-values') + '.hidden && ' + text('paired-market-east') + " === '—'",
            'invalid paired publication clears stale quantities');
            assert.deepEqual(await readFile(pairedPath), corrupted);
        } finally {
            await writeFile(pairedPath, marketBefore);
        }
        await click('paired-market-refresh');
        await expect(text('paired-market-east') + ".includes('stock 5 · ventes 2')", 'published paired reading returns');
        assert.deepEqual(await readFile(pairedPath), marketBefore);
        assert.deepEqual(await readFile(path), before, 'economic observation never writes navigation');
        assert.equal(await evalPage(text('tick')), '0');
    } else {
        assert(await evalPage(element('paired-market-section') + '.hidden'));
    }

    const graphResponse = await fetch(server.base + '/road-graph', {signal: AbortSignal.timeout(3000)});
    assert.equal(graphResponse.status, 200);
    const graph = await graphResponse.json();
    assert.deepEqual([graph.nodes.length, graph.edges.length, graph.nodes[1]], [14, 15, [700, 690]]);
    const topologyInDom = await evalPage(`({
        nodes: Array.from(document.querySelectorAll('#road-map [data-node]'), el =>
            [Number(el.getAttribute('cx')), Number(el.getAttribute('cy'))]),
        edges: Array.from(document.querySelectorAll('#road-map [data-edge]'), el => el.dataset.edge)
    })`);
    assert.deepEqual(topologyInDom.nodes, graph.nodes);
    assert.deepEqual(topologyInDom.edges, graph.edges.map(edge => edge.join('-')));
    const viewBox = element('road-map') + ".getAttribute('viewBox')";
    const initialView = await evalPage(viewBox);
    await evalPage(element('road-map') + ".scrollIntoView({block:'center', inline:'nearest'})");
    const nodeCenter = () => evalPage(`(() => {
        const r = document.querySelector('#road-map [data-node="1"]').getBoundingClientRect();
        return {x: r.left + r.width / 2, y: r.top + r.height / 2, width: r.width};
    })()`);
    const originalCenter = await nodeCenter();
    await click('map-zoom-in');
    assert(await evalPage(viewBox + ".split(' ')[2] < " + Number(initialView.split(' ')[2])));
    const {x, y, width} = await nodeCenter();
    assert(width > originalCenter.width);
    for (const type of ['mousePressed', 'mouseReleased']) {
        await cdp('Input.dispatchMouseEvent', {type, x, y, button: 'left', clickCount: 1});
    }
    await expect(text('map-inspection') + ".includes('Nœud 1 · X 700 · Y 690')", 'pointer reads real graph node');
    await click('map-zoom-out');
    assert.equal(await evalPage(viewBox), initialView, 'zoom reverses exactly');
    assert.deepEqual(await readFile(path), before, 'map inspection and zoom are read-only');
    assert.equal(await evalPage(text('engine-timing')), 'Aucun échantillon');
    await click('next');
    await expect(text('population') + " === 'Agents 26 à 50 sur 250'", 'next page');
    await click('prev');
    await expect(text('population') + " === 'Agents 1 à 25 sur 250'", 'return to first page');
    const initialAgent = await evalPage("document.querySelector('#agents td:nth-child(2)').textContent");
    await evalPage(element('speed') + ".value = '8'");
    await click('apply-speed');
    await expect(text('rate') + " === '×8' && !" + element('pause') + '.disabled', 'apply speed');
    await click('pause');
    await expect(text('state') + " === 'En pause' && !" + element('resume') + '.disabled', 'pause');
    assert(await evalPage(element('advance') + '.disabled'));
    assert.equal(await evalPage(text('tick')), '0');
    assert.equal((await engineTiming(server)).sample_count, 0);
    await click('resume');
    await expect(text('state') + " === 'En marche' && !" + element('advance') + '.disabled', 'resume');
    await click('advance');
    await expect(text('tick') + " === '1' && !" + element('advance') + '.disabled', 'advance');
    await expect(text('engine-timing') + ".includes('1/128 pas')", 'engine timing readback');
    const firstTiming = await engineTiming(server);
    assert.equal(firstTiming.sample_count, 1);
    assert(Number.isFinite(firstTiming.p95_ms) && firstTiming.p95_ms >= 0);
    assert.equal(firstTiming.p99_ms, firstTiming.p95_ms);
    const finalAgent = await evalPage("document.querySelector('#agents td:nth-child(2)').textContent");
    assert.notEqual(finalAgent, initialAgent);
    const after = await readFile(path);
    await cdp('Page.reload', {});
    await expect(text('tick') + " === '1' && " + text('rate') + " === '×8'", 'read persisted controls');
    assert.deepEqual(await readFile(path), after, 'reload must not write');
    assert.equal(await evalPage(text('weather-label')), 'clair');
    await evalPage(element('weather') + ".value = 'pluie'");
    await click('apply-weather');
    await expect(text('weather-label') + " === 'pluie' && !" + element('refresh') + '.disabled', 'rain');
    assert.equal(await evalPage(text('tick')), '1');
    assert.equal(await evalPage("document.querySelector('#agents td:nth-child(2)').textContent"), finalAgent);
    await expect(text('road-route') + " === '1→2' && " + text('road-closures') + " === 'Aucun'", 'initial road');
    await evalPage("document.querySelector('#road-map [data-node=\"1\"]').focus()");
    for (const type of ['keyDown', 'keyUp']) {
        await cdp('Input.dispatchKeyEvent', {type, key: 'Enter', code: 'Enter'});
    }
    await expect(text('map-inspection') + ".includes('Nœud 1 · X 700 · Y 690')", 'keyboard inspects reloaded map');
    await click('close-road');
    await expect(text('road-route') + " === '1→6→7→2' && " + text('road-closures') +
        " === '1–2' && !" + element('open-road') + '.disabled', 'road detour');
    assert.equal(await evalPage(text('tick')), '1');
    assert.equal(await evalPage("document.querySelector('#agents td:nth-child(2)').textContent"), finalAgent);
    assert.deepEqual(await roadStatus(server), {world_tick: 1, closed_edges: [[1, 2]], route: [1, 6, 7, 2]});
    assert(await evalPage("document.querySelector('#road-map [data-edge=\"1-2\"]').classList.contains('map-closed')"));
    assert(await evalPage(text('map-inspection') + ".includes('2 (fermé)')"));
    assert.deepEqual(await evalPage("Array.from(document.querySelectorAll('#road-map .map-path'), el => el.dataset.edge).sort()"),
        ['1-6', '2-7', '6-7']);
    const initialObserver = await observerStatus(server);
    const initialClock = await (await fetch(server.base + '/pause')).json();
    const observerX = "Number(document.querySelector('.map-observer').getAttribute('cx'))";
    await evalPage(element('observer-control') + '.focus()');
    try {
        await cdp('Input.dispatchKeyEvent', {type: 'keyDown', key: 'd', code: 'KeyD'});
        await expect(observerX + ' >= ' + (initialObserver.x + 64), 'two committed steps while holding D');
    } finally {
        await cdp('Input.dispatchKeyEvent', {type: 'keyUp', key: 'd', code: 'KeyD'});
    }
    await expect('!' + element('refresh') + '.disabled', 'observer command settled after release');
    const movedObserver = await observerStatus(server);
    assert(movedObserver.x >= initialObserver.x + 64);
    assert.equal(movedObserver.y, initialObserver.y);
    assert.equal(movedObserver.world_tick, initialObserver.world_tick);
    assert.equal(await evalPage(observerX), movedObserver.x);
    assert((await evalPage(text('observer-position'))).includes('Observateur · X'));
    await delay(500);
    assert.deepEqual(await observerStatus(server), movedObserver, 'release stops repeat');
    assert.deepEqual(await (await fetch(server.base + '/pause')).json(), initialClock);
    const beforeMaintenance = await readFile(path);
    await expect(text('maintenance-status') + " === 'Ouvert · capacité 3' && !"
        + element('maintenance-close') + '.disabled', 'real initial admission capacity');
    await click('maintenance-close');
    await expect(text('maintenance-status') + " === 'Maintenance active · capacité 0' && !"
        + element('maintenance-reopen') + '.disabled', 'maintenance update reached actual capacity');
    assert((await evalPage(text('message'))).includes('Maintenance enregistrée au pas 1'));
    assert.notDeepEqual(await readFile(path), beforeMaintenance, 'closure published a native checkpoint');
    assert.deepEqual(await (await fetch(server.base + '/pause')).json(), initialClock);
    const beforeSave = await readFile(path);
    await click('save');
    await expect(text('message') + " === 'Point de reprise enregistré au pas 1.' && !" +
        element('save') + '.disabled', 'explicit durable save acknowledgment');
    const savedBytes = await readFile(path);
    assert.notDeepEqual(savedBytes, beforeSave, 'a successful save persists its independent receipt');
    // Format header is magic (8 bytes) then LE state length. The simulation
    // payload is identical after the receipt-bearing save.
    const stateEnd = 12 + beforeSave.readUInt32LE(8);
    assert.deepEqual(savedBytes.subarray(0, stateEnd), beforeSave.subarray(0, stateEnd));
    assert.deepEqual(await (await fetch(server.base + '/pause')).json(), initialClock);
    assert.deepEqual(await observerStatus(server), movedObserver);
    await mkdir(downloads);
    await cdp('Page.setDownloadBehavior', {behavior: 'allow', downloadPath: downloads});
    await evalPage(element('export-checkpoint') + ".scrollIntoView({block:'center', inline:'nearest'})");
    const exportButton = await evalPage(`(() => {
        const r = document.getElementById('export-checkpoint').getBoundingClientRect();
        return {x: r.left + r.width / 2, y: r.top + r.height / 2};
    })()`);
    for (const type of ['mousePressed', 'mouseReleased']) {
        await cdp('Input.dispatchMouseEvent', {type, ...exportButton, button: 'left', clickCount: 1});
    }
    await expect(text('message') + ".includes('Téléchargement du point de reprise demandé')", 'request native download');
    const downloaded = await until(async () => readFile(exportedPath).catch(error => {
        if (error.code !== 'ENOENT') throw error;
    }), 'Chromium saves actual native checkpoint download');
    assert.deepEqual(downloaded, savedBytes, 'download includes the exact committed receipt-bearing bytes');
    assert.deepEqual(await readFile(path), savedBytes, 'downloading does not write');
    assert.deepEqual(await (await fetch(server.base + '/pause')).json(), initialClock);
    const fork = await launchServer(exportedPath);
    assert.deepEqual(await (await fetch(fork.base + '/pause')).json(), initialClock);
    assert.deepEqual(await observerStatus(fork), movedObserver);
    assert.deepEqual(await roadStatus(fork), await roadStatus(server));
    const earlierCandidate = join(root, 'older-candidate.bin');
    const corruptCandidate = join(root, 'corrupt-candidate.bin');
    const alternateCandidate = join(root, 'alternate-candidate.bin');
    const corrupt = Buffer.from(savedBytes);
    corrupt[corrupt.length - 1] ^= 0x80;
    await writeFile(earlierCandidate, beforeSave);
    await writeFile(corruptCandidate, corrupt);
    execFileSync(executable('simumonde-mobility'),
        ['session-init', alternateCandidate, '--population', '4'], {timeout: 8000, stdio: 'ignore'});
    const {root: dom} = await cdp('DOM.getDocument', {});
    const {nodeId: fileInput} = await cdp('DOM.querySelector', {
        nodeId: dom.nodeId, selector: '#checkpoint-candidate',
    });
    for (const [file, expected] of [
        [exportedPath, 'Identique à la session active, reçus compris. Pas 1, 250 agents'],
        [earlierCandidate, 'Compatible avec cette configuration, mais différent de la session active.'],
        [corruptCandidate, 'Enveloppe native invalide ou endommagée.'],
        [alternateCandidate, 'Configuration ou état natif incompatible avec cette session.'],
    ]) {
        await cdp('DOM.setFileInputFiles', {nodeId: fileInput, files: [file]});
        await expect(text('preview-result') + ".includes('Fichier sélectionné') && !"
            + element('preview-checkpoint') + '.disabled', 'real browser file selection');
        await click('preview-checkpoint');
        await expect(text('preview-result') + '.includes(' + JSON.stringify(expected) + ') && !'
            + element('preview-checkpoint') + '.disabled', 'read-only preview response');
        assert.deepEqual(await readFile(path), savedBytes, 'preview does not change the active checkpoint');
        assert.deepEqual(await (await fetch(server.base + '/pause')).json(), initialClock);
        assert.deepEqual(await observerStatus(server), movedObserver);
    }

    async function applyOnSeparateSource(endpoint, medium, body) {
        const response = await fetch(fork.base + endpoint, {
            method: 'POST',
            headers: {Origin: fork.base, 'Content-Type': 'application/vnd.simumonde.' + medium + '-command'},
            body,
            signal: AbortSignal.timeout(3000),
        });
        assert.equal(response.status, 200);
    }
    await applyOnSeparateSource('/advance', 'navigation', 'browser-restored-source-advance-01 100');
    await applyOnSeparateSource('/pause', 'pause', 'browser-restored-source-pause-01');
    const chosen = join(root, 'paused-tick-two.bin');
    const chosenBytes = await readFile(exportedPath);
    await writeFile(chosen, chosenBytes);
    await cdp('DOM.setFileInputFiles', {nodeId: fileInput, files: [chosen]});
    await expect(element('fork-checkpoint') + '.disabled', 'unverified file cannot launch a copy');
    await click('preview-checkpoint');
    await expect(text('preview-result') + ".includes('Pas 2, 250 agents') && !"
        + element('fork-checkpoint') + '.disabled', 'verified paused candidate');
    await click('fork-checkpoint');
    await expect(text('fork-checkpoint-result') + ".includes('Copie isolée prête') && !"
        + element('fork-checkpoint-link') + '.hidden', 'isolated restored console ready');
    const restoredUrl = new URL(await evalPage(element('fork-checkpoint-link') + '.href'));
    assert.equal(restoredUrl.hostname, '127.0.0.1');
    assert.notEqual(restoredUrl.origin, server.base);
    assert.notEqual(restoredUrl.origin, fork.base);
    assert.deepEqual(await readFile(join(root, 'simumonde-restored-session.bin')), chosenBytes);
    assert.deepEqual(await (await fetch(restoredUrl.origin + '/pause')).json(),
        await (await fetch(fork.base + '/pause')).json());
    await cdp('Page.navigate', {url: restoredUrl.href});
    await expect(text('tick') + " === '2' && " + text('state') + " === 'En pause' && "
        + text('road-closures') + " === '1–2' && " + text('weather-label') + " === 'pluie'",
    'selected native state resumes in its own console');
    assert(await evalPage(element('checkpoint-fork-controls') + '.hidden'), 'no nested restored console');
    assert.deepEqual(await readFile(path), savedBytes);

    await cdp('Page.navigate', {url: server.base + '/console'});
    await expect(text('tick') + " === '1' && !" + element('export-checkpoint') + '.disabled',
        'original remains live after opening the restored fork');
    // Replacing the committed publication with its older *same model* file
    // must not allow the browser to retrieve a stale receipt window.
    await writeFile(path, beforeSave);
    try {
        await click('export-checkpoint');
        await expect(text('message') + ".includes('HTTP 500')", 'reject stale published checkpoint');
        assert.deepEqual(await readFile(path), beforeSave, 'a failed read does not repair or promote');
    } finally {
        await writeFile(path, savedBytes);
    }
    const newUrls = [];
    for (const count of [250, 1000]) {
        await expect('!' + element('new-session-' + count) + '.disabled', 'opt-in new console');
        await click('new-session-' + count);
        await expect('!' + element('new-link-' + count) + '.hidden && !'
            + element('new-session-' + count) + '.disabled', 'safe new session creation');
        const address = await evalPage(element('new-link-' + count) + '.href');
        const url = new URL(address);
        assert.equal(url.hostname, '127.0.0.1');
        assert.equal(url.pathname, '/console');
        assert.notEqual(url.origin, server.base);
        newUrls.push(url);
        assert.deepEqual(await readFile(path), savedBytes, 'launching new session does not reset original');
    }
    assert.notEqual(newUrls[0].origin, newUrls[1].origin);
    for (const [index, count] of [250, 1000].entries()) {
        const url = newUrls[index];
        await cdp('Page.navigate', {url: url.href});
        await expect(text('population') + "?.replace(/[^0-9]/g, '') === " + JSON.stringify('125' + count) +
            " && " + text('tick') + " === '0'", 'actual isolated console population ' + count);
        assert(await evalPage(element('new-session-controls') + '.hidden'), 'no nested session launching');
        const agents = await (await fetch(url.origin + '/agents/1/1')).json();
        assert.equal(agents.population, count);
        await click('advance');
        await expect(text('tick') + " === '1'", 'isolated console advances its own simulation');
        assert.equal((await (await fetch(server.base + '/pause')).json()).world_tick, 1);
        assert.deepEqual(await readFile(path), savedBytes);
    }
    await cdp('Page.navigate', {url: server.base + '/console'});
    await expect(text('tick') + " === '1' && " + text('road-closures') + " === '1–2'", 'original remains active');
    const exited = once(server.child, 'close');
    server.child.kill();
    await exited;
    for (const url of [...newUrls, restoredUrl]) {
        await assert.rejects(() => fetch(url.origin + '/pause', {signal: AbortSignal.timeout(3000)}));
    }
    const restarted = await launchServer();
    await cdp('Page.navigate', {url: restarted.base + '/console'});
    await expect(text('weather-label') + " === 'pluie' && " + text('tick') + " === '1'", 'persisted rain');
    await expect(observerX + ' === ' + movedObserver.x, 'observer survives process restart');
    assert.deepEqual(await observerStatus(restarted), movedObserver);
    await expect(text('engine-timing') + " === 'Aucun échantillon'", 'timing window resets, checkpoint survives');
    assert.deepEqual(await engineTiming(restarted), {
        sample_count: 0, sample_limit: 128, p95_ms: null, p99_ms: null,
    });
    assert.deepEqual(await readFile(path), savedBytes);
    await expect(text('maintenance-status') + " === 'Maintenance active · capacité 0' && !"
        + element('maintenance-reopen') + '.disabled', 'maintenance survives native owner restart');
    await click('maintenance-reopen');
    await expect(text('maintenance-status') + " === 'Ouvert · capacité 3' && !"
        + element('maintenance-close') + '.disabled', 'restore prior real capacity');
    assert((await evalPage(text('message'))).includes('Capacité rétablie au pas 1'));
    assert.deepEqual(await (await fetch(restarted.base + '/pause')).json(), initialClock);
    await evalPage(element('weather') + ".value = 'clair'");
    await click('apply-weather');
    await expect(text('weather-label') + " === 'clair'", 'return to clear');
    await expect(text('road-route') + " === '1→6→7→2' && " + text('road-closures') + " === '1–2'", 'persisted detour');
    const beforeInspect = await readFile(path);
    await evalPage(element('road-to') + ".value = '7'; " + element('road-to') + ".dispatchEvent(new Event('change'))");
    await click('inspect-road');
    await expect(text('road-route') + " === '1→6→7' && !" + element('inspect-road') + '.disabled', 'read-only route inspection');
    assert.deepEqual(await readFile(path), beforeInspect);
    await click('close-road');
    await expect(text('message') + ".includes('HTTP 400') && !" + element('open-road') + '.disabled', 'reject non-edge');
    assert.deepEqual(await readFile(path), beforeInspect);
    await evalPage(element('road-to') + ".value = '2'; " + element('road-to') + ".dispatchEvent(new Event('change'))");
    await click('open-road');
    await expect(text('road-route') + " === '1→2' && " + text('road-closures') + " === 'Aucun'", 'reopened road');
    assert.equal(await evalPage(text('tick')), '1');
    assert.deepEqual(await roadStatus(restarted), {world_tick: 1, closed_edges: [], route: [1, 2]});
    for (let count = 1; count <= 4; count++) {
        await click('advance');
        await expect(text('engine-timing') + ".includes('" + count + "/128 pas') && !" +
            element('advance') + '.disabled', 'timed engine tick ' + count);
    }
    const lastTiming = await engineTiming(restarted);
    assert.equal(lastTiming.sample_count, 4);
    assert(Number.isFinite(lastTiming.p95_ms) && lastTiming.p95_ms >= 0);
    assert(Number.isFinite(lastTiming.p99_ms) && lastTiming.p99_ms >= lastTiming.p95_ms);
    const readClock = async () => (await (await fetch(restarted.base + '/pause')).json());
    await click('pause');
    await expect(text('state') + " === 'En pause' && " + element('play-start') + '.disabled',
        'paused console cannot start a series');
    const pausedClock = await readClock();
    await click('play-start');
    await delay(250);
    assert.deepEqual(await readClock(), pausedClock);
    await click('resume');
    await expect('!' + element('play-start') + '.disabled', 'resumed console can start exact steps');
    const seriesStart = await readClock();
    await evalPage(element('play-count') + ".value = '5'");
    await click('play-start');
    await expect(text('play-progress') + ".includes('Série terminée : 5/5 pas confirmés')",
        'exactly five steps committed');
    const exact = await readClock();
    assert.equal(exact.world_tick, seriesStart.world_tick + 5);
    assert(Math.abs(exact.sim_time_s - seriesStart.sim_time_s - 5 * 9.6) < 1e-8);
    assert.equal(exact.debt_ms, 0);

    await evalPage(element('play-count') + ".value = '20'");
    await click('play-start');
    await expect(text('play-progress') + ".includes('/20 pas confirmés') && "
        + "parseInt(" + text('play-progress') + ",10) > 0 && !" + element('play-stop') + '.disabled',
        'a finite run has a committed step before Stop');
    await click('play-stop');
    await expect(text('play-progress') + ".startsWith('Arrêt confirmé') && !"
        + element('play-start') + '.disabled', 'Stop waits for the one pending step');
    const stopped = await readClock();
    assert(stopped.world_tick > exact.world_tick && stopped.world_tick < exact.world_tick + 20);
    const stoppedBytes = await readFile(path);
    await delay(300);
    assert.deepEqual(await readClock(), stopped, 'no commands after Stop confirmation');
    assert.deepEqual(await readFile(path), stoppedBytes);

    // Hold one already issued request at Chromium's real network boundary:
    // Stop must not confirm or send another request until this one settles.
    let intercepted;
    const intercept = event => {
        const message = JSON.parse(event.data);
        if (message.method === 'Fetch.requestPaused') intercepted = message.params.requestId;
    };
    ws.addEventListener('message', intercept);
    await cdp('Fetch.enable', {patterns: [{urlPattern: restarted.base + '/exact-step'}]});
    try {
        await click('play-start');
        const requestId = await until(() => intercepted, 'one exact step in flight');
        await click('play-stop');
        await expect(text('play-progress') + ".startsWith('Arrêt demandé')",
            'Stop does not claim confirmation while a request is unresolved');
        assert.deepEqual(await readClock(), stopped, 'intercepted step has not reached the owner');
        await cdp('Fetch.continueRequest', {requestId});
        await expect(text('play-progress') + ".includes('Arrêt confirmé : 1/20 pas confirmés')",
            'Stop acknowledges the only in-flight step');
        const settled = await readClock();
        assert.equal(settled.world_tick, stopped.world_tick + 1);
        await delay(250);
        assert.deepEqual(await readClock(), settled, 'no second request after in-flight stop');
    } finally {
        await cdp('Fetch.disable', {});
        ws.removeEventListener('message', intercept);
    }

    await click('play-start');
    await expect(text('play-progress') + ".includes('/20 pas confirmés') && "
        + "parseInt(" + text('play-progress') + ",10) > 0", 'next run is active before reload');
    const beforeReload = await readClock();
    await cdp('Page.reload', {});
    await expect(text('play-progress') + " === 'Aucune série en cours.' && "
        + element('play-stop') + '.disabled', 'reload does not restart the action');
    const afterReload = await readClock();
    assert(afterReload.world_tick >= beforeReload.world_tick &&
        afterReload.world_tick <= beforeReload.world_tick + 1);
    await delay(400);
    assert.deepEqual(await readClock(), afterReload, 'no post-reload backdating or auto-resume');
    const case36 = join(root, 'receipt-checkpoint');
    execFileSync(executable('simumonde-mobility'),
        ['session-init', case36, '--population', '250'], {timeout:8000,stdio:'ignore'});
    const receiptServer = await launchServer(case36);
    await cdp('Page.navigate',{url:receiptServer.base+'/console'});
    await expect(text('tick')+" === '0' && !"+element('play-start')+'.disabled','receipt session ready');
    await evalPage(`(() => {
        const original=window.fetch.bind(window);
        window.fetch=async (url,options) => {
            const response=await original(url,options);
            if(url==='/exact-step') {
                window.__realStepReceipt=await response.json();
                return new Response('{"ticks":0,"world_tick":0}',{
                    status:200,headers:{'Content-Type':'application/json'}});
            }
            return response;
        };
    })()`);
    await click('play-start');
    await expect(text('play-progress')+".includes('Série interrompue : 0/5') && !"+
        element('verify-step-receipt')+'.hidden','malformed 200 preserves uncertain key');
    const exactReceipt = await evalPage('window.__realStepReceipt');
    assert.deepEqual(exactReceipt,{ticks:1,world_tick:1});
    const marker = await evalPage('JSON.parse(sessionStorage.getItem("simumonde.exact-step.unresolved.v1"))');
    assert.equal(marker.tick,0);
    const publishedReceipt = await readFile(case36);
    const end = once(receiptServer.child,'close');
    receiptServer.child.kill();
    await end;
    const receiptReopened = await launchServer(case36,false,new URL(receiptServer.base).port);
    assert.equal(receiptServer.base,receiptReopened.base);
    await cdp('Page.reload',{});
    await expect(text('tick')+" === '1' && !"+element('verify-step-receipt')+'.hidden && '+
        element('retry')+'.hidden && '+element('play-start')+'.disabled','reload offers receipt only');
    await delay(250);
    assert.deepEqual(await readFile(case36),publishedReceipt);
    async function checkReceipt(key,tick,speed) {
        const response=await fetch(receiptReopened.base+'/exact-step-receipt',{
            method:'POST',redirect:'error',signal:AbortSignal.timeout(3000),
            headers:{Origin:receiptReopened.base,'Content-Type':'application/vnd.simumonde.exact-step-receipt'},
            body:[key,tick,speed].join(' ')});
        return [response.status,await response.json()];
    }
    assert.deepEqual(await checkReceipt(marker.key,marker.tick,marker.speed),[200,exactReceipt]);
    assert.equal((await checkReceipt(marker.key,marker.tick+1,marker.speed))[0],409);
    assert.equal((await checkReceipt('native-unrecorded-step',1,1))[0],404);
    await click('verify-step-receipt');
    await expect(text('message')+".includes('Pas déjà confirmé : 1') && "+
        element('verify-step-receipt')+'.hidden && !'+element('play-start')+'.disabled',
        'original positive receipt resolved without a new command');
    assert.equal(await evalPage('sessionStorage.getItem("simumonde.exact-step.unresolved.v1")'),null);
    assert.deepEqual(await readFile(case36),publishedReceipt);
    console.log(JSON.stringify({population: 250, speed: 8, tick: 1, initialAgent, finalAgent, weatherAfterRestart: "pluie", weatherFinal: "clair", roadClosedAfterRestart: "1→6→7→2", roadReopened: "1→2", mapNodes: graph.nodes.length, mapEdges: graph.edges.length, observerXBefore: initialObserver.x, observerXAfter: movedObserver.x, explicitSavedTick: 1, downloadedCheckpointReopened: true, filePreviewReadOnly: true, restoredForkTick: 2, pairedMarketReadOnly: withPaired, maintenanceReopenedCapacity: 3, finitePlaybackExactSteps: 5, finitePlaybackStopped: true, exactStepReceiptRestartVerified: true, separateLivePopulations: [250, 1000], engineTiming: lastTiming}));
} finally {
    await stop();
}
