// Instrumentation only: run against the verified reference outside Git.
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {World,PLACE_REGISTRY}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
console.log('current\tselected\tcount\tcursor\tdistance_sq\tgoal_matches\tat_workplace\tqueued\tretained\tdraws\tcancelled');
for(const c of [[1,1,0,0,0,1,1,0],[1,1,0,0,18,1,1,0],[1,1,0,0,19,1,1,0],[1,1,1,0,0,1,1,0],[1,1,255,0,0,1,1,0],[1,1,0,0,0,0,0,0],[4,4,0,0,0,1,0,1],[4,4,1,0,0,1,0,1],[4,4,255,0,0,1,0,1],[4,5,0,0,0,1,0,1],[4,4,0,0,0,0,0,1],[3,3,0,0,0,1,0,1],[6,6,0,0,0,1,0,1]]){
 const [current,selected,count,cursor,offset,match,atWork,queued]=c;
 const w=new World(1,731);w.time=10*3600;w.activity[0]=current;w.health[0]=selected===5?20:100;w.hunger[0]=selected===4?95:0;w.energy[0]=selected===3?10:100;w.social[0]=selected===6?10:100;w.jobs[0]=selected===1?1:0;w.employer[0]=w.jobs[0];
 const place=PLACE_REGISTRY.get(({1:'farm',4:'market',5:'clinic',6:'park'})[selected]);w.chooseMarket=()=>PLACE_REGISTRY.get('market');w.workplaceFor=()=>PLACE_REGISTRY.get('farm');
 const gx=match?(place?place.x+40:w.homeX[0]):100,gy=match?(place?place.y+40:w.homeY[0]):100;
 w.goalX[0]=gx;w.goalY[0]=gy;w.x[0]=gx+offset;w.y[0]=gy;w.routeCount[0]=count;w.routeCursor[0]=cursor;
 let draws=0,cancelled=0,plans=0;w.rand=()=>{draws++;return 0.1};w._occupancy={hasWaiting:()=>!!queued,cancel:()=>{cancelled++}};w._setDestination=()=>{plans++;return 100};w.decide(0);
 console.log([current,selected,count,cursor,offset*offset,match,atWork,queued,Number(plans===0),draws,cancelled].join('\t'));
}
