/* СЕССИЯ — сеть: WebSocket, синхронизация времени, приём JSON и бинарных снимков. */
(function () {
  'use strict';
  const G = (window.G = window.G || {});
  const N = (G.net = {
    ws: null, connected: false, wantJoin: false, me: 0, lan: [], port: 8080,
    srvOffset: 0, minOff: Infinity, minOffT: 0, ping: 0, bwIn: 0, bwOut: 0,
    _bin: 0, _bout: 0, _bwt: 0, on: {}, cid: '', name: '',
  });
  try {
    let c = localStorage.getItem('sess_cid');
    if (!c) { c = Math.random().toString(36).slice(2) + Date.now().toString(36); localStorage.setItem('sess_cid', c); }
    N.cid = c;
    N.name = localStorage.getItem('sess_name') || '';
  } catch (e) { N.cid = 'c' + Math.random().toString(36).slice(2); }

  N.connect = function () {
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    let ws;
    try { ws = new WebSocket(proto + '//' + location.host); } catch (e) { setTimeout(N.connect, 1500); return; }
    ws.binaryType = 'arraybuffer';
    N.ws = ws;
    ws.onopen = () => {
      N.connected = true; N.minOff = Infinity;
      if (G.ui) G.ui.onConn('');
      if (N.wantJoin) N.join();
    };
    ws.onmessage = (ev) => {
      const d = ev.data;
      if (typeof d === 'string') {
        N._bin += d.length;
        let m;
        try { m = JSON.parse(d); } catch (e) { return; }
        const h = N.on[m.t];
        if (h) h(m);
      } else {
        N._bin += d.byteLength;
        G.world.onSnapshot(new DataView(d), d.byteLength);
      }
    };
    ws.onclose = () => {
      N.connected = false;
      if (G.input) G.input.reset();
      if (G.ui) G.ui.onConn('Нет связи с сервером, переподключаюсь…');
      setTimeout(N.connect, 1500);
    };
    ws.onerror = () => {};
  };

  N.send = function (obj) {
    if (N.ws && N.ws.readyState === 1) {
      const s = JSON.stringify(obj);
      N._bout += s.length;
      N.ws.send(s);
      return true;
    }
    return false;
  };

  N.join = function (name, cls) {
    if (name !== undefined && name !== null) {
      N.name = name;
      try { localStorage.setItem('sess_name', name); } catch (e) { /* хранилище недоступно */ }
    }
    N.wantJoin = true;
    N.send({ t: 'join', name: N.name, cid: N.cid, cls: cls || (G.ui && G.ui.myCls) || '' });
  };

  /** Оценка текущего времени сервера (секунды) по локальным часам. */
  N.serverNow = function () { return performance.now() / 1000 + N.srvOffset; };

  /** Синхронизация: берём минимальное смещение за окно в 5 с (наименее задержанный пакет). */
  N.syncTime = function (t) {
    const now = performance.now() / 1000;
    const off = t - now;
    if (!Number.isFinite(N.minOff)) N.srvOffset = off;
    if (off < N.minOff || now - N.minOffT > 5) { N.minOff = off; N.minOffT = now; }
    N.srvOffset += (N.minOff - N.srvOffset) * 0.25;
  };

  N.tick = function (now) {
    if (now - N._bwt > 1000) {
      N.bwIn = N._bin / 1024;
      N.bwOut = N._bout / 1024;
      N._bin = N._bout = 0;
      N._bwt = now;
    }
  };

  setInterval(() => { if (N.connected) N.send({ t: 'ping', c: performance.now() }); }, 2000);
  N.on.pong = (m) => { N.ping = performance.now() - m.c; };
})();
