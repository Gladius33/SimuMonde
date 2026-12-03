import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const [browser,binDir,manifest,...rest]=process.argv.slice(2);
if(!browser||!binDir||!manifest||rest.length) throw Error('Expected browser, binaries and one pinned local manifest');
const root=await mkdtemp(join(tmpdir(),'simumonde-farm-mod-'));
const profile=join(root,'profile'), world=join(root,'synthetic');
const suffix=process.platform==='win32'?'.exe':'';
const executable=name=>resolve(binDir,name+suffix);
const children=[];
let ws;
function start(exe,args){
    const child=spawn(exe,args,{stdio:['ignore','pipe','inherit']});
    children.push([child,once(child,'close').catch(()=>undefined)]);
    return child;
}
async function wait(fn,label){
    for(let end=Date.now()+7000;Date.now()<end;){
        const value=await fn();
        if(value) return value;
        await delay(50);
    }
    throw Error('Timed out: '+label);
}
try{
    execFileSync(executable('simumonde-mobility'),
        ['session-init',world,'--population','250'],{timeout:8000,stdio:'ignore'});
    const saved=await readFile(world);
    const stock=JSON.parse(await readFile(manifest,'utf8'));
    const alternate=join(root,'alternate.json'), invalid=join(root,'invalid.json');
    await writeFile(alternate,JSON.stringify({...stock,id:'test.farm',name:'Aperçu local',
        economy:{farm_yield_multiplier:2}}));
    await writeFile(invalid,JSON.stringify({...stock,version:'01.0.0'}));
    const native=start(executable('simumonde-navigation-http'),
        [world,'0','--population','250','--farm-mod-preview']);
    let address='';
    native.stdout.setEncoding('ascii').on('data',chunk=>{if(address.length<128) address+=chunk;});
    const origin=await wait(()=>/^127[.]0[.]0[.]1:[1-9][0-9]{0,4}\r?\n$/.test(address)
        && ('http://'+address.trim()),'native listener');

    start(resolve(browser),['--headless','--disable-background-networking','--disable-sync',
        '--disable-extensions','--no-proxy-server','--no-first-run','--no-default-browser-check',
        '--remote-debugging-address=127.0.0.1','--remote-debugging-port=0','--user-data-dir='+profile,'about:blank']);
    const port=await wait(async()=>{
        const data=await readFile(join(profile,'DevToolsActivePort'),'ascii')
            .catch(error=>{if(error.code!=='ENOENT') throw error;});
        const found=data?.split('\n')[0];
        return /^[1-9][0-9]{0,4}$/.test(found)&&found;
    },'Chromium debugger');
    const tabs=await (await fetch('http://127.0.0.1:'+port+'/json/list',
        {redirect:'error',signal:AbortSignal.timeout(3000)})).json();
    const debuggerUrl=new URL(tabs.find(tab=>tab.type==='page').webSocketDebuggerUrl);
    assert.equal(debuggerUrl.origin,'ws://127.0.0.1:'+port);
    ws=new WebSocket(debuggerUrl);
    await Promise.race([once(ws,'open'),delay(5000,undefined,{ref:false}).then(()=> {
        throw Error('Chromium debugger did not open');
    })]);
    let counter=0;
    const pending=new Map();
    ws.addEventListener('message',event=>{
        const packet=JSON.parse(event.data);
        pending.get(packet.id)?.(packet);
    });
    async function cdp(method,params){
        const id=++counter;
        try{
            const reply=await Promise.race([
                new Promise(resolve=>{pending.set(id,resolve);ws.send(JSON.stringify({id,method,params}));}),
                delay(4000,undefined,{ref:false}).then(()=>{throw Error('Chromium request timeout');}),
            ]);
            if(reply.error) throw Error('Chromium request failed');
            return reply.result;
        }finally{pending.delete(id);}
    }
    async function evaluate(expression){
        const reply=await cdp('Runtime.evaluate',{expression,returnByValue:true});
        if(reply.exceptionDetails) throw Error('Browser evaluation failed');
        return reply.result.value;
    }
    await cdp('Page.navigate',{url:origin+'/farm-mod-preview'});
    const state=`document.getElementById('status')?.dataset.state`;
    const detail=`['selected','population','factor','baseline','preview'].map(id=>document.getElementById(id).textContent)`;
    await wait(()=>evaluate(state+" === 'ready'"),'initial detached projection');
    assert.deepEqual(await evaluate(detail),['Rendement normal','250','1','2','2']);
    await evaluate(`(() => {
        window.__farmRequests=[];
        const fetchNative=window.fetch.bind(window);
        window.fetch=(url,options)=>{
            window.__farmRequests.push([url,options.method]);
            return fetchNative(url,options);
        };
    })()`);
    const {root:documentRoot}=await cdp('DOM.getDocument',{depth:0});
    const {nodeId}=await cdp('DOM.querySelector',{nodeId:documentRoot.nodeId,selector:'#manifest'});
    async function pick(path,label,expression){
        await cdp('DOM.setFileInputFiles',{nodeId,files:[path]});
        await wait(()=>evaluate(expression),label);
    }
    await pick(manifest,'actual archived local manifest',`${state} === 'ready' && document.getElementById('preview').textContent === '3'`);
    assert.deepEqual(await evaluate(detail),['Apiculture et pollinisation','250','1.5','2','3']);
    await pick(alternate,'local alternate',`${state} === 'ready' && document.getElementById('preview').textContent === '4'`);
    const beforeInvalid=await evaluate(detail);
    assert.deepEqual(beforeInvalid,['Aperçu local','250','2','2','4']);
    await pick(invalid,'invalid local manifest',state+" === 'invalid'");
    assert.deepEqual(await evaluate(detail),beforeInvalid);
    assert.deepEqual(await evaluate('window.__farmRequests'),[
        ['/farm-yield-preview/1.5','GET'],['/farm-yield-preview/2','GET'],
    ]);
    await evaluate("document.getElementById('builtin').click()");
    await wait(()=>evaluate(`${state} === 'ready' && document.getElementById('preview').textContent === '3'`),'built-in preview');
    await evaluate("document.getElementById('reset').click()");
    await wait(()=>evaluate(`${state} === 'ready' && document.getElementById('preview').textContent === '2'`),'clear local selection');
    assert.deepEqual(await evaluate(detail),['Rendement normal','250','1','2','2']);
    assert.deepEqual(await readFile(world),saved);
    console.log(JSON.stringify({population:250,baseline:2,apiculture:3,alternate:4,
        invalidKeptSelection:true,localJsonNeverSent:true,readOnly:true}));
}finally{
    ws?.close();
    for(const [child,ended] of children.reverse()){
        child.kill();
        await Promise.race([ended,delay(2500,undefined,{ref:false})]);
    }
    await rm(root,{recursive:true,force:true,maxRetries:5});
}
