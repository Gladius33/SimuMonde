// Instrumentation only: run against the verified reference outside Git.
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {World,PLACE_REGISTRY}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
console.log('seed\tcount\thour\tclinic\tmarket\twork\ttrust\tactivity\tx\ty\tdeadline\trng\tcancel');
for(const c of [[1,1,8,1,1,1,60],[731,2,8,1,1,1,60],[731,2,2,1,1,1,60],[42,2,12,1,1,0,60],[7,2,19,1,1,1,60],[731,2,19,1,1,1,75],[99,2,19,1,1,1,75],[4294967295,1,19,1,1,1,60],[8,1,19,0,0,0,60],[9,2,23,1,1,1,75]]){
 const [seed,count,hour,clinic,market,work,trust]=c;
 const w=new World(count,seed);w.time=hour*3600;w.householdTrust[0]=trust;w.chooseMarket=()=>market?PLACE_REGISTRY.get('market'):null;w.workplaceFor=()=>PLACE_REGISTRY.get('farm');
 w.effectiveCapacityOverride=id=>id==='clinic'?(clinic?null:0):id==='farm'?(work?null:0):null;
 let goal, cancel=0;w._occupancy={hasWaiting:()=>false,cancel:()=>{cancel++}};w._setDestination=(_i,x,y)=>{goal=[Math.fround(x),Math.fround(y)];return 600};w.decide(0);
 console.log([...c,w.activity[0],...goal,w.nextDecision[0],w.seed,cancel].join('\t'));
}
