# -*- coding: utf-8 -*-
"""Зоны поражения, постоянные области, связи, фронты волн и лучи.

Все они — «опасности» с явным владельцем и командой; клиент рисует их по снимку состояния.
"""
from .config import DT
from copy import copy
from .defs import ALLY, CF_SPLASH, EF_BOSS, EF_DEAD, ENEMY
from .entities import Ctx, Player
from .util import ang_diff, atan2, cos, sin, sqrt

Z_CIRCLE, Z_RECT, Z_SECTOR, Z_LINE = range(4)
ZONE_AFTERGLOW = 0.23
ZF_CANCELLED = 1 << 8


class Zone:
    """Предупреждаемая область: сначала телеграф (delay), затем удар."""
    __slots__ = ('id', 'shape', 'x', 'y', 'r', 'w', 'h', 'ang', 'arc', 't', 'delay', 'dmg', 'team',
                 'owner', 'kind', 'src', 'd', 'follow', 'rep', 'gap', 'fl')

    def __init__(self):
        self.d = None
        self.follow = None
        self.rep = 1
        self.gap = 0.0
        self.fl = 0


class Area:
    """Постоянная область с периодическим эффектом."""
    __slots__ = ('id', 'kind', 'x', 'y', 'r', 'life', 'iv', 'nt', 'team', 'owner', 'power', 'fn', 'd',
                 'follow', 'grow', 'src', 'fl')

    def __init__(self):
        self.d = None
        self.follow = None
        self.grow = 0.0
        self.src = None
        self.fl = 0


class Link:
    """Связь между двумя сущностями."""
    __slots__ = ('id', 'a', 'b', 'kind', 'team', 'life', 'iv', 'nt', 'power', 'src', 'fn', 'd')

    def __init__(self):
        self.d = None
        self.fn = None
        self.src = None


class Front:
    """Фронт волны: расширяющаяся полоса, поражающая каждую цель один раз."""
    __slots__ = ('id', 'owner', 'team', 'x', 'y', 'ang', 'dist', 'speed', 'width', 'maxd', 'dmg', 'kind',
                 'hit', 'fl', 'd', 'ctx', 'thick')

    def __init__(self):
        self.d = None
        self.ctx = None
        self.hit = None


BF_CASCADE = 1
BF_TRACED = 2


class Beam:
    """Непрерывный луч."""
    __slots__ = ('id', 'owner', 'team', 'x0', 'y0', 'x1', 'y1', 'width', 'dps', 'kind', 'life', 'fl',
                 'ctx', 'd', 'nt', 'iv', 'src')

    def __init__(self):
        self.d = None
        self.ctx = None
        self.src = None


def in_zone(z, x, y, r):
    sh = z.shape
    dx = x - z.x
    dy = y - z.y
    if sh == Z_CIRCLE:
        q = z.r + r
        return dx * dx + dy * dy < q * q
    if sh == Z_RECT:
        ca = cos(z.ang)
        sa = sin(z.ang)
        lx = dx * ca + dy * sa
        ly = -dx * sa + dy * ca
        return abs(lx) < z.w * 0.5 + r and abs(ly) < z.h * 0.5 + r
    if sh == Z_SECTOR:
        q = z.r + r
        d2 = dx * dx + dy * dy
        if d2 >= q * q:
            return False
        if d2 < 1.0:
            return True
        return abs(ang_diff(atan2(dy, dx), z.ang)) <= z.arc * 0.5 + r / sqrt(d2)
    ca = cos(z.ang)
    sa = sin(z.ang)
    al = dx * ca + dy * sa
    la = -dx * sa + dy * ca
    return -r <= al <= z.r + r and abs(la) <= z.w * 0.5 + r


def seg_dist2(x0, y0, x1, y1, px, py):
    """Квадрат расстояния от точки до отрезка."""
    dx = x1 - x0
    dy = y1 - y0
    l2 = dx * dx + dy * dy
    if l2 < 1e-9:
        return (px - x0) ** 2 + (py - y0) ** 2
    t = ((px - x0) * dx + (py - y0) * dy) / l2
    if t < 0.0:
        t = 0.0
    elif t > 1.0:
        t = 1.0
    qx = x0 + dx * t - px
    qy = y0 + dy * t - py
    return qx * qx + qy * qy


class HazardMixin:
    # ------------------------------------------------------------------ создание
    def zone(self, shape, x, y, r, delay, dmg, team, src=None, kind=0, owner=None, **kw):
        """Предупреждаемая зона. kw: w, h, ang, arc, rep, gap, follow, d."""
        z = Zone()
        z.id = self.nid
        self.nid += 1
        z.shape = shape
        z.x = x
        z.y = y
        z.r = r
        z.w = kw.get('w', 0.0)
        z.h = kw.get('h', 0.0)
        z.ang = kw.get('ang', 0.0)
        z.arc = kw.get('arc', 0.0)
        z.t = 0.0
        z.delay = max(0.05, delay)
        z.dmg = dmg
        z.team = team
        z.owner = owner
        z.kind = kind
        z.src = src
        z.d = kw.get('d')
        z.follow = kw.get('follow')
        z.rep = kw.get('rep', 1)
        z.gap = kw.get('gap', 0.5)
        z.fl = kw.get('fl', 0)
        self.zones.append(z)
        return z

    def area(self, kind, x, y, r, life, iv, team, fn, power=0.0, owner=None, src=None, **kw):
        a = Area()
        a.id = self.nid
        self.nid += 1
        a.kind = kind
        a.x = x
        a.y = y
        a.r = r
        a.life = life
        a.iv = iv
        a.nt = iv
        a.team = team
        a.owner = owner
        a.power = power
        a.fn = fn
        a.d = kw.get('d')
        a.follow = kw.get('follow')
        a.grow = kw.get('grow', 0.0)
        a.src = src
        a.fl = kw.get('fl', 0)
        self.areas.append(a)
        return a

    def link(self, a, b, kind, team, life, iv=0.5, power=0.0, fn=None, src=None, d=None):
        l = Link()
        l.id = self.nid
        self.nid += 1
        l.a = a
        l.b = b
        l.kind = kind
        l.team = team
        l.life = life
        l.iv = iv
        l.nt = iv
        l.power = power
        l.src = src
        l.fn = fn
        l.d = d
        self.links.append(l)
        for ent in (a, b):
            dd = ent.d
            if dd is None:
                dd = ent.d = {}
            dd.setdefault('links', []).append(l)
        return l

    def front(self, team, x, y, ang, speed, maxd, width, dmg, ctx, kind=0, owner=None, thick=26.0, fl=0, d=None):
        f = Front()
        f.id = self.nid
        self.nid += 1
        f.owner = owner
        f.team = team
        f.x = x
        f.y = y
        f.ang = ang
        f.dist = 0.0
        f.speed = speed
        f.width = width
        f.maxd = maxd
        f.dmg = dmg
        f.kind = kind
        f.hit = set()
        f.fl = fl
        f.d = d
        f.ctx = ctx
        f.thick = thick
        self.fronts.append(f)
        return f

    def beam(self, team, x0, y0, x1, y1, width, dps, ctx, kind=0, owner=None, life=0.2, iv=0.1, fl=0, d=None, src=None):
        b = Beam()
        b.id = self.nid
        self.nid += 1
        b.owner = owner
        b.team = team
        b.x0 = x0
        b.y0 = y0
        b.x1 = x1
        b.y1 = y1
        b.width = width
        b.dps = dps
        b.kind = kind
        b.life = life
        b.fl = fl
        b.ctx = ctx
        b.d = d
        b.nt = 0.0
        b.iv = iv
        b.src = src
        self.beams.append(b)
        return b

    # ------------------------------------------------------------------ шаг
    def step_hazards(self):
        dt = DT
        while self.zone_aftermath and self.time - self.zone_aftermath[0][0] >= ZONE_AFTERGLOW:
            self.zone_aftermath.popleft()
        # ---------- зоны
        zones = self.zones
        for i in range(len(zones) - 1, -1, -1):
            z = zones[i]
            if z.fl & ZF_CANCELLED:
                del zones[i]
                continue
            f = z.follow
            if f is not None:
                if f.dead or (getattr(f, 'fl', 0) & EF_DEAD):
                    self._zone_visual(z, 2)
                    del zones[i]
                    continue
                z.x = f.x
                z.y = f.y
            z.t += dt
            if z.t < z.delay:
                continue
            self._strike(z)
            z.rep -= 1
            if z.rep <= 0:
                del zones[i]
            else:
                z.t = z.delay - z.gap
        # ---------- постоянные области
        areas = self.areas
        for i in range(len(areas) - 1, -1, -1):
            a = areas[i]
            a.life -= dt
            if a.life <= 0.0:
                del areas[i]
                continue
            f = a.follow
            if f is not None:
                if f.dead:
                    del areas[i]
                    continue
                a.x = f.x
                a.y = f.y
            if a.grow:
                a.r += a.grow * dt
            a.nt -= dt
            if a.nt <= 0.0:
                a.nt += a.iv
                if a.fn is not None:
                    a.fn(self, a)
        # ---------- связи
        links = self.links
        for i in range(len(links) - 1, -1, -1):
            l = links[i]
            l.life -= dt
            a = l.a
            b = l.b
            if l.life <= 0.0 or a.dead or b.dead or (getattr(a, 'fl', 0) & EF_DEAD) or (getattr(b, 'fl', 0) & EF_DEAD):
                self._unlink(l)
                del links[i]
                continue
            l.nt -= dt
            if l.nt <= 0.0:
                l.nt += l.iv
                if l.fn is not None:
                    l.fn(self, l)
        # ---------- фронты волн
        fronts = self.fronts
        for i in range(len(fronts) - 1, -1, -1):
            f = fronts[i]
            f.dist += f.speed * dt
            if f.dist >= f.maxd:
                del fronts[i]
                continue
            self._front_hit(f)
        # ---------- лучи
        beams = self.beams
        expired = False
        for b in reversed(beams):
            b.life -= dt
            if b.life <= 0.0:
                expired = True
                continue
            b.nt -= dt
            if b.nt <= 0.0:
                b.nt += b.iv
                self._beam_hit(b)
        if expired:
            beams[:] = [b for b in beams if b.life > 0.0]

    def _unlink(self, l):
        for ent in (l.a, l.b):
            dd = ent.d
            if dd is not None:
                lst = dd.get('links')
                if lst:
                    try:
                        lst.remove(l)
                    except ValueError:
                        pass

    def _strike(self, z):
        """Удар зоны: урон и эффекты по целям противоположной команды."""
        d = z.d
        if d is not None:
            pre = d.get('pre')
            if pre is not None:
                pre(self, z)
        self._zone_visual(z, 1)
        if len(self.fx) < 400:
            self.fx.append(('strike', z.x, z.y, z.r, z.kind, z.shape))
        out = self.qtake(1)
        # радиус поиска: для прямоугольника — его полудиагональ
        qr = z.r if z.shape != Z_RECT else (z.w * z.w + z.h * z.h) ** 0.5 * 0.5
        if z.team == ENEMY:
            self.thash.query(z.x, z.y, qr + 90.0, out)
            for t in out:
                if t.dead or not in_zone(z, t.x, t.y, t.r):
                    continue
                if type(t) is Player:
                    self.hurt_player(t, z.dmg, z.src, z.kind)
                else:
                    self.hurt_unit(t, z.dmg, z.src)
                if d is not None:
                    self._zone_extra(z, d, t)
            if d is not None and d.get('devs'):
                for dv in self.devs:
                    if not dv.dead and in_zone(z, dv.x, dv.y, dv.r):
                        self.hurt_dev(dv, z.dmg * d.get('devs', 1.0), z.src)
        else:
            self.hash.query(z.x, z.y, qr + 90.0, out)
            ctx = z.src if z.src is not None else Ctx(z.owner, 'zone')
            for e in out:
                if e.fl & EF_DEAD or not in_zone(z, e.x, e.y, e.r):
                    continue
                self.hurt_enemy(e, z.dmg, ctx, e.x, e.y)
                if d is not None:
                    self._zone_extra(z, d, e)
        if d is not None:
            post = d.get('post')
            if post is not None:
                post(self, z)
        self.qgive(1)

    def _zone_visual(self, z, state):
        frame = copy(z)
        frame.follow = frame.src = frame.owner = frame.d = None
        self.zone_aftermath.append((self.time, state, frame))

    def cancel_boss_telegraphs(self, enemy):
        for zone in self.zones:
            if zone.team != ENEMY or zone.fl & ZF_CANCELLED:
                continue
            sourced = zone.src is enemy.ctx or (zone.src is not None and zone.src.src is enemy)
            if zone.owner is enemy or zone.follow is enemy or sourced:
                zone.fl |= ZF_CANCELLED
                self._zone_visual(zone, 2)
        for area in self.areas:
            if area.team == ENEMY and area.owner is enemy and area.fn is None:
                area.life = 0.0

    def _zone_extra(self, z, d, t):
        sts = d.get('status')
        if sts:
            for kind, power, dur in sts:
                self.add_status(t, kind, power, dur, z.owner)
        kn = d.get('knock')
        if kn and not type(t) is Player:
            self.knock(t, t.x - z.x, t.y - z.y, kn)
        pl = d.get('pull')
        if pl and not type(t) is Player:
            self.pull(t, z.x, z.y, pl)
        cb = d.get('on_hit')
        if cb is not None:
            cb(self, z, t)

    def _front_hit(self, f):
        ca = cos(f.ang)
        sa = sin(f.ang)
        d0 = f.dist - f.thick
        d1 = f.dist
        w = f.width
        if d0 < 0.0:
            d0 = 0.0
        # ограничивающий прямоугольник полосы
        ex = ca * d1
        ey = sa * d1
        bx0 = f.x + (ex if ex < 0 else 0) - w - 40.0
        bx1 = f.x + (ex if ex > 0 else 0) + w + 40.0
        by0 = f.y + (ey if ey < 0 else 0) - w - 40.0
        by1 = f.y + (ey if ey > 0 else 0) + w + 40.0
        out = self.qtake(1)
        hit = f.hit
        if f.team == ALLY:
            self.hash.query_rect(bx0, by0, bx1, by1, out)
            ctx = f.ctx
            for e in out:
                if e.fl & EF_DEAD or e.id in hit:
                    continue
                dx = e.x - f.x
                dy = e.y - f.y
                al = dx * ca + dy * sa
                la = -dx * sa + dy * ca
                if d0 - e.r <= al <= d1 + e.r and abs(la) <= w + e.r:
                    hit.add(e.id)
                    self.hurt_enemy(e, f.dmg, ctx, e.x, e.y)
                    o = f.owner
                    if o is not None and o.hooks.get('fhit'):
                        self.evq.append(('fhit', o, ctx, f, e, 0))
                    cb = f.d.get('on_hit') if f.d else None
                    if cb is not None:
                        cb(self, f, e)
        else:
            self.thash.query_rect(bx0, by0, bx1, by1, out)
            for t in out:
                if t.dead or id(t) in hit:
                    continue
                dx = t.x - f.x
                dy = t.y - f.y
                al = dx * ca + dy * sa
                la = -dx * sa + dy * ca
                if d0 - t.r <= al <= d1 + t.r and abs(la) <= w + t.r:
                    hit.add(id(t))
                    if type(t) is Player:
                        self.hurt_player(t, f.dmg, f.ctx, f.kind)
                    else:
                        self.hurt_unit(t, f.dmg, f.ctx)
        self.qgive(1)

    def _beam_hit(self, b):
        dmg = b.dps * b.iv
        hw = b.width * 0.5
        out = self.qtake(1)
        x0, y0, x1, y1 = b.x0, b.y0, b.x1, b.y1
        if b.team == ALLY:
            traced = b.fl & BF_TRACED
            if traced:
                out.extend(e for _, e in b.d['hits'])
            else:
                self.hash.query_rect(min(x0, x1) - hw - 34.0, min(y0, y1) - hw - 34.0,
                                     max(x0, x1) + hw + 34.0, max(y0, y1) + hw + 34.0, out)
            for e in out:
                if e.fl & EF_DEAD:
                    continue
                q = hw + e.r
                if not traced and seg_dist2(x0, y0, x1, y1, e.x, e.y) >= q * q:
                    continue
                if b.fl & BF_CASCADE and not self.nav.los(x0, y0, e.x, e.y):
                    continue
                self.hurt_enemy(e, dmg, b.ctx, e.x, e.y)
                o = b.owner
                if o is not None and o.hooks.get('bhit'):
                    self.evq.append(('bhit', o, b.ctx, b, e, dmg))
        else:
            self.thash.query_rect(min(x0, x1) - hw - 34.0, min(y0, y1) - hw - 34.0,
                                 max(x0, x1) + hw + 34.0, max(y0, y1) + hw + 34.0, out)
            for t in out:
                if t.dead:
                    continue
                q = hw + t.r
                if seg_dist2(x0, y0, x1, y1, t.x, t.y) < q * q:
                    if type(t) is Player:
                        self.hurt_player(t, dmg, b.ctx, b.kind)
                    else:
                        self.hurt_unit(t, dmg, b.ctx)
        self.qgive(1)


# ---------------------------------------------------------------------- типовые эффекты областей
def area_damage(w, a):
    """Периодический урон по противникам в области (с опциональным статусом)."""
    out = w.qtake(2)
    w.hash.query(a.x, a.y, a.r + 80.0, out)
    ctx = a.src if a.src is not None else Ctx(a.owner, 'area')
    sts = a.d.get('status') if a.d else None
    for e in out:
        if e.fl & EF_DEAD:
            continue
        dx = e.x - a.x
        dy = e.y - a.y
        q = a.r + e.r
        if dx * dx + dy * dy < q * q:
            w.hurt_enemy(e, a.power, ctx, e.x, e.y)
            if sts:
                for kind, power, dur in sts:
                    w.add_status(e, kind, power, dur, a.owner)
    w.qgive(2)


def area_heal(w, a):
    """Лечение игроков в области."""
    for p in w.plist:
        if p.downed or p.dead:
            continue
        dx = p.x - a.x
        dy = p.y - a.y
        if dx * dx + dy * dy < a.r * a.r:
            w.heal_player(p, a.power, a.owner)


def area_player_status(w, a):
    """Накладывает статусы на игроков и союзные единицы в области."""
    out = w.qtake(2)
    w.thash.query(a.x, a.y, a.r, out)
    sts = a.d.get('status') if a.d else None
    if not sts:
        w.qgive(2)
        return
    for t in out:
        if t.dead:
            continue
        dx = t.x - a.x
        dy = t.y - a.y
        if dx * dx + dy * dy < a.r * a.r:
            for kind, power, dur in sts:
                w.add_status(t, kind, power, dur, a.owner)
    w.qgive(2)


def area_intercept(w, a):
    """Уничтожает вражеские снаряды в области."""
    w.clear_enemy_bullets(a.x, a.y, a.r, a.src)


def area_pull(w, a):
    """Притягивает противников к центру области."""
    out = w.qtake(2)
    w.hash.query(a.x, a.y, a.r + 80.0, out)
    for e in out:
        if e.fl & EF_DEAD:
            continue
        dx = e.x - a.x
        dy = e.y - a.y
        q = a.r + e.r
        if dx * dx + dy * dy < q * q:
            w.pull(e, a.x, a.y, a.power, a.d.get('stop', 30.0) if a.d else 30.0)
    w.qgive(2)


def area_weaken(w, a):
    """Ослабляет союзные снаряды в области (Firewall): множитель урона a.power."""
    r2 = a.r * a.r
    for p in w.pb:
        dx = p.x - a.x
        dy = p.y - a.y
        if dx * dx + dy * dy < r2:
            d = p.d
            if d is None:
                d = p.d = {}
            d['wm'] = a.power


def area_bend(w, a):
    """Отклоняет траектории союзных снарядов в области (катушка индуктивности)."""
    k = a.power
    r2 = a.r * a.r
    for p in w.pb:
        dx = p.x - a.x
        dy = p.y - a.y
        if dx * dx + dy * dy < r2:
            vx = p.vx
            vy = p.vy
            p.vx = vx * cos(k) - vy * sin(k)
            p.vy = vx * sin(k) + vy * cos(k)


def link_danger(w, l):
    """Опасная связь: урон игрокам и союзным единицам, пересекающим отрезок."""
    out = w.qtake(2)
    a = l.a
    b = l.b
    wd = l.d.get('w', 10.0) if l.d else 10.0
    q = wd + 34.0
    w.thash.query_rect(min(a.x, b.x) - q, min(a.y, b.y) - q, max(a.x, b.x) + q, max(a.y, b.y) + q, out)
    for t in out:
        if t.dead:
            continue
        rr = wd + t.r
        if seg_dist2(a.x, a.y, b.x, b.y, t.x, t.y) < rr * rr:
            if type(t) is Player:
                w.hurt_player(t, l.power, l.src, 90)
            else:
                w.hurt_unit(t, l.power, l.src)
    w.qgive(2)
