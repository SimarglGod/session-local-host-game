# -*- coding: utf-8 -*-
"""Этап VII — Мучение. Преподаватель: Демон (компьютерные сети).

Атаки:
  * TCP с повторной отправкой — пакет, потерянный по дороге, отправляется заново;
  * UDP — быстрые прямолинейные очереди пакетов;
  * Traceroute — цепочка «прыжков», каждый удар запускает следующий;
  * Broadcast — пакеты во все стороны и волна;
  * Потеря пакетов — «потерянные» пакеты приходят туда, где игроки;
  * DDoS — плотный поток пакетов;
  * Модель OSI — семь слоёв, каждый со своей атакой;
  * Создание вражеских сетей — сети сразу атакуют разработчика.

Особая атака «Кстати, ещё нужно сдать…»: при падении здоровья примерно до 18 %
Демон разворачивает около десяти вражеских сетей сразу (число растёт с игроками).
Преподаватель остаётся уязвимым; сети переживают его смерть и остаются отдельными
целями до конца волны. Если Демона убили до активации атаки — она не запускается:
проверка порога происходит только в живом боссе.
"""
from ..defs import ENEMY, PF_HOMING, pk
from ..enemies.fam6_net import NET
from ..hazards import area_weaken, link_danger
from ..util import atan2, cos, sin, turn_toward
from .core import (BossDef, fan, players, register_boss, rep, ring, summons, zone_circle, zone_line)

P_TCP = pk('dtcp', 7, 'square', '#4fc3f7')
P_UDP = pk('dudp', 5, 'capsule', '#ff8a65')

KST_HP_FRAC = 0.18       # порог особой атаки «Кстати, ещё нужно сдать…»
KST_BASE = 8            # базовое число сетей (в соло получается десять)
KST_MAX = 16


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _nearest_player(w, x, y):
    best = None
    bd = 1e18
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        d2 = (p.x - x) ** 2 + (p.y - y) ** 2
        if d2 < bd:
            bd = d2
            best = p
    return best


def _retrans_tick(turn, speed, delay):
    """Пакет TCP: поворачивается к цели и повторно отправляется, если «потерялся»."""
    def tick(w, p, dt):
        d = p.d
        if d is None:
            return
        t = d.get('tgt')
        if t is not None and t.__class__.__name__ != 'Player':
            t = None                      # цель — не игрок
        if t is None or t.downed or t.dead or not t.online:
            t = _nearest_player(w, p.x, p.y)
            d['tgt'] = t
        if t is not None:
            dx = t.x - p.x
            dy = t.y - p.y
            if dx * dx + dy * dy > 4.0:
                na = turn_toward(atan2(p.vy, p.vx), atan2(dy, dx), turn * dt)
                p.vx = cos(na) * speed
                p.vy = sin(na) * speed
        d['rt'] = d.get('rt', delay) - dt
        if d['rt'] <= 0.0:
            left = d.get('left', 0)
            if left > 0:
                d['left'] = left - 1
                d['rt'] = delay
                a = atan2(p.vy, p.vx)
                nd = {'tick': _retrans_tick(turn, speed, delay), 'tgt': t, 'left': left - 1, 'rt': delay}
                w.efire(p.kind, p.x, p.y, cos(a) * speed, sin(a) * speed, p.dmg,
                        src=p.src, ctx=p.ctx, life=2.4, fl=PF_HOMING, d=nd)
    return tick


def _tcp_packet(w, e, t, ang, left, turn=3.2, delay=1.1, speed=250.0, dmg=None, life=3.2):
    """Создаёт пакет TCP с правом повторной отправки."""
    d = {'tick': _retrans_tick(turn, speed, delay), 'tgt': t, 'left': left, 'rt': delay}
    return w.efire(P_TCP, e.x + cos(ang) * e.r, e.y + sin(ang) * e.r,
                   cos(ang) * speed, sin(ang) * speed,
                   e.dmg * 0.6 if dmg is None else dmg,
                   src=e, ctx=e.ctx, life=life, fl=PF_HOMING, d=d)


# ------------------------------------------------------------------ TCP с повторной отправкой
def atk_tcpretrans(w, e, at, dt):
    """Пакеты TCP доставляются с повторной отправкой: потерянный пакет приходит снова."""
    d = e.d
    if 'tp' not in d['rep']:
        d['rep']['tp'] = 1
        t = e.tgt
        if t is not None:
            a = atan2(t.y - e.y, t.x - e.x)
            for i in range(2):
                _tcp_packet(w, e, t, a + (i - 0.5) * 0.3, 2)
    if rep(e, 'tr', 1.35, at):
        t = e.tgt
        if t is not None:
            a = atan2(t.y - e.y, t.x - e.x)
            _tcp_packet(w, e, t, a, 1)
    return at > 3.6


# ------------------------------------------------------------------ UDP
def atk_udp(w, e, at, dt):
    """UDP: быстрые прямолинейные очереди пакетов."""
    d = e.d
    if 'ud' not in d['rep']:
        d['rep']['ud'] = 1
    n = int(at / 0.42) + 1
    if rep(e, 'uv', 0.42, at) and n <= 5:
        t = e.tgt
        a = atan2(t.y - e.y, t.x - e.x) if t is not None else e.ang
        for i in range(7):
            ang = a + (i - 3) * 0.13
            w.efire(P_UDP, e.x + cos(ang) * e.r, e.y + sin(ang) * e.r,
                    cos(ang) * 520.0, sin(ang) * 520.0, e.dmg * 0.4, src=e, ctx=e.ctx, life=1.9)
    return at > 3.4


# ------------------------------------------------------------------ Traceroute
def _trace_next(w, e, pts, i):
    """Следующий «прыжок» трассировки: удар запускает следующий."""
    if i >= len(pts):
        return
    x, y = pts[i]

    def post(w2, z):
        _trace_next(w2, e, pts, i + 1)

    zone_circle(w, e, x, y, 100.0, 1.0, e.dmg * 0.65, kind=2, d={'post': post})
    _warn(w, x, y, 100.0, 2)


def atk_traceroute(w, e, at, dt):
    """Traceroute: цепочка «прыжков» — каждый удар открывает следующий."""
    d = e.d
    if 'tr' not in d['rep']:
        d['rep']['tr'] = 1
        ps = players(w)
        pts = []
        if ps:
            p = ps[0]
            for i in range(4):
                pts.append((p.x + p.vx * 0.4 + w.rnd.uniform(-160.0, 160.0),
                            p.y + p.vy * 0.4 + w.rnd.uniform(-160.0, 160.0)))
        else:
            pts = [(e.x, e.y)]
        _trace_next(w, e, pts, 0)
    return at > 3.8


# ------------------------------------------------------------------ Broadcast
def atk_broadcast(w, e, at, dt):
    """Broadcast: пакеты во все стороны плюс расходящаяся волна."""
    d = e.d
    if 'bc' not in d['rep']:
        d['rep']['bc'] = 1
        ring(w, e, 22, w.rnd.random() * 6.283, P_TCP, 250.0, e.dmg * 0.4)
        w.front(ENEMY, e.x, e.y, 0.0, 320.0, 760.0, 110.0, e.dmg * 0.6, e.ctx, kind=1)
        _warn(w, e.x, e.y, 360.0)
    if rep(e, 'bv', 1.2, at):
        ring(w, e, 16, at * 1.3, P_TCP, 290.0, e.dmg * 0.35)
    return at > 3.6


# ------------------------------------------------------------------ Потеря пакетов
def atk_packetloss(w, e, at, dt):
    """Потеря пакетов: «потерянные» пакеты приходят туда, где находятся игроки."""
    d = e.d
    if 'pl' not in d['rep']:
        d['rep']['pl'] = 1
        for i in range(16):
            a = i * 6.283 / 16 + w.rnd.uniform(-0.12, 0.12)
            w.efire(P_UDP, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 430.0, sin(a) * 430.0, e.dmg * 0.35, src=e, ctx=e.ctx, life=2.0)
        w.announce('Потеря пакетов!')
    if at > 1.6 and 'pl2' not in d['rep']:
        d['rep']['pl2'] = 1
        for p in players(w):
            x = p.x + p.vx * 0.35
            y = p.y + p.vy * 0.35
            zone_circle(w, e, x, y, 118.0, 1.2, e.dmg * 0.85, kind=2)
            _warn(w, x, y, 118.0, 2)
    return at > 3.8


# ------------------------------------------------------------------ DDoS
def atk_ddos(w, e, at, dt):
    """DDoS: плотный поток пакетов с нарастающей скоростью."""
    d = e.d
    if 'dd' not in d['rep']:
        d['rep']['dd'] = 1
        w.announce('DDoS!')
    n = int(at / 0.55) + 1
    if rep(e, 'dw', 0.55, at) and n <= 4:
        ring(w, e, 24, at * 1.7, P_TCP, 290.0 + n * 45.0, e.dmg * 0.38)
    return at > 4.0


# ------------------------------------------------------------------ Модель OSI
OSI_LAYERS = (
    '1. Физический',
    '2. Канальный',
    '3. Сетевой',
    '4. Транспортный',
    '5. Сеансовый',
    '6. Представительский',
    '7. Прикладной',
)


def atk_osi(w, e, at, dt):
    """Модель OSI: семь слоёв, каждый — своя атака."""
    d = e.d
    step = int(at / 0.72)
    if step != d.get('osi_step') and step < len(OSI_LAYERS):
        d['osi_step'] = step
        _osi_layer(w, e, step)
    return at > 5.3


def _osi_layer(w, e, step):
    """Один слой модели OSI."""
    t = e.tgt
    if step == 0:                                   # физический — волна по фронту
        w.front(ENEMY, e.x, e.y, e.ang, 300.0, 700.0, 105.0, e.dmg * 0.55, e.ctx, kind=1)
        _warn(w, e.x, e.y, 320.0)
    elif step == 1:                                 # канальный — опасные связи между узлами
        a = e.ang
        nodes = []
        for i in range(2):
            x = e.x + cos(a + i * 3.14159) * 240.0
            y = e.y + sin(a + i * 3.14159) * 240.0
            pos = w.nav.nearest_free(x, y, 14.0)
            if pos is None:
                continue
            nodes.append(w.spawn_enemy(NET.id, pos[0], pos[1], e.ctx))
        if len(nodes) == 2:
            w.link(nodes[0], nodes[1], 'osi', ENEMY, 8.0, 0.4, e.dmg * 0.45,
                   link_danger, e.ctx, {'w': 14.0})
            w.fx.append(('link', nodes[0].x, nodes[0].y, nodes[1].x, nodes[1].y, 1))
    elif step == 2:                                 # сетевой — секторы
        off = atan2(t.y - e.y, t.x - e.x) if t is not None else e.ang
        for i in range(3):
            a = off + i * 2.094
            zone_line(w, e, e.x, e.y, a, 760.0, 58.0, 1.1, e.dmg * 0.7, kind=2)
            _warn(w, e.x + cos(a) * 300.0, e.y + sin(a) * 300.0, 120.0, 2)
    elif step == 3:                                 # транспортный — самонаводящиеся пакеты
        if t is not None:
            a = atan2(t.y - e.y, t.x - e.x)
            for i in range(3):
                _tcp_packet(w, e, t, a + (i - 1) * 0.28, 1)
    elif step == 4:                                 # сеансовый — зоны под игроками
        for p in players(w):
            x = p.x + p.vx * 0.35
            y = p.y + p.vy * 0.35
            zone_circle(w, e, x, y, 112.0, 1.15, e.dmg * 0.7, kind=2)
            _warn(w, x, y, 112.0, 2)
    elif step == 5:                                 # представительский — гашение союзных снарядов
        w.area('weaken', e.x, e.y, 320.0, 3.2, 0.1, ENEMY, area_weaken,
               power=0.5, follow=e, src=e.ctx)
        _warn(w, e.x, e.y, 320.0, 3)
    else:                                           # прикладной — призыв сетей
        _deploy_nets(w, e, 2, False)


# ------------------------------------------------------------------ вражеские сети
def _deploy_nets(w, e, n, announce=True):
    """Разворачивает вражещие сети вокруг разработчика: они сразу идут на него."""
    dev = w.devs[0] if w.devs else None
    cx = dev.x if dev is not None else e.x
    cy = dev.y if dev is not None else e.y
    made = 0
    for i in range(n):
        a = i * 6.283 / max(1, n) + w.rnd.uniform(-0.25, 0.25)
        r = w.rnd.uniform(170.0, 330.0)
        x = cx + cos(a) * r
        y = cy + sin(a) * r
        pos = w.nav.nearest_free(x, y, 14.0)
        if pos is None:
            continue
        w.spawn_enemy(NET.id, pos[0], pos[1], e.ctx)
        made += 1
    if announce and made:
        w.announce('Вражеские сети! Срочно уничтожьте их!')
    return made


def atk_nets(w, e, at, dt):
    """Создание вражеских сетей: сети атакуют разработчика, их надо быстро убить."""
    d = e.d
    if 'nt' not in d['rep']:
        d['rep']['nt'] = 1
        n = 3 + max(0, len(players(w)) - 1)
        _deploy_nets(w, e, n)
    if rep(e, 'nv', 1.1, at):
        fan(w, e, e.ang, 4, 0.2, P_TCP, 250.0, e.dmg * 0.35)
    return at > 3.4


# ------------------------------------------------------------------ «Кстати, ещё нужно сдать…»
def atk_kst(w, e, at, dt):
    """Особая атака: разом разворачивает десяток вражеских сетей.

    Преподаватель остаётся уязвимым и продолжает атаковать; сети не исчезают после
    его смерти — они остаются отдельными целями до конца волны.
    """
    d = e.d
    if 'ks' not in d['rep']:
        d['rep']['ks'] = 1
        n = min(KST_MAX, KST_BASE + 2 * max(1, len(players(w))))
        _deploy_nets(w, e, n)
        w.announce('Кстати, ещё нужно сдать...')
    if rep(e, 'kv', 1.15, at):
        fan(w, e, e.ang, 5, 0.19, P_TCP, 285.0, e.dmg * 0.45)
    return at > 3.8


# ------------------------------------------------------------------ преподаватель
class Demon(BossDef):
    stage = 6
    key = 'demon'
    name = 'Демон'
    discipline = 'компьютерные сети'
    r = 66.0
    spd = 96.0
    dmg = 32.0
    color = '#8e24aa'
    rest = 1.4
    keep = 300.0
    attacks = {'tcpretrans': (atk_tcpretrans, 3.7), 'udp': (atk_udp, 3.5),
               'traceroute': (atk_traceroute, 3.9), 'broadcast': (atk_broadcast, 3.7),
               'packetloss': (atk_packetloss, 3.9), 'ddos': (atk_ddos, 4.1),
               'osi': (atk_osi, 5.4), 'nets': (atk_nets, 3.5), 'kst': (atk_kst, 3.9)}

    def rotation(self, w, e):
        frac = e.hp / e.max_hp if e.max_hp > 0.0 else 1.0
        base = ('nets', 'tcpretrans', 'udp', 'traceroute', 'broadcast', 'packetloss', 'ddos', 'osi')
        if frac < 0.55:
            base = ('nets', 'udp', 'tcpretrans', 'packetloss', 'broadcast', 'osi', 'traceroute', 'ddos')
        if frac < KST_HP_FRAC and 'kst' not in e.d['done']:
            # особая атака — только один раз и только пока Демон жив
            e.d['done'].add('kst')
            return ('kst',) + base
        return base

    def summon(self, w, e, n):
        """Модификатор «Призыв противников»: сети и TCP."""
        picks = (NET.id, NET.id, NET.id)
        for i in range(n):
            summons(w, e, picks[i % len(picks)], 1)


register_boss(Demon)
