// Instrumentation only: execute against the verified reference outside Git.
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
const root=resolve(process.argv[2]);
const {Occupancy}=await import(pathToFileURL(resolve(root,'src/occupancy.mjs')));
const {SpatialGrid}=await import(pathToFileURL(resolve(root,'src/spatial.mjs')));
const places=[{id:'a',x:10,y:10,w:10,h:10,maxOccupants:1},{id:'b',x:18,y:10,w:10,h:10,maxOccupants:1}];
const o=new Occupancy(places),g=new SpatialGrid(100,100,3),x=[15,19,80],y=[15,15,80];
g.rebuild(x,y);o.rebuild(g,x,y);
console.log('op\tid\tx\ty\tgx\tgy\tcounts\tqueues');
function row(op,id,px,py,gx,gy){console.log([op,id,px,py,gx,gy,[...o.counts].join(','),o.exportWaiting().map(([p,rs])=>p+'='+rs.map(([id,f,l=f])=>`${id}:${f}:${l}`).join(',')).join(';')||'-'].join('\t'));}
row('rebuild',0,0,0,0,0);
o.admit(2,0,15,40,15,1);row('admit',2,0,15,40,15);
o.cancelDistant(2,60,15,25,15);row('distant',2,60,15,25,15);
o.cancelDistant(2,100,100,25,15);row('distant',2,100,100,25,15);
o.cancelDistant(2,100,100,100,100);row('distant',2,100,100,100,100);
o.admit(2,0,15,40,15,2);row('admit2',2,0,15,40,15);
o.moved(19,15,90,90);x[1]=90;y[1]=90;g.update(1,90,90);row('move',1,19,15,90,90);
o.rebuild(g,x,y);row('rebuild',0,0,0,0,0);
o.cancelDistant(2,100,100,15,15);row('distant',2,100,100,15,15);
