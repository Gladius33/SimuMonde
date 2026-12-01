// Reference instrumentation only; pass the extracted V0.4.126 directory.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const { World, PLACES } = await import(pathToFileURL(resolve(process.argv[2], 'src/core.mjs')));
const food = new World(12, 1);
const market = PLACES[2];
food.activity.fill(4);
food.hunger.fill(90);
food.wallet.fill(100);
food.x.fill(market.x + 20);
food.y.fill(market.y + 20);
food.goalX.set(food.x);
food.goalY.set(food.y);
food.tickCount = 5;
food._serveDestinations(food.time);
console.log(JSON.stringify({ kind: 'food', served: [...food.hunger.keys()].filter(i => food.hunger[i] === 48), waiting: [...food.serviceWaiting.keys()].map(k => Math.floor(k / 2)) }));
const clinic = new World(3, 1);
const place = PLACES[1];
clinic.activity.fill(5);
clinic.health.set([40, 10, 40]);
clinic.medicine = 2;
clinic.x.fill(place.x + 20);
clinic.y.fill(place.y + 20);
clinic.goalX.set(clinic.x);
clinic.goalY.set(clinic.y);
clinic.routeCount[2] = 255;
clinic.nextDecision.fill(1e9);
clinic.tickCount = 1;
clinic._serveDestinations(clinic.time + 1.2, clinic.time);
console.log(JSON.stringify({ kind: 'clinic', health: [...clinic.health], medicine: clinic.medicine, treated: clinic.treated, waiting: [...clinic.serviceWaiting], nextDecision: [...clinic.nextDecision] }));
for (const [job, employer, cash, treasury, wallet, spent] of [
  [1, 1, 0, 500, 0, 119], [2, 2, 1, 121, 65534, 0],
  [3, 3, 0, 50, 5, 0], [3, 5, 1, 500, 0, 0],
  [1, 1, 10, 120, 65535, 0], [1, 1, 0, 120, 0, 0],
]) {
  const w = new World(1, 1);
  w.jobs[0] = job;
  w.employer[0] = employer;
  w.wallet[0] = wallet;
  w.treasury = treasury;
  w.wagesPaid = 0;
  w.ledgerSeq = 0;
  if (employer === 5) {
    w.openMarketAccount('market-east');
    w.marketAccounts.get('market-east').cash = cash;
  } else {
    w.businessCash[job] = cash;
    if (job < 3) w.essentialAidSpent[job - 1] = spent;
  }
  for (let k = 0; k < 2; k++) w.payWage(0);
  console.log(JSON.stringify({ kind: 'wage', input: [job, employer, cash, treasury, wallet, spent], output: [employer === 5 ? w.marketAccounts.get('market-east').cash : w.businessCash[job], w.treasury, w.wallet[0], employer === 5 ? (w.wageArrears.get(0) || 0) : (w.legacyWageArrears.get(job) || 0), w.wagesPaid, w.ledgerSeq, job < 3 ? w.essentialAidSpent[job - 1] : 0] }));
}
