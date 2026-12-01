// Instrumentation only: execute against the verified reference outside Git.
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
const {SpatialGrid}=await import(pathToFileURL(resolve(process.argv[2],'src/spatial.mjs')));
console.log('case\tfraction\tqueries\tchecks\tbudget\tblocked\tcapacity\toccupied\tmax\ttotal');
for(const name of ['cross','departure','overlap-out','overlap-in','moved-away','zero','budget','capacity']){
 let x=[1,5],y=[2,2],tx=9,ty=2;
 if(name==='departure')tx=0;
 if(name==='overlap-out'||name==='overlap-in'){x[0]=4.8;tx=name==='overlap-out'?4:6;}
 if(name==='zero')tx=1;
 if(name==='budget'){x=Array(515).fill(5);y=Array(515).fill(5);x[0]=1;y[0]=4.1;tx=6;ty=4.1;}
 if(name==='capacity'){x=Array(34).fill(5);y=Array(34).fill(5);x[33]=1;}
 x=Float32Array.from(x);y=Float32Array.from(y);const g=new SpatialGrid(20,20,x.length);g.rebuild(x,y);
 if(name==='moved-away'){x[1]=15;g.update(1,15,2);}
 let f=name==='capacity'?Number(g.admit(33,5,5)):g.fraction(0,x[0],y[0],tx,ty,x,y);
 let m=g.metrics,d=g.density();console.log([name,f,m.queries,m.checks,m.budgetStops,m.blocked,m.capacityStops,d.occupied,d.max,d.total].join('\t'));
}
