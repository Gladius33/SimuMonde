// Instrumentation only: execute against the verified reference outside Git.
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
const {World}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
console.log('case\tx\ty\tgx\tgy\tcount\tcursor\tnode\tdt\tphysical\tclosed\tfraction\tout_x\tout_y\tout_cursor\tstate');
for(const c of [['direct',1100,740,1120,740,0,0,0,4,0,0,1],['local-cap',1100,740,1200,740,0,0,0,20,1,0,1],['arrival',1100,740,1104,740,0,0,0,20,0,0,1],['still',1100,740,1100,740,0,0,0,20,0,0,1],['zero-dt',1100,740,1120,740,0,0,0,0,0,0,1],['isolated',1100,740,1200,740,255,0,0,20,0,0,1],['advance-node',700,690,750,690,1,0,1,2,0,0,1],['near-node',699,690,750,690,1,0,1,2,0,0,1],['closed-near',699,690,750,690,1,0,1,2,0,1,1],['partial',1100,740,1120,740,0,0,0,2,1,1,.5],['blocked',1100,740,1120,740,0,0,0,2,1,1,0]]){
const [name,x,y,gx,gy,count,cursor,node,dt,physical,closed,fraction]=c;
const w=new World(1,93);w.x[0]=x;w.y[0]=y;w.goalX[0]=gx;w.goalY[0]=gy;w.routeCount[0]=count;w.routeCursor[0]=cursor;w.routeNodes[0]=node;w.nextDecision[0]=1e9;w.health[0]=100;w.hunger[0]=0;w.energy[0]=100;w.activity[0]=3;w.playerX=x;w.playerY=y;
if(closed)w.setRoadClosed(0,1,true);
// Closing can replan, so restore the controlled route after toggling the network.
w.x[0]=x;w.y[0]=y;w.goalX[0]=gx;w.goalY[0]=gy;w.routeCount[0]=count;w.routeCursor[0]=cursor;w.routeNodes[0]=node;w.nextDecision[0]=1e9;
if(physical)w._spatial={metrics:{budgetStops:0,arrivals:0,moveAttempts:0,moveBlocked:0,destinationAgentSeconds:0,waitAgentSeconds:0},fraction:()=>fraction,admit:()=>true,update:()=>{}};
w._agentStep(0,w.lastUpdate[0]+dt);
console.log([...c,w.x[0],w.y[0],w.routeCursor[0],w.state[0]].join('\t'));
}
