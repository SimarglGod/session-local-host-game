# -*- coding: utf-8 -*-
"""Противники: реестр типов, общий шаг ИИ, базовые поведения.

Тип противника — запись EDef. Поведение — функция beh(w, e, dt), которая задаёт желаемую
скорость (e.vx, e.vy) и атаки; движение, расталкивание, контактный урон и стены — общие.
"""
from ..config import ATTACK_VISUAL_TIME, CELL, DEV_DMG_MUL, DT
from ..defs import (E_SHOT, EF_BOSS, EF_DEAD, EF_FLY, EF_GHOST, EF_NOCONTACT, EF_NOKNOCK, EF_SUMMONED,
                    ENEMY, PF_HYPNO)
from ..entities import Ctx, Dev, Enemy, Player
from ..util import atan2, cos, sin, sqrt
from ..hazards import Z_CIRCLE, Z_RECT, Z_SECTOR

KNOCKBACK_DECAY = 0.8 ** (DT * 30)
SEPARATION_PUSH = 1 - 0.75 ** (DT * 30)
RETARGET_EVERY = max(1, round(0.8 / DT))
LOS_EVERY = max(1, round((8 / 30) / DT))

ETYPES = []
ETYPE_BY_KEY = {}


class EDef:
    __slots__ = ('id', 'key', 'name', 'fam', 'hp', 'spd', 'r', 'dmg', 'armor', 'cost', 'prog', 'cur',
                 'beh', 'sprite', 'flags', 'cc_res', 'kb_res', 'init', 'on_death', 'on_hit', 'tmode',
                 'params', 'role', 'dev_dmg', 'cd0', 'big')

    def __init__(self):
        self.armor = 0.0
        self.cost = 1.0
        self.prog = 1.0
        self.cur = 1
        self.flags = 0
        self.cc_res = 0.0
        self.kb_res = 0.0
        self.init = None
        self.on_death = None
        self.on_hit = None
        self.tmode = 'player'
        self.params = {}
        self.role = 'melee'
        self.dev_dmg = 0.0
        self.cd0 = 0.5
        self.big = False


def enemy(key, name, fam, hp, spd, r, dmg, beh=None, **kw):
    """Регистрирует тип противника. Семейства: 0..8 — этапы I..IX."""
    d = EDef()
    d.id = len(ETYPES)
    d.key = key
    d.name = name
    d.fam = fam
    d.hp = hp
    d.spd = spd
    d.r = r
    d.dmg = dmg
    d.beh = beh if beh is not None else chase
    d.sprite = kw.pop('sprite', key)
    for k in ('armor', 'cost', 'prog', 'cur', 'flags', 'cc_res', 'kb_res', 'init', 'on_death', 'on_hit',
              'tmode', 'role', 'dev_dmg', 'cd0', 'big'):
        if k in kw:
            setattr(d, k, kw.pop(k))
    d.params = kw
    ETYPES.append(d)
    ETYPE_BY_KEY[key] = d
    return d


def tgt_ok(t):
    """Жива ли цель (игрок, разработчик, агент, сооружение)."""
    if t is None:
        return False
    if type(t) is Player:
        return not t.downed and not t.dead and t.online
    return not t.dead


def tgt_dead(t):
    if t is None:
        return True
    if type(t) is Player:
        return t.downed or t.dead or not t.online
    return t.dead


class EnemyMixin:
    # ------------------------------------------------------------------ создание
    def spawn_enemy(self, tid, x, y, ctx=None, fl=0, hp_mul=1.0, scale=1.0, summoned=False):
        d = ETYPES[tid]
        if not (d.flags & EF_GHOST) and not self.nav.is_free(x, y, d.r * scale):
            pos = self.nav.nearest_free(x, y, d.r * scale)
            if pos is not None:
                x, y = pos
        e = self._epool.pop() if self._epool else Enemy()
        e.id = self.nid
        self.nid += 1
        e.type = tid
        e.def_ = d
        e.beh = d.beh
        e.x = x
        e.y = y
        e.vx = e.vy = 0.0
        e.r = d.r * scale
        e.max_hp = e.hp = d.hp * self.hp_mul * hp_mul
        e.spd = d.spd * self.spd_mul * self.rnd.uniform(0.94, 1.06)
        e.dmg = e.dmg0 = d.dmg * self.dmg_mul
        e.armor = d.armor
        e.fl = d.flags | fl
        if summoned or ctx is not None:
            e.fl |= EF_SUMMONED
        e.st = None
        e.d = None
        e.t = e.t2 = 0.0
        e.attack_until = 0.0
        e.flash = e.tele = 0.0
        e.cd = d.cd0 + self.rnd.random() * 0.5
        e.tgt = None
        e.tgt_t = 0.0
        e.los = False
        e.ang = self.rnd.random() * 6.283
        e.a = e.b = e.c = 0.0
        e.dead = False
        e.age = 0.0
        e.owner = ctx.src if ctx is not None else None
        e.src = ctx
        e.ctx = ctx if ctx is not None else Ctx(None, 'enemy')
        e.kbx = e.kby = 0.0
        e.shield = 0.0
        e.name = d.name
        e.fam = d.fam
        e.cell = self.nav.cell_at(x, y)
        if d.init is not None:
            d.init(self, e)
        self.enemies.append(e)
        self._enemy_hash_dirty = True
        if d.flags & EF_BOSS:
            self.bosses.append(e)
        return e

    # ------------------------------------------------------------------ поля пути
    def update_fields(self):
        """Пересчитывает поля пути по расписанию (не чаще одного BFS за тик)."""
        nav = self.nav
        t = self.time
        if t >= self.f_players_t:
            src = [nav.cell_at(p.x, p.y) for p in self.plist if not p.downed and not p.dead and p.online]
            if not src:
                src = [nav.cell_at(p.x, p.y) for p in self.plist]
            if src:
                self.f_players = nav.field(src, 0)
                self.f_players_t = t + 0.25
        elif t >= self.f_big_t:
            src = [nav.cell_at(p.x, p.y) for p in self.plist if not p.downed and not p.dead and p.online]
            if src:
                self.f_big = nav.field(src, 1)
            self.f_big_t = t + 0.5
        elif (self.agents or self.has_bots) and t >= self.f_enemies_t:
            en = self.enemies
            step = 1 if len(en) < 96 else len(en) // 64
            src = [nav.cell_at(e.x, e.y) for e in en[::step] if not (e.fl & EF_DEAD)]
            if src:
                self.f_enemies = nav.field(src, 0)
            self.f_enemies_t = t + 0.5
        elif t >= self.f_units_t:
            if self.structs or self.agents:
                src = [nav.cell_at(u.x, u.y) for u in self.structs if not u.dead]
                src += [nav.cell_at(u.x, u.y) for u in self.agents[::2] if not u.dead]
                if src:
                    self.f_units = nav.field(src, 0)
            self.f_units_t = t + 1.0

    def field_for(self, e, t):
        if type(t) is Player:
            return self.f_big if (e.r > 30.0 and self.f_big is not None) else self.f_players
        if type(t).__name__ == 'Dev':
            return t.field_big if e.r > 30.0 else t.field
        return self.f_units

    def chase(self, e, spd):
        """Движение к текущей цели: напрямую при видимости, иначе по полю пути."""
        t = e.tgt
        if t is None:
            e.vx = e.vy = 0.0
            return
        dx = t.x - e.x
        dy = t.y - e.y
        d2 = dx * dx + dy * dy
        if e.los or (e.fl & EF_GHOST):
            d = sqrt(d2)
            if d > 1e-6:
                ux = dx / d
                uy = dy / d
            else:
                ux = uy = 0.0
        else:
            f = self.field_for(e, t)
            if f is None:
                d = sqrt(d2) or 1.0
                ux = dx / d
                uy = dy / d
            else:
                nav = self.nav
                c = nav.cell_at(e.x, e.y)
                n = f.next(c, nav)
                if n == c:
                    d = sqrt(d2) or 1.0
                    ux = dx / d
                    uy = dy / d
                else:
                    gw = nav.gw
                    tx = (n % gw + 0.5) * CELL - e.x
                    ty = (n // gw + 0.5) * CELL - e.y
                    d = sqrt(tx * tx + ty * ty) or 1.0
                    ux = tx / d
                    uy = ty / d
        e.vx += (ux * spd - e.vx) * 0.35
        e.vy += (uy * spd - e.vy) * 0.35

    def move_to(self, e, tx, ty, spd):
        """Прямолинейное движение к точке (без поля пути)."""
        dx = tx - e.x
        dy = ty - e.y
        d = sqrt(dx * dx + dy * dy)
        if d > 1e-6:
            e.vx += (dx / d * spd - e.vx) * 0.35
            e.vy += (dy / d * spd - e.vy) * 0.35
        else:
            e.vx = e.vy = 0.0

    def nearest_enemy(self, x, y, r, exclude=None, pred=None):
        out = self.qtake(2)
        self.hash.query(x, y, r + 80.0, out)
        best = None
        bd = r * r
        for e in out:
            if e.fl & EF_DEAD:
                continue
            if exclude is not None and e.id in exclude:
                continue
            d2 = (e.x - x) ** 2 + (e.y - y) ** 2
            if d2 < bd and (pred is None or pred(e)):
                bd = d2
                best = e
        self.qgive(2)
        return best

    def enemies_in(self, x, y, r, out=None):
        """Противники, чей круг пересекает радиус (точная проверка)."""
        if out is None:
            out = []
        else:
            del out[:]
        self.hash.query(x, y, r + 80.0, out)
        n = 0
        i = 0
        while i < len(out):
            e = out[i]
            if e.fl & EF_DEAD:
                del out[i]
                continue
            dx = e.x - x
            dy = e.y - y
            q = r + e.r
            if dx * dx + dy * dy >= q * q:
                del out[i]
                continue
            i += 1
            n += 1
        return out

    def pick_target(self, e):
        """Выбор цели по режиму типа: 'player', 'dev', 'nearest', 'struct', 'unit'."""
        mode = e.def_.tmode
        x = e.x
        y = e.y
        best = None
        bd = 1e18
        if mode == 'dev':
            for d in self.devs:
                if not d.dead:
                    d2 = (d.x - x) ** 2 + (d.y - y) ** 2
                    if d2 < bd:
                        bd = d2
                        best = d
            if best is not None:
                intercept = e.def_.params.get('intercept_radius', 0.0)
                if intercept:
                    # Opt-in siege mechanic. Checked only on the normal retarget cadence.
                    current = e.tgt
                    release = e.def_.params.get('intercept_release', intercept)
                    if (type(current) is Player and tgt_ok(current)
                            and (current.x - x) ** 2 + (current.y - y) ** 2 <= release ** 2
                            and self.nav.los(x, y, current.x, current.y)):
                        return current
                    nearest, distance = None, intercept ** 2
                    for p in self.plist:
                        if not tgt_ok(p):
                            continue
                        d2 = (p.x - x) ** 2 + (p.y - y) ** 2
                        if d2 <= distance and self.nav.los(x, y, p.x, p.y):
                            nearest, distance = p, d2
                    if nearest is not None:
                        return nearest
                return best
        elif mode == 'struct':
            for u in self.structs:
                if not u.dead:
                    d2 = (u.x - x) ** 2 + (u.y - y) ** 2
                    if d2 < bd:
                        bd = d2
                        best = u
            if best is not None:
                return best
        elif mode == 'unit':
            for u in self.agents:
                if not u.dead:
                    d2 = (u.x - x) ** 2 + (u.y - y) ** 2
                    if d2 < bd:
                        bd = d2
                        best = u
            for u in self.structs:
                if not u.dead:
                    d2 = (u.x - x) ** 2 + (u.y - y) ** 2
                    if d2 < bd:
                        bd = d2
                        best = u
            if best is not None:
                return best
        for p in self.plist:
            if p.downed or p.dead or not p.online:
                continue
            d2 = (p.x - x) ** 2 + (p.y - y) ** 2
            if d2 < bd:
                bd = d2
                best = p
        if mode == 'nearest':
            for d in self.devs:
                if not d.dead:
                    d2 = (d.x - x) ** 2 + (d.y - y) ** 2
                    if d2 < bd:
                        bd = d2
                        best = d
            for u in self.structs:
                if not u.dead:
                    d2 = (u.x - x) ** 2 + (u.y - y) ** 2
                    if d2 < bd:
                        bd = d2
                        best = u
        return best

    def enemy_shot(self, e, kind, ang, spd, dmg=None, **kw):
        """Выстрел противника из его центра по углу ang. Загипнотизированный стреляет по своим."""
        st = e.st
        hyp = st.get('hypno') if st else None
        if hyp is not None:
            kw['fl'] = kw.get('fl', 0) | PF_HYPNO
            kw['ctx'] = Ctx(hyp[3], 'hypno')
        return self.efire(kind, e.x + cos(ang) * e.r, e.y + sin(ang) * e.r, cos(ang) * spd, sin(ang) * spd,
                          e.dmg if dmg is None else dmg, src=e, ctx=kw.pop('ctx', e.ctx), **kw)

    def aim_at(self, e, t):
        return atan2(t.y - e.y, t.x - e.x)

    def _build_hash(self):
        h = self.hash
        h.clear()
        em = self.emask
        used = self.emask_used
        for c in used:
            em[c] = 0
        used = self.emask_used = []
        inv = h.inv
        gw = h.gw
        gh = h.gh
        for e in self.enemies:
            fl = e.fl
            if fl & EF_DEAD:
                continue
            if fl & EF_BOSS:
                h.insert_r(e, e.x, e.y, e.r)
            else:
                h.insert(e, e.x, e.y)
            # маска клеток, в которых снаряд может задеть этого противника (быстрый пропуск проверок)
            R = e.r + 48.0
            x0 = int((e.x - R) * inv)
            x1 = int((e.x + R) * inv)
            y0 = int((e.y - R) * inv)
            y1 = int((e.y + R) * inv)
            if x0 < 0:
                x0 = 0
            if y0 < 0:
                y0 = 0
            if x1 >= gw:
                x1 = gw - 1
            if y1 >= gh:
                y1 = gh - 1
            for cy in range(y0, y1 + 1):
                base = cy * gw
                for cx in range(x0, x1 + 1):
                    c = base + cx
                    if not em[c]:
                        em[c] = 1
                        used.append(c)
        self._enemy_hash_dirty = False
        self._enemy_hash_size = len(self.enemies)

    # ------------------------------------------------------------------ шаг
    def step_enemies(self):
        dt = DT
        nav = self.nav
        h = self.hash
        enemies = self.enemies
        tick = self.tick
        self.update_fields()
        th = self.thash
        tmask = self.tmask
        hinv = th.inv
        hw = th.gw
        hh = th.gh
        out = self.qtake(1)
        for e in enemies:
            if e.fl & EF_DEAD:
                continue
            e.age += dt
            if e.flash > 0.0:
                e.flash -= dt
            if e.tele > 0.0:
                e.tele -= dt
            st = e.st
            stun = False
            root = False
            hyp = None
            slow = 0.0
            dmul = 1.0
            rmul = 1.0
            if st:
                if 'stun' in st or 'paral' in st:
                    stun = True
                if 'root' in st:
                    root = True
                hyp = st.get('hypno')
                sl = st.get('slow')
                if sl:
                    slow = sl[0]
                du = st.get('dmg_up')
                if du:
                    dmul += du[0]
                wk = st.get('weak')
                if wk:
                    dmul -= wk[0]
                ru = st.get('rate_up')
                if ru:
                    rmul += ru[0]
                su = st.get('speed_up')
                if su:
                    slow -= su[0]
            support_dmg = support_speed = 1.0
            if e.d and (homework := e.d.get('hw')):
                for damage, speed, expiry in homework.values():
                    if expiry > self.time:
                        support_dmg = max(support_dmg, damage)
                        support_speed = max(support_speed, speed)
            e.dmg = e.dmg0 * dmul * support_dmg
            if e.cd > 0.0:
                e.cd -= dt * rmul
            t = e.tgt
            if hyp is not None:
                t = e.tgt = self.nearest_enemy(e.x, e.y, 520.0, None, _not_hypno)
                if t is None:
                    t = e.tgt = hyp[3] if tgt_ok(hyp[3]) else None
            elif t is None or ((t.downed or t.dead or not t.online) if type(t) is Player else t.dead):
                t = e.tgt = self.pick_target(e)
                e.los = bool(t) and nav.los(e.x, e.y, t.x, t.y)
            elif (tick + e.id) % RETARGET_EVERY == 0:
                candidate = self.pick_target(e)
                if candidate is not None and candidate is not t:
                    old_d2 = (e.x - t.x) ** 2 + (e.y - t.y) ** 2
                    new_d2 = (e.x - candidate.x) ** 2 + (e.y - candidate.y) ** 2
                    intercepted = (e.def_.params.get('intercept_radius', 0.0)
                                   and (type(t) is Player) != (type(candidate) is Player))
                    if intercepted or new_d2 < old_d2 * 0.72:
                        t = e.tgt = candidate
                        e.los = nav.los(e.x, e.y, t.x, t.y)
            if t is not None and (tick + e.id) % LOS_EVERY == 0:
                e.los = nav.los(e.x, e.y, t.x, t.y)
            spd = e.spd * (1.0 - slow) * support_speed
            if stun:
                e.vx = e.vy = 0.0
            else:
                bullets = len(self.eb)
                hazards = len(self.zones) + len(self.fronts) + len(self.beams)
                cooldown = e.cd
                e.beh(self, e, dt)
                if e.cd > cooldown or len(self.eb) > bullets or len(self.zones) + len(self.fronts) + len(self.beams) > hazards:
                    e.attack_until = self.time + ATTACK_VISUAL_TIME
                if hyp is not None and t is not None and not type(t) is Player:
                    # загипнотизированный противник атакует других противников
                    dx = e.x - t.x
                    dy = e.y - t.y
                    rr = e.r + t.r
                    if dx * dx + dy * dy < rr * rr and e.cd <= 0.0:
                        e.cd = 0.6
                        self.hurt_enemy(t, e.dmg, Ctx(hyp[3], 'hypno'), t.x, t.y)
            if root:
                e.vx = e.vy = 0.0
            kx = e.kbx
            ky = e.kby
            if kx or ky:
                e.x += kx * dt
                e.y += ky * dt
                e.kbx = kx * KNOCKBACK_DECAY
                e.kby = ky * KNOCKBACK_DECAY
                if -2.0 < e.kbx < 2.0 and -2.0 < e.kby < 2.0:
                    e.kbx = e.kby = 0.0
            e.x += e.vx * dt
            e.y += e.vy * dt
            fl = e.fl
            if not (fl & (EF_GHOST | EF_FLY | EF_BOSS)) and (tick + e.id) & 1:
                cx = int(e.x * h.inv)
                cy = int(e.y * h.inv)
                if cx < 0:
                    cx = 0
                elif cx >= h.gw:
                    cx = h.gw - 1
                if cy < 0:
                    cy = 0
                elif cy >= h.gh:
                    cy = h.gh - 1
                lst = h.cells[cy * h.gw + cx]
                if len(lst) > 1:
                    r = e.r
                    n = 0
                    for o in lst:
                        if o is e or o.fl & (EF_DEAD | EF_BOSS):
                            continue
                        dx = e.x - o.x
                        dy = e.y - o.y
                        rr = r + o.r
                        d2 = dx * dx + dy * dy
                        if 0.01 < d2 < rr * rr:
                            dd = sqrt(d2)
                            push = (rr - dd) * SEPARATION_PUSH
                            e.x += dx / dd * push
                            e.y += dy / dd * push
                        n += 1
                        if n >= 6:
                            break
            if not (fl & (EF_NOCONTACT | EF_GHOST)) and e.cd <= 0.0:
                mcx = int(e.x * hinv)
                mcy = int(e.y * hinv)
                if 0 <= mcx < hw and 0 <= mcy < hh and tmask[mcy * hw + mcx]:
                    del out[:]
                    th.query(e.x, e.y, e.r + 18.0, out)
                    for q in out:
                        if q.dead:
                            continue
                        dx = e.x - q.x
                        dy = e.y - q.y
                        rr = e.r + q.r
                        d2 = dx * dx + dy * dy
                        if d2 < rr * rr:
                            if type(q) is Player:
                                self.hurt_player(q, e.dmg, e.ctx, 0)
                            else:
                                self.hurt_unit(q, e.dmg, e.ctx)
                            e.cd = 0.8
                            e.attack_until = self.time + ATTACK_VISUAL_TIME
                            if d2 > 0.01 and not (fl & EF_FLY):
                                dd = sqrt(d2)
                                e.x = q.x + dx / dd * rr
                                e.y = q.y + dy / dd * rr
                            break
            if t is not None and t.__class__ is Dev and e.def_.dev_dmg > 0.0 and e.cd <= 0.0:
                dx = e.x - t.x
                dy = e.y - t.y
                rr = e.r + t.r
                if dx * dx + dy * dy < rr * rr:
                    e.cd = e.def_.params.get('dev_cd', 1.0)
                    self.hurt_dev(t, e.def_.dev_dmg * self.dmg_mul * DEV_DMG_MUL, e.ctx)
            if not (fl & EF_GHOST):
                if self.wall_structs:
                    for s in self.wall_structs:
                        if s.dead:
                            continue
                        dx = e.x - s.x
                        dy = e.y - s.y
                        rr = e.r + s.r
                        d2 = dx * dx + dy * dy
                        if d2 < rr * rr:
                            if e.cd <= 0.0:
                                self.hurt_unit(s, e.dmg, e.ctx)
                                e.cd = 0.8
                                e.attack_until = self.time + ATTACK_VISUAL_TIME
                            if d2 > 0.01 and not s.dead:
                                dd = sqrt(d2)
                                e.x = s.x + dx / dd * rr
                                e.y = s.y + dy / dd * rr
                e.x, e.y = nav.resolve(e.x, e.y, e.r)
        self.qgive(1)
        self._build_hash()


def _not_hypno(e):
    st = e.st
    return st is None or 'hypno' not in st


# ---------------------------------------------------------------------- базовые поведения
def chase(w, e, dt):
    """Ближний бой: идти к цели и бить касанием (контактный урон — общий)."""
    w.chase(e, e.spd)


def ranged(w, e, dt):
    """Дальний бой: держать дистанцию, стрелять по цели с интервалом."""
    pr = e.def_.params
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    d = sqrt(dx * dx + dy * dy) or 1.0
    rmin = pr.get('rmin', 200.0)
    rmax = pr.get('rmax', 420.0)
    if not e.los or d > rmax:
        w.chase(e, e.spd)
    elif d < rmin:
        e.vx += (-dx / d * e.spd - e.vx) * 0.3
        e.vy += (-dy / d * e.spd - e.vy) * 0.3
    else:
        sd = pr.get('strafe', 0.5)
        e.vx += (-dy / d * e.spd * sd * e.a - e.vx) * 0.3
        e.vy += (dx / d * e.spd * sd * e.a - e.vy) * 0.3
    if e.los and e.cd <= 0.0 and d < rmax + 80.0:
        e.cd = pr.get('cd', 2.2) * w.rnd.uniform(0.85, 1.15)
        n = pr.get('n', 1)
        spread = pr.get('spread', 0.14)
        spd = pr.get('pspd', 260.0)
        base = atan2(dy, dx)
        for i in range(n):
            a = base + (i - (n - 1) / 2.0) * spread
            w.enemy_shot(e, pr.get('kind', E_SHOT), a, spd, life=pr.get('life', 4.0))
        e.ang = base


def charger(w, e, dt):
    """Рывок: подойти, предупредить, броситься по прямой."""
    pr = e.def_.params
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    if e.t > 0.0:                       # фаза рывка
        e.t -= dt
        if e.t <= 0.0:
            e.cd = pr.get('rest', 2.0)
        return
    if e.t < 0.0:                       # предупреждение
        e.t += dt
        e.vx = e.vy = 0.0
        e.tele = 0.1
        if e.t >= 0.0:
            e.t = pr.get('dash_t', 0.45)
            e.vx = e.b * pr.get('dash_spd', 620.0)
            e.vy = e.c * pr.get('dash_spd', 620.0)
        return
    if e.cd <= 0.0 and e.los:
        dx = t.x - e.x
        dy = t.y - e.y
        d = sqrt(dx * dx + dy * dy) or 1.0
        if d < pr.get('range', 380.0):
            e.b = dx / d
            e.c = dy / d
            e.t = -pr.get('tele', 0.55)
            e.ang = atan2(dy, dx)
            return
    w.chase(e, e.spd)


def bomber(w, e, dt):
    """Подрывник: подойти и взорваться после предупреждения. Убит до взрыва — не детонирует."""
    pr = e.def_.params
    t = e.tgt
    if e.t > 0.0:
        e.vx = e.vy = 0.0
        e.tele = 0.1
        return
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    rr = e.r + t.r + pr.get('trig', 26.0)
    if dx * dx + dy * dy < rr * rr and e.los:
        e.t = pr.get('fuse', 0.75)
        e.vx = e.vy = 0.0
        e.tele = 0.1
        w.zone(Z_CIRCLE, e.x, e.y, pr.get('rad', 110.0), e.t,
               pr.get('pdmg', e.def_.dmg) * w.dmg_mul, ENEMY, src=e.ctx, kind=92, owner=e,
               follow=e, d={'post': _finish_bomber, 'devs': 0.5})
        return
    w.chase(e, e.spd)


def _finish_bomber(w, zone):
    enemy = zone.owner
    enemy.fl |= EF_SUMMONED  # Самоуничтожение не даёт награду.
    w.kill_enemy(enemy, None)


def tank(w, e, dt):
    """Тяжеловес: медленно идёт и периодически бьёт по площади с предупреждением."""
    pr = e.def_.params
    w.chase(e, e.spd)
    if e.cd <= 0.0 and e.tgt is not None:
        e.cd = pr.get('cd', 3.5)
        rad = pr.get('rad', 150.0)
        w.zone(Z_CIRCLE, e.x, e.y, rad, pr.get('tele', 0.9), e.dmg * pr.get('mult', 1.6), ENEMY,
               src=e.ctx, kind=1, d={'status': [('slow', 0.4, 1.5)]})


def buffer(w, e, dt):
    """Усилитель: держится в стороне и накладывает усиления на соседних противников."""
    pr = e.def_.params
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        d = sqrt(dx * dx + dy * dy) or 1.0
        if d < pr.get('keep', 420.0):
            e.vx += (-dx / d * e.spd - e.vx) * 0.3
            e.vy += (-dy / d * e.spd - e.vy) * 0.3
        else:
            e.vx = e.vy = 0.0
    if e.cd <= 0.0:
        e.cd = pr.get('cd', 2.0)
        out = w.qtake(2)
        w.enemies_in(e.x, e.y, pr.get('rad', 260.0), out)
        sts = pr.get('status', (('dmg_up', 0.3, 4.0),))
        for o in out:
            if o is e or o.fl & EF_BOSS:
                continue
            for kind, power, dur in sts:
                w.add_status(o, kind, power, dur, None)
        if out:
            w.fx.append(('pulse', e.x, e.y, pr.get('rad', 260.0), 0))
        w.qgive(2)


def drifter(w, e, dt):
    """Дрейфующее препятствие: летит по прямой сквозь стены к точке рядом с игроками,
    оставляя ограниченное число обломков."""
    pr = e.def_.params
    e.t -= dt
    if e.t <= 0.0 or (e.a == 0.0 and e.b == 0.0):
        e.t = pr.get('leg', 6.0)
        ps = [p for p in w.plist if p.online and not p.downed and not p.dead]
        if ps:
            q = ps[w.rnd.randrange(len(ps))]
            tx = q.x + w.rnd.uniform(-260.0, 260.0)
            ty = q.y + w.rnd.uniform(-260.0, 260.0)
        else:
            tx = w.map_w * 0.5
            ty = w.map_h * 0.5
        dx = tx - e.x
        dy = ty - e.y
        d = sqrt(dx * dx + dy * dy) or 1.0
        e.a = dx / d
        e.b = dy / d
    e.vx = e.a * e.spd
    e.vy = e.b * e.spd
    if e.c < pr.get('debris_max', 5):
        e.t2 -= dt
        if e.t2 <= 0.0:
            e.t2 = pr.get('debris_cd', 3.0)
            e.c += 1.0
            w.spawn_enemy(pr.get('debris', 0), e.x, e.y, e.ctx, hp_mul=0.5)


def seeker(w, e, dt):
    """Ракета: летит к разработчику и взрывается при контакте."""
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    w.chase(e, e.spd)
    dx = t.x - e.x
    dy = t.y - e.y
    rr = e.r + t.r + 8.0
    if dx * dx + dy * dy < rr * rr:
        pr = e.def_.params
        w.hurt_dev(t, e.def_.dev_dmg * w.dmg_mul, e.ctx)
        w.explode(e.x, e.y, pr.get('rad', 120.0), pr.get('edmg', 30.0), e.ctx, hit_players=e.dmg)
        w.kill_enemy(e, None)


def splitter_death(n=2, child=None, hp=0.5):
    """Фабрика обработчика гибели: делится на n копий."""
    def on_death(w, e, ctx):
        tid = child if child is not None else e.type
        for i in range(n):
            a = w.rnd.random() * 6.283
            x = e.x + cos(a) * e.r
            y = e.y + sin(a) * e.r
            if w.nav.is_free(x, y, 10.0):
                w.spawn_enemy(tid, x, y, ctx, hp_mul=hp, scale=0.7)
    return on_death


def zone_shot(w, e, shape, x, y, r, delay, dmg, **kw):
    return w.zone(shape, x, y, r, delay, dmg, ENEMY, src=e.ctx, **kw)
