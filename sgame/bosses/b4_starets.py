# -*- coding: utf-8 -*-
"""Этап IV — Превозмогание. Преподаватель: Старец (программирование).

Тематика: C++, C#, операционные системы, алгоритмы.

Атаки:
  * for — последовательные повторяющиеся залпы;
  * while — длительно действующая атака;
  * if/else — различное воздействие в зависимости от позиции игрока;
  * рекурсивные снаряды;
  * Segmentation Fault — поражение отдельных участков арены;
  * Garbage Collection — детонация ранее отмеченных снарядов;
  * Многопоточность — несколько независимых программ атак одновременно;
  * «Вы это уже должны знать» — резкое усложнение знакомой атаки;
  * Защита лабораторной — вопросы и изменяющиеся безопасные области.

Преподаватель всегда уязвим; все опасные области создаются через w.zone с телеграфом.
"""
import math

from ..defs import E_BIG, E_MATH, E_SHOT, E_SMALL
from ..enemies.fam3_prog import BUG, LEAK, POINTER, PROCESS, RECURSE, SCHED, rec_shot
from ..util import atan2, cos, sin
from .core import (BossDef, aimed, players, register_boss, rep, ring, summons, zone_circle,
                   zone_rect, zone_sector)

QUIZ = (
    ('Что вернёт `int main()` без `return`?', ('0', 'void', 'nullptr', '1')),
    ('Какой цикл выполняется хотя бы один раз?', ('do-while', 'for', 'while', 'foreach')),
    ('Что делает `delete`?', ('освобождает память', 'копирует объект', 'создаёт массив', 'ничего')),
    ('Какая структура данных — FIFO?', ('очередь', 'стек', 'список', 'словарь')),
    ('Сколько бит в байте?', ('8', '16', '32', '64')),
    ('Что означает `NULL` в C++?', ('нулевой указатель', 'пустой класс', 'конец файла', 'ноль байт')),
    ('Какая сортировка в худшем случае O(n log n)?', ('слияние', 'пузырьковая', 'вставка', 'выбор')),
    ('Что делает деструктор?', ('освобождает ресурсы', 'создаёт объект', 'копирует файл', 'ничего')),
    ('Что такое переполнение буфера?', ('выход за границы массива', 'двойной вызов', 'зависание', 'ошибка компиляции')),
    ('Как называется ошибка доступа к чужой памяти?', ('segfault', 'typo', 'warning', 'assert')),
)


# ------------------------------------------------------------------ for
def atk_for(w, e, at, dt):
    """for: пять последовательных залпов, каждый — кольцо с нарастающим числом снарядов."""
    if rep(e, 'f', 0.6, at):
        n = 8 + int(at / 0.6) * 2
        off = e.ang + at * 1.35
        ring(w, e, min(n, 22), off, E_SHOT if int(at) % 2 else E_MATH, 250.0, e.dmg * 0.55)
        t = e.tgt
        if t is not None and int(at / 0.6) % 2 == 1:
            aimed(w, e, t, E_SMALL, 300.0, e.dmg * 0.4, n=3, spread=0.14)
    return at > 3.7


# ------------------------------------------------------------------ while
def atk_while(w, e, at, dt):
    """while: долгий спиральный поток — условие цикла держится, пока не выйдет время."""
    if at < 0.05:
        w.fx.append(('warn', e.x, e.y, 320.0, 3))
    if rep(e, 'w', 0.2, at):
        arms = 3
        for i in range(arms):
            a = e.ang + at * 1.9 + i * (2.0 * math.pi / arms)
            w.efire(E_MATH, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 230.0, sin(a) * 230.0, e.dmg * 0.45, src=e, ctx=e.ctx, life=3.0)
    if at > 5.2:
        ring(w, e, 20, e.ang, E_BIG, 280.0, e.dmg * 0.6)
    return at > 5.4


# ------------------------------------------------------------------ if/else
def atk_ifelse(w, e, at, dt):
    """if/else: опасной делается то половина, где игрока нет; затем половины меняются местами."""
    d = e.d
    if 'ie' not in d:
        t = e.tgt
        base = atan2(t.y - e.y, t.x - e.x) if t is not None else w.rnd.random() * 6.283
        d['ie'] = [base + math.pi, 0]
        e.vx = e.vy = 0.0
    st = d['ie']
    if rep(e, 'ie', 2.7, at):
        st[1] += 1
        ang = st[0] + (math.pi if st[1] % 2 else 0.0)
        zone_sector(w, e, e.x, e.y, 660.0, ang, math.pi * 0.96, 1.7, e.dmg * 1.45, kind=2)
        w.fx.append(('warn', e.x, e.y, 660.0, 2))
        for p in players(w):
            zone_circle(w, e, p.x + p.vx * 0.45, p.y + p.vy * 0.45, 95.0, 1.7, e.dmg * 1.1, kind=1)
    return at > 5.6


# ------------------------------------------------------------------ рекурсивные снаряды
def atk_recursion(w, e, at, dt):
    """Рекурсивные снаряды: каждый делится на два, пока не кончится глубина рекурсии."""
    if rep(e, 'r', 1.0, at):
        for i in range(3):
            a = e.ang + i * 2.094 + at * 0.4
            rec_shot(w, e, E_MATH, a, 210.0, e.dmg * 0.65, gen=0, max_gen=2, spread=0.75, n=2, life=1.8)
    return at > 4.4


# ------------------------------------------------------------------ Segmentation Fault
def atk_segfault(w, e, at, dt):
    """Segmentation Fault: отдельные участки арены падают с телеграфом."""
    if at < 0.05:
        rnd = w.rnd
        pts = []
        for _ in range(6):
            x = rnd.uniform(240.0, max(260.0, w.map_w - 240.0))
            y = rnd.uniform(240.0, max(260.0, w.map_h - 240.0))
            pts.append((x, y, rnd.uniform(0.0, math.pi)))
        for p in players(w):
            pts.append((p.x + p.vx * 0.5, p.y + p.vy * 0.5, 0.0))
        for (x, y, ang) in pts:
            zone_rect(w, e, x, y, 200.0, 160.0, ang, 1.6, e.dmg * 1.25, kind=2)
        w.fx.append(('warn', e.x, e.y, 640.0, 2))
    return at > 2.2


# ------------------------------------------------------------------ Garbage Collection
def atk_gc(w, e, at, dt):
    """Garbage Collection: помечает мусор и взрывает отмеченные снаряды."""
    d = e.d
    if at < 0.05:
        d['gcd'] = False
        for b in w.eb:
            if b.d is None:
                b.d = {}
            b.d['gc'] = True
        for i in range(6):
            a = w.rnd.random() * 6.283
            w.efire(E_MATH, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 190.0, sin(a) * 190.0, e.dmg * 0.4, src=e, ctx=e.ctx, life=3.0,
                    d={'gc': True})
        w.fx.append(('warn', e.x, e.y, 300.0, 2))
    if at > 1.7 and not d.get('gcd'):
        d['gcd'] = True
        eb = w.eb
        for i in range(len(eb) - 1, -1, -1):
            b = eb[i]
            if b.d is None or not b.d.get('gc'):
                continue
            ctx = b.ctx if b.ctx is not None else e.ctx
            w.explode(b.x, b.y, 95.0, e.dmg * 1.0, ctx, kind=3, hit_players=e.dmg * 0.85)
            w._despawn_eb(i, 3)
    return at > 2.5


# ------------------------------------------------------------------ Многопоточность
def atk_threads(w, e, at, dt):
    """Многопоточность: три независимые нити атак кружат вокруг преподавателя."""
    d = e.d
    if at < 0.05:
        d['th'] = ((0.0, 2.2, 0.55), (2.094, -1.7, 0.8), (4.188, 1.3, 0.42))
        w.fx.append(('warn', e.x, e.y, 260.0, 2))
    th = d.get('th')
    if not th:
        return at > 3.8
    for i, (off, spin, rate) in enumerate(th):
        a = e.ang + off + at * spin
        rr = 150.0 + i * 42.0
        x = e.x + cos(a) * rr
        y = e.y + sin(a) * rr
        if not rep(e, 't%d' % i, rate, at):
            continue
        t = e.tgt
        if t is None:
            continue
        base = atan2(t.y - y, t.x - x)
        if i == 0:
            w.efire(E_SHOT, x, y, cos(base) * 260.0, sin(base) * 260.0, e.dmg * 0.6, src=e, ctx=e.ctx, life=3.0)
        elif i == 1:
            for k in (-1, 0, 1):
                aa = base + k * 0.18
                w.efire(E_SHOT, x, y, cos(aa) * 260.0, sin(aa) * 260.0, e.dmg * 0.5, src=e, ctx=e.ctx, life=3.0)
        else:
            for k in range(6):
                aa = a + k * 1.047
                w.efire(E_SMALL, x, y, cos(aa) * 200.0, sin(aa) * 200.0, e.dmg * 0.45, src=e, ctx=e.ctx, life=2.6)
    return at > 3.8


# ------------------------------------------------------------------ «Вы это уже должны знать»
def atk_youknow(w, e, at, dt):
    """«Вы это уже должны знать»: знакомая атака for на максимальной скорости."""
    if at < 0.05:
        w.fx.append(('warn', e.x, e.y, 540.0, 3))
    if rep(e, 'y', 0.34, at):
        n = min(26, 16 + int(at * 4))
        ring(w, e, n, at * 2.7, E_BIG if int(at * 3) % 3 == 0 else E_MATH, 300.0, e.dmg * 0.5)
        t = e.tgt
        if t is not None:
            aimed(w, e, t, E_SHOT, 340.0, e.dmg * 0.45, n=3, spread=0.13)
    return at > 3.4


# ------------------------------------------------------------------ Защита лабораторной
def atk_labdefense(w, e, at, dt):
    """Защита лабораторной: экзамен с вопросом; безопасный сектор каждый рад меняется."""
    d = e.d
    if 'lb' not in d:
        from .core import quiz_choices

        q, ans, ok = quiz_choices(w, QUIZ)
        off = w.rnd.random() * 6.283
        d['lb'] = [off, ok, 0, q, ans]
        e.vx = e.vy = 0.0
        w.announce('Защита лабораторной: ' + q)
    st = d['lb']
    if rep(e, 'lb', 1.6, at):
        st[2] += 1
        off = st[0] + st[2] * 1.15
        ok = st[1]
        for i in range(4):
            if i == ok:
                continue
            a = off + i * math.pi / 2
            zone_sector(w, e, e.x, e.y, 540.0, a, math.pi / 2 * 0.95, 1.5, e.dmg * 1.45, kind=2)
        w.fx.append(('quiz', e.x, e.y, 540.0, st[3], st[4], ok, off))
        w.fx.append(('warn', e.x, e.y, 540.0, 2))
    if at > 6.2:
        del d['lb']
        return True
    return False


# ------------------------------------------------------------------ преподаватель
class Starets(BossDef):
    stage = 3
    key = 'starets'
    name = 'Старец'
    discipline = 'программирование'
    r = 60.0
    spd = 88.0
    dmg = 24.0
    color = '#9575cd'
    rest = 1.6
    keep = 300.0
    attacks = {'for': (atk_for, 3.8), 'while': (atk_while, 5.5), 'ifelse': (atk_ifelse, 5.7),
               'rec': (atk_recursion, 4.5), 'segfault': (atk_segfault, 2.3), 'gc': (atk_gc, 2.6),
               'threads': (atk_threads, 3.9), 'youknow': (atk_youknow, 3.5),
               'lab': (atk_labdefense, 6.3)}

    def rotation(self, w, e):
        if e.hp < e.max_hp * 0.45:
            return ('for', 'rec', 'while', 'youknow', 'ifelse', 'segfault', 'gc', 'threads', 'lab')
        return ('for', 'rec', 'while', 'ifelse', 'segfault', 'gc', 'threads', 'lab')

    def summon(self, w, e, n):
        """Призыв: смесь программистских противников."""
        picks = (BUG.id, PROCESS.id, POINTER.id, RECURSE.id, LEAK.id, SCHED.id)
        for i in range(n):
            summons(w, e, picks[i % len(picks)], 1)


register_boss(Starets)
