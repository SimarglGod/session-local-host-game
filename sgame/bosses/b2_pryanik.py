# -*- coding: utf-8 -*-
"""Этап II — Терпение. Преподаватель: Пряниковая дама (английский язык).

Атаки: Present Simple, Present Continuous, Much, Many, Работа над ошибками,
Рецепт пряника, Недовольство. Преподаватель всегда уязвим; все опасные области
создаются через w.zone с телеграфом.
"""
import math

from ..defs import E_BIG, E_HONEY, E_LETTER, E_SHOT, E_SMALL, E_SUGAR, ENEMY
from ..enemies.fam1_english import PRYANIK
from ..hazards import area_player_status
from ..util import atan2, cos, sin
from .core import BossDef, fan, players, register_boss, rep, ring, summons, zone_circle


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _honey_tick(w, p, dt):
    """Липкий мёд: замедляет игроков рядом и оставляет липкое пятно, когда истекает."""
    d = p.d
    if p.life <= dt:
        w.area('honey', p.x, p.y, 66.0, 3.2, 0.4, ENEMY, area_player_status,
               d={'status': [('slow', 0.32, 0.8)]}, src=p.ctx)
        return
    d['ht'] = d.get('ht', 0.0) - dt
    if d['ht'] > 0.0:
        return
    d['ht'] = 0.15
    out = []
    w.thash.query(p.x, p.y, 48.0, out)
    for t in out:
        if t.dead or type(t).__name__ != 'Player':
            continue
        dx = t.x - p.x
        dy = t.y - p.y
        if dx * dx + dy * dy < 48.0 * 48.0:
            w.add_status(t, 'slow', 0.3, 0.8, None)


# ---------------------------------------------------------------- атаки
def atk_simple(w, e, at, dt):
    """Present Simple: одинаковые залпы, повторяющиеся слово в слово."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'ps' not in d:
        d['ps'] = {'ang': e.ang}
    st = d['ps']
    if rep(e, 'ps', 0.5, at):
        a = st['ang']
        n = 5 + (2 if d.get('diss') else 0)
        for i in range(n):
            aa = a + (i - (n - 1) * 0.5) * 0.17
            w.efire(E_SHOT, e.x + cos(aa) * e.r, e.y + sin(aa) * e.r, cos(aa) * 240.0, sin(aa) * 240.0,
                    e.dmg * 0.6, src=e, ctx=e.ctx, life=3.0)
    return at > 3.2


def atk_continuous(w, e, at, dt):
    """Present Continuous: непрерывный поток, направление которого всё время меняется."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'pc' not in d:
        d['pc'] = {'ang': e.ang}
    st = d['pc']
    if rep(e, 'pc', 0.1, at):
        n = 1 + (1 if d.get('diss') else 0)
        for k in range(n):
            a = st['ang'] + at * 1.7 + k * math.pi
            w.efire(E_LETTER, e.x + cos(a) * e.r, e.y + sin(a) * e.r, cos(a) * 250.0, sin(a) * 250.0,
                    e.dmg * 0.42, src=e, ctx=e.ctx, life=3.0)
    return at > 3.2


def atk_much(w, e, at, dt):
    """Much: немного крупных снарядов — медленных, но тяжёлых."""
    e.vx = e.vy = 0.0
    if rep(e, 'mu', 0.85, at):
        t = e.tgt
        base = atan2(t.y - e.y, t.x - e.x) if t is not None else e.ang
        base += w.rnd.uniform(-0.2, 0.2)
        _warn(w, e.x + cos(base) * 150.0, e.y + sin(base) * 150.0, 72.0)
        fan(w, e, base, 3, 0.26, E_BIG, 185.0, e.dmg * 1.5)
    return at > 2.6


def atk_many(w, e, at, dt):
    """Many: множество мелких снарядов кольцами."""
    e.vx = e.vy = 0.0
    if rep(e, 'mn', 0.75, at):
        n = 20 + (6 if e.d.get('diss') else 0)
        ring(w, e, n, w.rnd.random() * 6.283, E_SMALL, 235.0, e.dmg * 0.45)
    return at > 3.0


def atk_mistakes(w, e, at, dt):
    """Работа над ошибками: запоминает позиции игроков и поражает их по очереди."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'ms' not in d:
        d['ms'] = {'pts': [(p.x, p.y) for p in players(w)], 'i': 0}
    st = d['ms']
    if rep(e, 'ms', 0.7, at) and st['pts']:
        x, y = st['pts'][st['i'] % len(st['pts'])]
        st['i'] += 1
        zone_circle(w, e, x, y, 82.0, 1.15, e.dmg * 1.3, kind=2)
        _warn(w, x, y, 82.0)
    return at > 3.3


def atk_recipe(w, e, at, dt):
    """Рецепт пряника: мучные облака, сахарные снаряды, липкий мёд, выпечка пряников."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'rc' not in d:
        d['rc'] = {'bake': 0}
    # 1. мучные облака
    if at < 1.7 and rep(e, 'cl', 0.42, at):
        for p in players(w):
            x = p.x + p.vx * 0.3
            y = p.y + p.vy * 0.3
            zone_circle(w, e, x, y, 92.0, 1.3, e.dmg * 0.85, kind=1,
                        d={'status': [('slow', 0.25, 1.0)]})
            _warn(w, x, y, 92.0)
    # 2. сахарные снаряды
    if at > 1.5 and rep(e, 'sg', 0.3, at):
        t = e.tgt
        base = atan2(t.y - e.y, t.x - e.x) if t is not None else e.ang
        base += math.sin(at * 3.0) * 0.3
        fan(w, e, base, 3, 0.2, E_SUGAR, 250.0, e.dmg * 0.55)
    # 3. липкий мёд
    if at > 2.7 and rep(e, 'hn', 0.7, at):
        t = e.tgt
        base = atan2(t.y - e.y, t.x - e.x) if t is not None else e.ang
        fan(w, e, base, 2, 0.24, E_HONEY, 170.0, e.dmg * 0.6, d={'tick': _honey_tick})
    # 4. выпекание: появляются пряники
    if at > 3.7 and not d['rc']['bake']:
        d['rc']['bake'] = 1
        w.announce('Выпекаем пряники!')
        for i in range(3):
            a = w.rnd.random() * 6.283
            x = e.x + cos(a) * 130.0
            y = e.y + sin(a) * 130.0
            pos = w.nav.nearest_free(x, y, 12.0)
            if pos is not None:
                w.spawn_enemy(PRYANIK.id, pos[0], pos[1], e.ctx)
    return at > 4.4


def atk_diss(w, e, at, dt):
    """Недовольство: преподаватель сердится — дальше повторяющиеся атаки идут чаще и сложнее."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'ds' not in d:
        d['ds'] = True
        d['diss'] = True
        w.announce('Недовольство! Повторения учащаются.')
        _warn(w, e.x, e.y, 340.0)
    if rep(e, 'ds', 0.35, at):
        n = 7 + e.d.get('diss_n', 0)
        fan(w, e, e.ang, n, 0.22, E_SHOT, 260.0, e.dmg * 0.6)
    return at > 2.2


class PryanikovaDama(BossDef):
    stage = 1
    key = 'pryanik'
    name = 'Пряниковая дама'
    discipline = 'английский язык'
    r = 56.0
    spd = 88.0
    dmg = 25.0
    color = '#e8a05c'
    rest = 1.6
    keep = 265.0
    attacks = {'simple': (atk_simple, 3.3), 'continuous': (atk_continuous, 3.3),
               'much': (atk_much, 2.7), 'many': (atk_many, 3.1),
               'mistakes': (atk_mistakes, 3.4), 'recipe': (atk_recipe, 4.5),
               'diss': (atk_diss, 2.3)}

    def rate(self, w, e):
        """Недовольство ускоряет боевой темп преподавателя."""
        frac = e.hp / e.max_hp if e.max_hp > 0.0 else 1.0
        r = 1.0 + 0.5 * (1.0 - frac)
        if e.d.get('diss'):
            r *= 1.18
        return r

    def rotation(self, w, e):
        """Порядок атак; на 66% и 34% здоровья — «Недовольство» (один раз)."""
        d = e.d
        frac = e.hp / e.max_hp if e.max_hp > 0.0 else 1.0
        base = ('simple', 'many', 'continuous', 'much', 'mistakes', 'recipe')
        if frac < 0.66 and 'd66' not in d['done']:
            d['done'].add('d66')
            return ('diss',) + base
        if frac < 0.34 and 'd34' not in d['done']:
            d['done'].add('d34')
            return ('diss',) + base
        return base

    def summon(self, w, e, n):
        """Модификатор «Призыв противников»: печём пряников."""
        summons(w, e, PRYANIK.id, n)


register_boss(PryanikovaDama)
