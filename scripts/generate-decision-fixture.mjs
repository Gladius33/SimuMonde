// Instrumentation only: run against the verified reference outside Git.
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {World,PLACE_REGISTRY}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
const cases = [[8,44,10,99,10,1,1,1,1,0.1,0],[8,45,10,99,10,1,1,1,1,0.1,300],[8,44,10,99,10,1,0,1,1,0.1,500],[8,44,10,99,10,1,0,0,1,0.1,1000],[8,100,24,74,10,1,1,1,1,0.1,0],[8,100,25,74,10,1,1,1,1,0.1,0],[5.999,100,100,0,10,1,1,1,1,0.1,0],[6,100,100,0,10,1,1,1,1,0.1,0],[7.999,100,100,0,43,1,1,1,1,0.1,0],[8,100,100,0,43,1,1,1,1,0.1,0],[17.999,100,100,0,43,1,1,1,1,0.1,0],[18,100,100,0,43,1,1,1,1,0.35,300],[18,100,100,0,43,1,1,1,1,0.36,300],[18,100,100,0,42,1,1,1,1,0.99,300],[21.999,100,100,0,43,1,1,1,1,0.1,300],[22,100,100,0,43,1,1,1,1,0.1,300],[12,100,100,75,43,1,1,0,1,0.1,300],[12,100,100,75,43,1,1,1,1,0.1,300],[12,100,100,0,42,1,1,1,0,0.1,300],[12,100,100,0,43,0,1,1,1,0.1,300],[24,100,100,0,43,1,1,1,1,0.1,1000],[30,100,100,0,42,1,1,1,1,0.1,1000]];
console.log('hour\thealth\tenergy\thunger\tsocial\tjob\tclinic\tmarket\twork\tdraw\tdistance\tactivity\tselection_draws\tdelay');
for(const c of cases){
 const [hour,h,e,u,s,j,cl,m,w,d,dist]=c;
 const a=new World(1,731);a.time=hour*3600;
 a.health[0]=h;a.energy[0]=e;a.hunger[0]=u;a.social[0]=s;a.jobs[0]=j;a.employer[0]=j;
 a.householdBond=()=>0;a.chooseMarket=()=>m?PLACE_REGISTRY.get('market'):null;
 a.effectiveCapacityOverride=id=>id==='clinic'?(cl?null:0):w?null:0;
 let draws=0;a.rand=()=>{draws++;return d};a._setDestination=()=>dist;a.decide(0);
 const act=a.activity[0];
 console.log([...c,act,draws-(act===3?1:3),a.nextDecision[0]-a.time].join('\t'));
}
