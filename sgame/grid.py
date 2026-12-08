# -*- coding: utf-8 -*-
"""Пространственный хеш: равномерная сетка списков объектов.

Перестраивается каждый тик (clear + insert), удаление не требуется.
В горячих циклах индекс клетки считается вручную: (y * INV | 0) * GW + (x * INV | 0).
"""
from .config import HASH


class SpatialHash:
    __slots__ = ('cell', 'inv', 'gw', 'gh', 'cells', 'used')

    def __init__(self, w, h, cell=HASH):
        self.cell = cell
        self.inv = 1.0 / cell
        self.gw = int(w // cell) + 1
        self.gh = int(h // cell) + 1
        self.cells = [[] for _ in range(self.gw * self.gh)]
        self.used = []

    def clear(self):
        cells = self.cells
        for c in self.used:
            cells[c] = []
        self.used = []

    def insert(self, obj, x, y):
        gw = self.gw
        gh = self.gh
        cx = int(x * self.inv)
        cy = int(y * self.inv)
        if cx < 0:
            cx = 0
        elif cx >= gw:
            cx = gw - 1
        if cy < 0:
            cy = 0
        elif cy >= gh:
            cy = gh - 1
        c = cy * gw + cx
        cells = self.cells
        lst = cells[c]
        if not lst:
            self.used.append(c)
        lst.append(obj)

    def insert_r(self, obj, x, y, r):
        """Вставка крупного объекта во все клетки, которые перекрывает его радиус."""
        gw = self.gw
        gh = self.gh
        inv = self.inv
        x0 = int((x - r) * inv)
        x1 = int((x + r) * inv)
        y0 = int((y - r) * inv)
        y1 = int((y + r) * inv)
        if x0 < 0:
            x0 = 0
        if y0 < 0:
            y0 = 0
        if x1 >= gw:
            x1 = gw - 1
        if y1 >= gh:
            y1 = gh - 1
        cells = self.cells
        used = self.used
        for cy in range(y0, y1 + 1):
            base = cy * gw
            for cx in range(x0, x1 + 1):
                c = base + cx
                lst = cells[c]
                if not lst:
                    used.append(c)
                lst.append(obj)

    def query(self, x, y, r, out):
        """Добавляет в out объекты из клеток, пересекающих круг (без повторов)."""
        gw = self.gw
        gh = self.gh
        inv = self.inv
        x0 = int((x - r) * inv)
        x1 = int((x + r) * inv)
        y0 = int((y - r) * inv)
        y1 = int((y + r) * inv)
        if x0 < 0:
            x0 = 0
        if y0 < 0:
            y0 = 0
        if x1 >= gw:
            x1 = gw - 1
        if y1 >= gh:
            y1 = gh - 1
        cells = self.cells
        for cy in range(y0, y1 + 1):
            base = cy * gw
            for cx in range(x0, x1 + 1):
                lst = cells[base + cx]
                if lst:
                    out.extend(lst)
        return out

    def query_rect(self, x0, y0, x1, y1, out):
        gw = self.gw
        gh = self.gh
        inv = self.inv
        cx0 = int(x0 * inv)
        cx1 = int(x1 * inv)
        cy0 = int(y0 * inv)
        cy1 = int(y1 * inv)
        if cx0 < 0:
            cx0 = 0
        if cy0 < 0:
            cy0 = 0
        if cx1 >= gw:
            cx1 = gw - 1
        if cy1 >= gh:
            cy1 = gh - 1
        cells = self.cells
        for cy in range(cy0, cy1 + 1):
            base = cy * gw
            for cx in range(cx0, cx1 + 1):
                lst = cells[base + cx]
                if lst:
                    out.extend(lst)
        return out
