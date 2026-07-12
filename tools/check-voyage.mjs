// Plays the browser game's rules with a fixed script and writes what happened;
// the Rust twin must reproduce it exactly (see src/voyage/sim.rs tests).
import fs from 'node:fs';
const here = new URL('..', import.meta.url).pathname;
let src = fs.readFileSync(here + 'docs/voyage.js', 'utf8').replace('window.Voyage=Voyage', 'window.Voyage=Voyage;window.Sim=Sim;window.rng=rng');
globalThis.window = {}; (0, eval)(src);
const { Sim, rng } = window; let out = '';
for (const [m, a] of [['level', 0], ['level', 3], ['level', 5], ['level', 6], ['endless', 5], ['daily', 20261222]]) {
  const s = new Sim(m, a), r = rng(9); let j = false, d = false;
  for (let f = 0; f < 3000; f++) { if (f % 9 === 0) { const q = r(); j = q < .4; d = q > .8 } s.hull = 3; s.step(j, d) }
  out += `${s.e.length} ${s.x.toFixed(3)} ${s.y.toFixed(3)} ${s.score} ${s.got} ${s.hits} ${s.f}\n`;
}
fs.writeFileSync(here + 'src/voyage/seas.txt', out); console.log(out);
