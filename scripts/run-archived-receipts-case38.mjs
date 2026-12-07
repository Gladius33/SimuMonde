import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { World } from "./src/core.mjs";
import { createSimulationBackend } from "./outils/backend.mjs";

// Synthetic archived kernel failure only. The temporary root is isolated by
// the trusted Python verifier and contains the pinned archived modules.
const savePath = "case38-world.json";
const world = new World(20);
world.setBuildingCapacity("farm", 0);
world.beginLiquidation(1);
world.settleClosedPayroll(1);
world.releaseLiquidationWorkers(1);
world.legacyWageArrears.set(world.capacity, 7);
await writeFile(savePath, JSON.stringify(world.serialize()), { flag: "wx" });
const backend = await createSimulationBackend({ savePath, startClock: false });
try {
  assert.equal(new URL(backend.url).hostname, "127.0.0.1");
  const before = backend.world().serialize();
  const published = await readFile(savePath);
  const original = backend.world().writeOffLiquidationClaims;
  let changed = false;
  backend.world().writeOffLiquidationClaims = function (firm) {
    original.call(this, firm);
    changed = this.liquidationLossReport(firm).total === 7;
    throw new Error("case 38: injected after mutation");
  };
  const submit = () => fetch(backend.url + "/api/v1/command", {
    method: "POST",
    headers: {
      "Authorization": "Bearer " + backend.token,
      "Content-Type": "application/json",
      "Idempotency-Key": "rollback-test-0001",
    },
    body: JSON.stringify({ type: "writeOffLiquidationClaims", firm: 1 }),
  });
  const failure = await submit();
  assert.equal(failure.status, 400);
  await failure.arrayBuffer();
  assert.equal(changed, true);
  assert.deepEqual(backend.world().serialize(), before);
  assert.deepEqual(await readFile(savePath), published);
  const retry = await submit();
  assert.equal(retry.status, 200);
  const { result } = await retry.json();
  assert.equal(result.amount, 7);
  console.log("reference-case38-start");
  console.log("failure-observed\t" + (failure.status === 400 && changed));
  console.log("state-restored\ttrue");
  console.log("same-key-applied\t" + (retry.status === 200));
  console.log("result\t" + result.amount);
  console.log("reference-case38-end");
} finally {
  await backend.close();
}
