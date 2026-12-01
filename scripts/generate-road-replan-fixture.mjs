import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {World}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
const cases=[
 ['isolate',0,690,700,690,0,255,255,0,1,1],
 ['reopen',0,690,700,690,0,0,1,0,1,0],
 ['unaffected',0,1030,700,1030,1,255,255,0,1,1],
 ['direct-replan',350,680,350,800,0,255,255,0,1,1],
 ['settled',350,680,351,680,0,255,255,0,1,1],
 ['later-edge',0,690,1600,690,1,255,255,1,2,1],
 ['valid-open',0,1030,700,1030,1,0,1,0,1,0],
 ['unchanged',0,1030,700,1030,1,0,1,1,0,1],
];
console.log('case\tx\ty\tgoalX\tgoalY\tcursor\tinitialA\tinitialB\ta\tb\tclosed\tchanged\treplanned\tcount\tnewCursor\tnodes');
for(const c of cases){
 const [name,x,y,gx,gy,cursor,ia,ib,a,b,closed]=c;
 const w=new World(1,1);
 if(ia!==255)w.setRoadClosed(ia,ib,true);
 w.x[0]=x;w.y[0]=y;w._setDestination(0,gx,gy);w.routeCursor[0]=cursor;
 const set=w._setDestination.bind(w);let replanned=0;
 w._setDestination=(...args)=>{replanned++;return set(...args);};
 const changed=w.setRoadClosed(a,b,Boolean(closed));
 const count=w.routeCount[0];const nodes=count===0||count===255?'-':Array.from(w.routeNodes.slice(0,count)).join(',');
 console.log([...c,Number(changed),replanned,count,w.routeCursor[0],nodes].join('\t'));
}
