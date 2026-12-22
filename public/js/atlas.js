/* СЕССИЯ — атлас спрайтов с процедурными запасными изображениями. */
(function () {
  'use strict';
  const G = (window.G = window.G || {});
  const SIZE = 2048;
  const TAU = Math.PI * 2;
  const A = (G.atlas = { size: SIZE, canvas: null, ctx: null, sprites: {}, dirty: false, x: 0, y: 0, rowH: 0 });
  const FAM = ['#7bd88f', '#ffb86b', '#8fa3ff', '#c084fc', '#fde047', '#60a5fa', '#22d3ee', '#fb923c', '#f43f5e'];
  const AUX = ['#7dd3fc', '#86efac', '#c4b5fd', '#fcd34d'];
  const AGENTS = [4, 8, 16, 32, 64, 128, 256, 512];
  const PROJECTILES = {
    bullet: 'bullet_small', heavy: 'bullet_heavy', shard: 'shard', missile: 'homing_missile',
    syringe: 'syringe', pt_experiment: 'syringe', pt_sidefx: 'syringe', orb: 'orbit_orb', echo: 'energy_disc', reflect: 'energy_disc', dart: 'shard',
    acmissile: 'homing_missile', acburst: 'homing_missile', ebolt: 'electric_charge', earc: 'electric_charge',
    ecorn: 'corn_stick', eshot: 'energy_sphere_hostile', ebig: 'energy_sphere_hostile', esmall: 'bullet_small_hostile',
    eplasma: 'energy_sphere', eorb: 'energy_sphere', epacket: 'net_packet', ntcp: 'net_packet',
    nudp: 'net_packet', dtcp: 'net_packet', dudp: 'net_packet', ecap: 'energy_disc',
    eimp: 'energy_sphere', eptr: 'shard', bcursor: 'shard',
  };
  const tintCache = new Map();

  A.add = function (name, w, h, draw) {
    const old = A.sprites[name];
    if (old) return old;
    if (A.x + w + 2 > SIZE) { A.x = 0; A.y += A.rowH + 2; A.rowH = 0; }
    if (A.y + h + 2 > SIZE) { console.warn('атлас переполнен'); return A.sprites.white; }
    const c = A.ctx;
    c.save();
    c.translate(A.x + 1, A.y + 1);
    c.beginPath(); c.rect(0, 0, w, h); c.clip();
    draw(c, w, h);
    c.restore();
    const s = { name: name, x: A.x + 1, y: A.y + 1, w: w, h: h, u0: (A.x + 1) / SIZE, v0: (A.y + 1) / SIZE,
      u1: (A.x + 1 + w) / SIZE, v1: (A.y + 1 + h) / SIZE };
    A.sprites[name] = s;
    A.x += w + 2;
    if (h > A.rowH) A.rowH = h;
    A.dirty = true;
    return s;
  };

  A.tint = function (sprite, color) {
    const key = sprite.name + color;
    if (tintCache.has(key)) return tintCache.get(key);
    const tile = document.createElement('canvas');
    tile.width = sprite.w;
    tile.height = sprite.h;
    const ctx = tile.getContext('2d');
    ctx.drawImage(A.canvas, sprite.x, sprite.y, sprite.w, sprite.h, 0, 0, sprite.w, sprite.h);
    ctx.globalCompositeOperation = 'multiply';
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, sprite.w, sprite.h);
    ctx.globalCompositeOperation = 'destination-in';
    ctx.drawImage(A.canvas, sprite.x, sprite.y, sprite.w, sprite.h, 0, 0, sprite.w, sprite.h);
    tintCache.set(key, tile);
    return tile;
  };

  A.loadArt = async function (defs) {
    if (A.artRequested) return;
    A.artRequested = true;
    try {
      const response = await fetch('/assets/sprites.json');
      if (!response.ok) return;
      const manifest = await response.json();
      const slots = [['dev', 'dev'], ...[1, 2, 3, 4].map((i) => ['aux' + i, 'aux' + i])];
      for (const name of ['glow', 'line', 'warn']) slots.push([name, name]);
      slots.push(['softRing', 'ring', 128]);
      for (const name of ['shield', 'toxin', 'blast', 'wave_front', 'projectile_trail', 'hit_flash', 'agent', 'superAgent', 'autoDrone', 'repairDrone']) {
        slots.push([name, name, 96]);
      }
      for (let i = 0; i < 9; i++) slots.push(['st' + i, 'st' + i]);
      for (const i of [0, 1, 2, 5]) slots.push(['barrel' + i, 'barrel' + i, 80]);
      for (const spec of AGENTS) slots.push(['ag' + spec, 'ag' + spec]);
      defs.cls.forEach((c, i) => {
        slots.push(['pl' + i, 'pl_' + c[0]], ['wp' + i, 'wp_' + c[0], 64]);
      });
      defs.et.forEach((e) => slots.push(['et' + e[0], 'et_' + e[1]]));
      defs.pk.forEach(([key, , , color], i) => {
        const art = PROJECTILES[key];
        const sprite = A.sprites['pk' + i];
        if (sprite) {
          sprite.trail = art === 'homing_missile' || art === 'bullet_heavy' || art === 'electric_charge';
          sprite.needleWarning = key === 'pt_sidefx';
        }
        if (art) slots.push(['pk' + i, 'proj_' + art, 0, !art.endsWith('hostile') && art !== 'corn_stick' ? color : null]);
      });
      const images = new Map();
      const artwork = await Promise.all(slots.map(async ([name, key, size, ink]) => {
        const url = manifest[key];
        if (!url) return null;
        if (!images.has(url)) {
          const img = new Image();
          img.src = '/' + url;
          images.set(url, img.decode().then(() => img, () => null));
        }
        const img = await images.get(url);
        return img ? [name, img, size, ink] : null;
      }));
      for (const item of artwork) {
        if (!item) continue;
        const [name, img, size, ink] = item;
        if (size) {
          // A barrel must exist even when its optional SVG failed to load.
          // Replace the reserved procedural slot when its real art arrives.
          const fallback = name.startsWith('barrel') && A.sprites[name];
          if (fallback) {
            A.ctx.clearRect(fallback.x, fallback.y, fallback.w, fallback.h);
            A.ctx.drawImage(img, fallback.x, fallback.y, fallback.w, fallback.h);
          } else A.add(name, size, size, (ctx, w, h) => ctx.drawImage(img, 0, 0, w, h));
          continue;
        }
        const s = A.sprites[name];
        if (!s) continue;
        A.ctx.clearRect(s.x, s.y, s.w, s.h);
        A.ctx.drawImage(img, s.x, s.y, s.w, s.h);
        if (ink) s.ink = G.render.col(ink);
      }
      tintCache.clear();
      A.dirty = true;
    } catch (error) {
      console.warn('Спрайты недоступны', error);
    }
  };

  function hash(s) {
    let h = 2166136261;
    for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); }
    return h >>> 0;
  }

  function poly(c, pts) {
    c.beginPath();
    c.moveTo(pts[0], pts[1]);
    for (let i = 2; i < pts.length; i += 2) c.lineTo(pts[i], pts[i + 1]);
    c.closePath();
  }

  function star(c, cx, cy, r, n, inner) {
    c.beginPath();
    for (let i = 0; i < n * 2; i++) {
      const a = i * Math.PI / n, rr = i % 2 ? r * inner : r;
      c.lineTo(cx + Math.cos(a) * rr, cy + Math.sin(a) * rr);
    }
    c.closePath();
  }

  /** Контур снаряда в квадрате 64×64 (направление движения — вправо). */
  function path(c, shape, cx, cy, r) {
    switch (shape) {
      case 'square': c.beginPath(); c.rect(cx - r * 0.8, cy - r * 0.8, r * 1.6, r * 1.6); break;
      case 'diamond': poly(c, [cx + r, cy, cx, cy + r * 0.8, cx - r, cy, cx, cy - r * 0.8]); break;
      case 'star': star(c, cx, cy, r, 5, 0.45); break;
      case 'tri': poly(c, [cx + r, cy, cx - r * 0.8, cy + r * 0.8, cx - r * 0.4, cy, cx - r * 0.8, cy - r * 0.8]); break;
      case 'capsule': c.beginPath(); c.roundRect(cx - r * 0.95, cy - r * 0.42, r * 1.9, r * 0.84, r * 0.42); break;
      case 'rocket':
        poly(c, [cx + r, cy, cx + r * 0.35, cy - r * 0.42, cx - r * 0.7, cy - r * 0.42, cx - r, cy - r * 0.8, cx - r * 0.8, cy,
          cx - r, cy + r * 0.8, cx - r * 0.7, cy + r * 0.42, cx + r * 0.35, cy + r * 0.42]);
        break;
      case 'bolt':
        poly(c, [cx + r, cy - r * 0.1, cx + r * 0.1, cy - r * 0.75, cx + r * 0.25, cy - r * 0.15, cx - r, cy + r * 0.1,
          cx - r * 0.1, cy + r * 0.75, cx - r * 0.25, cy + r * 0.15]);
        break;
      case 'stick': c.beginPath(); c.roundRect(cx - r, cy - r * 0.36, r * 2, r * 0.72, r * 0.36); break;
      case 'drop':
        c.beginPath(); c.moveTo(cx + r, cy); c.quadraticCurveTo(cx, cy - r * 0.95, cx - r * 0.55, cy - r * 0.55);
        c.arc(cx - r * 0.3, cy, r * 0.62, Math.PI * 1.25, Math.PI * 0.75, true); c.quadraticCurveTo(cx, cy + r * 0.95, cx + r, cy);
        break;
      case 'blob':
        c.beginPath();
        for (let i = 0; i <= 12; i++) { const a = i / 12 * TAU, rr = r * (0.82 + 0.12 * Math.sin(a * 3 + 1)); c.lineTo(cx + Math.cos(a) * rr, cy + Math.sin(a) * rr); }
        c.closePath();
        break;
      case 'ring': c.beginPath(); c.arc(cx, cy, r * 0.8, 0, TAU); break;
      default: c.beginPath(); c.arc(cx, cy, r, 0, TAU);
    }
  }

  A.init = function () {
    A.canvas = document.createElement('canvas');
    A.canvas.width = A.canvas.height = SIZE;
    A.ctx = A.canvas.getContext('2d');
    A.x = 0; A.y = 0; A.rowH = 0; A.sprites = {}; A.dirty = true;
    A.add('white', 8, 8, (c, w, h) => { c.fillStyle = '#fff'; c.fillRect(0, 0, w, h); });
    A.add('shadow', 64, 32, (c, w, h) => { c.fillStyle = 'rgba(0,0,0,0.42)'; c.beginPath(); c.ellipse(w / 2, h / 2, w / 2 - 2, h / 2 - 2, 0, 0, TAU); c.fill(); });
    A.add('glow', 128, 128, (c, w, h) => {
      const g = c.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, w / 2 - 1);
      g.addColorStop(0, 'rgba(255,255,255,1)'); g.addColorStop(0.45, 'rgba(255,255,255,0.42)'); g.addColorStop(1, 'rgba(255,255,255,0)');
      c.fillStyle = g; c.fillRect(0, 0, w, h);
    });
    A.add('disc', 128, 128, (c, w, h) => { c.fillStyle = '#fff'; c.beginPath(); c.arc(w / 2, h / 2, w / 2 - 2, 0, TAU); c.fill(); });
    A.add('ring', 128, 128, (c, w, h) => { c.strokeStyle = '#fff'; c.lineWidth = 6; c.beginPath(); c.arc(w / 2, h / 2, w / 2 - 6, 0, TAU); c.stroke(); });
    A.add('auraEdge', 128, 128, (c, w, h) => {
      c.strokeStyle = '#fff'; c.lineWidth = 1.6;
      c.beginPath(); c.arc(w / 2, h / 2, w / 2 - 1, 0, TAU); c.stroke();
    });
    A.add('zone', 128, 128, (c, w, h) => {
      const g = c.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, w / 2 - 2);
      g.addColorStop(0, 'rgba(255,255,255,0.55)'); g.addColorStop(0.8, 'rgba(255,255,255,0.75)'); g.addColorStop(1, 'rgba(255,255,255,1)');
      c.fillStyle = g; c.beginPath(); c.arc(w / 2, h / 2, w / 2 - 2, 0, TAU); c.fill();
    });
    A.add('line', 64, 16, (c, w, h) => {
      const g = c.createLinearGradient(0, 0, 0, h);
      g.addColorStop(0, 'rgba(255,255,255,0)'); g.addColorStop(0.5, 'rgba(255,255,255,1)'); g.addColorStop(1, 'rgba(255,255,255,0)');
      c.fillStyle = g; c.fillRect(0, 0, w, h);
    });
    A.add('arrow', 48, 48, (c, w, h) => {
      poly(c, [42, 24, 10, 42, 18, 24, 10, 6]); c.fillStyle = '#fff'; c.fill(); c.lineWidth = 3; c.strokeStyle = '#10131c'; c.stroke();
    });
    A.add('warn', 64, 64, (c, w, h) => {
      poly(c, [32, 6, 60, 56, 4, 56]); c.fillStyle = '#ffd24a'; c.fill(); c.lineWidth = 4; c.strokeStyle = '#10131c'; c.stroke();
      c.fillStyle = '#10131c'; c.font = '900 34px "Segoe UI", sans-serif'; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillText('!', 32, 37);
    });
    const dg = '0123456789.-KMx';
    for (let i = 0; i < dg.length; i++) {
      A.add('d' + dg[i], 22, 34, (c, w, h) => {
        c.font = '800 26px "Segoe UI", system-ui, sans-serif'; c.textAlign = 'center'; c.textBaseline = 'middle';
        c.lineWidth = 5; c.strokeStyle = 'rgba(8,10,16,0.9)'; c.strokeText(dg[i], w / 2, h / 2 + 1);
        c.fillStyle = '#fff'; c.fillText(dg[i], w / 2, h / 2 + 1);
      });
    }
  };

  A.pk = function (id, shape, color, ch) {
    return A.add('pk' + id, 64, 64, (c, w, h) => {
      const cx = w / 2, cy = h / 2, r = 23;
      c.lineJoin = 'round';
      if (shape === 'glyph') {
        c.font = '900 ' + Math.round(r * 1.9) + 'px "Segoe UI", system-ui, sans-serif'; c.textAlign = 'center'; c.textBaseline = 'middle';
        c.lineWidth = 8; c.strokeStyle = '#140a12'; c.strokeText(ch, cx, cy + 2);
        c.fillStyle = color; c.fillText(ch, cx, cy + 2);
        return;
      }
      if (shape === 'glow') {
        const g = c.createRadialGradient(cx, cy, 0, cx, cy, r + 4);
        g.addColorStop(0, '#ffffff'); g.addColorStop(0.35, color); g.addColorStop(1, 'rgba(0,0,0,0)');
        c.fillStyle = g; c.beginPath(); c.arc(cx, cy, r + 4, 0, TAU); c.fill();
        return;
      }
      path(c, shape, cx, cy, r);
      if (shape === 'ring') { c.lineWidth = 9; c.strokeStyle = '#140a12'; c.stroke(); c.lineWidth = 5; c.strokeStyle = color; c.stroke(); return; }
      c.fillStyle = color; c.fill();
      c.lineWidth = 6; c.strokeStyle = 'rgba(14,8,16,0.92)'; c.stroke();
      if (shape === 'stick') {
        c.strokeStyle = 'rgba(140,80,10,0.9)'; c.lineWidth = 3;
        for (let i = -2; i <= 2; i++) { c.beginPath(); c.moveTo(cx + i * 8, cy - r * 0.34); c.lineTo(cx + i * 8 + 3, cy + r * 0.34); c.stroke(); }
      } else {
        path(c, shape === 'capsule' || shape === 'rocket' || shape === 'bolt' || shape === 'tri' ? 'circle' : shape, cx + (shape === 'tri' ? 2 : 0), cy, r * 0.42);
        c.fillStyle = 'rgba(255,255,255,0.88)'; c.fill();
      }
    });
  };

  function eyes(c, cx, cy, r, fx) {
    const gx = cx + fx * r * 0.34, gy = r * 0.34, er = r * 0.2;
    c.fillStyle = '#fff';
    c.beginPath(); c.arc(gx, cy - gy, er, 0, TAU); c.arc(gx, cy + gy, er, 0, TAU); c.fill();
    c.fillStyle = '#111';
    c.beginPath(); c.arc(gx + er * 0.4, cy - gy, er * 0.5, 0, TAU); c.arc(gx + er * 0.4, cy + gy, er * 0.5, 0, TAU); c.fill();
  }

  /** Спрайт противника: силуэт по хешу ключа, цвет семейства, глаза; у преподавателя — шапочка. */
  A.et = function (id, key, fam, role, boss) {
    const size = boss ? 256 : 96;
    return A.add('et' + id, size, size, (c, w, h) => {
      const cx = w / 2, cy = h / 2, r = w / 2 - (boss ? 22 : 8);
      const col = FAM[fam % FAM.length];
      const hs = hash(key) % 8;
      c.lineJoin = 'round';
      c.fillStyle = col;
      c.strokeStyle = '#10131c';
      c.lineWidth = boss ? 9 : 5;
      if (boss) {
        c.beginPath();
        const n = 18;
        for (let i = 0; i <= n * 2; i++) { const a = i * Math.PI / n, rr = i % 2 ? r : r * 0.86; c.lineTo(cx + Math.cos(a) * rr, cy + Math.sin(a) * rr); }
        c.closePath();
      } else if (hs === 0) { c.beginPath(); c.arc(cx, cy, r, 0, TAU); }
      else if (hs === 1) { poly(c, [cx + r * 1.1, cy, cx - r * 0.85, cy + r * 0.85, cx - r * 0.4, cy, cx - r * 0.85, cy - r * 0.85]); }
      else if (hs === 2) { c.beginPath(); c.roundRect(cx - r, cy - r, r * 2, r * 2, r * 0.3); }
      else if (hs === 3) { poly(c, [cx + r, cy, cx + r * 0.5, cy + r * 0.87, cx - r * 0.5, cy + r * 0.87, cx - r, cy, cx - r * 0.5, cy - r * 0.87, cx + r * 0.5, cy - r * 0.87]); }
      else if (hs === 4) { poly(c, [cx + r, cy, cx, cy + r, cx - r, cy, cx, cy - r]); }
      else if (hs === 5) { star(c, cx, cy, r, 5, 0.55); }
      else if (hs === 6) { path(c, 'blob', cx, cy, r); }
      else { poly(c, [cx + r * 1.15, cy, cx - r * 0.2, cy + r * 0.95, cx - r * 0.55, cy, cx - r * 0.2, cy - r * 0.95]); }
      c.fill(); c.stroke();
      if (role === 'support') { c.strokeStyle = '#fff'; c.lineWidth = r * 0.16; c.beginPath(); c.moveTo(cx - r * 0.5, cy); c.lineTo(cx - r * 0.1, cy); c.moveTo(cx - r * 0.3, cy - r * 0.2); c.lineTo(cx - r * 0.3, cy + r * 0.2); c.stroke(); }
      if (role === 'ranged' || role === 'siege') { c.strokeStyle = '#10131c'; c.lineWidth = r * 0.22; c.beginPath(); c.moveTo(cx + r * 0.5, cy); c.lineTo(cx + r * 1.2, cy); c.stroke(); }
      eyes(c, cx, cy, r, hs === 1 || hs === 7 ? 0.2 : 1);
      if (boss) {
        c.fillStyle = '#151a26';
        poly(c, [cx, cy - r * 1.28, cx + r * 0.78, cy - r * 0.98, cx, cy - r * 0.68, cx - r * 0.78, cy - r * 0.98]); c.fill(); c.stroke();
        c.strokeStyle = '#ffd24a'; c.lineWidth = 4; c.beginPath(); c.moveTo(cx + r * 0.55, cy - r * 0.95); c.lineTo(cx + r * 0.68, cy - r * 0.5); c.stroke();
        c.strokeStyle = '#10131c'; c.lineWidth = 3;
        c.beginPath(); c.arc(cx + r * 0.34, cy - r * 0.34, r * 0.27, 0, TAU); c.stroke();
        c.beginPath(); c.arc(cx + r * 0.34, cy + r * 0.34, r * 0.27, 0, TAU); c.stroke();
      }
    });
  };

  A.pl = function (idx, name, color) {
    return A.add('pl' + idx, 64, 64, (c, w, h) => {
      const cx = w / 2, cy = h / 2, r = 26;
      c.fillStyle = color; c.beginPath(); c.arc(cx, cy, r, 0, TAU); c.fill();
      c.lineWidth = 6; c.strokeStyle = '#0d111b'; c.stroke();
      c.fillStyle = '#0d111b'; c.beginPath(); c.arc(cx + r * 0.9, cy, 6, 0, TAU); c.fill();
      c.fillStyle = 'rgba(255,255,255,0.92)'; c.font = '900 26px "Segoe UI", system-ui, sans-serif';
      c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillText(name.charAt(0), cx - 2, cy + 2);
    });
  };

  A.ag = function (spec, letter, color) {
    return A.add('ag' + spec, 48, 48, (c, w, h) => {
      const cx = w / 2, cy = h / 2;
      poly(c, [cx + 19, cy, cx, cy + 15, cx - 19, cy, cx, cy - 15]); c.fillStyle = color; c.fill();
      c.lineWidth = 4; c.strokeStyle = '#0d111b'; c.stroke();
      c.fillStyle = '#0d111b'; c.font = '900 17px "Segoe UI", sans-serif'; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillText(letter, cx, cy + 1);
    });
  };

  A.barrel = function (kind, color) {
    return A.add('barrel' + kind, 80, 80, (c, w, h) => {
      // The procedural geometry points right, just like the authored SVG.
      // Keep every independent muzzle visible after an individual asset error.
      const cy=h/2;
      c.beginPath(); c.roundRect(25,cy-8,w-29,16,5);
      c.fillStyle='#28334a';c.fill();c.strokeStyle=color;c.lineWidth=3;c.stroke();
      c.fillStyle='#96a6b8';c.fillRect(w-13,cy-11,9,22);
      c.fillStyle='#101723';c.fillRect(w-5,cy-6,3,12);
    });
  };

  A.st = function (kind, color) {
    return A.add('st' + kind, 80, 80, (c, w, h) => {
      if(kind===8){
        const edge=new Path2D('M40 3 72 21V59L40 77 8 59V21Z');
        c.fillStyle='#142248';c.fill(edge);c.strokeStyle='#fe8ec5';c.lineWidth=4;c.stroke(edge);
        c.fillStyle='#5b91ff';c.fill(new Path2D('M15 42C12 24 40 14 49 34Q54 41 59 36Q53 28 62 22Q64 27 68 27Q68 39 61 43C48 63 21 62 15 42Z'));
        c.fillStyle='#fff';c.beginPath();c.arc(27,37,3,0,TAU);c.fill();
        c.stroke(new Path2D('M28 63H53'));return;
      }
      const cx = w / 2, cy = h / 2;
      c.fillStyle = '#26314d'; c.beginPath(); c.roundRect(8, 8, 64, 64, 12); c.fill();
      c.lineWidth = 5; c.strokeStyle = color; c.stroke();
      c.strokeStyle = color; c.fillStyle = color; c.lineWidth = 6; c.lineCap = 'round';
      c.beginPath();
      if (kind === 0) { c.moveTo(cx, cy); c.lineTo(cx + 22, cy); c.moveTo(cx - 8, cy - 12); c.lineTo(cx - 8, cy + 12); }
      else if (kind === 1) { c.moveTo(cx - 12, cy + 10); c.lineTo(cx + 20, cy - 14); c.lineWidth = 12; }
      else if (kind === 2) { c.moveTo(cx - 16, cy); c.lineTo(cx + 18, cy); c.moveTo(cx + 6, cy - 12); c.lineTo(cx + 18, cy); c.lineTo(cx + 6, cy + 12); }
      else if (kind === 3) { c.moveTo(cx - 14, cy); c.lineTo(cx + 14, cy); c.moveTo(cx, cy - 14); c.lineTo(cx, cy + 14); }
      else if (kind === 4) { c.arc(cx, cy, 15, 0, TAU); c.moveTo(cx + 18, cy - 18); c.lineTo(cx + 18, cy + 18); }
      else if (kind === 5) { c.arc(cx, cy, 16, -1.2, 1.2); c.moveTo(cx - 16, cy); c.lineTo(cx + 4, cy); }
      else if (kind === 6) { c.rect(cx - 13, cy - 13, 26, 26); c.moveTo(cx - 20, cy - 6); c.lineTo(cx - 13, cy - 6); c.moveTo(cx - 20, cy + 6); c.lineTo(cx - 13, cy + 6); }
      else { c.moveTo(cx - 16, cy - 12); c.lineTo(cx + 16, cy - 12); c.moveTo(cx - 16, cy); c.lineTo(cx + 16, cy); c.moveTo(cx - 16, cy + 12); c.lineTo(cx + 16, cy + 12); }
      c.stroke();
    });
  };

  A.dev = function () {
    A.add('dev', 256, 256, (c, w, h) => {
      const cx = w / 2, cy = h / 2 + 8, r = 96;
      c.fillStyle = '#3b82f6'; c.beginPath(); c.arc(cx, cy, r, 0, TAU); c.fill();
      c.lineWidth = 10; c.strokeStyle = '#0d111b'; c.stroke();
      c.fillStyle = '#1d4ed8'; c.beginPath(); c.arc(cx, cy + r * 0.55, r * 0.62, 0.1, Math.PI - 0.1); c.fill();
      c.fillStyle = '#fff'; c.beginPath(); c.arc(cx - 34, cy - 16, 26, 0, TAU); c.arc(cx + 34, cy - 16, 26, 0, TAU); c.fill();
      c.lineWidth = 7; c.strokeStyle = '#0d111b'; c.stroke();
      c.fillStyle = '#0d111b'; c.beginPath(); c.arc(cx - 30, cy - 12, 9, 0, TAU); c.arc(cx + 38, cy - 12, 9, 0, TAU); c.fill();
      c.beginPath(); c.moveTo(cx - 8, cy - 16); c.lineTo(cx + 8, cy - 16); c.stroke();
      c.fillStyle = '#cbd5e1'; c.beginPath(); c.roundRect(cx - 52, cy + 38, 104, 52, 8); c.fill(); c.stroke();
      c.fillStyle = '#0f172a'; c.beginPath(); c.roundRect(cx - 42, cy + 46, 84, 36, 4); c.fill();
      c.fillStyle = '#5ee6a0'; c.font = '900 22px Consolas, monospace'; c.textAlign = 'left'; c.textBaseline = 'middle';
      c.fillText('{ }', cx - 22, cy + 65);
    });
    const ic = ['⚡', '✚', '▣', '▤'];
    for (let i = 0; i < 4; i++) {
      A.add('aux' + (i + 1), 128, 128, (c, w, h) => {
        const cx = w / 2, cy = h / 2;
        c.fillStyle = '#1c2540'; c.beginPath(); c.roundRect(12, 12, 104, 104, 20); c.fill();
        c.lineWidth = 8; c.strokeStyle = AUX[i]; c.stroke();
        c.fillStyle = AUX[i]; c.font = '900 62px "Segoe UI Symbol", "Segoe UI", sans-serif'; c.textAlign = 'center'; c.textBaseline = 'middle';
        c.fillText(ic[i], cx, cy + 4);
      });
    }
  };

  /** Текстовый спрайт (имена игроков, надписи на арене, декали карты). */
  A.text = function (name, s, px, color, bold) {
    const c = A.ctx;
    c.font = (bold === false ? '600 ' : '800 ') + px + 'px "Segoe UI", system-ui, sans-serif';
    const w = Math.min(900, Math.ceil(c.measureText(s).width) + 12), h = Math.ceil(px * 1.35);
    return A.add(name, w, h, (cc) => {
      cc.font = (bold === false ? '600 ' : '800 ') + px + 'px "Segoe UI", system-ui, sans-serif';
      cc.textAlign = 'center'; cc.textBaseline = 'middle';
      cc.lineWidth = Math.max(3, px * 0.22); cc.strokeStyle = 'rgba(8,10,16,0.85)'; cc.lineJoin = 'round';
      cc.strokeText(s, w / 2, h / 2 + 1);
      cc.fillStyle = color || '#fff'; cc.fillText(s, w / 2, h / 2 + 1);
    });
  };

  A.decal = function (s) {
    const c = A.ctx;
    c.font = '900 46px "Segoe UI", system-ui, sans-serif';
    const w = Math.ceil(c.measureText(s).width) + 16, h = 64;
    return A.add('decal:' + s, w, h, (cc) => {
      cc.font = '900 46px "Segoe UI", system-ui, sans-serif'; cc.textAlign = 'center'; cc.textBaseline = 'middle';
      cc.fillStyle = '#fff'; cc.fillText(s, w / 2, h / 2);
    });
  };

  A.FAM = FAM;
  A.AUX = AUX;
})();
