#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Сервер «Сессии»: HTTP (статика клиента) + WebSocket, лобби, игровой цикл.

    python server.py [порт] [--tick 64] [--snap 2] [--bots N] [--mode session|endless|sandbox]
                    [--map campus|twin|complex] [--autostart]

Зависимостей нет — только стандартная библиотека Python 3.10.5. Игроки открывают в браузере
http://<IP-хоста>:<порт>. Сервер можно запускать отдельно от клиента (без графического интерфейса).
"""
import argparse
import asyncio
import base64
import hashlib
import json
import os
import socket
import sys
import time

import sgame.config as C

# ---------------------------------------------------------------- аргументы (до импорта остальных модулей)
ap = argparse.ArgumentParser(description='Сервер игры «Сессия»')
ap.add_argument('port', nargs='?', type=int, default=C.DEFAULT_PORT)
ap.add_argument('--tick', type=int, default=C.TICK_HZ, help='фиксированная частота симуляции')
ap.add_argument('--snap', type=int, default=C.SNAP_EVERY, help='снимок состояния раз в N тиков')
ap.add_argument('--difficulty', choices=tuple(C.DIFFICULTIES), default='normal')
ap.add_argument('--bots', type=int, default=0, help='сколько ботов добавить в команду')
ap.add_argument('--mode', default='session', choices=('session', 'endless', 'sandbox'))
ap.add_argument('--map', default='campus')
ap.add_argument('--seed', type=int, help='начальное число генератора для воспроизводимого теста')
ap.add_argument('--autostart', action='store_true', help='начать забег сразу после запуска')
ap.add_argument('--port-scan', type=int, default=20, help='сколько следующих портов пробовать, если занятый')
ap.add_argument('--bind', default='0.0.0.0', help='интерфейс сервера, 127.0.0.1 для локальных проверок')
args = ap.parse_args()

C.TICK_HZ = max(10, min(120, args.tick))
C.DT = 1.0 / C.TICK_HZ
C.SNAP_EVERY = max(1, args.snap)

from sgame import net  # noqa: E402
from sgame.bots import Bots  # noqa: E402
from sgame.classes.base import CLASSES, CLASS_ORDER  # noqa: E402
from sgame.world import World  # noqa: E402

WS_GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11'
BASE_DIR = os.path.dirname(os.path.abspath(__file__))
PUBLIC = os.path.join(BASE_DIR, 'public')
MIME = {'.html': 'text/html; charset=utf-8', '.js': 'application/javascript; charset=utf-8',
        '.css': 'text/css; charset=utf-8', '.json': 'application/json; charset=utf-8',
        '.png': 'image/png', '.svg': 'image/svg+xml', '.ico': 'image/x-icon', '.wasm': 'application/wasm'}
MAX_WS_MSG = 1 << 20
SEND_LIMIT = 512 << 10        # не слать снимки клиенту, у которого буфер отправки больше этого

WORLD = World(args.map, seed=args.seed)
WORLD.bots = Bots(WORLD)
WORLD.cfg['mode'] = args.mode
WORLD.cfg['difficulty'] = args.difficulty
WORLD.cfg['bots'] = max(0, min(C.MAX_PLAYERS, args.bots))
WORLD.netstat = {'tick_ms': 0.0, 'snap_ms': 0.0, 'kbps': 0.0, 'tick_max': 0.0,
                 'ticks': 0, 'snapshots': 0, 'ticks_total_ms': 0.0, 'snapshots_total_ms': 0.0,
                 'overruns': 0, 'slow_clients': 0}
STEP_ERRORS = [0]             # сколько тиков симуляции завершилось ошибкой (см. game_loop)
STATIC = net.static_defs()
CLIENTS = {}
PORT = args.port


def lan_ips():
    if args.bind != '0.0.0.0':
        return [args.bind]
    ips = []
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.connect(('10.255.255.255', 1))
        ip = s.getsockname()[0]
        s.close()
        if not ip.startswith('127.'):
            ips.append(ip)
    except OSError:
        pass
    try:
        for info in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET):
            ip = info[4][0]
            if not ip.startswith('127.') and ip not in ips:
                ips.append(ip)
    except OSError:
        pass
    return ips


def frame(data, text=False):
    """WebSocket-фрейм сервера: текстовый (JSON) или бинарный (снимок состояния)."""
    op = 0x81 if text else 0x82
    n = len(data)
    if n < 126:
        return bytes((op, n)) + data
    if n < 65536:
        return bytes((op, 126)) + n.to_bytes(2, 'big') + data
    return bytes((op, 127)) + n.to_bytes(8, 'big') + data


async def read_msg(reader):
    """Читает одно сообщение WebSocket. Возвращает (опкод, данные) или None при закрытии."""
    frag = b''
    while True:
        h = await reader.readexactly(2)
        b1, b2 = h[0], h[1]
        fin = b1 & 0x80
        op = b1 & 0x0F
        ln = b2 & 0x7F
        if ln == 126:
            ln = int.from_bytes(await reader.readexactly(2), 'big')
        elif ln == 127:
            ln = int.from_bytes(await reader.readexactly(8), 'big')
            if ln > MAX_WS_MSG:
                raise ValueError('frame too big')
        mask = await reader.readexactly(4) if b2 & 0x80 else None
        data = await reader.readexactly(ln) if ln else b''
        if mask:
            data = bytes(c ^ mask[i & 3] for i, c in enumerate(data))
        if op == 0x8:
            return None
        if op == 0x9:
            return 9, data
        if op == 0xA:
            continue
        frag += data
        if len(frag) > MAX_WS_MSG:
            raise ValueError('message too big')
        if fin:
            return 1, frag


class Client:
    __slots__ = ('w', 'cid', 'pid', 'name', 'n')

    def __init__(self, writer):
        self.w = writer
        self.cid = '%x' % id(writer)
        self.pid = 0
        self.name = ''
        self.n = 0


def write_client(cl, data):
    """Не теряем дельты: медленный клиент переподключится и получит полное состояние."""
    try:
        transport = cl.w.transport
        if transport.is_closing():
            return False
        if transport.get_write_buffer_size() >= SEND_LIMIT:
            WORLD.netstat['slow_clients'] += 1
            transport.abort()
            return False
        cl.w.write(data)
        return True
    except (OSError, RuntimeError):
        return False


def send(cl, obj):
    return write_client(cl, frame(json.dumps(obj, separators=(',', ':'), ensure_ascii=False).encode('utf-8'), True))


def broadcast(obj):
    data = frame(json.dumps(obj, separators=(',', ':'), ensure_ascii=False).encode('utf-8'), True)
    for cl in list(CLIENTS.values()):
        write_client(cl, data)


def host_id():
    ids = [p.id for p in WORLD.plist if p.online and not p.bot]
    return min(ids) if ids else 0


def clean_name(s):
    if not isinstance(s, str):
        s = ''
    s = ' '.join(s.split())[:16]
    return s or 'Студент'


def free_class(want=None, exclude=None):
    if want in CLASSES and WORLD.free_class(want, exclude):
        return want
    for c in CLASS_ORDER:
        if WORLD.free_class(c, exclude):
            return c
    return CLASS_ORDER[0]


def sync_bots():
    want = max(0, min(C.MAX_PLAYERS, int(WORLD.cfg.get('bots', 0))))
    bots = [p for p in WORLD.plist if p.bot]
    for p in bots[want:]:
        WORLD.remove_player(p)
    names = ('Бот-отличник', 'Бот-ботаник', 'Бот-староста', 'Бот-троечник', 'Бот-душнила', 'Бот-физрук',
             'Бот-гуманитарий', 'Бот-айтишник')
    i = 0
    while len([p for p in WORLD.plist if p.bot]) < want and len(WORLD.plist) < C.MAX_PLAYERS:
        WORLD.add_player('bot%d' % WORLD.next_pid, names[i % len(names)], free_class(), bot=True)
        i += 1


def lobby():
    broadcast(net.lobby_msg(WORLD, host_id()))


def on_join(cl, m):
    cid = str(m.get('cid') or '')[:64]
    name = clean_name(m.get('name'))
    want = m.get('cls') if m.get('cls') in CLASSES else None
    p = None
    for q in WORLD.plist:
        if q.cid == cid and not q.bot:
            p = q
            break
    if p is None:
        if len(WORLD.plist) >= C.MAX_PLAYERS or WORLD.phase in ('victory', 'defeat'):
            send(cl, {'t': 'full'})
            return
        p = WORLD.add_player(cid, name, free_class(want))
        if WORLD.phase != 'lobby':
            p.x, p.y = WORLD.nav.resolve(*WORLD.map['spawns'][0], p.r)
    else:
        p.online = True
        p.off_t = 0.0
        p.name = name
        p.inp.update(mx=0.0, my=0.0, fire=False, alt=False, shift=False, q=False, reload=False,
                     use=False, fire_press=False, alt_press=False, dismantle=False, seq=-1)
        p.seq = 0
    cl.pid = p.id
    cl.name = name
    send(cl, {'t': 'welcome', 'id': p.id, 'lan': lan_ips(), 'port': PORT, 'world': net.world_defs(WORLD),
              'defs': STATIC})
    send(cl, net.kind_msg())
    if WORLD.phase != 'lobby':
        # A rejoining client has missed spawn deltas. Seed the current positions before the next snapshot.
        for team, projectiles in enumerate((WORLD.pb, WORLD.eb)):
            for start in range(0, len(projectiles), 512):
                send(cl, {'t': 'projectiles', 'time': WORLD.time, 'team': team,
                          'items': [[pr.id, pr.kind, round(pr.x, 3), round(pr.y, 3), round(pr.vx, 3),
                                     round(pr.vy, 3), pr.r] for pr in projectiles[start:start + 512]]})
    send(cl, WORLD.you_msg(p))
    send(cl, WORLD.pending_cards(p) if p.cards else {'t': 'cards', 'c': None, 'src': ''})
    lobby()


def on_message(cl, m):
    t = m.get('t')
    if t == 'join':
        if not cl.pid:
            on_join(cl, m)
        return
    if not cl.pid:
        return
    p = WORLD.players.get(cl.pid)
    if p is None:
        return
    if t == 'ping':
        send(cl, {'t': 'pong', 'c': m.get('c', 0), 's': WORLD.time})
        return
    if t == 'cls' and WORLD.phase == 'lobby':
        c = m.get('cls')
        if c in CLASSES and WORLD.free_class(c, p) and WORLD.set_class(p, c):
            send(cl, WORLD.you_msg(p))
            lobby()
        return
    if t == 'stats':
        send(cl, WORLD.you_msg(p))
        return
    if t == 'cards_state':
        send(cl, WORLD.pending_cards(p) if p.cards else {'t': 'cards', 'c': None, 'src': ''})
        return
    is_host = host_id() == cl.pid
    if is_host and WORLD.phase == 'lobby':
        if t == 'start':
            WORLD.start()
            lobby()
            return
        if t == 'cfg':
            if m.get('mode') in ('session', 'endless', 'sandbox'):
                WORLD.cfg['mode'] = m['mode']
            if m.get('difficulty') in C.DIFFICULTIES:
                WORLD.cfg['difficulty'] = m['difficulty']
            mp = m.get('map')
            if mp in ('campus', 'twin', 'complex') and mp != WORLD.map_name:
                WORLD.cfg['map'] = mp
                WORLD.load_map(mp)
                for q in WORLD.plist:
                    q.x, q.y = WORLD.nav.resolve(*WORLD.map['spawns'][0], q.r)
                broadcast({'t': 'map', 'world': net.world_defs(WORLD)})
            try:
                WORLD.cfg['bots'] = max(0, min(C.MAX_PLAYERS, int(m.get('bots', WORLD.cfg['bots']))))
            except (TypeError, ValueError):
                pass
            sync_bots()
            lobby()
            return
    if is_host and t == 'restart' and WORLD.phase in ('victory', 'defeat'):
        WORLD.to_lobby()
        lobby()
        return
    if net.handle_msg(WORLD, p, m, is_host):
        lobby()


async def ws_session(reader, writer, headers):
    key = headers.get('sec-websocket-key', '')
    accept = base64.b64encode(hashlib.sha1((key + WS_GUID).encode()).digest()).decode()
    writer.write(('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n'
                  'Sec-WebSocket-Accept: ' + accept + '\r\n\r\n').encode())
    await writer.drain()
    cl = Client(writer)
    CLIENTS[cl.cid] = cl
    try:
        while True:
            msg = await read_msg(reader)
            if msg is None:
                break
            op, data = msg
            if op == 9:
                writer.write(bytes((0x8A, len(data))) + data)
                continue
            try:
                m = json.loads(data.decode('utf-8'))
            except (ValueError, UnicodeDecodeError):
                continue
            if isinstance(m, dict):
                try:
                    on_message(cl, m)
                except Exception:  # noqa: BLE001
                    import traceback
                    traceback.print_exc()
    except (asyncio.IncompleteReadError, ConnectionError, ValueError, OSError, asyncio.LimitOverrunError):
        pass
    finally:
        CLIENTS.pop(cl.cid, None)
        if cl.pid and not any(c.pid == cl.pid for c in CLIENTS.values()):
            p = WORLD.players.get(cl.pid)
            if p is not None:
                if WORLD.phase == 'lobby':
                    WORLD.remove_player(p)
                else:
                    p.online = False      # персонаж остаётся в забеге до возвращения игрока
                    p.off_t = 0.0
        try:
            writer.close()
        except Exception:  # noqa: BLE001
            pass
        lobby()


async def http_reply(writer, code, body, ctype='text/plain; charset=utf-8'):
    reason = {200: 'OK', 204: 'No Content', 404: 'Not Found', 405: 'Method Not Allowed'}.get(code, 'OK')
    head = ('HTTP/1.1 %d %s\r\nContent-Type: %s\r\nContent-Length: %d\r\nCache-Control: no-store\r\n'
            'Connection: keep-alive\r\n\r\n' % (code, reason, ctype, len(body)))
    writer.write(head.encode('latin-1') + body)
    await writer.drain()


def status_obj():
    ns = WORLD.netstat
    return {'tick_hz': C.TICK_HZ, 'overruns': ns['overruns'], 'slow_clients': ns['slow_clients'],
            'snapshot_hz': C.TICK_HZ / C.SNAP_EVERY, 'tick_ms': round(ns['tick_ms'], 3), 'tick_max_ms': round(ns['tick_max'], 3),
            'snap_ms': round(ns['snap_ms'], 3), 'kbps': round(ns['kbps'], 1), 'clients': len(CLIENTS),
            'sample': {k: ns[k] for k in ('ticks', 'snapshots', 'ticks_total_ms', 'snapshots_total_ms')},
            'phase_seconds': {k: v for k, v in WORLD.prof.items() if k not in ('max', 'n')},
            'phase': WORLD.phase, 'wave': WORLD.dir.wave, 'players': len(WORLD.plist), 'seed': args.seed,
            'wave_planned': WORLD.dir.total, 'wave_peak': WORLD.dir.peak_alive,
            'enemies': len(WORLD.enemies), 'projectiles': len(WORLD.pb) + len(WORLD.eb),
            'agents': len(WORLD.agents), 'structs': len(WORLD.structs), 'events': len(WORLD.evq),
            'errors': STEP_ERRORS[0]}


async def handle(reader, writer):
    try:
        while True:
            head = await reader.readuntil(b'\r\n\r\n')
            lines = head.decode('latin-1').split('\r\n')
            parts = lines[0].split(' ')
            if len(parts) < 2:
                break
            method, path = parts[0], parts[1].split('?')[0]
            headers = {}
            for ln in lines[1:]:
                if ':' in ln:
                    k, v = ln.split(':', 1)
                    headers[k.strip().lower()] = v.strip()
            if headers.get('upgrade', '').lower() == 'websocket':
                await ws_session(reader, writer, headers)
                return
            if method not in ('GET', 'HEAD'):
                await http_reply(writer, 405, b'')
                break
            if path == '/favicon.ico':
                await http_reply(writer, 204, b'')
            elif path == '/defs':
                await http_reply(writer, 200, json.dumps(STATIC, ensure_ascii=False).encode('utf-8'), MIME['.json'])
            elif path == '/status':
                await http_reply(writer, 200, json.dumps(status_obj()).encode('utf-8'), MIME['.json'])
            else:
                rel = 'index.html' if path == '/' else path.lstrip('/')
                full = os.path.normpath(os.path.join(PUBLIC, rel))
                if not full.startswith(PUBLIC) or not os.path.isfile(full):
                    await http_reply(writer, 404, b'not found')
                else:
                    with open(full, 'rb') as f:
                        body = f.read()
                    await http_reply(writer, 200, b'' if method == 'HEAD' else body,
                                     MIME.get(os.path.splitext(full)[1], 'application/octet-stream'))
            if headers.get('connection', '').lower() == 'close':
                break
    except (asyncio.IncompleteReadError, ConnectionError, OSError, asyncio.LimitOverrunError):
        pass
    finally:
        try:
            writer.close()
        except Exception:  # noqa: BLE001
            pass


async def game_loop():
    """Фиксированный шаг симуляции. При перегрузке накопившиеся тики не догоняются бесконечно."""
    dt = C.DT
    deadline = time.perf_counter() + dt
    sent = 0
    t_sent = time.perf_counter()
    ak_sent = [0]
    last_phase = ['lobby']
    while True:
        await asyncio.sleep(max(0.0, deadline - time.perf_counter()))
        now = time.perf_counter()
        if now < deadline:
            continue
        ns = WORLD.netstat
        if now - deadline >= dt:
            ns['overruns'] += 1
            deadline = now  # не догоняем пропущенное время пачкой тиков
        deadline += dt
        t0 = time.perf_counter()
        try:
            WORLD.step()
        except Exception:
            STEP_ERRORS[0] += 1
            if STEP_ERRORS[0] <= 5 or STEP_ERRORS[0] % 300 == 0:
                import traceback
                traceback.print_exc()
            WORLD.release_query_buffers()
        el = (time.perf_counter() - t0) * 1000.0
        ns['tick_ms'] = ns['tick_ms'] * 0.95 + el * 0.05
        ns['ticks'] += 1
        ns['ticks_total_ms'] += el
        ns['tick_max'] = max(ns['tick_max'], el)
        snapshot_due = WORLD.tick % C.SNAP_EVERY == 0
        # личные сообщения игрокам
        for p in WORLD.plist:
            if p.msgs:
                for cl in list(CLIENTS.values()):
                    if cl.pid == p.id:
                        for m in p.msgs:
                            send(cl, m)
                p.msgs.clear()
        # снимок состояния
        if not any(cl.pid for cl in CLIENTS.values()):
            WORLD.pspawn.clear()
            WORLD.pdespawn.clear()
            WORLD.fx.clear()
        elif WORLD.phase != 'lobby' and snapshot_due:
            t0 = time.perf_counter()
            data = frame(net.build_snapshot(WORLD))
            ns = WORLD.netstat
            elapsed_ms = (time.perf_counter() - t0) * 1000.0
            ns['snap_ms'] = ns['snap_ms'] * 0.9 + elapsed_ms * 0.1
            ns['snapshots'] += 1
            ns['snapshots_total_ms'] += elapsed_ms
            sent += len(data)
            for cl in list(CLIENTS.values()):
                if cl.pid:
                    write_client(cl, data)
            if len(net.KIND_IDS) > ak_sent[0]:
                ak_sent[0] = len(net.KIND_IDS)
                broadcast(net.kind_msg())
            if WORLD.phase in ('victory', 'defeat') and last_phase[0] != WORLD.phase:
                broadcast({'t': 'end', 'win': WORLD.phase == 'victory', 'reason': WORLD.defeat_reason, 'wave': WORLD.dir.wave,
                           'time': WORLD.time,
                           'stats': [{'id': p.id, 'name': p.name, 'cls': p.cls, 'kills': p.kills, 'dmg': int(p.dmg),
                                      'heal': int(p.heal), 'unit': int(p.unit_dmg), 'downs': p.downs,
                                      'ups': len(p.ups)} for p in WORLD.plist]})
            last_phase[0] = WORLD.phase
        if now - t_sent >= 1.0:
            WORLD.netstat['kbps'] = sent / 1024.0 / (now - t_sent)
            sent = 0
            t_sent = now



async def run_server():
    global PORT
    server = None
    for p in range(args.port, args.port + max(1, args.port_scan)):
        try:
            server = await asyncio.start_server(handle, args.bind, p)
            PORT = server.sockets[0].getsockname()[1]
            break
        except OSError:
            continue
    if server is None:
        print('Не удалось занять ни один порт из диапазона %d–%d' % (args.port, args.port + args.port_scan - 1))
        return
    sync_bots()
    if args.autostart:
        WORLD.start()
    ips = lan_ips() if args.bind == '0.0.0.0' else [args.bind]
    print('=' * 60)
    print('  СЕССИЯ — сервер запущен (%d тиков/с, %g снимков/с)' % (C.TICK_HZ, C.TICK_HZ / C.SNAP_EVERY))
    print('  Игроки открывают в браузере (с любого компьютера в сети):')
    for ip in ips:
        print('     http://%s:%d' % (ip, PORT))
    if not ips:
        print('     http://localhost:%d' % PORT)
    print('  Состояние сервера: http://localhost:%d/status' % PORT)
    print('  Остановить: Ctrl+C')
    print('=' * 60, flush=True)
    asyncio.get_event_loop().create_task(game_loop())
    async with server:
        await server.serve_forever()


def main():
    try:
        asyncio.run(run_server())
    except KeyboardInterrupt:
        print('\nСервер остановлен.')


if __name__ == '__main__':
    main()
