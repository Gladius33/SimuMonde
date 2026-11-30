// Reference instrumentation: isolate the needs stage of the historical world loop.
import { readFileSync } from 'node:fs';
import { World } from '../reference/javascript/src/core.mjs';
const src=readFileSync(new URL('../reference/javascript/src/core.mjs',import.meta.url),'utf8');
const start=src.indexOf('    this.hungerAcc[i]+=dt/750;');
const end=src.indexOf('    if(atDestination){',start);
if(start<0||end<0)throw Error('reference block missing');
const advance=new Function('i','dt','atDestination','clamp',src.slice(start,end));
const w=new World(6,731);
w._agentStep=function(i,now){const dt=Math.max(0,Math.min(now-this.lastUpdate[i],86400));this.lastUpdate[i]=now;this.activity[i]=i%3===0?3:i%3===1?6:0;advance.call(this,i,dt,true,(n,a,b)=>Math.max(a,Math.min(b,n)));};
w._serveDestinations=()=>{};w._economy=()=>{};
const bits=f=>new Uint32Array(new Float32Array([f]).buffer)[0];
function signature(){let hash=2166136261;for(let i=0;i<w.capacity;i++){for(const n of [w.hunger[i],w.energy[i],w.social[i],bits(w.hungerAcc[i]),bits(w.energyAcc[i]),bits(w.socialAcc[i]),w.lastUpdate[i]])hash=Math.imul(hash^(n>>>0),16777619)>>>0;}return hash;}
for(let i=1;i<=60;i++){
 w.speed=8;w.paused=i===7;w.setPlayer(i<=30?1100:0,i<=30?740:0);
 const real=i===3?.75:i===4?-.5:i===5?.125:.5;
 w.step(real);
 if([1,3,4,5,7,10,30,31,50,60].includes(i)) console.log([i,w.tickCount,w.time,w.paused?0:w.stats.near,w.paused?0:w.stats.medium,w.paused?0:w.stats.distant,w.paused?0:w.stats.simulated,signature()].join('\t'));
}
