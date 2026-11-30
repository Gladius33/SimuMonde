// Deterministic reference instrumentation, not a performance benchmark.
import { FixedStepScheduler } from '../reference/javascript/src/scheduler.mjs';
let t = 0;
Object.defineProperty(globalThis,'performance',{value:{now:()=>t}});
const s = new FixedStepScheduler({window:4});
s.advance(0,()=>{});
let now=0;
for (const ms of [1,4,2,8,3,5]) {
  s.advance(now+=100,()=>{t+=ms});
  const v=s.telemetry();
  console.log([ms,v.sampleCount,v.p50Ms,v.p95Ms,v.p99Ms,v.avgMs,v.budgetPctP95].join('\t'));
}
