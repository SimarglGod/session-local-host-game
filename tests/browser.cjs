/* Play the local game against its Python server and save reviewable WebGL frames. */
'use strict';

const assert = require('node:assert/strict');
const { spawn, execFileSync } = require('node:child_process');
const fs = require('node:fs/promises');
const path = require('node:path');
const { chromium } = require(process.env.SESSION_PLAYWRIGHT || 'playwright');

const root = path.resolve(__dirname, '..');
const output = path.resolve(process.env.SESSION_QA_OUTPUT || path.join(__dirname, '_browser'));
const python = process.env.PYTHON || 'python';
const switches = new Set(process.argv.slice(2));
const report = { seed: 211, attacks: [], controls: [], mechanics: [], errors: [] };

async function server(map) {
  const child = spawn(python, ['-X', 'utf8', '-u', 'server.py', '0', '--bind', '127.0.0.1',
    '--mode', 'sandbox', '--map', map, '--seed', String(report.seed)],
  { cwd: root, env: { ...process.env, PYTHONDONTWRITEBYTECODE: '1' } });
  let log = '';
  try {
    const url = await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('Server did not start: ' + log)), 15000);
      child.once('error', error => { clearTimeout(timer); reject(error); });
      child.once('exit', () => { clearTimeout(timer); reject(new Error('Server exited: ' + log)); });
      child.stdout.on('data', data => {
        log += data;
        const status = log.match(/http:\/\/localhost:(\d+)\/status/);
        if (status) { clearTimeout(timer); resolve('http://127.0.0.1:' + status[1]); }
      });
      child.stderr.on('data', data => { log += data; });
    });
    return { url, close: () => child.kill(), log: () => log };
  } catch (error) {
    child.kill();
    throw error;
  }
}

async function game(browser, id, map, cls, test) {
  const fixture = await server(map);
  let context;
  try {
    context = await browser.newContext({ viewport: { width: 1280, height: 720 },
      recordVideo: switches.has('--video') ? { dir: output, size: { width: 960, height: 540 } } : undefined });
    const page = await context.newPage();
    page.on('pageerror', error => {
      if (!report.errors.some(e => e.scene === id && e.error === error.message)) {
        report.errors.push({ scene: id, error: error.message, stack: error.stack });
      }
    });
    page.on('response', response => {
      if (response.status() >= 400 && new URL(response.url()).pathname !== '/favicon.ico') {
        report.errors.push({ scene: id, url: new URL(response.url()).pathname, status: response.status() });
      }
    });
    await page.goto(fixture.url);
    await page.locator('#name').fill('QA');
    await page.locator(`#cls [data-c="${cls}"]`).click();
    await page.locator('#joinbtn').click();
    await page.locator('#startbtn').click();
    await page.waitForFunction(() => G.world.phase === 2 && G.render.calls > 0, null,
      { polling: 100, timeout: 60000 });
    assert.equal(await page.evaluate(() => G.render.mode), 'webgl2');
    report.protocol = await page.evaluate(() => G.ui.defs.ver);
    await test(page);
    const video = page.video();
    if (video) {
      await context.close();
      await fs.rename(await video.path(), path.join(output, id + '.webm'));
    }
  } catch (error) {
    throw new Error(id + ' failed\n' + fixture.log(), { cause: error });
  } finally {
    await context?.close();
    fixture.close();
  }
}

const send = (page, message) => page.evaluate(m => G.net.send({ t: 'sbx', ...m }), message);

async function waitTicks(page, n) {
  const until = await page.evaluate(n => G.world.tick + n, n);
  await page.waitForFunction(t => G.world.tick >= t, until);
}

async function give(page, id, n = 1) {
  await send(page, { cmd: 'give', id, n });
  await page.waitForFunction(id => G.ui.you?.ups.some(upgrade => upgrade[0] === id), id);
}

function attackPlan() {
  const code = 'import json;from sgame.bosses import BOSSES;print(json.dumps([[b.stage+1, name, data[1]] for b in BOSSES for name,data in b.attacks.items()]))';
  return JSON.parse(execFileSync(python, ['-X', 'utf8', '-c', code], { cwd: root, encoding: 'utf8',
    env: { ...process.env, PYTHONDONTWRITEBYTECODE: '1' } }));
}

async function observeAttack(page, stage, name, duration, scene) {
  await send(page, { cmd: 'clear' });
  await waitTicks(page, 5);
  await page.evaluate(() => {
    const w = G.world;
    const peaks = {};
    window.attackCheck = { peaks, start: w.time, called: false };
    const original = w.onSnapshot;
    window.stopAttackCheck = () => { w.onSnapshot = original; };
    w.onSnapshot = function (...args) {
      original.apply(w, args);
      const check = window.attackCheck;
      const { x, y, vw, vh } = G.cam;
      const visible = (px, py, radius = 0) => px + radius >= x && px - radius <= x + vw &&
        py + radius >= y && py - radius <= y + vh;
      const count = (key, value) => { peaks[key] = Math.max(peaks[key] || 0, value); };
      const localZones = w.zones.filter(z => z.team === 1 && visible(z.x, z.y, Math.max(z.r, z.w, z.h)));
      count('warning', localZones.filter(z => z.state === 0).length);
      count('impact', localZones.filter(z => z.state === 1).length);
      count('area', w.areas.filter(a => a.team === 1 && visible(a.x, a.y, a.r)).length);
      count('projectile', [...w.projs.values()].filter(p => p.team === 1 && !p.dead && visible(p.x, p.y, 12)).length);
      count('front', w.fronts.filter(f => f.team === 1 && visible(f.x, f.y, f.dist + f.width)).length);
      count('beam', w.beams.filter(b => b.team === 1 && visible((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2,
        Math.hypot(b.x1 - b.x0, b.y1 - b.y0) / 2)).length);
      count('summon', [...w.enemies.values()].filter(e => !(e.fl & 2) && visible(e.x, e.y, e.r)).length);
      if (w.ev.some(event => event.k === 18)) {
        check.called = true;
        if (!check.name) check.name = w.ev.find(event => event.k === 18).s;
      }
    };
  });
  const start = await page.evaluate(() => G.world.time);
  await send(page, { cmd: 'boss', stage, attack: name });
  try {
    await page.waitForFunction(() => window.attackCheck.called, null, { timeout: 5000 });
  } catch (error) {
    const state = await page.evaluate(() => ({ mode: G.ui.cfg.mode, connected: G.net.connected,
      time: G.world.time, enemies: G.world.enemies.size, check: window.attackCheck }));
    throw new Error('No attack announcement: ' + JSON.stringify(state), { cause: error });
  }
  const delay = Math.min(duration * 0.4, 1.5);
  await page.waitForFunction(t => G.world.time >= t, start + delay);
  const frame = scene + '.png';
  await page.screenshot({ path: path.join(output, frame) });
  await page.waitForFunction(t => G.world.time >= t, start + duration);
  const { peaks, name: announced } = await page.evaluate(() => {
    window.stopAttackCheck();
    return window.attackCheck;
  });
  assert.equal(announced, name);
  return { stage, attack: name, duration, frame, peaks, videoSeconds: start,
    status: Object.values(peaks).some(Boolean) ? 'ON_SCREEN' : 'REVIEW_FRAME' };
}

async function bosses(browser) {
  const plan = attackPlan();
  const stage = [...switches].find(value => value.startsWith('--stage='));
  const groups = stage ? [Number(stage.split('=')[1])] : [...new Set(plan.map(row => row[0]))];
  const jobs = Number(process.env.SESSION_QA_WORKERS || 1);
  async function worker() {
    while (groups.length) {
      const stage = groups.shift();
      const full = switches.has('--all-attacks');
      const attacks = plan.filter(row => row[0] === stage);
      await game(browser, `boss-${stage}`, 'complex', 'spammer', async page => {
        await send(page, { cmd: 'stat', k: 'hp', v: 50 });
        await send(page, { cmd: 'god' });
        for (const [index, [, name, duration]] of attacks.entries()) {
          if (!full && index !== 0 && name !== 'quiz') continue;
          const row = await observeAttack(page, stage, name, duration, `boss-${stage}-${index + 1}`);
          report.attacks.push(row);
          console.log(`BOS ${stage}.${index + 1} ${name}: ${row.status}`);
        }
      });
    }
  }
  const results = await Promise.allSettled(Array.from({ length: Math.min(jobs, groups.length) }, worker));
  const errors = results.filter(result => result.status === 'rejected');
  if (errors.length) throw new AggregateError(errors.map(result => result.reason), 'Boss browser checks failed');
}

async function textbook(browser) {
  await game(browser, 'enemy-textbook', 'complex', 'spammer', async page => {
    const type = await page.evaluate(() => G.ui.defs.et.find(e => e[1] === 'textbook')[0]);
    await send(page, { cmd: 'enemy', type, near: true, n: 1 });
    await page.waitForFunction(() => [...G.world.enemies.values()].some(e => e.fl & 64));
    assert.equal(await page.evaluate(() => [...G.world.projs.values()].filter(p => p.team === 1).length), 0);
    await shot(page, 'textbook-01-windup');
    await page.waitForFunction(() => [...G.world.projs.values()].some(p =>
      G.ui.defs.pk[p.kind]?.[0].startsWith('eletter_')));
    await shot(page, 'textbook-02-letters');
    await page.waitForFunction(() => [...G.world.projs.values()].some(p =>
      G.ui.defs.pk[p.kind]?.[0].startsWith('esym_')));
    await shot(page, 'textbook-03-symbol');
    report.mechanics.push({ scene: 'textbook', warnsBeforeFiring: true, volleyAndSymbol: true });
  });
}

async function targetAt(page, selector) {
  return page.evaluate(kind => {
    const { cam, world, net } = G;
    const player = world.players.get(net.me);
    const target = kind === 'structure' ? [...world.structs.values()].find(s => s.owner === player.id) :
      kind === 'enemy' ? world.enemies.values().next().value :
        [...world.agents.values()].find(a => a.owner === player.id);
    return [(target.x - cam.x) / cam.vw * innerWidth, (target.y - cam.y) / cam.vh * innerHeight];
  }, selector);
}

async function buildPoint(page) {
  return page.evaluate(() => {
    const { cam, world, net } = G;
    const p = world.players.get(net.me);
    for (const [dx, dy] of [[155, 0], [-155, 0], [0, -155], [130, -120], [-130, -120]]) {
      if (world.freeCircle(p.x + dx, p.y + dy, 66)) {
        return [(p.x + dx - cam.x) / cam.vw * innerWidth, (p.y + dy - cam.y) / cam.vh * innerHeight];
      }
    }
    throw new Error('No placement point in the test room');
  });
}

async function deployer(browser) {
  for (const map of ['campus', 'twin', 'complex']) {
    await game(browser, 'deployer-' + map, map, 'deployer', async page => {
      const point = await buildPoint(page);
      await page.keyboard.press('q');
      await waitTicks(page, 3);
      assert.equal(await page.evaluate(() => G.world.players.get(G.net.me).mode), 0);
      for (const id of ['arty', 'laser', 'service', 'shield', 'intercept', 'node', 'wall']) {
        await give(page, 'dp_u_' + id);
      }
      await give(page, 'dp_up_charge_cd', 15);
      for (let kind = 0; kind < 8; kind++) {
        if (kind) {
          await page.keyboard.down('q');
          await page.keyboard.down('q');  // repeat while kept down
          await waitTicks(page, 3);
          await page.keyboard.up('q');
        }
        await page.waitForFunction(k => G.world.players.get(G.net.me).mode === k, kind);
        await page.mouse.click(...point);
        await page.waitForFunction(k => [...G.world.structs.values()].some(s => s.kind === k), kind);
        if (map === 'complex' || kind === 0) {
          await page.screenshot({ path: path.join(output, `deployer-${map}-${kind}.png`) });
        }
        await page.mouse.move(...await targetAt(page, 'structure'));
        await page.keyboard.press('x');
        await page.waitForFunction(() => G.world.structs.size === 0);
        await waitTicks(page, 24);
      }
      const oldId = await page.evaluate(() => G.net.me);
      await page.reload();
      await page.locator('#joinbtn').click();
      await page.waitForFunction(() => G.net.me && G.world.phase === 2);
      assert.equal(await page.evaluate(() => G.net.me), oldId);
      assert.equal(await page.evaluate(() => G.world.players.get(G.net.me).mode), 7);
      for (const width of [600, 1920]) {
        await page.setViewportSize({ width, height: width === 600 ? 720 : 1080 });
        const overlaps = await page.locator('#abil .ab').evaluateAll(buttons => buttons.some(button => {
          const key = button.querySelector('kbd').getBoundingClientRect();
          const label = button.querySelector('span').getBoundingClientRect();
          return key.bottom > label.top + 0.5 || label.bottom > button.getBoundingClientRect().bottom;
        }));
        assert(!overlaps, `HUD ability labels overlap at ${width}px`);
        if (map === 'complex') await page.screenshot({ path: path.join(output, `hud-${width}.png`) });
      }
      await page.keyboard.press('Enter');
      await page.keyboard.type('qx');
      await page.keyboard.press('Escape');
      await waitTicks(page, 3);
      assert.equal(await page.evaluate(() => G.world.players.get(G.net.me).mode), 7);
      report.controls.push({ scene: 'deployer-' + map, schemes: 8, reconnect: true, repeat: true, chat: true });
    });
  }
}

async function orchestrator(browser) {
  await game(browser, 'orchestrator', 'complex', 'orchestrator', async page => {
    const point = await buildPoint(page);
    for (const spec of ['as', 'hv', 'sn', 'md', 'gd', 'bf', 'sb', 'bb']) await give(page, 'or_up_spec_' + spec);
    await give(page, 'or_up_max', 8);
    await give(page, 'or_up_charge_cd', 14);
    await page.mouse.click(...point);
    await page.waitForFunction(() => G.world.agents.size === 1);
    const old = await page.evaluate(() => [...G.world.agents.values()][0].kind);
    await page.keyboard.down('q');
    await page.keyboard.down('q');
    await waitTicks(page, 4);
    await page.keyboard.up('q');
    assert.equal(await page.evaluate(() => [...G.world.agents.values()][0].kind), old);
    for (let n = 2; n <= 5; n++) {
      await waitTicks(page, 22);
      await page.mouse.click(...point);
      await page.waitForFunction(n => G.world.agents.size === n, n);
    }
    const kinds = await page.evaluate(() => [...G.world.agents.values()].map(agent => agent.kind));
    for (const flag of [4, 8, 16, 32, 64, 128, 256, 512]) assert(kinds.some(kind => kind & flag), `Missing module ${flag}`);
    await page.screenshot({ path: path.join(output, 'orchestrator-modules.png') });
    await page.mouse.move(...await targetAt(page, 'agent'));
    await page.keyboard.press('x');
    await page.waitForFunction(() => G.world.agents.size === 4);
    report.controls.push({ scene: 'orchestrator', kinds, qKeepsExistingOrder: true });
  });
}

const shot = (page, name) => page.screenshot({ path: path.join(output, name + '.png') });

async function mark(page, name) {
  const found = await page.waitForFunction(name => G.world.marks.find(m =>
    m.owner === G.net.me && G.ui.ak[m.kind] === name), name);
  return found.jsonValue();
}

async function watchEvents(page) {
  await page.evaluate(() => {
    window.observedEvents = [];
    const renderEvents = G.onEvents;
    G.onEvents = events => {
      window.observedEvents.push(...events);
      renderEvents(events);
    };
  });
}

async function eventOf(page, kind) {
  const found = await page.waitForFunction(kind => window.observedEvents.find(e => e.k === kind), kind);
  return found.jsonValue();
}

async function resetArena(page) {
  await send(page, { cmd: 'reset' });
  await page.waitForFunction(() => G.world.phase === 1);
  await page.waitForFunction(() => G.world.phase === 2);
}

async function visualizeSpammer(page) {
  await watchEvents(page);
  await page.mouse.click(840, 360);
  await page.waitForFunction(() => [...G.world.projs.values()].some(p => p.team === 0));
  await shot(page, 'spammer-01-projectile');
  await page.mouse.click(840, 360, { button: 'right' });
  const base = await eventOf(page, 11);
  await shot(page, 'spammer-02-antispam');
  await resetArena(page);
  await page.evaluate(() => { window.observedEvents.length = 0; });
  await give(page, 'sp_as_arc');
  await page.mouse.click(840, 360, { button: 'right' });
  const wide = await eventOf(page, 11);
  assert(wide.r > base.r && wide.arc > base.arc);
  await shot(page, 'spammer-03-wide-antispam');
  await give(page, 'sp_dash_dmg');
  await page.keyboard.press('Shift');
  await page.waitForFunction(() => G.world.projs.size >= 6);
  await shot(page, 'spammer-04-dash-shards');
  report.mechanics.push({ scene: 'spammer', arc: [base.arc, wide.arc], radius: [base.r, wide.r], dashShards: true });
}

async function visualizeAutocomplete(page) {
  await watchEvents(page);
  const type = await page.evaluate(() => G.ui.defs.et.find(e => e[1] === 'reptiloid')[0]);
  await send(page, { cmd: 'enemy', type, near: true, n: 1 });
  await page.waitForFunction(() => G.world.enemies.size === 1);
  await page.mouse.click(...await targetAt(page, 'enemy'));
  await page.waitForFunction(() => [...G.world.projs.values()].some(p => G.ui.defs.pk[p.kind]?.[0] === 'acmissile'));
  await shot(page, 'autocomplete-01-homing');
  await send(page, { cmd: 'clear' });
  await page.waitForFunction(() => G.world.enemies.size === 0);
  const bulk = () => [...G.world.projs.values()].filter(p => G.ui.defs.pk[p.kind]?.[0] === 'acburst').length;
  const salvo = async () => {
    await page.mouse.click(840, 360, { button: 'right' });
    await page.waitForFunction(() => [...G.world.projs.values()].some(p => G.ui.defs.pk[p.kind]?.[0] === 'acburst'));
    return page.evaluate(bulk);
  };
  const base = await salvo();
  await shot(page, 'autocomplete-02-bulk');
  await resetArena(page);
  await give(page, 'ac_all_extra');
  const boosted = await salvo();
  assert.equal(boosted, base + 2);
  await shot(page, 'autocomplete-03-bulk-upgrade');
  await page.keyboard.press('Shift');
  const skip = await eventOf(page, 29);
  assert(Math.hypot(skip.x1 - skip.x0, skip.y1 - skip.y0) > 40);
  await shot(page, 'autocomplete-04-skip');
  report.mechanics.push({ scene: 'autocomplete', bulkMissiles: [base, boosted], skip: true });
}

async function visualizeOrchestrator(page) {
  await watchEvents(page);
  await page.mouse.click(...await buildPoint(page));
  await page.waitForFunction(() => G.world.agents.size === 1);
  await shot(page, 'orchestrator-01-agent');
  await give(page, 'or_up_spec_md');
  await give(page, 'or_up_spec_hv');
  await page.mouse.click(840, 360, { button: 'right' });
  await page.waitForFunction(() => [...G.world.agents.values()].some(a => (a.fl & 1) && (a.kind & 8) && (a.kind & 32)));
  await shot(page, 'orchestrator-02-specialized-super-agent');
  await page.mouse.move(...await targetAt(page, 'agent'));
  await page.keyboard.press('Shift');
  const swap = await eventOf(page, 29);
  assert(Math.hypot(swap.x1 - swap.x0, swap.y1 - swap.y0) > 20);
  await shot(page, 'orchestrator-03-swap');
  report.mechanics.push({ scene: 'orchestrator', superAgent: true, medical: true, heavy: true, swap: true });
}

async function visualizeContext(page) {
  await mark(page, 'aura');
  await shot(page, 'context-01-base');
  await page.mouse.click(840, 360, { button: 'right' });
  const basic = await mark(page, 'aura_overflow');
  await shot(page, 'context-02-overflow');
  await resetArena(page);
  await give(page, 'ctx_center', 3);
  await give(page, 'ctx_t_ovf');
  await page.mouse.click(840, 360, { button: 'right' });
  await page.waitForFunction(radius => G.world.marks.some(m => G.ui.ak[m.kind] === 'aura_overflow' && m.r > radius), basic.r);
  const powered = await mark(page, 'aura_overflow');
  const core = await mark(page, 'aura_core');
  assert(Math.abs(core.r / powered.r - 0.35) < 0.012, 'Core has to track the gameplay radius');
  await shot(page, 'context-03-core-and-overflow');
  await page.keyboard.press('Shift');
  await mark(page, 'aura_cleanse');
  await shot(page, 'context-04-cleanse');
  report.mechanics.push({ scene: 'context', overflowRadius: [basic.r, powered.r], coreRadius: core.r });
}

async function visualizeDeployer(page) {
  await page.mouse.click(...await buildPoint(page));
  await page.waitForFunction(() => G.world.structs.size > 0);
  const intensity = () => page.evaluate(() => [...G.world.structs.values()][0].boost);
  assert.equal(await intensity(), 0);
  await shot(page, 'deployer-01-idle');
  await page.mouse.click(820, 320, { button: 'right' });
  await page.waitForFunction(() => [...G.world.structs.values()][0].boost > 0);
  const normal = await intensity();
  await shot(page, 'deployer-02-overclock');
  await give(page, 'dp_t_overclock');
  await page.waitForFunction(normal => [...G.world.structs.values()][0].boost > normal, normal);
  await shot(page, 'deployer-03-upgraded-overclock');
  const upgraded = await intensity();
  await page.keyboard.press('Shift');
  const reserve = await mark(page, 'deployer_reserve');
  assert(await page.evaluate(() => G.world.players.get(G.net.me).bar > 0));
  await shot(page, 'deployer-04-reserve');
  report.mechanics.push({ scene: 'deployer', boostIntensity: [0, normal, upgraded], reserveRadius: reserve.r });
}

async function visualizePusher(page) {
  const enemyType = await page.evaluate(() => G.ui.defs.et.find(e => e[1] === 'reptiloid')[0]);
  async function freshTarget() {
    await send(page, { cmd: 'clear' });
    await page.waitForFunction(() => G.world.enemies.size === 0);
    await send(page, { cmd: 'enemy', type: enemyType, near: true, n: 1 });
    await page.waitForFunction(() => G.world.enemies.size === 1);
    await page.mouse.click(...await targetAt(page, 'enemy'));
  }
  await page.evaluate(() => {
    window.resonanceDetonations = 0;
    const renderEvents = G.onEvents;
    G.onEvents = events => {
      resonanceDetonations += events.filter(e => e.k === 3 && e.kind === 6).length;
      renderEvents(events);
    };
  });
  await freshTarget();
  await page.waitForFunction(() => [...G.world.enemies.values()].some(e => e.resonance === 1));
  assert.equal(await page.evaluate(() => resonanceDetonations), 0);
  await shot(page, 'pusher-01-resonance');
  await give(page, 'pu_res_gain');
  await waitTicks(page, 35);
  await freshTarget();
  await page.waitForFunction(() => resonanceDetonations === 1);
  await shot(page, 'pusher-02-detonates-on-first-hit');
  await page.mouse.click(840, 350, { button: 'right' });
  await page.waitForFunction(() => G.world.areas.some(m => G.ui.ak[m.kind] === 'singularity'));
  await shot(page, 'pusher-03-singularity');
  await page.keyboard.press('Shift');
  await mark(page, 'pusher_reverse');
  await shot(page, 'pusher-04-reverse');
  report.mechanics.push({ scene: 'pusher', firstHit: ['one stack', 'detonation'] });
}

async function visualizeCompiler(page) {
  await page.mouse.move(840, 360);
  await page.mouse.down();
  await page.waitForFunction(() => G.world.beams.some(beam => beam.muzzle?.owner === G.net.me));
  await shot(page, 'compiler-01-channel');
  await page.keyboard.press('Shift');
  await mark(page, 'compiler_unbound');
  await page.keyboard.down('d');
  await waitTicks(page, 8);
  await shot(page, 'compiler-02-unbound');
  await page.keyboard.up('d');
  await page.mouse.up();
  await page.mouse.click(840, 360, { button: 'right' });
  await page.waitForFunction(() => G.world.beams.some(b => G.ui.defs.pk[b.kind]?.[0] === 'cpbigbeam'));
  await shot(page, 'compiler-03-full');
  report.mechanics.push({ scene: 'compiler', unbound: true, full: true });
}

async function visualizePatcher(page) {
  await watchEvents(page);
  const hasShot = (page, name) => page.waitForFunction(name => [...G.world.projs.values()].some(p =>
    G.ui.defs.pk[p.kind]?.[0] === name), name);
  await page.mouse.click(840, 360);
  await hasShot(page, 'syringe');
  await shot(page, 'patcher-01-syringe');
  await page.mouse.click(840, 360, { button: 'right' });
  await mark(page, 'patcher_experiment');
  await page.mouse.down();
  await hasShot(page, 'pt_experiment');
  await shot(page, 'patcher-02-experiment');
  await page.mouse.up();
  await page.keyboard.down('d');
  await waitTicks(page, 18);
  await page.keyboard.up('d');
  await page.keyboard.press('Shift');
  const rollback = await eventOf(page, 29);
  assert(rollback.x0 - rollback.x1 > 40);
  await shot(page, 'patcher-03-rollback');
  report.mechanics.push({ scene: 'patcher', experimentProjectile: true, rollbackDistance: rollback.x0 - rollback.x1 });
}

async function visuals(browser) {
  const failures = [];
  const limit = [...switches].find(value => value.startsWith('--class='))?.split('=')[1];
  for (const [cls, check] of [['context', visualizeContext], ['deployer', visualizeDeployer],
    ['pusher', visualizePusher], ['compiler', visualizeCompiler], ['patcher', visualizePatcher],
    ['spammer', visualizeSpammer], ['autocomplete', visualizeAutocomplete], ['orchestrator', visualizeOrchestrator]]) {
    if (limit && limit !== cls) continue;
    try {
      await game(browser, 'effects-' + cls, 'complex', cls, check);
      console.log('VIS ' + cls);
    } catch (error) {
      failures.push(error);
    }
  }
  if (failures.length) throw new AggregateError(failures, 'Browser effect comparisons failed');
}

async function main() {
  await fs.mkdir(output, { recursive: true });
  const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  report.browser = browser.version();
  try {
    if (switches.has('--visuals')) await visuals(browser);
    if (switches.has('--enemies')) await textbook(browser);
    if (!switches.has('--controls') && !switches.has('--visuals') && !switches.has('--enemies')) await bosses(browser);
    if (!switches.has('--bosses') && !switches.has('--visuals') && !switches.has('--enemies')) {
      await deployer(browser);
      await orchestrator(browser);
    }
    assert.deepEqual(report.errors, []);
  } finally {
    await browser.close();
    report.attacks.sort((a, b) => a.stage - b.stage || a.videoSeconds - b.videoSeconds);
    await fs.writeFile(path.join(output, 'report.json'), JSON.stringify(report, null, 2) + '\n');
  }
}

main().catch(error => { console.dir(error, { depth: 8 }); process.exitCode = 1; });
