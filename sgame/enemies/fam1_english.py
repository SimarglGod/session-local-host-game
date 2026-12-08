# -*- coding: utf-8 -*-
"""Этап II — Терпение. Преподаватель: Пряниковая дама (английский язык).

Противники семейства:
  * Пряник — быстрый слабый противник: бежит зигзагом и прыгает вблизи игрока.
  * Оживший учебник — держит дистанцию и стреляет буквами и символами.
  * Many — тяжёлый комок, который делится на мелких (и при жизни, и при гибели).
  * Much — крупный тяжеловес: оставляет замедляющее тесто и бьёт с телеграфом.
  * Домашнее задание — держится в стороне и усиливает соседних противников.

Вспомогательный тип «Many (мелкий)» зарегистрирован с cost = 0 и в волны не попадает.
"""
import math

from ..defs import EF_BOSS, EF_DEAD, ENEMY, pk
from ..hazards import Z_CIRCLE, area_player_status
from ..util import atan2, cos, sin, sqrt
from .core import chase, enemy, splitter_death

# ---------------------------------------------------------------- виды снарядов «учебника»
EL_A = pk('eletter_a', 8, 'glyph', '#ffd166', ch='A')
EL_B = pk('eletter_b', 8, 'glyph', '#ffe08a', ch='B')
EL_E = pk('eletter_e', 8, 'glyph', '#ffd166', ch='E')
EL_S = pk('eletter_s', 8, 'glyph', '#ffca6b', ch='S')
EL_T = pk('eletter_t', 8, 'glyph', '#ffd166', ch='T')
EL_W = pk('eletter_w', 8, 'glyph', '#ffe08a', ch='W')
SY_Q = pk('esym_q', 9, 'glyph', '#ff9f68', ch='?')
SY_A = pk('esym_amp', 9, 'glyph', '#ff9f68', ch='&')
SY_P = pk('esym_pct', 9, 'glyph', '#ff9f68', ch='%')

LETTERS = (EL_A, EL_B, EL_E, EL_S, EL_T, EL_W)
SYMBOLS = (SY_Q, SY_A, SY_P)


def _state(e):
    """Личное состояние противника (создаётся один раз за жизнь)."""
    if e.d is None:
        e.d = {}
    return e.d


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


# ---------------------------------------------------------------- «Домашнее задание»: усиление соседей
def _hw_buff(w, e, o, dmg_mul, spd_mul, dur):
    """Обновляет вклад конкретного задания. Действует сильнейшее усиление."""
    _state(o).setdefault('hw', {})[e.id] = (dmg_mul, spd_mul, w.time + dur)


def _hw_unbuff(o, source):
    d = o.d
    if not d:
        return
    buffs = d.get('hw')
    if buffs:
        buffs.pop(source, None)


def _hw_pulse(w, e):
    """Один «раздача задания»: усиливает соседей и снимает усиление с ушедших."""
    pr = e.def_.params
    d = _state(e)
    buffed = d.get('buffed')
    if buffed is None:
        buffed = d['buffed'] = {}
    out = []
    w.enemies_in(e.x, e.y, pr['rad'], out)
    now = set()
    for o in out:
        if o is e or (o.fl & EF_DEAD) or (o.fl & EF_BOSS):
            continue
        _hw_buff(w, e, o, pr['dmg_mul'], pr['spd_mul'], pr['dur'])
        buffed[o.id] = o
        now.add(o.id)
        if len(w.fx) < 320:
            w.fx.append(('link', e.x, e.y, o.x, o.y, 2))
    for oid in list(buffed):
        o = buffed[oid]
        if o.id != oid or o.fl & EF_DEAD:
            del buffed[oid]
            continue
        if oid not in now:
            _hw_unbuff(o, e.id)
            del buffed[oid]
    if now:
        w.fx.append(('pulse', e.x, e.y, pr['rad'], 0))


def _hw_death(w, e, ctx):
    """Задание снято — усиление соседей отменяется."""
    d = e.d
    if not d:
        return
    buffed = d.get('buffed')
    if not buffed:
        return
    for oid, o in buffed.items():
        if o.id == oid:
            _hw_unbuff(o, e.id)
    buffed.clear()


# ---------------------------------------------------------------- поведения
def beh_ginger(w, e, dt):
    """Пряник: очень быстрый и слабый, бежит зигзагом и прыгает в упор."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if d.get('hop', 0.0) > 0.0:
        d['hop'] -= dt
        e.vx = d['hx'] * pr['hop_spd']
        e.vy = d['hy'] * pr['hop_spd']
        return
    ux = dx / dist
    uy = dy / dist
    s = math.sin(e.age * 6.0 + e.id * 0.7) * 0.5     # переваливается на бегу
    spd = e.spd
    e.vx += ((ux - uy * s) * spd - e.vx) * 0.35
    e.vy += ((uy + ux * s) * spd - e.vy) * 0.35
    d['cd'] = d.get('cd', pr['hop_cd']) - dt
    if d['cd'] <= 0.0 and dist < pr['hop_range'] and e.los:
        d['cd'] = pr['hop_cd']
        d['hop'] = pr['hop_t']
        d['hx'] = ux
        d['hy'] = uy
        e.tele = 0.12


def beh_book(w, e, dt):
    """Оживший учебник: держит дистанцию, читает вслух — стреляет буквами и символами."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    d['cd'] = d.get('cd', pr['cd']) - dt
    if 'aim' in d:
        e.vx = e.vy = 0.0
        if w.time < d['fire_at']:
            return
        aim = d.pop('aim')
        e.tele = 0.0
        if t is None or not w.nav.los(e.x, e.y, t.x, t.y):
            return
        if d.get('sym'):
            k = SYMBOLS[d.get('si', 0) % len(SYMBOLS)]
            d['si'] = d.get('si', 0) + 1
            w.enemy_shot(e, k, aim, pr['pspd'] * 0.55, dmg=e.dmg * 1.7, life=3.2, r=10.0)
        else:
            for i in range(3):
                a = aim + (i - 1) * 0.13
                w.enemy_shot(e, LETTERS[(i + e.id) % len(LETTERS)], a, pr['pspd'], dmg=e.dmg * 0.75, life=2.8)
        d['sym'] = not d.get('sym')
        return
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if not e.los or dist > pr['rmax']:
        w.chase(e, e.spd)
    elif dist < pr['rmin']:
        e.vx += (-dx / dist * e.spd - e.vx) * 0.3
        e.vy += (-dy / dist * e.spd - e.vy) * 0.3
    else:
        sd = pr['strafe']
        e.vx += (-dy / dist * e.spd * sd * e.a - e.vx) * 0.3
        e.vy += (dx / dist * e.spd * sd * e.a - e.vy) * 0.3
    if d['cd'] > 0.0 or not e.los or dist > pr['rmax'] + 90.0:
        return
    d['cd'] = pr['cd'] * w.rnd.uniform(0.85, 1.15)
    e.a = -e.a if e.a else 1.0
    e.vx = e.vy = 0.0
    e.ang = d['aim'] = atan2(dy, dx)
    e.tele = 0.46 if d.get('sym') else 0.32
    d['fire_at'] = w.time + e.tele


def _many_kids(w, e):
    """Сколько мелких копий Many живо рядом."""
    out = []
    w.enemies_in(e.x, e.y, 520.0, out)
    n = 0
    for o in out:
        if o.fl & EF_DEAD:
            continue
        if o.type == MANY_LITTLE.id:
            n += 1
    return n


def beh_many(w, e, dt):
    """Many: тяжёлый комок, который делится на мелких прямо на поле боя."""
    pr = e.def_.params
    d = _state(e)
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr['cd']
    if e.hp <= e.max_hp * 0.45 or _many_kids(w, e) >= pr['max_kids']:
        return
    for i in range(2):
        a = w.rnd.random() * 6.283
        x = e.x + cos(a) * (e.r + 10.0)
        y = e.y + sin(a) * (e.r + 10.0)
        if w.nav.is_free(x, y, 8.0):
            w.spawn_enemy(MANY_LITTLE.id, x, y, e.ctx, hp_mul=0.55)
    # деление отнимает часть массы (только вниз — не лечим после урона игрока)
    floor = e.max_hp * 0.45
    e.hp = max(floor, e.hp - e.max_hp * 0.1)
    w.fx.append(('pulse', e.x, e.y, e.r * 2.6, 0))


def _dough(w, e, x, y, r, life=7.0):
    """Замедляющее тесто: постоянная область со статусом slow."""
    w.area('dough', x, y, r, life, 0.4, ENEMY, area_player_status,
           d={'status': [('slow', 0.34, 0.9)]}, src=e.ctx)


def beh_much(w, e, dt):
    """Much: тяжеловес. Топчет замедляющее тесто и бьёт по площади с телеграфом."""
    pr = e.def_.params
    d = _state(e)
    w.chase(e, e.spd)
    d['dough_cd'] = d.get('dough_cd', pr['dough_cd']) - dt
    if d['dough_cd'] <= 0.0:
        d['dough_cd'] = pr['dough_cd']
        _dough(w, e, e.x, e.y, pr['dough_r'])
    d['cd'] = max(0.0, d.get('cd', pr['cd']) - dt)
    t = e.tgt
    if d['cd'] > 0.0 or t is None or not e.los:
        return
    if (t.x - e.x) ** 2 + (t.y - e.y) ** 2 > pr['reach'] ** 2:
        return
    x = t.x + getattr(t, 'vx', 0.0) * 0.25
    y = t.y + getattr(t, 'vy', 0.0) * 0.25
    if not w.nav.los(e.x, e.y, x, y):
        x, y = t.x, t.y
    d['cd'] = pr['cd'] + (e.id % 7) * 0.12
    e.attack_until = w.time + pr['tele']
    w.zone(Z_CIRCLE, x, y, pr['rad'], pr['tele'], e.dmg * 1.2, ENEMY, src=e.ctx, owner=e, kind=1,
           d={'status': [('slow', 0.3, 1.2)]})


def _much_death(w, e, ctx):
    """Раздавленное тесто остаётся на полу."""
    pr = e.def_.params
    for i in range(3):
        a = w.rnd.random() * 6.283
        _dough(w, e, e.x + cos(a) * 34.0, e.y + sin(a) * 34.0, pr['dough_r'])


def _nearest_mate(w, e):
    """Ближайший «свой» противник (кроме боссов и себя) — к нему и держится домашка."""
    out = []
    w.enemies_in(e.x, e.y, 700.0, out)
    best = None
    bd = 1e18
    for o in out:
        if o is e or o.fl & (EF_DEAD | EF_BOSS) or o.def_.role == 'support':
            continue
        d2 = (o.x - e.x) ** 2 + (o.y - e.y) ** 2
        if d2 < bd and w.nav.los(e.x, e.y, o.x, o.y):
            bd = d2
            best = o
    return best


def beh_homework(w, e, dt):
    """Домашнее задание: держится рядом со своими и усиливает соседних противников."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    d['find'] = d.get('find', 0.0) - dt
    if d['find'] <= 0.0:
        d['find'] = 0.3
        d['mate'] = _nearest_mate(w, e)
    mate = d.get('mate')
    if mate is not None and not (mate.fl & EF_DEAD):
        dx = mate.x - e.x
        dy = mate.y - e.y
        dist = sqrt(dx * dx + dy * dy) or 1.0
        if dist > pr['mate_keep']:
            # подходим к своим: иначе усиление никого не достаёт
            w.move_to(e, mate.x, mate.y, e.spd)
        else:
            e.vx *= 0.85
            e.vy *= 0.85
    elif t is not None:
        # Отдельная группа усилителей без бойцов продолжает наступление.
        w.chase(e, e.spd * 0.7)
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] <= 0.0:
        d['cd'] = pr['cd']
        _hw_pulse(w, e)


# ---------------------------------------------------------------- типы
MANY_LITTLE = enemy('many_little', 'Many (мелкий)', 1, 15.0, 212.0, 7.0, 5.0, chase,
                    cost=0.0, prog=0.0, cur=0, role='swarm')
PRYANIK = enemy('ginger', 'Пряник', 1, 24.0, 188.0, 10.0, 7.0, beh_ginger,
                cost=1.0, prog=1.0, cur=1, role='swarm',
                hop_cd=2.2, hop_t=0.28, hop_spd=520.0, hop_range=170.0)
BOOK = enemy('textbook', 'Оживший учебник', 1, 62.0, 98.0, 17.0, 9.0, beh_book,
             cost=2.2, prog=1.8, cur=2, role='ranged',
             rmin=230.0, rmax=450.0, cd=1.9, pspd=270.0, strafe=0.55)
MANY = enemy('many', 'Many', 1, 112.0, 86.0, 22.0, 15.0, beh_many,
             cost=2.8, prog=2.6, cur=3, role='elite',
             cd=4.2, max_kids=6, on_death=splitter_death(4, MANY_LITTLE.id, 0.5))
MUCH = enemy('much', 'Much', 1, 265.0, 58.0, 30.0, 24.0, beh_much,
             cost=3.6, prog=3.2, cur=4, role='elite',
             cd=3.4, tele=1.0, rad=130.0, reach=265.0, dough_cd=2.1, dough_r=78.0, on_death=_much_death)
HOMEWORK = enemy('homework', 'Домашнее задание', 1, 72.0, 104.0, 16.0, 10.0, beh_homework,
                 cost=2.4, prog=2.2, cur=2, role='support',
                 mate_keep=250.0, cd=2.0, rad=330.0, dmg_mul=1.35, spd_mul=1.14, dur=4.5,
                 on_death=_hw_death)
