// Run only against the verified v0.4.126 reference, outside the Git worktree.
import assert from 'node:assert/strict';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
const root = resolve(process.argv[2]);
const load = name => import(pathToFileURL(resolve(root, 'src', name)).href);
const {Occupancy, capacityFor} = await load('occupancy.mjs');
const {SpatialGrid} = await load('spatial.mjs');
const place = (id, x, y, w = 10, h = 10, maxOccupants = 1) =>
  ({id, x, y, w, h, maxOccupants});
const record = (id, ...values) => console.log([id, ...values].join('\t'));
const setup = (places, x, y) => {
  const grid = new SpatialGrid(100, 100, x.length);
  grid.rebuild(x, y);
  const occ = new Occupancy(places);
  occ.rebuild(grid, x, y);
  return [occ, grid];
};
const report = occ => occ.report().map(p => p.occupants).join(',');
const allows = (occ, cases) => cases.map(coords => Number(occ.allows(...coords))).join(',');
console.log('case\tobservation');
{
  const places = [{id:'a',x:4,y:4,w:12,h:12}, {id:'b',x:10,y:10,w:12,h:12}];
  const x = [5,15,30], y = [5,15,30], rows = [];
  const [occ, grid] = setup(places, x, y);
  for (const [i,nx,ny] of [[0,11,11],[1,25,25],[2,16,16],[0,4,4],[2,90,90]]) {
    occ.moved(x[i],y[i],nx,ny); x[i] = nx; y[i] = ny; grid.update(i,nx,ny);
    const ref = new Occupancy(places);
    ref.rebuild(grid,x,y);
    assert.deepEqual(occ.report(),ref.report());
    rows.push(report(occ));
  }
  record(162, rows.join(';'));
}
{
  const places = [place('a',10,10), place('b',15,15)];
  const x = [16], y = [16];
  const [occ, grid] = setup(places,x,y);
  const full = [occ.full.size];
  occ.moved(16,16,12,12); full.push(occ.full.size);
  const decisions = allows(occ, [[30,30,22,22],[30,30,16,16]]);
  x[0] = 30; y[0] = 30; grid.rebuild(x,y); occ.rebuild(grid,x,y);
  full.push(occ.full.size);
  record(163, full.join(','), decisions);
}
{
  const empty = new Occupancy([]);
  const emptyMove = Number(empty.allows(0,0,10,10));
  empty.moved(0,0,10,10);
  const occ = new Occupancy([place('a',10,10)]);
  occ.moved(0,0,5,5); const outside = report(occ);
  occ.moved(5,5,10,10); const crossing = Number(occ.allows(0,0,20,20));
  occ.moved(10,10,30,30);
  record(164, emptyMove, empty.report().length, outside, crossing, occ.full.size);
}
{
  const occ = new Occupancy([place('a',10,10)]);
  occ.moved(0,0,15,15);
  record(165, allows(occ, [[0,15,30,15],[15,0,15,30],[0,0,30,30],
    [0,9,30,9],[0,10,30,10],[15,15,30,15],[0,0,0,0]]));
}
{
  const occ = new Occupancy([place('a',10,10), place('b',18,10)]);
  occ.moved(0,0,19,15);
  const before = Number(occ.allows(15,15,30,15));
  occ.moved(19,15,40,15);
  record(166, before, Number(occ.allows(0,15,40,15)), occ.full.size);
}
record(167, ['farm','clinic','market','homes','depot','unknown']
  .map(kind => capacityFor({w:20,h:30,kind})).join(','),
  capacityFor({w:20,h:30,kind:'homes',maxOccupants:7}));
