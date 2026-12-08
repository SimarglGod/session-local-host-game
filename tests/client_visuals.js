// node tests/client_visuals.js
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const G = { net: { me: 1 } };
const source = path.join(__dirname, '../public/js/world.js');
vm.runInNewContext(fs.readFileSync(source, 'utf8'), { window: { G }, TextDecoder });
const world = G.world;
const local = { id: 1, x: 120, y: 200, px: 100, py: 200, pt: 1, t: 2, fl: 0 };
const remote = { id: 2, x: 260, y: 280, px: 200, py: 240, pt: 1, t: 2, fl: 0 };
world.players.set(local.id, local);
world.players.set(remote.id, remote);
world.predReset(148, 226);

const out = {};
world.markPosition({ owner: local.id, x: 112, y: 200 }, 'aura', 1.5, out);
assert.deepEqual(out, { x: 148, y: 226 }, 'Aura uses the local player render position');
world.markPosition({ owner: remote.id, x: 252, y: 278 }, 'aura', 1.5, out);
assert.deepEqual(out, { x: 230, y: 260 }, 'Aura follows remote interpolation');
world.markPosition({ owner: local.id, x: 160, y: 180 }, 'orb', 1.5, out);
assert.deepEqual(out, { x: 188, y: 206 }, 'Orbit preserves its offset around the moving player');
world.markPosition({ owner: local.id, x: 185, y: 300 }, 'drone', 1.5, out);
assert.deepEqual(out, { x: 185, y: 300 }, 'Independent visuals keep their world coordinates');

const beam = { x0: 140, y0: 200, x1: 300, y1: 200, muzzle: { owner: local.id, x: 20, y: 0 } };
world.beamPosition(beam, 1.5, out);
assert.deepEqual(out, { x: 168, y: 226 }, 'The beam starts at the predicted position of the weapon');
assert.equal(beam.x1, 300, 'The beam endpoint remains authoritative');
world.beamPosition({ ...beam, muzzle: { owner: remote.id, x: 20, y: 0 } }, 1.5, out);
assert.deepEqual(out, { x: 250, y: 260 }, 'The remote beam follows the interpolated weapon position');
world.beamPosition({ ...beam, muzzle: null }, 1.5, out);
assert.deepEqual(out, { x: 140, y: 200 }, 'Residual beams retain their original world position');

console.log('Client visual checks passed');

// A projectile cannot move backwards before its authoritative sample time.
world.projs.set(20, {id:20, x0:118, y0:200, vx:600, vy:0, t0:10, tEnd:20, authoritative:false});
world.stepProjectiles(9.95);
assert.equal(world.projs.get(20).x, 118, 'No negative projectile extrapolation');
world.stepProjectiles(10.05);
assert(Math.abs(world.projs.get(20).x - 148) < 1e-6);
world.projs.get(20).tEnd = 10.1;
world.stepProjectiles(10.1);
assert(!world.projs.has(20), 'Despawn at authoritative time');
world.clear();
assert.equal(world.pool.length, 0);
assert.equal(world.pred.inputs.length, 0);
console.log('Projectile and reset regressions passed');
