"""Exact stationary household resume using the pinned legacy serializer and native social owner."""

import csv
import hashlib
import io
import json
import os
import runpy
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

ARCHIVE = os.environ.get("SIMUMONDE_REFERENCE_ZIP")
BINARY = os.environ.get("SIMUMONDE_SOCIAL_BIN")
NODE = shutil.which("node")
TOOLS = Path(os.environ.get("SIMUMONDE_SOCIAL_TOOLS_DIR", Path(__file__).resolve().parents[1])).resolve()
SCRIPT = TOOLS / "migrate-pinned-legacy-social.py"
ZIP_PIN = "0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab"
NODE_CASE = r"""
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync} from 'node:fs';
import {World,PLACES} from './src/core.mjs';
for (const [label, partnerX, expected] of [['contact',110,75],['separation',500,74]]) {
  const w=new World(2);
  assert.equal(w.time,28800);
  w.speed=8;w.playerX=100;w.playerY=100;w.jobs.fill(0);w.employer.fill(0);w.health.fill(100);w.energy.fill(100);w.hunger.fill(0);
  w.x.set([100,partnerX]);w.y.fill(100);w.goalX.set([100,partnerX]);w.goalY.fill(100);
  w.nextDecision.fill(w.time+1000);w.lastUpdate.fill(w.time);
  w.homeX.set([101,partnerX+1]);w.homeY.fill(101);
  w.routeCount.fill(0);w.routeCursor.fill(0);w.routeNodes.fill(0);w.state.fill(0);
  w.activity.set([6,0]);w.social.set([50,55]);w.socialAcc.set([0.75,-0.125]);
  w.adjustHouseholdBond(0,14);
  const bytes=JSON.stringify(w.serialize());
  const saved=JSON.parse(bytes);
  const reopened=World.deserialize(saved);
  assert.equal(reopened.householdBond(1),74);
  assert.deepEqual([...reopened.socialAcc],[0.75,-0.125]);
  // One selected contact update, not an ordinary full-World tick.
  reopened._agentStep(0,28848);
  assert.equal(reopened.householdBond(0),expected);
  const bits=new Uint32Array(new Float32Array([reopened.socialAcc[0]]).buffer)[0];
  writeFileSync(label+'.json',bytes,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify({expected,bits,social:reopened.social[0]}),{flag:'wx'});
}
for (const [label, gx, gy] of [['direct-east',152,100],['direct-north',100,152]]) {
  const w=new World(2);
  w.speed=8;w.playerX=100;w.playerY=100;w.jobs.fill(0);w.employer.fill(0);
  w.health.fill(100);w.energy.fill(100);w.hunger.fill(0);
  w.x.set([100,224]);w.y.set([100,224]);w.goalX.set([gx,224]);w.goalY.set([gy,224]);
  w.homeX.set([101,gx]);w.homeY.set([101,gy]);
  w.nextDecision.fill(w.time+1000);w.activity.set([6,0]);w.social.set([50,55]);
  w.adjustHouseholdBond(0,14);
  w.step(0.5);
  assert.equal(w.state[0],1);
  assert.equal(w.routeCount[0],0);
  const bytes=JSON.stringify(w.serialize());
  const observed=(active)=>[active.time,active.tickCount,active.x[0],active.y[0],
    active.goalX[0],active.goalY[0],active.householdBond(0),active.activity[0],active.state[0]];
  const steps=[observed(w)];
  const restored=World.deserialize(JSON.parse(bytes));
  for (let i=0;i<2;++i) {
    w.step(0.5); restored.step(0.5);
    assert.deepEqual(observed(w),observed(restored));
    steps.push(observed(restored));
  }
  writeFileSync(label+'.json',bytes,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(steps),{flag:'wx'});
}
for (const [label,x,y,gx,gy,preadvance] of [
  ['routed-detour',350,430,1080,655,1], ['routed-after-waypoint',694,690,1500,690,2]]) {
  const w=new World(2);w.speed=8;w.playerX=x;w.playerY=y;w.jobs.fill(0);w.employer.fill(0);
  w.health.fill(100);w.energy.fill(100);w.hunger.fill(0);
  w.x.set([x,gx]);w.y.set([y,gy]);w.goalX.set(w.x);w.goalY.set(w.y);
  w.homeX.set([x,gx]);w.homeY.set([y,gy]);w.social.set([32,100]);
  w.adjustHouseholdBond(0,20);w.nextDecision.set([w.time,w.time+3000]);
  for(let i=0;i<preadvance;++i) w.step(.5);
  assert.equal(w.activity[0],6);
  assert.equal(w.state[0],1);
  assert.equal(w.goalX[0],gx);
  assert.equal(w.goalY[0],gy);
  assert.ok(w.routeCount[0]>1&&w.routeCount[0]<255);
  if(preadvance===2) assert.equal(w.routeCursor[0],1);
  const bytes=JSON.stringify(w.serialize());
  const restored=World.deserialize(JSON.parse(bytes));
  const seen=w=>({
    time:w.time,tick:w.tickCount,x:w.x[0],y:w.y[0],goal_x:w.goalX[0],goal_y:w.goalY[0],
    bond:w.householdBond(0),activity:w.activity[0],seed:w.seed,deadline:w.nextDecision[0],
    cursor:w.routeCursor[0],count:w.routeCount[0]
  });
  const steps=[seen(w)];
  for(let i=0;i<2;++i){
    w.step(.5);restored.step(.5);
    assert.deepEqual(seen(w),seen(restored));
    steps.push(seen(restored));
  }
  writeFileSync(label+'.json',bytes,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(steps),{flag:'wx'});
}

for (const [label,x,y,hx,hy,stepsBeforeSave] of [
  ['routed-night-detour',350,430,1080,655,1],
  ['routed-night-after-waypoint',694,690,1500,690,2],
  ['routed-night-closed-edge',20,690,1080,655,1]
]) {
  const w=new World(2);w.time=23*3600;w.speed=8;w.playerX=x;w.playerY=y;
  w.jobs.fill(0);w.employer.fill(0);w.health.fill(100);w.energy.set([90,100]);
  w.energyAcc[0]=0.4;w.hunger.fill(0);w.social.set([53,55]);
  w.x.set([x,1800]);w.y.set([y,1300]);w.goalX.set(w.x);w.goalY.set(w.y);
  w.homeX.set([hx,1800]);w.homeY.set([hy,1300]);w.lastUpdate.fill(w.time);
  w.nextDecision.set([w.time,w.time+3000]);
  const closed=label==='routed-night-closed-edge';
  if(closed) w.setRoadClosed(1,2,true);
  for(let i=0;i<stepsBeforeSave;++i) w.step(.5);
  assert.equal(w.activity[0],3);
  assert.equal(w.state[0],1);
  assert.deepEqual([w.goalX[0],w.goalY[0]],[hx,hy]);
  assert.ok(w.routeCount[0]>1);
  if(stepsBeforeSave===2) assert.equal(w.routeCursor[0],1);
  if(closed){
    assert.deepEqual(w.serialize().closedRoads,[16]);
    assert.deepEqual([...w.routeNodes.slice(0,w.routeCount[0])],[0,1,6,7,2]);
  }
  const bytes=JSON.stringify(w.serialize());
  const restored=World.deserialize(JSON.parse(bytes));
  const seen=w=>({
    time:w.time,tick:w.tickCount,x:w.x[0],y:w.y[0],goal_x:w.goalX[0],goal_y:w.goalY[0],
    bond:w.householdBond(0),activity:w.activity[0],seed:w.seed,deadline:w.nextDecision[0],
    energy:w.energy[0],remainder_bits:new Uint32Array(new Float32Array([w.energyAcc[0]]).buffer)[0]
  });
  const steps=[seen(w)];
  for(let i=0;i<(closed?6:2);++i){
    w.step(.5);restored.step(.5);
    assert.deepEqual(seen(w),seen(restored));
    steps.push(seen(restored));
  }
  if(closed) assert.ok(w.routeCursor[0]>0);
  writeFileSync(label+'.json',bytes,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(steps),{flag:'wx'});
}
{
  let w=new World(2),h=PLACES.find(v=>v.id==='homes');
  w.time=23*3600;w.speed=8;w.playerX=h.x;w.playerY=h.y;
  w.jobs.fill(0);w.employer.fill(0);w.health.fill(100);w.energy.set([90,90]);
  w.energyAcc[0]=0.4;w.hunger.fill(0);w.social.set([53,55]);
  w.x.set([1648,1669]);w.y.set([291,299]);w.goalX.set(w.x);w.goalY.set(w.y);
  w.homeX.set([1655,1644]);w.homeY.set(w.y);w.lastUpdate.fill(w.time);
  w.nextDecision.set([w.time,w.time]);w.setBuildingCapacity('homes',1);
  const reopened=w=>World.deserialize(JSON.parse(JSON.stringify(w.serialize())));
  w.step(.5);w=reopened(w);w.step(.5);w=reopened(w);
  assert.deepEqual(w.serialize().admissionWaiting,[['homes',[[0,82848,82896]]]]);
  assert.equal(w.state[0],0);
  assert.notEqual(w.goalX[0],w.x[0]);
  const seen=w=>({
    time:w.time,tick:w.tickCount,x:[...w.x],y:[...w.y],goal_x:[...w.goalX],goal_y:[...w.goalY],
    bond:w.householdBond(0),activity:[...w.activity],seed:w.seed,deadline:[...w.nextDecision],
    energy:[...w.energy],energy_bits:[...new Uint32Array(new Float32Array(w.energyAcc).buffer)],
    waits:w.serialize().admissionWaiting
  });
  writeFileSync('base-home-admission.json',JSON.stringify(w.serialize()),{flag:'wx'});
  let paused=reopened(w);paused.speed=2.75;paused.paused=true;paused=reopened(paused);
  writeFileSync('base-home-paused.json',JSON.stringify(paused.serialize()),{flag:'wx'});
  const stopped=seen(paused);paused.step(.5);paused=reopened(paused);
  assert.deepEqual(seen(paused),stopped);
  paused.paused=false;
  const resumed=[seen(paused)];
  for(let i=0;i<5;i++){paused.step(.5);paused=reopened(paused);resumed.push(seen(paused));}
  assert.deepEqual(resumed.map(row=>row.time),[82896,82912.5,82929,82945.5,82962,82978.5]);
  assert.ok(resumed.slice(1).some(row=>row.waits.length));
  assert.ok(resumed.slice(1).some(row=>!row.waits.length));
  writeFileSync('base-home-paused.expected.json',JSON.stringify(resumed),{flag:'wx'});
  const trace=[seen(w)];
  for(let i=0;i<3;i++){
    w.step(.5);w=reopened(w);trace.push(seen(w));
    if(i===1){
      assert.deepEqual([...w.state],[1,1]);
      writeFileSync('base-home-arrived-transient.json',JSON.stringify(w.serialize()),{flag:'wx'});
    }
    if(i===2){
      assert.deepEqual([...w.state],[0,0]);
      assert.deepEqual(w.serialize().admissionWaiting,[]);
      assert.deepEqual(w.serialize().capacityOverrides,[['homes',1]]);
      writeFileSync('base-home-drained.json',JSON.stringify(w.serialize()),{flag:'wx'});
    }
  }
  assert.deepEqual(trace.map(s=>s.waits),[[['homes',[[0,82848,82896]]]],
    [['homes',[[0,82848,82944]]]],[],[]]);
  assert.deepEqual(trace[1].energy,[91,90]);
  assert.deepEqual(trace[2].x,[1655,1644]);
  writeFileSync('base-home-admission.expected.json',JSON.stringify(trace),{flag:'wx'});
}

{
  let w=new World(4),h=PLACES.find(v=>v.id==='homes');
  w.time=23*3600;w.speed=8;w.playerX=h.x;w.playerY=h.y;
  w.jobs.fill(0);w.employer.fill(0);w.health.fill(100);w.energy.set([90,90,90,100]);
  w.energyAcc[0]=0.4;w.hunger.fill(0);w.social.set([53,55,50,59]);
  w.x.set([1648,1669,1450,1800]);w.y.set([291,299,420,1300]);
  w.goalX.set(w.x);w.goalY.set(w.y);w.homeX.set([1655,1644,1080,1800]);
  w.homeY.set([291,299,655,1300]);w.lastUpdate.fill(w.time);
  w.nextDecision.set([w.time,w.time,w.time,w.time+3000]);w.setBuildingCapacity('homes',1);
  const reopened=w=>World.deserialize(JSON.parse(JSON.stringify(w.serialize())));
  w.step(.5);w=reopened(w);w.step(.5);w=reopened(w);
  assert.deepEqual(w.serialize().admissionWaiting,[['homes',[[0,82848,82896]]]]);
  assert.deepEqual([...w.routeCount],[0,0,2,0]);
  assert.deepEqual([...w.routeNodes.slice(24,26)],[3,2]);
  const seen=w=>({time:w.time,tick:w.tickCount,x:[...w.x],y:[...w.y],
    goal_x:[...w.goalX],goal_y:[...w.goalY],activity:[...w.activity],
    seed:w.seed,deadline:[...w.nextDecision],energy:[...w.energy],
    energy_bits:[...new Uint32Array(new Float32Array(w.energyAcc).buffer)],
    waits:w.serialize().admissionWaiting});
  writeFileSync('base-home-mixed.json',JSON.stringify(w.serialize()),{flag:'wx'});
  const trace=[seen(w)];
  for(let i=0;i<5;i++){w.step(.5);w=reopened(w);trace.push(seen(w));}
  assert.deepEqual(trace.map(s=>s.waits),[[['homes',[[0,82848,82896]]]],
    [['homes',[[0,82848,82944]]]],[],[],[],[]]);
  assert.notEqual(trace[0].x[2],trace[5].x[2]);
  writeFileSync('base-home-mixed.expected.json',JSON.stringify(trace),{flag:'wx'});
}

{
  let w=new World(4),h=PLACES.find(v=>v.id==='homes');
  w.time=23*3600;w.speed=8;w.playerX=h.x;w.playerY=h.y;
  w.jobs.fill(0);w.employer.fill(0);w.health.fill(100);w.energy.set([90,90,90,100]);
  w.energyAcc[0]=0.4;w.hunger.fill(0);w.social.set([53,55,50,59]);
  w.x.set([1648,1669,1450,1800]);w.y.set([291,299,420,1300]);
  w.goalX.set(w.x);w.goalY.set(w.y);w.homeX.set([1650,1644,1080,1800]);
  w.homeY.set([291,299,655,1300]);w.lastUpdate.fill(w.time);
  w.nextDecision.set([w.time,w.time,w.time,w.time+3000]);w.setBuildingCapacity('homes',1);
  const reopened=w=>World.deserialize(JSON.parse(JSON.stringify(w.serialize())));
  w.step(.5);w=reopened(w);
  assert.deepEqual([...w.routeNodes.slice(24,26)],[3,2]);
  w.setRoadClosed(2,3,true);w=reopened(w);
  assert.deepEqual(w.serialize().closedRoads,[31]);
  assert.deepEqual([...w.routeNodes.slice(24,28)],[3,8,7,2]);
  w.step(.5);w=reopened(w);
  assert.deepEqual(w.serialize().admissionWaiting,[['homes',[[0,82848,82896]]]]);
  assert.equal(w.state[0],0);
  const seen=w=>({time:w.time,tick:w.tickCount,x:[...w.x],y:[...w.y],
    goal_x:[...w.goalX],goal_y:[...w.goalY],activity:[...w.activity],
    seed:w.seed,deadline:[...w.nextDecision],energy:[...w.energy],
    energy_bits:[...new Uint32Array(new Float32Array(w.energyAcc).buffer)],
    waits:w.serialize().admissionWaiting});
  writeFileSync('base-home-closed.json',JSON.stringify(w.serialize()),{flag:'wx'});
  const trace=[seen(w)];
  for(let i=0;i<5;i++){w.step(.5);w=reopened(w);trace.push(seen(w));}
  assert.deepEqual(trace.map(s=>s.waits),[[['homes',[[0,82848,82896]]]],
    [['homes',[[0,82848,82944]]]], [['homes',[[0,82848,82992]]]],[],[],[]]);
  assert.notEqual(trace[0].x[2],trace[5].x[2]);
  writeFileSync('base-home-closed.expected.json',JSON.stringify(trace),{flag:'wx'});
}
for (const [label, hx, hy, energy, remainder] of [
  ['home-east',124,100,100,0],['home-north',100,124,100,0],
  ['energy-east',124,100,90,0.4],['energy-north',100,124,90,0.4]]) {
  const w=new World(2);
  w.time=23*3600; w.speed=8; w.playerX=100; w.playerY=100;
  w.jobs.fill(0); w.employer.fill(0); w.health.fill(100);
  w.energy.fill(100); w.energy[0]=energy; w.energyAcc[0]=remainder; w.hunger.fill(0); w.social.set([53,55]);
  w.x.set([100,300]); w.y.set([100,300]); w.goalX.set(w.x); w.goalY.set(w.y);
  w.homeX.set([hx,300]); w.homeY.set([hy,300]);
  w.nextDecision.fill(w.time+1000); w.lastUpdate.fill(w.time);
  w.activity.set([6,0]); w.state.fill(0); w.routeCount.fill(0); w.routeCursor.fill(0);
  w.routeNodes.fill(0);
  w.decide(0);
  assert.equal(w.activity[0],3);
  assert.equal(w.routeCount[0],0);
  assert.deepEqual([w.goalX[0],w.goalY[0]],[hx,hy]);
  w.step(0.5);
  assert.equal(w.state[0],1);
  const bytes=JSON.stringify(w.serialize());
  const restored=World.deserialize(JSON.parse(bytes));
  const observe=(run)=>[run.time,run.tickCount,run.x[0],run.y[0],
    run.goalX[0],run.goalY[0],run.householdBond(0),run.activity[0],run.nextDecision[0]];
  const steps=[observe(restored)];
  for(let i=0;i<2;++i){
    w.step(0.5); restored.step(0.5);
    assert.deepEqual(observe(w),observe(restored));
    steps.push(observe(restored));
  }
  assert.deepEqual([restored.x[0],restored.y[0]],[hx,hy]);
  writeFileSync(label+'.json',bytes,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(steps),{flag:'wx'});
  const m=World.deserialize(JSON.parse(bytes));
  const readEnergy=()=>[m.energy[0],new Uint32Array(new Float32Array([m.energyAcc[0]]).buffer)[0]];
  const history=[readEnergy()];
  for(let i=0;i<2;++i){ m.step(0.5); history.push(readEnergy()); }
  assert.deepEqual(history.map(r=>r[0]), energy===90 ? [90,90,91] : [100,100,100]);
  writeFileSync(label+'.energy.json',JSON.stringify(history),{flag:'wx'});
}
for (const [label, dx, dy] of [['mixed-east',1,0],['mixed-north',0,1]]) {
  const w=new World(4);
  w.time=22*3600-46; w.speed=8; w.playerX=100; w.playerY=100;
  w.jobs.fill(0); w.employer.fill(0); w.health.fill(100);
  w.energy.set([80,70,90,65]); w.energyAcc[2]=0.4;
  w.hunger.fill(0); w.social.set([35,55,53,60]);
  w.x.set([100,100+48*dx,100,170]); w.y.set([100,100+48*dy,150,170]);
  w.goalX.set(w.x); w.goalY.set(w.y); w.homeX.set(w.x); w.homeY.set(w.y);
  w.homeX[2]=100+24*dx; w.homeY[2]=150+24*dy;
  w.nextDecision.fill(w.time+1000); w.lastUpdate.fill(w.time);
  w.activity.fill(0); w.state.fill(0); w.routeCount.fill(0); w.routeCursor.fill(0);
  w.routeNodes.fill(0); w.adjustHouseholdBond(0,20);
  w.decide(0); // Before 22:00, the low social need chooses partner's home.
  assert.equal(w.activity[0],6);
  assert.deepEqual([w.goalX[0],w.goalY[0]],[w.homeX[1],w.homeY[1]]);
  w.step(0.5);
  assert.equal(w.time,22*3600+2);
  w.decide(2); // After 22:00, the second household returns home.
  assert.equal(w.activity[2],3);
  assert.deepEqual([w.goalX[2],w.goalY[2]],[w.homeX[2],w.homeY[2]]);
  w.step(0.5);
  assert.deepEqual([...w.state],[1,0,1,0]);
  assert.deepEqual([...w.routeCount],[0,0,0,0]);
  const raw=JSON.stringify(w.serialize()), restored=World.deserialize(JSON.parse(raw));
  const observe=run=>[0,1,2,3].map(i=>[run.time,run.tickCount,run.x[i],run.y[i],
    run.goalX[i],run.goalY[i],run.householdBond(i),run.activity[i],run.nextDecision[i],
    run.social[i],new Uint32Array(new Float32Array([run.socialAcc[i]]).buffer)[0],
    run.energy[i],new Uint32Array(new Float32Array([run.energyAcc[i]]).buffer)[0]]);
  const states=[observe(restored)];
  for(let i=0;i<4;i++){
    w.step(0.5); restored.step(0.5);
    assert.deepEqual(observe(w),observe(restored));
    states.push(observe(restored));
  }
  assert.ok(Math.hypot(restored.x[0]-w.homeX[1],restored.y[0]-w.homeY[1])<=1);
  assert.deepEqual([restored.x[2],restored.y[2]],[w.homeX[2],w.homeY[2]]);
  assert.equal(restored.energy[2],91);
  writeFileSync(label+'.json',raw,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(states),{flag:'wx'});
}
for (const [label, source, rate] of [
  ['rate-default','contact',1], ['rate-fraction','direct-north',2.75], ['rate-floor','energy-east',0.25]]) {
  const w=World.deserialize(JSON.parse(readFileSync(source+'.json','utf8')));
  w.speed=rate;
  const raw=JSON.stringify(w.serialize()), restored=World.deserialize(JSON.parse(raw));
  assert.equal(restored.speed,rate);
  const observe=run=>[0,1].map(i=>[run.time,run.tickCount,run.x[i],run.y[i],
    run.goalX[i],run.goalY[i],run.householdBond(i),run.activity[i],run.nextDecision[i]]);
  const states=[observe(restored)];
  for(let i=0;i<3;i++){
    restored.step(0.5);
    assert.equal(restored.time-states[i][0][0],6*rate);
    states.push(observe(restored));
  }
  writeFileSync(label+'.json',raw,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(states),{flag:'wx'});
}
for (const [label, source] of [
  ['paused-default','direct-east'], ['paused-fraction','rate-fraction']]) {
  const w=World.deserialize(JSON.parse(readFileSync(source+'.json','utf8')));
  w.paused=true;
  const raw=JSON.stringify(w.serialize()), restored=World.deserialize(JSON.parse(raw));
  assert.equal(restored.paused,true);
  for(let i=0;i<3;i++) restored.step(0.5);
  assert.equal(JSON.stringify(restored.serialize()),raw);
  restored.paused=false;
  const observe=run=>[0,1].map(i=>[run.time,run.tickCount,run.x[i],run.y[i],
    run.goalX[i],run.goalY[i],run.householdBond(i),run.activity[i],run.nextDecision[i]]);
  const states=[observe(restored)];
  for(let i=0;i<3;i++){
    restored.step(0.5);
    assert.equal(restored.time-states[i][0][0],6*restored.speed);
    states.push(observe(restored));
  }
  writeFileSync(label+'.json',raw,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(states),{flag:'wx'});
}
const household = new World(3);
household.speed=8; household.playerX=100; household.playerY=100;
household.jobs.fill(0); household.employer.fill(0); household.health.fill(100);
household.energy.fill(100); household.hunger.fill(0); household.activity.fill(0);
household.state.fill(0); household.routeCount.fill(0); household.routeCursor.fill(0);
household.routeNodes.fill(0); household.goalX.set(household.x); household.goalY.set(household.y);
household.adjustHouseholdBond(1,-15);
const relations = household.serialize();
assert.deepEqual(World.deserialize(relations).serialize(), relations);
const historicalBonds = save => [0,1,2].map(i => World.deserialize(save).householdBond(i));
const omitted = {...relations}; delete omitted.householdTrust;
const variants = [
  ['relations-explicit', JSON.stringify(relations), [45,45,null]],
  ['relations-omitted', JSON.stringify(omitted), [60,60,null]],
  ['relations-60', JSON.stringify({...relations, householdTrust:[60,60]}), [60,60,null]],
  ['relations-integral', JSON.stringify(relations).replace('"householdTrust":[45,60]',
     '"householdTrust":[45.0,6e1]'), [45,45,null]],
];
for (const [label, raw, expected] of variants) {
  assert.deepEqual(historicalBonds(JSON.parse(raw)), expected);
  writeFileSync(label+'.json',raw,{flag:'wx'});
  writeFileSync(label+'.expected.json',JSON.stringify(expected),{flag:'wx'});
}
for (const [suffix, householdTrust] of [['bounds',[101,60]], ['empty',[]],
      ['null',null], ['fraction',[45.5,60]], ['boolean',[true,60]]]) {
  const malformed={...relations, householdTrust};
  assert.throws(()=>World.deserialize(malformed),/Relations invalides/);
  writeFileSync('relations-bad-'+suffix+'.json',JSON.stringify(malformed),{flag:'wx'});
}
const contact224=new World(2);
contact224.speed=8; contact224.playerX=100; contact224.playerY=100;
contact224.jobs.fill(0); contact224.employer.fill(0); contact224.health.fill(100);
contact224.energy.fill(100); contact224.hunger.fill(0);
contact224.activity.set([6,0]); contact224.state.fill(0); contact224.routeCount.fill(0);
contact224.routeCursor.fill(0); contact224.routeNodes.fill(0);
contact224.x.fill(100); contact224.y.fill(100);
contact224.goalX.fill(100); contact224.goalY.fill(100);
contact224.nextDecision.fill(contact224.time+1000);
contact224.lastUpdate.fill(contact224.time); contact224.social[0]=50;
for (const [phase, frontier, otherX, bond] of [
  ['meeting',28932,100,61], ['departed',29112,500,61]]) {
  // The archived unit case directly repositions the partner between calls.
  // Use two separately pinned captures, not a fictional native teleport.
  contact224.x[1]=otherX; contact224.goalX[1]=otherX;
  contact224.time=frontier;
  const raw=JSON.stringify(contact224.serialize());
  const expected=World.deserialize(JSON.parse(raw));
  expected.time=frontier+48;
  expected._agentStep(0,expected.time);
  assert.equal(expected.householdBond(0),bond);
  assert.equal(expected.householdBond(1),bond);
  assert.equal(expected.social[0],phase==='meeting'?51:52);
  const bits=new Uint32Array(new Float32Array([expected.socialAcc[0]]).buffer)[0];
  writeFileSync('case224-'+phase+'.json',raw,{flag:'wx'});
  writeFileSync('case224-'+phase+'.expected.json',
    JSON.stringify([expected.time,bond,expected.social[0],bits]),{flag:'wx'});
  contact224._agentStep(0,expected.time);
}
"""


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def call(*args, **kwargs):
    return subprocess.run(list(map(str, args)), capture_output=True, timeout=30, **kwargs)


@unittest.skipUnless(sys.platform.startswith("linux") and ARCHIVE and NODE and BINARY,
                     "pinned legacy archive and isolated Linux social executable required")
class ExactSocialCut(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory(prefix="simumonde-social-cut-test-")
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)
        self.binary = Path(BINARY).resolve()
        self.native_sha = sha(self.binary.read_bytes())
        raw = Path(ARCHIVE).read_bytes()
        self.assertEqual(sha(raw), ZIP_PIN)
        (self.work / "src").mkdir()
        with zipfile.ZipFile(io.BytesIO(raw)) as archive:
            for entry in archive.namelist():
                parts = entry.split("/")
                if len(parts) == 3 and parts[:2] == ["SimuMonde-v0.4.126", "src"] and parts[-1].endswith(".mjs"):
                    self.assertRegex(parts[-1], r"^[a-zA-Z0-9._-]+$")
                    (self.work / "src" / parts[-1]).write_bytes(archive.read(entry))
        (self.work / "produce.mjs").write_text(NODE_CASE, encoding="utf-8")
        self.checked(call(NODE, self.work / "produce.mjs", cwd=self.work))

    def checked(self, result):
        self.assertEqual((result.returncode, result.stderr), (0, b""), result.stderr.decode())
        return result.stdout

    def request(self, source, *extra, pin=None, native=None):
        return call(sys.executable, "-B", SCRIPT, source, "--source-sha256",
                    pin or sha(source.read_bytes()), "--native-bin", self.binary, "--native-sha256",
                    native or self.native_sha, *extra)

    def test_pinned_social_triage_matches_native_review_and_writes_nothing(self):
        inspector = SCRIPT.with_name("inspect-neutral-legacy-source.py")

        def triage(source, pin, *extra):
            return call(sys.executable, "-B", inspector, source,
                        "--social-source-sha256", pin, *extra)

        for label in ("contact", "separation", "direct-east", "direct-north"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                pin = sha(source.read_bytes())
                before = {p.name: p.stat().st_mtime_ns for p in self.work.iterdir()}
                routed_bytes = self.checked(triage(source, pin))
                self.assertEqual(self.checked(triage(source, pin)), routed_bytes)
                routed = json.loads(routed_bytes)
                direct = label.startswith("direct-")
                extra = ["--allow-direct-social-trip"] if direct else []
                native = json.loads(self.checked(self.request(source, *extra)))
                self.assertEqual(routed["profile"], native["schema"])
                self.assertEqual(routed["projection_sha256"], native["projection_sha256"])
                self.assertEqual(routed["residents"], native["residents"])
                self.assertTrue(routed["source_sha256_verified"])
                self.assertEqual(routed["source_sha256"], pin)
                self.assertEqual(routed["requires_direct_trip_opt_in"], direct)
                self.assertEqual(routed["review_tool"], SCRIPT.name)
                for key in ("source_authority_verified", "native_compatibility_verified",
                            "publishes_state", "full_world_import"):
                    self.assertIs(routed[key], False)
                self.assertEqual({p.name: p.stat().st_mtime_ns for p in self.work.iterdir()}, before)
                self.assertEqual(sha(source.read_bytes()), pin)

        source = self.work / "contact.json"
        wrong_pin = triage(source, "0" * 64)
        self.assertEqual(wrong_pin.returncode, 2)
        self.assertEqual(json.loads(wrong_pin.stdout)["disposition"], "refused-source")
        incompatible = triage(source, sha(source.read_bytes()), "--browser-slot-value")
        self.assertEqual((incompatible.returncode, incompatible.stdout), (2, b""))
        world = json.loads((self.work / "direct-east.json").read_bytes())
        world["arrays"]["goalX"][0] += 1
        raw = json.dumps(world).encode()
        foreign = self.work / "foreign-goal.json"
        foreign.write_bytes(raw)
        refused = triage(foreign, sha(raw))
        self.assertEqual(refused.returncode, 2)
        report = json.loads(refused.stdout)
        self.assertTrue(report["source_sha256_verified"])
        self.assertEqual(report["disposition"], "unsupported-social-projection")
        self.assertNotIn("profile", report)
        self.assertNotIn("projection_sha256", report)

    def test_verify_existing_household_after_publication_acknowledgement_was_lost(self):
        verify = TOOLS / "verify-pinned-social-review.py"
        failure = """
import os, runpy, stat, sys
from pathlib import Path
target = Path(sys.argv[2])
original = os.fsync
def sync(fd):
    if target.exists() and stat.S_ISDIR(os.fstat(fd).st_mode):
        raise OSError("injected late directory acknowledgement failure")
    return original(fd)
os.fsync = sync
sys.argv = [sys.argv[1], *sys.argv[3:]]
runpy.run_path(sys.argv[0], run_name="__main__")
"""

        def inspect(member, review, pin, native=None):
            return call(sys.executable, "-B", verify, member, "--review", review,
                        "--review-sha256", pin, "--native-bin", self.binary,
                        "--native-sha256", native or self.native_sha)

        for label, flags in (("contact", ()), ("direct-east", ("--allow-direct-social-trip",))):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                source_pin = sha(source.read_bytes())
                review_bytes = self.checked(self.request(source, *flags, pin=source_pin))
                review = self.work / (label + ".review")
                review.write_bytes(review_bytes)
                pin = sha(review_bytes)
                dst = self.work / (label + ".held")
                attempted = call(sys.executable, "-B", "-c", failure, SCRIPT, dst, source,
                                 "--source-sha256", source_pin, "--native-bin", self.binary,
                                 "--native-sha256", self.native_sha, *flags,
                                 "--publish", dst, "--expect-review-sha256", pin)
                self.assertEqual((attempted.returncode, attempted.stdout), (3, b""))
                self.assertIn(b"Publication linked but not confirmed", attempted.stderr)
                source.rename(source.with_suffix(".offline"))
                before = dst.read_bytes(), dst.stat().st_mtime_ns
                receipt_bytes = self.checked(inspect(dst, review, pin))
                self.assertEqual(self.checked(inspect(dst, review, pin)), receipt_bytes)
                receipt, reviewed = json.loads(receipt_bytes), json.loads(review_bytes)
                self.assertEqual(receipt["checkpoint_sha256"], reviewed["checkpoint_sha256"])
                self.assertEqual(receipt["status_sha256"], reviewed["status_sha256"])
                self.assertEqual(receipt["profile"], reviewed["schema"])
                self.assertIs(receipt["verified_existing"], True)
                for key in ("replayed", "published", "confirms_directory_durability", "full_world_import"):
                    self.assertIs(receipt[key], False)

                corrupt = self.work / (label + ".corrupt")
                corrupt.write_bytes(before[0][:-1] + bytes([before[0][-1] ^ 1]))
                forged = self.work / (label + ".altered-review")
                bad = dict(reviewed, status_sha256="0" * 64)
                forged_bytes = (json.dumps(bad, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
                                + "\n").encode()
                forged.write_bytes(forged_bytes)
                linked = self.work / (label + ".symlink")
                linked.symlink_to(dst)
                for rejected in (inspect(corrupt, review, pin), inspect(linked, review, pin),
                                 inspect(dst, forged, sha(forged_bytes)),
                                 inspect(dst, review, "0" * 64), inspect(dst, review, pin, "0" * 64)):
                    self.assertEqual((rejected.returncode, rejected.stdout), (2, b""))
                self.assertEqual((dst.read_bytes(), dst.stat().st_mtime_ns), before)
                self.assertEqual(review.read_bytes(), review_bytes)

    def test_case_222_v3_native_household_column_matches_archived_preserve_default_and_refuse(self):
        inspector = TOOLS / "inspect-neutral-legacy-source.py"

        def classify(source, pin):
            return call(sys.executable, "-B", inspector, source, "--social-source-sha256", pin)

        sealed = {}
        for label in ("relations-explicit", "relations-omitted", "relations-60", "relations-integral"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                raw, mtime = source.read_bytes(), source.stat().st_mtime_ns
                pin = sha(raw)
                route = json.loads(self.checked(classify(source, pin)))
                self.assertEqual(route["household_bonds_defaulted"], label == "relations-omitted")
                review = self.checked(self.request(source, pin=pin))
                dst = self.work / (label + ".bin")
                self.checked(self.request(source, "--publish", dst, "--expect-review-sha256", sha(review), pin=pin))
                observed = self.checked(call(self.binary, "status", dst)).decode()
                rows = list(csv.DictReader(io.StringIO(observed), delimiter="\t"))
                expected = json.loads((self.work / (label + ".expected.json")).read_bytes())
                self.assertEqual([int(row["id"]) for row in rows], [1, 2, 3])
                self.assertEqual([None if row["bond"] == "-1" else int(row["bond"]) for row in rows], expected)
                saved = dst.read_bytes()
                duplicate = self.work / (label + ".copy")
                self.checked(call(self.binary, "backup", dst, duplicate))
                self.assertEqual(duplicate.read_bytes(), saved)
                self.assertEqual(self.checked(call(self.binary, "status", duplicate)).decode(), observed)
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (raw, mtime))
                sealed[label] = saved
        self.assertEqual(sealed["relations-explicit"], sealed["relations-integral"])
        self.assertEqual(sealed["relations-omitted"], sealed["relations-60"])
        self.assertNotEqual(sealed["relations-explicit"], sealed["relations-omitted"])

        target = self.work / "invalid.bin"
        for label in ("bounds", "empty", "null", "fraction", "boolean"):
            with self.subTest(label=label):
                source = self.work / ("relations-bad-" + label + ".json")
                declined = self.request(source, "--publish", target, "--expect-review-sha256", "0" * 64)
                self.assertEqual((declined.returncode, declined.stdout), (2, b""))
                self.assertFalse(target.exists())
                disposition = classify(source, sha(source.read_bytes()))
                self.assertEqual(disposition.returncode, 2)
                self.assertEqual(json.loads(disposition.stdout)["disposition"], "unsupported-social-projection")

    def test_case_224_actual_elapsed_contact_and_departure_agree_after_native_reopen(self):
        for phase in ("meeting", "departed"):
            with self.subTest(phase=phase):
                source = self.work / ("case224-" + phase + ".json")
                original = source.read_bytes(), source.stat().st_mtime_ns
                dst = self.work / ("case224-" + phase + ".bin")
                review = self.checked(self.request(source))
                self.checked(self.request(source, "--publish", dst, "--expect-review-sha256", sha(review)))
                before = dst.read_bytes()
                start = self.checked(call(self.binary, "status", dst)).decode()
                start_rows = list(csv.DictReader(io.StringIO(start), delimiter="\t"))
                self.assertEqual([int(row["bond"]) for row in start_rows],
                                 [60,60] if phase == "meeting" else [61,61])
                future = self.work / ("case224-" + phase + ".fork")
                self.checked(call(self.binary, "fork-advance", dst, future, 1, 8, 1))
                observed = self.checked(call(self.binary, "status", future)).decode()
                rows = list(csv.DictReader(io.StringIO(observed), delimiter="\t"))
                target = json.loads((self.work / ("case224-" + phase + ".expected.json")).read_bytes())
                self.assertEqual([int(rows[0][key]) for key in ("time", "bond", "social", "social_bits")], target)
                self.assertEqual([int(row["bond"]) for row in rows], [61,61])
                self.assertEqual(dst.read_bytes(), before)
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)

    def test_exact_v3_household_contact_and_separation_reopen_and_continue(self):
        for label in ("contact", "separation"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                expected = json.loads((self.work / (label + ".expected.json")).read_bytes())
                before = source.read_bytes(), source.stat().st_mtime_ns
                dst = self.work / (label + ".bin")
                review = self.checked(self.request(source))
                self.assertEqual(self.checked(self.request(source)), review)
                plan = json.loads(review)
                self.assertFalse(plan["full_world_import"])
                self.assertEqual(plan["residents"], 2)
                self.assertFalse(dst.exists())
                done = self.checked(self.request(source, "--publish", dst, "--expect-review-sha256", sha(review)))
                self.assertTrue(json.loads(done)["published"])
                original = dst.read_bytes()
                self.assertEqual(sha(original), plan["checkpoint_sha256"])
                status = self.checked(call(self.binary, "status", dst))
                self.assertEqual(sha(status), plan["status_sha256"])
                rows = list(csv.DictReader(io.StringIO(status.decode()), delimiter="\t"))
                self.assertEqual([r["bond"] for r in rows], ["74", "74"])
                self.assertEqual([r["deadline"] for r in rows], ["29800", "29800"])
                self.assertEqual([r["social_bits"] for r in rows], ["1061158912", "3187671040"])
                homes = self.checked(call(self.binary, "homes", dst)).decode().splitlines()
                self.assertEqual(homes[1], "1\t101\t101")
                refusal = self.request(source, "--publish", dst, "--expect-review-sha256", sha(review))
                self.assertEqual((refusal.returncode, refusal.stdout, dst.read_bytes()), (2, b"", original))
                replay = self.work / (label + ".next")
                self.checked(call(self.binary, "fork-advance", dst, replay, 1, 8, 1))
                advanced = self.checked(call(self.binary, "status", replay))
                rows = list(csv.DictReader(io.StringIO(advanced.decode()), delimiter="\t"))
                self.assertEqual(int(rows[0]["social"]), expected["social"])
                self.assertEqual(int(rows[0]["social_bits"]), expected["bits"])
                self.assertEqual([int(row["bond"]) for row in rows], [expected["expected"]] * 2)
                self.assertEqual([row["time"] for row in rows], ["28848", "28848"])
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), before)
                self.assertEqual(dst.read_bytes(), original)

    def test_v3_direct_household_trip_keeps_exact_direction_across_restarts(self):
        flag = "--allow-direct-social-trip"
        for label in ("direct-east", "direct-north"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                original = source.read_bytes()
                mtime = source.stat().st_mtime_ns
                expected = json.loads((self.work / (label + ".expected.json")).read_bytes())
                refused = self.request(source)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                review = self.checked(self.request(source, flag))
                self.assertEqual(json.loads(review)["schema"], "simumonde-direct-social-review-v1")
                dst = self.work / (label + ".bin")
                self.assertFalse(dst.exists())
                self.checked(self.request(source, flag, "--publish", dst, "--expect-review-sha256", sha(review)))
                reviewed = dst.read_bytes()
                self.assertEqual(sha(reviewed), json.loads(review)["checkpoint_sha256"])
                split = self.work / (label + ".step1")
                second = self.work / (label + ".step2")
                continuous = self.work / (label + ".two")
                self.checked(call(self.binary, "fork-advance", dst, split, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", split, second, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", dst, continuous, 2, 8, 1))
                self.assertEqual(second.read_bytes(), continuous.read_bytes())
                for path, target in zip((dst, split, second), expected, strict=True):
                    raw = self.checked(call(self.binary, "status", path)).decode()
                    first = next(csv.DictReader(io.StringIO(raw), delimiter="\t"))
                    fields = ("time", "tick", "x", "y", "goal_x", "goal_y", "bond", "activity")
                    self.assertEqual([float(first[f]) for f in fields], target[:-1])
                    self.assertEqual(target[-1], 1)
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (original, mtime))
                self.assertEqual(dst.read_bytes(), reviewed)

    def test_routed_household_cuts_keep_positions_and_decisions_after_waypoint_restart(self):
        import struct

        flag = "--allow-routed-social-trip"
        tr = TOOLS / "inspect-neutral-legacy-source.py"

        for label in ("routed-detour", "routed-after-waypoint"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                raw, mtime = source.read_bytes(), source.stat().st_mtime_ns
                expected = json.loads((self.work / (label + ".expected.json")).read_bytes())
                wrongly_direct = self.request(source, "--allow-direct-social-trip")
                self.assertEqual((wrongly_direct.returncode, wrongly_direct.stdout), (2, b""))
                triage = json.loads(self.checked(call(sys.executable, "-B", tr, source,
                                                   "--social-source-sha256", sha(raw))))
                self.assertTrue(triage["requires_routed_social_trip_opt_in"])
                review = self.checked(self.request(source, flag))
                self.assertEqual(json.loads(review)["schema"], "simumonde-routed-partner-social-review-v1")
                self.assertEqual(json.loads(review)["projection_sha256"], triage["projection_sha256"])
                dst = self.work / (label + ".bin")
                self.checked(self.request(source, flag, "--publish", dst, "--expect-review-sha256", sha(review)))
                reviewed = dst.read_bytes()
                receipt_path = self.work / (label + ".review")
                receipt_path.write_bytes(review)
                checked = json.loads(self.checked(call(
                    sys.executable, "-B", TOOLS / "verify-pinned-social-review.py", dst,
                    "--review", receipt_path, "--review-sha256", sha(review),
                    "--native-bin", self.binary, "--native-sha256", self.native_sha,
                )))
                self.assertEqual(checked["profile"], "simumonde-routed-partner-social-review-v1")
                self.assertFalse(checked["replayed"])
                self.assertEqual(dst.read_bytes(), reviewed)
                middle = self.work / (label + ".one")
                end = self.work / (label + ".two")
                joint = self.work / (label + ".joint")
                self.checked(call(self.binary, "fork-advance", dst, middle, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", middle, end, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", dst, joint, 2, 8, 1))
                self.assertEqual(end.read_bytes(), joint.read_bytes())
                for path, target in zip((dst, middle, end), expected, strict=True):
                    rows = self.checked(call(self.binary, "status", path)).decode()
                    first = next(csv.DictReader(io.StringIO(rows), delimiter="\t"))
                    for field in ("x", "y", "goal_x", "goal_y"):
                        # The Rust status prints a shortest round-trip f32.
                        self.assertEqual(struct.pack("<f", float(first[field])),
                                         struct.pack("<f", target[field]), field)
                    for field in ("time", "tick", "activity", "bond", "seed", "deadline"):
                        self.assertEqual(float(first[field]), target[field], field)
                for modification in ("node", "edge", "cursor"):
                    bad = json.loads(raw)
                    columns = bad["arrays"]
                    if modification == "node":
                        columns["routeNodes"][0] = 255
                    elif modification == "edge":
                        columns["routeNodes"][1] = columns["routeNodes"][0]
                    else:
                        columns["routeCursor"][0] = columns["routeCount"][0] + 1
                    malformed = self.work / (label + "-" + modification + ".json")
                    malformed.write_text(json.dumps(bad))
                    preflight = self.request(malformed, flag)
                    self.assertEqual((preflight.returncode, preflight.stdout), (2, b""))
                    missing = self.work / (label + "-" + modification + ".bin")
                    failed = self.request(malformed, flag, "--publish", missing,
                                          "--expect-review-sha256", sha(review))
                    self.assertEqual((failed.returncode, failed.stdout), (2, b""))
                    self.assertFalse(missing.exists())
                    self.assertEqual(dst.read_bytes(), reviewed)
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), (raw, mtime))
                self.assertEqual(dst.read_bytes(), reviewed)

    def test_archived_routed_night_return_keeps_waypoints_and_rest_state(self):
        flag = "--allow-routed-home-rest-energy"
        for label in ("routed-night-detour", "routed-night-after-waypoint"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                original = source.read_bytes(), source.stat().st_mtime_ns
                targets = json.loads((self.work / (label + ".expected.json")).read_bytes())
                for wrong in ((), ("--allow-routed-social-trip",), ("--allow-direct-home-rest-energy",)):
                    refused = self.request(source, *wrong)
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                triage = json.loads(self.checked(call(sys.executable, "-B",
                    TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
                review = self.checked(self.request(source, flag))
                plan = json.loads(review)
                self.assertEqual(plan["schema"], "simumonde-routed-home-rest-energy-review-v1")
                self.assertTrue(triage["requires_routed_home_rest_energy_opt_in"])
                self.assertEqual(triage["projection_sha256"], plan["projection_sha256"])
                dst = self.work / (label + ".bin")
                self.checked(self.request(source, flag, "--publish", dst, "--expect-review-sha256", sha(review)))
                reviewed = dst.read_bytes()
                receipt = self.work / (label + ".review")
                receipt.write_bytes(review)
                verified = json.loads(self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
                    dst, "--review", receipt, "--review-sha256", sha(review),
                    "--native-bin", self.binary, "--native-sha256", self.native_sha)))
                self.assertEqual(verified["profile"], plan["schema"])
                self.assertFalse(verified["replayed"])
                one = self.work / (label + ".one")
                two = self.work / (label + ".two")
                joint = self.work / (label + ".joint")
                self.checked(call(self.binary, "fork-advance", dst, one, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", one, two, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", dst, joint, 2, 8, 1))
                self.assertEqual(two.read_bytes(), joint.read_bytes())
                for saved, target in zip((dst, one, two), targets, strict=True):
                    status = self.checked(call(self.binary, "status", saved)).decode()
                    first = next(csv.DictReader(io.StringIO(status), delimiter="\t"))
                    energy = self.checked(call(self.binary, "rest-energy", saved)).decode()
                    meter = next(csv.DictReader(io.StringIO(energy), delimiter="\t"))
                    for field in ("x", "y", "goal_x", "goal_y"):
                        self.assertEqual(struct.pack("<f", float(first[field])), struct.pack("<f", target[field]), field)
                    for field in ("time", "tick", "activity", "bond", "seed", "deadline"):
                        self.assertEqual(float(first[field]), target[field], field)
                    self.assertEqual([int(meter[f]) for f in ("energy", "remainder_bits")],
                                     [target[f] for f in ("energy", "remainder_bits")])
                bad = json.loads(original[0])
                bad["arrays"]["goalX"][0] += 1
                wrong_home = self.work / (label + ".wrong-home.json")
                wrong_home.write_text(json.dumps(bad))
                refused = self.request(wrong_home, flag, "--publish", dst, "--expect-review-sha256", sha(review))
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)
                self.assertEqual(dst.read_bytes(), reviewed)

    def test_archived_closed_road_home_detour_reopens_with_exact_rest_energy(self):
        flag = "--allow-closed-road-home-rest-energy"
        source = self.work / "routed-night-closed-edge.json"
        targets = json.loads((self.work / "routed-night-closed-edge.expected.json").read_bytes())
        original = source.read_bytes(), source.stat().st_mtime_ns
        for wrong in ((), ("--allow-routed-home-rest-energy",), ("--allow-routed-social-trip",)):
            refused = self.request(source, *wrong)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
        triage = json.loads(self.checked(call(sys.executable, "-B",
            TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
        review = self.checked(self.request(source, flag))
        plan = json.loads(review)
        self.assertEqual(plan["schema"], "simumonde-closed-road-home-rest-energy-review-v1")
        self.assertTrue(triage["requires_closed_road_home_rest_energy_opt_in"])
        self.assertEqual(triage["projection_sha256"], plan["projection_sha256"])
        dst = self.work / "closed-road-night.bin"
        self.checked(self.request(source, flag, "--publish", dst, "--expect-review-sha256", sha(review)))
        seed = dst.read_bytes()
        receipt = self.work / "closed-road-night.review"
        receipt.write_bytes(review)
        verified = json.loads(self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
            dst, "--review", receipt, "--review-sha256", sha(review),
            "--native-bin", self.binary, "--native-sha256", self.native_sha)))
        self.assertEqual(verified["profile"], plan["schema"])
        self.assertFalse(verified["replayed"])
        current = dst
        for index, expected in enumerate(targets):
            if index:
                evolved = self.work / f"closed-road-night-{index}.bin"
                self.checked(call(self.binary, "fork-advance", current, evolved, 1, 8, 1))
                current = evolved
            frozen = current.read_bytes(), current.stat().st_mtime_ns
            self.assertEqual(self.checked(call(self.binary, "closed-roads", current)), b"from\tto\n1\t2\n")
            status = self.checked(call(self.binary, "status", current)).decode()
            row = next(csv.DictReader(io.StringIO(status), delimiter="\t"))
            energy = self.checked(call(self.binary, "rest-energy", current)).decode()
            meter = next(csv.DictReader(io.StringIO(energy), delimiter="\t"))
            for key in ("x", "y", "goal_x", "goal_y"):
                self.assertEqual(struct.pack("<f", float(row[key])), struct.pack("<f", expected[key]), key)
            for key in ("time", "tick", "activity", "bond", "seed", "deadline"):
                self.assertEqual(float(row[key]), expected[key], key)
            self.assertEqual([int(meter[k]) for k in ("energy", "remainder_bits")],
                             [expected[k] for k in ("energy", "remainder_bits")])
            self.assertEqual((current.read_bytes(), current.stat().st_mtime_ns), frozen)
        joint = self.work / "closed-road-night-all.bin"
        self.checked(call(self.binary, "fork-advance", dst, joint, len(targets)-1, 8, 1))
        self.assertEqual(current.read_bytes(), joint.read_bytes())
        for label, change in (
                ("unknown", {"closedRoads": [195]}), ("duplicate", {"closedRoads": [16, 16]}),
                ("admission", {"admissionWaiting": [["market", [[0, 0]]]]})):
            bad = self.work / f"closed-road-night-{label}.json"
            bad.write_text(json.dumps(json.loads(original[0]) | change))
            refused = self.request(bad, flag, "--publish", dst, "--expect-review-sha256", sha(review))
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(dst.read_bytes(), seed)
        wrong_route = json.loads(original[0])
        a = wrong_route["arrays"]
        a["routeNodes"][:12] = [0, 1, 2] + [0] * 9
        a["routeCount"][0] = 3
        a["routeCursor"][0] = 0
        bad = self.work / "closed-road-night-blocked-route.json"
        bad.write_text(json.dumps(wrong_route))
        denied = self.request(bad, flag)
        self.assertEqual((denied.returncode, denied.stdout), (2, b""))
        self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)


    def test_base_routed_home_and_nearby_fifo_keep_one_archived_cut(self):
        flag = "--allow-base-home-admission"
        source = self.work / "base-home-mixed.json"
        original = source.read_bytes(), source.stat().st_mtime_ns
        trace = json.loads((self.work / "base-home-mixed.expected.json").read_bytes())
        for wrong in ((), ("--allow-routed-home-rest-energy",), ("--allow-closed-road-home-rest-energy",)):
            refuse = self.request(source, *wrong)
            self.assertEqual((refuse.returncode, refuse.stdout), (2, b""))
        review = self.checked(self.request(source, flag))
        plan = json.loads(review)
        info = json.loads(self.checked(call(sys.executable, "-B",
            TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
        self.assertTrue(info["requires_base_home_admission_opt_in"])
        self.assertEqual(info["projection_sha256"], plan["projection_sha256"])
        target = self.work / "base-home-mixed.bin"
        self.checked(self.request(source, flag, "--publish", target, "--expect-review-sha256", sha(review)))
        for flaw in ("closed-road", "nonadjacent-edge", "stray-route"):
            damaged = json.loads(original[0])
            if flaw == "closed-road":
                damaged["closedRoads"] = [16]
            elif flaw == "nonadjacent-edge":
                damaged["arrays"]["routeNodes"][25] = 15
            else:
                damaged["arrays"]["routeNodes"][0] = 3
            candidate = self.work / (flaw + ".json")
            candidate.write_text(json.dumps(damaged))
            refusal = self.request(candidate, flag)
            self.assertEqual((refusal.returncode, refusal.stdout), (2, b""), flaw)
        self.compare_base_route_and_queue(source, original, trace, target)


    def test_archived_base_closure_and_live_admission_reopen_on_one_clock(self):
        flag = "--allow-base-closed-road-admission"
        source = self.work / "base-home-closed.json"
        original = source.read_bytes(), source.stat().st_mtime_ns
        trace = json.loads((self.work / "base-home-closed.expected.json").read_bytes())
        for wrong in ((), ("--allow-base-home-admission",), ("--allow-closed-road-home-rest-energy",)):
            refuse = self.request(source, *wrong)
            self.assertEqual((refuse.returncode, refuse.stdout), (2, b""))
        review = self.checked(self.request(source, flag))
        plan = json.loads(review)
        info = json.loads(self.checked(call(sys.executable, "-B",
            TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
        self.assertTrue(info["requires_base_closed_road_admission_opt_in"])
        self.assertEqual(info["projection_sha256"], plan["projection_sha256"])
        target = self.work / "base-home-closed.bin"
        self.checked(self.request(source, flag, "--publish", target, "--expect-review-sha256", sha(review)))
        receipt = self.work / "base-home-closed.receipt"
        receipt.write_bytes(review)
        validated = json.loads(self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
            target, "--review", receipt, "--review-sha256", sha(review),
            "--native-bin", self.binary, "--native-sha256", self.native_sha)))
        self.assertEqual(validated["profile"], plan["schema"])
        self.assertFalse(validated["replayed"])
        for flaw in ("crosses-closure", "moving-waiter", "empty-queue"):
            damaged = json.loads(original[0])
            if flaw == "crosses-closure":
                damaged["arrays"]["routeCount"][2] = 2
                damaged["arrays"]["routeNodes"][24:28] = [3,2,0,0]
            elif flaw == "moving-waiter":
                damaged["arrays"]["state"][0] = 1
            else:
                damaged["admissionWaiting"] = []
            candidate = self.work / (flaw + ".json")
            candidate.write_text(json.dumps(damaged))
            refusal = self.request(candidate, flag)
            self.assertEqual((refusal.returncode, refusal.stdout), (2, b""), flaw)
        self.compare_base_route_and_queue(source, original, trace, target, closed=b"2\t3\n")

    def compare_base_route_and_queue(self, source, original, trace, target, *, closed=b""):
        seed = target.read_bytes()
        current = target
        for index, expected in enumerate(trace):
            if index:
                evolved = self.work / f"{target.stem}-{index}.bin"
                self.checked(call(self.binary, "base-fork-advance", current, evolved, 1, "saved"))
                current = evolved
            status = self.checked(call(self.binary, "base-status", current)).decode()
            self.assertEqual(self.checked(call(self.binary, "base-closed-roads", current)), b"from\tto\n" + closed)
            energy = self.checked(call(self.binary, "base-rest-energy", current)).decode()
            waits = self.checked(call(self.binary, "base-home-waits", current)).decode()
            rows = list(csv.DictReader(io.StringIO(status), delimiter="\t"))
            meters = list(csv.DictReader(io.StringIO(energy), delimiter="\t"))
            self.assertEqual(len(rows), 4)
            for i, (row, meter) in enumerate(zip(rows, meters, strict=True)):
                for key in ("x", "y", "goal_x", "goal_y"):
                    self.assertEqual(struct.pack("<f", float(row[key])),
                                     struct.pack("<f", expected[key][i]), (index, i, key))
                for key in ("time", "tick", "seed"):
                    self.assertEqual(float(row[key]), expected[key], (index, i, key))
                for key in ("activity", "deadline"):
                    self.assertEqual(float(row[key]), expected[key][i], (index, i, key))
                self.assertEqual([int(meter[f]) for f in ("energy", "remainder_bits")],
                                 [expected["energy"][i], expected["energy_bits"][i]], (index, i))
            exported = [(int(r["id"]), float(r["first"]), float(r["last"]))
                        for r in csv.DictReader(io.StringIO(waits), delimiter="\t")]
            self.assertEqual(exported, [(slot+1, first, last[0] if last else first)
                                        for _, queue in expected["waits"] for slot, first, *last in queue])
        joint = self.work / f"{target.stem}-joint.bin"
        self.checked(call(self.binary, "base-fork-advance", target, joint, len(trace)-1, "saved"))
        self.assertEqual(current.read_bytes(), joint.read_bytes())
        self.assertEqual(target.read_bytes(), seed)
        self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)

    def test_archived_home_admission_renews_and_reopens_with_exact_rest(self):
        flag = "--allow-base-home-admission"
        source = self.work / "base-home-admission.json"
        targets = json.loads((self.work / "base-home-admission.expected.json").read_bytes())
        original = source.read_bytes(), source.stat().st_mtime_ns
        for wrong in ((), ("--allow-direct-home-rest-energy",), ("--allow-closed-road-home-rest-energy",)):
            refused = self.request(source, *wrong)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
        triage = json.loads(self.checked(call(sys.executable, "-B",
            TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
        review = self.checked(self.request(source, flag))
        plan = json.loads(review)
        self.assertEqual(plan["schema"], "simumonde-base-home-admission-review-v1")
        self.assertTrue(triage["requires_base_home_admission_opt_in"])
        self.assertEqual(triage["projection_sha256"], plan["projection_sha256"])
        target = self.work / "home-admission.bin"
        self.checked(self.request(source, flag, "--publish", target, "--expect-review-sha256", sha(review)))
        seed = target.read_bytes()
        ordinary = call(self.binary, "status", target)
        self.assertNotEqual(ordinary.returncode, 0)
        self.assertEqual(ordinary.stdout, b"")
        zero_buildings = self.work / "ordinary-household.bin"
        self.checked(call(self.binary, "init", zero_buildings, "meeting"))
        wrong_geometry = call(self.binary, "base-status", zero_buildings)
        self.assertNotEqual(wrong_geometry.returncode, 0)
        self.assertEqual(wrong_geometry.stdout, b"")
        receipt = self.work / "home-admission.review"
        receipt.write_bytes(review)
        verified = json.loads(self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
            target, "--review", receipt, "--review-sha256", sha(review),
            "--native-bin", self.binary, "--native-sha256", self.native_sha)))
        self.assertEqual(verified["profile"], plan["schema"])
        self.assertFalse(verified["replayed"])
        backup = self.work / "home-admission-backup.bin"
        original_target = (seed, target.stat().st_mtime_ns)
        backed = self.checked(call(self.binary, "base-backup", target, backup))
        self.assertEqual(backed, b"scope\toutcome\nbase-household-visit\tbacked-up\n")
        self.assertEqual(backup.read_bytes(), seed)
        refused = self.work / "bad-backup.bin"
        for command in (("base-backup", target, backup),
                        ("backup", target, refused),
                        ("base-backup", zero_buildings, refused)):
            result = call(self.binary, *command)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertFalse(refused.exists())
            self.assertEqual(backup.read_bytes(), seed)

        stage = self.work / ".simumonde-stage-2197-0"
        absent = self.work / "no-authority.bin"
        def inspect(committed, staged, expected_committed, expected_stage):
            record = json.loads(self.checked(call(self.binary, "base-recovery-verify", committed, staged)))
            self.assertEqual(record, {"scope": "base-household-recovery",
                                      "committed": expected_committed, "staging": expected_stage,
                                      "authority": "committed-path-only"})
        inspect(target, stage, "valid-household", "missing")
        stage.write_bytes(zero_buildings.read_bytes())
        inspect(target, stage, "valid-household", "incompatible-household")
        stage.write_bytes(seed[:-1])
        inspect(target, stage, "valid-household", "invalid-envelope")
        stage.write_bytes(seed)
        frozen_stage = (seed, stage.stat().st_mtime_ns)
        inspect(target, stage, "valid-household", "valid-household")
        inspect(absent, stage, "missing", "valid-household")
        self.assertFalse(absent.exists())
        self.assertEqual((stage.read_bytes(), stage.stat().st_mtime_ns), frozen_stage)
        self.assertEqual((target.read_bytes(), target.stat().st_mtime_ns), original_target)

        current = target
        for index, expected in enumerate(targets):
            if index:
                evolved = self.work / f"home-admission-{index}.bin"
                self.checked(call(self.binary, "base-fork-advance", current, evolved, 1, 8))
                current = evolved
            frozen = current.read_bytes(), current.stat().st_mtime_ns
            status = self.checked(call(self.binary, "base-status", current)).decode()
            energy = self.checked(call(self.binary, "base-rest-energy", current)).decode()
            waits = self.checked(call(self.binary, "base-home-waits", current)).decode()
            rows = list(csv.DictReader(io.StringIO(status), delimiter="\t"))
            meters = list(csv.DictReader(io.StringIO(energy), delimiter="\t"))
            self.assertEqual(len(rows), 2)
            for i, (row, meter) in enumerate(zip(rows, meters, strict=True)):
                for key in ("x", "y", "goal_x", "goal_y"):
                    self.assertEqual(struct.pack("<f", float(row[key])), struct.pack("<f", expected[key][i]), key)
                for key in ("time", "tick", "bond", "seed"):
                    self.assertEqual(float(row[key]), expected[key], key)
                for key in ("activity", "deadline"):
                    self.assertEqual(float(row[key]), expected[key][i], key)
                self.assertEqual([int(meter[f]) for f in ("energy", "remainder_bits")],
                                 [expected["energy"][i], expected["energy_bits"][i]])
            exported = [(int(r["id"]), float(r["first"]), float(r["last"]))
                        for r in csv.DictReader(io.StringIO(waits), delimiter="\t")]
            self.assertEqual(exported, [(slot+1, first, last[0] if last else first)
                                        for _, queue in expected["waits"] for slot, first, *last in queue])
            self.assertEqual((current.read_bytes(), current.stat().st_mtime_ns), frozen)
        joint = self.work / "home-admission-all.bin"
        self.checked(call(self.binary, "base-fork-advance", target, joint, len(targets)-1, 8))
        self.assertEqual(current.read_bytes(), joint.read_bytes())
        after_backup = self.work / "home-admission-from-backup.bin"
        self.checked(call(self.binary, "base-fork-advance", backup, after_backup, len(targets)-1, 8))
        self.assertEqual(after_backup.read_bytes(), joint.read_bytes())
        drained = self.work / "base-home-drained.json"
        drained_input = drained.read_bytes(), drained.stat().st_mtime_ns
        drained_cut, drained_next = self.work / "drained.bin", self.work / "drained-next.bin"
        refused = self.request(drained)
        self.assertEqual((refused.returncode, refused.stdout), (2, b""))
        transient = self.request(self.work / "base-home-arrived-transient.json", flag)
        self.assertEqual((transient.returncode, transient.stdout), (2, b""))
        drained_info = json.loads(self.checked(call(sys.executable, "-B",
            TOOLS / "inspect-neutral-legacy-source.py", drained, "--social-source-sha256", sha(drained_input[0]))))
        drained_review = self.checked(self.request(drained, flag))
        self.assertTrue(drained_info["requires_base_home_admission_opt_in"])
        self.assertEqual(drained_info["projection_sha256"], json.loads(drained_review)["projection_sha256"])
        self.checked(self.request(drained, flag, "--publish", drained_cut, "--expect-review-sha256", sha(drained_review)))
        self.assertEqual(self.checked(call(self.binary, "base-home-waits", drained_cut)), b"id\tfirst\tlast\n")
        self.assertEqual(drained_cut.read_bytes(), joint.read_bytes())
        next_with_history = self.work / "next-with-admission-history.bin"
        self.checked(call(self.binary, "base-fork-advance", joint, next_with_history, 1, "saved"))
        self.checked(call(self.binary, "base-fork-advance", drained_cut, drained_next, 1, "saved"))
        self.assertEqual(drained_next.read_bytes(), next_with_history.read_bytes())
        self.assertEqual((drained.read_bytes(), drained.stat().st_mtime_ns), drained_input)
        for label, fields in (
            ("undeclared-capacity", {"capacityOverrides": []}),
            ("unsupported-venue", {"capacityOverrides": [["clinic", 1]]}),
            ("noncanonical-empty-row", {"admissionWaiting": [["homes", []]]}),
        ):
            invalid = self.work / f"drained-{label}.json"
            invalid.write_text(json.dumps({**json.loads(drained_input[0]), **fields}), encoding="ascii")
            rejected = self.request(invalid, flag)
            self.assertEqual((rejected.returncode, rejected.stdout), (2, b""), label)

        self.assertEqual((target.read_bytes(), target.stat().st_mtime_ns), original_target)
        self.assertEqual(backup.read_bytes(), seed)
        for label, change in (
                ("unknown-place", {"admissionWaiting": [["clinic", [[0, 82848]]]]}),
                ("future", {"admissionWaiting": [["homes", [[0, 82848, 83000]]]]}),
                ("different-scope", {"capacityOverrides": [["clinic", 1]]}),
                ("no-wait", {"admissionWaiting": []}),
                ("service", {"serviceWaiting": [[0, 82848]]})):
            bad = self.work / f"home-admission-{label}.json"
            bad.write_text(json.dumps(json.loads(original[0]) | change))
            refused = self.request(bad, flag, "--publish", target, "--expect-review-sha256", sha(review))
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
            self.assertEqual(target.read_bytes(), seed)
        self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)

    def test_archived_nightfall_returns_to_own_home_across_reopened_native_checkpoints(self):
        inspector = TOOLS / "inspect-neutral-legacy-source.py"
        home_flag = "--allow-direct-home-return"
        partner_flag = "--allow-direct-social-trip"
        for label in ("home-east", "home-north"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                original = source.read_bytes(), source.stat().st_mtime_ns
                target = json.loads((self.work / (label + ".expected.json")).read_bytes())
                route = json.loads(self.checked(call(sys.executable, "-B", inspector, source,
                                                   "--social-source-sha256", sha(original[0]))))
                self.assertEqual(route["profile"], "simumonde-home-return-rest-energy-review-v1")
                self.assertTrue(route["requires_direct_home_rest_energy_opt_in"])
                self.assertFalse(route["requires_direct_home_return_opt_in"])
                self.assertFalse(route["requires_direct_trip_opt_in"])
                for flags in ((), (partner_flag,), (home_flag, partner_flag)):
                    refused = self.request(source, *flags)
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                review = self.checked(self.request(source, home_flag))
                review_file = self.work / (label + ".review")
                review_file.write_bytes(review)
                self.assertEqual(json.loads(review)["schema"], "simumonde-direct-home-return-review-v1")
                self.assertNotEqual(json.loads(review)["projection_sha256"], route["projection_sha256"])
                dst = self.work / (label + ".bin")
                self.checked(self.request(source, home_flag, "--publish", dst, "--expect-review-sha256", sha(review)))
                reviewed = dst.read_bytes()
                verified = json.loads(self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
                    dst, "--review", review_file, "--review-sha256", sha(review), "--native-bin", self.binary,
                    "--native-sha256", self.native_sha)))
                self.assertEqual(verified["profile"], "simumonde-direct-home-return-review-v1")
                one = self.work / (label + ".step1")
                two = self.work / (label + ".step2")
                continuous = self.work / (label + ".two")
                self.checked(call(self.binary, "fork-advance", dst, one, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", one, two, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", dst, continuous, 2, 8, 1))
                self.assertEqual(two.read_bytes(), continuous.read_bytes())
                for step, (file, expected) in enumerate(zip((dst, one, two), target, strict=True)):
                    observed = self.checked(call(self.binary, "status", file)).decode()
                    first = next(csv.DictReader(io.StringIO(observed), delimiter="\t"))
                    fields = ("time", "tick", "x", "y", "goal_x", "goal_y", "bond", "activity")
                    self.assertEqual([float(first[f]) for f in fields], expected[:-1])
                    if step == 0:
                        self.assertEqual(float(first["deadline"]), expected[-1])
                    else:
                        # The reduced social owner has no energy-rest clock.
                        # The archived rested resident postpones the deadline.
                        self.assertEqual(expected[-1], expected[0] + 400)
                        self.assertEqual(float(first["deadline"]), target[0][-1])
                wrong = json.loads(original[0])
                wrong["arrays"]["goalX"][0] = wrong["arrays"]["homeX"][1]
                changed = self.work / (label + ".foreign.json")
                changed.write_text(json.dumps(wrong), encoding="utf-8")
                refused = self.request(changed, home_flag)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                # The native reader also enforces the binding on a forged projection.
                projector = runpy.run_path(str(SCRIPT))["project"]
                projection, _ = projector(original[0], allow_home=True)
                lines = [line.split(b"\t") for line in projection.splitlines()]
                row = next(fields for fields in lines if fields[:2] == [b"resident", b"1"])
                row[-3] = b"300"
                rejected = self.work / (label + ".forged")
                direct = call(self.binary, "migrate-v03-social", rejected,
                              input=b"".join(b"\t".join(line) + b"\n" for line in lines))
                self.assertEqual((direct.returncode, direct.stdout), (1, b""))
                self.assertFalse(rejected.exists())
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)
                self.assertEqual(dst.read_bytes(), reviewed)

    def test_native_rest_energy_matches_saved_float_bits_and_the_strict_90_boundary(self):
        flag = "--allow-direct-home-rest-energy"
        for label in ("home-east", "home-north", "energy-east", "energy-north"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                original = source.read_bytes(), source.stat().st_mtime_ns
                target = json.loads((self.work / (label + ".expected.json")).read_bytes())
                meter = json.loads((self.work / (label + ".energy.json")).read_bytes())
                review_bytes = self.checked(self.request(source, flag))
                review = self.work / (label + ".energy.review")
                review.write_bytes(review_bytes)
                plan = json.loads(review_bytes)
                self.assertEqual(plan["schema"], "simumonde-home-return-rest-energy-review-v1")
                dst = self.work / (label + ".energy.backup")
                self.checked(self.request(source, flag, "--publish", dst, "--expect-review-sha256", sha(review_bytes)))
                original_checkpoint = dst.read_bytes()
                verified = json.loads(self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
                    dst, "--review", review, "--review-sha256", sha(review_bytes),
                    "--native-bin", self.binary, "--native-sha256", self.native_sha)))
                self.assertEqual(verified["profile"], plan["schema"])
                one = self.work / (label + ".energy.one")
                two = self.work / (label + ".energy.two")
                continuous = self.work / (label + ".energy.continuous")
                self.checked(call(self.binary, "fork-advance", dst, one, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", one, two, 1, 8, 1))
                self.checked(call(self.binary, "fork-advance", dst, continuous, 2, 8, 1))
                self.assertEqual(two.read_bytes(), continuous.read_bytes())
                for file, expected, energy in zip((dst, one, two), target, meter, strict=True):
                    observed = self.checked(call(self.binary, "status", file)).decode()
                    first = next(csv.DictReader(io.StringIO(observed), delimiter="\t"))
                    fields = ("time", "tick", "x", "y", "goal_x", "goal_y", "bond", "activity", "deadline")
                    self.assertEqual([float(first[f]) for f in fields], expected)
                    raw = self.checked(call(self.binary, "rest-energy", file)).decode()
                    row = next(csv.DictReader(io.StringIO(raw), delimiter="\t"))
                    self.assertEqual([int(row[key]) for key in ("energy", "remainder_bits")], energy)
                if label.startswith("energy-"):
                    self.assertEqual([row[-1] for row in target[:2]], [target[0][-1]] * 2)
                    self.assertEqual(target[2][-1], target[2][0] + 400)
                bad = json.loads(original[0])
                bad["arrays"]["energyAcc"][0] = 1.0
                rejected = self.work / (label + ".energy.invalid-source")
                rejected.write_text(json.dumps(bad))
                refused = self.request(rejected, flag)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                forged, _ = runpy.run_path(str(SCRIPT))["project"](original[0], allow_rest_energy=True)
                lines = [line.split(b"\t") for line in forged.splitlines()]
                row = next(fields for fields in lines if fields[:2] == [b"resident", b"1"])
                row[-1] = b"1"
                forged_dst = self.work / (label + ".energy.forged")
                refusal = call(self.binary, "migrate-v03-social", forged_dst,
                               input=b"".join(b"\t".join(line) + b"\n" for line in lines))
                self.assertEqual((refusal.returncode, refusal.stdout), (1, b""))
                self.assertFalse(forged_dst.exists())
                self.assertEqual(dst.read_bytes(), original_checkpoint)
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)

    def test_both_households_resume_their_own_archived_journeys_from_one_checkpoint(self):
        flag = "--allow-mixed-household-journeys"
        projector = runpy.run_path(str(SCRIPT))["project"]
        for label in ("mixed-east", "mixed-north"):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                original = source.read_bytes(), source.stat().st_mtime_ns
                expected = json.loads((self.work / (label + ".expected.json")).read_bytes())
                routed = json.loads(self.checked(call(sys.executable, "-B",
                    TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
                self.assertTrue(routed["requires_mixed_household_journeys_opt_in"])
                self.assertEqual(routed["residents"], 4)
                for other in ((), ("--allow-direct-social-trip",), ("--allow-direct-home-return",),
                              ("--allow-direct-home-rest-energy",)):
                    refused = self.request(source, *other)
                    self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                review = self.checked(self.request(source, flag))
                report = json.loads(review)
                self.assertEqual(report["schema"], "simumonde-mixed-household-journeys-review-v1")
                self.assertEqual(report["projection_sha256"], routed["projection_sha256"])
                review_path = self.work / (label + ".review")
                review_path.write_bytes(review)
                published = self.work / (label + ".bin")
                self.checked(self.request(source, flag, "--publish", published, "--expect-review-sha256", sha(review)))
                committed = published.read_bytes()
                verified = json.loads(self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
                    published, "--review", review_path, "--review-sha256", sha(review),
                    "--native-bin", self.binary, "--native-sha256", self.native_sha)))
                self.assertEqual(verified["profile"], report["schema"])
                current = published
                for index, archive in enumerate(expected):
                    status = self.checked(call(self.binary, "status", current)).decode()
                    energy = self.checked(call(self.binary, "rest-energy", current)).decode()
                    fields = ("time", "tick", "x", "y", "goal_x", "goal_y", "bond", "activity", "deadline",
                              "social", "social_bits")
                    rows = zip(csv.DictReader(io.StringIO(status), delimiter="\t"),
                               csv.DictReader(io.StringIO(energy), delimiter="\t"), strict=True)
                    actual = [[float(row[f]) for f in fields] +
                              [int(meter[f]) for f in ("energy", "remainder_bits")] for row, meter in rows]
                    def wire_positions(rows):
                        return [row[:2] + [struct.pack(">f", v) for v in row[2:6]] + row[6:] for row in rows]
                    self.assertEqual(wire_positions(actual), wire_positions(archive))
                    if index < len(expected) - 1:
                        successor = self.work / f"{label}.step-{index + 1}"
                        self.checked(call(self.binary, "fork-advance", current, successor, 1, 8))
                        current = successor
                single = self.work / (label + ".continuous")
                self.checked(call(self.binary, "fork-advance", published, single, len(expected) - 1, 8))
                self.assertEqual(current.read_bytes(), single.read_bytes())
                forged, _ = projector(original[0], allow_mixed=True)
                def refuse_native(alter, name):
                    lines = [line.split(b"\t") for line in forged.splitlines()]
                    first = next(fields for fields in lines if fields[:2] == [b"resident", b"1"])
                    third = next(fields for fields in lines if fields[:2] == [b"resident", b"3"])
                    alter(first, third)
                    refused_out = self.work / (label + ".forged-" + name)
                    refused = call(self.binary, "migrate-v03-social", refused_out,
                                   input=b"".join(b"\t".join(line) + b"\n" for line in lines))
                    self.assertEqual((refused.returncode, refused.stdout), (1, b""))
                    self.assertFalse(refused_out.exists())

                refuse_native(lambda first, third: first.__setitem__(-5, b"200"), "partner")
                refuse_native(lambda first, third: third.__setitem__(-5, b"200"), "own-home")
                # A plausible stationary row cannot satisfy the two-journey selection.
                refuse_native(lambda first, third: first.__setitem__(slice(-5, -2), [*first[2:4], b"0"]),
                              "one-journey")
                self.assertEqual(published.read_bytes(), committed)
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)

    def test_persisted_playback_replays_three_archived_rates_after_new_processes(self):
        flag = "--preserve-saved-playback-rate"
        profiles = [("rate-default", 1, ()), ("rate-fraction", 2.75, ("--allow-direct-social-trip",)),
                    ("rate-floor", 0.25, ("--allow-direct-home-rest-energy",))]
        for label, rate, profile in profiles:
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                original = source.read_bytes(), source.stat().st_mtime_ns
                expected = json.loads((self.work / (label + ".expected.json")).read_bytes())
                rates = struct.pack(">d", rate).hex()
                before = self.request(source, *profile)
                self.assertEqual((before.returncode, before.stdout), (2, b""))
                route = json.loads(self.checked(call(sys.executable, "-B",
                    TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
                self.assertTrue(route["requires_saved_playback_opt_in"])
                self.assertEqual(route["playback_rate_f64_be"], rates)
                review = self.checked(self.request(source, flag, *profile))
                receipt = json.loads(review)
                self.assertEqual(receipt["playback_rate_f64_be"], rates)
                self.assertEqual(receipt["projection_sha256"], route["projection_sha256"])
                review_path = self.work / (label + ".review")
                review_path.write_bytes(review)
                source_bin = self.work / (label + ".bin")
                self.checked(self.request(source, flag, *profile, "--publish", source_bin,
                                          "--expect-review-sha256", sha(review)))
                frozen = source_bin.read_bytes()
                args = (sys.executable, "-B", TOOLS / "verify-pinned-social-review.py", source_bin,
                        "--review", review_path, "--native-bin", self.binary, "--native-sha256", self.native_sha)
                self.checked(call(*args, "--review-sha256", sha(review)))
                forged_receipt = dict(receipt, playback_rate_f64_be=struct.pack(">d", 3.75).hex())
                forged_review = runpy.run_path(str(SCRIPT))["wire"](forged_receipt)
                review_path.write_bytes(forged_review)
                refused = call(*args, "--review-sha256", sha(forged_review))
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                copy = self.work / (label + ".copy")
                self.checked(call(self.binary, "backup", source_bin, copy))
                self.assertEqual(frozen, copy.read_bytes())
                for i, original_rows in enumerate(expected):
                    rate_text = self.checked(call(self.binary, "playback", copy)).decode()
                    self.assertEqual(rate_text, f"rate_f64_be\t{rates}\n")
                    status = self.checked(call(self.binary, "status", copy)).decode()
                    fields = ("time", "tick", "x", "y", "goal_x", "goal_y", "bond", "activity", "deadline")
                    actual = [[float(x[f]) for f in fields]
                              for x in csv.DictReader(io.StringIO(status), delimiter="\t")]
                    def wire_rows(rows):
                        return [row[:2] + [struct.pack(">f", v) for v in row[2:6]] + row[6:] for row in rows]
                    self.assertEqual(wire_rows(actual), wire_rows(original_rows))
                    if i < len(expected) - 1:
                        self.checked(call(self.binary, "advance", copy, 1))
                single = self.work / (label + ".single")
                self.checked(call(self.binary, "backup", source_bin, single))
                self.checked(call(self.binary, "advance", single, len(expected) - 1))
                self.assertEqual(single.read_bytes(), copy.read_bytes())
                override_copy = self.work / (label + ".override")
                self.checked(call(self.binary, "backup", source_bin, override_copy))
                override = self.checked(call(self.binary, "advance-at-rate", override_copy, 1, 8)).decode()
                self.assertEqual(float(next(csv.DictReader(io.StringIO(override), delimiter="\t"))["time"]),
                                 expected[0][0][0] + 48)
                self.assertEqual(self.checked(call(self.binary, "playback", override_copy)).decode(),
                                 f"rate_f64_be\t{rates}\n")
                projector = runpy.run_path(str(SCRIPT))["project"]
                wire, _ = projector(original[0], allow_direct=rate == 2.75,
                                    allow_rest_energy=rate == 0.25, preserve_rate=True)
                first, tail = wire.split(b"\n", 1)
                self.assertTrue(first.startswith(b"SM-SOCIAL-PLAYBACK-V1\t"))
                for invalid in (b"NaN", b"0.125", b"8", b"8.5"):
                    rejected = self.work / (label + ".invalid.bin")
                    result = call(self.binary, "migrate-v03-social", rejected,
                                  input=b"SM-SOCIAL-PLAYBACK-V1\t" + invalid + b"\n" + tail)
                    self.assertEqual((result.returncode, result.stdout), (1, b""))
                    self.assertFalse(rejected.exists())
                self.assertEqual(source_bin.read_bytes(), frozen)
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)

    def test_archived_paused_base_queue_resumes_at_saved_fractional_rate(self):
        profile = "--allow-base-home-admission"
        rate = "--preserve-saved-playback-rate"
        pause = "--preserve-saved-pause"
        source = self.work / "base-home-paused.json"
        source_frozen = source.read_bytes(), source.stat().st_mtime_ns
        for incomplete in ((profile,), (profile, rate), (profile, pause), (rate, pause)):
            refused = self.request(source, *incomplete)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""))
        review = self.checked(self.request(source, profile, rate, pause))
        receipt = json.loads(review)
        self.assertTrue(receipt["saved_paused"])
        self.assertEqual(receipt["playback_rate_f64_be"], struct.pack(">d", 2.75).hex())
        route = json.loads(self.checked(call(sys.executable, "-B",
            TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(source_frozen[0]))))
        for decision in ("requires_saved_pause_opt_in", "requires_saved_playback_opt_in",
                         "requires_base_home_admission_opt_in"):
            self.assertTrue(route[decision])
        self.assertEqual(route["projection_sha256"], receipt["projection_sha256"])
        target = self.work / "base-paused.bin"
        receipt_file = self.work / "base-paused.review"
        receipt_file.write_bytes(review)
        self.checked(self.request(source, profile, rate, pause, "--publish", target,
                                  "--expect-review-sha256", sha(review)))
        self.checked(call(sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
            target, "--review", receipt_file, "--review-sha256", sha(review),
            "--native-bin", self.binary, "--native-sha256", self.native_sha))
        frozen = target.read_bytes(), target.stat().st_mtime_ns
        absent = self.work / "base-paused.refused"
        for command in (("base-fork-advance", target, absent, 1, "saved"),
                        ("base-fork-advance", target, absent, 1, 8),
                        ("set-paused", target, "resume")):
            refused = call(self.binary, *command)
            self.assertEqual((refused.returncode, refused.stdout), (1, b""), command)
            self.assertFalse(absent.exists())
        active = self.work / "base-resumed.bin"
        self.assertEqual(self.checked(call(self.binary, "base-pause-state", target)), b"paused\t1\n")
        self.checked(call(self.binary, "base-fork-resume", target, active))
        self.assertEqual(self.checked(call(self.binary, "base-pause-state", active)), b"paused\t0\n")
        for command in ("base-status", "base-home-waits", "base-rest-energy", "base-playback"):
            self.assertEqual(self.checked(call(self.binary, command, active)),
                             self.checked(call(self.binary, command, target)), command)
        refused = call(self.binary, "base-fork-resume", active, absent)
        self.assertEqual((refused.returncode, refused.stdout), (1, b""))
        self.assertFalse(absent.exists())
        current = active
        expected = json.loads((self.work / "base-home-paused.expected.json").read_bytes())
        for index, row in enumerate(expected):
            if index:
                evolved = self.work / f"base-resumed-{index}.bin"
                self.checked(call(self.binary, "base-fork-advance", current, evolved, 1, "saved"))
                current = evolved
            def table(command):
                return list(csv.DictReader(io.StringIO(
                    self.checked(call(self.binary, command, current)).decode()), delimiter="\t"))
            for resident, (state, rest) in enumerate(zip(table("base-status"), table("base-rest-energy"), strict=True)):
                for key in ("time", "tick", "seed", "bond"):
                    self.assertEqual(float(state[key]), row[key], (index, resident, key))
                for key in ("x", "y", "goal_x", "goal_y"):
                    self.assertEqual(struct.pack("<f", float(state[key])),
                                     struct.pack("<f", row[key][resident]), (index, resident, key))
                for key in ("activity", "deadline"):
                    self.assertEqual(float(state[key]), row[key][resident], (index, resident, key))
                self.assertEqual((int(rest["energy"]), int(rest["remainder_bits"])),
                                 (row["energy"][resident], row["energy_bits"][resident]))
            self.assertEqual([(int(w["id"]), float(w["first"]), float(w["last"]))
                              for w in table("base-home-waits")],
                             [(slot+1, first, last[0] if last else first)
                              for _, queue in row["waits"] for slot, first, *last in queue])
        together = self.work / "base-resumed-all.bin"
        self.checked(call(self.binary, "base-fork-advance", active, together, len(expected)-1, "saved"))
        self.assertEqual(current.read_bytes(), together.read_bytes())

        # Model a lost publication acknowledgement: only the already
        # published result may confirm the exact requested continuation.
        verifier = (self.binary, "base-verify-fork-advance", active)
        committed = together.read_bytes(), together.stat().st_mtime_ns
        active_frozen = active.read_bytes(), active.stat().st_mtime_ns
        self.assertEqual(self.checked(call(*verifier, together, len(expected)-1, "saved")),
                         b"scope\toutcome\nbase-household-fork\tverified-exact\n")
        stage = self.work / ".simumonde-stage-2206-0"
        stage.write_bytes(committed[0])
        wrong = self.work / "other-valid-fork.bin"
        self.checked(call(self.binary, "base-fork-advance", active, wrong, 1, "saved"))
        wrong_frozen = wrong.read_bytes(), wrong.stat().st_mtime_ns
        files = set(self.work.iterdir())
        for output, ticks, rate in ((absent, len(expected)-1, "saved"),
                                    (stage, len(expected)-1, "saved"),
                                    (active, len(expected)-1, "saved"),
                                    (wrong, len(expected)-1, "saved"),
                                    (together, len(expected)-1, 8),
                                    (together, len(expected)-2, "saved")):
            refused = call(*verifier, output, ticks, rate)
            self.assertEqual((refused.returncode, refused.stdout), (1, b""), output)
        self.assertEqual(set(self.work.iterdir()), files)
        self.assertEqual((active.read_bytes(), active.stat().st_mtime_ns), active_frozen)
        self.assertEqual((together.read_bytes(), together.stat().st_mtime_ns), committed)
        self.assertEqual((wrong.read_bytes(), wrong.stat().st_mtime_ns), wrong_frozen)
        self.assertEqual((target.read_bytes(), target.stat().st_mtime_ns), frozen)
        self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), source_frozen)

    def test_pinned_paused_archived_visit_remains_frozen_until_an_explicit_native_resume(self):
        flag = "--preserve-saved-pause"
        for label, rate in (("paused-default", 8), ("paused-fraction", 2.75)):
            with self.subTest(label=label):
                source = self.work / (label + ".json")
                original = source.read_bytes(), source.stat().st_mtime_ns
                baseline = json.loads((self.work / (label + ".expected.json")).read_bytes())
                profile = ("--allow-direct-social-trip",)
                if rate != 8:
                    profile += ("--preserve-saved-playback-rate",)
                result = self.request(source, *profile)
                self.assertEqual((result.returncode, result.stdout), (2, b""))
                route = json.loads(self.checked(call(sys.executable, "-B",
                    TOOLS / "inspect-neutral-legacy-source.py", source, "--social-source-sha256", sha(original[0]))))
                self.assertTrue(route["requires_saved_pause_opt_in"])
                self.assertEqual(route.get("requires_saved_playback_opt_in", False), rate != 8)
                review = self.checked(self.request(source, flag, *profile))
                receipt = json.loads(review)
                self.assertIs(receipt["saved_paused"], True)
                self.assertEqual(receipt["projection_sha256"], route["projection_sha256"])
                review_path = self.work / (label + ".review")
                review_path.write_bytes(review)
                committed = self.work / (label + ".bin")
                self.checked(self.request(source, flag, *profile, "--publish", committed,
                                          "--expect-review-sha256", sha(review)))
                frozen = committed.read_bytes(), committed.stat().st_mtime_ns
                verify = (sys.executable, "-B", TOOLS / "verify-pinned-social-review.py",
                          committed, "--review", review_path, "--native-bin", self.binary,
                          "--native-sha256", self.native_sha)
                self.checked(call(*verify, "--review-sha256", sha(review)))
                false_review = runpy.run_path(str(SCRIPT))["wire"](dict(receipt, saved_paused=False))
                review_path.write_bytes(false_review)
                negative = call(*verify, "--review-sha256", sha(false_review))
                self.assertEqual((negative.returncode, negative.stdout), (2, b""))
                self.assertEqual(self.checked(call(self.binary, "pause-state", committed)), b"paused\t1\n")
                absent = self.work / (label + ".refused-fork")
                for cmd in (("advance", committed, 1), ("advance-at-rate", committed, 1, 8),
                            ("fork-advance", committed, absent, 1, rate),
                            ("request-visit", committed, 1), ("set-paused", committed, "toggle")):
                    rejected = call(self.binary, *cmd)
                    self.assertEqual((rejected.returncode, rejected.stdout), (1, b""), cmd)
                self.assertFalse(absent.exists())
                frozen_status = self.checked(call(self.binary, "status", committed))
                self.assertEqual(self.checked(call(self.binary, "set-paused", committed, "pause")), frozen_status)
                self.assertEqual((committed.read_bytes(), committed.stat().st_mtime_ns), frozen)
                active = self.work / (label + ".active")
                self.checked(call(self.binary, "backup", committed, active))
                self.assertEqual(self.checked(call(self.binary, "set-paused", active, "resume")), frozen_status)
                self.assertEqual(self.checked(call(self.binary, "pause-state", active)), b"paused\t0\n")
                stopped = active.read_bytes(), active.stat().st_mtime_ns
                self.checked(call(self.binary, "set-paused", active, "resume"))
                self.assertEqual((active.read_bytes(), active.stat().st_mtime_ns), stopped)
                self.checked(call(self.binary, "set-paused", active, "pause"))
                self.assertEqual(active.read_bytes(), frozen[0])
                self.checked(call(self.binary, "set-paused", active, "resume"))
                for i, original_rows in enumerate(baseline):
                    status = self.checked(call(self.binary, "status", active)).decode()
                    fields = ("time", "tick", "x", "y", "goal_x", "goal_y", "bond", "activity", "deadline")
                    actual = [[float(x[f]) for f in fields]
                              for x in csv.DictReader(io.StringIO(status), delimiter="\t")]
                    def wire_rows(rows):
                        return [row[:2] + [struct.pack(">f", v) for v in row[2:6]] + row[6:] for row in rows]
                    self.assertEqual(wire_rows(actual), wire_rows(original_rows))
                    if i < len(baseline) - 1:
                        self.checked(call(self.binary, "advance", active, 1))
                single = self.work / (label + ".continuous")
                self.checked(call(self.binary, "backup", committed, single))
                self.checked(call(self.binary, "set-paused", single, "resume"))
                self.checked(call(self.binary, "advance", single, len(baseline) - 1))
                self.assertEqual(active.read_bytes(), single.read_bytes())
                with_receipts = self.work / (label + ".receipts")
                with_receipts.write_text(json.dumps(dict(json.loads(original[0]), commandReceipts=[{}])))
                refused = self.request(with_receipts, flag, *profile)
                self.assertEqual((refused.returncode, refused.stdout), (2, b""))
                self.assertEqual((source.read_bytes(), source.stat().st_mtime_ns), original)
                self.assertEqual((committed.read_bytes(), committed.stat().st_mtime_ns), frozen)

    def test_v3_direct_trip_refuses_an_unbound_goal_a_block_or_a_waypoint(self):
        original = self.work / "direct-east.json"
        flag = "--allow-direct-social-trip"
        src = self.work / "changed.json"
        out = self.work / "refused.bin"
        review = self.checked(self.request(original, flag))
        for column, value in (("goalX", 151), ("state", 0), ("routeCount", 1), ("activity", 0)):
            mutated = json.loads(original.read_bytes())
            mutated["arrays"][column][0] = value
            src.write_text(json.dumps(mutated))
            result = self.request(src, flag, "--publish", out, "--expect-review-sha256", sha(review))
            self.assertEqual((result.returncode, result.stdout), (2, b""))
            self.assertFalse(out.exists())
        self.assertEqual(self.request(self.work / "contact.json", flag).returncode, 2)
        crossed = self.request(self.work / "direct-north.json", flag, "--publish", out,
                               "--expect-review-sha256", sha(review))
        self.assertEqual((crossed.returncode, crossed.stdout), (2, b""))
        self.assertFalse(out.exists())
        projected, _ = runpy.run_path(str(SCRIPT))["project"](original.read_bytes(), allow_direct=True)
        changed = projected.replace(b"\t152.0\t100.0\t1\n", b"\t151.0\t100.0\t1\n")
        self.assertNotEqual(changed, projected)
        unbound = call(self.binary, "migrate-v03-social", out, input=changed)
        self.assertNotEqual(unbound.returncode, 0)
        self.assertEqual(unbound.stdout, b"")
        self.assertFalse(out.exists())

    def test_v3_social_native_reader_refuses_malformed_projection_before_output(self):
        projected, _ = runpy.run_path(str(SCRIPT))["project"]((self.work / "contact.json").read_bytes())
        dst = self.work / "native-refused.bin"
        for raw in (
            projected.replace(b"bond\t0\t74", b"bond\t0\t101"),
            projected.replace(b"\t0.75\t6", b"\t0.1\t6"),
            projected.replace(b"resident\t2", b"resident\t1"),
            projected + b"unexpected\n",
            projected.rstrip(b"\n"),
            b"0" * (12 * 1024 + 1),
        ):
            self.assertNotEqual(raw, projected)
            result = call(self.binary, "migrate-v03-social", dst, input=raw)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"")
            self.assertFalse(dst.exists())

    def test_v3_social_review_refuses_unselected_activity_shapes_and_changed_pins(self):
        original = self.work / "contact.json"
        review = self.checked(self.request(original))
        dst = self.work / "refused.bin"
        mutated = self.work / "variant.json"
        for key in ("routeCount", "jobs", "activity", "hunger", "socialAcc", "state"):
            document = json.loads(original.read_bytes())
            document["arrays"][key][0] = 90 if key == "hunger" else 0.1 if key == "socialAcc" else 1
            mutated.write_text(json.dumps(document))
            result = self.request(mutated, "--publish", dst, "--expect-review-sha256", sha(review))
            self.assertEqual((result.returncode, result.stdout), (2, b""), key)
            self.assertFalse(dst.exists())
        for field, value in (("futureField", []), ("paused", True), ("speed", 1), ("commandReceipts", [{}])):
            document = json.loads(original.read_bytes())
            document[field] = value
            mutated.write_text(json.dumps(document))
            refused = self.request(mutated)
            self.assertEqual((refused.returncode, refused.stdout), (2, b""), field)
        self.assertEqual(self.request(original, native="0" * 64).returncode, 2)
        self.assertEqual(self.request(original, pin="0" * 64).returncode, 2)
        valid_other = self.work / "separation.json"
        result = self.request(valid_other, "--publish", dst, "--expect-review-sha256", sha(review))
        self.assertEqual((result.returncode, result.stdout), (2, b""))
        self.assertFalse(dst.exists())
        original.with_name(original.name + ".journal").write_bytes(b"")
        self.assertEqual(self.request(original).returncode, 2)


if __name__ == "__main__":
    unittest.main()
