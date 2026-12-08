// Dependency-free checks of the actual threat drawing functions.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const root = path.join(__dirname, '../public/js');
for (const file of fs.readdirSync(root).filter(f => f.endsWith('.js'))) {
  new vm.Script(fs.readFileSync(path.join(root, file), 'utf8'), { filename: file });
}
const source = fs.readFileSync(path.join(root, 'main.js'), 'utf8');
const functions = source.slice(source.indexOf('  function arcLine('), source.indexOf('  function drawAreas('));
const calls = [];
const W = { zones: [] };
const R = {
  line: (...args) => calls.push(['line', ...args]),
  spr: (...args) => calls.push(['spr', ...args]),
  sector: (...args) => calls.push(['sector', ...args]),
};
const ctx = { W, R, G: { cam: { x: -1000, y: -1000, vw: 2000, vh: 2000 } },
  A: { sprites: { white: 'white', disc: 'disc', zone: 'zone', auraEdge: 'edge', warn: 'warn' } },
  col: s => s, WHITE: 'white' };
vm.createContext(ctx);
vm.runInContext(functions, ctx);
function draw(extra = {}) {
  calls.length = 0;
  W.zones = [{ team: 1, x: 0, y: 0, r: 100, w: 40, h: 20, ang: Math.PI / 2,
    arc: Math.PI / 2, t: .8, delay: 1, state: 0, shape: 1, ...extra }];
  ctx.drawZones(0, true);
  return calls.filter(c => c[0] === 'line');
}
function near(actual, expected) {
  assert.equal(actual.length, expected.length);
  actual.forEach((v, i) => assert(Math.abs(v - expected[i]) < 1e-8, `${actual} != ${expected}`));
}
let lines = draw();
assert.equal(lines.length, 4);
near(lines[0].slice(1, 5), [10, -20, 10, 20]);
near(lines[2].slice(1, 5), [-10, 20, -10, -20]);
lines = draw({ shape: 3 });
assert.equal(lines.length, 4, 'Ray includes both end caps');
near(lines[2].slice(1, 5), [-20, 0, 20, 0]);
near(lines[3].slice(1, 5), [-20, 100, 20, 100]);
lines = draw({ shape: 2, ang: 0 });
near(lines.at(-2).slice(1, 5), [0, 0, Math.SQRT1_2 * 100, -Math.SQRT1_2 * 100]);
near(lines.at(-1).slice(1, 5), [0, 0, Math.SQRT1_2 * 100, Math.SQRT1_2 * 100]);
draw({ shape: 0 });
assert(calls.some(c => c[0] === 'spr' && c[1] === 'edge' && c[4] === 200 && c[5] === 200));
const dense = { ...W.zones[0] };
W.zones = Array.from({ length: 200 }, () => ({ ...dense }));
calls.length = 0;
ctx.drawZones(0, true);
assert.equal(calls.filter(c => c[0] === 'spr' && c[1] === 'edge').length, 200);
assert(calls.filter(c => c[0] === 'spr' && c[1] === 'edge').every(c => c[8] >= .36),
  'Dense hostile contours retain minimum opacity independently of decorative quality');
console.log('All client scripts parse; threat geometry and dense hostile visibility passed');
