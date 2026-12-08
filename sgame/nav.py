# -*- coding: utf-8 -*-
"""Навигация по статической сетке стен: поиск пути (BFS-поле), видимость, лучи, выталкивание из стен.

Сетка клеток по CELL px. Все карты статичны, поэтому поля пути к неподвижным целям
(разработчик, вспомогательные объекты) считаются один раз при загрузке карты.
"""
from collections import OrderedDict, deque

from .config import CELL

INF = 1 << 30
INV = 1.0 / CELL


class Field:
    """Поле расстояний до цели + ленивый переход «куда шагать» из клетки."""
    __slots__ = ('dist', 'nextc', 'level')

    def __init__(self, dist, level):
        self.dist = dist
        self.nextc = {}
        self.level = level

    def next(self, c, nav):
        n = self.nextc.get(c)
        if n is None:
            n = self._calc(c, nav)
            self.nextc[c] = n
        return n

    def _calc(self, c, nav):
        dist = self.dist
        best = c
        bd = dist[c]
        gw = nav.gw
        lvl = nav.levels[self.level]
        x = c % gw
        if x > 0 and dist[c - 1] < bd and not lvl[c - 1]:
            best = c - 1
            bd = dist[c - 1]
        if x < gw - 1 and dist[c + 1] < bd and not lvl[c + 1]:
            best = c + 1
            bd = dist[c + 1]
        if c >= gw and dist[c - gw] < bd and not lvl[c - gw]:
            best = c - gw
            bd = dist[c - gw]
        if c < nav.nc - gw and dist[c + gw] < bd and not lvl[c + gw]:
            best = c + gw
            bd = dist[c + gw]
        if bd < INF:
            # диагонали — только если оба соседа по сторонам свободны (без срезания углов)
            if x > 0 and c >= gw and dist[c - gw - 1] < bd and not lvl[c - 1] and not lvl[c - gw]:
                best = c - gw - 1
                bd = dist[c - gw - 1]
            if x < gw - 1 and c >= gw and dist[c - gw + 1] < bd and not lvl[c + 1] and not lvl[c - gw]:
                best = c - gw + 1
                bd = dist[c - gw + 1]
            if x > 0 and c < nav.nc - gw and dist[c + gw - 1] < bd and not lvl[c - 1] and not lvl[c + gw]:
                best = c + gw - 1
                bd = dist[c + gw - 1]
            if x < gw - 1 and c < nav.nc - gw and dist[c + gw + 1] < bd and not lvl[c + 1] and not lvl[c + gw]:
                best = c + gw + 1
        return best


class NavGrid:
    def __init__(self, gw, gh, blocked):
        self.gw = gw
        self.gh = gh
        self.nc = gw * gh
        self.w = gw * CELL
        self.h = gh * CELL
        self.blocked = blocked
        self.levels = [blocked, self._dilate(blocked, 1), self._dilate(blocked, 2)]
        self.near = self.levels[1]      # 1 — рядом (в 1 клетке) есть стена
        self.near2 = self.levels[2]     # то же в радиусе 2 клеток (для крупных сущностей)
        nbrs = []
        for c in range(self.nc):
            x = c % gw
            t = []
            if x > 0:
                t.append(c - 1)
            if x < gw - 1:
                t.append(c + 1)
            if c >= gw:
                t.append(c - gw)
            if c < self.nc - gw:
                t.append(c + gw)
            nbrs.append(tuple(t))
        self.nbrs = nbrs
        self._walkways = {}
        self._buf = {}
        self._follow_fields = OrderedDict()

    def _dilate(self, blocked, k):
        """Клетка проходима, если в радиусе k клеток (по Чебышёву) нет стен и границ."""
        gw, gh = self.gw, self.gh
        out = bytearray(b'\x01') * self.nc
        for c in range(self.nc):
            if blocked[c]:
                continue
            x = c % gw
            y = c // gw
            ok = True
            for yy in range(y - k, y + k + 1):
                if yy < 0 or yy >= gh:
                    ok = False
                    break
                base = yy * gw
                for xx in range(x - k, x + k + 1):
                    if xx < 0 or xx >= gw or blocked[base + xx]:
                        ok = False
                        break
                if not ok:
                    break
            out[c] = 0 if ok else 1
        return out

    # ------------------------------------------------------------------ поля пути
    def bfs(self, sources, level=0):
        dist = [INF] * self.nc
        lvl = self.levels[level]
        nc = self.nc
        ways = self._walkways.get(level)
        if ways is None:
            ways = self._walkways[level] = [tuple(n for n in neighbours if not lvl[n]) for neighbours in self.nbrs]
        q = []
        for c in sources:
            if 0 <= c < nc and dist[c] != 0 and not lvl[c]:
                dist[c] = 0
                q.append(c)
        i = 0
        while i < len(q):
            c = q[i]
            i += 1
            d = dist[c] + 1
            for n in ways[c]:
                if dist[n] == INF:
                    dist[n] = d
                    q.append(n)
        return dist

    def field(self, sources, level=0):
        return Field(self.bfs(sources, level), level)

    def static_field(self, x, y, level=0):
        return self.field([self.cell_at(x, y)], level)

    def follow_field(self, x, y):
        source = self.cell_at(x, y)
        fields = self._follow_fields
        if source not in fields:
            if len(fields) == 12:
                fields.popitem(last=False)
            fields[source] = self.field([source])
        else:
            fields.move_to_end(source)
        return fields[source]

    def cell_at(self, x, y):
        cx = int(x * INV)
        cy = int(y * INV)
        if cx < 0:
            cx = 0
        elif cx >= self.gw:
            cx = self.gw - 1
        if cy < 0:
            cy = 0
        elif cy >= self.gh:
            cy = self.gh - 1
        return cy * self.gw + cx

    def blocked_at(self, x, y):
        cx = int(x * INV)
        cy = int(y * INV)
        if cx < 0 or cy < 0 or cx >= self.gw or cy >= self.gh:
            return True
        return bool(self.blocked[cy * self.gw + cx])

    # ------------------------------------------------------------------ видимость и лучи
    def los(self, x0, y0, x1, y1):
        """Прямая видимость: точное прохождение отрезка по клеткам (без пропуска углов)."""
        dx = x1 - x0
        dy = y1 - y0
        gw = self.gw
        gh = self.gh
        blocked = self.blocked
        cx = int(x0 * INV)
        cy = int(y0 * INV)
        ex = int(x1 * INV)
        ey = int(y1 * INV)
        if cx < 0 or cy < 0 or cx >= gw or cy >= gh or ex < 0 or ey < 0 or ex >= gw or ey >= gh:
            return False
        if blocked[cy * gw + cx]:
            return False
        stepx = 1 if dx > 0.0 else -1
        stepy = 1 if dy > 0.0 else -1
        tdx = abs(CELL / dx) if dx != 0.0 else INF
        tdy = abs(CELL / dy) if dy != 0.0 else INF
        tmx = ((cx + (1 if dx > 0.0 else 0)) * CELL - x0) / dx if dx != 0.0 else INF
        tmy = ((cy + (1 if dy > 0.0 else 0)) * CELL - y0) / dy if dy != 0.0 else INF
        guard = 0
        while (cx != ex or cy != ey) and guard < 600:
            guard += 1
            if tmx < tmy:
                cx += stepx
                tmx += tdx
            else:
                cy += stepy
                tmy += tdy
            if cx < 0 or cy < 0 or cx >= gw or cy >= gh or blocked[cy * gw + cx]:
                return False
        return True

    def raycast(self, x0, y0, dx, dy, maxd):
        """Луч из (x0, y0) по единичному (dx, dy). Возвращает (t, nx, ny): расстояние до
        первой стены (или maxd) и нормаль поверхности."""
        gw = self.gw
        gh = self.gh
        blocked = self.blocked
        cx = int(x0 * INV)
        cy = int(y0 * INV)
        if cx < 0 or cy < 0 or cx >= gw or cy >= gh or blocked[cy * gw + cx]:
            return 0.0, -dx, -dy
        if dx > 1e-9:
            stepx = 1
            tdx = CELL / dx
            tmx = ((cx + 1) * CELL - x0) / dx
        elif dx < -1e-9:
            stepx = -1
            tdx = -CELL / dx
            tmx = (cx * CELL - x0) / dx
        else:
            stepx = 0
            tdx = INF
            tmx = INF
        if dy > 1e-9:
            stepy = 1
            tdy = CELL / dy
            tmy = ((cy + 1) * CELL - y0) / dy
        elif dy < -1e-9:
            stepy = -1
            tdy = -CELL / dy
            tmy = (cy * CELL - y0) / dy
        else:
            stepy = 0
            tdy = INF
            tmy = INF
        while True:
            if tmx < tmy:
                t = tmx
                if t >= maxd:
                    return maxd, 0.0, 0.0
                tmx += tdx
                cx += stepx
                nx = -stepx
                ny = 0.0
            else:
                t = tmy
                if t >= maxd:
                    return maxd, 0.0, 0.0
                tmy += tdy
                cy += stepy
                nx = 0.0
                ny = -stepy
            if cx < 0 or cy < 0 or cx >= gw or cy >= gh or blocked[cy * gw + cx]:
                return t, nx, ny

    # ------------------------------------------------------------------ столкновения кругов
    def resolve(self, x, y, r):
        """Выталкивает круг из стен. Возвращает (x, y)."""
        gw = self.gw
        gh = self.gh
        cx = int(x * INV)
        cy = int(y * INV)
        if 0 <= cx < gw and 0 <= cy < gh and not (self.near if r <= 40.0 else self.near2)[cy * gw + cx]:
            # рядом нет стен — достаточно ограничить по границам карты
            if x < r:
                x = r
            elif x > self.w - r:
                x = self.w - r
            if y < r:
                y = r
            elif y > self.h - r:
                y = self.h - r
            return x, y
        blocked = self.blocked
        r2 = r * r
        for yy in range(cy - 1, cy + 2):
            if yy < 0 or yy >= gh:
                continue
            base = yy * gw
            for xx in range(cx - 1, cx + 2):
                if xx < 0 or xx >= gw or not blocked[base + xx]:
                    continue
                wx = xx * CELL
                wy = yy * CELL
                nx = wx if x < wx else (wx + CELL if x > wx + CELL else x)
                ny = wy if y < wy else (wy + CELL if y > wy + CELL else y)
                ddx = x - nx
                ddy = y - ny
                d2 = ddx * ddx + ddy * ddy
                if d2 < r2:
                    if d2 > 1e-9:
                        d = d2 ** 0.5
                        x = nx + ddx / d * r
                        y = ny + ddy / d * r
                    else:
                        # центр внутри клетки — выходим по ближайшей стороне
                        l = x - wx
                        rr = wx + CELL - x
                        t = y - wy
                        b = wy + CELL - y
                        m = min(l, rr, t, b)
                        if m == l:
                            x = wx - r
                        elif m == rr:
                            x = wx + CELL + r
                        elif m == t:
                            y = wy - r
                        else:
                            y = wy + CELL + r
        if x < r:
            x = r
        elif x > self.w - r:
            x = self.w - r
        if y < r:
            y = r
        elif y > self.h - r:
            y = self.h - r
        # центр внутри стены (например, вытолкнули или появился в блоке): переносим на свободное место
        cx = int(x * INV)
        cy = int(y * INV)
        if 0 <= cx < gw and 0 <= cy < gh and blocked[cy * gw + cx]:
            pos = self.nearest_free(x, y, r)
            if pos is not None:
                return pos
        return x, y

    def is_free(self, x, y, r):
        gw = self.gw
        gh = self.gh
        blocked = self.blocked
        if x < r or y < r or x > self.w - r or y > self.h - r:
            return False
        cx0 = int((x - r) * INV)
        cx1 = int((x + r) * INV)
        cy0 = int((y - r) * INV)
        cy1 = int((y + r) * INV)
        r2 = r * r
        for yy in range(cy0, cy1 + 1):
            if yy < 0 or yy >= gh:
                return False
            base = yy * gw
            for xx in range(cx0, cx1 + 1):
                if xx < 0 or xx >= gw or not blocked[base + xx]:
                    continue
                wx = xx * CELL
                wy = yy * CELL
                nx = wx if x < wx else (wx + CELL if x > wx + CELL else x)
                ny = wy if y < wy else (wy + CELL if y > wy + CELL else y)
                ddx = x - nx
                ddy = y - ny
                if ddx * ddx + ddy * ddy < r2:
                    return False
        return True

    def nearest_free(self, x, y, r, max_ring=30):
        """Ближайшая свободная точка для круга радиуса r (поиск по кольцам клеток)."""
        if self.is_free(x, y, r):
            return x, y
        gw = self.gw
        gh = self.gh
        lvl = self.levels[1 if r > CELL * 0.6 else 0]
        cx = min(gw - 1, max(0, int(x * INV)))
        cy = min(gh - 1, max(0, int(y * INV)))
        best = None
        bd = 1e18
        for ring in range(1, max_ring + 1):
            for yy in range(cy - ring, cy + ring + 1):
                if yy < 0 or yy >= gh:
                    continue
                for xx in range(cx - ring, cx + ring + 1):
                    if xx < 0 or xx >= gw:
                        continue
                    if max(abs(xx - cx), abs(yy - cy)) != ring or lvl[yy * gw + xx]:
                        continue
                    px = (xx + 0.5) * CELL
                    py = (yy + 0.5) * CELL
                    d = (px - x) ** 2 + (py - y) ** 2
                    if d < bd and self.is_free(px, py, r):
                        bd = d
                        best = (px, py)
            if best is not None:
                return best
        return None
