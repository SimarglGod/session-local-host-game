# -*- coding: utf-8 -*-
"""Каркас классов: общие способности и помощники.

Класс — это объект ClassDef с методами:
    init(w, p)        — начальное состояние класса (p.c)
    recalc(w, p)      — производные классовые величины после общего пересчёта характеристик
    tick(w, p, dt)    — каждый тик: таймеры, ауры, дроны, восстановление зарядов
    primary(w, p)     — ЛКМ (вызывается, пока кнопка удерживается)
    secondary(w, p)   — ПКМ
    shift(w, p)       — Shift
    q(w, p)           — Q (если применимо)
    reload(w, p)      — R (если применимо)
Общая боевая логика (снаряды, зоны, урон, статусы) живёт в миксинах World — классы её не дублируют.
"""
from ..config import ATTACK_VISUAL_TIME
from ..defs import ALLY
from ..entities import make_ctx

CLASSES = {}
CLASS_ORDER = []


class ClassDef:
    id = ''
    name = ''
    color = '#ffffff'
    desc = ''
    role = ''
    primary_on_press = False
    base = dict(max_hp=100.0, armor=0.0, regen=0.5, speed=240.0, mag=0.0, charges=0.0, proj_count=1)
    keys = ()          # классовые ключи модов (нули при старте)
    cds = {}           # базовые перезарядки: {'alt': 10.0, 'shift': 4.0, 'q': 0.0}

    def init(self, w, p):
        pass

    def recalc(self, w, p):
        pass

    def tick(self, w, p, dt):
        pass

    def visuals(self, w, p):
        """Добавляет привязанные к персонажу метки после движения."""
        pass

    def primary(self, w, p):
        pass

    def secondary(self, w, p):
        pass

    def shift(self, w, p):
        pass

    def q(self, w, p):
        pass

    def reload(self, w, p):
        pass

    def dismantle(self, w, p):
        pass

    def controls(self, w, p):
        """Selected mode, available modes, active limit and minimum spacing."""
        return (0, 0, 0, 0.0)

    def use(self, w, p):
        """E, если рядом нет павшего союзника (ремонт, модернизация и т. п.)."""
        pass

    def card_extra(self, w, p):
        """Дополнительные строки для панели характеристик: [(ключ, значение)]."""
        return ()

    def hud(self, w, p):
        """До четырёх чисел для HUD (боезапас, заряды, прогресс перезарядки и т. п.)."""
        return ()


def register_class(c):
    CLASSES[c.id] = c
    CLASS_ORDER.append(c.id)
    return c


# ---------------------------------------------------------------------- помощники
def cast(w, p, slot, base_cd=None):
    """Проверяет готовность способности. При успехе запускает перезарядку и событие 'cast'."""
    if p.cd[slot] > 0.0:
        return False
    if base_cd is None:
        base_cd = p.cdef.cds.get(slot, 0.0)
    cd = base_cd * p.s['cdr']
    p.cd[slot] = cd
    p.cdmax[slot] = cd if cd > 0.0 else 1.0
    p.attack_until = w.time + ATTACK_VISUAL_TIME
    w.fx.append(('cast', p.id, slot))
    if p.hooks.get('cast'):
        w.emit('cast', p, None, slot)
    return True


def ctx(w, p, origin):
    return make_ctx(p, origin)


def volley_angles(n, spread):
    """n углов веером вокруг оси (spread — шаг между соседними)."""
    if n == 1:
        return (0.0,)
    return tuple((i - (n - 1) / 2.0) * spread for i in range(n))


def heal_ally(w, p, target, amount):
    return w.heal_player(target, amount, p)


def ring(n, off=0.0):
    import math
    return tuple(off + i * math.pi * 2.0 / n for i in range(n))


def nearest_ally(w, p, r, pred=None):
    """Ближайший живой союзник (игрок) в радиусе r, кроме самого p."""
    best = None
    bd = r * r
    for q in w.plist:
        if q is p or q.downed or q.dead or not q.online:
            continue
        d2 = (q.x - p.x) ** 2 + (q.y - p.y) ** 2
        if d2 < bd and (pred is None or pred(q)):
            bd = d2
            best = q
    return best


ALLY_TEAM = ALLY
