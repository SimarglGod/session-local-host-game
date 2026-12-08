# -*- coding: utf-8 -*-
"""Этап VII — Мучение. Семейство fam=6: компьютерные сети.

Противники:
  * TCP — самонаводящиеся пакеты;
  * UDP — быстрые прямолинейные атаки;
  * Маршрутизатор — перенаправляет снаряды к игрокам;
  * Коммутатор — дублирует атаки;
  * Firewall — ослабляет союзные снаряды;
  * DHCP — усиливает мобильность и сопротивляемость врагов;
  * Сетевой червь — прикрепляется к инфраструктуре (сооружениям/агентам) и вредит ей;
  * Ping — отмечает цель.

Вспомогательный тип «вражеская сеть» (её разворачивает Демон) зарегистрирован с cost=0:
в волны она не попадает, но считается частью семейства.
"""
from ..defs import ENEMY, EF_BOSS, EF_DEAD, PF_HOMING, pk
from ..hazards import area_weaken
from ..util import atan2, cos, sin, sqrt, turn_toward
from .core import enemy

# ------------------------------------------------------------------ виды снарядов
P_TCP = pk('ntcp', 7, 'square', '#4fc3f7')
P_UDP = pk('nudp', 5, 'capsule', '#ff8a65')
P_ROUTE = pk('nroute', 8, 'diamond', '#ba68c8')
P_SWITCH = pk('nswitch', 7, 'star', '#ffd54f')
P_PING = pk('nping', 7, 'ring', '#81c784')


# ------------------------------------------------------------------ общие помощники
def _state(e):
    """Личное состояние противника (создаётся один раз за жизнь)."""
    if e.d is None:
        e.d = {}
    return e.d


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _nearest_player(w, x, y):
    """Ближайший живой игрок (список игроков короткий — линейный поиск дешевле хеша)."""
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


def _homing_tick(turn=4.0, speed=None):
    """Самонаведение вражеского снаряда: плавно поворачивается к цели-игроку."""
    def tick(w, p, dt):
        d = p.d
        if d is None:
            return
        t = d.get('tgt')
        if t is not None and t.__class__.__name__ != 'Player':
            t = None                      # цель — не игрок (например, у загипнотизированного противника)
        if t is None or t.downed or t.dead or not t.online:
            t = _nearest_player(w, p.x, p.y)
            d['tgt'] = t
        if t is None:
            return
        dx = t.x - p.x
        dy = t.y - p.y
        if dx * dx + dy * dy < 4.0:
            return
        sp = speed if speed else ((p.vx * p.vx + p.vy * p.vy) ** 0.5 or 300.0)
        na = turn_toward(atan2(p.vy, p.vx), atan2(dy, dx), turn * dt)
        p.vx = cos(na) * sp
        p.vy = sin(na) * sp
    return tick


def _keep_distance(w, e, t, rmin, rmax, strafe=0.5):
    """Держит дистанцию до цели (общий приём для дальних противников)."""
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if not e.los or dist > rmax:
        w.chase(e, e.spd)
    elif dist < rmin:
        e.vx += (-dx / dist * e.spd - e.vx) * 0.3
        e.vy += (-dy / dist * e.spd - e.vy) * 0.3
    else:
        e.vx += (-dy / dist * e.spd * strafe * e.a - e.vx) * 0.3
        e.vy += (dx / dist * e.spd * strafe * e.a - e.vy) * 0.3


# ------------------------------------------------------------------ TCP
def beh_tcp(w, e, dt):
    """TCP: самонаводящиеся пакеты — соединение держится до доставки."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_distance(w, e, t, pr.get('rmin', 240.0), pr.get('rmax', 470.0), pr.get('strafe', 0.45))
    d['cd'] = d.get('cd', pr.get('cd', 2.5)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 2.5)
    a = atan2(t.y - e.y, t.x - e.x)
    for i in range(pr.get('n', 2)):
        ang = a + (i - (pr.get('n', 2) - 1) * 0.5) * 0.22
        w.enemy_shot(e, P_TCP, ang, pr.get('pspd', 250.0), dmg=e.dmg * 0.65, life=4.0,
                     fl=PF_HOMING, d={'tick': _homing_tick(pr.get('turn', 3.4), pr.get('pspd', 250.0)),
                                      'tgt': t})


# ------------------------------------------------------------------ UDP
def beh_udp(w, e, dt):
    """UDP: быстрые прямолинейные очереди пакетов без подтверждения."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_distance(w, e, t, pr.get('rmin', 260.0), pr.get('rmax', 520.0), pr.get('strafe', 0.6))
    d['cd'] = d.get('cd', pr.get('cd', 2.2)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 2.2)
    a = atan2(t.y - e.y, t.x - e.x)
    n = pr.get('n', 5)
    for i in range(n):
        ang = a + (i - (n - 1) * 0.5) * pr.get('spread', 0.12)
        w.enemy_shot(e, P_UDP, ang, pr.get('pspd', 520.0), dmg=e.dmg * 0.45, life=1.8)


# ------------------------------------------------------------------ Маршрутизатор
def beh_router(w, e, dt):
    """Маршрутизатор: перенаправляет вражеские пакеты, проходящие рядом, к игрокам."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_distance(w, e, t, pr.get('rmin', 280.0), pr.get('rmax', 520.0), pr.get('strafe', 0.4))
    if d.get('area') is None:
        d['area'] = w.area('redirect', e.x, e.y, pr.get('rad', 210.0), 3600.0, pr.get('iv', 0.15), ENEMY,
                           _redirect_fn, power=pr.get('turn', 3.2), follow=e, src=e.ctx)
    if e.cd <= 0.0 and e.los:
        e.cd = pr.get('cd', 3.0)
        a = atan2(t.y - e.y, t.x - e.x)
        w.enemy_shot(e, P_ROUTE, a, pr.get('pspd', 230.0), dmg=e.dmg * 0.5, life=3.0)


def _redirect_fn(w, a):
    """Поворачивает вражеские снаряды в радиусе маршрутизатора к ближайшему игроку."""
    turn = a.power
    r2 = a.r * a.r
    n = 0
    limit = 6
    for b in w.eb:
        if n >= limit:
            break
        dx = b.x - a.x
        dy = b.y - a.y
        if dx * dx + dy * dy > r2:
            continue
        t = _nearest_player(w, b.x, b.y)
        if t is None:
            continue
        sp = (b.vx * b.vx + b.vy * b.vy) ** 0.5 or 260.0
        na = turn_toward(atan2(b.vy, b.vx), atan2(t.y - b.y, t.x - b.x), turn * 0.15)
        b.vx = cos(na) * sp
        b.vy = sin(na) * sp
        n += 1


# ------------------------------------------------------------------ Коммутатор
def beh_switch(w, e, dt):
    """Коммутатор: дублирует атаку — второй залп уходит с задержкой и с другой стороны."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_distance(w, e, t, pr.get('rmin', 250.0), pr.get('rmax', 480.0), pr.get('strafe', 0.5))
    if d.get('dup') is not None:
        d['dup'] -= dt
        if d['dup'] <= 0.0:
            _switch_volley(w, e, d.pop('dupang'), True)
            d['dup'] = None
        return
    d['cd'] = d.get('cd', pr.get('cd', 2.6)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 2.6)
    a = atan2(t.y - e.y, t.x - e.x)
    _switch_volley(w, e, a, False)
    d['dupang'] = a
    d['dup'] = pr.get('dup_t', 0.35)


def _switch_volley(w, e, ang, copy):
    """Залп коммутатора; копия идёт с зеркальным разбросом — пакеты дублируются."""
    pr = e.def_.params
    n = pr.get('n', 4)
    spread = pr.get('spread', 0.2)
    mir = -1.0 if copy else 1.0
    for i in range(n):
        k = (i - (n - 1) * 0.5) * spread * mir
        w.enemy_shot(e, P_SWITCH, ang + k, pr.get('pspd', 270.0), dmg=e.dmg * 0.5, life=2.6)


# ------------------------------------------------------------------ Firewall
def beh_firewall(w, e, dt):
    """Firewall: стоит на месте и ослабляет союзные снаряды, проходящие через него."""
    pr = e.def_.params
    d = _state(e)
    e.vx = e.vy = 0.0
    if d.get('area') is None:
        d['area'] = w.area('weaken', e.x, e.y, pr.get('rad', 190.0), 3600.0, pr.get('iv', 0.15), ENEMY,
                           area_weaken, power=pr.get('weaken', 0.5), follow=e, src=e.ctx)
    t = e.tgt
    if t is None:
        return
    d['cd'] = d.get('cd', pr.get('cd', 2.8)) - dt
    if d['cd'] > 0.0 or not e.los:
        return
    d['cd'] = pr.get('cd', 2.8)
    a = atan2(t.y - e.y, t.x - e.x)
    for i in range(pr.get('n', 3)):
        ang = a + (i - (pr.get('n', 3) - 1) * 0.5) * 0.18
        w.enemy_shot(e, P_TCP, ang, pr.get('pspd', 240.0), dmg=e.dmg * 0.45, life=2.8)


# ------------------------------------------------------------------ DHCP
def beh_dhcp(w, e, dt):
    """DHCP: раздаёт адреса — усиливает мобильность и сопротивляемость соседних врагов."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is not None:
        _keep_distance(w, e, t, pr.get('rmin', 300.0), pr.get('rmax', 560.0), pr.get('strafe', 0.5))
    else:
        e.vx = e.vy = 0.0
    d['cd'] = d.get('cd', pr.get('cd', 2.4)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 2.4)
    out = e.d.setdefault('q', [])
    w.enemies_in(e.x, e.y, pr.get('rad', 330.0), out)
    dur = pr.get('dur', 5.0)
    for o in out:
        if o is e or (o.fl & EF_DEAD) or (o.fl & EF_BOSS):
            continue
        w.add_status(o, 'speed_up', pr.get('spd_bonus', 0.3), dur, None, set=True)
        w.add_status(o, 'dmg_up', pr.get('dmg_bonus', 0.25), dur, None, set=True)
        w.add_status(o, 'resist', pr.get('resist', 0.3), dur, None, set=True)
    if out:
        w.fx.append(('pulse', e.x, e.y, pr.get('rad', 330.0), 0))


# ------------------------------------------------------------------ Сетевой червь
def beh_worm(w, e, dt):
    """Сетевой червь: прикрепляется к сооружению или агенту и грызёт его."""
    pr = e.def_.params
    d = _state(e)
    u = d.get('host')
    if u is not None:
        if u.dead:
            d['host'] = None
            u = None
        else:
            dx = u.x - e.x
            dy = u.y - e.y
            dist = sqrt(dx * dx + dy * dy) or 1.0
            if dist > e.r + u.r + 8.0:
                w.move_to(e, u.x, u.y, e.spd)
            else:
                e.vx = e.vy = 0.0
                e.x = u.x
                e.y = u.y
            d['t'] = d.get('t', 0.0) - dt
            if d['t'] <= 0.0:
                d['t'] = pr.get('bite_cd', 1.2)
                w.hurt_unit(u, e.dmg * pr.get('bite', 0.8), e.ctx)
            return
    u = _nearest_unit(w, e)
    if u is not None:
        d['host'] = u
        d['t'] = pr.get('bite_cd', 1.2)
        return
    # инфраструктуры нет — грызёт разработчика
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    w.chase(e, e.spd)
    if e.cd <= 0.0:
        dx = t.x - e.x
        dy = t.y - e.y
        rr = e.r + t.r
        if dx * dx + dy * dy < rr * rr:
            e.cd = pr.get('bite_cd', 1.2)
            dmg = e.dmg * pr.get('bite', 0.8)
            name = t.__class__.__name__
            if name == 'Dev':
                w.hurt_dev(t, dmg, e.ctx)
            elif name == 'Player':
                w.hurt_player(t, dmg, e.ctx, 0)
            elif name == 'Enemy':          # загипнотизированный червь грызёт противников
                w.hurt_enemy(t, dmg, e.ctx, t.x, t.y)
            else:                           # союзная единица (сооружение или агент)
                w.hurt_unit(t, dmg, e.ctx)


def _nearest_unit(w, e):
    """Ближайшая союзная единица (сооружение или агент) — цель червя."""
    best = None
    bd = 1e18
    for coll in (w.structs, w.agents):
        for u in coll:
            if u.dead:
                continue
            d2 = (u.x - e.x) ** 2 + (u.y - e.y) ** 2
            if d2 < bd:
                bd = d2
                best = u
    return best


# ------------------------------------------------------------------ Ping
def beh_ping(w, e, dt):
    """Ping: помечает цель — помеченный игрок получает больше урона и виден врагам."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_distance(w, e, t, pr.get('rmin', 260.0), pr.get('rmax', 500.0), pr.get('strafe', 0.55))
    d['cd'] = d.get('cd', pr.get('cd', 3.2)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 3.2)
    p = _pick_unmarked(w, e)
    if p is None:
        return
    d['mark'] = p
    w.add_status(p, 'mark', 1.0, pr.get('mark_dur', 5.5), None, set=True)
    w.add_status(p, 'vuln', pr.get('vuln', 0.25), pr.get('vuln_dur', 4.5), None, set=True)
    _warn(w, p.x, p.y, 115.0, 1)
    a = atan2(p.y - e.y, p.x - e.x)
    w.enemy_shot(e, P_PING, a, pr.get('pspd', 330.0), dmg=e.dmg * 0.5, life=2.4)


def _pick_unmarked(w, e):
    """Ближайший игрок без чужой отметки."""
    best = None
    bd = 1e18
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        if p.st and 'mark' in p.st:
            continue
        d2 = (p.x - e.x) ** 2 + (p.y - e.y) ** 2
        if d2 < bd:
            bd = d2
            best = p
    return best


# ------------------------------------------------------------------ вражеская сеть
def beh_net(w, e, dt):
    """Вражеская сеть: сама атакует разработчика и игроков — её надо быстро убить."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr.get('cd', 1.5)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 1.5)
    p = _nearest_player(w, e.x, e.y)      # пакеты летят в игроков, а сеть грызёт разработчика
    if p is None:
        p = t
    a = atan2(p.y - e.y, p.x - e.x)
    w.enemy_shot(e, P_ROUTE, a, pr.get('pspd', 260.0), dmg=e.dmg * 0.6, life=2.4)


def _init_net(w, e):
    """Сеть появляется активной: сразу бьёт по разработчику."""
    e.d = {'cd': 0.6}


# ------------------------------------------------------------------ регистрация
TCP = enemy('ntcp', 'TCP', 6, 46.0, 108.0, 14.0, 11.0, beh_tcp,
            cost=2.0, prog=1.9, cur=2, role='ranged',
            cd=2.5, n=2, pspd=250.0, turn=3.4, rmin=240.0, rmax=470.0, strafe=0.45)
UDP = enemy('nudp', 'UDP', 6, 34.0, 128.0, 12.0, 10.0, beh_udp,
            cost=1.6, prog=1.5, cur=2, role='swarm',
            cd=2.2, n=5, spread=0.12, pspd=520.0, rmin=260.0, rmax=520.0, strafe=0.6)
ROUTER = enemy('nrouter', 'Маршрутизатор', 6, 72.0, 88.0, 17.0, 10.0, beh_router,
               cost=2.6, prog=2.5, cur=3, role='support',
               rad=210.0, iv=0.15, turn=3.2, cd=3.0, pspd=230.0, rmin=280.0, rmax=520.0)
SWITCH = enemy('nswitch', 'Коммутатор', 6, 64.0, 100.0, 16.0, 11.0, beh_switch,
               cost=2.5, prog=2.4, cur=3, role='ranged',
               cd=2.6, n=4, spread=0.2, pspd=270.0, dup_t=0.35, rmin=250.0, rmax=480.0)
FIREWALL = enemy('nfirewall', 'Firewall', 6, 118.0, 0.0, 19.0, 12.0, beh_firewall,
                 cost=2.4, prog=2.3, cur=3, role='support',
                 rad=190.0, iv=0.15, weaken=0.5, cd=2.8, n=3, pspd=240.0)
DHCP = enemy('ndhcp', 'DHCP', 6, 86.0, 92.0, 16.0, 9.0, beh_dhcp,
             cost=2.5, prog=2.4, cur=3, role='support',
             cd=2.4, rad=330.0, dur=5.0, spd_bonus=0.3, dmg_bonus=0.25, resist=0.3,
             rmin=300.0, rmax=560.0)
WORM = enemy('nworm', 'Сетевой червь', 6, 74.0, 118.0, 15.0, 12.0, beh_worm,
             cost=2.7, prog=2.6, cur=3, role='siege',
             bite_cd=1.2, bite=0.8, tmode='dev', dev_dmg=7.0, dev_cd=1.6)
PING = enemy('nping', 'Ping', 6, 44.0, 116.0, 13.0, 9.0, beh_ping,
             cost=1.8, prog=1.7, cur=2, role='support',
             cd=3.2, mark_dur=5.5, vuln=0.25, vuln_dur=4.5, pspd=330.0, rmin=260.0, rmax=500.0)
NET = enemy('nnet', 'Вражеская сеть', 6, 62.0, 96.0, 14.0, 10.0, beh_net,
            cost=0.0, prog=0.0, cur=0, role='siege', init=_init_net,
            tmode='dev', dev_dmg=9.0, dev_cd=1.6, cd=1.5, pspd=260.0)
