/* СЕССИЯ — звук: простые синтезированные эффекты на WebAudio с ограничением частоты. */
(function () {
  'use strict';
  const G = window.G;
  const A = (G.audio = { ac: null, master: null, noiseBuf: null, muted: false, vol: 0.35, last: {} });
  try { A.muted = localStorage.getItem('sess_mute') === '1'; const v = parseFloat(localStorage.getItem('sess_vol')); if (v >= 0 && v <= 1) A.vol = v; } catch (e) { /* не читается */ }
  const GAP = { shoot: 70, kill: 45, hit: 60, boom: 80, hurt: 150, pick: 60, eshot: 120, cast: 120, kill2: 60 };

  A.init = function () {
    if (A.ac) { if (A.ac.state === 'suspended') A.ac.resume(); return; }
    try {
      A.ac = new (window.AudioContext || window.webkitAudioContext)();
      A.master = A.ac.createGain();
      A.master.gain.value = A.muted ? 0 : A.vol;
      A.master.connect(A.ac.destination);
      const len = Math.floor(A.ac.sampleRate * 0.5);
      A.noiseBuf = A.ac.createBuffer(1, len, A.ac.sampleRate);
      const d = A.noiseBuf.getChannelData(0);
      for (let i = 0; i < len; i++) d[i] = Math.random() * 2 - 1;
    } catch (e) { A.ac = null; }
  };

  function tone(f0, f1, dur, type, vol, delay) {
    const t = A.ac.currentTime + (delay || 0);
    const o = A.ac.createOscillator(), g = A.ac.createGain();
    o.type = type || 'square';
    o.frequency.setValueAtTime(f0, t);
    if (f1 !== f0) o.frequency.exponentialRampToValueAtTime(Math.max(20, f1), t + dur);
    g.gain.setValueAtTime(vol, t);
    g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    o.connect(g); g.connect(A.master);
    o.start(t); o.stop(t + dur + 0.02);
  }

  function noise(dur, vol, freq, delay) {
    const t = A.ac.currentTime + (delay || 0);
    const s = A.ac.createBufferSource();
    s.buffer = A.noiseBuf;
    const f = A.ac.createBiquadFilter();
    f.type = 'lowpass';
    f.frequency.value = freq;
    const g = A.ac.createGain();
    g.gain.setValueAtTime(vol, t);
    g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    s.connect(f); f.connect(g); g.connect(A.master);
    s.start(t); s.stop(t + dur + 0.02);
  }

  A.play = function (name, vol) {
    if (!A.ac || A.muted) return;
    const now = performance.now(), gap = GAP[name] || 0;
    if (gap && A.last[name] && now - A.last[name] < gap) return;
    A.last[name] = now;
    vol = vol === undefined ? 1 : vol;
    if (vol <= 0.03) return;
    switch (name) {
      case 'shoot': tone(760, 320, 0.06, 'square', 0.07 * vol); break;
      case 'hit': tone(1200, 900, 0.03, 'triangle', 0.05 * vol); break;
      case 'kill': tone(300, 70, 0.11, 'sawtooth', 0.11 * vol); break;
      case 'boom': noise(0.35, 0.5 * vol, 500); tone(120, 40, 0.3, 'sine', 0.35 * vol); break;
      case 'hurt': tone(180, 70, 0.18, 'sawtooth', 0.25 * vol); break;
      case 'pick': tone(660, 660, 0.07, 'sine', 0.2 * vol); tone(990, 990, 0.1, 'sine', 0.2 * vol, 0.07); break;
      case 'cast': tone(520, 880, 0.14, 'triangle', 0.16 * vol); break;
      case 'dash': noise(0.12, 0.18 * vol, 2500); break;
      case 'down': tone(400, 80, 0.6, 'sawtooth', 0.3 * vol); break;
      case 'revive': tone(440, 440, 0.1, 'sine', 0.2 * vol); tone(554, 554, 0.1, 'sine', 0.2 * vol, 0.1); tone(659, 659, 0.18, 'sine', 0.2 * vol, 0.2); break;
      case 'wave': tone(220, 220, 0.35, 'sawtooth', 0.16 * vol); tone(330, 330, 0.45, 'sawtooth', 0.14 * vol, 0.12); break;
      case 'boss': tone(90, 45, 0.9, 'sawtooth', 0.35 * vol); noise(0.6, 0.25 * vol, 300); break;
      case 'warn': tone(880, 660, 0.16, 'square', 0.14 * vol); tone(880, 660, 0.16, 'square', 0.14 * vol, 0.2); break;
      case 'eshot': tone(420, 260, 0.08, 'triangle', 0.07 * vol); break;
      case 'win': [523, 659, 784, 1047].forEach((f, i) => tone(f, f, 0.25, 'triangle', 0.25, i * 0.15)); break;
      case 'lose': [392, 330, 262, 196].forEach((f, i) => tone(f, f, 0.3, 'sawtooth', 0.2, i * 0.15)); break;
      case 'ping': tone(880, 880, 0.09, 'square', 0.15); tone(1175, 1175, 0.12, 'square', 0.15, 0.1); break;
      case 'card': tone(520, 780, 0.12, 'triangle', 0.2); break;
      case 'project': [659, 784, 988, 1319].forEach((f, i) => tone(f, f, 0.18, 'triangle', 0.2, i * 0.09)); break;
    }
  };

  A.toggle = function () {
    A.muted = !A.muted;
    if (A.master) A.master.gain.value = A.muted ? 0 : A.vol;
    try { localStorage.setItem('sess_mute', A.muted ? '1' : '0'); } catch (e) { /* не сохранилось */ }
    if (G.ui) G.ui.sys(A.muted ? 'Звук выключен' : 'Звук включён');
  };
  A.setVol = function (v) {
    A.vol = v;
    if (A.master && !A.muted) A.master.gain.value = v;
    try { localStorage.setItem('sess_vol', String(v)); } catch (e) { /* не сохранилось */ }
  };
})();
