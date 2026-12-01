// Instrumentation only: execute against the verified reference outside Git.
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
const {World}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
console.log('case\ttick\tprior_state\tclosed\tgoal_x\taccept_call\tbudget\tout_x\tout_y\tstate\tdetours\tsteep\tdeferred\tchecks');
for(const c of [['first',0,1,0,1200,2,0],['opposite',0,1,0,1200,3,0],['steep',0,1,0,1200,4,0],['steep-other',0,1,0,1200,5,0],['deferred',1,0,0,1200,2,0],['closed',0,1,1,1200,2,0],['near-final',0,1,0,1117,2,0],['budget-no-steep',0,1,0,1200,4,1],['alternate-phase',9,1,0,1200,2,0]]){
 const [name,tick,prior,closed,goal,accept,budget]=c;
 const w=new World(1,93);if(closed)w.setRoadClosed(0,1,true);w.x[0]=1100;w.y[0]=740;w.goalX[0]=goal;w.goalY[0]=740;w.routeCount[0]=0;w.routeCursor[0]=0;w.state[0]=prior;w.tickCount=tick;w.nextDecision[0]=1e9;w.health[0]=100;w.hunger[0]=0;w.energy[0]=100;w.activity[0]=3;w.playerX=1100;w.playerY=740;
 const m={budgetStops:0,arrivals:0,moveAttempts:0,moveBlocked:0,destinationAgentSeconds:0,waitAgentSeconds:0,detours:0,steepDetours:0,detoursDeferred:0};let calls=0;
 w._spatial={metrics:m,fraction:()=>{calls++;if(calls===1&&budget)m.budgetStops++;return Number(calls===accept)},admit:()=>true,update:()=>{}};
 w._agentStep(0,w.lastUpdate[0]+4);
 console.log([...c,w.x[0],w.y[0],w.state[0],m.detours,m.steepDetours,m.detoursDeferred,calls].join('\t'));
}
