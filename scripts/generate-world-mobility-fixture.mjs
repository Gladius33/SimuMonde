import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {World}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
const w=new World(3,1);
w.x.set([100,500,1000]);w.y.fill(100);w.state.fill(0);
w.health.fill(100);w.hunger.fill(0);w.energy.fill(100);w.social.fill(100);w.activity.fill(3);w.jobs.fill(0);
w.nextDecision.fill(1e9);w.setPlayer(100,100);
w.occupancyPlaces=()=>[];w._serveDestinations=()=>{};w._economy=()=>{};
for(let i=0;i<3;i++)w._setDestination(i,w.x[i]+100,100);
const bits=new Uint32Array(w.x.buffer);
console.log('tick\ttime\tnear\tmedium\tdistant\tsimulated\tx0\tx1\tx2\tlast0\tlast1\tlast2\tmoving0\tmoving1\tmoving2');
for(let i=1;i<=55;i++){
 w.step(.125);
 if([1,2,5,6,10,25,49,50,52,55].includes(i))console.log([w.tickCount,w.time,w.stats.near,w.stats.medium,w.stats.distant,w.stats.simulated,...bits,...w.lastUpdate,...w.state].join('\t'));
}
