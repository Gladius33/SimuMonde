import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const root = resolve(process.argv[2]);
const {World} = await import(pathToFileURL(resolve(root,'src/core.mjs')));
const {SpatialGrid} = await import(pathToFileURL(resolve(root,'src/spatial.mjs')));
const {Occupancy} = await import(pathToFileURL(resolve(root,'src/occupancy.mjs')));
const cases = [
 ['clear',1,0,0,0,50,50,0,200,0],
 ['partial-before-full-cell',33,108.2,100,1,1,1,0,200,0],
 ['distant-full-cell',33,118.5,100,0,50,50,0,200,0],
 ['closed-building',1,0,0,0,50,50,0,200,1],
 ['fifo-refusal',2,130,100,0,50,50,0,200,2],
 ['detour',1,0,0,0,150,50,1,200,3],
 ['arrival',1,0,0,0,50,50,0,106,0],
 ['collision',2,100.3,100,1,1,1,0,200,0],
 ['new-arrival',1,0,0,0,50,50,0,130,0],
];
console.log('case\tcount\totherX\totherY\tphysical\ttick\tstride\twasMoving\tgoalX\tbuilding\txBits\tyBits\tmoving\tarrivals\tattempts\tblocked\tcapacityStops\tprimaryCapacity\tprimaryCollision\tprimaryBudget\tdetours\tsteep\tdeferred\twaitSeconds\tdestinationSeconds\toccupants\tqueued');
for(const c of cases){
 const [name,n,bx,by,physical,tick,stride,moving,goal,building]=c;
 const w=new World(n,1);w.x.fill(bx);w.y.fill(by);w.x[0]=100;w.y[0]=100;
 w.health[0]=100;w.energy[0]=100;w.hunger[0]=0;w.social[0]=100;w.activity[0]=3;w.jobs[0]=0;
 w.nextDecision[0]=1e9;w.state[0]=moving;w.tickCount=tick;w.playerX=physical?100:1000;w.playerY=100;
 w._setDestination(0,goal,100);w._spatial=new SpatialGrid(2400,1600,n);w._spatial.rebuild(w.x,w.y);
 const places=building===0?[]:[{id:'test',kind:'market',x:110,y:building===3?99:90,w:40,h:building===3?2:20,maxOccupants:building===2?1:0}];
 w._occupancy=new Occupancy(places);w._occupancy.rebuild(w._spatial,w.x,w.y);w.time=28810;w._agentStep(0,w.time);
 const m=w._spatial.metrics;
 console.log([...c,new Uint32Array(w.x.buffer)[0],new Uint32Array(w.y.buffer)[0],w.state[0],m.arrivals,m.moveAttempts,m.moveBlocked,m.capacityStops,m.blockedPrimaryCapacity,m.blockedPrimaryCollision,m.blockedPrimaryBudget,m.detours,m.steepDetours,m.detoursDeferred,m.waitAgentSeconds,m.destinationAgentSeconds,w._occupancy.counts[0]??0,Number(w._occupancy.hasWaiting(0))].join('\t'));
}
