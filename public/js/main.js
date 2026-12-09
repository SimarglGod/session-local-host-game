/* СЕССИЯ — игровой цикл клиента: камера, отрисовка мира, обработка событий, панель производительности. */
(function () {
  'use strict';
  const G = window.G, W = G.world, N = G.net, U = G.ui, F = G.fx, R = G.render, A = G.atlas;
  const $ = (id) => document.getElementById(id);
  G.cam = { x: 0, y: 0, zoom: 1, vw: 800, vh: 600 };
  const tmp = { x: 0, y: 0 };
  const WHITE = R.WHITE;
  const C = {};
  const col = (hex) => C[hex] || (C[hex] = R.col(hex));
  const TAU = Math.PI * 2;
  const linkEnd = { x: 0, y: 0 };
  const trans = [];               // временные эффекты от событий
  let quiz = null, last = performance.now(), lastPhase = -1;
  const AG_SPEC = [4, 8, 16, 256, 512, 32, 64, 128];
  const AG_SUPPORT = [32, 64, 128];
  const ST_R = [18, 22, 18, 20, 20, 18, 18, 26];
  const UPGRADE_GLOW = ['#d3d9e8', '#5ee6a0', '#5aa9ff', '#c77dff', '#ffd24a'];
  const UPGRADE_ART = ['blast', 'softRing', 'hit_flash', 'shield', 'softRing', 'toxin'];
  const CHANNELS = new Set(['context', 'compiler']);
  const AREAD = { fire: '#ff7a3c', poison: '#8ee06a', dough: '#e8c9a0', honey: '#ffb300', grav: '#b388ff', pull: '#b388ff',
    res: '#2dd4bf', heal: '#5ee6a0', drug: '#22c55e', ctx_trail: '#a855f7', cp_heat: '#f97316',
    intercept: '#9be7ff', weaken: '#ff5c7a', bend: '#7df9ff', danger: '#ff3d6e' };

  // ------------------------------------------------------------------ производительность
  const PF = (G.perf = { buf: new Float32Array(600), n: 0, i: 0, fps: 0, med: 0, p95: 0, p99: 0, low: 0, max: 0, acc: 0, cnt: 0, frames: 0 });
  PF.cost = 0;
  PF.nextFrame = 0;
  PF.lastDraw = 0;
  PF.limit = null;
  PF.due = function (now, fps) {
    if (fps !== PF.limit) {
      PF.limit = fps; PF.nextFrame = now; PF.lastDraw = 0;
      PF.n = PF.i = PF.acc = PF.cnt = 0; // Do not judge a new cap using old frame intervals.
    }
    if (!fps) return true;
    const period = 1000 / fps;
    if (now + Math.min(1, period * 0.05) < PF.nextFrame) return false;
    PF.nextFrame += (Math.floor(Math.max(0, now - PF.nextFrame) / period) + 1) * period;
    return true;
  };
  PF.sample = function (ms, cost) {
    PF.cost = cost;
    PF.buf[PF.i] = ms; PF.i = (PF.i + 1) % 600;
    if (PF.n < 600) PF.n++;
    PF.frames++;
    PF.acc += ms; PF.cnt++;
    if (PF.acc < 500) return;
    const a = Array.from(PF.buf.subarray(0, PF.n)).sort((x, y) => x - y);
    const q = (p) => a[Math.min(a.length - 1, Math.floor(a.length * p))];
    PF.med = q(0.5); PF.p95 = q(0.95); PF.p99 = q(0.99); PF.max = a[a.length - 1];
    PF.fps = 1000 / (PF.acc / PF.cnt);
    const k = Math.max(1, Math.floor(a.length * 0.01));
    let s = 0;
    for (let j = a.length - k; j < a.length; j++) s += a[j];
    PF.low = 1000 / (s / k);
    PF.acc = 0; PF.cnt = 0;
    // адаптивное качество декоративных эффектов: опасные снаряды не трогаем
    const budget = 1000 / (U.set.fps || 60);
    if (cost > budget * 0.95 || PF.p95 > budget * 1.2) F.q = Math.max(0.2, F.q - 0.08);
    else if (cost < budget * 0.8 && PF.p95 < budget * 1.1) F.q = Math.min(1, F.q + 0.04);
  };
  PF.text = function () {
    const mem = performance.memory ? (performance.memory.usedJSHeapSize / 1048576).toFixed(0) + ' МБ' : 'н/д';
    return 'FPS ' + PF.fps.toFixed(0) + '   1% low ' + PF.low.toFixed(0) + '\n' +
      'кадр: медиана ' + PF.med.toFixed(1) + ' мс  p95 ' + PF.p95.toFixed(1) + '  p99 ' + PF.p99.toFixed(1) + '  макс ' + PF.max.toFixed(1) + '\n' +
      'лимит ' + (U.set.fps || 'нет') + ' FPS  разрешение ' + Math.round(R.renderScale * 100) + '%  работа кадра ' + PF.cost.toFixed(1) + ' мс\n' +
      'отрисовка: ' + R.mode + '  спрайтов ' + R.inst + '  вызовов ' + R.calls + '  качество ' + F.q.toFixed(2) + '\n' +
      'врагов ' + W.enemies.size + '  снарядов ' + W.projs.size + '  агентов ' + W.agents.size + '  сооружений ' + W.structs.size + '\n' +
      'зон ' + W.zones.length + '  областей ' + W.areas.length + '  лучей ' + W.beams.length + '  связей ' + W.links.length + '\n' +
      'сервер: тик ' + W.stat.tickMs.toFixed(2) + ' мс  снимок ' + W.stat.snapMs.toFixed(2) + ' мс  ' + W.stat.kbps.toFixed(0) + ' КБ/с\n' +
      'сеть: пинг ' + N.ping.toFixed(0) + ' мс  вход ' + N.bwIn.toFixed(0) + ' КБ/с  выход ' + N.bwOut.toFixed(0) + ' КБ/с\n' +
      'память JS: ' + mem + '  кадров ' + PF.frames;
  };

  function fmt(d) {
    if (d >= 1e6) return (d / 1e6).toFixed(1) + 'M';
    if (d >= 1e4) return (d / 1e3).toFixed(1) + 'K';
    return String(Math.round(d));
  }
  function vol(x, y) {
    const dx = x - (G.cam.x + G.cam.vw / 2), dy = y - (G.cam.y + G.cam.vh / 2);
    return Math.max(0, 1 - Math.sqrt(dx * dx + dy * dy) / 1100);
  }
  function pcol(id) {
    const p = W.players.get(id);
    return p && U.defs ? col(U.defs.cls[p.cls][2]) : WHITE;
  }
  function ecol(type) {
    const ed = U.defs ? U.defs.et[type] : null;
    return col(ed ? A.FAM[ed[3] % A.FAM.length] : '#ff5c7a');
  }

  function deathSprite(x, y, sprite, size, angle, tint, duration) {
    if (!sprite || trans.length >= 96 || vol(x, y) <= 0.12) return;
    trans.push({ kind: 'dissolve', x, y, sprite, size, angle, c: tint, t: duration, max: duration });
  }

  // ------------------------------------------------------------------ события сервера
  G.onEvents = function (ev) {
    const au = G.audio, now = performance.now();
    for (let i = 0; i < ev.length; i++) {
      const e = ev[i];
      switch (e.k) {
        case 1:
          if (e.src === N.me) { F.text(e.x, e.y, fmt(e.d), e.d > 2000 ? col('#ffe066') : WHITE, e.d > 2000 ? 18 : 14); au.play('hit', 1); }
          F.burst(e.x, e.y, 2, pcol(e.src), 130, 9, 0.16);
          break;
        case 2: {
          const c = ecol(e.type);
          const ed = U.defs?.et[e.type];
          deathSprite(e.x, e.y, A.sprites['et' + e.type], (ed?.[4] || 14) * 2, 0, c, e.boss ? 0.62 : 0.28);
          F.burst(e.x, e.y, e.boss ? 70 : 8, c, e.boss ? 420 : 190, e.boss ? 26 : 13, e.boss ? 0.7 : 0.38);
          F.ring(e.x, e.y, 8, e.boss ? 280 : 38, e.boss ? 0.6 : 0.25, c, 6);
          if (e.boss) { F.shake = Math.max(F.shake, 18); au.play('boom', 1); } else au.play('kill', vol(e.x, e.y));
          break;
        }
        case 3: {
          if (e.kind === 9) {
            F.ring(e.x, e.y, e.r * 0.25, e.r, 0.48, col('#ffc47f'), 6, true, 'softRing');
            trans.push({ kind: 'optics', effect: 9, x: e.x, y: e.y, r: e.r, t: 0.68, max: 0.68 });
            au.play('boom', 0.65 * vol(e.x, e.y));
            break;
          }
          if (e.kind === 7) {
            F.ring(e.x, e.y, e.r * 0.3, e.r, 0.48, col('#deff63'), 4);
            F.burst(e.x, e.y, 14, col('#c792ff'), 225, 15, 0.47);
            trans.push({ kind: 'medical', effect: 10, x: e.x, y: e.y, r: e.r, t: 0.72, max: 0.72 });
            au.play('boom', 0.65 * vol(e.x, e.y));
            break;
          }
          if (e.kind === 6 || e.kind === 8) {
            const light = col('#c4fff2'), teal = col('#36dac9');
            F.ring(e.x, e.y, e.r * 0.18, e.r * 1.1, 0.52, teal, 0, true, 'softRing');
            F.ring(e.x, e.y, e.r * 0.1, e.r, 0.32, light, 4);
            F.ring(e.x, e.y, e.r * 0.94, e.r * 0.54, 0.4, teal, 3);
            F.burst(e.x, e.y, 12, light, 210, 14, 0.44);
            if (e.kind === 8) {
              F.ring(e.x, e.y, e.r * 0.18, e.r * 0.94, 0.56, col('#fff1aa'), 8, true, 'softRing');
              F.ring(e.x, e.y, e.r * 0.86, e.r * 0.45, 0.62, col('#ffd581'), 6);
              trans.push({ kind: 'supercritical', x: e.x, y: e.y, r: e.r, t: 0.7, max: 0.7 });
            }
            au.play('boom', vol(e.x, e.y));
            break;
          }
          const c = e.kind === 1 ? col('#ff7a3c') : e.kind === 2 ? col('#7df9ff') : e.kind === 3 ? col('#8ee06a') : e.kind === 5 ? col('#ff3d6e') : col('#ffb347');
          F.burst(e.x, e.y, 14, c, 280, 20, 0.4);
          F.ring(e.x, e.y, e.r * 0.3, e.r, 0.3, c, 7);
          const v = vol(e.x, e.y);
          if (v > 0.25 && F.q > 0.35) F.ring(e.x, e.y, e.r * 0.6, e.r, 0.15, c, 0, true, 'blast');
          F.shake = Math.max(F.shake, 9 * v);
          au.play('boom', v);
          break;
        }
        case 4: {
          au.play('boom', 0.35 * vol(e.x, e.y));
          break;
        }
        case 5:
          if (e.id === N.me) { F.hurt = Math.min(1, F.hurt + 0.6); F.shake = Math.max(F.shake, 7); au.play('hurt', 1); }
          else { const p = W.players.get(e.id); if (p) { F.burst(p.x, p.y, 5, col('#ff5c7a'), 120, 10, 0.25); au.play('hurt', 0.3 * vol(p.x, p.y)); } }
          break;
        case 6: { const p = W.players.get(e.id); if (p) F.ring(p.x, p.y, 10, 90, 0.5, col('#ff5c7a'), 6); au.play('down', e.id === N.me ? 1 : 0.5); if (e.id !== N.me) U.sys(U.pname(e.id) + ' лежит!'); break; }
        case 7: {
          const p = W.players.get(e.id);
          if (p) {
            const c = pcol(p.id);
            deathSprite(p.x, p.y, A.sprites['pl' + p.cls], 45, p.aim, c, 0.5);
            F.burst(p.x, p.y, 22, c, 190, 18, 0.42);
            F.ring(p.x, p.y, 14, 74, 0.45, c, 5);
          }
          if (e.id !== N.me) U.sys(U.pname(e.id) + ' погиб до конца волны');
          break;
        }
        case 8: { const p = W.players.get(e.id); if (p) F.ring(p.x, p.y, 10, 90, 0.5, col('#5ee6a0'), 6); au.play('revive', e.id === N.me ? 1 : 0.5); if (e.id !== N.me) U.sys(U.pname(e.id) + ' снова в строю'); break; }
        case 9: if (e.id === N.me) au.play('cast', 1); break;
        case 10: if (e.id === N.me) au.play('dash', 0.7); break;
        case 11: trans.push({ kind: 'cone', id: e.id, r: e.r, arc: e.arc, t: 0.42, max: 0.42 }); au.play('cast', 0.6 * vol(0, 0)); break;
        case 12:
          if (e.kind === 11) trans.push({ kind: 'gravity', x: e.x, y: e.y, r: e.r, t: 0.75, max: 0.75 });
          else if (e.kind === 12) trans.push({ kind: 'rebuild', x: e.x, y: e.y, r: e.r, t: 1, max: 1 });
          else if (e.kind >= 13 && e.kind <= 17) trans.push({ kind: 'optics', effect: e.kind, x: e.x, y: e.y, r: e.r, t: 0.62, max: 0.62 });
          else if (e.kind === 18 || e.kind === 19) trans.push({ kind: 'resonance', effect: e.kind, x: e.x, y: e.y, r: e.r, t: 0.58, max: 0.58 });
          else if (e.kind >= 20 && e.kind <= 22) trans.push({ kind: 'beam-status', effect: e.kind, x: e.x, y: e.y, r: e.r, t: 0.72, max: 0.72 });
          else if (e.kind >= 2) trans.push({ kind: 'medical', effect: e.kind, x: e.x, y: e.y, r: e.r, t: 0.78, max: 0.78 });
          else F.ring(e.x, e.y, e.r * 0.2, e.r, 0.35, e.kind ? col('#b388ff') : col('#ffd24a'), 6);
          break;
        case 13: {
          if (e.kind === 6) {
            trans.push({ kind: 'resonance-link', x0: e.x0, y0: e.y0, x1: e.x1, y1: e.y1, t: 0.53, max: 0.53 });
            break;
          }
          if (e.kind === 7) {
            trans.push({ kind: 'grid-link', x0: e.x0, y0: e.y0, x1: e.x1, y1: e.y1, t: 0.85, max: 0.85 });
            break;
          }
          const medical = e.kind >= 3, duration = medical ? 0.72 : 0.25;
          const tint = medical ? ['#a4ffe9', '#d2fc60', '#db98ff'][e.kind - 3] : e.kind === 2 ? '#ffb55e' : e.kind ? '#5ee6a0' : '#9be7ff';
          trans.push({ kind: medical ? 'dose' : 'link', effect: e.kind, x0: e.x0, y0: e.y0, x1: e.x1, y1: e.y1,
            c: col(tint), t: duration, max: duration });
          break;
        }
        case 14: U.sys(e.s); U.announce(e.s, ''); break;
        case 15: F.text(e.x, e.y, e.s, e.kind ? col('#ffd24a') : WHITE, 20); break;
        case 16:
          if (U.cfg.mode !== 'sandbox') {
            U.announce('ВОЛНА ' + e.wave, U.STAGES[e.stage] + (e.boss ? ' · преподаватель!' : ''));
            au.play('wave', 1);
          }
          break;
        case 17: { const ed = U.defs.et[e.type]; U.announce(ed ? ed[2].toUpperCase() : 'ПРЕПОДАВАТЕЛЬ', 'Преподаватель вышел на арену'); au.play('boss', 1); F.shake = Math.max(F.shake, 10); break; }
        case 18: { const be = W.enemies.get(e.id); const ed = be ? U.defs.et[be.type] : null; U.sys((ed ? ed[2] : 'Преподаватель') + ': ' + e.s); break; }
        case 19: { const ed = U.defs.et[e.type]; if (ed?.[1] === 'shizik') quiz = null; U.announce((ed ? ed[2].toUpperCase() : 'ПРЕПОДАВАТЕЛЬ') + ' СДАН!', 'Можно выдохнуть'); F.burst(e.x, e.y, 90, col('#ffe066'), 460, 26, 0.9); au.play('win', 0.8); break; }
        case 20: au.play('project', 1); break;
        case 21: au.play('win', 1); break;
        case 22: au.play('lose', 1); break;
        case 23: U.announce('ПРИГОТОВЬСЯ', 'Сессия начинается'); break;
        case 24: U.announce('ПЕРЕРЫВ', 'Магазин, улучшения, подготовка'); break;
        case 25: {
          const c = col(e.kind ? '#ec4899' : '#facc15');
          F.burst(e.x, e.y, 10, c, 200, 14, 0.35);
          F.ring(e.x, e.y, 12, 44, 0.24, c, 4);
          break;
        }
        case 26: au.play('hurt', 0.4 * vol(0, 0)); break;
        case 27: F.ring(e.x, e.y, e.r * 0.3, e.r, 0.5, col('#ffd24a'), 6); au.play('warn', 0.5 * vol(e.x, e.y)); break;
        case 28: quiz = { x: e.x, y: e.y, r: e.r, q: e.q, ans: e.ans, off: e.off, t: 3.3 }; break;
        case 29: {
          const c = pcol(e.id);
          const cls = U.defs?.cls[W.players.get(e.id)?.cls]?.[0];
          F.ring(e.x0, e.y0, cls === 'patcher' ? 50 : 6, cls === 'patcher' ? 8 : 50, 0.36, c, 5);
          F.ring(e.x1, e.y1, 6, 70, 0.42, c, 6, true, 'softRing');
          if (cls === 'orchestrator') {
            trans.push({ kind: 'link', x0: e.x0, y0: e.y0, x1: e.x1, y1: e.y1, c, t: 0.31, max: 0.31 });
          } else if (cls === 'autocomplete' || cls === 'patcher') {
            const kind = cls === 'patcher' ? 'rollback' : 'skip';
            trans.push({ kind, x0: e.x0, y0: e.y0, x1: e.x1, y1: e.y1, c, t: 0.42, max: 0.42 });
          }
          if (e.id === N.me) W.predReset(e.x1, e.y1);
          au.play('dash', e.id === N.me ? 1 : 0.4);
          break;
        }
        case 30: if (e.id === N.me) au.play('pick', 1); break;
        case 31: if (e.id === N.me) au.play('pick', 0.8); break;
        case 32: U.sys(U.pname(e.a) + ' передаёт ' + e.n + ' ресурсов игроку ' + U.pname(e.b)); break;
        case 33: if (e.id === N.me) au.play('shoot', 1); break;
        case 34: U.chat(e.id, e.s); break;
        case 35: trans.push({ kind: 'ping', x: e.x, y: e.y, c: pcol(e.id), s: 'ПОМОГИ! ' + U.pname(e.id), t: 4, max: 4 }); au.play('ping', 1); if (e.id !== N.me) U.sys(U.pname(e.id) + ' зовёт на помощь!'); break;
        case 36: U.ready[e.id] = !!e.v; U.sys(U.pname(e.id) + (e.v ? ' готов' : ' не готов')); break;
        case 37: {
          const p = W.players.get(e.id);
          if (!p) break;
          p.upgradeFx = { theme: e.theme, rarity: e.rarity, until: now + (e.rarity === 4 ? 1100 : 650) };
          break;
        }
        default: break;
      }
    }
    if (trans.length > 64) trans.splice(0, trans.length - 64);
  };

  // ------------------------------------------------------------------ отрисовка
  function arcLine(x, y, r, a0, a1, c, a) {
    const n = Math.max(4, Math.ceil((a1 - a0) / 0.2));
    let px = x + Math.cos(a0) * r, py = y + Math.sin(a0) * r;
    for (let j = 1; j <= n; j++) {
      const an = a0 + (a1 - a0) * j / n, qx = x + Math.cos(an) * r, qy = y + Math.sin(an) * r;
      R.line(px, py, qx, qy, 5, c, a);
      px = qx; py = qy;
    }
  }

  function drawZones(extra, hostile) {
    const S = A.sprites, cam = G.cam;
    const zs = W.zones.filter(z => {
      if ((z.team === 1) !== hostile) return false;
      const extent = z.shape === 3 ? Math.hypot(z.r, z.w / 2) : Math.max(z.r, Math.hypot(z.w / 2, z.h / 2));
      return z.x + extent >= cam.x && z.y + extent >= cam.y &&
        z.x - extent <= cam.x + cam.vw && z.y - extent <= cam.y + cam.vh;
    });
    const fillScale = Math.min(1, 7 / Math.max(1, zs.length));
    const edgeScale = Math.max(hostile ? 0.42 : 0, Math.min(1, 24 / Math.max(1, zs.length)));
    let iconsLeft = 5;
    for (const z of zs) {
      const pr = Math.max(0, Math.min(1, (z.t + extra) / z.delay));
      const impact = z.state === 1, cancelled = z.state === 2;
      if (z.state && pr >= 1) continue;
      const c = col(cancelled ? '#98a3b8' : hostile ? (impact ? '#ffc095' : '#ff4775') : (impact ? '#d5ffdc' : '#5ee6a0'));
      const a = (cancelled ? 0.06 * (1 - pr) : impact ? 0.7 * (1 - pr) : (hostile ? 0.13 : 0.07) + 0.19 * pr) * fillScale;
      const urgency = hostile && pr >= 0.75 ? 0.93 + 0.07 * Math.sin(pr * 48) : 0.68 + 0.18 * pr;
      const edge = (cancelled ? 0.42 * (1 - pr) : impact ? 1 - pr : urgency) * edgeScale;
      if (z.shape === 0) {
        R.spr(impact ? S.disc : S.zone, z.x, z.y, z.r * 2, z.r * 2, 0, c, a, 0);
        if (!z.state) R.spr(S.disc, z.x, z.y, z.r * 2 * pr, z.r * 2 * pr, 0, c, 0.14 * fillScale, 0);
        R.spr(S.auraEdge, z.x, z.y, z.r * 2, z.r * 2, 0, c, edge, 0);
      } else if (z.shape === 1) {
        R.spr(S.white, z.x, z.y, z.w, z.h, z.ang, c, a, 0);
        const ca = Math.cos(z.ang), sa = Math.sin(z.ang), hw = z.w / 2, hh = z.h / 2;
        const ux = ca * hw, uy = sa * hw, vx = -sa * hh, vy = ca * hh;
        R.line(z.x - ux - vx, z.y - uy - vy, z.x + ux - vx, z.y + uy - vy, 5, c, edge);
        R.line(z.x + ux - vx, z.y + uy - vy, z.x + ux + vx, z.y + uy + vy, 5, c, edge);
        R.line(z.x + ux + vx, z.y + uy + vy, z.x - ux + vx, z.y - uy + vy, 5, c, edge);
        R.line(z.x - ux + vx, z.y - uy + vy, z.x - ux - vx, z.y - uy - vy, 5, c, edge);
      } else if (z.shape === 2) {
        R.sector(z.x, z.y, z.r, z.ang, z.arc, c, a);
        arcLine(z.x, z.y, z.r, z.ang - z.arc / 2, z.ang + z.arc / 2, c, edge);
        R.line(z.x, z.y, z.x + Math.cos(z.ang - z.arc / 2) * z.r, z.y + Math.sin(z.ang - z.arc / 2) * z.r, 5, c, edge);
        R.line(z.x, z.y, z.x + Math.cos(z.ang + z.arc / 2) * z.r, z.y + Math.sin(z.ang + z.arc / 2) * z.r, 5, c, edge);
      } else {
        const ca = Math.cos(z.ang), sa = Math.sin(z.ang);
        R.spr(S.white, z.x + ca * z.r * 0.5, z.y + sa * z.r * 0.5, z.r, z.w, z.ang, c, a, 0);
        const dx = -sa * z.w / 2, dy = ca * z.w / 2;
        R.line(z.x + dx, z.y + dy, z.x + ca * z.r + dx, z.y + sa * z.r + dy, 4, c, edge);
        R.line(z.x - dx, z.y - dy, z.x + ca * z.r - dx, z.y + sa * z.r - dy, 4, c, edge);
        R.line(z.x + dx, z.y + dy, z.x - dx, z.y - dy, 4, c, edge);
        R.line(z.x + ca * z.r + dx, z.y + sa * z.r + dy, z.x + ca * z.r - dx, z.y + sa * z.r - dy, 4, c, edge);
      }
      if (hostile && !z.state && z.r >= 90 && pr > 0.75 && iconsLeft > 0) {
        R.spr(S.warn, z.x, z.y, 22, 22, 0, WHITE, 0.9, 0);
        iconsLeft--;
      }
    }
  }

  function drawAreas(now, hostile) {
    const S = A.sprites, cam = G.cam;
    const areas = W.areas.filter(a => (a.team === 1) === hostile && a.x + a.r >= cam.x && a.y + a.r >= cam.y &&
      a.x - a.r <= cam.x + cam.vw && a.y - a.r <= cam.y + cam.vh);
    const fill = Math.min(1, 6 / Math.max(1, areas.length));
    const edge = Math.min(1, 22 / Math.max(1, areas.length));
    for (const a of areas) {
      const name = U.ak[a.kind] || '';
      if (name === 'probability_hint') {
        R.spr(S.ring, a.x, a.y, a.r * 2, a.r * 2, 0, col('#dbbdff'), 0.64 * edge, 0);
        continue;
      }
      if (name === 'singularity') {
        const tint = col('#65f3dc'), fade = Math.min(1, a.a * 3);
        R.spr(S.glow, a.x, a.y, a.r * 1.8, a.r * 1.8, 0, col('#166c77'), 0.55 * fade * fill, 0);
        R.spr(S.auraEdge, a.x, a.y, a.r * 2, a.r * 2, 0, tint, 0.76 * fade * edge, 0);
        for (let i = 0; i < 3; i++) {
          const progress = 1 - ((now * 0.0014 + i / 3) % 1);
          const radius = a.r * progress;
          const angle = -(now * 0.003 + i * TAU / 3);
          const px = a.x + Math.cos(angle) * radius, py = a.y + Math.sin(angle) * radius;
          R.spr(S.glow, px, py, 22, 22, 0, tint, 0.72 * fade * progress * fill, 0);
        }
        continue;
      }
      if (name === 'cp_thermal') {
        const tint = col('#ff8c43');
        R.spr(S.glow, a.x, a.y, a.r * 2.6, a.r * 2.6, 0, tint, a.a * 0.83 * fill, 0);
        for (let i = 0; i < 3; i++) {
          const progress = (now * 0.003 + i / 3) % 1;
          const angle = now * 0.003 + i * TAU / 3;
          arcLine(a.x, a.y, a.r * (0.25 + 0.75 * progress), angle, angle + 1.25, tint, (1 - progress) * edge);
        }
        continue;
      }
      const aerosol = name === 'aerosol' || name === 'toxic_aerosol' || name === 'drug';
      const c = col(name === 'aerosol' ? '#b7fff1' : name === 'toxic_aerosol' ? '#d4f373' :
        AREAD[name] || (a.team === 1 ? '#ff3d6e' : '#5ee6a0'));
      const al = (0.16 + 0.1 * Math.sin(now * 0.006 + a.id)) * (0.4 + 0.6 * a.a);
      R.spr(aerosol && S.toxin ? S.toxin : S.zone, a.x, a.y, a.r * 2, a.r * 2,
        aerosol ? now * (name === 'toxic_aerosol' ? -0.0014 : 0.0007) : 0, c, al * fill, 0);
      R.spr(S.auraEdge, a.x, a.y, a.r * 2, a.r * 2, 0, c, 0.56 * a.a * edge, 0);
    }
  }

  function drawDevs(now) {
    const S = A.sprites;
    for (const d of W.devs) {
      const r = d.kind === 0 ? 70 : 46;
      if (d.fl & 1) continue;
      const s = d.kind === 0 ? S.dev : S['aux' + d.kind];
      R.spr(S.glow, d.x, d.y, r * 3.5, r * 3.5, 0, col(d.kind ? '#22d3ee' : '#5579ff'), 0.26, 0);
      if (s) R.spr(s, d.x, d.y, r * 2, r * 2, 0, WHITE, 1, d.fl & 2 ? 0.6 : 0);
      if (d.sh > 0) R.spr(S.shield || S.ring, d.x, d.y, r * 2 + 22 + Math.sin(now * 0.005) * 3, r * 2 + 22, 0, col('#9be7ff'), 0.85, 0);
      const w = r * 1.6, f = Math.max(0, d.hp / d.mh);
      R.rect(d.x - w / 2, d.y - r - 22, w, 7, col('#10131c'), 0.85);
      R.rect(d.x - w / 2, d.y - r - 22, w * f, 7, col('#4fa3ff'), 1);
    }
  }

  function drawStructs(now) {
    const S = A.sprites;
    for (const s of W.structs.values()) {
      W.ipos(s, G.rt, tmp);
      const r = ST_R[s.kind] || 20, sp = S['st' + s.kind];
      if (!sp) continue;
      R.spr(S.shadow, tmp.x, tmp.y + r * 0.8, r * 2.2, r * 0.9, 0, WHITE, 0.7, 0);
      if (s.boost > 0) {
        const grow = 0.5 + 0.5 * Math.sin(now * 0.014 + s.id * 0.45);
        const diameter = r * (3.4 + grow * 1.2);
        R.spr(S.glow, tmp.x, tmp.y, diameter * 1.28, diameter * 1.28, 0, col('#fb438f'), s.boost * 0.82, 0);
        R.spr(S.softRing || S.ring, tmp.x, tmp.y, diameter, diameter, 0, col('#ffd6eb'), s.boost * (1 - 0.4 * grow), 0);
      }
      if (s.heat > 0) {
        const tint = col(s.heat < 0.4 ? '#ff9d59' : '#ffe08a'), radius = r * 1.7;
        R.spr(S.glow, tmp.x, tmp.y, 5 * r, 5 * r, 0, tint, 0.18 + s.heat * 0.55, 0);
        for (let j = 0; j < 3; j++) {
          const angle = j * TAU / 3 + now * (0.001 + 0.004 * s.heat);
          arcLine(tmp.x, tmp.y, radius, angle, angle + 0.22 + 1.45 * s.heat, tint, 0.38 + 0.62 * s.heat);
          const spark = 13 + 19 * s.heat;
          R.spr(S.glow, tmp.x + radius * Math.cos(angle), tmp.y + radius * Math.sin(angle), spark, spark, angle, tint, 0.52 + s.heat * 0.48, 0);
        }
      }
      R.spr(sp, tmp.x, tmp.y, r * 2.2, r * 2.2, 0, WHITE, s.fl & 2 ? 0.7 : 1, s.fl & 1 ? 0.7 : 0);
      const barrel = S['barrel' + s.kind];
      if (barrel) R.spr(barrel, tmp.x, tmp.y, r * 2.2, r * 2.2, s.ang, WHITE, s.fl & 2 ? 0.7 : 1, 0);
      if (s.lvl) for (let j = 0; j < Math.min(5, s.lvl); j++) R.rect(tmp.x - r + j * 7, tmp.y + r + 3, 5, 4, col('#ffd24a'), 1);
      if (s.fl & 8) R.spr(S.shield || S.ring, tmp.x, tmp.y, r * 2.9, r * 2.9, 0, col('#f5bf69'), 0.95, 0);
      if (s.hpf < 0.99) { R.rect(tmp.x - r, tmp.y - r - 9, r * 2, 4, col('#10131c'), 0.85); R.rect(tmp.x - r, tmp.y - r - 9, r * 2 * s.hpf, 4, col('#5ee6a0'), 1); }
    }
  }

  function drawClassSelection() {
    const p = W.players.get(N.me);
    if (!p?.modes || p.fl & 7 || U.modal() || G.input.chat) return;
    const bounds = $('c').getBoundingClientRect(), mouse = G.input.mouse;
    if (mouse.x < bounds.left || mouse.x > bounds.right || mouse.y < bounds.top || mouse.y > bounds.bottom) return;
    const [ax, ay] = G.input.cursor();
    const cls = U.defs.cls[p.cls][0], S = A.sprites;
    if (cls === 'deployer') {
      const own = Array.from(W.structs.values()).filter(s => s.owner === p.id && !(s.fl & 2)).sort((a, b) => a.id - b.id);
      const excess = Math.max(0, own.length - p.limit + 1);
      const temporary = excess && (p.modes & 256);
      const kind = temporary ? 0 : p.mode;
      const victims = temporary ? [] : own.slice(0, excess);
      const r = ST_R[kind];
      W.playerPosition(p, G.rt, tmp);
      const inRange = Math.hypot(ax - tmp.x, ay - tmp.y) <= U.defs.build.range;
      const valid = inRange && p.h0 > 0 && W.freeCircle(ax, ay, r + 6) && !Array.from(W.structs.values()).some(s =>
        !victims.includes(s) && Math.hypot(s.x - ax, s.y - ay) < p.spacing);
      const tint = col(valid ? '#f472b6' : '#ff526e');
      R.spr(S['st' + kind], ax, ay, r * 2.2, r * 2.2, 0, tint, 0.62, 0);
      R.spr(S.ring, ax, ay, r * 3, r * 3, 0, tint, 0.95, 0);
      if (valid) for (const s of victims) {
        R.spr(S.ring, s.x, s.y, ST_R[s.kind] * 3.4, ST_R[s.kind] * 3.4, 0, col('#ffb15e'), 0.9, 0);
      }
      const hovered = own.filter(s => Math.hypot(s.x - ax, s.y - ay) <= ST_R[s.kind] + 10)
        .sort((a, b) => Math.hypot(a.x - ax, a.y - ay) - Math.hypot(b.x - ax, b.y - ay) || a.id - b.id)[0];
      if (hovered) R.spr(S.ring, hovered.x, hovered.y, ST_R[hovered.kind] * 4, ST_R[hovered.kind] * 4, 0, col('#aceeff'), 1, 0);
      const lost = (hovered?.lvl ?? 0) || (valid && victims.find(s => s.lvl)?.lvl) || 0;
      U.controlHint = lost ? 'При удалении теряется ур. ' + lost : '';
    } else {
      const radius = a => a.fl & 1 ? 24 : 14;
      if (p.mode === 3) {
        const ally = Array.from(W.players.values())
          .filter(q => q !== p && !(q.fl & 7) && Math.hypot(q.x - p.x, q.y - p.y) <= p.spacing &&
            Math.hypot(q.x - ax, q.y - ay) <= 64)
          .sort((a, b) => Math.hypot(a.x - ax, a.y - ay) - Math.hypot(b.x - ax, b.y - ay) || a.id - b.id)[0];
        if (ally) {
          W.playerPosition(ally, G.rt, tmp);
          R.spr(S.ring, tmp.x, tmp.y, 74, 74, 0, col('#ffd24a'), 0.9, 0);
          U.controlHint = U.lobby.find(q => q.id === ally.id)?.name || 'Союзник выбран';
        } else U.controlHint = 'Наведи на союзника';
      }
      const agent = Array.from(W.agents.values()).filter(a => a.owner === p.id &&
        Math.hypot(ax - a.x, ay - a.y) <= radius(a) + 18 && Math.hypot(a.x - p.x, a.y - p.y) <= p.spacing)
        .sort((a, b) => Math.hypot(a.x - ax, a.y - ay) - Math.hypot(b.x - ax, b.y - ay) || a.id - b.id)[0];
      if (agent) {
        W.ipos(agent, G.rt, tmp);
        const d = radius(agent) * 3.8;
        R.spr(S.ring, tmp.x, tmp.y, d, d, 0, col('#ffd24a'), 1, 0);
      }
    }
  }

  function drawEnemies(now, x0, y0, x1, y1) {
    const S = A.sprites;
    for (const e of W.enemies.values()) {
      W.ipos(e, G.rt, tmp);
      const r = e.r;
      if (tmp.x < x0 - r || tmp.x > x1 + r || tmp.y < y0 - r || tmp.y > y1 + r) continue;
      const s = S['et' + e.type];
      if (!s) continue;
      const boss = e.fl & 2, elite = e.fl & 1, ghost = e.fl & 8, d = r * 2;
      const motion = F.q > 0.34 ? Math.sin(now * (boss ? 0.004 : 0.010) + e.id * 1.71) : 0;
      const appear = Math.min(1, Math.max(0, (G.rt - e.born) * 6));
      const pulse = e.attack * e.attack;
      const body = d * (0.65 + appear * 0.35);
      const sx = body * (1 + motion * 0.075 + pulse * 0.16);
      const sy = body * (1 - motion * 0.05 - pulse * 0.11);
      if (!ghost) R.spr(S.shadow, tmp.x, tmp.y + r * 0.75, d * 0.95, d * 0.38, 0, WHITE, 0.75, 0);
      let c = WHITE, fl = e.fl & 32 ? 0.85 : 0;
      if (e.sb & 16) c = col('#d8b4fe'); else if (e.sb & 1) c = col('#ffb070'); else if (e.sb & 2) c = col('#a8e08a');
      else if (e.sb & 8) c = col('#9be7ff'); else if (e.sb & 4) c = col('#9fb8ff');
      if (elite) R.spr(S.ring, tmp.x, tmp.y, d * 1.22, d * 1.22, 0, col('#ffd24a'), 0.9, 0);
      if (e.fl & 128) R.spr(S.ring, tmp.x, tmp.y, d * 1.35, d * 1.35, 0, col('#9be7ff'), 0.8, 0);
      if ((e.fl & 64) && ((now >> 5) & 1)) fl = 0.75;
      if ((e.fl & 64) && U.defs.et[e.type]?.[1] === 'textbook') {
        const tint = col('#ffb961');
        const length = r * 4.4;
        R.sector(tmp.x, tmp.y, length, e.ang, 0.31, tint, 0.24);
        arcLine(tmp.x, tmp.y, length, e.ang - 0.155, e.ang + 0.155, tint, 0.9);
        const x = tmp.x + Math.cos(e.ang) * r * 1.05, y = tmp.y + Math.sin(e.ang) * r * 1.05;
        R.spr(S.glow, x, y, d * 1.6, d * 1.6, 0, tint, 0.75, 0);
      }
      if (pulse > 0.04) {
        const off = boss ? 0 : r * (0.65 + pulse * 0.35);
        const x = tmp.x + Math.cos(e.ang) * off, y = tmp.y + Math.sin(e.ang) * off;
        R.spr(S.hit_flash || S.glow, x, y, d * (boss ? 1.72 : 0.95), d * (boss ? 1.72 : 0.95),
          0, col('#ff6882'), 0.55 * pulse, 0);
      }
      if (F.q > 0.42 && !boss && (e.sb & 3)) {
        R.spr(S.glow, tmp.x, tmp.y, d * 1.8, d * 1.8, 0, c, 0.29, 0);
      }
      const facing = U.defs.et[e.type]?.[8];
      const flip = facing === 'left' ? -e.facing : facing === 'right' ? e.facing : 1;
      R.spr(s, tmp.x, tmp.y, sx * flip, sy, facing === 'velocity' ? e.ang : 0, c, (ghost ? 0.52 : 1) * (0.45 + appear * 0.55), fl);
      if (!boss && e.hpf < 0.995) {
        R.rect(tmp.x - r, tmp.y - r - 9, d, 4, col('#10131c'), 0.8);
        R.rect(tmp.x - r, tmp.y - r - 9, d * e.hpf, 4, col('#ff5c7a'), 1);
      }
      if (e.resonance) {
        const strength = e.resonance / (e.resonance + 3);
        const frequency = 0.006 + strength * 0.014;
        const count = Math.min(F.q > 0.4 ? 4 : 2, e.resonance);
        for (let i = 0; i < count; i++) {
          const progress = (now * frequency + i / count + e.id * 0.09) % 1;
          const size = d * (1.17 + progress * (0.32 + strength * 0.52));
          R.spr(S.softRing || S.ring, tmp.x, tmp.y, size, size, 0, col(i % 2 ? '#c1ffe9' : '#2dd4bf'),
            (0.28 + strength * 0.72) * (1 - progress * 0.64), 0);
        }
      }
    }
  }

  function drawAgents(now) {
    const S = A.sprites;
    for (const a of W.agents.values()) {
      W.ipos(a, G.rt, tmp);
      let spec = 4;
      for (const sp of AG_SPEC) if (a.kind & sp) { spec = sp; break; }
      const owner = W.players.get(a.owner);
      const cls = owner && U.defs?.cls[owner.cls]?.[0];
      const s = (cls === 'autocomplete' ? S.autoDrone : cls === 'deployer' ? S.repairDrone
        : a.fl & 1 ? S.superAgent : S.agent) || S['ag' + spec];
      if (!s) continue;
      const d = a.fl & 1 ? 34 : 24;
      if (a.fl & 8) {
        R.spr(S.glow, tmp.x, tmp.y, d * 2.8, d * 2.8, 0, col('#78ccff'), 0.85, 0);
        R.spr(S.ring, tmp.x, tmp.y, d * 1.52, d * 1.52, 0, col('#d0f0ff'), 0.79, 0);
      }
      if (cls === 'orchestrator' && (a.fl & 1)) {
        R.spr(S.glow, tmp.x, tmp.y, d * 2.85, d * 2.85, 0, col('#ffc83a'), 0.66, 0);
        for (let i = 0; i < 3; i++) {
          const angle = now * 0.004 + i * TAU / 3;
          const px = tmp.x + Math.cos(angle) * d * 0.74, py = tmp.y + Math.sin(angle) * d * 0.74;
          R.spr(S.glow, px, py, 18, 18, 0, col('#fff3bc'), 0.86, 0);
        }
      }
      R.spr(S.shadow, tmp.x, tmp.y + 9, d, d * 0.4, 0, WHITE, 0.6, 0);
      R.spr(s, tmp.x, tmp.y, d, d, 0, WHITE, 1, a.fl & 2 ? 0.8 : 0);
      if (cls === 'orchestrator' && S['ag' + spec] && s !== S['ag' + spec]) {
        R.spr(S['ag' + spec], tmp.x, tmp.y, d * 0.44, d * 0.44, 0, WHITE, 0.9, 0);
        for (let i = 0; i < AG_SUPPORT.length; i++) {
          const module = AG_SUPPORT[i];
          if (a.kind & module && module !== spec && S['ag' + module]) {
            R.spr(S['ag' + module], tmp.x + (i - 1) * d * 0.44, tmp.y + d * 0.55,
              d * 0.36, d * 0.36, 0, WHITE, 0.94, 0);
          }
        }
      }
    }
  }

  function drawPlayers(now, x0, y0, x1, y1) {
    const S = A.sprites, me = N.me;
    for (const p of W.players.values()) {
      W.playerPosition(p, G.rt, tmp);
      const x = tmp.x, y = tmp.y;
      if (x < x0 - 60 || x > x1 + 60 || y < y0 - 60 || y > y1 + 60) continue;
      const s = S['pl' + p.cls];
      if (!s) continue;
      const off = p.fl & 4, down = p.fl & 1, dead = p.fl & 2;
      const cls = U.defs?.cls[p.cls]?.[0];
      const cursor = p.id === me && !(p.fl & 7) ? G.input.cursor() : null;
      const aim = W.attachedBeams.get(p.id) ?? (cursor ? Math.atan2(cursor[1] - y, cursor[0] - x) : p.aim);
      const ca = Math.cos(aim), sa = Math.sin(aim);
      const paint = pcol(p.id), pulse = (off || dead || down) ? 0 : p.attack * p.attack;
      const channel = !off && !dead && !down && (p.fl & 8) && CHANNELS.has(cls);
      const sway = Math.sin(now * (Math.abs(p.vx) + Math.abs(p.vy) > 10 ? 0.026 : 0.005) + p.id);
      const opacity = off ? 0.35 : dead ? 0.3 : down ? 0.64 : 1;
      if (!off) R.spr(S.shadow, x, y + 14, 32, 12, 0, WHITE, 0.7, 0);
      if (cls === 'spammer' && p.fl & 16) {
        const heading = Math.atan2(p.vy, p.vx);
        R.spr(S.line, x - Math.cos(heading) * 29, y - Math.sin(heading) * 29,
          70, 29, heading, col('#ff526e'), 0.74, 0);
      }
      if (!off && !dead) R.spr(S.glow, x, y, 78 + 16 * pulse, 78 + 16 * pulse, 0, paint,
        (p.id === me ? 0.48 : 0.24) + 0.28 * pulse + (channel ? 0.07 * (1 + sway) : 0), 0);
      if (p.id === me) R.spr(S.ring, x, y, 46, 46, 0, col('#ffffff'), 0.55, 0);
      if (p.bar > 0) R.spr(S.shield || S.ring, x, y, 56 + Math.sin(now * 0.008) * 2, 56, 0, col('#9be7ff'), 0.85, 0);
      const size = 40 + sway * 1.6 + pulse * 4;
      R.spr(s, x, y, down || dead ? 44 : size, down || dead ? 22 : size, down || dead ? aim + 0.5 : sway * 0.09,
        WHITE, opacity, p.fl & 32 ? 0.6 : 0);
      const weapon = S['wp' + p.cls];
      if (weapon && !dead) {
        const recoil = W.attachedBeams.has(p.id) ? 0 : pulse * 5;
        R.spr(weapon, x - ca * recoil, y - sa * recoil, 60, 60, aim, WHITE, opacity, 0);
      } else if (!down && !dead && !CHANNELS.has(cls)) {
        R.line(x + ca * 16, y + sa * 16, x + ca * 30, y + sa * 30, 7, col('#e8eef7'), off ? 0.35 : 0.95);
      }
      if (pulse > 0.03) {
        const distance = weapon ? 26 : 0;
        R.spr(S.hit_flash || S.glow, x + ca * distance, y + sa * distance, 36 + 13 * pulse, 36 + 13 * pulse, aim,
          paint, 0.86 * pulse, 0);
      }
      if (p.upgradeFx && p.upgradeFx.until > now) {
        const {until, rarity, theme} = p.upgradeFx;
        const fade = Math.min(1, (until - now) / (rarity === 4 ? 1100 : 650));
        const d = 45 + (1 - fade) * (rarity === 4 ? 130 : 82);
        R.spr(S[UPGRADE_ART[theme]] || S.glow, x, y, d, d, now * 0.004, paint, fade * 0.75, 0);
        R.spr(S.softRing || S.ring, x, y, d * 1.16, d * 1.16, 0, col(UPGRADE_GLOW[rarity]), fade * 0.84, 0);
      }
      if (down) {
        R.spr(S.ring, x, y, 54, 54, 0, col('#ff5c7a'), 0.9, 0);
        const rr = 30, a0 = -Math.PI / 2;
        arcLine(x, y, rr, a0, a0 + TAU * (p.rev / 255), col('#5ee6a0'), 1);
      }
      const nm = S['nm' + p.id] || A.text('nm' + p.id, U.pname(p.id), 13, '#fff');
      R.spr(nm, x, y - 30, nm.w, nm.h, 0, WHITE, off ? 0.4 : 0.95, 0);
      if (!(p.fl & 6)) {
        const w = 40, f = Math.max(0, Math.min(1, p.hp / (p.mh || 1)));
        R.rect(x - w / 2, y + 24, w, 5, col('#10131c'), 0.8);
        R.rect(x - w / 2, y + 24, w * f, 5, col(f > 0.5 ? '#5ee6a0' : f > 0.25 ? '#ffd166' : '#ff5c7a'), 1);
      }
    }
  }

  function drawMarks(now) {
    const S = A.sprites, mk = W.marks;
    const orbitLinks = new Map();
    for (let i = 0; i < mk.length; i++) {
      const m = mk[i], name = U.ak[m.kind] || '', c = pcol(m.owner);
      W.markPosition(m, name, G.rt, tmp);
      const {x, y} = tmp;
      const alpha = m.a * (m.owner === N.me ? 1 : F.set.ally);
      if (name === 'aura') {
        const size = m.r * 2;
        R.spr(S.zone, x, y, size, size, 0, c, 0.12 * alpha, 0);
        if (S.softRing) R.spr(S.softRing, x, y, size / 0.78, size / 0.78, 0, c, (0.32 + Math.sin(now * 0.004) * 0.05) * alpha, 0);
        R.spr(S.auraEdge, x, y, size, size, 0, c, 0.94 * alpha, 0);
      } else if (name === 'aura_core') {
        const size = m.r * 2;
        const glow = 0.76 + Math.sin(now * 0.009) * 0.14;
        R.spr(S.glow, x, y, size * 1.55, size * 1.55, 0, col('#bb6bff'), glow * alpha, 0);
        R.spr(S.disc, x, y, size, size, 0, col('#aa55ff'), 0.28 * alpha, 0);
        R.spr(S.auraEdge, x, y, size, size, 0, col('#ebccff'), alpha, 0);
      } else if (name === 'aura_expand' || name === 'aura_overflow') {
        const active = name === 'aura_overflow';
        const strength = active ? Math.min(1, m.a * 5) : 0.68;
        const opacity = m.owner === N.me ? 1 : F.set.ally;
        const size = m.r * 2, tint = col(active ? '#e5afff' : '#b66cf8');
        R.spr(S.softRing || S.ring, x, y, size * 1.29, size * 1.29, 0, tint, strength * opacity * 0.7, 0);
        R.spr(S.auraEdge, x, y, size, size, 0, tint, strength * opacity, 0);
        if (active) for (let pulse = 0; pulse < 2; pulse++) {
          const progress = (now * 0.0025 + pulse / 2) % 1;
          const wave = size * (0.25 + 0.75 * progress);
          R.spr(S.softRing || S.ring, x, y, wave, wave, 0, col('#a855f7'), (1 - progress) * strength * opacity, 0);
        }
      } else if (name === 'aura_cleanse' || name === 'pusher_reverse') {
        const size = m.r * 2, reverse = name === 'pusher_reverse';
        const tint = col(reverse ? '#9dfff3' : '#e5c7ff');
        const wave = size * (reverse ? 0.46 + m.a * 0.54 : 1 - m.a * 0.72);
        R.spr(S.softRing || S.ring, x, y, wave, wave, 0, tint, 0.95 * alpha, 0);
        R.spr(S.auraEdge, x, y, size, size, 0, tint, 0.64 * alpha, 0);
      } else if (name === 'compiler_charge' || name === 'compiler_charge_opt' || name === 'compiler_saved') {
        const optimized = name === 'compiler_charge_opt', saved = name === 'compiler_saved';
        const tint = col(optimized ? '#fff1aa' : saved ? '#ffc266' : '#ff824b');
        const radius = m.r * (0.36 + m.a * 0.64);
        R.spr(S.glow, x, y, radius * 3, radius * 3, 0, tint, alpha, 0);
        const angle = now * (saved ? -0.003 : 0.009);
        arcLine(x, y, radius, angle, angle + TAU * m.a, tint, alpha);
        if (optimized) {
          R.spr(S.hit_flash || S.glow, x, y, radius * 2.1, radius * 2.1, -angle, WHITE, alpha * 0.86, 0);
        }
      } else if (name === 'compiler_kinetic' || name === 'compiler_freeflow') {
        const kinetic = name === 'compiler_kinetic';
        const tint = col(kinetic ? '#fff17f' : '#ff985f');
        for (let i = 0; i < 2; i++) {
          const a0 = now * (kinetic ? 0.014 : -0.003) + Math.PI * i;
          arcLine(x, y, m.r, a0, a0 + (kinetic ? 0.64 : 1.62), tint, alpha * 0.88);
        }
      } else if (name === 'compiler_unbound' || name === 'patcher_experiment') {
        const lab = name === 'patcher_experiment', size = m.r * 2;
        const tint = col(lab ? '#a2ff77' : '#ffae62');
        const phase = now * (lab ? -0.003 : 0.007);
        const visibility = lab ? (m.owner === N.me ? 1 : F.set.ally) : alpha;
        R.spr(S.glow, x, y, size * 1.8, size * 1.8, 0, tint, 0.52 * visibility, 0);
        R.spr(S.auraEdge, x, y, size, size, 0, tint, 0.72 * visibility, 0);
        if (lab) arcLine(x, y, m.r * 1.16, -Math.PI / 2, -Math.PI / 2 + TAU * m.a, col('#e4ffb9'), visibility);
        for (let i = 0; i < (lab ? 3 : 2); i++) {
          const angle = phase + i * TAU / (lab ? 3 : 2);
          R.spr(S.glow, x + Math.cos(angle) * m.r, y + Math.sin(angle) * m.r, 29, 29, 0, tint, visibility, 0);
        }
      } else if (name === 'patcher_evolution' || name === 'patcher_compatibility') {
        const evolution = name === 'patcher_evolution';
        const count = evolution ? 3 : Math.round((m.r - 24) / 3);
        for (let i = 0; i < count; i++) {
          const phase = now * (evolution ? 0.0035 : -0.002) + i * TAU / count;
          const px = x + Math.cos(phase) * m.r, py = y + Math.sin(phase) * m.r * 0.73;
          const tint = col(evolution ? '#75ffd0' : MEDICAL_COLORS[i % MEDICAL_COLORS.length]);
          if (evolution) R.line(px - 12, py + 7, px, py - 4, 3, tint, 0.82 * alpha, true);
          else R.spr(S.disc, px, py, 8, 8, phase, tint, alpha, 0);
        }
      } else if (name === 'deployer_rebuild') {
        const tint = col('#f589c4'), scale = m.r * 2;
        const a = m.owner === N.me ? 1 : F.set.ally;
        R.spr(S.softRing || S.ring, x, y, scale, scale, now * 0.001, tint, a * 0.45, 0);
        for (let i = 0; i < 4; i++) {
          const angle = Math.PI / 4 + i * TAU / 4;
          const px = x + Math.cos(angle) * m.r, py = y + Math.sin(angle) * m.r;
          R.spr(S.glow, px, py, 18, 18, angle, tint, a * (0.25 + 0.6 * m.a), 0);
        }
        arcLine(x, y, m.r, -Math.PI / 2, -Math.PI / 2 + TAU * m.a, col('#ffd7ea'), a);
      } else if (name === 'deployer_reserve') {
        const tint = col('#ffb6e0');
        R.spr(S.shield || S.ring, x, y, m.r * 2, m.r * 2, now * 0.0012, tint, alpha * 0.8, 0);
        for (let i = 0; i < 3; i++) {
          const angle = -now * 0.0024 + i * TAU / 3;
          const px = x + Math.cos(angle) * m.r, py = y + Math.sin(angle) * m.r;
          R.spr(S.glow, px, py, 23, 23, 0, col('#ffc253'), 0.9 * alpha, 0);
        }
      } else if (name === 'aura_guard') {
        R.spr(S.shield || S.ring, x, y, m.r * 2, m.r * 2, 0, col('#dfbcff'), 0.95 * alpha, 0);
      } else if (name === 'snowball' || name === 'buff_synergy' || name === 'devotion') {
        const tint = name === 'snowball' ? '#b5edff' : name === 'buff_synergy' ? '#ffe19f' : '#ff987b';
        R.spr(S.auraEdge, x, y, m.r * 2, m.r * 2, 0, col(tint), alpha, 0);
      } else if (name === 'orb' || name === 'orb_linked') {
        if (name === 'orb_linked') {
          const previous = orbitLinks.get(m.owner);
          if (previous) R.line(previous.x, previous.y, x, y, 4, col('#dea6ff'), 0.6 * alpha);
          orbitLinks.set(m.owner, {x, y});
        }
        R.spr(S.glow, x, y, m.r * 3.4, m.r * 3.4, 0, c, 0.95 * alpha, 0);
        R.spr(S.disc, x, y, m.r * 0.76, m.r * 0.76, 0, WHITE, 0.95 * alpha, 0);
      } else {
        R.spr(S.glow, x, y, m.r * 2.4, m.r * 2.4, 0, c, 0.7 * alpha, 0);
      }
    }
  }

  function entityPosition(id, out) {
    const p = W.players.get(id);
    if (p) { W.playerPosition(p, G.rt, out); return true; }
    const e = W.enemies.get(id) || W.agents.get(id) || W.structs.get(id);
    if (e) { W.ipos(e, G.rt, out); return true; }
    const d = W.devs.find((item) => item.id === id);
    if (!d) return false;
    out.x = d.x; out.y = d.y;
    return true;
  }

  const BEAM_COLORS = { cpbigbeam: '#ffe095', cpprism: '#fd6f53', cprecur: '#ffe196', cpcascade: '#ff9869', cpkinetic: '#fff070' };

  function drawHazards(now) {
    const S = A.sprites;
    const linkAlpha = Math.min(0.75, 23 / Math.max(1, W.links.length));
    for (const l of W.links) {
      if (!entityPosition(l.a, tmp) || !entityPosition(l.b, linkEnd)) continue;
      const c = l.team === 1 ? col('#ff3d6e') : col('#5ee6a0');
      R.line(tmp.x, tmp.y, linkEnd.x, linkEnd.y, 4 + Math.sin(now * 0.02 + l.id), c, linkAlpha);
    }
    for (const f of W.fronts) {
      const ca = Math.cos(f.ang), sa = Math.sin(f.ang), kind = U.ak[f.kind];
      const c = col(f.team === 1 ? '#ff3d6e' : kind === 'wave_echo' ? '#83baff' :
        kind === 'wave_circuit' ? '#aaffd6' : '#3fe0d0');
      const k = 1 - f.dist / (f.maxd || 1);
      if (f.width > 200) {      // круговой фронт
        R.spr(S.ring, f.x, f.y, f.dist * 2, f.dist * 2, 0, c, 0.4 + 0.5 * k, 0);
      } else {
        const x = f.x + ca * f.dist, y = f.y + sa * f.dist;
        if (f.team === 0 && S.wave_front) R.spr(S.wave_front, x - ca * 18, y - sa * 18,
          54, f.width * 2.3, f.ang + Math.PI, c, 0.35 + 0.55 * k, 0);
        R.spr(S.line, x, y, f.width * 2, 19, f.ang + Math.PI / 2, c, 0.35 + 0.6 * k, 0);
      }
    }
    if (W.beams.length) R.blend(true);
    for (const b of W.beams) {
      const beamKind = U.defs?.pk[b.kind]?.[0];
      const c = col(b.team === 1 ? '#ff3d6e' : b.mirror ? '#ffdf95' : BEAM_COLORS[beamKind] || '#ffb347');
      W.beamPosition(b, G.rt, tmp);
      const dx = b.x1 - tmp.x, dy = b.y1 - tmp.y;
      if (dx * (b.x1 - b.x0) + dy * (b.y1 - b.y0) <= 0) continue;
      const w = Math.max(6, b.width * (1.55 + Math.sin(now * 0.035 + b.id) * 0.12));
      const x = (tmp.x + b.x1) / 2, y = (tmp.y + b.y1) / 2, length = Math.hypot(dx, dy), angle = Math.atan2(dy, dx);
      R.spr(S.line, x, y, length, w * (2.2 + 1.4 * b.glow), angle, c, 0.5 * b.a + 0.2, 0);
      R.spr(S.line, x, y, length, w * (0.65 + 0.34 * b.glow), angle, WHITE, 0.8, 0);
      if (b.mirror) {
        R.spr(S.hit_flash || S.glow, tmp.x, tmp.y, w * 3.8, w * 3.8, now * 0.004, col('#fff6cf'), 0.86, 0);
      }
      if (beamKind === 'cpprism' || beamKind === 'cprecur' || beamKind === 'cpcascade') {
        const pulse = 0.5 + 0.5 * Math.sin(now * 0.009 + b.id);
        R.spr(S.glow, tmp.x, tmp.y, w * (1.7 + pulse), w * (1.7 + pulse), 0, c, 0.76 * b.a, 0);
      }
      if (b.muzzle) R.spr(S.glow, tmp.x, tmp.y, w * 2.5, w * 2.5, 0, c, 0.91, 0);
    }
    if (W.beams.length) R.blend(false);
  }

  function drawProjs(x0, y0, x1, y1, team) {
    const S = A.sprites, allyA = F.set.ally;
    for (const p of W.projs.values()) {
      if (p.team !== team) continue;
      if (p.x < x0 || p.x > x1 || p.y < y0 || p.y > y1) continue;
      const s = S['pk' + p.kind];
      if (!s) continue;
      const d = p.r * 2.6, a = Math.atan2(p.vy, p.vx), ink = s.ink || WHITE, opacity = team === 1 ? 1 : allyA;
      if (s.needleWarning) {
        R.spr(S.glow, p.x, p.y, d * 2.2, d * 1.65, a, col('#ff5064'), 0.85 * opacity, 0);
        R.line(p.x - Math.cos(a) * d, p.y - Math.sin(a) * d,
          p.x + Math.cos(a) * d * 0.7, p.y + Math.sin(a) * d * 0.7, 2, col('#ffe8e8'), 0.8 * opacity);
      }
      if (s.trail && S.projectile_trail && F.q > 0.38 && (team === 1 || F.decor > 0.25)) {
        const length = Math.min(74, 17 + Math.hypot(p.vx, p.vy) * 0.065);
        R.spr(S.projectile_trail, p.x - Math.cos(a) * length * 0.46, p.y - Math.sin(a) * length * 0.46,
          length, d * 0.62, a, ink, 0.56 * opacity * (team === 1 ? 1 : F.decor), 0);
      }
      R.spr(s, p.x, p.y, d, d, a, ink, opacity, 0);
    }
  }

  const MEDICAL_COLORS = ['#dfff75', '#86d9ff', '#ffa3cf', '#86ffd5'];

  function drawOpticPulse(S, t, a) {
    const {x, y, r, effect} = t;
    const progress = 1 - a;
    const tint = col(effect === 13 ? '#ffbd71' : effect === 14 ? '#fff1ce' : effect === 15 ? '#97eaff' : '#ffe295');
    if (effect === 17) {
      const d = r * (0.52 + progress * 0.72);
      R.spr(S.hit_flash || S.glow, x, y, d * 1.6, d * 1.6, progress, tint, a, 0);
      arcLine(x, y, d, 0, TAU, tint, a * 0.72);
      return;
    }
    const radius = r * (effect === 15 ? a : 0.42 + progress * 0.58);
    const count = effect === 16 ? 2 : 4;
    for (let i = 0; i < count; i++) {
      const angle = i * TAU / count + progress * (effect === 16 ? 3.2 : 0.7);
      const px = x + Math.cos(angle) * radius, py = y + Math.sin(angle) * radius;
      if (effect === 14) arcLine(x, y, radius, angle, angle + 0.42, tint, a);
      else if (effect === 15) R.line(px, py, x + Math.cos(angle) * radius * 0.45, y + Math.sin(angle) * radius * 0.45, 2, tint, a, true);
      else R.spr(S.glow, px, py, 18, 18, angle, tint, a * 0.85, 0);
    }
  }

  function drawMedicalPulse(S, t, a) {
    const {x, y, r, effect} = t, progress = 1 - a;
    if (effect === 2) {
      const diameter = r * (1.45 + progress * 0.75);
      R.spr(S.shield || S.ring, x, y, diameter, diameter, progress * 0.55, col('#a2ffe4'), a, 0);
    } else if (effect === 3) {
      const px = x - r * 0.7 + progress * r * 1.4, py = y - r * 0.56;
      R.line(px - 28, py, px - 14, py, 3, col('#e3ffac'), a, true);
      R.line(px - 14, py, px - 6, py - 17, 3, col('#e3ffac'), a, true);
      R.line(px - 6, py - 17, px + 2, py + 12, 3, col('#e3ffac'), a, true);
      R.line(px + 2, py + 12, px + 12, py, 3, col('#e3ffac'), a, true);
    } else if (effect === 4) {
      const d = r * (0.25 + a * 0.9), tint = col('#eaffbd');
      R.spr(S.glow, x, y, d * 2, d * 2, 0, tint, a, 0);
      R.rect(x - d * 0.45, y - 3, d * 0.9, 6, tint, a);
      R.rect(x - 3, y - d * 0.45, 6, d * 0.9, tint, a);
    } else if (effect === 6 || effect === 9 || effect === 10) {
      const tint = col(effect === 6 ? '#ffc06f' : effect === 9 ? '#b5fa6e' : '#d49cff');
      const count = effect === 10 ? 7 : effect === 9 ? 4 : 3;
      for (let i = 0; i < count; i++) {
        const heading = i * TAU / count + progress * 0.78;
        const offset = r * (effect === 6 ? 1 - progress * 0.5 : 0.3 + progress * 0.7);
        const px = x + Math.cos(heading) * offset, py = y + Math.sin(heading) * offset;
        if (effect === 6) arcLine(x, y, offset, heading, heading + 0.72, tint, a);
        else R.spr(S.toxin || S.glow, px, py, r * 0.66, r * 0.7, heading, tint, a * 0.68, 0);
      }
    } else {
      const radius = r * (effect === 5 ? a : 0.62 + progress * 0.38);
      for (let i = 0; i < MEDICAL_COLORS.length; i++) {
        const angle = i * TAU / MEDICAL_COLORS.length + progress * (effect === 5 ? -2.5 : 1.2);
        const px = x + Math.cos(angle) * radius, py = y + Math.sin(angle) * radius;
        const tint = col(MEDICAL_COLORS[i]);
        if (effect === 5 || effect === 7) arcLine(x, y, radius, angle, angle + 0.55, tint, a);
        R.spr(S.glow, px, py - (effect === 8 ? progress * 24 : 0), 22, 22, 0, tint, a, 0);
      }
    }
  }

  function drawTrans(now, dt) {
    const S = A.sprites;
    for (let i = trans.length - 1; i >= 0; i--) {
      const t = trans[i];
      t.t -= dt;
      if (t.t <= 0) { trans.splice(i, 1); continue; }
      const a = t.t / t.max;
      if (t.kind === 'cone') {
        const p = W.players.get(t.id);
        if (!p) continue;
        const x = p.id === N.me && W.pred.ok ? W.pred.x : p.x, y = p.id === N.me && W.pred.ok ? W.pred.y : p.y;
        R.sector(x, y, t.r, p.aim, t.arc, col('#ff8a8a'), 0.35 * a);
        const front = t.r * (1 - 0.84 * a);
        R.sector(x, y, front, p.aim, t.arc, col('#ff524d'), 0.22 * a);
        arcLine(x, y, front, p.aim - t.arc / 2, p.aim + t.arc / 2, col('#ff795f'), a);
        arcLine(x, y, t.r, p.aim - t.arc / 2, p.aim + t.arc / 2, col('#ffd0d0'), 0.9 * a);
      } else if (t.kind === 'dissolve') {
        const scale = t.size * (1.12 - 0.43 * (1 - a));
        R.spr(t.sprite, t.x, t.y - (1 - a) * 12, scale, scale, t.angle + (1 - a) * 0.72, WHITE, a * 0.8, a * 0.7);
        R.spr(S.glow, t.x, t.y, scale * 2.4, scale * 2.4, 0, t.c, a * 0.55, 0);
      } else if (t.kind === 'link') {
        R.line(t.x0, t.y0, t.x1, t.y1, 6, t.c, a, true);
      } else if (t.kind === 'medical') {
        drawMedicalPulse(S, t, a);
      } else if (t.kind === 'optics') {
        drawOpticPulse(S, t, a);
      } else if (t.kind === 'beam-status') {
        const progress = 1 - a;
        if (t.effect === 20) {
          for (let j = 0; j < 5; j++) {
            const x = t.x + (j - 2) * t.r * 0.35 + Math.sin(j * 2 + progress * 4) * 5;
            const y = t.y - t.r * progress * (1.1 + 0.15 * j);
            R.spr(S.glow, x, y, 15, 21, 0, col(j % 2 ? '#f66f35' : '#ffd074'), a, 0);
          }
        } else {
          const tint = col(t.effect === 21 ? '#ff8cb0' : '#e5f6ff');
          for (let j = 0; j < 4; j++) {
            const angle = j * TAU / 4 + Math.PI / 4;
            const radius = t.r * (t.effect === 21 ? 1 - 0.34 * progress : 0.52 + progress * 0.85);
            if (t.effect === 21) arcLine(t.x, t.y, radius, angle - 0.26, angle + 0.26, tint, a);
            else R.spr(S.hit_flash || S.glow, t.x + radius * Math.cos(angle), t.y + radius * Math.sin(angle), 15, 12, angle, tint, a, 0);
          }
        }
      } else if (t.kind === 'resonance') {
        const frequency = t.effect === 18, tint = col(frequency ? '#b7fff2' : '#4fdad4');
        const speed = 1 - a;
        for (let j = 0; j < (frequency ? 3 : 6); j++) {
          const angle = j * (frequency ? TAU / 3 : TAU / 6) + speed * 1.6;
          const radius = t.r * (frequency ? 0.64 + 0.46 * speed : 1 - 0.64 * speed);
          arcLine(t.x, t.y, radius, angle, angle + (frequency ? 1.1 : 0.45), tint, a);
          if (!frequency) R.spr(S.glow, t.x + Math.cos(angle) * radius, t.y + Math.sin(angle) * radius, 29, 29, angle, tint, a, 0);
        }
      } else if (t.kind === 'resonance-link') {
        const dx = t.x1 - t.x0, dy = t.y1 - t.y0, heading = Math.atan2(dy, dx), tint = col('#77fff3');
        for (let j = 0; j < 5; j++) {
          const u = Math.max(0, Math.min(1, (1 - a) * 1.65 - j * 0.13));
          const offset = Math.sin(u * TAU * 2) * Math.sin(u * Math.PI) * 12;
          R.spr(S.glow, t.x0 + u * dx - offset * Math.sin(heading), t.y0 + u * dy + offset * Math.cos(heading),
            25 - j * 3, 15, heading, tint, a, 0);
        }
      } else if (t.kind === 'grid-link') {
        const tint = col('#ffa5dd'), heading = Math.atan2(t.y1 - t.y0, t.x1 - t.x0);
        for (let j = 0; j < 4; j++) {
          const u = Math.max(0, Math.min(1, (1 - a) * 1.65 - j * 0.13));
          const x = t.x0 + u * (t.x1 - t.x0), y = t.y0 + u * (t.y1 - t.y0);
          R.spr(S.glow, x, y, 34, 22, heading, tint, 0.7 * a, 0);
          R.rect(x - 2, y - 2, 4, 4, WHITE, a);
        }
        R.spr(S.softRing || S.ring, t.x1, t.y1, 45 + (1 - a) * 54, 45 + (1 - a) * 54, 0, tint, 0.65 * a, 0);
      } else if (t.kind === 'supercritical' || t.kind === 'gravity' || t.kind === 'rebuild') {
        const rebuild = t.kind === 'rebuild', gravity = t.kind === 'gravity';
        const tint = col(rebuild ? '#ffc9e6' : gravity ? '#59dcff' : '#fff1aa');
        const radius = t.r * (gravity ? 0.14 + 0.86 * a : 1 - a * 0.65);
        const offset = (gravity ? -1 : 1) * (1 - a) * 1.4;
        for (let j = 0; j < (rebuild ? 4 : 6); j++) {
          const angle = j * TAU / (rebuild ? 4 : 6) + offset;
          if (gravity) arcLine(t.x, t.y, radius, angle, angle + 0.45, tint, a);
          const x = t.x + Math.cos(angle) * radius, y = t.y + Math.sin(angle) * radius;
          R.spr(S.glow, x, y - (rebuild ? 22 * (1 - a) : 0), 22, 22, angle, tint, a * 0.88, 0);
        }
      } else if (t.kind === 'dose') {
        const dx = t.x1 - t.x0, dy = t.y1 - t.y0;
        for (let j = 0; j < (t.effect === 5 ? 7 : 4); j++) {
          const u = Math.max(0, Math.min(1, (1 - a) * 1.6 - 0.08 * j));
          const offset = t.effect === 3 ? 0 : Math.sin(j * 2) * 13 * Math.sin(u * Math.PI);
          const x = t.x0 + u * dx - offset * Math.sin(Math.atan2(dy, dx));
          const y = t.y0 + u * dy + offset * Math.cos(Math.atan2(dy, dx));
          R.spr(t.effect === 3 ? S.disc : S.glow, x, y, 13 + j, 13 + j, 0, t.c, a * 0.87, 0);
        }
      } else if (t.kind === 'skip') {
        const heading = Math.atan2(t.y1 - t.y0, t.x1 - t.x0);
        for (let i = 1; i < 6; i++) {
          const px = t.x0 + (t.x1 - t.x0) * i / 6, py = t.y0 + (t.y1 - t.y0) * i / 6;
          R.spr(S.glow, px, py, 21 + i * 4, 17, heading, t.c, a * i / 6, 0);
        }
      } else if (t.kind === 'rollback') {
        for (let i = 0; i < 5; i++) {
          const progress = (1 - a + i * 0.13) % 1;
          const px = t.x0 + (t.x1 - t.x0) * progress, py = t.y0 + (t.y1 - t.y0) * progress;
          const diameter = 14 + (1 - progress) * 25;
          R.spr(S.softRing || S.ring, px, py, diameter, diameter, 0, t.c, a * (0.44 + progress * 0.48), 0);
        }
      } else if (t.kind === 'ping') {
        const ph = (now * 0.0015) % 1;
        R.spr(S.ring, t.x, t.y, 40 + ph * 180, 40 + ph * 180, 0, t.c, 1 - ph, 0);
        const s = S['pg' + t.s] || A.text('pg' + t.s, t.s, 16, '#fff');
        R.spr(s, t.x, t.y - 44, s.w, s.h, 0, WHITE, 1, 0);
      }
    }
  }

  function drawQuiz(dt) {
    if (!quiz) return;
    quiz.t -= dt;
    if (quiz.t <= 0) { quiz = null; return; }
    const q = quiz, alpha = Math.min(1, q.t * 2), S = A.sprites, cam = G.cam;
    const xMin = cam.x + 14, xMax = cam.x + cam.vw - 14;
    const yMin = cam.y + cam.vh * 0.18, yMax = cam.y + cam.vh * 0.76;
    const label = (id, value, x, y, size, tint) => {
      const sprite = S[id] || A.text(id, value, size, tint);
      const width = Math.min(sprite.w, cam.vw * 0.8), height = sprite.h * width / sprite.w;
      const sx = Math.max(xMin + width / 2, Math.min(xMax - width / 2, x));
      const sy = Math.max(yMin + height / 2, Math.min(yMax - height / 2, y));
      R.rect(sx - width / 2 - 5, sy - height / 2 - 3, width + 10, height + 6, col('#111522'), 0.88 * alpha);
      R.spr(sprite, sx, sy, width, height, 0, WHITE, alpha, 0);
    };
    R.spr(S.ring, q.x, q.y, q.r * 2, q.r * 2, 0, col('#ffd24a'), 0.5 * alpha, 0);
    label('qzq' + q.q, q.q, cam.x + cam.vw / 2, yMin + 12, 22, '#ffd24a');
    for (let i = 0; i < q.ans.length; i++) {
      const angle = q.off + i * Math.PI / 2;
      label('qza' + q.ans[i], q.ans[i], q.x + Math.cos(angle) * q.r * 0.48,
        q.y + Math.sin(angle) * q.r * 0.48, 20, '#ffffff');
    }
  }

  /** Стрелки на краях экрана: атаки и важные объекты вне поля зрения. */
  function drawIndicators() {
    const S = A.sprites, cam = G.cam, cx = cam.x + cam.vw / 2, cy = cam.y + cam.vh / 2;
    const hw = cam.vw / 2 - 46, hh = cam.vh / 2 - 46;
    const arrow = (x, y, c) => {
      const dx = x - cx, dy = y - cy;
      if (Math.abs(dx) < cam.vw / 2 && Math.abs(dy) < cam.vh / 2) return;
      const k = Math.min(hw / Math.abs(dx || 1e-6), hh / Math.abs(dy || 1e-6));
      R.spr(S.arrow, cx + dx * k, cy + dy * k, 34, 34, Math.atan2(dy, dx), c, 0.95, 0);
    };
    for (const d of W.devs) if (!(d.fl & 1)) arrow(d.x, d.y, col(d.kind === 0 ? '#4fa3ff' : '#c4b5fd'));
    let n = 0;
    for (const e of W.enemies.values()) {
      if ((e.fl & 2) || n >= 10) continue;
      if (e.tgtDev) { arrow(e.x, e.y, col('#ff3d6e')); n++; }
    }
  }

  function draw(rt, now, dt) {
    const S = A.sprites, cam = G.cam;
    R.begin(cam.x, cam.y, cam.vw, cam.vh);
    if (!W.mapW || !S.white) return;
    R.floor(W.mapW, W.mapH);
    const x0 = cam.x - 90, y0 = cam.y - 90, x1 = cam.x + cam.vw + 90, y1 = cam.y + cam.vh + 90;
    R.walls(W.rects, W.cell, x0, y0, x1, y1);
    const trim = col('#7d8986'), glow = col('#b3a27c');
    for (const [ax, ay, bx, by] of W.wallEdges) {
      if (ax > x1 || ay > y1 || bx < x0 || by < y0) continue;
      R.line(ax, ay, bx, by, 16, glow, 0.06);
      R.line(ax, ay, bx, by, 3, trim, 0.65);
    }
    for (let i = 0; i < W.decals.length; i++) {
      const d = W.decals[i], s = S['decal:' + d[2]];
      if (!s || d[0] < x0 - 300 || d[0] > x1 + 300 || d[1] < y0 - 100 || d[1] > y1 + 100) continue;
      R.spr(s, d[0], d[1], s.w, s.h, 0, col('#93aebd'), 0.27, 0);
    }
    F.decor = Math.max(0.18, Math.min(1, 180 / Math.max(180, W.projs.size + W.marks.length + F.n * 0.15)));
    const zoneTime = N.serverNow() - W.time;
    drawZones(zoneTime, false);
    drawAreas(now, false);
    drawMarks(now);
    drawDevs(now);
    drawStructs(now);
    drawEnemies(now, x0, y0, x1, y1);
    drawAgents(now);
    drawPlayers(now, x0, y0, x1, y1);
    U.controlHint = '';
    drawClassSelection();
    drawHazards(now);
    drawTrans(now, dt);
    drawProjs(x0, y0, x1, y1, 0);
    F.draw();
    drawAreas(now, true);
    drawZones(zoneTime, true);
    drawProjs(x0, y0, x1, y1, 1);
    drawQuiz(dt);
    drawIndicators();
    R.flush();
  }

  // ------------------------------------------------------------------ кадр
  function frame(now) {
    requestAnimationFrame(frame);
    const ms = now - last;
    last = now;
    const dt = Math.min(0.05, ms / 1000);
    const workStart = performance.now();
    N.tick(now);
    G.input.send(dt);
    const cam = G.cam;
    const bounds = R.canvas.getBoundingClientRect();
    cam.vw = Math.max(1, bounds.width) / cam.zoom;
    cam.vh = Math.max(1, bounds.height) / cam.zoom;
    const me = W.players.get(N.me);
    G.rt = Math.min(W.time + W.DT, N.serverNow() - W.INTERP);
    if (me) {
      const p = W.pred, decay = Math.exp(-dt * 18);
      if (me.fl & 7) p.ok = false;
      p.ex *= decay; p.ey *= decay;
      let focus = me;
      if (me.fl & 3) {
        for (const q of W.players.values()) if (!(q.fl & 7)) { focus = q; break; }
      }
      W.playerPosition(focus, G.rt, tmp);
      cam.x = tmp.x - cam.vw / 2;
      cam.y = tmp.y - cam.vh / 2;
    } else if (W.mapW) {
      cam.x = W.mapW / 2 - cam.vw / 2; cam.y = W.mapH / 2 - cam.vh / 2;
    }
    W.stepProjectiles(G.rt);
    if (W.phase !== lastPhase) {
      if (lastPhase !== -1) U.sync();
      lastPhase = W.phase;
    }
    U.update(now); // HUD не зависит от успешности отрисовки эффектов
    F.update(dt);
    if (!PF.due(now, U.set.fps)) return;
    const elapsed = PF.lastDraw ? now - PF.lastDraw : 1000 / (U.set.fps || 60);
    const drawDt = Math.min(0.1, elapsed / 1000);
    PF.lastDraw = now;
    draw(G.rt, now, drawDt);
    PF.sample(elapsed, performance.now() - workStart);
  }

  function init() {
    A.init();
    let force2d = false;
    try { force2d = localStorage.getItem('sess_renderer') === '2d'; } catch (e) { /* хранилище недоступно */ }
    R.init($('c'), force2d);
    R.resize();
    window.addEventListener('resize', R.resize);
    U.init();
    N.connect();
    if (N.name) { /* имя подставлено в поле; вход по кнопке или Enter */ }
    requestAnimationFrame(frame);
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
