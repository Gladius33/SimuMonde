import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {World}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
const w=new World(3,1);
w.x.set([100,500,1000]);w.y.fill(100);w.state.fill(0);
w.health.fill(100);w.hunger.fill(20);w.energy.fill(60);w.social.fill(55);w.activity.set([3,6,3]);w.jobs.fill(0);
w.nextDecision.fill(1e9);w.setPlayer(100,100);
w.occupancyPlaces=()=>[];w._serveDestinations=()=>{};w._economy=()=>{};
for(let i=0;i<3;i++)w._setDestination(i,w.x[i]+100,100);
const bits=a=>new Uint32Array(a.buffer);
console.log('tick\thunger0\thunger1\thunger2\tenergy0\tenergy1\tenergy2\tsocial0\tsocial1\tsocial2\thungerBits0\thungerBits1\thungerBits2\tenergyBits0\tenergyBits1\tenergyBits2\tsocialBits0\tsocialBits1\tsocialBits2');
for(let i=1;i<=55;i++){
 w.step(.5);
 if([1,2,5,6,10,25,49,50,52,55].includes(i))console.log([w.tickCount,...w.hunger,...w.energy,...w.social,...bits(w.hungerAcc),...bits(w.energyAcc),...bits(w.socialAcc)].join('\t'));
}
