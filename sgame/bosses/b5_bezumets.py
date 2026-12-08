# -*- coding: utf-8 -*-
"""Этап V — Одурманенность. Преподаватель: Безумец (электротехника).

Атаки:
  * Волны переменного тока;
  * Трёхфазные сектора;
  * Короткое замыкание;
  * Комплексное сопротивление;
  * Электрический пробой;
  * Умножение на j — предупреждаемое изменение направления снарядов;
  * Замкнутая электрическая цепь, усиливающая преподавателя;
  * Очевидное преобразование — формула постепенно усложняет атаку;
  * Неправильно организовано — изменение конфигурации цепей;
  * Записывайте — сначала демонстрирует структуру атаки, затем активирует её.

Цепь преподавателя состоит из обычных противников (электрических узлов): игроки могут
разбить её части, и тогда усиление преподавателя падает. Сам преподаватель при этом всегда
уязвим, неуязвимых фаз нет; все опасные области создаются через w.zone с телеграфом.
"""
import math

from ..defs import E_BOLT_E, EF_DEAD, ENEMY
from ..enemies.fam4_electro import AC, ARC, CAP, COIL, IMAG, NODE, RES
from ..hazards import area_weaken, link_danger
from ..util import cos, sin
from .core import BossDef, register_boss, rep, summons, zone_circle, zone_line, zone_sector


# ------------------------------------------------------------------ Волны переменного тока
def atk_acwaves(w, e, at, dt):
    """Волны переменного тока: расходящиеся фронты волны в трёх направлениях."""
    if rep(e, 'ac', 1.35, at):
        base = at * 1.05
        for i in range(3):
            a = base + i * 2.094
            w.front(ENEMY, e.x, e.y, a, 300.0, 780.0, 115.0, e.dmg * 0.75, e.ctx,
                    kind=1, owner=None, thick=46.0)
        w.fx.append(('warn', e.x, e.y, 420.0, 2))
    return at > 4.2


# ------------------------------------------------------------------ Трёхфазные сектора
def atk_threephase(w, e, at, dt):
    """Трёхфазные сектора: три сектора со сдвигом 120°, волна обходит арену."""
    if rep(e, 'ph', 1.0, at):
        off = at * 0.95
        for i in range(3):
            a = off + i * 2.094
            zone_sector(w, e, e.x, e.y, 580.0, a, 1.15, 1.15, e.dmg * 1.1, kind=2)
        w.fx.append(('warn', e.x, e.y, 580.0, 2))
    return at > 4.6


# ------------------------------------------------------------------ Короткое замыкание
def atk_shortcircuit(w, e, at, dt):
    """Короткое замыкание: по нескольким линиям бьёт разряд после телеграфа."""
    d = e.d
    if at < 0.05:
        d['sc'] = [w.rnd.random() * 6.283 for _ in range(3)]
        w.fx.append(('warn', e.x, e.y, 460.0, 2))
    if rep(e, 'sc', 1.5, at):
        for a in d.get('sc', ()):
            zone_line(w, e, e.x, e.y, a, 720.0, 44.0, 1.15, e.dmg * 1.0, kind=2)
            for k in range(3):
                aa = a + k * 0.05
                w.efire(E_BOLT_E, e.x + cos(aa) * e.r, e.y + sin(aa) * e.r,
                        cos(aa) * 520.0, sin(aa) * 520.0, e.dmg * 0.5, src=e, ctx=e.ctx, life=2.0)
    return at > 3.6


# ------------------------------------------------------------------ Комплексное сопротивление
def atk_impedance(w, e, at, dt):
    """Комплексное сопротивление: область гасит союзные снаряды и бьёт по входу."""
    d = e.d
    if at < 0.05:
        d['im'] = w.area('weaken', e.x, e.y, 320.0, 3.6, 0.1, ENEMY, area_weaken,
                         power=0.45, follow=e, src=e.ctx)
        w.fx.append(('warn', e.x, e.y, 320.0, 3))
    if rep(e, 'im', 0.9, at):
        zone_circle(w, e, e.x, e.y, 320.0, 0.9, e.dmg * 0.85, kind=1)
    return at > 3.8


# ------------------------------------------------------------------ Электрический пробой
def atk_breakdown(w, e, at, dt):
    """Электрический пробой: разряд в точку, где игрок окажется через 0,85 с."""
    if rep(e, 'bd', 1.5, at):
        t = e.tgt
        if t is not None:
            x = t.x + t.vx * 0.85
            y = t.y + t.vy * 0.85
        else:
            x = e.x
            y = e.y
        zone_circle(w, e, x, y, 115.0, 0.85, e.dmg * 1.25, kind=2, d={'post': _burst(e)})
    return at > 4.0


def _burst(e):
    """Разряд в момент удара зоны: веер быстрых разрядов из точки пробоя."""
    def cb(w, z):
        for i in range(8):
            a = i * 0.785 + w.rnd.random() * 0.4
            w.efire(E_BOLT_E, z.x, z.y, cos(a) * 420.0, sin(a) * 420.0, e.dmg * 0.45,
                    src=e, ctx=e.ctx, life=1.6)
        w.fx.append(('boom', z.x, z.y, 110.0, 3))
    return cb


# ------------------------------------------------------------------ Умножение на j
def atk_multj(w, e, at, dt):
    """Умножение на j: снаряды после предупреждения поворачиваются на 90°."""
    if rep(e, 'j', 1.0, at):
        for i in range(8):
            a = e.ang + i * 0.785 + at * 0.3
            w.efire(E_BOLT_E, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 250.0, sin(a) * 250.0, e.dmg * 0.55, src=e, ctx=e.ctx, life=3.2,
                    d={'tick': _j_tick(0.9), 'turned': False})
    return at > 4.4


def _j_tick(turn_t):
    """Поворот снаряда на 90° с предупреждением за 0,35 с до поворота."""
    def tick(w, p, dt):
        d = p.d
        if d is None or d.get('turned'):
            return
        if not d.get('pre') and p.age >= turn_t - 0.35:
            d['pre'] = True
            w.fx.append(('warn', p.x, p.y, 44.0, 2))
        if p.age < turn_t:
            return
        d['turned'] = True
        vx = p.vx
        vy = p.vy
        p.vx = -vy
        p.vy = vx
    return tick


# ------------------------------------------------------------------ Замкнутая цепь
def atk_circuit(w, e, at, dt):
    """Замкнутая цепь: узлы вокруг преподавателя; пока целы — он сильнее. Узлы можно разбить."""
    d = e.d
    if at < 0.05:
        d['ci'] = []
        for i in range(4):
            a = e.ang + i * math.pi / 2
            x = e.x + cos(a) * 195.0
            y = e.y + sin(a) * 195.0
            pos = w.nav.nearest_free(x, y, 12.0)
            if pos is None:
                continue
            d['ci'].append(w.spawn_enemy(NODE.id, pos[0], pos[1], e.ctx))
        n = len(d['ci'])
        for i in range(n):
            w.link(d['ci'][i], d['ci'][(i + 1) % n], 'circuit', ENEMY, 14.0, 0.4,
                   e.dmg * 0.5, link_danger, e.ctx, {'w': 9.0, 'cfg': True})
        w.fx.append(('warn', e.x, e.y, 300.0, 3))
    alive = 0
    for ne in d.get('ci', ()):
        if not (ne.fl & EF_DEAD):
            alive += 1
    base = d.get('dmg0')
    if base is None:
        base = d['dmg0'] = e.dmg
    power = 0.15 * max(0, alive - 1)
    e.dmg = base * (1.0 + power)
    w.add_status(e, 'dmg_up', power, 0.5, None, set=True)
    if at > 8.0:
        e.dmg = base
        w.clear_status(e, 'dmg_up')
        for ne in d.get('ci', ()):
            if not (ne.fl & EF_DEAD):
                w.kill_enemy(ne, e.ctx)
        _clear_cfg(w)
        d['ci'] = []
        return True
    return False


def _clear_cfg(w):
    """Убирает связи, созданные преподавателем (конфигурация цепей меняется)."""
    links = w.links
    i = len(links) - 1
    while i >= 0:
        l = links[i]
        if l.d is not None and l.d.get('cfg'):
            w._unlink(l)
            del links[i]
        i -= 1


# ------------------------------------------------------------------ Очевидное преобразование
def atk_formula(w, e, at, dt):
    """Очевидное преобразование: формула атаки усложняется — число лучей растёт."""
    step = int(at / 1.1)
    arms = 1 + step
    if arms > 6:
        arms = 6
    if rep(e, 'fm', 0.26, at):
        for i in range(arms):
            a = e.ang + i * (2.0 * math.pi / arms) + at * 0.8
            w.efire(E_BOLT_E, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 250.0, sin(a) * 250.0, e.dmg * 0.5, src=e, ctx=e.ctx, life=2.4)
    return at > 5.2


# ------------------------------------------------------------------ Неправильно организовано
def atk_miswired(w, e, at, dt):
    """Неправильно организовано: конфигурация цепей постоянно меняется."""
    d = e.d
    if at < 0.05:
        d['mw'] = []
        for i in range(5):
            a = e.ang + i * (2.0 * math.pi / 5.0)
            x = e.x + cos(a) * 210.0
            y = e.y + sin(a) * 210.0
            pos = w.nav.nearest_free(x, y, 12.0)
            if pos is None:
                continue
            d['mw'].append(w.spawn_enemy(NODE.id, pos[0], pos[1], e.ctx))
        w.fx.append(('warn', e.x, e.y, 320.0, 3))
    nodes = d.get('mw')
    if not nodes:
        return at > 4.2
    if rep(e, 'mw', 1.4, at):
        _clear_cfg(w)
        order = list(nodes)
        w.rnd.shuffle(order)
        for i in range(len(order) - 1):
            w.link(order[i], order[i + 1], 'circuit', ENEMY, 2.0, 0.35, e.dmg * 0.55,
                   link_danger, e.ctx, {'w': 10.0, 'cfg': True})
        w.link(order[-1], order[0], 'circuit', ENEMY, 2.0, 0.35, e.dmg * 0.55,
               link_danger, e.ctx, {'w': 10.0, 'cfg': True})
        w.fx.append(('warn', e.x, e.y, 320.0, 2))
    if at > 4.2:
        for ne in nodes:
            if not (ne.fl & EF_DEAD):
                w.kill_enemy(ne, e.ctx)
        _clear_cfg(w)
        d['mw'] = []
        return True
    return False


# ------------------------------------------------------------------ Записывайте
def atk_write(w, e, at, dt):
    """Записывайте: сначала показывает структуру атаки, потом включает её."""
    d = e.d
    if at < 0.05:
        pts = []
        rnd = w.rnd
        for _ in range(5):
            a = rnd.random() * 6.283
            rr = rnd.uniform(140.0, 430.0)
            x = e.x + cos(a) * rr
            y = e.y + sin(a) * rr
            pts.append((x, y))
            w.fx.append(('warn', x, y, 95.0, 2))
        d['wr'] = pts
    if at > 2.2 and not d.get('wr_act'):
        d['wr_act'] = True
        for (x, y) in d.get('wr', ()):
            zone_circle(w, e, x, y, 105.0, 0.7, e.dmg * 1.2, kind=2)
    if at > 3.4:
        d.pop('wr', None)
        d.pop('wr_act', None)
        return True
    return False


# ------------------------------------------------------------------ преподаватель
class Bezumets(BossDef):
    stage = 4
    key = 'bezumets'
    name = 'Безумец'
    discipline = 'электротехника'
    r = 62.0
    spd = 92.0
    dmg = 25.0
    color = '#4fc3f7'
    rest = 1.5
    keep = 300.0
    attacks = {'acwaves': (atk_acwaves, 4.3), 'threephase': (atk_threephase, 4.7),
               'short': (atk_shortcircuit, 3.7), 'impedance': (atk_impedance, 3.9),
               'breakdown': (atk_breakdown, 4.1), 'multj': (atk_multj, 4.5),
               'circuit': (atk_circuit, 8.1), 'formula': (atk_formula, 5.3),
               'miswired': (atk_miswired, 4.3), 'write': (atk_write, 3.5)}

    def rotation(self, w, e):
        if e.hp < e.max_hp * 0.45:
            return ('acwaves', 'multj', 'threephase', 'circuit', 'short', 'breakdown',
                    'formula', 'miswired', 'impedance', 'write')
        return ('acwaves', 'multj', 'threephase', 'short', 'breakdown', 'formula',
                'miswired', 'impedance', 'write')

    def summon(self, w, e, n):
        """Призыв: электрические разряды и узлы."""
        picks = (ARC.id, ARC.id, NODE.id, AC.id, CAP.id, COIL.id, IMAG.id, RES.id)
        for i in range(n):
            summons(w, e, picks[i % len(picks)], 1)


register_boss(Bezumets)
