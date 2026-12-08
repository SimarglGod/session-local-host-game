# -*- coding: utf-8 -*-
"""Снаряды: создание, движение, столкновения (по пространственному хешу), сетевые события.

Простые прямолинейные снаряды не попадают в снимки состояния: клиент получает параметры
появления (id, вид, позиция, скорость) и исчезновения (id, причина, точка) и сам достраивает
траекторию. В снимок попадают только «сложные» (самонаведение, отражения, ускорение).
"""
from .config import CELL, DT, MAX_PROJECTILES
from .defs import (ALLY, CF_SPLASH, EF_DEAD, ENEMY, PF_ACCEL, PF_CUSTOM, PF_ENEMY_BOUNCE, PF_EXPLODE,
                   PF_GHOST, PF_HOMING, PF_HYPNO, PF_INTERCEPT, PF_NOCOLLIDE, PF_NOCONTACT, PF_PIERCE,
                   PF_PUSH, PF_SPLIT, PF_WALL_BOUNCE, PKINDS)
from .entities import Ctx, Player, Proj
from .util import atan2, cos, sin, turn_toward

INV = 1.0 / CELL
# причины исчезновения: 0 попадание, 1 стена, 2 истечение, 3 уничтожен эффектом, 4 отражён, 5 граница
R_HIT, R_WALL, R_EXPIRE, R_CLEAR, R_REFLECT, R_BOUNDS = range(6)


class ProjMixin:
    # ------------------------------------------------------------------ создание
    def fire(self, kind, x, y, vx, vy, dmg, ctx, r=None, life=1.2, fl=0, pierce=0, tgt=None,
             turn=0.0, acc=0.0, d=None, owner=None):
        """Создаёт союзный снаряд. Хуки 'shot' игрока могут изменить его до регистрации."""
        if len(self.pb) >= MAX_PROJECTILES:
            return None
        p = self._ppool.pop() if self._ppool else Proj()
        p.id = self.nid
        self.nid += 1
        p.kind = kind
        p.team = ALLY
        p.x = x
        p.y = y
        p.vx = vx
        p.vy = vy
        p.r = PKINDS[kind]['r'] if r is None else r
        p.dmg = dmg
        p.life = life
        p.fl = fl
        p.pierce = pierce
        p.hit = [] if (fl & (PF_PIERCE | PF_ENEMY_BOUNCE)) else None
        p.tgt = tgt
        p.turn = turn
        p.acc = acc
        p.d = d
        p.ctx = ctx
        src = ctx.src
        p.owner = owner if owner is not None else (src if type(src) is Player else None)
        p.age = 0.0
        p.born = self.time
        p.sr = 0.0
        p.sr_id = 0
        p.src = None
        if d is not None and 'tick' in d:
            p.fl |= PF_CUSTOM
        o = p.owner
        if o is not None:
            hs = o.hooks.get('shot')
            if hs:
                for h in hs:
                    h(self, o, ctx, p)
        p.snap = bool(p.fl & (PF_HOMING | PF_WALL_BOUNCE | PF_ENEMY_BOUNCE | PF_ACCEL | PF_CUSTOM))
        self.pb.append(p)
        self.pspawn.append((p.id, kind, 0, p.x, p.y, p.vx, p.vy, p.r))
        return p

    def efire(self, kind, x, y, vx, vy, dmg, src=None, r=None, life=4.0, fl=0, d=None, ctx=None, pierce=0,
              tgt=None, turn=0.0):
        """Создаёт вражеский снаряд. tgt/turn — цель и скорость доворота для PF_HOMING."""
        if len(self.eb) >= MAX_PROJECTILES:
            return None
        p = self._ppool.pop() if self._ppool else Proj()
        p.id = self.nid
        self.nid += 1
        p.kind = kind
        p.team = ENEMY
        p.x = x
        p.y = y
        p.vx = vx
        p.vy = vy
        p.r = PKINDS[kind]['r'] if r is None else r
        p.dmg = dmg
        p.life = life
        p.fl = fl
        p.pierce = pierce
        p.hit = [] if (fl & PF_PIERCE) else None
        p.tgt = tgt
        p.turn = turn
        p.acc = 0.0
        p.d = d
        p.ctx = ctx if ctx is not None else Ctx(src, 'enemy')
        p.owner = None
        p.src = src
        p.age = 0.0
        p.born = self.time
        p.sr = 0.0
        p.sr_id = 0
        p.snap = bool(fl & (PF_HOMING | PF_WALL_BOUNCE | PF_ACCEL)) or (d is not None and 'tick' in d)
        if d is not None and 'tick' in d:
            p.fl |= PF_CUSTOM
        self.eb.append(p)
        self.pspawn.append((p.id, kind, 1, p.x, p.y, p.vx, p.vy, p.r))
        return p

    # ------------------------------------------------------------------ удаление
    def _despawn_pb(self, i, reason):
        lst = self.pb
        p = lst[i]
        last = lst.pop()
        if i < len(lst):
            lst[i] = last
        self.pdespawn.append((p.id, reason, p.x, p.y))
        o = p.owner
        if o is not None:
            hs = o.hooks.get('pend')
            if hs:
                for h in hs:
                    h(self, o, p.ctx, p, reason)
        p.ctx = None
        p.d = None
        p.tgt = None
        p.owner = None
        p.hit = None
        if len(self._ppool) < 4096:
            self._ppool.append(p)

    def _despawn_eb(self, i, reason):
        lst = self.eb
        p = lst[i]
        last = lst.pop()
        if i < len(lst):
            lst[i] = last
        self.pdespawn.append((p.id, reason, p.x, p.y))
        p.ctx = None
        p.d = None
        p.tgt = None
        p.src = None
        p.hit = None
        if len(self._ppool) < 4096:
            self._ppool.append(p)

    def clear_hostile_projectiles(self):
        while self.eb:
            self._despawn_eb(len(self.eb) - 1, R_CLEAR)

    def _split(self, p, x, y):
        """Разделение снаряда на осколки."""
        d = p.d or {}
        n = d.get('sn', 3)
        sp = (p.vx * p.vx + p.vy * p.vy) ** 0.5 or 300.0
        base = atan2(p.vy, p.vx)
        sa = d.get('sa', 0.55)
        inherit = d.get('inherit', False)
        fl = (p.fl & (PF_PIERCE | PF_WALL_BOUNCE | PF_ENEMY_BOUNCE | PF_EXPLODE | PF_GHOST)) if inherit else 0
        kind = d.get('sk', p.kind)
        dmg = p.dmg * d.get('sm', 0.4)
        sd = {'sk': kind, 'sn': 0, 'when': 'hit'}
        if inherit:
            for k in ('er', 'em', 'br', 'push', 'status', 'sr'):
                if k in d:
                    sd[k] = d[k]
        for i in range(n):
            a = base + (i - (n - 1) / 2.0) * sa
            ctx = p.ctx.child('shard', CF_SPLASH, x, y)
            self.fire(kind, x, y, cos(a) * sp * 0.8, sin(a) * sp * 0.8, dmg, ctx,
                      r=d.get('sr', 4.0), life=d.get('sl', 0.45), fl=fl, pierce=min(1, p.pierce) if inherit else 0,
                      d=sd)

    # ------------------------------------------------------------------ шаг
    def step_projectiles(self):
        dt = DT
        # ---------- союзные
        lst = self.pb
        nav = self.nav
        blocked = nav.blocked
        gw = nav.gw
        gh = nav.gh
        h = self.hash
        cells = h.cells
        hw = h.gw
        hh = h.gh
        hinv = h.inv
        emask = self.emask
        i = len(lst) - 1
        while i >= 0:
            p = lst[i]
            fl = p.fl
            x0 = p.x
            y0 = p.y
            if fl & (PF_HOMING | PF_ACCEL | PF_CUSTOM):
                vx = p.vx
                vy = p.vy
                if fl & PF_HOMING:
                    t = p.tgt
                    if t is None or t.dead or (t.fl & EF_DEAD):
                        t = p.tgt = self.nearest_enemy(p.x, p.y, 460.0)
                    if t is not None:
                        dx = t.x - p.x
                        dy = t.y - p.y
                        if dx * dx + dy * dy > 1.0:
                            sp = (vx * vx + vy * vy) ** 0.5
                            na = turn_toward(atan2(vy, vx), atan2(dy, dx), p.turn * dt)
                            vx = cos(na) * sp
                            vy = sin(na) * sp
                            p.vx = vx
                            p.vy = vy
                if fl & PF_ACCEL:
                    k = 1.0 + p.acc * dt
                    vx *= k
                    vy *= k
                    p.vx = vx
                    p.vy = vy
                if fl & PF_CUSTOM:
                    p.d['tick'](self, p, dt)
                    vx = p.vx
                    vy = p.vy
                    x0 = p.x
                    y0 = p.y
                x1 = x0 + vx * dt
                y1 = y0 + vy * dt
            else:
                x1 = x0 + p.vx * dt
                y1 = y0 + p.vy * dt
            p.life -= dt
            p.age += dt
            if not (fl & PF_GHOST):
                cx = int(x1 * INV)
                cy = int(y1 * INV)
                if cx < 0 or cy < 0 or cx >= gw or cy >= gh or blocked[cy * gw + cx]:
                    if fl & PF_WALL_BOUNCE:
                        vx = p.vx
                        vy = p.vy
                        cxx = int(x1 * INV)
                        cyy = int(y0 * INV)
                        if cxx < 0 or cxx >= gw or cyy < 0 or cyy >= gh or blocked[cyy * gw + cxx]:
                            vx = -p.vx
                            x1 = x0 + vx * dt
                        cxx = int(x1 * INV)
                        cyy = int(y1 * INV)
                        if cxx < 0 or cxx >= gw or cyy < 0 or cyy >= gh or blocked[cyy * gw + cxx]:
                            vy = -p.vy
                            y1 = y0 + vy * dt
                        p.vx = vx
                        p.vy = vy
                        p.sr += 1
                        o = p.owner
                        if o is not None and o.hooks.get('bounce'):
                            self.evq.append(('bounce', o, p.ctx, p, 0, 0))
                        cx = int(x1 * INV)
                        cy = int(y1 * INV)
                        if cx < 0 or cy < 0 or cx >= gw or cy >= gh or blocked[cy * gw + cx]:
                            self._despawn_pb(i, R_WALL)
                            i -= 1
                            continue
                    else:
                        p.x = x1
                        p.y = y1
                        self._despawn_pb(i, R_WALL)
                        i -= 1
                        continue
            if p.life <= 0.0:
                p.x = x1
                p.y = y1
                if fl & PF_SPLIT and p.d is not None and p.d.get('when') == 'end':
                    self._split(p, x1, y1)
                self._despawn_pb(i, R_EXPIRE)
                i -= 1
                continue
            p.x = x1
            p.y = y1
            mcx = int(x1 * hinv)
            mcy = int(y1 * hinv)
            if fl & PF_NOCOLLIDE or mcx < 0 or mcy < 0 or mcx >= hw or mcy >= hh or not emask[mcy * hw + mcx]:
                i -= 1
                continue
            # --- поиск попадания: отрезок (x0,y0)-(x1,y1) против кругов противников
            dx = x1 - x0
            dy = y1 - y0
            l2 = dx * dx + dy * dy
            if l2 < 1e-9:
                i -= 1
                continue
            il2 = 1.0 / l2
            pr = p.r
            q = pr + 32.0
            cx0 = int((x0 - q if x0 < x1 else x1 - q) * hinv)
            cx1 = int((x0 + q if x0 > x1 else x1 + q) * hinv)
            cy0 = int((y0 - q if y0 < y1 else y1 - q) * hinv)
            cy1 = int((y0 + q if y0 > y1 else y1 + q) * hinv)
            if cx0 < 0:
                cx0 = 0
            if cy0 < 0:
                cy0 = 0
            if cx1 >= hw:
                cx1 = hw - 1
            if cy1 >= hh:
                cy1 = hh - 1
            best = None
            bt = 2.0
            hit = p.hit
            for cy in range(cy0, cy1 + 1):
                base = cy * hw
                for cx in range(cx0, cx1 + 1):
                    c = cells[base + cx]
                    if not c:
                        continue
                    for e in c:
                        if e.fl & EF_DEAD:
                            continue
                        ex = e.x - x0
                        ey = e.y - y0
                        t = (ex * dx + ey * dy) * il2
                        if t < 0.0:
                            t = 0.0
                        elif t > 1.0:
                            t = 1.0
                        px = ex - dx * t
                        py = ey - dy * t
                        rr = e.r + pr
                        if px * px + py * py < rr * rr and t < bt:
                            if hit is None or e.id not in hit:
                                best = e
                                bt = t
            if best is None:
                i -= 1
                continue
            hx = x0 + dx * bt
            hy = y0 + dy * bt
            ctx = p.ctx
            ctx.proj = p
            ctx.x = hx
            ctx.y = hy
            o = p.owner
            pd = p.d
            dmg = p.dmg
            if pd is not None:
                wm = pd.get('wm')
                if wm:
                    dmg *= wm
            real = self.hurt_enemy(best, dmg, ctx, hx, hy)
            if o is not None:
                pd = p.d
                if pd is not None:
                    sts = pd.get('status')
                    if sts:
                        for kind, power, dur in sts:
                            self.add_status(best, kind, power, dur, o)
                hs = o.hooks.get('phit')
                if hs:
                    for h in hs:
                        h(self, o, ctx, p, best, real)
                if fl & PF_PUSH:
                    self.knock(best, dx, dy, p.d.get('push', 140.0) if p.d else 140.0)
                if fl & PF_EXPLODE:
                    d = p.d or {}
                    self.explode(hx, hy, d.get('er', 70.0), p.dmg * d.get('em', 0.6), ctx.child('expl', CF_SPLASH, hx, hy),
                                 d.get('ek', 0))
                if fl & PF_SPLIT and (p.d is None or p.d.get('when', 'hit') == 'hit'):
                    self._split(p, hx, hy)
                if fl & PF_INTERCEPT:
                    self.clear_enemy_bullets(hx, hy, p.d.get('ir', 70.0) if p.d else 70.0, ctx)
            if fl & PF_PIERCE and p.pierce > 0:
                p.pierce -= 1
                p.hit.append(best.id)
                i -= 1
                continue
            if fl & PF_ENEMY_BOUNCE:
                d = p.d or {}
                p.hit.append(best.id)
                p.sr += 1
                if p.hit is not None and len(p.hit) > 64:
                    del p.hit[:32]
                nxt = self.nearest_enemy(hx, hy, d.get('br', 260.0), p.hit)
                if nxt is None:
                    self._despawn_pb(i, R_HIT)
                    i -= 1
                    continue
                sp = (p.vx * p.vx + p.vy * p.vy) ** 0.5 or 300.0
                bx = nxt.x - hx
                by = nxt.y - hy
                bl = (bx * bx + by * by) ** 0.5 or 1.0
                p.vx = bx / bl * sp
                p.vy = by / bl * sp
                p.x = hx
                p.y = hy
                if o is not None and o.hooks.get('bounce'):
                    self.evq.append(('bounce', o, ctx, p, 1, 0))
                i -= 1
                continue
            p.x = hx
            p.y = hy
            self._despawn_pb(i, R_HIT)
            i -= 1

        # ---------- вражеские
        lst = self.eb
        t = self.thash
        cells = t.cells
        hw = t.gw
        hh = t.gh
        hinv = t.inv
        tmask = self.tmask
        i = len(lst) - 1
        while i >= 0:
            p = lst[i]
            fl = p.fl
            x0 = p.x
            y0 = p.y
            if fl & (PF_ACCEL | PF_CUSTOM | PF_HOMING):
                vx = p.vx
                vy = p.vy
                if fl & PF_HOMING:
                    t = p.tgt
                    if t is not None and not t.dead:
                        dx = t.x - p.x
                        dy = t.y - p.y
                        if dx * dx + dy * dy > 1.0:
                            sp = (vx * vx + vy * vy) ** 0.5
                            na = turn_toward(atan2(vy, vx), atan2(dy, dx), p.turn * dt)
                            vx = cos(na) * sp
                            vy = sin(na) * sp
                            p.vx = vx
                            p.vy = vy
                if fl & PF_ACCEL:
                    k = 1.0 + p.acc * dt
                    vx *= k
                    vy *= k
                    p.vx = vx
                    p.vy = vy
                if fl & PF_CUSTOM:
                    p.d['tick'](self, p, dt)
                    vx = p.vx
                    vy = p.vy
                    x0 = p.x
                    y0 = p.y
                x1 = x0 + vx * dt
                y1 = y0 + vy * dt
            else:
                x1 = x0 + p.vx * dt
                y1 = y0 + p.vy * dt
            p.life -= dt
            p.age += dt
            if not (fl & PF_GHOST):
                cx = int(x1 * INV)
                cy = int(y1 * INV)
                if cx < 0 or cy < 0 or cx >= gw or cy >= gh or blocked[cy * gw + cx]:
                    if fl & PF_WALL_BOUNCE:
                        vx = p.vx
                        vy = p.vy
                        cxx = int(x1 * INV)
                        cyy = int(y0 * INV)
                        if cxx < 0 or cxx >= gw or cyy < 0 or cyy >= gh or blocked[cyy * gw + cxx]:
                            vx = -p.vx
                            x1 = x0 + vx * dt
                        cxx = int(x1 * INV)
                        cyy = int(y1 * INV)
                        if cxx < 0 or cxx >= gw or cyy < 0 or cyy >= gh or blocked[cyy * gw + cxx]:
                            vy = -p.vy
                            y1 = y0 + vy * dt
                        p.vx = vx
                        p.vy = vy
                        cx = int(x1 * INV)
                        cy = int(y1 * INV)
                        if cx < 0 or cy < 0 or cx >= gw or cy >= gh or blocked[cy * gw + cx]:
                            self._despawn_eb(i, R_WALL)
                            i -= 1
                            continue
                    else:
                        p.x = x1
                        p.y = y1
                        self._despawn_eb(i, R_WALL)
                        i -= 1
                        continue
            if p.life <= 0.0:
                if fl & PF_SPLIT and p.d is not None and p.d.get('sn', 0) > 0:
                    sp = (vx * vx + vy * vy) ** 0.5 or 200.0
                    ba = atan2(vy, vx)
                    for k in (-1.0, 1.0):
                        a = ba + k * p.d.get('sa', 0.45)
                        self.efire(p.kind, x1, y1, cos(a) * sp * 0.8, sin(a) * sp * 0.8, p.dmg * 0.6, src=p.src,
                                   ctx=p.ctx, r=p.r * 0.8, life=p.d.get('sl', 0.9), d={'sn': 0})
                self._despawn_eb(i, R_EXPIRE)
                i -= 1
                continue
            p.x = x1
            p.y = y1
            mcx = int(x1 * hinv)
            mcy = int(y1 * hinv)
            if fl & PF_HYPNO:
                self._step_eb_hypno(i)     # снаряд загипнотизированного бьёт только по противникам
                i -= 1
                continue
            if fl & PF_NOCONTACT or mcx < 0 or mcy < 0 or mcx >= hw or mcy >= hh or not tmask[mcy * hw + mcx]:
                i -= 1
                continue
            dx = x1 - x0
            dy = y1 - y0
            l2 = dx * dx + dy * dy
            if l2 < 1e-9:
                i -= 1
                continue
            il2 = 1.0 / l2
            pr = p.r
            q = pr + 34.0
            cx0 = int((x0 - q if x0 < x1 else x1 - q) * hinv)
            cx1 = int((x0 + q if x0 > x1 else x1 + q) * hinv)
            cy0 = int((y0 - q if y0 < y1 else y1 - q) * hinv)
            cy1 = int((y0 + q if y0 > y1 else y1 + q) * hinv)
            if cx0 < 0:
                cx0 = 0
            if cy0 < 0:
                cy0 = 0
            if cx1 >= hw:
                cx1 = hw - 1
            if cy1 >= hh:
                cy1 = hh - 1
            best = None
            bt = 2.0
            hit = p.hit
            for cy in range(cy0, cy1 + 1):
                base = cy * hw
                for cx in range(cx0, cx1 + 1):
                    c = cells[base + cx]
                    if not c:
                        continue
                    for e in c:
                        if e.dead:
                            continue
                        ex = e.x - x0
                        ey = e.y - y0
                        t_ = (ex * dx + ey * dy) * il2
                        if t_ < 0.0:
                            t_ = 0.0
                        elif t_ > 1.0:
                            t_ = 1.0
                        px = ex - dx * t_
                        py = ey - dy * t_
                        rr = e.r + pr
                        if px * px + py * py < rr * rr and t_ < bt:
                            if hit is None or e.id not in hit:
                                best = e
                                bt = t_
            if best is None:
                i -= 1
                continue
            if type(best) is Player:
                self.hurt_player(best, p.dmg, p.ctx, p.kind)
            else:
                self.hurt_unit(best, p.dmg, p.ctx)
            pd = p.d
            if pd is not None:
                sts = pd.get('status')
                if sts:
                    for kind, power, dur in sts:
                        self.add_status(best, kind, power, dur, None)
            if fl & PF_PIERCE and p.pierce > 0:
                p.pierce -= 1
                p.hit.append(best.id)
                i -= 1
                continue
            p.x = x0 + dx * bt
            p.y = y0 + dy * bt
            self._despawn_eb(i, R_HIT)
            i -= 1

    def _step_eb_hypno(self, i):
        """Снаряд загипнотизированного противника поражает других противников."""
        p = self.eb[i]
        eh = self.hash
        ecells = eh.cells
        ehw = eh.gw
        ehh = eh.gh
        einv = eh.inv
        x0 = p.x - p.vx * DT
        y0 = p.y - p.vy * DT
        x1 = p.x
        y1 = p.y
        dx = x1 - x0
        dy = y1 - y0
        l2 = dx * dx + dy * dy
        if l2 < 1e-9:
            return False
        il2 = 1.0 / l2
        pr = p.r
        eq = pr + 32.0
        ex0 = int((x0 - eq if x0 < x1 else x1 - eq) * einv)
        ex1 = int((x0 + eq if x0 > x1 else x1 + eq) * einv)
        ey0 = int((y0 - eq if y0 < y1 else y1 - eq) * einv)
        ey1 = int((y0 + eq if y0 > y1 else y1 + eq) * einv)
        if ex0 < 0:
            ex0 = 0
        if ey0 < 0:
            ey0 = 0
        if ex1 >= ehw:
            ex1 = ehw - 1
        if ey1 >= ehh:
            ey1 = ehh - 1
        be = None
        bte = 2.0
        for cy in range(ey0, ey1 + 1):
            base = cy * ehw
            for cx in range(ex0, ex1 + 1):
                c = ecells[base + cx]
                if not c:
                    continue
                for e in c:
                    if e.fl & EF_DEAD:
                        continue
                    ex = e.x - x0
                    ey = e.y - y0
                    t_ = (ex * dx + ey * dy) * il2
                    if t_ < 0.0:
                        t_ = 0.0
                    elif t_ > 1.0:
                        t_ = 1.0
                    px = ex - dx * t_
                    py = ey - dy * t_
                    rr = e.r + pr
                    if px * px + py * py < rr * rr and t_ < bte:
                        be = e
                        bte = t_
        if be is None:
            return False
        p.x = x0 + dx * bte
        p.y = y0 + dy * bte
        self.hurt_enemy(be, p.dmg, p.ctx, p.x, p.y)
        self._despawn_eb(i, R_HIT)
        return True
