// Reference instrumentation only.
import { World } from '../reference/javascript/src/core.mjs';
const fields = ['x','y','goalX','goalY','homeX','homeY','health','energy','hunger','social','jobs','employer','wallet','agentIds','lastUpdate','nextDecision'];
for (const [n,s] of [[1,0],[3,731],[5,4294967295]]) {
  const w = new World(n,s);
  for (let i=0;i<n;i++) console.log([n,s,i,w.seed,...fields.map(f=>w[f] instanceof Float32Array?new Uint32Array(w[f].buffer)[i]:w[f][i])].join('\t'));
}
