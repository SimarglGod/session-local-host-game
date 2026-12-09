// Dependency-free contracts for the real settings, renderer and frame scheduler.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const src = name => fs.readFileSync('public/js/' + name + '.js', 'utf8');
function settings(storage) {
  const s = src('ui');
  const ctx = { G: {}, localStorage: storage, document: { getElementById() {} } };
  ctx.window = ctx;
  vm.createContext(ctx);
  vm.runInContext(s.slice(0, s.indexOf('  function set(id, text)')) + '})();', ctx);
  return ctx.G.ui;
}
let saved;
const U = settings({ getItem: () => null, setItem: (k, v) => { saved = v; } });
assert.equal(U.set.fps, 0, 'Existing users retain uncapped rendering');
assert.equal(U.normalizeSettings({ fps: 144, renderScale: NaN }).renderScale, 1);
assert.equal(U.normalizeSettings({ fps: '30', numbers: 'false' }).fps, 0);
assert.equal(U.normalizeSettings({ renderScale: -9, dprCap: 99 }).renderScale, .5);
assert.equal(U.normalizeSettings({ dprCap: 99 }).dprCap, 2);
for (const bad of ['{bad', 'null', '[]', '42']) {
  assert.equal(settings({ getItem: () => bad }).set.renderScale, 1);
}
assert.equal(settings({ getItem: () => { throw Error('blocked'); } }).set.fps, 0);
U.set.zoom = 1.2;
U.applySet = U.renderSettings = () => {};
U.setGraphicsPreset('low');
assert.equal(U.graphicsPreset(), 'low');
assert.equal(U.set.zoom, 1.2);
assert.equal(JSON.parse(saved).renderScale, .75);
U.set.fps = 30;
assert.equal(U.graphicsPreset(), 'custom');
U.setGraphicsPreset('normal');
assert.equal(U.set.zoom, 1.2);
assert.equal(U.set.renderScale, 1);
const render = src('render');
const R = { canvas: {}, renderScale: .75, dprCap: 1 };
const ctx = { R, window: { devicePixelRatio: 2, innerWidth: 1280, innerHeight: 900 } };
vm.createContext(ctx);
vm.runInContext(render.slice(render.indexOf('  R.resize ='), render.indexOf('  function uploadAtlas')), ctx);
R.resize();
assert.equal(R.canvas.width, 960);
assert.equal(R.canvas.height, 675);
R.renderScale = 1; R.dprCap = 2; R.resize();
assert.equal(R.canvas.width, 2560);
const main = src('main');
for (const hz of [60, 120, 144]) for (const fps of [30, 60]) {
  const PF = {}, C = { PF };
  vm.createContext(C);
  vm.runInContext(main.slice(main.indexOf('  PF.cost ='), main.indexOf('  PF.sample =')), C);
  let draws = 0;
  for (let i = 0; i < hz * 10; i++) if (PF.due(i * 1000 / hz, fps)) draws++;
  assert(Math.abs(draws - fps * 10) <= 1, `${hz}Hz / ${fps}FPS: ${draws}`);
  assert(PF.due(60000, fps));
  assert(!PF.due(60000, fps), 'No catch-up burst after pause');
  assert(PF.due(60001, 0), 'Changing limit applies immediately');
}
const frame = main.slice(main.indexOf('  function frame(now)'), main.indexOf('  function init()'));
for (const call of ['N.tick(now)', 'G.input.send(dt)', 'F.update(dt)', 'U.update(now)']) {
  assert(frame.indexOf(call) < frame.indexOf('if (!PF.due'), call + ' runs on skipped draw frames');
}
const PF = { buf: new Float32Array(600), i: 0, n: 0, frames: 0, acc: 0, cnt: 0 };
const quality = { PF, U: { set: { fps: 30 } }, F: { q: 1 } };
vm.createContext(quality);
vm.runInContext(main.slice(main.indexOf('  PF.sample ='), main.indexOf('  PF.text =')), quality);
for (let i = 0; i < 120; i++) PF.sample(1000 / 30, 3);
assert.equal(quality.F.q, 1, 'Intentional 30FPS does not reduce adaptive quality');
const fxctx = { window: { G: {} } };
vm.createContext(fxctx); vm.runInContext(src('fx'), fxctx);
const F = fxctx.window.G.fx;
F.set.particles = 0; F.burst(0, 0, 20, {}, 10, 2, 1);
assert.equal(F.n, 0);
// Execute the real frame function: capping draws must not cap input/network ticks.
for (const fps of [30, 60]) {
  const calls = { net: 0, input: 0, draws: 0, effects: 0 };
  const perf = { buf: new Float32Array(600), i: 0, n: 0, frames: 0, acc: 0, cnt: 0 };
  const G = { cam: { zoom: 1 }, input: { send() { calls.input++; } } };
  const C = {
    PF: perf, G, last: 0, lastPhase: 0, tmp: {}, requestAnimationFrame() {},
    performance: { now: () => 0 },
    U: { set: { fps }, update() {}, sync() {} },
    F: { q: 1, update() { calls.effects++; } },
    N: { tick() { calls.net++; }, serverNow: () => 0, me: 1 },
    W: { players: new Map(), phase: 0, stepProjectiles() {}, time: 0, DT: .01, INTERP: .01 },
    R: { canvas: { getBoundingClientRect: () => ({ width: 1280, height: 900 }) } },
    draw() { calls.draws++; },
  };
  vm.createContext(C);
  vm.runInContext(main.slice(main.indexOf('  PF.cost ='), main.indexOf('  PF.text =')) + frame, C);
  for (let i = 1; i <= 1200; i++) C.frame(i * 1000 / 120);
  assert.equal(calls.net, 1200);
  assert.equal(calls.input, 1200);
  assert.equal(calls.effects, 1200);
  assert(Math.abs(calls.draws - fps * 10) <= 1);
}
console.log('Low-PC settings, DPR, frame pacing, input independence and effects contracts passed');
