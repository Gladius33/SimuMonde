// Instrumentation only: execute against the verified reference outside Git.
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
const {World}=await import(pathToFileURL(resolve(process.argv[2],'src/core.mjs')));
console.log('x\ty\ttx\tty\tclosed\tcount\tpath\tdistance');
for(const [x,y,tx,ty,c] of [[100,100,200,200,[]],[0,690,2400,1030,[]],[700,690,1600,1030,[]],[700,690,1600,1030,[16]],[0,690,2400,1030,[1]],[100,600,100,800,[1]],[500,600,500,800,[1]],[700,690,1000,690,[1,16,20,24]],[100,100,100,100,[]],[2400,690,0,1030,[46,121]],[700,0,1600,1600,[]]]){
const w=new World(1,1);w.x[0]=x;w.y[0]=y;w.closedRoads=new Set(c);const d=w._setDestination(0,tx,ty);
console.log([x,y,tx,ty,c.join(',')||'-',w.routeCount[0],w.routeCount[0]===255?'-':Array.from(w.routeNodes.slice(0,w.routeCount[0])).join(',')||'-',d].join('\t'));
}
