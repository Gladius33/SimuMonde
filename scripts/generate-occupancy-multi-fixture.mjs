// Instrumentation only: execute against the verified reference outside Git.
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {Occupancy}=await import(pathToFileURL(resolve(process.argv[2],'src/occupancy.mjs')));
const o=new Occupancy([{id:'a',x:10,y:10,w:10,h:10,maxOccupants:1},{id:'b',x:30,y:10,w:10,h:10,maxOccupants:1}]);
console.log('op\tid\tx\ty\tnx\tny\tnow\textra\tresult\tcounts\tqueues\tindex');
for(const c of [['move',0,0,15,15,15,0,0],['move',0,25,15,35,15,0,0],['admit',1,0,15,45,15,10,0],['admit',2,0,15,45,15,20,0],['admit',1,0,15,45,15,25,0],['cancel',2,0,0,0,0,26,0],['move',0,15,15,0,15,30,0],['admit',3,0,15,15,15,31,0],['admit',1,0,15,15,15,32,0],['admitted',1,0,15,15,15,32,0],['move',0,0,15,15,15,32,0],['prune',0,0,0,0,0,36,10],['limit',0,0,0,0,0,37,0],['admit',4,0,15,45,15,38,0],['cancel',4,0,0,0,0,39,0],['limit',0,0,0,0,0,40,1],['move',0,15,15,0,15,41,0],['admit',5,0,15,15,15,42,0]]){
const [op,id,x,y,nx,ny,now,extra]=c;let result='-';if(op==='move')o.moved(x,y,nx,ny);if(op==='admit')result=Number(o.admit(id,x,y,nx,ny,now));if(op==='cancel')o.cancel(id);if(op==='admitted')o.admitted(id,x,y,nx,ny);if(op==='prune')o.prune(now,extra);if(op==='limit')o.setLimit(id,extra);
const q=o.exportWaiting().map(([p,rows])=>p+'='+rows.map(([i,f,l=f])=>`${i}:${f}:${l}`).join(',')).join(';')||'-';const idx=Array.from({length:6},(_,i)=>[i,[...o.waitingPlaces(i)].sort()]).filter(([,p])=>p.length).map(([i,p])=>i+'='+p.join(',')).join(';')||'-';console.log([...c,result,Array.from(o.counts).join(','),q,idx].join('\t'));
}
