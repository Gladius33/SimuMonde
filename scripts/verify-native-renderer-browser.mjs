#!/usr/bin/env node
// Run the actual read-only panel in sandboxed Chromium against native loopback.
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const [browser, binDir, ...excess] = process.argv.slice(2);
if (!browser || !binDir || excess.length) {
    console.error('Usage: node scripts/verify-native-renderer-browser.mjs <chromium> <bin-dir>');
    process.exit(2);
}
const root = await mkdtemp(join(tmpdir(), 'simumonde-renderer-browser-'));
const profile = join(root, 'profile');
const suffix = process.platform === 'win32' ? '.exe' : '';
const executable = name => resolve(binDir, name + suffix);
const children = [];
let ws;

function start(exe, args) {
    const child = spawn(exe, args, {stdio:['ignore','pipe','inherit']});
    const ended = once(child, 'close').catch(() => undefined);
    const record = {child, ended};
    children.push(record);
    return record;
}
async function stop(record) {
    if (record.child.exitCode === null && record.child.signalCode === null) record.child.kill();
    await Promise.race([record.ended, delay(2500, undefined, {ref:false})]);
}
async function until(fn, label) {
    for (const deadline = Date.now() + 7000; Date.now() < deadline;) {
        const value = await fn();
        if (value) return value;
        await delay(50);
    }
    throw Error('Timed out: ' + label);
}
async function server(path, count, mode, port = '0') {
    const record = start(executable('simumonde-navigation-http'),
        [path, port, '--population', count, mode]);
    let address = '';
    record.child.stdout.setEncoding('ascii').on('data', chunk => {
        if (address.length < 128) address += chunk;
    });
    const base = await until(() => /^127[.]0[.]0[.]1:[1-9][0-9]{0,4}\r?\n$/.test(address)
        && ('http://' + address.trim()), 'native readiness');
    return {...record, base};
}
async function request(base, route, init = {}) {
    const target = new URL(route, base);
    assert.equal(target.origin, base);
    const response = await fetch(target,{...init, redirect:'error', signal:AbortSignal.timeout(3000)});
    return response;
}
async function command(base, route, body, media) {
    const response = await request(base, route, {method:'POST',
        headers:{Origin:base,'Content-Type':'application/vnd.simumonde.' + media},body});
    assert.equal(response.status,200);
    await response.body.cancel();
}
function typedFrame(data) {
    const array = Buffer.from(data);
    assert.equal(array.subarray(0,8).toString('ascii'),'SMRFRM01');
    const tick = Number(array.readBigUInt64LE(8)), count = array.readUInt32LE(24);
    assert.equal(array.length,28+count*13);
    const dots = Array.from({length:count}, (_, index) => {
        const row = 28+index*13;
        const id=array.readUInt32LE(row), x=array.readFloatLE(row+4), y=array.readFloatLE(row+8);
        return [id,x,y,Boolean(array[row+12]&1)];
    });
    return {tick,dots};
}

try {
    start(resolve(browser), ['--headless','--disable-background-networking','--disable-sync',
        '--disable-extensions','--no-proxy-server','--no-first-run','--no-default-browser-check',
        '--remote-debugging-address=127.0.0.1','--remote-debugging-port=0',
        '--user-data-dir=' + profile,'about:blank']);
    const port = await until(async () => {
        const data = await readFile(join(profile,'DevToolsActivePort'),'ascii')
            .catch(error => { if (error.code !== 'ENOENT') throw error; });
        const candidate = data?.split('\n')[0];
        return /^[1-9][0-9]{0,4}$/.test(candidate) && candidate;
    }, 'Chromium debugger readiness');
    const tabs = await (await fetch('http://127.0.0.1:' + port + '/json/list',
        {redirect:'error',signal:AbortSignal.timeout(3000)})).json();
    const debuggerUrl = new URL(tabs.find(tab => tab.type === 'page').webSocketDebuggerUrl);
    assert.equal(debuggerUrl.origin,'ws://127.0.0.1:'+port);
    ws = new WebSocket(debuggerUrl);
    await Promise.race([once(ws,'open'),delay(5000,undefined,{ref:false}).then(() => {
        throw Error('Chromium debugger did not open');
    })]);
    let counter=0;
    const pending=new Map();
    ws.addEventListener('message', event => {
        const message=JSON.parse(event.data);
        pending.get(message.id)?.(message);
    });
    async function cdp(method,params) {
        const id=++counter;
        try {
            const response=await Promise.race([
                new Promise(resolve => {
                    pending.set(id,resolve);
                    ws.send(JSON.stringify({id,method,params}));
                }),
                delay(4000,undefined,{ref:false}).then(() => { throw Error('Debugger timeout'); }),
            ]);
            if(response.error) throw Error(response.error.message);
            return response.result;
        } finally { pending.delete(id); }
    }
    async function evaluate(expression) {
        const output=await cdp('Runtime.evaluate',{expression,returnByValue:true});
        if(output.exceptionDetails) throw Error('Browser evaluation failed');
        return output.result.value;
    }
    const el = name => 'document.getElementById('+JSON.stringify(name)+')';
    const wait = (predicate,label) => until(() => evaluate(predicate),label);
    const state = el('status')+'?.dataset.state';
    const revision = 'Number('+el('revision')+'.textContent)';
    const refresh = () => evaluate(el('refresh')+'.click()');
    async function pageFrame() {
        return evaluate(`({
            tick:Number(document.getElementById('tick').textContent),
            dots:Array.from(document.querySelectorAll('#agents [data-resident]'),dot =>
                [Number(dot.dataset.resident),Math.fround(Number(dot.getAttribute('cx'))),
                 Math.fround(Number(dot.getAttribute('cy'))),dot.classList.contains('moving')])
        })`);
    }
    async function exact(base, limit) {
        const response=await request(base,'/visible-frame/'+limit);
        assert.equal(response.status,200);
        const native=typedFrame(await response.arrayBuffer());
        assert.deepEqual(await pageFrame(),native);
        return native;
    }
    const result={};
    for (const count of ['250','1000']) {
        const path=join(root,'synthetic-'+count);
        execFileSync(executable('simumonde-mobility'),
            ['session-init',path,'--population',count],{timeout:8000,stdio:'ignore'});
        const saved=await readFile(path);
        const first=await server(path,count,'--operator-console');
        assert.equal((await request(first.base,'/console')).status,200);
        await cdp('Page.navigate',{url:first.base+'/renderer-observer'});
        await wait(state+" === 'full'",'initial renderer');
        const original=await exact(first.base,250);
        assert.equal(original.tick,0);
        assert.deepEqual(await readFile(path),saved);
        assert.equal(await evaluate("document.querySelectorAll('button').length"),1);

        await evaluate(`(() => {
            window.__streamTestCalls=[]; window.__streamTestCorrupt=0;
            const native=window.fetch.bind(window);
            window.fetch=async (url,options) => {
                if(typeof url==='string' && url.startsWith('/visible-stream/')) {
                    window.__streamTestCalls.push([url,options.method]);
                    if(window.__streamTestCorrupt>0) {
                        window.__streamTestCorrupt--;
                        const response=await native(url,options);
                        const data=await response.json();
                        data.tick=-1;
                        return new Response(JSON.stringify(data),{status:200,
                            headers:{'Content-Type':'application/json'}});
                    }
                }
                return native(url,options);
            };
        })()`);
        for (const direction of ['east','south']) for (let step=0;step<12;step++) {
            await command(first.base,'/observer',`renderer-browser-${direction}-${step} ${direction}`,'observer-command');
        }
        const shifted=await readFile(path);
        let frontier=await evaluate(revision);
        await refresh();
        await wait(revision+' > '+frontier+' && '+state+" === 'delta'",'same-tick visibility delta');
        const sameTick=await exact(first.base,250);
        assert.equal(sameTick.tick,0);
        assert.notDeepEqual(sameTick.dots,original.dots);
        assert.deepEqual(await readFile(path),shifted);

        for(let step=0;step<3;step++) {
            await command(first.base,'/advance',`renderer-browser-step-${step} 650`,'navigation-command');
        }
        const moved=await readFile(path);
        frontier=await evaluate(revision);
        await refresh();
        await wait(revision+' > '+frontier+' && '+state+" === 'delta'",'movement delta');
        const actual=await exact(first.base,250);
        assert(actual.tick>0);
        const initialOne=sameTick.dots.find(row=>row[0]===1);
        assert(initialOne);
        const movedOne=actual.dots.find(row=>row[0]===1);
        assert(movedOne);
        assert.notDeepEqual(movedOne,initialOne);
        assert.deepEqual(await readFile(path),moved);

        await evaluate('window.__streamTestCorrupt=1');
        await refresh();
        await wait(state+" === 'resynced'",'malformed packet full retry');
        await exact(first.base,250);
        let requests=await evaluate('window.__streamTestCalls.slice(-2)');
        assert.match(requests[0][0],/^\/visible-stream\/250\/[a-f0-9]{32}\/[1-9][0-9]*$/);
        assert.deepEqual(requests[1],['/visible-stream/250','GET']);
        assert.deepEqual(await readFile(path),moved);
        await evaluate('window.__streamTestCorrupt=2');
        await refresh();
        await wait(state+" === 'unavailable'",'repeated malformed packet fails closed');
        assert.equal(await evaluate("document.querySelectorAll('#agents circle').length"),0);
        await refresh();
        await wait(state+" === 'full'",'manual refresh restores');
        await exact(first.base,250);

        await evaluate(el('limit')+".value='500';"+el('limit')+".dispatchEvent(new Event('change'))");
        await wait(state+" === 'full' && !"+el('refresh')+'.disabled','change visible bound');
        const larger=await exact(first.base,500);
        const beforeIdle=await evaluate('window.__streamTestCalls.length');
        await delay(200);
        assert.equal(await evaluate('window.__streamTestCalls.length'),beforeIdle);
        const lastEpoch=await evaluate(el('agents')+'.dataset.epoch');
        const listenPort=new URL(first.base).port;
        await stop(first);
        const second=await server(path,count,'--renderer-observer',listenPort);
        assert.equal(second.base,first.base);
        assert.equal((await request(second.base,'/console')).status,404);
        await refresh();
        await wait(state+" === 'full' && "+el('agents')+'.dataset.epoch !== '+JSON.stringify(lastEpoch),
            'same browser tab switches epoch after process restart');
        assert.deepEqual(await exact(second.base,500),larger);
        requests=await evaluate('window.__streamTestCalls');
        assert(requests.every(row=>row[1]==='GET'));
        assert.deepEqual(await readFile(path),moved);
        result[count]={firstVisible:original.dots.length,visibleAfterRestart:larger.dots.length,
            nativeTick:actual.tick,invalidRecovery:true,epochResync:true,readOnly:true};
        await stop(second);
    }
    console.log(JSON.stringify(result));
} finally {
    ws?.close();
    for (const record of children.reverse()) await stop(record);
    await rm(root,{recursive:true,force:true,maxRetries:5});
}
