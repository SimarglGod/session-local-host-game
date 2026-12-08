# -*- coding: utf-8 -*-
"""Этап IX — Полный моральный распад. Семейство fam=8: математика.

Противники:
  * Интеграл — копит энергию и выпускает залп;
  * Матрица — состоит из уничтожаемых элементов: разбив элементы, ломаешь матрицу;
  * Граф — сращивает соседей поражающими связями;
  * Бесконечный ряд — делится на последовательность более слабых копий;
  * Случайная величина — меняет манеру боя после предупреждения;
  * Функция — перемещается по сложной кривой;
  * Распределение — создаёт неоднородные области обстрела;
  * Сингулярность — притягивает игроков и детонирует;
  * Бесконечность — редкий мощный противник с регенерацией.

Вспомогательные типы (элемент матрицы, вершина графа и два поколения ряда)
зарегистрированы с cost = 0: в волны они не попадают, их создают сами противники.
"""
import math

from ..defs import EF_BOSS, EF_DEAD, ENEMY, pk
from ..hazards import Z_CIRCLE, link_danger
from ..util import atan2, cos, sin, sqrt
from .core import enemy, splitter_death

# ------------------------------------------------------------------ виды снарядов
P_INT = pk('eint', 8, 'glyph', '#ffffff', ch='∫')
P_MATRIX = pk('ematrix', 8, 'square', '#9be7ff')
P_RND = pk('ernd', 7, 'star', '#c77dff')
P_FUNC = pk('efunc', 7, 'glow', '#80deea')
P_DIST = pk('edist', 8, 'blob', '#b388ff')
P_INF = pk('einf', 11, 'ring', '#ffe066')


# ------------------------------------------------------------------ общие помощники
def _state(e):
    """Личное состояние противника (создаётся один раз за жизнь)."""
    if e.d is None:
        e.d = {}
    return e.d


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _nearest_player(w, e):
    best = None
    bd = 1e18
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        d2 = (p.x - e.x) ** 2 + (p.y - e.y) ** 2
        if d2 < bd:
            bd = d2
            best = p
    return best


def _nearest_ally(w, e, r, skip_boss=True):
    out = []
    w.enemies_in(e.x, e.y, r, out)
    best = None
    bd = 1e18
    for o in out:
        if o is e or (o.fl & EF_DEAD):
            continue
        if skip_boss and (o.fl & EF_BOSS):
            continue
        d2 = (o.x - e.x) ** 2 + (o.y - e.y) ** 2
        if d2 < bd:
            bd = d2
            best = o
    return best


def _keep_dist(w, e, t, keep, near=90.0):
    dx = t.x - e.x
    dy = t.y - e.y
    d = sqrt(dx * dx + dy * dy) or 1.0
    if d < keep - near:
        e.vx += (-dx / d * e.spd - e.vx) * 0.3
        e.vy += (-dy / d * e.spd - e.vy) * 0.3
    elif d > keep + near or not e.los:
        w.chase(e, e.spd)
    else:
        e.vx *= 0.9
        e.vy *= 0.9


# ------------------------------------------------------------------ Интеграл
def beh_integral(w, e, dt):
    """Интеграл: копит энергию (телеграф), затем выпускает залп и удар по площади."""
    pr = e.def_.params
    d = _state(e)
    chg = d.get('chg', 0.0)
    if chg < 1.0:
        d['chg'] = min(1.0, chg + dt / pr['charge_t'])
        w.chase(e, e.spd * 0.75)
        if int(d['chg'] * 4.0) != d.get('cw', 0):
            d['cw'] = int(d['chg'] * 4.0)
            _warn(w, e.x, e.y, e.r * 3.0, 1)
        return
    d['chg'] = 0.0
    d['cw'] = 0
    e.cd = pr['cd']
    n = pr['n']
    off = w.rnd.random() * 6.283
    for i in range(n):
        w.enemy_shot(e, P_INT, off + i * 6.283 / n, pr['pspd'], dmg=e.dmg * 0.7, life=3.2)
    w.zone(Z_CIRCLE, e.x, e.y, pr['rad'], 0.85, e.dmg * 0.9, ENEMY, src=e.ctx, kind=1, follow=e)
    _warn(w, e.x, e.y, pr['rad'], 2)


# ------------------------------------------------------------------ Матрица
def beh_elem(w, e, dt):
    """Элемент матрицы: кружит вокруг своей матрицы."""
    pr = e.def_.params
    d = e.d
    if d is None:
        d = e.d = {}
    own = d.get('own')
    if own is None or (own.fl & EF_DEAD) or own.def_ is not MATRIX:
        w.kill_enemy(e, None)
        return
    d['ph'] = d.get('ph', 0.0) + dt * pr['spin']
    tx = own.x + cos(d['ph']) * pr['orbit']
    ty = own.y + sin(d['ph']) * pr['orbit']
    w.move_to(e, tx, ty, e.spd)


def _elem_death(w, e, ctx):
    """Элемент разбит — вместе с ним теряет прочность и матрица."""
    d = e.d
    if not d:
        return
    own = d.get('own')
    # матрица могла погибнуть, а её объект — вернуться в пул и стать другим противником
    if own is None or (own.fl & EF_DEAD) or own.def_ is not MATRIX:
        return
    pr = own.def_.params
    w.hurt_enemy(own, own.max_hp * pr['elem_share'], ctx, own.x, own.y)
    w.fx.append(('pulse', own.x, own.y, 150.0, 0))


def beh_matrix(w, e, dt):
    """Матрица: держит вокруг себя элементы; пока элементы целы — она в щите."""
    pr = e.def_.params
    d = _state(e)
    els = d.get('els')
    if els is None:
        els = d['els'] = []
    alive = 0
    for o in els:
        # погибший элемент мог вернуться в пул и стать другим противником — такие не считаются
        if o.def_ is not MATRIX_ELEM or (o.fl & EF_DEAD):
            continue
        alive += 1
    if alive > 0:
        w.add_status(e, 'resist', pr['resist'], 1.0, None, set=True)
    else:
        w.clear_status(e, 'resist')
        if d.get('els') and not d.get('broken'):
            d['broken'] = True
            # матрица без элементов рассыпается
            w.hurt_enemy(e, e.max_hp * 0.45, e.ctx, e.x, e.y)
            w.fx.append(('boom', e.x, e.y, e.r * 2.2, 2))
    t = e.tgt
    if t is not None:
        _keep_dist(w, e, t, pr['keep'], 110.0)
    if e.cd > 0.0:
        return
    e.cd = pr['cd']
    n = pr['n']
    base = w.aim_at(e, t) if t is not None else e.ang
    for i in range(n):
        w.enemy_shot(e, P_MATRIX, base + (i - (n - 1) * 0.5) * 0.22, pr['pspd'],
                     dmg=e.dmg * 0.55, life=3.0)


def _init_matrix(w, e):
    """Матрица сразу выставляет вокруг себя элементы."""
    pr = e.def_.params
    d = e.d = {'els': []}
    for i in range(pr['elements']):
        a = i * 6.283 / pr['elements'] + w.rnd.random() * 0.4
        x = e.x + cos(a) * pr['orbit']
        y = e.y + sin(a) * pr['orbit']
        pos = w.nav.nearest_free(x, y, 9.0)
        if pos is None:
            continue
        el = w.spawn_enemy(MATRIX_ELEM.id, pos[0], pos[1], e.ctx)
        if el.d is None:
            el.d = {}
        el.d['own'] = e
        d['els'].append(el)
    w.fx.append(('warn', e.x, e.y, pr['orbit'] + 40.0, 1))


# ------------------------------------------------------------------ Граф
def _has_link(e, other):
    d = e.d
    if not d:
        return False
    for l in d.get('links', ()):
        if (l.a is other and l.b is e) or (l.a is e and l.b is other):
            return True
    return False


def _graph_link(w, e, allow_node):
    """Сращивает графа с соседним противником (или ставит вершину) опасной связью."""
    pr = e.def_.params
    out = []
    w.enemies_in(e.x, e.y, pr['rad'], out)
    partner = None
    for o in out:
        if o is e or (o.fl & EF_DEAD):
            continue
        if not _has_link(e, o):
            partner = o
            break
    if partner is None:
        if not allow_node:
            return
        a = w.rnd.random() * 6.283
        x = e.x + cos(a) * 150.0
        y = e.y + sin(a) * 150.0
        pos = w.nav.nearest_free(x, y, 12.0)
        if pos is None:
            return
        partner = w.spawn_enemy(GRAPH_NODE.id, pos[0], pos[1], e.ctx)
    if partner is None or _has_link(e, partner):
        return
    w.link(e, partner, 'link_danger', ENEMY, pr['life'], pr['iv'], e.dmg * pr['power'],
           link_danger, e.ctx, {'w': pr['w']})
    _warn(w, (e.x + partner.x) * 0.5, (e.y + partner.y) * 0.5, 110.0)


def beh_graph(w, e, dt):
    """Граф: ползёт по арене и сращивает соседей поражающими связями."""
    pr = e.def_.params
    t = e.tgt
    if t is not None:
        _keep_dist(w, e, t, pr['keep'], 90.0)
    if e.cd > 0.0:
        return
    e.cd = pr['cd']
    _graph_link(w, e, True)


def beh_node(w, e, dt):
    """Вершина графа: стоит на месте и держит связи с соседями."""
    pr = e.def_.params
    e.vx = e.vy = 0.0
    if e.cd > 0.0:
        return
    e.cd = pr['cd']
    _graph_link(w, e, False)


# ------------------------------------------------------------------ Бесконечный ряд
SERIES_IDS = ()


def _series_count(w, e):
    """Сколько элементов ряда уже вокруг (чтобы ряд не размножался бесконечно)."""
    out = []
    w.enemies_in(e.x, e.y, 620.0, out)
    n = 0
    for o in out:
        if o.fl & EF_DEAD:
            continue
        if o.type in SERIES_IDS:
            n += 1
    return n


def beh_series(w, e, dt):
    """Бесконечный ряд: отбрасывает от себя следующий, более слабый элемент ряда."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is not None:
        _keep_dist(w, e, t, pr['keep'], 80.0)
    if e.cd > 0.0:
        return
    e.cd = pr['cd']
    child = pr.get('child')
    if child is None or _series_count(w, e) >= pr.get('max_local', 8):
        return
    a = w.rnd.random() * 6.283
    x = e.x + cos(a) * (e.r + 16.0)
    y = e.y + sin(a) * (e.r + 16.0)
    pos = w.nav.nearest_free(x, y, 8.0)
    if pos is None:
        return
    w.spawn_enemy(child, pos[0], pos[1], e.ctx, hp_mul=pr.get('hp_mul', 0.6), scale=0.85)
    e.hp = max(e.max_hp * 0.4, e.hp - e.max_hp * 0.12)
    w.fx.append(('pulse', e.x, e.y, e.r * 2.4, 0))


# ------------------------------------------------------------------ Случайная величина
MODES = ('ВЕЕР', 'ТОЧНО', 'КОЛЬЦО', 'ОЧЕРЕДЬ')
MODE_SPREAD, MODE_AIMED, MODE_RING, MODE_BURST = range(4)


def beh_random(w, e, dt):
    """Случайная величина: предупреждает о смене манеры и меняет её."""
    pr = e.def_.params
    d = _state(e)
    d['t'] = d.get('t', pr['period']) - dt
    if d.get('warn') is None and d['t'] <= pr['tele']:
        d['warn'] = True
        d['mode'] = (d.get('mode', 0) + 1) % 4
        _warn(w, e.x, e.y, e.r * 3.2, 2)
        w.fx.append(('text', e.x, e.y - 44.0, MODES[d['mode']], 1))
    if d['t'] <= 0.0:
        d['t'] = pr['period']
        d['warn'] = False
    t = e.tgt
    if t is not None:
        _keep_dist(w, e, t, pr['keep'], 80.0)
    mode = d.get('mode', 0)
    if mode == MODE_BURST:
        d['bt'] = d.get('bt', 0.0) - dt
        if d['bt'] <= 0.0 and e.los and t is not None:
            d['bt'] = pr['burst_gap']
            d['bn'] = d.get('bn', 0) + 1
            a = w.aim_at(e, t) + w.rnd.uniform(-0.12, 0.12)
            w.enemy_shot(e, P_RND, a, pr['pspd'] * 1.2, dmg=e.dmg * 0.6, life=2.2)
            if d['bn'] >= pr['burst_n']:
                d['bn'] = 0
                d['bt'] = pr['burst_rest']
        return
    if e.cd > 0.0 or not e.los or t is None:
        return
    e.cd = pr['cd']
    base = w.aim_at(e, t)
    if mode == MODE_SPREAD:
        for i in range(pr['n']):
            w.enemy_shot(e, P_RND, base + (i - (pr['n'] - 1) * 0.5) * 0.3, pr['pspd'],
                         dmg=e.dmg * 0.55, life=2.8)
    elif mode == MODE_AIMED:
        for i in range(3):
            w.enemy_shot(e, P_RND, base + (i - 1) * 0.08, pr['pspd'] * 1.15,
                         dmg=e.dmg * 0.8, life=2.6)
    else:
        off = w.rnd.random() * 6.283
        for i in range(pr['n'] + 4):
            w.enemy_shot(e, P_RND, off + i * 6.283 / (pr['n'] + 4), pr['pspd'] * 0.9,
                         dmg=e.dmg * 0.5, life=3.0)
    e.ang = base


# ------------------------------------------------------------------ Функция
def beh_function(w, e, dt):
    """Функция: перемещается по сложной кривой (фигура Лиссажу) вокруг цели."""
    pr = e.def_.params
    d = _state(e)
    d['ph'] = d.get('ph', 0.0) + dt * pr['fspd']
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    ox = math.sin(d['ph'] * pr['fa']) * pr['ax']
    oy = math.sin(d['ph'] * pr['fb'] + 1.1) * pr['ay']
    w.move_to(e, t.x + ox, t.y + oy, e.spd)
    if e.cd <= 0.0 and e.los:
        e.cd = pr['cd']
        a = w.aim_at(e, t)
        for i in range(3):
            w.enemy_shot(e, P_FUNC, a + (i - 1) * 0.2, pr['pspd'], dmg=e.dmg * 0.6, life=2.8)
        e.ang = a


# ------------------------------------------------------------------ Распределение
def beh_distribution(w, e, dt):
    """Распределение: создаёт неоднородные области обстрела (разная плотность и задержка)."""
    pr = e.def_.params
    t = e.tgt
    if t is not None:
        _keep_dist(w, e, t, pr['keep'], 90.0)
    if (e.cd > 0.0 or t is None or not e.los
            or (t.x - e.x) ** 2 + (t.y - e.y) ** 2 > (pr['keep'] + 160.0) ** 2):
        return
    e.cd = pr['cd']
    cx = t.x + w.rnd.uniform(-120.0, 120.0)
    cy = t.y + w.rnd.uniform(-120.0, 120.0)
    n = pr['zones']
    for i in range(n):
        a = w.rnd.random() * 6.283
        r = w.rnd.uniform(40.0, pr['reach'])
        x = cx + cos(a) * r
        y = cy + sin(a) * r
        rad = w.rnd.uniform(55.0, pr['rad_max'])
        delay = w.rnd.uniform(0.85, pr['tele_max'])
        w.zone(Z_CIRCLE, x, y, rad, delay, e.dmg * w.rnd.uniform(0.5, 0.95), ENEMY,
               src=e.ctx, kind=1)
    # и немного прямого огня
    for i in range(pr['n']):
        a = w.rnd.random() * 6.283
        w.enemy_shot(e, P_DIST, a, w.rnd.uniform(180.0, 300.0), dmg=e.dmg * 0.45, life=3.0)


# ------------------------------------------------------------------ Сингулярность
def _sing_pull(w, a):
    """Притягивает игроков к центру сингулярности (через канал добавочной скорости)."""
    r2 = a.r * a.r
    force = a.power
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        dx = a.x - p.x
        dy = a.y - p.y
        d2 = dx * dx + dy * dy
        if d2 < r2 and d2 > 1.0:
            d = sqrt(d2)
            f = force * (1.0 - d / a.r)
            p.kvx += dx / d * f
            p.kvy += dy / d * f


def beh_singular(w, e, dt):
    """Сингулярность: притягивает игроков и детонирует."""
    pr = e.def_.params
    d = _state(e)
    phase = d.get('ph', 'idle')
    t = e.tgt
    if phase == 'idle':
        if t is None:
            e.vx = e.vy = 0.0
            return
        dx = t.x - e.x
        dy = t.y - e.y
        dist = sqrt(dx * dx + dy * dy) or 1.0
        if dist > pr['approach']:
            w.chase(e, e.spd)
        else:
            e.vx *= 0.8
            e.vy *= 0.8
        if e.cd <= 0.0 and e.los:
            e.cd = pr['cd']
            d['ph'] = 'pull'
            d['pt'] = pr['pull_t']
            d['area'] = w.area('sing', e.x, e.y, pr['pull_r'], pr['pull_t'] + 0.3, 0.1, ENEMY,
                               _sing_pull, power=pr['pull_force'], follow=e, src=e.ctx)
            _warn(w, e.x, e.y, pr['pull_r'], 3)
        return
    if phase == 'pull':
        d['pt'] = d.get('pt', 0.0) - dt
        e.vx = e.vy = 0.0
        if d['pt'] > 0.0:
            return
        d['ph'] = 'boom'
        d['bt'] = pr['tele']
        w.zone(Z_CIRCLE, e.x, e.y, pr['boom_r'], pr['tele'], e.dmg * 1.1, ENEMY,
               src=e.ctx, kind=2, follow=e)
        _warn(w, e.x, e.y, pr['boom_r'], 2)
        return
    d['bt'] = d.get('bt', 0.0) - dt
    e.vx = e.vy = 0.0
    if d['bt'] > 0.0:
        return
    d['ph'] = 'idle'
    w.explode(e.x, e.y, pr['boom_r'] * 0.8, e.dmg * 0.7, e.ctx, 3, e.dmg * 0.5)
    w.fx.append(('boom', e.x, e.y, pr['boom_r'], 3))


# ------------------------------------------------------------------ Бесконечность
def beh_infinity(w, e, dt):
    """Бесконечность: регенерирует и со временем становится сильнее."""
    pr = e.def_.params
    d = _state(e)
    base = d.get('dmg0')
    if base is None:
        base = d['dmg0'] = e.dmg
    e.hp = min(e.max_hp, e.hp + e.max_hp * pr['regen'] * dt)
    cap = base * pr['dmg_max']
    if d['dmg0'] < cap:
        d['dmg0'] = min(cap, d['dmg0'] + pr['dmg_gain'] * dt)
    e.dmg = d['dmg0']
    t = e.tgt
    if t is not None:
        _keep_dist(w, e, t, pr['keep'], 70.0)
    if e.cd > 0.0 or not e.los or t is None:
        return
    e.cd = pr['cd']
    base_a = w.aim_at(e, t)
    for i in range(3):
        w.enemy_shot(e, P_INF, base_a + (i - 1) * 0.14, pr['pspd'], dmg=e.dmg * 0.6, life=3.0)
    for i in range(6):
        w.enemy_shot(e, P_INF, base_a + 3.14159 + (i - 2.5) * 0.2, pr['pspd'] * 0.8,
                     dmg=e.dmg * 0.4, life=3.4)
    e.ang = base_a


# ------------------------------------------------------------------ регистрация
MATRIX_ELEM = enemy('matrixelem', 'Элемент матрицы', 8, 26.0, 96.0, 9.0, 6.0, beh_elem,
                    cost=0.0, prog=0.0, cur=0, role='swarm', on_death=_elem_death,
                    spin=1.1, orbit=105.0)
GRAPH_NODE = enemy('graphnode', 'Вершина графа', 8, 34.0, 72.0, 11.0, 7.0, beh_node,
                   cost=0.0, prog=0.0, cur=0, role='support',
                   cd=2.4, rad=380.0, life=6.0, iv=0.4, power=0.45, w=10.0)
SERIES3 = enemy('series3', 'Ряд (третье поколение)', 8, 15.0, 138.0, 7.0, 5.0, beh_series,
                cost=0.0, prog=0.0, cur=0, role='swarm',
                cd=5.0, keep=300.0, child=None, hp_mul=0.45, max_local=8)
SERIES2 = enemy('series2', 'Ряд (второе поколение)', 8, 26.0, 124.0, 10.0, 7.0, beh_series,
                cost=0.0, prog=0.0, cur=0, role='swarm',
                cd=4.2, keep=300.0, child=SERIES3.id, hp_mul=0.55, max_local=8)
SERIES_IDS = (SERIES3.id, SERIES2.id)

INTEGRAL = enemy('integral', 'Интеграл', 8, 56.0, 92.0, 16.0, 12.0, beh_integral,
                 cost=2.2, prog=2.1, cur=2, role='ranged',
                 charge_t=3.4, cd=1.2, n=14, pspd=270.0, rad=130.0)
MATRIX = enemy('matrix', 'Матрица', 8, 115.0, 56.0, 26.0, 12.0, beh_matrix,
               cost=3.0, prog=2.9, cur=4, role='elite', init=_init_matrix,
               elements=4, elem_share=0.18, resist=0.5, orbit=105.0,
               keep=380.0, cd=2.4, n=5, pspd=250.0)
GRAPH = enemy('graph', 'Граф', 8, 62.0, 90.0, 16.0, 11.0, beh_graph,
              cost=2.4, prog=2.3, cur=3, role='support',
              cd=2.8, rad=420.0, life=6.0, iv=0.4, power=0.55, w=12.0, keep=380.0)
SERIES = enemy('series', 'Бесконечный ряд', 8, 46.0, 112.0, 14.0, 10.0, beh_series,
               cost=2.0, prog=1.9, cur=2, role='special',
               cd=3.4, keep=300.0, child=SERIES2.id, hp_mul=0.6, max_local=8,
               on_death=splitter_death(2, SERIES2.id, 0.6))
SERIES_IDS = SERIES_IDS + (SERIES.id,)
RANDOMV = enemy('randomvar', 'Случайная величина', 8, 50.0, 118.0, 15.0, 12.0, beh_random,
                cost=2.2, prog=2.1, cur=2, role='special',
                period=3.4, tele=0.9, cd=1.6, n=7, pspd=250.0, keep=320.0,
                burst_n=4, burst_gap=0.13, burst_rest=1.5)
FUNCTION = enemy('function', 'Функция', 8, 38.0, 128.0, 13.0, 11.0, beh_function,
                 cost=1.9, prog=1.8, cur=2, role='swarm',
                 fspd=1.0, fa=1.0, fb=2.0, ax=230.0, ay=150.0, cd=1.9, pspd=250.0)
DISTRIB = enemy('distribution', 'Распределение', 8, 66.0, 84.0, 18.0, 13.0, beh_distribution,
                cost=2.5, prog=2.4, cur=3, role='ranged',
                cd=3.6, keep=380.0, zones=4, n=3, reach=260.0, rad_max=125.0, tele_max=1.9)
SINGULAR = enemy('singularity', 'Сингулярность', 8, 74.0, 104.0, 17.0, 15.0, beh_singular,
                 cost=2.7, prog=2.6, cur=3, role='special',
                 approach=300.0, cd=3.6, pull_r=270.0, pull_force=175.0, pull_t=1.4,
                 boom_r=150.0, tele=0.85)
INFINITY = enemy('infinity', 'Бесконечность', 8, 155.0, 68.0, 24.0, 18.0, beh_infinity,
                 cost=3.6, prog=3.4, cur=4, role='elite',
                 regen=0.035, dmg_gain=0.25, dmg_max=1.7, cd=2.2, pspd=260.0, keep=330.0)
