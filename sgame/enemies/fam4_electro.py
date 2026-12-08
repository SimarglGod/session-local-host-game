# -*- coding: utf-8 -*-
"""Этап V — Одурманенность. Семейство fam=4: электротехника.

Противники:
  * Электрический разряд — быстрое зигзагообразное движение;
  * Конденсатор — накапливает заряд и выпускает импульс (кольцо снарядов с телеграфом);
  * Катушка индуктивности — изменяет траектории союзных снарядов;
  * Резистор — повышенная устойчивость к слабым попаданиям;
  * Источник переменного тока — синусоидальные атаки;
  * Мнимая единица — чередует физическое и ослабленное проходящее через стены состояние;
  * Электрический узел — периодически создаёт опасные связи.
"""
import math

from ..defs import ENEMY, EF_DEAD, EF_GHOST, EF_SHIELD, pk
from ..hazards import Z_CIRCLE, area_bend, link_danger
from ..util import cos, sin, sqrt
from .core import enemy

# ------------------------------------------------------------------ виды снарядов
P_ARC = pk('earc', 6, 'bolt', '#7df9ff')
P_CAP = pk('ecap', 8, 'circle', '#ffe066')
P_COIL = pk('ecoil', 9, 'ring', '#b388ff')
P_RES = pk('eres', 8, 'square', '#cfd8dc')
P_AC = pk('eac', 7, 'glow', '#80deea')
P_IM = pk('eunit', 7, 'ring', '#e1bee7')
P_NODE = pk('enode', 8, 'diamond', '#4fc3f7')


# ------------------------------------------------------------------ Электрический разряд
def beh_arc(w, e, dt):
    """Быстрое зигзагообразное движение: направление резко меняется каждые доли секунды."""
    pr = e.def_.params
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    e.t -= dt
    if e.t <= 0.0:
        e.t = pr.get('zig_t', 0.16)
        base = w.aim_at(e, t)
        a = base + w.rnd.uniform(-pr.get('zig', 1.05), pr.get('zig', 1.05))
        e.a = cos(a)
        e.b = sin(a)
        e.ang = a
    sp = e.spd
    e.vx += (e.a * sp - e.vx) * 0.45
    e.vy += (e.b * sp - e.vy) * 0.45
    if e.cd <= 0.0 and e.los:
        e.cd = pr.get('cd', 1.8)
        for _ in range(2):
            w.enemy_shot(e, P_ARC, e.ang + w.rnd.uniform(-0.5, 0.5), 320.0)


# ------------------------------------------------------------------ Конденсатор
def beh_cap(w, e, dt):
    """Конденсатор: копит заряд, затем телеграфирует и выпускает импульс-кольцо."""
    pr = e.def_.params
    d = e.d
    if e.cd <= 0.0:
        d['chg'] = min(1.0, d.get('chg', 0.0) + dt / pr.get('charge_t', 3.0))
        if d['chg'] >= 1.0:
            e.cd = pr.get('period', 4.6)
            d['chg'] = 0.0
            d['tele'] = pr.get('tele', 0.85)
            rad = pr.get('rad', 155.0)
            w.zone(Z_CIRCLE, e.x, e.y, rad, d['tele'], e.dmg * 0.7, ENEMY, src=e.ctx, kind=1)
            w.fx.append(('warn', e.x, e.y, rad, 2))
    if d.get('tele', 0.0) > 0.0:
        d['tele'] -= dt
        e.vx = e.vy = 0.0
        e.tele = 0.12
        if d['tele'] <= 0.0:
            n = pr.get('n', 18)
            off = w.rnd.random() * 6.283
            for i in range(n):
                w.enemy_shot(e, P_CAP, off + i * 6.283 / n, pr.get('pspd', 300.0),
                             dmg=e.dmg * 0.8, life=3.0)
        return
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        d2 = sqrt(dx * dx + dy * dy) or 1.0
        keep = pr.get('keep', 260.0)
        if d2 < keep:
            e.vx += (-dx / d2 * e.spd - e.vx) * 0.3
            e.vy += (-dy / d2 * e.spd - e.vy) * 0.3
        else:
            w.chase(e, e.spd)
    else:
        e.vx = e.vy = 0.0


# ------------------------------------------------------------------ Катушка индуктивности
def beh_coil(w, e, dt):
    """Катушка индуктивности: искривляет траектории союзных снарядов вокруг себя."""
    pr = e.def_.params
    d = e.d
    if d.get('area') is None:
        d['area'] = w.area('bend', e.x, e.y, pr.get('rad', 265.0), 3600.0, pr.get('iv', 0.2), ENEMY,
                           area_bend, power=pr.get('bend', 0.2), follow=e, src=e.ctx)
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        d2 = sqrt(dx * dx + dy * dy) or 1.0
        keep = pr.get('keep', 300.0)
        if d2 < keep:
            e.vx += (-dx / d2 * e.spd * 0.8 - e.vx) * 0.25
            e.vy += (-dy / d2 * e.spd * 0.8 - e.vy) * 0.25
        else:
            w.chase(e, e.spd)
    else:
        e.vx = e.vy = 0.0


# ------------------------------------------------------------------ Резистор
def beh_res(w, e, dt):
    """Резистор: медленно ползёт, восстанавливает защитный слой и слабо пропускает мелкий урон."""
    pr = e.def_.params
    cap = pr.get('shield', 24.0)
    if e.shield < cap:
        e.shield = min(cap, e.shield + pr.get('regen', 6.0) * dt)
    w.chase(e, e.spd)


# ------------------------------------------------------------------ Источник переменного тока
def beh_ac(w, e, dt):
    """Источник переменного тока: снаряды идут по синусоиде, залпы качаются по углу."""
    pr = e.def_.params
    d = e.d
    if e.cd <= 0.0:
        e.cd = pr.get('cd', 1.35)
        d['ph'] = d.get('ph', 0.0) + 0.85
        t = e.tgt
        base = w.aim_at(e, t) if t is not None else e.ang
        n = pr.get('n', 5)
        for i in range(n):
            k = i - (n - 1) * 0.5
            a = base + math.sin(d['ph']) * pr.get('amp', 0.75) + k * pr.get('spread', 0.17)
            w.enemy_shot(e, P_AC, a, pr.get('pspd', 250.0), dmg=e.dmg * 0.55, life=3.0,
                         d={'tick': _sine_tick(pr.get('amp_w', 26.0), pr.get('freq', 0.55)), 'off': 0.0})
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        d2 = sqrt(dx * dx + dy * dy) or 1.0
        keep = pr.get('keep', 330.0)
        if d2 < keep:
            e.vx += (-dx / d2 * e.spd - e.vx) * 0.3
            e.vy += (-dy / d2 * e.spd - e.vy) * 0.3
        else:
            w.chase(e, e.spd)
    else:
        e.vx = e.vy = 0.0


def _sine_tick(amp, freq):
    """Смещение снаряда по синусоиде относительно направления полёта."""
    def tick(w, p, dt):
        d = p.d
        if d is None:
            return
        off = math.sin(p.age * freq * 6.283) * amp
        prev = d.get('off', 0.0)
        d['off'] = off
        if prev == off:
            return
        sp = (p.vx * p.vx + p.vy * p.vy) ** 0.5 or 1.0
        nx = -p.vy / sp
        ny = p.vx / sp
        p.x += nx * (off - prev)
        p.y += ny * (off - prev)
    return tick


# ------------------------------------------------------------------ Мнимая единица
def beh_imag(w, e, dt):
    """Мнимая единица: чередует физическое и ослабленное «призрачное» состояние."""
    pr = e.def_.params
    d = e.d
    e.t -= dt
    if e.t <= 0.0:
        e.t = pr.get('period', 2.4)
        d['ghost'] = 1.0 if not d.get('ghost') else 0.0
        if d['ghost'] > 0.5:
            # призрачное состояние: сквозь стены, но вдвое слабее
            e.fl |= EF_GHOST
            w.add_status(e, 'resist', pr.get('resist', 0.5), pr.get('period', 2.4) * 1.3, None, set=True)
            e.dmg = d['dmg0'] * pr.get('dmg_mul', 0.6)
        else:
            e.fl &= ~EF_GHOST
            w.clear_status(e, 'resist')
            e.dmg = d['dmg0']
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    if d.get('ghost', 0.0) > 0.5:
        w.chase(e, e.spd)                      # призрак идёт напрямую, сквозь стены
    else:
        dx = t.x - e.x
        dy = t.y - e.y
        d2 = sqrt(dx * dx + dy * dy) or 1.0
        if d2 < 220.0:
            e.vx += (-dx / d2 * e.spd - e.vx) * 0.3
            e.vy += (-dy / d2 * e.spd - e.vy) * 0.3
        else:
            w.chase(e, e.spd * 0.9)


# ------------------------------------------------------------------ Электрический узел
def beh_node(w, e, dt):
    """Электрический узел: держится на месте и периодически сращивает соседей опасной связью."""
    pr = e.def_.params
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        d2 = sqrt(dx * dx + dy * dy) or 1.0
        keep = pr.get('keep', 300.0)
        if d2 < keep:
            e.vx += (-dx / d2 * e.spd - e.vx) * 0.3
            e.vy += (-dy / d2 * e.spd - e.vy) * 0.3
        else:
            w.chase(e, e.spd)
    else:
        e.vx = e.vy = 0.0
    if e.cd <= 0.0:
        e.cd = pr.get('cd', 2.6)
        _node_link(w, e)


def _node_link(w, e):
    """Связывает узел с ближайшим соседом: пересекающие связь получают урон."""
    pr = e.def_.params
    out = w.qtake(2)
    w.hash.query(e.x, e.y, pr.get('link_r', 520.0), out)
    best = None
    bd = 1e18
    for o in out:
        if o is e or (o.fl & EF_DEAD):
            continue
        d2 = (o.x - e.x) ** 2 + (o.y - e.y) ** 2
        if d2 < bd:
            bd = d2
            best = o
    w.qgive(2)
    if best is None:
        return
    w.link(e, best, 'arc', ENEMY, pr.get('link_life', 2.6), 0.35, e.dmg * 0.7,
           link_danger, e.ctx, {'w': pr.get('link_w', 9.0)})
    w.fx.append(('link', e.x, e.y, best.x, best.y, 1))


# ------------------------------------------------------------------ инициализация
def _init_cap(w, e):
    e.d = {'chg': 0.0, 'tele': 0.0}


def _init_coil(w, e):
    e.d = {'area': None}


def _init_ac(w, e):
    """Фаза колебаний источника."""
    e.d = {'ph': 0.0}


def _init_imag(w, e):
    e.d = {'ghost': 0.0, 'dmg0': e.dmg}
    e.t = e.def_.params.get('period', 2.4) * 0.5


def _init_res(w, e):
    """Резистор сразу получает сопротивление и небольшой запас защитного слоя."""
    e.d = {}
    w.add_status(e, 'resist', e.def_.params.get('resist', 0.25), 3600.0, None, set=True)
    e.shield = e.def_.params.get('shield', 24.0) * 0.5


# ------------------------------------------------------------------ регистрация
ARC = enemy('discharge', 'Электрический разряд', 4, 22.0, 300.0, 9.0, 11.0, beh_arc,
            cost=1.1, prog=1.1, cur=1, role='swarm', zig_t=0.16, zig=1.05, cd=1.8)
CAP = enemy('capacitor', 'Конденсатор', 4, 36.0, 96.0, 14.0, 10.0, beh_cap,
            cost=1.9, prog=1.8, cur=2, role='ranged', init=_init_cap,
            charge_t=3.0, period=4.6, tele=0.85, rad=155.0, n=18, pspd=300.0, keep=260.0)
COIL = enemy('inductor', 'Катушка индуктивности', 4, 44.0, 84.0, 16.0, 8.0, beh_coil,
             cost=2.2, prog=2.1, cur=2, role='support', init=_init_coil,
             rad=265.0, iv=0.2, bend=0.2, keep=300.0)
RES = enemy('resistor', 'Резистор', 4, 70.0, 68.0, 17.0, 13.0, beh_res,
            cost=2.0, prog=1.9, cur=2, role='swarm', init=_init_res,
            armor=20.0, shield=26.0, regen=8.0, resist=0.25, flags=EF_SHIELD)
AC = enemy('acsource', 'Источник переменного тока', 4, 38.0, 100.0, 15.0, 11.0, beh_ac,
           cost=2.1, prog=2.0, cur=2, role='ranged', init=_init_ac,
           cd=1.35, n=5, amp=0.75, spread=0.17, pspd=250.0, amp_w=26.0, freq=0.55, keep=330.0)
IMAG = enemy('imaginary', 'Мнимая единица', 4, 30.0, 190.0, 12.0, 12.0, beh_imag,
             cost=1.6, prog=1.5, cur=2, role='swarm', init=_init_imag,
             period=2.4, resist=0.5, dmg_mul=0.6)
NODE = enemy('elecnode', 'Электрический узел', 4, 40.0, 92.0, 15.0, 10.0, beh_node,
             cost=2.3, prog=2.2, cur=2, role='support',
             keep=300.0, cd=2.6, link_r=520.0, link_life=2.6, link_w=9.0)
