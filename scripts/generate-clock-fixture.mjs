// Reference instrumentation only; does not modify the historical engine.
import { FixedStepScheduler } from '../reference/javascript/src/scheduler.mjs';
const c = new FixedStepScheduler({tickMs:100,maxCatchUpTicks:3,maxGapMs:1000,maxDebtMs:1200});
for (const [now,paused] of [[0,false],[30,false],[105,false],[305,false],[5305,false],[5330,false],[9000,true],[9050,false],[9100,false]]) {
  const count = c.advance(now,()=>{},paused);
  const t = c.telemetry();
  console.log([now,+paused,count,t.ticks,t.debtMs,t.droppedMs,t.gapEvents,t.catchUpEvents].join('\t'));
}
