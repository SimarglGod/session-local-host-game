# -*- coding: utf-8 -*-
"""Мелкие математические помощники."""
import math

from .config import NUMERIC_CAP

TAU = math.pi * 2.0
sin = math.sin
cos = math.cos
sqrt = math.sqrt
atan2 = math.atan2
hypot = math.hypot
floor = math.floor
inf = float('inf')


def clamp(v, a, b):
    return a if v < a else (b if v > b else v)


def num(v):
    """Защита от NaN/Infinity/переполнения: возвращает конечное число."""
    if v != v:            # NaN
        return 0.0
    if v > NUMERIC_CAP:
        return NUMERIC_CAP
    if v < -NUMERIC_CAP:
        return -NUMERIC_CAP
    return v


def norm(dx, dy):
    """Единичный вектор; (0, 0), если длина нулевая."""
    d = sqrt(dx * dx + dy * dy)
    if d < 1e-9:
        return 0.0, 0.0
    return dx / d, dy / d


def ang_diff(a, b):
    """Кратчайшая разность углов a-b в (-pi, pi]."""
    d = (a - b) % TAU
    return d - TAU if d > math.pi else d


def turn_toward(cur, want, max_step):
    d = ang_diff(want, cur)
    if d > max_step:
        d = max_step
    elif d < -max_step:
        d = -max_step
    return cur + d


def fmt_num(v):
    """Человекочитаемое число для карточек: 12.5 → '12.5', 1500 → '1.5K'."""
    a = abs(v)
    if a >= 1e9:
        return ('%.1f' % (v / 1e9)).rstrip('0').rstrip('.') + 'B'
    if a >= 1e6:
        return ('%.1f' % (v / 1e6)).rstrip('0').rstrip('.') + 'M'
    if a >= 1e4:
        return ('%.1f' % (v / 1e3)).rstrip('0').rstrip('.') + 'K'
    if a >= 100:
        return '%d' % round(v)
    if a >= 10:
        s = '%.1f' % v
    else:
        s = '%.2f' % v
    if '.' in s:
        s = s.rstrip('0').rstrip('.')
    return s or '0'
