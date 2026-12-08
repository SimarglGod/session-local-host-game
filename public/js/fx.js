/* СЕССИЯ — эффекты: частицы, кольца, числа урона, тряска и вспышки. Всё в пулах фиксированного размера. */
(function () {
  'use strict';
  const G = window.G;
  const CAP = 4096, TCAP = 96, RCAP = 160;
  const F = (G.fx = {
    n: 0, x: new Float32Array(CAP), y: new Float32Array(CAP), vx: new Float32Array(CAP), vy: new Float32Array(CAP),
    life: new Float32Array(CAP), max: new Float32Array(CAP), size: new Float32Array(CAP), col: new Array(CAP),
    rings: [], texts: [], shake: 0, flash: 0, hurt: 0,
    decor: 1,        // bounded decorative ally trails; never affects damage or warning contours
    q: 1,            // качество декоративных эффектов (0..1), адаптируется по времени кадра
    set: { particles: 1, numbers: true, shake: 1, flashes: 1, ally: 0.6 },
  });
  for (let i = 0; i < RCAP; i++) F.rings.push({ x: 0, y: 0, r0: 0, r1: 0, life: 0, max: 1, col: null, w: 4, add: false });
  for (let i = 0; i < TCAP; i++) F.texts.push({ x: 0, y: 0, vy: 0, life: 0, max: 1, s: '', col: null, size: 14 });
  let ri = 0, ti = 0;

  F.reset = function () { F.n = 0; for (const r of F.rings) r.life = 0; for (const t of F.texts) t.life = 0; F.shake = 0; F.flash = 0; F.hurt = 0; };

  F.spawn = function (x, y, vx, vy, life, size, col) {
    if (F.n >= CAP) return;
    const i = F.n++;
    F.x[i] = x; F.y[i] = y; F.vx[i] = vx; F.vy[i] = vy; F.life[i] = life; F.max[i] = life; F.size[i] = size; F.col[i] = col;
  };

  F.burst = function (x, y, n, col, speed, size, life) {
    n = Math.max(1, Math.round(n * F.q * F.set.particles));
    for (let i = 0; i < n; i++) {
      const a = Math.random() * 6.2832, s = speed * (0.25 + Math.random() * 0.75);
      F.spawn(x, y, Math.cos(a) * s, Math.sin(a) * s, life * (0.6 + Math.random() * 0.4), size * (0.6 + Math.random() * 0.6), col);
    }
  };

  F.ring = function (x, y, r0, r1, life, col, w, add, sprite) {
    const r = F.rings[ri]; ri = (ri + 1) % RCAP;
    r.x = x; r.y = y; r.r0 = r0; r.r1 = r1; r.life = life; r.max = life; r.col = col; r.w = w || 5; r.add = !!add;
    r.sprite = sprite || 'ring';
  };

  F.text = function (x, y, s, col, size) {
    if (!F.set.numbers) return;
    const t = F.texts[ti]; ti = (ti + 1) % TCAP;
    t.x = x + (Math.random() - 0.5) * 18; t.y = y - 10; t.vy = -52; t.life = 0.7; t.max = 0.7; t.s = s; t.col = col; t.size = size || 14;
  };

  F.update = function (dt) {
    let i = 0;
    while (i < F.n) {
      F.life[i] -= dt;
      if (F.life[i] <= 0) {
        const l = --F.n;
        F.x[i] = F.x[l]; F.y[i] = F.y[l]; F.vx[i] = F.vx[l]; F.vy[i] = F.vy[l]; F.life[i] = F.life[l]; F.max[i] = F.max[l];
        F.size[i] = F.size[l]; F.col[i] = F.col[l];
        continue;
      }
      F.x[i] += F.vx[i] * dt; F.y[i] += F.vy[i] * dt;
      F.vx[i] *= 0.92; F.vy[i] *= 0.92;
      i++;
    }
    for (const r of F.rings) if (r.life > 0) r.life -= dt;
    for (const t of F.texts) if (t.life > 0) { t.life -= dt; t.y += t.vy * dt; }
    F.shake *= Math.pow(0.0015, dt);
    if (F.shake < 0.3) F.shake = 0;
    F.flash = Math.max(0, F.flash - dt * 2.5);
    F.hurt = Math.max(0, F.hurt - dt * 2.2);
  };

  /** Отрисовка всех эффектов (после снарядов). */
  F.draw = function () {
    const R = G.render, A = G.atlas.sprites;
    R.blend(true);
    for (const r of F.rings) {
      if (r.life <= 0) continue;
      const a = r.life / r.max, rr = r.r1 + (r.r0 - r.r1) * a;
      R.spr(A[r.sprite] || A.ring, r.x, r.y, rr * 2, rr * 2, 0, r.col, a * 0.9, 0);
    }
    const sp = A.glow;
    for (let i = 0; i < F.n; i++) {
      const a = F.life[i] / F.max[i], s = F.size[i] * (0.5 + a * 0.5);
      R.spr(sp, F.x[i], F.y[i], s, s, 0, F.col[i], a, 0);
    }
    R.blend(false);
    for (const t of F.texts) {
      if (t.life <= 0) continue;
      R.number(t.s, t.x, t.y, t.size, t.col, Math.min(1, t.life / t.max * 1.6));
    }
  };
})();
