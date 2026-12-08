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
  const until = await page.evaluate(n => G.world.time + n / 30, n);
  await page.waitForFunction(t => G.world.time >= t, until);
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

async function bossPhases(browser) {
  for (const outcome of ['hit', 'dodge', 'death']) {
    await game(browser, `fall-${outcome}`, 'complex', 'spammer', async page => {
      if (outcome === 'dodge') await page.setViewportSize({ width: 600, height: 720 });
      const currentHp = () => page.evaluate(() => G.world.players.get(G.net.me).hp);
      const hp = await currentHp();
      await page.evaluate(() => {
        window.fallPhases = new Map();
        const w = G.world, decode = w.onSnapshot;
        w.onSnapshot = function (...args) {
          decode.apply(w, args);
          const player = w.players.get(G.net.me);
          if (!player) return;
          for (const z of w.zones) {
            if (z.team !== 1 || z.state === 0) continue;
            const key = `${z.id}:${z.state}`;
            if (!fallPhases.has(key)) fallPhases.set(key, { hp: player.hp });
          }
        };
      });
      await send(page, { cmd: 'boss', stage: 1, attack: 'fall' });
      const telegraph = await page.waitForFunction(() => {
        const p = G.world.players.get(G.net.me);
        return G.world.zones.find(z => z.team === 1 && z.state === 0 && Math.hypot(z.x - p.x, z.y - p.y) <= 3);
      });
      const {id} = await telegraph.jsonValue();
      const clearCenter = await page.evaluate(() => {
        const banner = document.querySelector('#announce.combat');
        const p = G.world.players.get(G.net.me);
        const y = (p.y - G.cam.y) * innerHeight / G.cam.vh;
        return banner && banner.getBoundingClientRect().bottom < y - 70;
      });
      assert(clearCenter, 'Combat announcements must leave room for the threat around the player');
      assert.equal(await currentHp(), hp);
      if (outcome === 'dodge') {
        await page.keyboard.down('d');
        await page.waitForFunction(id => {
          const p = G.world.players.get(G.net.me), z = G.world.zones.find(z => z.id === id);
          return z && Math.hypot(z.x - p.x, z.y - p.y) > z.r + 18;
        }, id, { timeout: 2400 });
        await page.keyboard.up('d');
      } else if (outcome === 'death') {
        const boss = await page.evaluate(() => [...G.world.enemies.values()].find(e => e.fl & 2).id);
        await send(page, { cmd: 'defeat_enemy', id: boss });
      } else {
        await shot(page, 'fall-01-warning');
      }
      const state = outcome === 'death' ? 2 : 1;
      const observed = await page.waitForFunction(key => fallPhases.get(key), `${id}:${state}`);
      const { hp: after } = await observed.jsonValue();
      assert.equal(after < hp, outcome === 'hit');
      await shot(page, 'fall-02-' + outcome);
      await page.waitForFunction(id => !G.world.zones.some(z => z.id === id), id);
      if (outcome === 'death') assert.equal(await currentHp(), hp);
      report.attacks.push({ stage: 1, attack: 'fall', outcome, hp, after, state });
    });
  }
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

async function buildPoint(page, scale = 1) {
  return page.evaluate(scale => {
    const { cam, world, net } = G;
    const p = world.players.get(net.me);
    for (const [dx, dy] of [[155, 0], [-155, 0], [0, -155], [130, -120], [-130, -120]]) {
      if (world.freeCircle(p.x + dx * scale, p.y + dy * scale, 66)) {
        return [(p.x + dx * scale - cam.x) / cam.vw * innerWidth, (p.y + dy * scale - cam.y) / cam.vh * innerHeight];
      }
    }
    throw new Error('No placement point in the test room');
  }, scale);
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

const pulseCount = (page, effect) => page.evaluate(effect =>
  observedEvents.filter(e => e.k === 12 && e.kind === effect).length, effect);

async function markedPulse(page, effect, previous = 0) {
  await page.waitForFunction(([effect, previous]) =>
    observedEvents.filter(e => e.k === 12 && e.kind === effect).length > previous, [effect, previous]);
}

async function placeEnemy(page, offset, health = 50, holdPosition = false) {
  const previous = await page.evaluate(() => [...G.world.enemies.keys()]);
  const type = await page.evaluate(() => G.ui.defs.et.find(e => e[1] === 'reptiloid')[0]);
  await send(page, { cmd: 'enemy', type, n: 1, offset, hp_scale: health, hold_position: holdPosition });
  const id = await page.waitForFunction(previous => [...G.world.enemies.keys()].find(id => !previous.includes(id)), previous);
  return id.jsonValue();
}

async function aimAt(page, unit, player = false) {
  return page.evaluate(([id, player]) => {
    const { cam, world } = G;
    const {x, y} = (player ? world.players : world.enemies).get(id);
    return [(x - cam.x) / cam.vw * innerWidth, (y - cam.y) / cam.vh * innerHeight];
  }, [unit, player]);
}

async function patcherPoison(page) {
  await watchEvents(page);
  const base = ['pt_weak', 'pt_poison', 'pt_spread'];
  for (const id of base) await give(page, id);
  const target = await placeEnemy(page, [154, 0]);
  await placeEnemy(page, [170, 72]);
  await page.mouse.move(...await aimAt(page, target));
  await page.mouse.down();
  try {
    await page.waitForFunction(id => G.world.enemies.get(id)?.sb & 2, target);
  } finally {
    await page.mouse.up();
  }
  assert.equal(await page.evaluate(() => observedEvents.filter(e => e.k === 3 && e.kind === 7).length), 0);
  await shot(page, 'patcher-poison-01-normal');
  await resetArena(page);
  for (const id of [...base, 'patcher_l_toxic', 'patcher_l_reaction', 'patcher_l_rot']) await give(page, id);
  const upgraded = await placeEnemy(page, [154, 0]);
  await placeEnemy(page, [170, 72]);
  await page.mouse.move(...await aimAt(page, upgraded));
  await page.mouse.down();
  try {
    await page.waitForFunction(() => observedEvents.some(e => e.k === 3 && e.kind === 7));
    await markedPulse(page, 9);
    await shot(page, 'patcher-poison-02-reaction-and-stacks');
    await markedPulse(page, 6);
    await shot(page, 'patcher-poison-03-organ-decay');
  } finally {
    await page.mouse.up();
  }
  report.mechanics.push({ scene: 'patcher-poison', compounds: ['pt_spread', 'patcher_l_toxic', 'patcher_l_reaction', 'patcher_l_rot'] });
}

async function patcherRestoration(page) {
  await watchEvents(page);
  for (const id of ['pt_self', 'pt_speed', 'pt_regen', 'patcher_l_abs', 'patcher_l_roll', 'patcher_l_evo', 'patcher_l_expkill']) {
    await give(page, id);
  }
  const target = await placeEnemy(page, [155, -35], 0.25);
  await page.mouse.move(...await aimAt(page, target));
  await page.mouse.click(830, 360, { button: 'right' });
  await mark(page, 'patcher_compatibility');
  await shot(page, 'patcher-restoration-01-learned-preparations');
  await page.mouse.click(...await aimAt(page, target));
  await mark(page, 'patcher_evolution');
  await shot(page, 'patcher-restoration-02-evolution-with-experiment');
  await page.keyboard.down('d');
  await waitTicks(page, 18);
  await page.keyboard.up('d');
  await page.waitForFunction(() => !G.world.marks.some(m => G.ui.ak[m.kind] === 'patcher_compatibility'));
  await page.keyboard.press('Shift');
  await markedPulse(page, 5);
  await mark(page, 'patcher_compatibility');
  await shot(page, 'patcher-restoration-03-rewind-restores-preparations');
  report.mechanics.push({ scene: 'patcher-restoration', restoresExpiredBuff: true, combinesSelfBuffs: true });
}

async function patcherTransfusion(page) {
  await watchEvents(page);
  const second = await page.context().browser().newContext({ viewport: { width: 900, height: 640 } });
  try {
    const ally = await second.newPage();
    await ally.goto(page.url());
    await ally.locator('#name').fill('Ally');
    await ally.locator('#cls [data-c="context"]').click();
    await ally.locator('#joinbtn').click();
    await ally.waitForFunction(() => G.world.phase === 2 && G.net.me > 0);
    const id = await ally.evaluate(() => G.net.me);
    await ally.keyboard.down('d');
    await waitTicks(ally, 18);
    await ally.keyboard.up('d');
    const barrier = () => page.evaluate(id => G.world.players.get(id).bar, id);
    await page.mouse.click(...await aimAt(page, id, true));
    await waitTicks(page, 12);
    assert.equal(await barrier(), 0);
    await shot(page, 'patcher-transfusion-01-base');
    await give(page, 'patcher_l_overheal');
    await give(page, 'patcher_l_synergy');
    await page.mouse.click(...await aimAt(page, id, true));
    await markedPulse(page, 2);
    await markedPulse(page, 7);
    assert(await barrier() > 7);
    await shot(page, 'patcher-transfusion-02-overheal-with-synergy');
    assert.equal(await pulseCount(page, 2), 1);
    report.mechanics.push({ scene: 'patcher-transfusion', shield: await barrier(), repeatedDoseSynergy: true });
  } finally {
    await second.close();
  }
}

async function deployerRebuild(page) {
  await watchEvents(page);
  const place = await buildPoint(page, 0.68);
  await page.mouse.click(...place);
  await page.waitForFunction(() => G.world.structs.size === 1);
  const original = await page.evaluate(() => [...G.world.structs.keys()][0]);
  await send(page, { cmd: 'destroy_structure', id: original });
  await page.waitForFunction(() => G.world.structs.size === 0);
  assert(!(await page.evaluate(() => G.world.marks.some(m => G.ui.ak[m.kind] === 'deployer_rebuild'))));
  await shot(page, 'deployer-rebuild-01-empty');
  await give(page, 'deployer_l_hot');
  await waitTicks(page, 25);
  await page.mouse.click(...place);
  await page.waitForFunction(() => G.world.structs.size === 1);
  await page.keyboard.down('e');
  await page.waitForFunction(() => [...G.world.structs.values()][0].lvl >= 1);
  await page.keyboard.up('e');
  const before = await page.evaluate(() => [...G.world.structs.values()].map(({id, x, y, lvl}) => ({id, x, y, lvl}))[0]);
  await send(page, { cmd: 'destroy_structure', id: before.id });
  const blueprint = await mark(page, 'deployer_rebuild');
  assert(Math.hypot(before.x - blueprint.x, before.y - blueprint.y) < 3);
  await shot(page, 'deployer-rebuild-02-active-blueprint');
  await markedPulse(page, 12);
  await page.waitForFunction(() => G.world.structs.size === 1);
  const after = await page.evaluate(() => [...G.world.structs.values()].map(({id, x, y, lvl}) => ({id, x, y, lvl}))[0]);
  assert(after.id !== before.id && after.lvl === before.lvl);
  assert.equal(after.x, before.x);
  assert.equal(after.y, before.y);
  await shot(page, 'deployer-rebuild-03-restored');
  report.mechanics.push({ scene: 'deployer-rebuild', before, after });
}

async function compilerReflection(page) {
  const point = await page.evaluate(() => {
    const { cam, world, net } = G;
    const p = world.players.get(net.me);
    for (let i = 0; i < 16; i++) {
      const angle = i * Math.PI / 8;
      for (let d = 30; d <= 410; d += 10) {
        const x = p.x + Math.cos(angle) * d, y = p.y + Math.sin(angle) * d;
        if (world.freeCircle(x, y, 4)) continue;
        if (d >= 100) return [(x - cam.x) / cam.vw * innerWidth, (y - cam.y) / cam.vh * innerHeight];
        break;
      }
    }
    return null;
  });
  assert(point, 'Fit a wall inside the standard beam range');
  await page.mouse.move(...point);
  await page.mouse.down();
  await page.waitForFunction(() => G.world.beams.some(b => b.muzzle && b.glow > 0.30));
  assert.equal(await page.evaluate(() => G.world.beams.length), 1);
  await shot(page, 'compiler-talents-01-wall-base');
  await page.mouse.up();
  await give(page, 'compiler_l_mirror');
  await give(page, 'compiler_l_infinite');
  await page.mouse.down();
  await page.waitForFunction(() => G.world.beams.some(b => b.mirror));
  await page.waitForFunction(() => G.world.beams.some(b => b.muzzle && b.glow > 0.63));
  await shot(page, 'compiler-talents-02-infinite-mirror');
  const reflected = await page.evaluate(() => G.world.beams.filter(b => b.mirror).length);
  await page.mouse.up();
  await page.waitForFunction(() => !G.world.beams.length);
  report.mechanics.push({ scene: 'compiler-reflection', reflected, abilityReleaseClearsBeams: true });
}

async function pusherCritical(page) {
  await watchEvents(page);
  await give(page, 'pu_res_gain', 2);
  const before = await placeEnemy(page, [125, -15]);
  await page.mouse.click(...await aimAt(page, before));
  await page.waitForFunction(() => observedEvents.some(e => e.k === 3 && e.kind === 6));
  await shot(page, 'pusher-talents-01-ordinary-detonation');
  await send(page, { cmd: 'clear' });
  await page.waitForFunction(() => !G.world.enemies.size);
  await give(page, 'pusher_l_super');
  await give(page, 'pusher_l_gravity');
  await waitTicks(page, 28);
  const after = await placeEnemy(page, [125, -15]);
  await placeEnemy(page, [153, 66]);
  await page.mouse.click(...await aimAt(page, after));
  await page.waitForFunction(() => observedEvents.some(e => e.k === 3 && e.kind === 8));
  await markedPulse(page, 11);
  await shot(page, 'pusher-talents-02-supercritical-gravity');
  report.mechanics.push({ scene: 'pusher-critical', excessStacksAmplify: true, gravityVisible: true });
}

async function compilerOptics(page) {
  await watchEvents(page);
  const setup = async () => {
    const center = await placeEnemy(page, [170, 0], 50, true);
    await placeEnemy(page, [278, -41], 50, true);
    await placeEnemy(page, [278, 41], 50, true);
    await page.mouse.move(...await aimAt(page, center));
    return center;
  };
  const baseline = await setup();
  await page.mouse.down();
  await mark(page, 'compiler_charge');
  await page.waitForFunction(id => {
    const target = G.world.enemies.get(id), [beam] = G.world.beams;
    return G.world.beams.length === 1 && beam.muzzle && Math.hypot(beam.x1 - target.x, beam.y1 - target.y) < 19;
  }, baseline);
  await shot(page, 'compiler-optics-01-standard');
  await page.mouse.up();
  for (const id of ['cp_burn', 'cp_vuln', 'cp_shred']) await give(page, id);
  await page.mouse.down();
  await markedPulse(page, 20);
  await markedPulse(page, 21);
  await markedPulse(page, 22);
  await shot(page, 'compiler-optics-01b-armor-heat-vulnerability');
  await page.mouse.up();
  await resetArena(page);

  for (const id of ['compiler_l_optimize', 'compiler_l_recursive', 'cp_refract', 'compiler_l_thermal',
    'compiler_l_penetrate', 'compiler_l_decompose', 'compiler_l_crit_temp']) await give(page, id);
  await setup();
  await page.mouse.down();
  await mark(page, 'compiler_charge_opt');
  await page.waitForFunction(() => ['cpprism', 'cprecur'].every(kind =>
    G.world.beams.some(b => G.ui.defs.pk[b.kind]?.[0] === kind)));
  await shot(page, 'compiler-optics-02-branching');
  await markedPulse(page, 13);
  await markedPulse(page, 14);
  await page.waitForFunction(() => observedEvents.some(e => e.k === 3 && e.kind === 9));
  await shot(page, 'compiler-optics-02b-thermal');
  await page.mouse.up();
  await page.waitForFunction(() => !G.world.beams.length);

  for (const id of ['compiler_l_kinetic', 'compiler_l_nolimit', 'compiler_l_continuous']) await give(page, id);
  await page.mouse.down();
  await page.keyboard.down('s');
  try {
    await page.waitForFunction(() => G.world.beams.some(b => G.ui.defs.pk[b.kind]?.[0] === 'cpkinetic'));
    await mark(page, 'compiler_freeflow');
    await shot(page, 'compiler-optics-03-kinetic');
  } finally {
    await page.keyboard.up('s');
    await page.mouse.up();
  }
  await page.mouse.down({ button: 'right' });
  await page.mouse.up({ button: 'right' });
  await page.waitForFunction(() => G.world.beams.some(b => G.ui.defs.pk[b.kind]?.[0] === 'cpbigbeam'));
  await page.keyboard.press('Shift');
  await markedPulse(page, 16);
  await shot(page, 'compiler-optics-04-continuous');
  report.mechanics.push({ scene: 'compiler-optics', recursiveRefraction: true, thermalFocus: true, kinetic: true });
}

async function deployerOverdrive(page) {
  await page.mouse.click(...await buildPoint(page));
  await page.waitForFunction(() => G.world.structs.size === 1);
  await page.mouse.move(820, 540);
  const enemy = await placeEnemy(page, [285, 20], 50, true);
  await page.waitForFunction(() => Array.from(G.world.projs.values()).some(p => p.team === 0));
  assert.equal(await page.evaluate(() => Array.from(G.world.structs.values())[0].heat), 0);
  await shot(page, 'deployer-overdrive-01-firing');
  await give(page, 'deployer_l_overdrive');
  await page.waitForFunction(() => Array.from(G.world.structs.values())[0].heat >= 0.4);
  await shot(page, 'deployer-overdrive-02-heat');
  await send(page, { cmd: 'defeat_enemy', id: enemy });
  await page.waitForFunction(() => Array.from(G.world.structs.values())[0].heat === 0);
  await shot(page, 'deployer-overdrive-03-cooled');
  report.mechanics.push({ scene: 'deployer-overdrive', heatAfterFiring: true, heatLostWithoutTarget: true });
}

async function deployerGrid(page) {
  await watchEvents(page);
  await give(page, 'dp_up_net');
  const points = await page.evaluate(() => {
    const { cam, world, net } = G;
    const { x, y } = world.players.get(net.me);
    return [-118, 118].map(dx => [(x + dx - cam.x) / cam.vw * innerWidth, (y - cam.y) / cam.vh * innerHeight]);
  });
  await page.mouse.click(...points[0]);
  await page.waitForFunction(() => G.world.structs.size === 1);
  await waitTicks(page, 17);
  await page.mouse.click(...points[1]);
  await page.waitForFunction(() => [...G.world.structs.values()].filter(s => s.fl & 4).length === 2);
  const second = await page.context().browser().newContext();
  try {
    const ally = await second.newPage();
    await ally.goto(page.url());
    await ally.locator('#name').fill('Ally');
    await ally.locator('#cls [data-c="patcher"]').click();
    await ally.locator('#joinbtn').click();
    await ally.waitForFunction(() => G.world.phase === 2 && G.net.me > 0);
    await ally.keyboard.down('s');
    await waitTicks(ally, 13);
    await ally.keyboard.up('s');
    await shot(page, 'deployer-grid-01-infrastructure');
    await give(page, 'deployer_l_grid');
    await ally.mouse.click(640, 360, { button: 'right' });
    await page.waitForFunction(() => observedEvents.some(e => e.k === 13 && e.kind === 7));
    await shot(page, 'deployer-grid-02-shared-buff');
    report.mechanics.push({ scene: 'deployer-grid', buffTransferredFromLiveAlly: true });
  } finally {
    await second.close();
  }
}

async function pusherResonance(page) {
  await watchEvents(page);
  const setup = async () => {
    const center = await placeEnemy(page, [150, 0], 50, true);
    await placeEnemy(page, [187, 85], 50, true);
    await placeEnemy(page, [187, -85], 50, true);
    return center;
  };
  let center = await setup();
  await give(page, 'pu_res_gain');
  await page.mouse.click(...await aimAt(page, center));
  await page.waitForFunction(() => observedEvents.some(e => e.k === 3 && e.kind === 6));
  await shot(page, 'pusher-resonance-01-standard');
  await resetArena(page);

  for (const id of ['pusher_l_chain', 'pusher_l_collective', 'pusher_l_freq', 'pu_res_gain']) await give(page, id);
  center = await setup();
  await page.mouse.click(...await aimAt(page, center));
  await markedPulse(page, 18);
  await page.waitForFunction(() => observedEvents.filter(e => e.k === 13 && e.kind === 6).length >= 2);
  await waitTicks(page, 5);
  await shot(page, 'pusher-resonance-02-linked');
  await waitTicks(page, 18);
  await page.mouse.click(...await aimAt(page, center));
  await markedPulse(page, 19);
  await shot(page, 'pusher-resonance-03-amplified');
  report.mechanics.push({ scene: 'pusher-resonance', frequency: true, propagation: true, amplifiedByNeighbors: true });
}

async function talents(browser) {
  const selected = [...switches].find(value => value.startsWith('--scene='))?.split('=')[1];
  const cases = [
    ['poison', 'patcher', 'complex', patcherPoison],
    ['restoration', 'patcher', 'complex', patcherRestoration],
    ['transfusion', 'patcher', 'complex', patcherTransfusion],
    ['rebuild', 'deployer', 'complex', deployerRebuild],
    ['overdrive', 'deployer', 'complex', deployerOverdrive],
    ['grid', 'deployer', 'complex', deployerGrid],
    ['reflection', 'compiler', 'campus', compilerReflection],
    ['optics', 'compiler', 'complex', compilerOptics],
    ['critical', 'pusher', 'complex', pusherCritical],
    ['resonance', 'pusher', 'complex', pusherResonance]
  ];
  for (const [name, cls, map, run] of cases) {
    if (selected && name !== selected) continue;
    await game(browser, `${cls}-${name}`, map, cls, run);
    console.log(`TALENT ${cls} ${name}`);
  }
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

async function upgradePlaytest(browser) {
  await game(browser, 'upgrade-playtest', 'complex', 'spammer', async page => {
    const timing = await page.evaluate(() => G.ui.defs.timing);
    assert.deepEqual(timing, { simulationHz: 60, snapshotHz: 30, subticks: 2 });
    assert.equal(await page.evaluate(() => G.world.INPUT_DT), 1 / 60);
    await page.keyboard.press('c');
    await page.locator('#cards').waitFor({ state: 'visible' });
    assert.match(await page.locator('#cards').innerText(), /Пока нет наград/);
    await page.keyboard.press('c');
    await page.locator('#cards').waitFor({ state: 'hidden' });
    // Exercise the real F2 controls rather than sending grants directly.
    const hp = await page.evaluate(() => G.ui.you.stats.find(s => s[0] === 'max_hp')[1]);
    await page.keyboard.press('F2');
    await page.locator('#sbUp').fill('u_hp');
    await page.locator('#sbLevels').fill('2');
    await page.locator('#sandbox [data-cmd="give"]').click();
    await page.waitForFunction(() => G.ui.you.ups.some(u => u[0] === 'u_hp' && u[3] === 2));
    assert.equal(await page.evaluate(() => G.ui.you.stats.find(s => s[0] === 'max_hp')[1]), hp + 50);
    assert.equal(await page.locator('#sbUpCls').inputValue(), 'spammer');
    await page.locator('#sandbox [data-cmd="upall"]').click();
    await page.waitForFunction(() => G.ui.you.ups.some(u => u[0] === 'sp_l_domino'));
    await page.locator('#sandbox [data-cmd="close"]').click();

    await send(page, { cmd: 'money', n: 500 });
    await page.waitForFunction(() => G.ui.you.wallet >= 500);
    await page.locator('#shop-button').click();
    await page.locator('#break [data-act="buy"][data-p="0"]').click();
    await page.waitForFunction(() => G.ui.reward?.src === 'shop0' && G.ui.you.wallet === 400);
    await page.locator('#break [data-act="close-shop"]').click();
    await page.keyboard.press('c');
    await page.locator('#cards .card').first().waitFor({ state: 'visible' });
    await page.keyboard.press('1');
    await page.waitForFunction(() => !G.ui.reward);
    // A real boss reward must open with C and be accepted by the server.
    await send(page, { cmd: 'boss', stage: 1 });
    await page.waitForFunction(() => [...G.world.enemies.values()].some(e => e.fl & 2));
    const boss = await page.evaluate(() => [...G.world.enemies.values()].find(e => e.fl & 2).id);
    await send(page, { cmd: 'defeat_enemy', id: boss });
    await page.waitForFunction(() => G.ui.reward?.c?.length > 0);
    const choice = await page.evaluate(() => {
      const id = G.ui.reward.c[0][0];
      return { id, level: (G.ui.you.ups.find(u => u[0] === id)?.[3] || 0) + 1 };
    });
    await page.keyboard.press('c');
    await page.locator('#cards .card').first().waitFor({ state: 'visible' });
    await page.keyboard.press('c');
    await page.locator('#cards').waitFor({ state: 'hidden' });
    await page.keyboard.press('c');
    await page.locator('#cards .card').first().click();
    await page.waitForFunction(({ id, level }) =>
      G.ui.you.ups.some(u => u[0] === id && u[3] === level), choice);
    report.mechanics.push({ scene: 'upgrade-playtest', directGrant: true, talents: true, reward: true });
  });
}

async function main() {
  await fs.mkdir(output, { recursive: true });
  const browser = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  report.browser = browser.version();
  try {
    if (switches.has('--visuals')) await visuals(browser);
    if (switches.has('--enemies')) await textbook(browser);
    if (switches.has('--talents')) await talents(browser);
    if (switches.has('--phases')) await bossPhases(browser);
    const specialized = ['--enemies', '--visuals', '--talents', '--phases'].some(flag => switches.has(flag));
    if (!switches.has('--controls') && !specialized) await bosses(browser);
    if (!switches.has('--bosses') && !specialized) {
      await upgradePlaytest(browser);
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
