/* СЕССИЯ — замер клиентской отрисовки на синтетической сцене.
   ?mode=2d — принудительно Canvas 2D. Результат: window.RESULT (массив). */
(function () {
  'use strict';
  const G = window.G, R = G.render, A = G.atlas;
  const CASES = [[100, 500], [300, 2000], [500, 5000], [1000, 10000]];
  const q = new URLSearchParams(location.search);
  const out = document.getElementById('out');
  A.init();
  R.init(document.getElementById('c'), q.get('mode') === '2d');
  R.resize();
  const shapes = ['circle', 'capsule', 'glow', 'diamond', 'star', 'square'];
  const cols = ['#ff5c7a', '#ffd24a', '#9be7ff', '#b388ff', '#7dffb0', '#ff9a3c'];
  const pk = [], et = [];
  for (let i = 0; i < 12; i++) { pk.push(A.pk(i, shapes[i % 6], cols[i % 6], '')); et.push(A.et(i, 'e' + i, i % 9, 'swarm', false)); }
  A.dev();
  const W = 2600, H = 1500;
  let en = [], pr = [], parts = [];
  function fill(ne, np) {
    en = []; pr = []; parts = [];
    for (let i = 0; i < ne; i++) en.push({ x: Math.random() * W, y: Math.random() * H, r: 9 + Math.random() * 14, s: et[i % 12], a: Math.random() * 6.28, hpf: Math.random() });
    for (let i = 0; i < np; i++) pr.push({ x: Math.random() * W, y: Math.random() * H, r: 5 + Math.random() * 6, s: pk[i % 12], a: Math.random() * 6.28, v: 200 + Math.random() * 400, t: i & 1 });
    for (let i = 0; i < 600; i++) parts.push({ x: Math.random() * W, y: Math.random() * H, s: 10 + Math.random() * 20, c: R.col(cols[i % 6]) });
  }
  const walls = [];
  for (let i = 0; i < 60; i++) walls.push([Math.random() * W, Math.random() * H, 80 + Math.random() * 240, 40]);
  const WHITE = R.WHITE, wallC = R.col('#2a3452'), red = R.col('#ff3d6e');
  let camX = 0, camY = 0;

  function draw(now) {
    const S = A.sprites, vw = innerWidth, vh = innerHeight;
    camX = (now * 0.05) % (W - vw); camY = (now * 0.03) % (H - vh);
    R.begin(camX, camY, vw, vh);
    R.floor();
    for (const w of walls) { R.rect(w[0], w[1], w[2], w[3], wallC, 1); R.rect(w[0], w[1], w[2], 5, wallC, 1); R.rect(w[0], w[1] + w[3] - 5, w[2], 5, wallC, 1); }
    for (let i = 0; i < 20; i++) { const x = (i * 397) % W, y = (i * 613) % H; R.spr(S.zone, x, y, 220, 220, 0, red, 0.2, 0); R.spr(S.ring, x, y, 220, 220, 0, red, 0.7, 0); }
    R.spr(S.dev, 1300, 750, 140, 140, 0, WHITE, 1, 0);
    for (const e of en) {
      R.spr(S.shadow, e.x, e.y + e.r * 0.75, e.r * 1.9, e.r * 0.76, 0, WHITE, 0.75, 0);
      R.spr(e.s, e.x, e.y, e.r * 2, e.r * 2, e.a, WHITE, 1, 0);
      R.rect(e.x - e.r, e.y - e.r - 9, e.r * 2, 4, wallC, 0.8);
      R.rect(e.x - e.r, e.y - e.r - 9, e.r * 2 * e.hpf, 4, red, 1);
    }
    R.blend(true);
    for (const p of parts) R.spr(S.glow, p.x, p.y, p.s, p.s, 0, p.c, 0.8, 0);
    R.blend(false);
    for (const p of pr) R.spr(p.s, p.x, p.y, p.r * 2.6, p.r * 2.6, p.a, WHITE, p.t ? 1 : 0.6, 0);
    R.number('12345', 1300, 700, 16, WHITE, 1);
    R.flush();
  }

  function stats(a, cpu) {
    a = a.slice().sort((x, y) => x - y);
    cpu = cpu.slice().sort((x, y) => x - y);
    const qq = (p, v) => v[Math.min(v.length - 1, Math.floor(v.length * p))];
    // 1% low: средняя частота кадров по самым медленным 1% кадров
    const slow = a.slice(-Math.max(1, Math.floor(a.length * 0.01)));
    const low1 = +(1000 / (slow.reduce((x, y) => x + y, 0) / slow.length)).toFixed(1);
    return { frames: a.length, fps: +(1000 / (a.reduce((x, y) => x + y, 0) / a.length)).toFixed(1), low1: low1, med: +qq(0.5, a).toFixed(2), p95: +qq(0.95, a).toFixed(2), p99: +qq(0.99, a).toFixed(2), max: +a[a.length - 1].toFixed(2),
      cpu_med: +qq(0.5, cpu).toFixed(2), cpu_p95: +qq(0.95, cpu).toFixed(2), cpu_p99: +qq(0.99, cpu).toFixed(2), inst: R.inst, calls: R.calls };
  }

  const RESULT = (window.RESULT = []);
  let ci = 0;
  function next() {
    if (ci >= CASES.length) { out.textContent = 'Готово. window.RESULT:\n' + JSON.stringify(RESULT, null, 1); return; }
    const c = CASES[ci];
    fill(c[0], c[1]);
    const times = [], cpu = [];
    let last = performance.now(), t0 = last;
    out.textContent = 'Замер ' + R.mode + ': ' + c[0] + ' врагов, ' + c[1] + ' снарядов…';
    function f(now) {
      const d0 = performance.now();
      draw(now);
      const d1 = performance.now();
      if (now - t0 > 1500) { times.push(now - last); cpu.push(d1 - d0); }       // прогрев не считаем
      last = now;
      if (now - t0 < 6000) requestAnimationFrame(f);
      else {
        const s = stats(times, cpu);
        s.enemies = c[0]; s.projectiles = c[1]; s.mode = R.mode; s.vp = innerWidth + 'x' + innerHeight;
        RESULT.push(s);
        out.textContent = JSON.stringify(s);
        ci++;
        next();
      }
    }
    requestAnimationFrame(f);
  }
  setTimeout(next, 13000);     // пауза после загрузки страницы: первый кадр может быть длинным из-за инициализации браузера
})();
