/* СЕССИЯ — состояние мира на клиенте: расшифровка снимков, интерполяция, снаряды, предсказание. */
(function () {
  'use strict';
  const G = window.G;
  const W = (G.world = {
    players: new Map(), enemies: new Map(), agents: new Map(), structs: new Map(),
    devs: [], zones: [], areas: [], links: [], fronts: [], beams: [], marks: [],
    projs: new Map(), cpx: new Map(), pool: [], attachedBeams: new Map(),
    tick: 0, time: 0, phase: 0, stage: 0, wave: 0, cycle: 0, phaseT: 0, left: 0, paused: false,
    stat: { tickMs: 0, snapMs: 0, kbps: 0 },
    ev: [], PH: ['lobby', 'countdown', 'wave', 'break', 'victory', 'defeat'],
    grid: null, gw: 0, gh: 0, mapW: 0, mapH: 0, cell: 40, rects: [], wallEdges: [], decals: [],
    pred: { x: 0, y: 0, ex: 0, ey: 0, inputs: [], speed: 240, ok: false },
    DT: 1 / 32, INPUT_DT: 1 / 64, INTERP: 0.05,
  });
  const TD = new TextDecoder('utf-8');
  const P = 0.125;
  const PLAYER_MARKS = new Set(['aura', 'aura_core', 'aura_guard', 'aura_expand', 'aura_overflow', 'aura_cleanse',
    'orb', 'orb_linked', 'snowball', 'buff_synergy', 'devotion', 'pusher_reverse', 'compiler_unbound',
    'compiler_charge', 'compiler_charge_opt', 'compiler_saved', 'compiler_kinetic', 'compiler_freeflow',
    'patcher_experiment', 'patcher_evolution', 'patcher_compatibility', 'deployer_reserve']);

  function str(dv, o) {
    const n = dv.getUint8(o);
    return { s: TD.decode(new Uint8Array(dv.buffer, dv.byteOffset + o + 1, n)), o: o + 1 + n };
  }

  function upd(map, id, x, y, t) {
    let e = map.get(id);
    if (e === undefined) {
      e = { id: id, x: x, y: y, px: x, py: y, pt: t - W.DT, t: t, born: t, stamp: W.tick, ang: 0, facing: 1 };
      map.set(id, e);
    } else {
      e.px = e.x; e.py = e.y; e.pt = e.t; e.x = x; e.y = y; e.t = t; e.stamp = W.tick;
      const dx = x - e.px, dy = y - e.py;
      if (dx * dx + dy * dy > 0.25) e.ang = Math.atan2(dy, dx);
      if (Math.abs(dx) > Math.max(0.8, Math.abs(dy) * 0.25)) e.facing = Math.sign(dx);
    }
    return e;
  }

  function sweep(map) {
    for (const [id, e] of map) if (e.stamp !== W.tick) map.delete(id);
  }

  W.setMap = function (m) {
    W.mapW = m.w; W.mapH = m.h; W.gw = m.gw; W.gh = m.gh; W.rects = m.rects; W.decals = m.decals;
    const cell = W.cell = m.cell || 40;
    const g = new Uint8Array(m.gw * m.gh);
    for (const r of m.rects) {
      for (let y = r[1]; y < r[1] + r[3]; y++) for (let x = r[0]; x < r[0] + r[2]; x++) g[y * m.gw + x] = 1;
    }
    W.grid = g;
    const edges = W.wallEdges = [];
    for (let y = 1; y < m.gh; y++) {
      let start = -1;
      for (let x = 0; x <= m.gw; x++) {
        const edge = x < m.gw && g[y * m.gw + x] !== g[(y - 1) * m.gw + x];
        if (edge && start < 0) start = x;
        if (!edge && start >= 0) {
          edges.push([start * cell, y * cell, x * cell, y * cell]);
          start = -1;
        }
      }
    }
    for (let x = 1; x < m.gw; x++) {
      let start = -1;
      for (let y = 0; y <= m.gh; y++) {
        const edge = y < m.gh && g[y * m.gw + x] !== g[y * m.gw + x - 1];
        if (edge && start < 0) start = y;
        if (!edge && start >= 0) {
          edges.push([x * cell, start * cell, x * cell, y * cell]);
          start = -1;
        }
      }
    }
  };

  W.blocked = function (x, y) {
    const cx = (x * 0.025) | 0, cy = (y * 0.025) | 0;
    if (cx < 0 || cy < 0 || cx >= W.gw || cy >= W.gh) return true;
    return W.grid[cy * W.gw + cx] === 1;
  };

  W.freeCircle = function (x, y, r) {
    if (x < r || y < r || x > W.mapW - r || y > W.mapH - r) return false;
    const cell = W.cell;
    for (let cy = Math.floor((y - r) / cell); cy <= Math.floor((y + r) / cell); cy++) {
      for (let cx = Math.floor((x - r) / cell); cx <= Math.floor((x + r) / cell); cx++) {
        if (!W.grid[cy * W.gw + cx]) continue;
        const dx = x - Math.max(cx * cell, Math.min(x, (cx + 1) * cell));
        const dy = y - Math.max(cy * cell, Math.min(y, (cy + 1) * cell));
        if (dx * dx + dy * dy < r * r) return false;
      }
    }
    return true;
  };

  /** Выталкивание круга из стен — тот же алгоритм, что на сервере (для предсказания). */
  W.resolve = function (x, y, r) {
    const gw = W.gw, gh = W.gh, g = W.grid, r2 = r * r;
    const cx = (x * 0.025) | 0, cy = (y * 0.025) | 0;
    for (let yy = cy - 1; yy <= cy + 1; yy++) {
      if (yy < 0 || yy >= gh) continue;
      for (let xx = cx - 1; xx <= cx + 1; xx++) {
        if (xx < 0 || xx >= gw || !g[yy * gw + xx]) continue;
        const wx = xx * 40, wy = yy * 40;
        const nx = x < wx ? wx : (x > wx + 40 ? wx + 40 : x);
        const ny = y < wy ? wy : (y > wy + 40 ? wy + 40 : y);
        const dx = x - nx, dy = y - ny, d2 = dx * dx + dy * dy;
        if (d2 < r2) {
          if (d2 > 1e-9) { const d = Math.sqrt(d2); x = nx + dx / d * r; y = ny + dy / d * r; }
          else {
            const l = x - wx, rr = wx + 40 - x, t = y - wy, b = wy + 40 - y, m = Math.min(l, rr, t, b);
            if (m === l) x = wx - r; else if (m === rr) x = wx + 40 + r; else if (m === t) y = wy - r; else y = wy + 40 + r;
          }
        }
      }
    }
    if (x < r) x = r; else if (x > W.mapW - r) x = W.mapW - r;
    if (y < r) y = r; else if (y > W.mapH - r) y = W.mapH - r;
    return [x, y];
  };

  /** Интерполированная позиция сущности на момент времени rt. */
  W.ipos = function (e, rt, out) {
    const span = e.t - e.pt;
    if (span <= 0) { out.x = e.x; out.y = e.y; return; }
    let a = (rt - e.pt) / span;
    if (a < 0) a = 0; else if (a > 1.15) a = 1.15;
    out.x = e.px + (e.x - e.px) * a;
    out.y = e.py + (e.y - e.py) * a;
  };

  W.playerPosition = function (p, rt, out) {
    if (p.id === G.net.me && !(p.fl & 7) && W.pred.ok) {
      out.x = W.pred.x - W.pred.ex;
      out.y = W.pred.y - W.pred.ey;
    } else {
      W.ipos(p, rt, out);
    }
  };

  W.markPosition = function (mark, name, rt, out) {
    const owner = W.players.get(mark.owner);
    if (owner && PLAYER_MARKS.has(name)) {
      W.playerPosition(owner, rt, out);
      if (name === 'orb' || name === 'orb_linked' || name === 'compiler_charge' || name === 'compiler_charge_opt') {
        out.x += mark.x - owner.x;
        out.y += mark.y - owner.y;
      }
    } else {
      out.x = mark.x;
      out.y = mark.y;
    }
  };

  W.beamPosition = function (beam, rt, out) {
    const owner = beam.muzzle && W.players.get(beam.muzzle.owner);
    if (owner) {
      W.playerPosition(owner, rt, out);
      out.x += beam.muzzle.x;
      out.y += beam.muzzle.y;
    } else {
      out.x = beam.x0;
      out.y = beam.y0;
    }
  };

  // ------------------------------------------------------------------ предсказание своего движения
  W.predReset = function (x, y) { const p = W.pred; p.x = x; p.y = y; p.ex = p.ey = 0; p.inputs.length = 0; p.ok = true; };

  W.predMove = function (x, y, mx, my, dt = W.INPUT_DT) {
    const l = Math.hypot(mx, my);
    if (l > 1) { mx /= l; my /= l; }
    const step = W.pred.speed * dt;
    return W.resolve(x + mx * step, y + my * step, 16);
  };

  W.predStep = function (mx, my, dt) {
    const p = W.pred;
    const q = W.predMove(p.x, p.y, mx, my, dt);
    p.x = q[0]; p.y = q[1];
  };

  W.predAck = function (seq, ax, ay) {
    const p = W.pred, inp = p.inputs;
    while (inp.length && inp[0].seq <= seq) inp.shift();
    let x = ax, y = ay;
    for (let i = 0; i < inp.length; i++) {
      const q = W.predMove(x, y, inp[i].mx, inp[i].my, inp[i].dt);
      x = q[0]; y = q[1];
    }
    const ex = x - p.x + p.ex, ey = y - p.y + p.ey;
    const snap = Math.hypot(x - p.x, y - p.y) > 80;
    p.x = x; p.y = y;
    p.ex = snap ? 0 : ex; p.ey = snap ? 0 : ey;
  };

  // ------------------------------------------------------------------ расшифровка снимка
  W.onSnapshot = function (dv, len) {
    if (dv.getUint8(0) !== 0x53 || dv.getUint8(1) !== 7 || !G.net.me) return;
    let o = 4;
    W.tick = dv.getUint32(o, true); o += 4;
    const t = dv.getFloat64(o, true); o += 8;
    if (t < W.time) {
      W.clear();
      G.net.minOff = G.net.srvOffset = t - performance.now() / 1000;
      G.net.minOffT = performance.now() / 1000;
    }
    G.net.syncTime(t);
    W.time = t;
    W.phase = dv.getUint8(o++); W.stage = dv.getUint8(o++);
    W.wave = dv.getUint16(o, true); o += 2;
    W.cycle = dv.getUint16(o, true); o += 2;
    W.phaseT = dv.getFloat32(o, true); o += 4;
    W.left = dv.getUint16(o, true); o += 2;
    W.paused = dv.getUint8(o++) !== 0; o++;
    const me = G.net.me;
    // ---- игроки
    let n = dv.getUint8(o++);
    for (let i = 0; i < n; i++) {
      const id = dv.getUint16(o, true);
      const e = upd(W.players, id, dv.getUint16(o + 2, true) * P, dv.getUint16(o + 4, true) * P, t);
      e.vx = dv.getInt16(o + 6, true) * P; e.vy = dv.getInt16(o + 8, true) * P;
      e.aim = dv.getUint8(o + 10) / 256 * 6.283185307179586;
      e.cls = dv.getUint8(o + 11); e.fl = dv.getUint8(o + 12);
      e.attack = dv.getUint8(o + 13) / 255;
      e.hp = dv.getFloat32(o + 14, true); e.mh = dv.getFloat32(o + 18, true);
      e.bar = dv.getFloat32(o + 22, true); e.wallet = dv.getFloat32(o + 26, true);
      e.cdA = dv.getUint8(o + 30); e.cdS = dv.getUint8(o + 31); e.cdQ = dv.getUint8(o + 32);
      e.rev = dv.getUint8(o + 33); e.bleed = dv.getUint8(o + 34);
      e.h0 = dv.getFloat32(o + 35, true); e.h1 = dv.getFloat32(o + 39, true);
      e.h2 = dv.getFloat32(o + 43, true); e.h3 = dv.getFloat32(o + 47, true);
      const seq = dv.getUint32(o + 51, true);
      e.mode = dv.getUint8(o + 55); e.modes = dv.getUint16(o + 56, true);
      e.limit = dv.getUint16(o + 58, true); e.spacing = dv.getFloat32(o + 60, true);
      if (id === me) {
        if (e.fl & 7) { W.pred.inputs.length = 0; W.pred.ok = false; }
        else if (W.pred.ok) W.predAck(seq, e.x, e.y);
        else W.predReset(e.x, e.y);
      }
      o += 64;
    }
    sweep(W.players);
    // ---- противники
    n = dv.getUint16(o, true); o += 2;
    for (let i = 0; i < n; i++) {
      const e = upd(W.enemies, dv.getUint32(o, true), dv.getUint16(o + 6, true) * P, dv.getUint16(o + 8, true) * P, t);
      e.type = dv.getUint16(o + 4, true); e.hpf = dv.getUint8(o + 10) / 255; e.fl = dv.getUint8(o + 11);
      e.sb = dv.getUint8(o + 12); e.r = dv.getUint8(o + 13);
      e.attack = dv.getUint8(o + 14) / 255;
      e.resonance = dv.getUint8(o + 15);
      o += 16;
    }
    sweep(W.enemies);
    // ---- агенты
    n = dv.getUint16(o, true); o += 2;
    for (let i = 0; i < n; i++) {
      const e = upd(W.agents, dv.getUint32(o, true), dv.getUint16(o + 7, true) * P, dv.getUint16(o + 9, true) * P, t);
      e.owner = dv.getUint8(o + 4); e.kind = dv.getUint16(o + 5, true); e.hpf = dv.getUint8(o + 11) / 255;
      e.fl = dv.getUint8(o + 12); e.ang = dv.getUint8(o + 13) / 256 * 6.283185307179586;
      o += 14;
    }
    sweep(W.agents);
    // ---- сооружения
    n = dv.getUint16(o, true); o += 2;
    for (let i = 0; i < n; i++) {
      const e = upd(W.structs, dv.getUint32(o, true), dv.getUint16(o + 6, true) * P, dv.getUint16(o + 8, true) * P, t);
      e.owner = dv.getUint8(o + 4); e.kind = dv.getUint8(o + 5); e.hpf = dv.getUint8(o + 10) / 255;
      e.fl = dv.getUint8(o + 11); e.lvl = dv.getUint8(o + 12); e.ang = dv.getUint8(o + 14) / 256 * 6.283185307179586;
      e.boost = dv.getUint8(o + 13) / 255;
      e.heat = (e.fl >>> 4) / 15;
      o += 15;
    }
    sweep(W.structs);
    // ---- защищаемые объекты
    n = dv.getUint8(o++);
    const devs = [];
    for (let i = 0; i < n; i++) {
      devs.push({ id: dv.getUint8(o), kind: dv.getUint8(o + 1), x: dv.getUint16(o + 2, true) * P, y: dv.getUint16(o + 4, true) * P,
        hp: dv.getFloat32(o + 6, true), mh: dv.getFloat32(o + 10, true), sh: dv.getFloat32(o + 14, true), fl: dv.getUint8(o + 18) });
      o += 19;
    }
    W.devs = devs;
    // ---- зоны
    n = dv.getUint16(o, true); o += 2;
    const zones = [];
    for (let i = 0; i < n; i++) {
      zones.push({ id: dv.getUint32(o, true), shape: dv.getUint8(o + 4), team: dv.getUint8(o + 5), kind: dv.getUint8(o + 6),
        x: dv.getUint16(o + 7, true) * P, y: dv.getUint16(o + 9, true) * P, r: dv.getUint16(o + 11, true) * P,
        w: dv.getUint16(o + 13, true) * P, h: dv.getUint16(o + 15, true) * P,
        ang: dv.getUint8(o + 17) / 256 * 6.283185307179586, arc: dv.getUint8(o + 18) / 256 * 6.283185307179586,
        t: dv.getUint16(o + 19, true) / 1000, delay: dv.getUint16(o + 21, true) / 1000, state: dv.getUint8(o + 23) });
      o += 24;
    }
    W.zones = zones;
    // ---- области
    n = dv.getUint16(o, true); o += 2;
    const areas = [];
    for (let i = 0; i < n; i++) {
      areas.push({ id: dv.getUint32(o, true), kind: dv.getUint8(o + 4), team: dv.getUint8(o + 5), owner: dv.getUint8(o + 6),
        x: dv.getUint16(o + 7, true) * P, y: dv.getUint16(o + 9, true) * P, r: dv.getUint16(o + 11, true) * P, a: dv.getUint8(o + 13) / 255 });
      o += 14;
    }
    W.areas = areas;
    // ---- связи
    n = dv.getUint16(o, true); o += 2;
    const links = [];
    for (let i = 0; i < n; i++) {
      links.push({ id: dv.getUint32(o, true), kind: dv.getUint8(o + 4), team: dv.getUint8(o + 5),
        a: dv.getUint32(o + 6, true), b: dv.getUint32(o + 10, true) });
      o += 15;
    }
    W.links = links;
    // ---- фронты
    n = dv.getUint16(o, true); o += 2;
    const fronts = [];
    for (let i = 0; i < n; i++) {
      fronts.push({ id: dv.getUint32(o, true), team: dv.getUint8(o + 4), kind: dv.getUint8(o + 5),
        x: dv.getUint16(o + 6, true) * P, y: dv.getUint16(o + 8, true) * P, ang: dv.getUint8(o + 10) / 256 * 6.283185307179586,
        dist: dv.getUint16(o + 11, true) * P, width: dv.getUint16(o + 13, true) * P, maxd: dv.getUint16(o + 15, true) * P,
        speed: dv.getUint16(o + 17, true) * P });
      o += 19;
    }
    W.fronts = fronts;
    // ---- лучи
    n = dv.getUint16(o, true); o += 2;
    const beams = [], attached = W.attachedBeams;
    attached.clear();
    for (let i = 0; i < n; i++) {
      const flags = dv.getUint8(o + 4);
      const beam = { id: dv.getUint32(o, true), team: flags & 1, kind: dv.getUint8(o + 5),
        glow: ((flags >> 1) & 31) / 31, mirror: Boolean(flags & 64),
        x0: dv.getUint16(o + 6, true) * P, y0: dv.getUint16(o + 8, true) * P, x1: dv.getUint16(o + 10, true) * P,
        y1: dv.getUint16(o + 12, true) * P, width: dv.getUint8(o + 14), a: dv.getUint8(o + 15) / 255 };
      o += 16;
      if (flags & 0x80) {
        const owner = dv.getUint16(o, true);
        const muzzle = beam.muzzle = { owner, x: dv.getInt16(o + 2, true) * P, y: dv.getInt16(o + 4, true) * P };
        if (!attached.has(owner)) attached.set(owner, Math.atan2(muzzle.y, muzzle.x));
        o += 6;
      }
      beams.push(beam);
    }
    W.beams = beams;
    // ---- визуальные метки классов
    n = dv.getUint16(o, true); o += 2;
    const marks = [];
    for (let i = 0; i < n; i++) {
      marks.push({ owner: dv.getUint8(o), kind: dv.getUint8(o + 1), x: dv.getUint16(o + 2, true) * P, y: dv.getUint16(o + 4, true) * P,
        r: dv.getUint16(o + 6, true) * P, a: dv.getUint8(o + 8) / 255 });
      o += 9;
    }
    W.marks = marks;
    // ---- сложные снаряды (участвуют в снимке)
    n = dv.getUint16(o, true); o += 2;
    for (let i = 0; i < n; i++) {
      const id = dv.getUint32(o, true);
      let c = W.cpx.get(id);
      if (c === undefined) {
        c = { id: id, t: t };
        W.cpx.set(id, c);
      }
      c.px = c.x; c.py = c.y; c.pt = c.t; c.t = t;
      c.x = dv.getUint16(o + 4, true) * P; c.y = dv.getUint16(o + 6, true) * P;
      c.vx = dv.getInt16(o + 8, true) * P; c.vy = dv.getInt16(o + 10, true) * P; c.stamp = W.tick;
      const team = dv.getUint8(o + 13);
      let p = W.projs.get(id);
      if (p === undefined) {
        p = W.pool.pop() || {};
        p.id = id; p.tEnd = 1e9;
        W.projs.set(id, p);
      }
      p.kind = dv.getUint8(o + 12); p.team = team; p.r = dv.getUint8(o + 14);
      p.x0 = c.x; p.y0 = c.y; p.vx = c.vx; p.vy = c.vy; p.t0 = t;
      p.authoritative = team === 1;
      o += 15;
    }
    sweep(W.cpx);
    // ---- появления снарядов
    n = dv.getUint16(o, true); o += 2;
    for (let i = 0; i < n; i++) {
      const id = dv.getUint32(o, true);
      let p = W.projs.get(id);
      if (!W.cpx.has(id)) {
        if (p === undefined) {
          p = W.pool.pop() || {};
          p.id = id; p.tEnd = 1e9; p.authoritative = false;
          W.projs.set(id, p);
        }
        p.kind = dv.getUint8(o + 4); p.team = dv.getUint8(o + 5); p.r = dv.getUint8(o + 6);
        p.x0 = dv.getUint16(o + 7, true) * P; p.y0 = dv.getUint16(o + 9, true) * P;
        p.vx = dv.getInt16(o + 11, true) * P; p.vy = dv.getInt16(o + 13, true) * P;
        p.t0 = t;
      }
      o += 15;
    }
    // ---- исчезновения снарядов
    n = dv.getUint16(o, true); o += 2;
    for (let i = 0; i < n; i++) {
      const p = W.projs.get(dv.getUint32(o, true));
      if (p !== undefined) p.tEnd = t;
      o += 9;
    }
    // ---- события
    n = dv.getUint16(o, true); o += 2;
    const ev = W.ev;
    ev.length = 0;
    for (let i = 0; i < n; i++) {
      const k = dv.getUint8(o++);
      let e;
      switch (k) {
        case 1: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), d: dv.getFloat32(o + 8, true), src: dv.getUint16(o + 12, true) }; o += 14; break;
        case 2: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), type: dv.getUint16(o + 8, true), boss: dv.getUint8(o + 10) }; o += 11; break;
        case 3: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), r: dv.getFloat32(o + 8, true), kind: dv.getUint8(o + 12) }; o += 13; break;
        case 4: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), r: dv.getFloat32(o + 8, true), kind: dv.getUint8(o + 12), shape: dv.getUint8(o + 13) }; o += 14; break;
        case 5: e = { k: k, id: dv.getUint16(o, true), d: dv.getFloat32(o + 2, true), kind: dv.getUint8(o + 6) }; o += 7; break;
        case 6: case 7: case 8: case 10: case 20: case 30: case 33: e = { k: k, id: dv.getUint16(o, true) }; o += 2; break;
        case 9: e = { k: k, id: dv.getUint16(o, true), slot: dv.getUint8(o + 2) }; o += 3; break;
        case 11: e = { k: k, id: dv.getUint16(o, true), r: dv.getUint16(o + 2, true), arc: dv.getUint16(o + 4, true) / 100 }; o += 6; break;
        case 12: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), r: dv.getFloat32(o + 8, true), kind: dv.getUint8(o + 12) }; o += 13; break;
        case 13: e = { k: k, x0: dv.getFloat32(o, true), y0: dv.getFloat32(o + 4, true), x1: dv.getFloat32(o + 8, true), y1: dv.getFloat32(o + 12, true), kind: dv.getUint8(o + 16) }; o += 17; break;
        case 14: { const s = str(dv, o); e = { k: k, s: s.s }; o = s.o; break; }
        case 15: { const s = str(dv, o + 9); e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), kind: dv.getUint8(o + 8), s: s.s }; o = s.o; break; }
        case 16: e = { k: k, wave: dv.getUint16(o, true), boss: dv.getUint8(o + 2), stage: dv.getUint8(o + 3) }; o += 4; break;
        case 17: e = { k: k, type: dv.getUint16(o, true), id: dv.getUint32(o + 2, true) }; o += 6; break;
        case 18: { const s = str(dv, o + 4); e = { k: k, id: dv.getUint32(o, true), s: s.s }; o = s.o; break; }
        case 19: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), type: dv.getUint16(o + 8, true) }; o += 10; break;
        case 21: case 22: case 23: case 24: e = { k: k }; break;
        case 25: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), kind: dv.getUint8(o + 8) }; o += 9; break;
        case 26: e = { k: k, id: dv.getUint8(o), d: dv.getFloat32(o + 1, true) }; o += 5; break;
        case 27: e = { k: k, x: dv.getFloat32(o, true), y: dv.getFloat32(o + 4, true), r: dv.getFloat32(o + 8, true), kind: dv.getUint8(o + 12) }; o += 13; break;
        case 28: {
          const x = dv.getFloat32(o, true), y = dv.getFloat32(o + 4, true), r = dv.getFloat32(o + 8, true);
          let q = str(dv, o + 12);
          const cnt = dv.getUint8(q.o); q.o++;
          const ans = [];
          for (let j = 0; j < cnt; j++) { const a = str(dv, q.o); ans.push(a.s); q.o = a.o; }
          e = { k: k, x: x, y: y, r: r, q: q.s, ans: ans, ok: dv.getUint8(q.o), off: dv.getFloat32(q.o + 1, true) };
          o = q.o + 5; break;
        }
        case 29: e = { k: k, id: dv.getUint16(o, true), x0: dv.getFloat32(o + 2, true), y0: dv.getFloat32(o + 6, true), x1: dv.getFloat32(o + 10, true), y1: dv.getFloat32(o + 14, true) }; o += 18; break;
        case 31: e = { k: k, id: dv.getUint16(o, true), pack: dv.getUint8(o + 2) }; o += 3; break;
        case 32: e = { k: k, a: dv.getUint16(o, true), b: dv.getUint16(o + 2, true), n: dv.getUint32(o + 4, true) }; o += 8; break;
        case 34: { const s = str(dv, o + 2); e = { k: k, id: dv.getUint16(o, true), s: s.s }; o = s.o; break; }
        case 35: e = { k: k, id: dv.getUint16(o, true), x: dv.getFloat32(o + 2, true), y: dv.getFloat32(o + 6, true) }; o += 10; break;
        case 36: e = { k: k, id: dv.getUint16(o, true), v: dv.getUint8(o + 2) }; o += 3; break;
        case 37: e = { k: k, id: dv.getUint16(o, true), rarity: dv.getUint8(o + 2), theme: dv.getUint8(o + 3) }; o += 4; break;
        case 99: {
          const s = str(dv, o);
          const cnt = dv.getUint8(s.o);
          const a = [];
          for (let j = 0; j < cnt; j++) { a.push(dv.getFloat32(s.o + 1 + j * 4, true)); }
          e = { k: k, name: s.s, a: a };
          o = s.o + 1 + cnt * 4; break;
        }
        default: i = n; break;
      }
      if (e !== undefined) ev.push(e);
    }
    if (o + 20 <= len) {
      W.stat.tickMs = dv.getFloat32(o, true); W.stat.snapMs = dv.getFloat32(o + 4, true); W.stat.kbps = dv.getFloat32(o + 8, true);
      W.stat.proj = dv.getFloat32(o + 12, true); W.stat.pdone = dv.getFloat32(o + 16, true);
    }
    if (G.ui) G.ui.syncCombatHud();
    if (G.onEvents) G.onEvents(ev);
  };

  /** Обновляет позиции снарядов на момент rt и удаляет исчезнувшие. */
  W.stepProjectiles = function (rt) {
    const projs = W.projs, cpx = W.cpx, pool = W.pool;
    const recycle = (id, p) => { projs.delete(id); if (pool.length < 4096) pool.push(p); };
    for (const [id, p] of projs) {
      if (rt >= p.tEnd) { recycle(id, p); continue; }
      const c = cpx.get(id);
      if (c !== undefined) {
        if (c.pt < c.t && rt < c.t) {
          const a = Math.max(0, (rt - c.pt) / (c.t - c.pt));
          p.x = c.px + (c.x - c.px) * a; p.y = c.py + (c.y - c.py) * a;
        } else {
          const dt = Math.max(0, Math.min(W.DT, rt - c.t));
          p.x = c.x + c.vx * dt; p.y = c.y + c.vy * dt;
        }
      } else if (p.authoritative) {
        if (p.tEnd === 1e9) { recycle(id, p); }
        else { p.x = p.x0; p.y = p.y0; }
      } else {
        const dt = Math.max(0, rt - p.t0); // не экстраполировать снаряд назад за его точку появления
        p.x = p.x0 + p.vx * dt; p.y = p.y0 + p.vy * dt;
      }
    }
  };

  W.clear = function () {
    W.players.clear(); W.enemies.clear(); W.agents.clear(); W.structs.clear();
    W.projs.clear(); W.cpx.clear(); W.devs = []; W.zones = []; W.areas = []; W.links = []; W.fronts = []; W.beams = [];
    W.attachedBeams.clear(); W.marks = []; W.ev.length = 0; W.pool.length = 0;
    W.pred.inputs.length = 0; W.pred.ex = W.pred.ey = 0; W.pred.ok = false;
  };
})();
