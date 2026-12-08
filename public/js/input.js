/* СЕССИЯ — ввод: клавиатура и мышь, переназначение клавиш, отправка команд на сервер 30 раз в секунду. */
(function () {
  'use strict';
  const G = window.G;
  const DEF = { up: 'KeyW', down: 'KeyS', left: 'KeyA', right: 'KeyD', shift: 'ShiftLeft', q: 'KeyQ', reload: 'KeyR',
    use: 'KeyE', dismantle: 'KeyX', reward: 'KeyC', chat: 'Enter', stats: 'Tab', menu: 'Escape', perf: 'F3', sbx: 'F2', mute: 'KeyM', ping: 'KeyT' };
  const NAMES = { up: 'Вверх', down: 'Вниз', left: 'Влево', right: 'Вправо', shift: 'Shift (способность)', q: 'Q (действие)',
    reload: 'R (перезарядка)', use: 'E (взаимодействие)', dismantle: 'Убрать постройку или агента', reward: 'Открыть награду',
    chat: 'Чат', stats: 'Характеристики', menu: 'Меню', perf: 'Панель производительности',
    sbx: 'Песочница', mute: 'Звук', ping: 'Позвать на помощь' };
  const I = (G.input = { keys: {}, mouse: { x: innerWidth / 2, y: innerHeight / 2, l: false, r: false }, bind: Object.assign({}, DEF),
    seq: 0, pend: { shift: false, q: false, reload: false, dismantle: false, fire: false, alt: false },
    chat: false, waiting: null, acc: 0, elapsed: 0, NAMES: NAMES });

  try {
    const s = JSON.parse(localStorage.getItem('sess_keys') || '{}');
    for (const k in DEF) if (typeof s[k] === 'string') I.bind[k] = s[k];
  } catch (e) { /* хранилище недоступно */ }

  I.save = function () { try { localStorage.setItem('sess_keys', JSON.stringify(I.bind)); } catch (e) { /* не сохранилось */ } };
  I.keyName = function (code) {
    if (!code) return '—';
    return code.replace(/^Key/, '').replace(/^Digit/, '').replace('ShiftLeft', 'Shift').replace('ShiftRight', 'RShift')
      .replace('ControlLeft', 'Ctrl').replace('AltLeft', 'Alt').replace('Arrow', '');
  };

  I.setChat = function (on) {
    I.chat = on;
    const el = document.getElementById('chatinput');
    el.classList.toggle('hidden', !on);
    if (on) { I.reset(); el.value = ''; el.focus(); } else el.blur();
  };

  window.addEventListener('keydown', (e) => {
    const tg = e.target;
    if (tg && tg.getClientRects?.().length && (tg.tagName === 'INPUT' || tg.tagName === 'SELECT' || tg.tagName === 'TEXTAREA' || tg.isContentEditable)) {
      if (I.chat && tg.id === 'chatinput') {
        if (e.key === 'Enter') { const v = tg.value.trim(); if (v) G.net.send({ t: 'chat', msg: v }); I.setChat(false); e.preventDefault(); }
        else if (e.key === 'Escape') I.setChat(false);
      }
      return;
    }
    const c = e.code, b = I.bind;
    if (I.waiting) {
      if (c !== 'Escape') { I.bind[I.waiting] = c; I.save(); }
      I.waiting = null;
      if (G.ui) G.ui.renderSettings();
      e.preventDefault();
      return;
    }
    if (I.chat) return;
    if (c === b.up || c === b.down || c === b.left || c === b.right || c.startsWith('Arrow') || c === 'Space' || c === 'Tab') e.preventDefault();
    if (e.repeat) return;
    if ((c === b.reward || (b.reward === 'KeyC' && /^[cс]$/iu.test(e.key))) && G.ui && G.world.phase >= 1 && G.world.phase <= 3) {
      e.preventDefault(); G.ui.toggleCards(); return;
    }
    I.keys[c] = true;
    if (c === b.shift || c === 'ShiftRight') I.pend.shift = true;
    else if (c === b.q) I.pend.q = true;
    else if (c === b.dismantle) I.pend.dismantle = true;
    else if (c === b.reload) I.pend.reload = true;
    else if (c === b.chat) { I.setChat(true); e.preventDefault(); }
    else if (c === b.menu) { if (G.ui) G.ui.toggleSettings(); }
    else if (c === b.perf) { if (G.ui) G.ui.togglePerf(); }
    else if (c === b.sbx) { if (G.ui) G.ui.toggleSandbox(); }
    else if (c === b.mute) { if (G.audio) G.audio.toggle(); }
    else if (c === b.ping) G.net.send({ t: 'ping' });
    else if (c === b.stats) { if (G.ui) G.ui.showStats(true); }
    else if (c === 'Digit1' || c === 'Digit2' || c === 'Digit3' || c === 'Numpad1' || c === 'Numpad2' || c === 'Numpad3') {
      if (G.ui) G.ui.pickCard(+c.slice(-1) - 1);
    }
  });
  window.addEventListener('keyup', (e) => {
    I.keys[e.code] = false;
    if (e.code === I.bind.stats && G.ui) G.ui.showStats(false);
  });
  I.reset = function () {
    for (const k in I.keys) I.keys[k] = false;
    for (const k in I.pend) I.pend[k] = false;
    I.mouse.l = I.mouse.r = false;
  };
  window.addEventListener('blur', I.reset);
  document.addEventListener('visibilitychange', () => { if (document.hidden) I.reset(); });
  window.addEventListener('mousemove', (e) => { I.mouse.x = e.clientX; I.mouse.y = e.clientY; });
  window.addEventListener('mousedown', (e) => {
    if (G.audio) G.audio.init();
    const t = e.target;
    if (!t || t.id !== 'c' || I.chat || (G.ui && G.ui.modal())) return;
    I.mouse.x = e.clientX; I.mouse.y = e.clientY;
    if (e.button === 0) { I.pend.fire = !I.mouse.l; I.mouse.l = true; }
    else if (e.button === 2) { I.pend.alt = !I.mouse.r; I.mouse.r = true; }
  });
  window.addEventListener('mouseup', (e) => { if (e.button === 0) I.mouse.l = false; else if (e.button === 2) I.mouse.r = false; });
  window.addEventListener('contextmenu', (e) => { if (e.target && e.target.tagName === 'CANVAS') e.preventDefault(); });
  window.addEventListener('wheel', (e) => {
    if (e.target?.id !== 'c' || (G.ui && G.ui.modal())) return;
    e.preventDefault();
    G.cam.zoom = Math.max(0.65, Math.min(1.45, G.cam.zoom * (e.deltaY > 0 ? 0.9 : 1 / 0.9)));
  }, { passive: false });

  I.cursor = function () {
    const bounds = document.getElementById('c').getBoundingClientRect();
    const cam = G.cam;
    return [cam.x + (I.mouse.x - bounds.left) * cam.vw / bounds.width,
      cam.y + (I.mouse.y - bounds.top) * cam.vh / bounds.height];
  };

  /** Формирует и отправляет команду ввода; движение предсказывается локально. */
  I.send = function (dt) {
    const W = G.world, b = I.bind, k = I.keys, N = G.net;
    if (!N.connected || !N.me || W.phase < 1 || W.phase > 3) { I.acc = I.elapsed = 0; return; }
    I.acc += dt; I.elapsed += dt;
    if (I.acc + 0.0005 < W.INPUT_DT) return;
    const elapsed = Math.min(0.1, I.elapsed);
    I.acc = Math.max(0, I.acc - W.INPUT_DT) % W.INPUT_DT;
    I.elapsed = 0;
    const blocked = I.chat || (G.ui && G.ui.modal());
    let mx = 0, my = 0;
    if (!blocked) {
      mx = ((k[b.right] || k.ArrowRight) ? 1 : 0) - ((k[b.left] || k.ArrowLeft) ? 1 : 0);
      my = ((k[b.down] || k.ArrowDown) ? 1 : 0) - ((k[b.up] || k.ArrowUp) ? 1 : 0);
    }
    const [ax, ay] = I.cursor();
    const cam = G.cam, me = W.players.get(N.me);
    const center = { x: cam.x + cam.vw / 2, y: cam.y + cam.vh / 2 };
    if (me && !(me.fl & 7)) W.playerPosition(me, G.rt || W.time, center);
    const m = { t: 'in', mx: mx, my: my, a: +Math.atan2(ay - center.y, ax - center.x).toFixed(3),
      ax: Math.round(ax), ay: Math.round(ay),
      f: I.mouse.l && !blocked, alt: I.mouse.r && !blocked, use: !!k[b.use] && !blocked, seq: ++I.seq };
    for (const [action, field] of [['shift', 'sh'], ['q', 'q'], ['reload', 'rl'], ['dismantle', 'x'], ['fire', 'fp'], ['alt', 'ap']]) {
      if (I.pend[action] && !blocked) m[field] = 1;
      I.pend[action] = false;
    }
    if (!N.send(m)) return;
    if (me && !(me.fl & 7) && !W.paused && W.pred.ok) {
      W.pred.inputs.push({ seq: m.seq, mx: mx, my: my, dt: elapsed });
      if (W.pred.inputs.length > 240) W.pred.inputs.shift();
      W.predStep(mx, my, elapsed);
    }
  };
})();
