// Instrumentation of the frozen reference only. Usage: node scripts/generate-needs-lod-fixtures.mjs needs|lod
import {readFileSync} from 'node:fs';
import {World} from '../reference/javascript/src/core.mjs';
if (process.argv[2] === 'needs') {
  const src=readFileSync(new URL('../reference/javascript/src/core.mjs',import.meta.url),'utf8');
  const first=src.indexOf('    this.hungerAcc[i]+=dt/750;'),last=src.indexOf('    if(atDestination){',first);
  if(first<0||last<=first)throw Error('reference block not found');
  const step=new Function('i','dt','atDestination','clamp',src.slice(first,last)+'\nreturn [hungerDelta,energyDelta,socialDelta];');
  const w=new World(1,731);
  const bits=x=>new Uint32Array(new Float32Array([x]).buffer)[0];
  const clamp=(n,a,b)=>Math.max(a,Math.min(b,n));
  for(const [now,act,at] of [[28800,0,0],[28800.1,0,0],[29100,0,0],[29550,0,0],[30000,3,1],[31000,3,1],[32000,6,1],[34000,6,1],[34000,0,0],[37000,3,0],[137000,0,0],[138000,3,1],[140000,6,1]]){
    const dt=clamp(now-w.lastUpdate[0],0,86400);
    w.lastUpdate[0]=now;w.activity[0]=act;
    const d=step.call(w,0,dt,Boolean(at),clamp);
    console.log([now,act,at,dt,w.hunger[0],w.energy[0],w.social[0],bits(w.hungerAcc[0]),bits(w.energyAcc[0]),bits(w.socialAcc[0]),...d].join('\t'));
  }
} else if(process.argv[2]==='lod') {
  const w=new World(5,731);w.setPlayer(1000,700);
  w.x.set([1000,1259,1260,1799,1800]);w.y.fill(700);
  const calls=[];w._agentStep=i=>calls.push(i);w._serveDestinations=()=>{};w._economy=()=>{};
  for(let t=1;t<=50;t++){calls.length=0;w.step();if([1,2,3,4,5,6,7,8,9,10,49,50].includes(t))console.log([t,w.stats.near,w.stats.medium,w.stats.distant,calls.join(',')].join('\t'));}
} else throw Error('expected needs or lod');
