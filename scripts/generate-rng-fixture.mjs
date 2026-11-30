// Reference instrumentation only.
import { World } from '../reference/javascript/src/core.mjs';
for (const seed of [0, 1, 17, 731, 7341, 2147483648, 4294967295]) {
  const world = new World(1, 1);
  world.seed = seed >>> 0 || 1;
  const values = [];
  for (let i = 0; i < 8; i++) {
    const fraction = world.rand();
    if (fraction * 4294967296 !== world.seed) throw new Error('inconsistent reference state');
    values.push(world.seed);
  }
  console.log([seed, ...values].join('\t'));
}
