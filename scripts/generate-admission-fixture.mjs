// Instrumentation only: execute against the verified reference outside Git.
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const {Occupancy}=await import(pathToFileURL(resolve(process.argv[2],'src/occupancy.mjs')));
const o=new Occupancy([{id:'a',x:10,y:10,w:10,h:10,maxOccupants:1}]);
o.moved(0,0,15,15);
console.log('op\tid\tnow\tttl\tqueue');
for(const [op,id,now,ttl] of [['request',0,1,0],['request',1,2,0],['request',2,3,0],['request',1,8,0],['request',1,5,0],['cancel',1,9,0],['request',1,10,0],['cancel',0,11,0],['cancel',9,11,0],['prune',0,13,10],['prune',0,14,10],['request',3,15,0],['request',4,16,0],['request',3,20,0],['prune',0,26,10],['prune',0,27,10],['clear',0,28,0],['request',0,29,0],['cancel',0,30,0],['request',4,31,0]]){
 if(op==='request')o.admit(id,0,15,15,15,now);
 else if(op==='cancel')o.cancel(id);
 else if(op==='prune')o.prune(now,ttl);
 else if(op==='clear'){o.setLimit(0,0);o.setLimit(0,1);}
 const rows=o.exportWaiting()[0]?.[1]??[];
 console.log([op,id,now,ttl,rows.map(([id,first,last=first])=>`${id}:${first}:${last}`).join(',')||'-'].join('\t'));
}
