/* СЕССИЯ — интерфейс: лобби, HUD, карточки улучшений, магазин, характеристики, настройки, песочница. */
(function () {
  'use strict';
  const G = window.G;
  const $ = (id) => document.getElementById(id);
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const RAR = ['#b0b8c8', '#5ee6a0', '#5aa9ff', '#c77dff', '#ffd24a'];
  const RARN = ['Обычное', 'Необычное', 'Редкое', 'Эпическое', 'Легендарное'];
  const SRC = { wave: 'Награда за завершение волны', project: 'Награда за проект', boss: 'Награда за преподавателя',
    shop0: 'Базовый пакет', shop1: 'Продвинутый пакет', shop2: 'Экспериментальный пакет' };
  const STAGES = ['Спокойствие', 'Терпение', 'Раздражение', 'Превозмогание', 'Одурманенность', 'Страдание', 'Мучение',
    'Адская пытка', 'Полный моральный распад'];
  const STAT = { max_hp: 'Максимальное здоровье', armor: 'Броня', regen: 'Регенерация в секунду', speed: 'Скорость передвижения',
    dmg: 'Общий урон', rate: 'Частота основных атак', proj_speed: 'Скорость снарядов', proj_count: 'Снарядов в залпе',
    proj_size: 'Размер снарядов', range: 'Дальность', mag: 'Магазин', reload: 'Скорость перезарядки', charges: 'Заряды',
    charge_regen: 'Восстановление зарядов', cdr: 'Скорость восстановления способностей', buff: 'Сила положительных эффектов',
    debuff: 'Сила отрицательных эффектов', cc_res: 'Сопротивление контролю', heal: 'Получаемое лечение',
    barrier: 'Прочность барьеров', lifesteal: 'Вампиризм', dmg_elite: 'Урон по тяжёлым', dmg_norm: 'Урон по обычным' };
  const PACKS = [['Базовый пакет', 'обычное и необычное'], ['Продвинутый пакет', 'необычное, редкое, эпическое'],
    ['Экспериментальный пакет', 'редкое, эпическое, легендарное']];
  const iconPath = (name) => '/assets/icons/' + name + '.svg';
  const portraitPath = (id) => 'assets/players/' + (id === 'spammer' ? 'spamer' : id) + '.svg';
  const GRAPHICS = {
    normal: { particles: 1, ally: 0.6, numbers: true, flashes: 1, fps: 0, renderScale: 1, dprCap: 2 },
    low: { particles: 0.25, ally: 0.6, numbers: false, flashes: 0.2, fps: 60, renderScale: 0.75, dprCap: 1 },
  };
  function normalizeSettings(saved) {
    const out = { ...GRAPHICS.normal, zoom: 1 };
    if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return out;
    for (const [k, lo, hi] of [['particles', 0, 1], ['ally', 0.1, 1], ['flashes', 0, 1],
      ['zoom', 0.65, 1.45], ['renderScale', 0.5, 1], ['dprCap', 1, 2]]) {
      if (typeof saved[k] === 'number' && Number.isFinite(saved[k])) out[k] = Math.max(lo, Math.min(hi, saved[k]));
    }
    if ([0, 30, 60].includes(saved.fps)) out.fps = saved.fps;
    if (typeof saved.numbers === 'boolean') out.numbers = saved.numbers;
    return out;
  }
  const U = (G.ui = { myCls: '', joined: false, lobby: [], host: 0, cfg: { mode: 'session', map: 'campus', bots: 0 }, defs: null,
    you: null, cards: null, cardsOpen: false, shopOpen: false, cardSet: 0, end: null, names: new Map(), lastHud: 0, lastBreak: 0, annUntil: 0, perfOn: false,
    statsOn: false, sbxOn: false, setOn: false, tx: 0, ak: [''], cache: {}, miniBg: null, ready: {},
    set: normalizeSettings(null) });
  try {
    const s = JSON.parse(localStorage.getItem('sess_set') || '{}');
    U.set = normalizeSettings(s);
    U.myCls = localStorage.getItem('sess_cls') || '';
  } catch (e) { /* хранилище недоступно */ }
  U.normalizeSettings = normalizeSettings;
  U.graphicsPreset = function () {
    return Object.keys(GRAPHICS).find(name => Object.keys(GRAPHICS[name]).every(k => U.set[k] === GRAPHICS[name][k])) || 'custom';
  };
  U.setGraphicsPreset = function (name) {
    if (!Object.hasOwn(GRAPHICS, name)) return;
    Object.assign(U.set, GRAPHICS[name]);
    U.saveSet(); U.applySet(); U.renderSettings();
  };
  U.saveSet = function () { try { localStorage.setItem('sess_set', JSON.stringify(U.set)); } catch (e) { /* не сохранилось */ } };

  function set(id, text) {
    if (U.cache[id] !== text) { U.cache[id] = text; $(id).textContent = text; }
  }
  function html(id, h) {
    if (U.cache[id] !== h) { U.cache[id] = h; $(id).innerHTML = h; }
  }
  function clsName(c) { const d = U.defs && U.defs.cls.find((x) => x[0] === c); return d ? d[1] : c; }
  function clsColor(c) { const d = U.defs && U.defs.cls.find((x) => x[0] === c); return d ? d[2] : '#fff'; }
  function pname(id) { const p = U.lobby.find((q) => q.id === id); return p ? p.name : '?'; }
  U.pname = pname;
  U.clsName = clsName;
  U.clsColor = clsColor;
  U.STAGES = STAGES;

  // ------------------------------------------------------------------ инициализация
  U.init = function () {
    $('name').value = G.net.name;
    $('skill-help-button').onclick = () => U.showSkillHelp();
    $('joinbtn').onclick = () => { G.audio.init(); G.net.join(($('name').value || '').trim().slice(0, 16) || 'Студент', U.myCls); };
    $('name').addEventListener('keydown', (e) => { if (e.key === 'Enter') $('joinbtn').click(); });
    $('startbtn').onclick = () => { G.audio.init(); G.net.send({ t: 'start' }); };
    $('setbtn').onclick = () => U.toggleSettings();
    $('again').onclick = () => { U.end = null; G.net.send({ t: 'restart' }); };
    ['mode', 'map', 'bots', 'difficulty'].forEach((id) => $(id).addEventListener('change', () => {
      if (U.host === G.net.me) G.net.send({ t: 'cfg', mode: $('mode').value, map: $('map').value, bots: +$('bots').value, difficulty: $('difficulty').value });
    }));
    $('cls').addEventListener('click', (e) => {
      const el = e.target.closest('.cls');
      if (!el) return;
      U.myCls = el.dataset.c;
      try { localStorage.setItem('sess_cls', U.myCls); } catch (er) { /* не сохранилось */ }
      renderCls('cls', null);
    });
    $('cls2').addEventListener('click', (e) => {
      const el = e.target.closest('.cls');
      if (!el || el.classList.contains('taken')) return;
      G.net.send({ t: 'cls', cls: el.dataset.c });
    });
    $('cards').addEventListener('click', (e) => {
      if (e.target.closest('.close-cards')) { U.toggleCards(); return; }
      const el = e.target.closest('.card'); if (el) U.pickCard(+el.dataset.i);
    });
    $('reward-button').onclick = () => U.toggleCards();
    $('shop-button').onclick = () => { U.shopOpen = true; U.renderBreak(G.world.players.get(G.net.me)); $('shop-button').classList.add('hidden'); };
    $('break').addEventListener('click', (e) => {
      const el = e.target.closest('[data-act]');
      if (!el) return;
      const act = el.dataset.act;
      if (act === 'close-shop') { U.shopOpen = false; $('break').classList.add('hidden'); $('shop-button').classList.remove('hidden'); if (document.activeElement?.closest('#break')) document.activeElement.blur(); }
      else if (act === 'buy' && !el.classList.contains('off')) G.net.send({ t: 'buy', pack: +el.dataset.p, tx: ++U.tx });
      else if (act === 'give') {
        const n = Math.floor(+$('giveN').value);
        if (n > 0) G.net.send({ t: 'give', to: +$('giveTo').value, n: n, tx: ++U.tx });
      } else if (act === 'ready') G.net.send({ t: 'ready', v: el.dataset.v !== '1' });
      else if (act === 'pause') G.net.send({ t: 'pause' });
    });
    $('settings').addEventListener('input', (e) => {
      const el = e.target;
      if (!el.dataset.k) return;
      const k = el.dataset.k;
      U.set[k] = el.type === 'checkbox' ? el.checked : +el.value;
      U.set = normalizeSettings(U.set);
      U.saveSet();
      U.applySet();
      const label = $('graphics-preset');
      if (label) label.textContent = { normal: 'Обычный', low: 'Слабый ПК', custom: 'Свои настройки' }[U.graphicsPreset()];
    });
    $('settings').addEventListener('click', (e) => {
      const preset = e.target.closest('[data-preset]');
      if (preset) { U.setGraphicsPreset(preset.dataset.preset); return; }
      const el = e.target.closest('[data-k]');
      if (el && el.tagName === 'KBD') { G.input.waiting = el.dataset.k; U.renderSettings(); }
      else if (e.target.id === 'setclose') U.toggleSettings();
      else if (e.target.id === 'set2d') { try { localStorage.setItem('sess_renderer', G.render.mode === 'webgl2' ? '2d' : ''); } catch (er) { /* не сохранилось */ } location.reload(); }
    });
    $('sandbox').addEventListener('click', (e) => {
      const el = e.target.closest('[data-cmd]');
      if (!el) return;
      const cmd = el.dataset.cmd, m = { t: 'sbx', cmd: cmd };
      if (cmd === 'give') { m.id = $('sbUp').value.trim(); m.n = +$('sbLevels').value || 1; }
      else if (cmd === 'rand') m.n = +$('sbN').value || 10;
      else if (cmd === 'enemy') { m.type = +$('sbEt').value; m.n = +$('sbCnt').value || 10; }
      else if (cmd === 'boss') { m.stage = +$('sbBoss').value; m.attack = $('sbAttack').value; }
      else if (cmd === 'wave') m.wave = +$('sbWave').value || 1;
      else if (cmd === 'scenario') m.name = el.dataset.s;
      else if (cmd === 'god') m.v = el.dataset.v !== '1';
      else if (cmd === 'stat') { m.k = el.dataset.k; m.v = +$('sbStat').value || 1; }
      else if (cmd === 'upall') m.cls = $('sbUpCls').value;
      else if (cmd === 'money') m.n = +$('sbMoney').value || 500;
      else if (cmd === 'close') { U.toggleSandbox(); return; }
      G.net.send(m);
    });
    fetch('/defs').then((r) => r.json()).then((d) => { if (!U.joined) { U.defs = d; U.buildDefs(); } }).catch(() => {});
    U.applySet();
  };

  U.applySet = function () {
    U.set = normalizeSettings(U.set);
    const F = G.fx, s = U.set;
    F.set.particles = s.particles; F.set.ally = s.ally; F.set.numbers = s.numbers; F.set.flashes = s.flashes;
    G.cam.zoom = s.zoom;
    G.render.renderScale = s.renderScale; G.render.dprCap = s.dprCap;
    if (G.render.canvas) G.render.resize();
  };

  /** Спрайты из таблиц сервера. */
  U.buildDefs = function () {
    const A = G.atlas, d = U.defs;
    d.pk.forEach((p, i) => A.pk(i, p[2], p[3], p[4]));
    for (const e of d.et) A.et(e[0], e[1], e[3], e[7], (e[6] & 2) !== 0);
    d.cls.forEach((c, i) => A.pl(i, c[1], c[2]));
    const AG = [[4, 'Ш', '#c9b6ff'], [8, 'Т', '#9f86e8'], [16, 'С', '#e0d4ff'], [32, 'М', '#7ee0a0'], [64, 'З', '#7db7ff'], [128, 'У', '#ffd24a'], [256, 'Д', '#ff8a9c'], [512, 'В', '#ff9a3c']];
    for (const a of AG) A.ag(a[0], a[1], a[2]);
    const ST = ['#ffd84a', '#ff9a3c', '#ff5c7a', '#5ee6a0', '#7db7ff', '#c4b5fd', '#fcd34d', '#9be7ff'];
    for (let i = 0; i < 8; i++) A.st(i, ST[i]);
    A.dev();
    A.loadArt(d);
    $('mode').innerHTML = d.modes.map((m) => '<option value="' + m[0] + '">' + esc(m[1]) + '</option>').join('');
    $('map').innerHTML = d.maps.map((m) => '<option value="' + m[0] + '">' + esc(m[1]) + '</option>').join('');
    $('bots').innerHTML = [0, 1, 2, 3, 4, 5, 6, 7].map((n) => '<option value="' + n + '">' + n + '</option>').join('');
    const names = {easy:'Лёгкая', normal:'Обычная', hard:'Сложная', nightmare:'Кошмар'};
    $('difficulty').innerHTML = (d.difficulties || ['normal']).map(k => '<option value="' + esc(k) + '">' + esc(names[k] || k) + '</option>').join('');
    if ($('sbEt')) {
      $('sbEt').innerHTML = d.et.filter((e) => !(e[6] & 2)).map((e) => '<option value="' + e[0] + '">' + esc(e[2]) + '</option>').join('');
      $('sbBoss').innerHTML = d.et.filter((e) => e[6] & 2).map((e) => '<option value="' + (e[3] + 1) + '">' + esc(e[2]) + '</option>').join('');
      $('sbUpCls').innerHTML = d.cls.map((c) => '<option value="' + c[0] + '">' + esc(c[1]) + '</option>').join('');
    }
    if (!U.myCls || !d.cls.find((c) => c[0] === U.myCls)) U.myCls = d.cls[0][0];
    renderCls('cls', null);
    if (U.joined) U.renderLobby();
  };

  function renderCls(id, taken) {
    if (!U.defs) return;
    const me = U.lobby.find((p) => p.id === G.net.me);
    const cur = taken ? (me ? me.cls : '') : U.myCls;
    $(id).innerHTML = U.defs.cls.map((c) => {
      const tk = taken && taken[c[0]] !== undefined && taken[c[0]] !== G.net.me;
      return '<div class="cls' + (c[0] === cur ? ' sel' : '') + (tk ? ' taken' : '') + '" data-c="' + c[0] + '" style="--c:' + c[2] + '">' +
        '<img src="' + portraitPath(c[0]) + '" alt=""><b>' + esc(c[1]) + '</b><i>' + esc(c[4]) + '</i><small>' + esc(c[3]) + '</small></div>';
    }).join('');
  }

  // ------------------------------------------------------------------ сообщения сервера
  G.net.on.welcome = (m) => {
    G.net.me = m.id; G.net.lan = m.lan || []; G.net.port = m.port;
    U.defs = m.defs; U.world = m.world;
    const timing = m.defs.timing;
    if (timing?.simulationHz > 0 && timing.snapshotHz > 0) {
      G.world.INPUT_DT = 1 / timing.simulationHz;
      G.world.DT = 1 / timing.snapshotHz;
      G.world.INTERP = Math.max(0.03, G.world.DT * 1.5);
    }
    U.miniBg = null;
    G.world.clear();
    G.world.time = 0; G.world.tick = 0; G.world.phase = 0;
    G.net.minOff = Infinity;
    U.reward = null; U.showCards(null); U.cardPhase = null;
    U.syncCombatHud();
    G.world.setMap(m.world);
    for (const decal of m.world.decals) G.atlas.decal(decal[2]);
    U.buildDefs();
    U.joined = true;
    U.sync();
  };
  G.net.on.map = (m) => {
    U.world = m.world;
    U.miniBg = null;
    G.world.setMap(m.world);
    for (const decal of m.world.decals) G.atlas.decal(decal[2]);
  };
  G.net.on.lobby = (m) => {
    U.lobby = m.players; U.host = m.host; U.cfg = m.cfg; U.paused = m.paused;
    const phase = G.world.PH.indexOf(m.phase);
    if (phase >= 0) G.world.phase = phase;
    if (phase === 0) { G.world.clear(); G.world.time = 0; U.syncCombatHud(); }
    U.ready = {};
    for (const p of U.lobby) U.ready[p.id] = !!p.ready;
    const me = U.lobby.find((p) => p.id === G.net.me);
    if (me) U.myCls = me.cls;
    U.renderLobby();
    U.sync();
  };
  G.net.on.you = (m) => {
    U.you = m;
    U.tx = Math.max(U.tx, m.tx || 0);
    for (const u of m.ups) U.names.set(u[0], [u[1], u[2]]);
    for (const k in STAT) { const v = m.stats.find((s) => s[0] === k); U.you.stat = U.you.stat || {}; if (v) U.you.stat[k] = v[1]; }
    if (U.you.stat?.speed > 0) G.world.pred.speed = U.you.stat.speed;
    if (U.statsOn) U.renderStats();
    U.renderUps();
  };
  G.net.on.cards = (m) => {
    const same = U.reward?.s === m.s;
    U.reward = m.c?.length ? m : null;
    const phase = G.world.phase;
    if (U.cardsOpen || (phase === 3 && U.reward && !same)) U.openCards();
    else U.showCards(null);
    U.rewardButton();
  };
  G.net.on.control_notice = (m) => {
    set('control-notice', m.msg);
    U.noticeUntil = performance.now() + 2300;
  };
  G.net.on.nope = (m) => U.sys(m.msg);
  G.net.on.ak = (m) => { U.ak = m.k; };
  G.net.on.projectiles = (m) => {
    for (const [id, kind, x0, y0, vx, vy, r] of m.items) {
      G.world.projs.set(id, { id, kind, x0, y0, vx, vy, r, team: m.team, t0: m.time, tEnd: 1e9 });
    }
  };
  G.net.on.end = (m) => { U.end = m; U.renderEnd(); };
  G.net.on.full = () => { U.joined = false; G.net.wantJoin = false; U.onConn('Игра уже идёт или все места заняты. Попроси хоста вернуть всех в лобби.'); U.sync(); };

  U.onConn = function (msg) { $('conn').textContent = msg || ''; };

  U.sync = function () {
    const ph = G.world.phase, inGame = U.joined && ph !== 0;
    const ended = U.joined && (ph === 4 || ph === 5);
    $('lobby').classList.toggle('hidden', inGame);
    $('hud').classList.toggle('hidden', !inGame || ended);
    $('results').classList.toggle('hidden', !ended);
    $('join').classList.toggle('hidden', U.joined);
    $('room').classList.toggle('hidden', !U.joined);
    if (!inGame || ended) {
      U.showCards(null); U.shopOpen = false; U.cardPhase = null;
      $('break').classList.add('hidden'); $('shop-button').classList.add('hidden');
      if (!inGame) U.reward = null;
    }
    if (document.activeElement && !document.activeElement.getClientRects().length) document.activeElement.blur();
    U.rewardButton();
    U.syncCombatHud();
    if (ended) U.renderEnd();
  };

  U.renderLobby = function () {
    if (!U.defs) return;
    const isHost = U.host === G.net.me && U.joined;
    $('pl').innerHTML = U.lobby.map((p) => '<div><i style="background:' + clsColor(p.cls) + '"></i><span>' + esc(p.name) +
      (p.id === G.net.me ? ' (ты)' : '') + '</span><em>' + esc(clsName(p.cls)) + (p.bot ? ' · бот' : (p.id === U.host ? ' · хост' : '')) +
      (p.online ? '' : ' · отключился') + '</em></div>').join('');
    $('mode').value = U.cfg.mode; $('map').value = U.cfg.map; $('bots').value = String(U.cfg.bots);
    $('difficulty').value = U.cfg.difficulty || 'normal';
    $('mode').disabled = $('map').disabled = $('bots').disabled = $('difficulty').disabled = !isHost;
    $('startbtn').classList.toggle('hidden', !isHost);
    $('wait').textContent = isHost ? 'Ты хост: выбери режим и карту, нажми «Начать», когда все соберутся.' : 'Ждём, пока хост начнёт игру. Класс можно сменить кликом ниже.';
    const urls = G.net.lan.map((ip) => 'http://' + ip + ':' + G.net.port);
    $('addr').innerHTML = (urls.length ? 'Друзья открывают в браузере:<br>' + urls.map((u) => '<b>' + u + '</b>').join('<br>')
      : 'Открой <b>http://localhost:' + G.net.port + '</b>') + '<div>Нужен только браузер. Клавиши: WASD, мышь, Shift, Q, R, E, Esc — настройки, F3 — производительность.</div>';
    const taken = {};
    for (const p of U.lobby) if (p.online || p.bot) taken[p.cls] = p.id;
    renderCls('cls2', taken);
  };

  // ------------------------------------------------------------------ карточки улучшений
  function upgradeIcon(u) {
    const text = u[1] + ' ' + u[2];
    if (/орбит/iu.test(text)) return 'orbit';
    if (/радиус/iu.test(text)) return 'radius';
    if (/барьер|щит/iu.test(text)) return 'barrier';
    if (/здоров|лечени/iu.test(text)) return 'health';
    if (/перезаряд|восстановлени/iu.test(text)) return 'cooldown';
    return U.defs?.skills?.[u[7]]?.[0]?.icon || 'damage';
  }

  U.showCards = function (c, s, src) {
    const box = $('cards');
    if (!c || !c.length) { U.cards = null; U.cardsOpen = false; box.classList.add('hidden'); box.innerHTML = ''; return; }
    if (!U.cardsOpen) G.input.reset();
    U.cardsOpen = true; U.cards = c; U.cardSet = s;
    box.classList.remove('hidden');
    box.innerHTML = '<h2 id="card-title">Выбери улучшение</h2>' + (SRC[src] ? '<p class="card-source">' + esc(SRC[src]) + '</p>' : '') +
      '<div class="card-options" style="--options:' + c.length + '">' + c.map((u, i) => {
        const level = u[6] === 1 ? '' : 'Уровень ' + (u[5] + 1) + (u[6] ? ' из ' + u[6] : '');
        const meta = [u[4] === 'tradeoff' ? 'Компромисс' : '', level].filter(Boolean).join(' · ');
        const desc = esc(u[2]).replace(/[+−-]?[0-9]+(?:[.,][0-9]+)?%/g, (value) => '<strong>' + value + '</strong>');
        return '<button type="button" class="card" data-i="' + i + '" style="--rc:' + RAR[u[3]] + '">' +
          '<span class="rar">' + RARN[u[3]] + '</span><img class="card-icon" src="' + iconPath(upgradeIcon(u)) + '" alt="">' +
          '<span class="name">' + esc(u[1]) + '</span><span class="desc">' + desc + '</span>' +
          (meta ? '<span class="lv">' + meta + '</span>' : '') + '<kbd class="key">' + (i + 1) + '</kbd></button>';
      }).join('') + '</div><p class="card-hint">Выбор мышью или клавишами ' + c.map((_, i) => i + 1).join(', ') + '</p><button type="button" class="ghost close-cards">Закрыть</button>';
    G.audio.play('card');
  };
  U.rewardButton = function () {
    const button = $('reward-button');
    const active = U.joined && G.world.phase >= 1 && G.world.phase <= 3;
    button.classList.toggle('hidden', !active);
    button.setAttribute('aria-expanded', String(U.cardsOpen));
    set('reward-button', (U.cardsOpen ? 'Свернуть' : 'Улучшения · ' + (U.reward ? 1 + (U.reward.queued || 0) : 0))
      + ' [' + G.input.keyName(G.input.bind.reward) + ']');
  };
  U.openCards = function () {
    if (U.reward) {
      const { c, s, src } = U.reward;
      U.showCards(c, s, src);
    } else {
      G.input.reset();
      U.cards = null; U.cardsOpen = true;
      const box = $('cards');
      box.classList.remove('hidden');
      box.innerHTML = '<h2 id="card-title">Улучшения</h2><p class="card-hint">Пока нет наград. Заверши волну, проект, победи преподавателя или купи пакет в магазине.</p><button type="button" class="ghost close-cards">Закрыть</button>';
    }
  };
  U.toggleCards = function () {
    if (!U.joined || G.world.phase < 1 || G.world.phase > 3) return;
    if (U.cardsOpen) U.showCards(null);
    else {
      if (U.setOn) U.toggleSettings();
      if (U.sbxOn) U.toggleSandbox();
      if (U.statsOn) U.showStats(false);
      document.activeElement?.blur();
      U.openCards();
      G.net.send({t: 'cards_state'}); // сервер — источник истины о наградах
    }
    U.rewardButton();
  };
  U.pickCard = function (i) {
    if (!U.cards || !U.cards[i]) return;
    const k = U.cards[i][0], s = U.cardSet;
    if (!G.net.send({ t: 'pick', k: k, s: s })) { U.sys('Нет связи с сервером'); return; }
    U.reward = null;
    U.showCards(null);
    U.rewardButton();
  };

  // ------------------------------------------------------------------ объявления и чат
  U.announce = function (main, sub) {
    $('ann-main').textContent = main;
    $('ann-sub').textContent = sub || '';
    const banner = $('announce'), combat = G.world.phase === 2;
    banner.classList.toggle('combat', combat);
    if (combat) {
      const top = $('top').getBoundingClientRect().bottom;
      const reward = $('reward-button').getBoundingClientRect().bottom;
      banner.style.top = `${Math.max(top, reward) + 10}px`;
    } else {
      banner.style.removeProperty('top');
    }
    banner.classList.add('show');
    U.annUntil = performance.now() + (combat ? 1500 : 2600);
  };
  U.line = function (h) {
    const d = document.createElement('div');
    d.innerHTML = h;
    const log = $('chatlog');
    log.appendChild(d);
    while (log.children.length > 8) log.firstChild.remove();
    setTimeout(() => { d.style.opacity = '0'; }, 7000);
    setTimeout(() => d.remove(), 7600);
  };
  U.sys = function (msg) { U.line('<span class="sys">' + esc(msg) + '</span>'); };
  U.chat = function (id, msg) {
    U.line('<b style="color:' + clsColor((U.lobby.find((p) => p.id === id) || {}).cls) + '">' + esc(pname(id)) + ':</b> ' + esc(msg));
  };

  // ------------------------------------------------------------------ HUD
  U.renderUps = function () {
    if (!U.you) return;
    const recent = U.you.ups.slice(-4);
    const remaining = U.you.ups.length - recent.length;
    html('ups', recent.map((u) => '<span style="color:' + RAR[u[2]] + '">' + esc(u[1]) + (u[3] > 1 ? ' ×' + u[3] : '') + '</span>').join('')
      + (remaining > 0 ? '<span>+' + remaining + ' · ' + esc(G.input.keyName(G.input.bind.stats)) + '</span>' : ''));
  };

  function pilotClass(cls) {
    if (U.pilotClass === cls[0]) return;
    U.pilotClass = cls[0];
    $('me').style.setProperty('--pilot', cls[2]);
    $('pilot-icon').src = portraitPath(cls[0]);
    set('pilot-class', cls[1]);
    const abilities = U.defs.skills[cls[0]];
    for (const [i, id] of ['ab-lmb', 'ab-rmb', 'ab-shift', 'ab-q'].entries()) {
      const el = $(id), ability = abilities[i];
      el.classList.toggle('hidden', !ability);
      if (!ability) continue;
      el.querySelector('img').src = iconPath(ability.icon);
      el.querySelector('span').textContent = ability.name;
      el.title = ability.short + '\n' + ability.detail;
      el.setAttribute('aria-label', ability.name + ': ' + ability.short);
      el.tabIndex = 0;
      el.setAttribute('role', 'button');
      el.onclick = () => U.showSkillHelp(i);
      el.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); U.showSkillHelp(i); } };
      el.querySelector('.skill-short')?.remove();
      const summary = document.createElement('small'); summary.className = 'skill-short'; summary.textContent = ability.short; el.appendChild(summary);
    }
  }

  U.showSkillHelp = function (selected = -1) {
    const panel = $('skill-help');
    if (selected === -1 && !panel.classList.contains('hidden')) { panel.classList.add('hidden'); return; }
    const id = U.you?.cls || U.myCls, skills = U.defs?.skills[id] || [];
    panel.innerHTML = '<button type="button" class="ghost" id="skill-help-close">Закрыть справку</button>' +
      skills.map((a, i) => {
        const values = U.you?.skills?.find(s => s.slot === a.slot);
        return '<article' + (i === selected ? ' class="selected"' : '') + '><b>' + esc(a.name) + '</b><p>' + esc(a.detail) + '</p>' +
          (values ? '<small>' + (values.cooldown ? 'Перезарядка: ' + values.cooldown + ' с. ' : '') +
          (values.duration ? 'Параметр времени: ' + values.duration + ' с. ' : '') + '</small>' : '') + '</article>';
      }).join('') + '<h4>Текущие параметры класса</h4>' + (U.you?.extra || []).map(([k, v]) => '<p>' + esc(k) + ': ' + esc(v) + '</p>').join('') +
      '<h4>Изученные улучшения</h4>' + (U.you?.ups || []).map(u => '<p><b>' + esc(u[1]) + ' ×' + u[3] + '</b>: ' + esc(u[4] || '') + '</p>').join('');
    panel.classList.remove('hidden');
    $('skill-help-close').onclick = () => panel.classList.add('hidden');
  };
  G.net.on.skill_state = (m) => {
    U.skillActive = m.active;
    const slots = ['primary', 'alt', 'shift', 'q'];
    for (const [i, id] of ['ab-lmb', 'ab-rmb', 'ab-shift', 'ab-q'].entries()) {
      const el = $(id), active = m.active[slots[i]];
      el.classList.toggle('active-skill', typeof active === 'number' && active > 0 || active === 'стрельба' || active === 'expand');
      let badge = el.querySelector('.skill-state');
      if (!badge) { badge = document.createElement('em'); badge.className = 'skill-state'; el.appendChild(badge); }
      badge.textContent = typeof active === 'number' ? 'Действует ' + active.toFixed(1) + ' с' : active === 'idle' || !active ? '' : active;
    }
  };

  // HUD должен обновляться из авторитетного снимка, даже если отрисовка мира дала ошибку.
  U.syncCombatHud = function () {
    const W = G.world, me = W.players.get(G.net.me);
    const active = W.phase >= 1 && W.phase <= 3;
    const down = active && me && (me.fl & 3);
    $('downed').classList.toggle('hidden', !down);
    if (down) set('downed', me.fl & 2 ? 'Возрождение будет в новой волне'
      : 'Ты лежишь! Союзник может спасти (E рядом). Осталось ' + Math.ceil(me.bleed / 255 * 30) + ' с');
    else set('downed', '');
    let h = '';
    if (active) for (const e of W.enemies.values()) {
      if (!(e.fl & 2) || e.hpf <= 0) continue;
      const ed = U.defs?.et[e.type];
      h += '<div class="boss" data-boss="' + e.id + '"><b>' + esc(ed ? ed[2].toUpperCase() : 'ПРЕПОДАВАТЕЛЬ') + '</b><div class="bar"><i style="width:' +
        (e.hpf * 100).toFixed(1) + '%"></i></div></div>';
    }
    html('bosses', h);
  };

  U.update = function (now) {
    if (U.annUntil && now > U.annUntil) { $('announce').classList.remove('show'); U.annUntil = 0; }
    if (U.perfOn && now - (U.lastPerf || 0) > 250) { U.lastPerf = now; $('perf').textContent = G.perf.text(); }
    if (now - U.lastHud < 100) return;
    U.lastHud = now;
    const W = G.world, ph = W.phase, N = G.net;
    if (!U.joined || ph === 0) return;
    if (U.cardPhase !== ph) {
      if (ph === 3) {
        U.shopOpen = true;
        if (U.reward && !U.cardsOpen) U.openCards();
      }
      if (ph < 1 || ph > 3) U.showCards(null);
      if (ph !== 3 && U.cfg.mode !== 'sandbox') U.shopOpen = false;
      U.cardPhase = ph;
      U.rewardButton();
    }
    const canShop = ph === 3 || (ph === 2 && U.cfg.mode === 'sandbox');
    $('shop-button').classList.toggle('hidden', !canShop || U.shopOpen);
    if (canShop && U.shopOpen) U.renderBreak(W.players.get(N.me));
    else $('break').classList.add('hidden');
    $('control-notice').classList.toggle('hidden', !(now < U.noticeUntil));
    const me = W.players.get(N.me);
    const total = U.cfg.mode === 'session' ? ' / 36' : '';
    const sandbox = U.cfg.mode === 'sandbox';
    set('wave', ph === 2 ? (sandbox ? 'Песочница' : 'Волна ' + W.wave + total) :
      ph === 3 ? 'Перерыв' : ph === 1 ? 'Подготовка' : ph === 4 ? 'Сессия закрыта' : 'Отчислены');
    set('sub', ph === 2 ? (sandbox ? (W.wave ? 'Волна ' + W.wave + ' · ' : '') + 'Враги ' + W.enemies.size : STAGES[W.stage] + ' · осталось ' + W.left)
      : ph === 3 ? (W.paused ? 'Пауза' : 'следующая волна через ' + Math.max(0, Math.ceil(W.phaseT)) + ' с')
      : ph === 1 ? 'старт через ' + Math.max(0, Math.ceil(W.phaseT)) + ' с' : '');
    set('map-name', U.defs.maps.find((m) => m[0] === U.cfg.map)?.[1] || 'Карта');
    // команда
    let h = '';
    const ps = [...W.players.values()].filter((p) => p.id !== N.me).sort((a, b) => a.id - b.id);
    $('team-panel').classList.toggle('hidden', !ps.length);
    for (const p of ps) {
      const f = Math.max(0, Math.min(1, p.hp / (p.mh || 1))), down = p.fl & 3;
      h += '<div class="tm' + (down ? ' down' : '') + '"' + (p.fl & 4 ? ' style="opacity:.45"' : '') + '><span class="dot" style="background:' +
        clsColor(U.defs.cls[p.cls][0]) + '"></span><span class="nm">' + esc(pname(p.id)) + '</span><span class="hp"><i style="width:' +
        (f * 100).toFixed(0) + '%;background:' + (f > 0.5 ? '#5ee6a0' : f > 0.25 ? '#ffd166' : '#ff5c7a') + '"></i></span><span class="sc">' +
        Math.floor(p.wallet) + '</span></div>';
    }
    html('team', h);
    // защищаемые объекты и проект
    h = '';
    for (const d of W.devs) {
      const nm = d.kind === 0 ? 'Синий разработчик' : ['Энергоузел', 'Станция', 'Сервер', 'Хранилище'][d.kind - 1];
      h += '<div class="dev' + (d.fl & 1 ? ' dead' : '') + '"><span>' + nm + '</span><div class="bar"><i style="width:' +
        (d.hp / d.mh * 100).toFixed(1) + '%"></i><u style="width:' + Math.min(100, d.sh / d.mh * 100).toFixed(1) + '%"></u></div><span>' +
        Math.ceil(d.hp) + (d.fl & 1 ? ' — уничтожен' : '') + '</span></div>';
    }
    h += '<div id="proj"><span><img src="assets/ui/project_done.svg" alt="">Проекты · ' + (W.stat.pdone || 0) + '</span><div class="bar"><i style="width:' +
      ((W.stat.proj || 0) * 100).toFixed(1) + '%"></i></div></div>';
    html('devs', h);
    // мой персонаж
    if (me) {
      const cls = U.defs.cls[me.cls];
      pilotClass(cls);
      const controls = $('class-controls');
      controls.classList.toggle('hidden', !me.modes);
      if (me.modes) {
        const build = cls[0] === 'deployer';
        const names = build ? U.defs.build.types.map(t => t[0]) : ['', 'Патруль', 'За владельцем', 'Сопровождение'];
        $('class-mode').title = names.filter((_, i) => me.modes & (1 << i)).join(' → ');
        set('class-mode', names[me.mode]);
        const x = G.input.keyName(G.input.bind.dismantle);
        set('class-action', U.controlHint || (x + (build ? ' · Демонтаж' : ' · Распустить')));
      }
      const f = Math.max(0, Math.min(1, me.hp / (me.mh || 1)));
      const hpbar = $('hpbar');
      hpbar.firstElementChild.style.width = (f * 100) + '%';
      hpbar.children[1].style.width = Math.min(100, me.bar / (me.mh || 1) * 100) + '%';
      hpbar.setAttribute('aria-valuenow', Math.ceil(me.hp));
      hpbar.setAttribute('aria-valuemax', Math.ceil(me.mh));
      set('hptext', Math.ceil(me.hp) + ' / ' + Math.ceil(me.mh) + (me.bar > 0 ? ' · барьер ' + Math.ceil(me.bar) : ''));
      let am = '';
      if (me.h1 > 0) am = me.h0.toFixed(me.h1 < 10 ? 1 : 0) + ' / ' + me.h1.toFixed(0) + (me.h2 > 0 ? '<span class="bar"><i style="width:' + (me.h2 * 100).toFixed(0) + '%"></i></span>' : '');
      else if (me.h3) am = me.h3.toFixed(0);
      html('ammo', am);
      const ab = [['ab-rmb', me.cdA], ['ab-shift', me.cdS], ['ab-q', me.cdQ]];
      for (const [id, cd] of ab) {
        const el = $(id);
        el.querySelector('i').style.width = (cd / 255 * 100) + '%';
        el.classList.toggle('ready', cd === 0);
      }
      $('ab-shift').querySelector('kbd').textContent = G.input.keyName(G.input.bind.shift);
      $('ab-q').querySelector('kbd').textContent = G.input.keyName(G.input.bind.q);
      set('wallet', 'Ресурсы ' + Math.floor(me.wallet));

    }
    $('vignette').style.opacity = String(Math.max(G.fx.hurt * 0.8 * U.set.flashes, me && (me.fl & 1) ? 0.5 : 0));
    U.drawMini();

  };

  U.renderBreak = function (me) {
    const box = $('break');
    box.classList.remove('hidden');
    const wallet = me ? Math.floor(me.wallet) : 0;
    const inBreak = G.world.phase === 3;
    const timer = inBreak ? (G.world.paused ? 'Пауза' : 'Следующая волна через ' + Math.max(0, Math.ceil(G.world.phaseT)) + ' с') : 'Тестовый магазин песочницы';
    const key = inBreak + '|' + wallet + '|' + U.lobby.length + '|' + (U.ready[G.net.me] ? 1 : 0) + '|' + G.world.paused + '|' + U.host + '|' + (U.you ? U.you.ups.length : 0);
    if (key === U.lastBreak) { $('brTimer').textContent = timer; return; }
    U.lastBreak = key;
    const others = U.lobby.filter((p) => p.id !== G.net.me && p.online);
    box.innerHTML = '<h3>Магазин улучшений · ресурсы: ' + wallet + '</h3>' + PACKS.map((pack, i) => { const p = [pack[0], pack[1], U.defs.economy.prices[i]]; return '<div class="pack' + (wallet < p[2] ? ' off' : '') + '" data-act="buy" data-p="' + i + '"><b>' + p[0] + '<br><small>' + p[1] +
      '</small></b><i>' + p[2] + '</i></div>'; }).join('') +
      (others.length ? '<div class="row"><select id="giveTo">' + others.map((p) => '<option value="' + p.id + '">' + esc(p.name) + '</option>').join('') +
        '</select><input id="giveN" type="number" min="1" value="50"><button class="ghost" data-act="give">Передать</button></div>' : '') +
      '<div class="row">' + (inBreak ? '<button data-act="ready" data-v="' + (U.ready[G.net.me] ? 1 : 0) + '">' + (U.ready[G.net.me] ? 'Не готов' : 'Готов') + '</button>' +
      (U.host === G.net.me ? '<button class="ghost" data-act="pause">' + (G.world.paused ? 'Продолжить' : 'Пауза') + '</button>' : '') : '') +
      '<button class="ghost" data-act="close-shop">Закрыть</button></div>' +
      '<div class="timer" id="brTimer"></div>';
    $('brTimer').textContent = timer;
  };

  // ------------------------------------------------------------------ миникарта
  U.drawMini = function () {
    const cv = $('mini'), c = cv.getContext('2d'), W = G.world;
    if (!W.mapW) return;
    const sx = cv.width / W.mapW, sy = cv.height / W.mapH;
    if (!U.miniBg) {
      U.miniBg = document.createElement('canvas');
      U.miniBg.width = cv.width; U.miniBg.height = cv.height;
      const b = U.miniBg.getContext('2d');
      b.fillStyle = '#10141b'; b.fillRect(0, 0, cv.width, cv.height);
      b.fillStyle = '#303d52';
      for (const r of W.rects) b.fillRect(r[0] * 40 * sx, r[1] * 40 * sy, r[2] * 40 * sx, r[3] * 40 * sy);
    }
    c.drawImage(U.miniBg, 0, 0);
    for (const d of W.devs) { c.fillStyle = d.kind === 0 ? '#4fa3ff' : '#c4b5fd'; c.fillRect(d.x * sx - 4, d.y * sy - 4, 8, 8); }
    c.fillStyle = '#ff5252';
    for (const e of W.enemies.values()) { const s = e.fl & 2 ? 6 : 2; c.fillRect(e.x * sx - s / 2, e.y * sy - s / 2, s, s); }
    c.fillStyle = '#5ee6a0';
    for (const a of W.agents.values()) c.fillRect(a.x * sx - 1, a.y * sy - 1, 2, 2);
    c.fillStyle = '#ffd84a';
    for (const a of W.structs.values()) c.fillRect(a.x * sx - 1.5, a.y * sy - 1.5, 3, 3);
    for (const p of W.players.values()) {
      if (p.fl & 4) continue;
      c.fillStyle = clsColor(U.defs.cls[p.cls][0]);
      c.beginPath(); c.arc(p.x * sx, p.y * sy, p.id === G.net.me ? 4 : 3, 0, 6.2832); c.fill();
    }
    c.strokeStyle = 'rgba(255,255,255,0.5)'; c.lineWidth = 1;
    c.strokeRect(G.cam.x * sx, G.cam.y * sy, G.cam.vw * sx, G.cam.vh * sy);
  };

  // ------------------------------------------------------------------ панели
  U.modal = function () { return U.setOn || U.statsOn || U.sbxOn || U.cardsOpen; };

  U.showStats = function (on) {
    if (on === U.statsOn) return;
    U.statsOn = on;
    $('stats').classList.toggle('hidden', !on);
    if (on) { G.net.send({ t: 'stats' }); U.renderStats(); }
  };
  U.renderStats = function () {
    if (!U.you) return;
    const y = U.you;
    let a = '', b = '';
    for (const k in STAT) {
      const v = y.stat[k];
      if (v === undefined) continue;
      a += '<tr><td>' + STAT[k] + '</td><td>' + (Math.abs(v) >= 100 ? Math.round(v) : +v.toFixed(3)) + '</td></tr>';
    }
    for (const e of y.extra) b += '<tr><td>' + esc(e[0]) + '</td><td>' + (typeof e[1] === 'number' ? +e[1].toFixed(2) : esc(e[1])) + '</td></tr>';
    b += '<tr><td>Нанесено урона</td><td>' + y.dmg + '</td></tr><tr><td>Урон автономных единиц</td><td>' + y.unit +
      '</td></tr><tr><td>Вылечено</td><td>' + y.heal + '</td></tr><tr><td>Убийств</td><td>' + y.kills + '</td></tr>';
    $('stats').innerHTML = '<h2>' + esc(clsName(y.cls)) + ' — характеристики</h2><div class="cols"><table>' + a + '</table><table>' + b + '</table></div>' +
      '<h2>Улучшения (' + y.ups.length + ')</h2><div class="ups">' + y.ups.map((u) => '<span style="--rc:' + RAR[u[2]] + '">' + esc(u[1]) +
      (u[3] > 1 ? ' ×' + u[3] : '') + '</span>').join('') + '</div>';
  };

  U.toggleSettings = function () {
    U.setOn = !U.setOn;
    $('settings').classList.toggle('hidden', !U.setOn);
    if (U.setOn) U.renderSettings();
  };
  U.renderSettings = function () {
    const s = U.set, I = G.input;
    const sl = (k, label, min, max, step) => '<div class="row"><label>' + label + '</label><input type="range" data-k="' + k + '" min="' + min +
      '" max="' + max + '" step="' + step + '" value="' + s[k] + '"></div>';
    const cb = (k, label) => '<div class="row"><label>' + label + '</label><input type="checkbox" data-k="' + k + '"' + (s[k] ? ' checked' : '') + '></div>';
    let keys = '';
    for (const k in I.NAMES) keys += '<div class="row"><label>' + I.NAMES[k] + '</label><kbd data-k="' + k + '"' + (I.waiting === k ? ' class="wait"' : '') + '>' +
      (I.waiting === k ? 'нажми…' : I.keyName(I.bind[k])) + '</kbd></div>';
    $('settings').innerHTML = '<h2>Настройки</h2><div class="row"><button data-preset="normal">Обычный</button><button data-preset="low">Слабый ПК</button></div>' +
      '<p>Графика: <span id="graphics-preset">' + { normal: 'Обычный', low: 'Слабый ПК', custom: 'Свои настройки' }[U.graphicsPreset()] + '</span>. Только этот браузер; сервер остаётся на 64 Гц.</p>' +
      '<div class="row"><label>Лимит FPS</label><select data-k="fps">' + [0, 30, 60].map(v => '<option value="' + v + '"' + (s.fps === v ? ' selected' : '') + '>' + (v || 'Без ограничения') + '</option>').join('') + '</select></div>' +
      sl('renderScale', 'Разрешение игры (0.75 = 75%)', 0.5, 1, 0.05) + sl('dprCap', 'Предел плотности пикселей', 1, 2, 1) + sl('particles', 'Количество частиц', 0, 1, 0.05) + sl('ally', 'Прозрачность союзных атак', 0.1, 1, 0.05) +
      cb('numbers', 'Числа урона') + sl('flashes', 'Интенсивность вспышек', 0, 1, 0.1) +
      sl('zoom', 'Масштаб камеры', 0.65, 1.45, 0.05) + '<div class="row"><label>Громкость</label><input type="range" id="setVol" min="0" max="1" step="0.05" value="' +
      G.audio.vol + '"></div><div class="row"><label>Отрисовка</label><span>' + (G.render.mode === 'webgl2' ? 'WebGL2' : 'Canvas 2D') +
      '</span><button class="ghost" id="set2d">' + (G.render.mode === 'webgl2' ? 'Переключить на Canvas 2D' : 'Вернуть WebGL2') + '</button></div>' +
      '<h2>Клавиши</h2>' + keys + '<div class="row"><button id="setclose">Закрыть</button></div>';
    $('setVol').oninput = (e) => G.audio.setVol(+e.target.value);
  };

  U.toggleSandbox = function () {
    U.sbxOn = !U.sbxOn;
    $('sandbox').classList.toggle('hidden', !U.sbxOn);
    if (U.sbxOn) {
      G.input.reset();
      if (!$('sbUp')) U.renderSandbox();
      $('sbUpCls').value = U.myCls;
    } else if (document.activeElement?.closest('#sandbox')) {
      document.activeElement.blur();
    }
  };

  U.renderSandbox = function () {
    $('sandbox').innerHTML = '<h2>Песочница</h2><div class="grid">' +
      '<fieldset><legend>Улучшения</legend><div class="row"><input id="sbUp" placeholder="id улучшения (например sp_l_domino)">' +
      '<input id="sbLevels" type="number" value="1" min="1" max="100" aria-label="Уровни улучшения">' +
      '<button data-cmd="give">Выдать</button></div><div class="row"><input id="sbN" type="number" value="10" min="1" max="500">' +
      '<button data-cmd="rand">Случайных</button><select id="sbUpCls" disabled aria-label="Текущий класс"></select><button data-cmd="upall">Все таланты класса</button></div></fieldset>' +
      '<fieldset><legend>Противники</legend><div class="row"><select id="sbEt"></select><input id="sbCnt" type="number" value="20" min="1" max="2000">' +
      '<button data-cmd="enemy">Создать</button></div><div class="row"><select id="sbBoss"></select>' +
      '<select id="sbAttack" aria-label="Первая атака преподавателя"></select><button data-cmd="boss">Преподаватель</button></div>' +
      '<div class="row"><input id="sbWave" type="number" value="1" min="1" max="36" aria-label="Номер волны">' +
      '<button data-cmd="wave">Запустить волну</button><button class="ghost" data-cmd="clear">Очистить</button></div></fieldset>' +
      '<fieldset><legend>Нагрузка (сценарии A–D)</legend><div class="row"><button data-cmd="scenario" data-s="A">A</button>' +
      '<button data-cmd="scenario" data-s="B">B</button><button data-cmd="scenario" data-s="C">C</button>' +
      '<button data-cmd="scenario" data-s="D">D</button><button class="ghost" data-cmd="stop">Стоп</button>' +
      '<button class="ghost" data-cmd="god" data-v="0">Бессмертие</button></div></fieldset>' +
      '<fieldset><legend>Характеристики</legend><div class="row"><input id="sbStat" type="number" value="2" step="0.5" min="0.1">' +
      '<button data-cmd="stat" data-k="dmg">Урон ×</button><button data-cmd="stat" data-k="hp">Здоровье ×</button>' +
      '<button data-cmd="stat" data-k="speed">Скорость ×</button><button data-cmd="stat" data-k="rate">Частота ×</button></div>' +
      '<div class="row"><input id="sbMoney" type="number" value="500" min="0" step="100">' +
      '<button data-cmd="money">Выдать валюту</button></div></fieldset></div>' +
      '<div class="row"><button class="ghost" data-cmd="close">Закрыть (F2)</button>' +
      '<button class="ghost" data-cmd="reset">Сбросить песочницу</button></div>';
    if (U.defs) {
      $('sbEt').innerHTML = U.defs.et.filter((e) => !(e[6] & 2)).map((e) => '<option value="' + e[0] + '">' + esc(e[2]) + '</option>').join('');
      $('sbBoss').innerHTML = U.defs.et.filter((e) => e[6] & 2).map((e) => '<option value="' + (e[3] + 1) + '">' + esc(e[2]) + '</option>').join('');
      $('sbBoss').onchange = () => {
        const attacks = U.defs.bossAttacks[+$('sbBoss').value - 1] || [];
        $('sbAttack').innerHTML = '<option value="">По расписанию</option>' +
          attacks.map(a => '<option value="' + esc(a) + '">' + esc(a) + '</option>').join('');
      };
      $('sbBoss').onchange();
      $('sbUpCls').innerHTML = U.defs.cls.map((c) => '<option value="' + c[0] + '">' + esc(c[1]) + '</option>').join('');
      $('sbUpCls').value = U.myCls;
    }
  };

  U.togglePerf = function () { U.perfOn = !U.perfOn; $('perf').classList.toggle('hidden', !U.perfOn); };

  U.renderEnd = function () {
    const m = U.end;
    if (!m) return;
    $('restitle').textContent = m.win ? 'ДИПЛОМ!' : 'ОТЧИСЛЕНЫ';
    const t = Math.floor(m.time / 60), s = Math.floor(m.time % 60);
    $('ressub').textContent = (m.win ? 'Сессия закрыта за ' : 'Забег окончен на волне ' + m.wave + '. Причина: ' +
      (m.reason === 'dev' ? 'разработчик уничтожен' : 'все игроки пали') + '. Время: ') + t + ':' + String(s).padStart(2, '0');
    const rows = m.stats.slice().sort((a, b) => b.dmg - a.dmg);
    $('restable').innerHTML = '<tr><th>Имя</th><th>Класс</th><th>Убийств</th><th>Урон</th><th>Урон единиц</th><th>Лечение</th><th>Улучшений</th><th>Падал</th></tr>' +
      rows.map((p) => '<tr class="' + (p.id === G.net.me ? 'me' : '') + '"><td><span style="color:' + clsColor(p.cls) + '">●</span> ' + esc(p.name) +
        '</td><td>' + esc(clsName(p.cls)) + '</td><td>' + p.kills + '</td><td>' + p.dmg + '</td><td>' + p.unit + '</td><td>' + p.heal +
        '</td><td>' + p.ups + '</td><td>' + p.downs + '</td></tr>').join('');
    const isHost = U.host === G.net.me;
    $('again').classList.toggle('hidden', !isHost);
    $('reswait').textContent = isHost ? '' : 'Хост вернёт всех в лобби.';
  };
})();
