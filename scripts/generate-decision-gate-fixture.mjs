// Instrumentation only: run against the verified reference outside Git.
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {World,PLACE_REGISTRY}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
const base=[3,100,0,80,1,1,1,1,0,1,1,1,0,0,0,0,0,0];
const cases=[{}, {17:1}, {2:95,10:0,11:0}, {2:95}, {2:85}, {2:86}, {1:44,2:95,3:10}, {0:5,1:30,2:95,3:10}, {0:5,1:60,12:1,17:1}, {0:5,1:75,12:1,17:1}, {0:5,1:60,6:0,12:1}, {3:16,2:75}, {3:16,2:74}, {3:17}, {0:1,5:0,14:255}, {14:255,17:1}, {0:4,2:90,9:0,12:1,13:1,17:1}, {0:4,2:90,8:1,9:0,12:1,13:1,17:1}, {0:4,2:90,1:44,12:1,13:1}, {0:4,2:49,12:1,13:1,17:1}, {0:4,2:50,12:1,13:1,17:1}, {0:4,2:90,12:1,13:1,16:18,17:1}, {0:4,2:90,12:1,13:1,16:19,17:1}, {0:4,2:90,12:1,13:1,14:1,17:1}, {0:4,2:90,12:1,13:1,10:0,17:1}, {0:4,2:90,7:0}, {0:4,2:90,8:1,9:0,11:0}, {0:4,2:90,12:0,13:1,17:1}];
console.log('activity\thealth\thunger\tenergy\temployed\twork_open\tclinic_open\tmarket_open\talternate\tstock\taccess\tfood_possible\tinside_clinic\tinside_market\tqueued\troute_count\tcursor\tdistance_sq\tdue\tdecide');
for(const patch of cases){
 const c=base.slice();for(const [k,v] of Object.entries(patch))c[k]=v;
 const [activity,health,hunger,energy,employed,workOpen,clinicOpen,marketOpen,alternate,stock,access,eligible,inside,queued,count,cursor,offset,due]=c;
 const w=new World(1,731),market=PLACE_REGISTRY.get('market'),clinic=PLACE_REGISTRY.get('clinic'),work=PLACE_REGISTRY.get('farm');
 w.activity[0]=activity;w.health[0]=health;w.hunger[0]=hunger;w.energy[0]=energy;w.jobs[0]=employed;w.employer[0]=employed;
 w.food=stock?10:0;if(alternate)w.marketAccounts.set('market-east',{stock:10,cash:0,price:2});
 w.marketDestination=()=>market;w.chooseMarket=()=>eligible?market:null;w.canAccessFood=()=>!!access;w.workplaceFor=()=>work;
 w.effectiveCapacityOverride=id=>({clinic:clinicOpen,market:marketOpen,farm:workOpen}[id]===0?0:null);
 const p=activity===5?clinic:market;const x=inside?p.x+30:100,y=inside?p.y+30:100;
 w.x[0]=x;w.y[0]=y;w.goalX[0]=x+offset;w.goalY[0]=y;w.routeCount[0]=count;w.routeCursor[0]=cursor;
 if(queued)w.serviceWaiting.set(1,w.time);w.nextDecision[0]=w.time+(due?0:1000);
 let calls=0;w.decide=()=>{calls++};w._agentStep(0,w.time);
 console.log([activity,health,hunger,energy,employed,workOpen,clinicOpen,marketOpen,alternate,stock,access,alternate?eligible:Number(!!(marketOpen&&stock&&access)),Number(inside&&activity===5),Number(inside&&activity!==5),queued,count,cursor,offset*offset,due,calls].join('\t'));
}
