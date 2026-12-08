# -*- coding: utf-8 -*-
"""Сетевые тесты: автоматические WebSocket-клиенты против настоящего сервера.

    python tests/nettest.py [--secs 20] [--only C --runs 3]

Проверяет:
  * 1, 2, 4 и 8 клиентов одновременно (снимки состояния, пинг, трафик на клиента, время тика сервера);
  * переподключение: тот же cid возвращает того же игрока, дубликат не создаётся;
  * повторная транзакция (покупка с тем же tx) не списывает валюту дважды;
  * покупка при нехватке ресурсов не создаёт отрицательный баланс.
"""
import argparse
import base64
import json
import os
import socket
import struct
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
PORT = 8123


class WS:
    """Минимальный WebSocket-клиент (RFC 6455) на стандартной библиотеке."""

    def __init__(self, host='127.0.0.1', port=PORT, path='/'):
        self.s = socket.create_connection((host, port))
        key = base64.b64encode(os.urandom(16)).decode()
        req = ('GET %s HTTP/1.1\r\nHost: %s:%d\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n'
               'Sec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n' % (path, host, port, key))
        self.s.sendall(req.encode())
        buf = b''
        while b'\r\n\r\n' not in buf:
            chunk = self.s.recv(4096)
            if not chunk:
                raise ConnectionError('сервер закрыл соединение')
            buf += chunk
        header, self.buf = buf.split(b'\r\n\r\n', 1)
        if b' 101 ' not in header.split(b'\r\n', 1)[0]:
            self.s.close()
            raise ConnectionError(header.decode('ascii', 'replace'))
        self.s.settimeout(5.0)

    def _need(self, n):
        while len(self.buf) < n:
            chunk = self.s.recv(1 << 16)
            if not chunk:
                raise ConnectionError('соединение закрыто')
            self.buf += chunk

    def send(self, obj):
        data = json.dumps(obj, separators=(',', ':')).encode('utf-8')
        mask = os.urandom(4)
        n = len(data)
        if n < 126:
            head = bytes((0x81, 0x80 | n))
        elif n < 65536:
            head = bytes((0x81, 0x80 | 126)) + n.to_bytes(2, 'big')
        else:
            head = bytes((0x81, 0x80 | 127)) + n.to_bytes(8, 'big')
        self.s.sendall(head + mask + bytes(b ^ mask[i & 3] for i, b in enumerate(data)))

    def recv(self):
        """Возвращает (опкод, данные): 1 — текст (JSON), 2 — бинарный снимок."""
        self._need(2)
        b1, b2 = self.buf[0], self.buf[1]
        ln = b2 & 0x7F
        off = 2
        if ln == 126:
            self._need(4)
            ln = int.from_bytes(self.buf[2:4], 'big')
            off = 4
        elif ln == 127:
            self._need(10)
            ln = int.from_bytes(self.buf[2:10], 'big')
            off = 10
        self._need(off + ln)
        payload = self.buf[off:off + ln]
        self.buf = self.buf[off + ln:]
        return b1 & 0x0F, payload

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass


class Client(threading.Thread):
    def __init__(self, idx, cid, cls, stop):
        super().__init__(daemon=True)
        self.idx = idx
        self.cid = cid
        self.cls = cls
        self.stop = stop
        self.me = 0
        self.msgs = {}
        self.bytes_in = 0
        self.snaps = 0
        self.pings = []
        self.stat = (0.0, 0.0, 0.0)
        self.errors = []
        self.last = {}
        self.ws = None

    def run(self):
        try:
            self.ws = WS()
            self.ws.send({'t': 'join', 'name': 'Клиент-%d' % self.idx, 'cid': self.cid, 'cls': self.cls})
            n = 0
            while not self.stop.is_set():
                op, data = self.ws.recv()
                if op == 1:
                    m = json.loads(data.decode('utf-8'))
                    self.msgs[m['t']] = m
                    if m['t'] == 'welcome':
                        self.me = m['id']
                    elif m['t'] == 'pong':
                        self.pings.append(time.perf_counter() - m['c'])
                elif op == 2:
                    self.bytes_in += len(data)
                    self.snaps += 1
                    if data[0] != 0x53:
                        self.errors.append('плохой заголовок снимка')
                    elif len(data) >= 20:
                        self.stat = struct.unpack('<fffff', data[-20:])
                n += 1
                if n % 3 == 0:
                    self.ws.send({'t': 'in', 'mx': 0.5, 'my': 0.2, 'a': 1.0, 'ax': 1900, 'ay': 700, 'f': True,
                                  'alt': False, 'use': False, 'seq': n})
                if n % 60 == 0:
                    self.ws.send({'t': 'ping', 'c': time.perf_counter()})
                for t, m in list(self.msgs.items()):
                    if t == 'cards' and m.get('c'):
                        self.ws.send({'t': 'pick', 'k': m['c'][0][0], 's': m.get('s')})
                        self.msgs.pop(t, None)
        except Exception as ex:  # noqa: BLE001
            if not self.stop.is_set():
                self.errors.append(repr(ex))

    def send(self, obj):
        self.ws.send(obj)


def start_server(mode='sandbox', bots=0):
    p = subprocess.Popen([sys.executable, os.path.join(ROOT, 'server.py'), str(PORT), '--mode', mode, '--bots', str(bots),
                          '--autostart'], cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    for _ in range(80):
        try:
            s = socket.create_connection(('127.0.0.1', PORT), timeout=0.5)
            s.close()
            return p
        except OSError:
            time.sleep(0.25)
    raise RuntimeError('сервер не запустился')


def stop_server(p):
    p.terminate()
    try:
        p.wait(timeout=5)
    except subprocess.TimeoutExpired:
        p.kill()


def status():
    """Состояние сервера через HTTP (/status): число противников и снарядов."""
    import urllib.request
    try:
        with urllib.request.urlopen('http://127.0.0.1:%d/status' % PORT, timeout=3) as r:
            return json.loads(r.read().decode('utf-8'))
    except Exception:  # noqa: BLE001
        return {}


def scenario(nclients, load, secs):
    stop = threading.Event()
    cls = ['spammer', 'autocomplete', 'context', 'orchestrator', 'compiler', 'deployer', 'pusher', 'patcher']
    cl = [Client(i, 'cid-%d' % i, cls[i % 8], stop) for i in range(nclients)]
    for c in cl:
        c.start()
    time.sleep(2.0)
    if load:
        # команду песочницы принимает только хост — игрок с наименьшим номером
        host = min(cl, key=lambda c: c.me if c.me else 1 << 30)
        host.send({'t': 'sbx', 'cmd': 'scenario', 'name': load})
        time.sleep(2.0)   # пропустить заполнение стенда и начальные сетевые пакеты
    begin = status()
    first_bytes = [c.bytes_in for c in cl]
    t0 = time.perf_counter()
    time.sleep(secs)
    st = status()
    dt = time.perf_counter() - t0
    last_bytes = [c.bytes_in for c in cl]
    stop.set()
    for c in cl:
        c.join(timeout=3)
        c.ws and c.ws.close()
    a, b = begin.get('sample', {}), st.get('sample', {})
    ticks = b.get('ticks', 0) - a.get('ticks', 0)
    snaps = b.get('snapshots', 0) - a.get('snapshots', 0)
    tick_ms = (b['ticks_total_ms'] - a['ticks_total_ms']) / ticks if ticks > 0 else None
    snap_ms = (b['snapshots_total_ms'] - a['snapshots_total_ms']) / snaps if snaps > 0 else None
    before_phases = begin.get('phase_seconds', {})
    phases = {k: (v - before_phases[k]) * 1000 / ticks for k, v in st.get('phase_seconds', {}).items()
              if ticks > 0 and k in before_phases and k != 'total'}
    kb = [(end - start) / 1024 / dt for start, end in zip(first_bytes, last_bytes)]
    ping = [sorted(c.pings)[len(c.pings) // 2] * 1000 if c.pings else -1 for c in cl]
    return dict(clients=nclients, load=load or 'обычная игра', tick=tick_ms, snap=snap_ms,
                tick_ema=st.get('tick_ms'), steps_per_sec=ticks / dt, phases=phases,
                kbps_each=sum(kb) / len(kb), kbps_total=sum(kb), ping=max(ping), snaps=min(c.snaps for c in cl),
                errors=sum(len(c.errors) for c in cl) + st.get('errors', 0), ids=[c.me for c in cl],
                enemies=st.get('enemies', -1), projectiles=st.get('projectiles', -1))


def functional():
    """Переподключение, отсутствие дубликатов, защита транзакций, отказ при переполнении."""
    stop = threading.Event()
    res = {}
    a = Client(0, 'cid-A', 'spammer', stop)
    a.start()
    time.sleep(1.5)
    me = a.me
    lobby1 = len([q for q in a.msgs.get('lobby', {}).get('players', []) if not q.get('bot')])
    a.ws.close()                       # обрыв соединения
    time.sleep(1.0)
    b = Client(0, 'cid-A', 'spammer', stop)
    b.start()
    time.sleep(1.5)
    lobby2 = len([q for q in b.msgs.get('lobby', {}).get('players', []) if not q.get('bot')])
    res['reconnect_same_player'] = (b.me == me and me != 0)
    res['ids'] = (me, b.me)
    res['no_duplicate'] = (lobby1 == 1 and lobby2 == 1)
    # Валюта через песочницу, две операции, повтор первой и передача сверх баланса.
    b.send({'t': 'sbx', 'cmd': 'money', 'n': 500})
    time.sleep(0.5)
    c = Client(1, 'cid-B', 'context', stop)
    c.start()
    time.sleep(1.5)
    b.send({'t': 'give', 'to': c.me, 'n': 100, 'tx': 7})
    b.send({'t': 'give', 'to': c.me, 'n': 100, 'tx': 8})
    b.send({'t': 'give', 'to': c.me, 'n': 100, 'tx': 7})
    time.sleep(0.5)
    b.send({'t': 'give', 'to': c.me, 'n': 1000, 'tx': 9})
    time.sleep(0.5)
    b.send({'t': 'stats'})
    c.send({'t': 'stats'})
    time.sleep(0.8)
    res['wallet_a'] = b.msgs.get('you', {}).get('wallet')
    res['wallet_b'] = c.msgs.get('you', {}).get('wallet')
    res['transfer_once'] = (res['wallet_a'] == 300 and res['wallet_b'] == 200)
    res['errors'] = len(b.errors) + len(c.errors)
    stop.set()
    a.join(timeout=2)
    b.join(timeout=2)
    c.join(timeout=2)
    for cl in (b, c):
        cl.ws and cl.ws.close()
    return res


def overflow():
    """Девятый клиент при восьми игроках получает отказ, а не дубликат и не вылет."""
    stop = threading.Event()
    cls = ['spammer', 'autocomplete', 'context', 'orchestrator', 'compiler', 'deployer', 'pusher', 'patcher']
    cl = [Client(i, 'cid-%d' % i, cls[i], stop) for i in range(8)]
    for c in cl:
        c.start()
    time.sleep(1.5)
    extra = Client(8, 'cid-extra', 'spammer', stop)
    extra.start()
    time.sleep(1.5)
    ok = extra.msgs.get('full') is not None and extra.me == 0 and all(c.me != 0 for c in cl)
    stop.set()
    for c in cl + [extra]:
        c.join(timeout=2)
        c.ws and c.ws.close()
    return ok


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--secs', type=float, default=20.0)
    parser.add_argument('--only', choices='BC')
    parser.add_argument('--runs', type=int, default=1)
    args = parser.parse_args()
    # каждый сценарий — на свежем сервере: отключившиеся игроки сохраняют место до конца забега,
    # и на восьми местах новые клиенты получили бы отказ
    print('%-28s %8s %8s %10s %12s %10s %8s %8s %14s' % ('сценарий', 'клиентов', 'тик мс', 'снимок мс', 'КБ/с на кл.', 'КБ/с всего', 'пинг мс', 'ошибки', 'врагов/снарядов'))
    scenarios = [(8, args.only)] * args.runs if args.only else [(1, ''), (2, ''), (4, 'B'), (8, 'B'), (8, 'C')]
    healthy = True
    for n, load in scenarios:
        srv = start_server()
        try:
            r = scenario(n, load, args.secs)
        finally:
            stop_server(srv)
        if r['tick'] is None or r['snap'] is None:
            print('Нет замеров сервера за интервал.', flush=True)
            healthy = False
            continue
        healthy &= r['errors'] == 0 and all(r['ids'])
        print('%-28s %8d %8.2f %10.2f %12.0f %10.0f %8.1f %8d %14s' % (
            'клиентов %d, нагрузка %s' % (n, r['load']), r['clients'], r['tick'], r['snap'], r['kbps_each'],
            r['kbps_total'], r['ping'], r['errors'], '%d/%d' % (r['enemies'], r['projectiles'])), flush=True)
        if args.only:
            phases = ', '.join(f'{name} {value:.2f}' for name, value in r['phases'].items())
            print(f"  {r['steps_per_sec']:.1f} тиков/с, EMA на выходе {r['tick_ema']:.2f} мс; этапы: {phases}", flush=True)
    if args.only:
        return 0 if healthy else 1
    srv = start_server()
    try:
        f = functional()
    finally:
        stop_server(srv)
    srv = start_server()
    try:
        o = overflow()
    finally:
        stop_server(srv)
    print('переподключение: тот же игрок = %s (id %s -> %s), дубликата нет = %s' % (
        f['reconnect_same_player'], f['ids'][0], f['ids'][1], f['no_duplicate']))
    print('передача валюты: кошелёк A = %s, B = %s (ожидается 300 и 200), ошибок %d' % (
        f['wallet_a'], f['wallet_b'], f['errors']))
    print('девятый клиент при восьми игроках получает отказ = %s' % o)
    ok = (healthy and f['reconnect_same_player'] and f['no_duplicate'] and f['transfer_once'] and o and f['errors'] == 0)
    print('ИТОГ: %s' % ('все сетевые проверки пройдены' if ok else 'ЕСТЬ НЕПРОЙДЕННЫЕ ПРОВЕРКИ'))
    return 0 if ok else 1


if __name__ == '__main__':
    sys.exit(main())
