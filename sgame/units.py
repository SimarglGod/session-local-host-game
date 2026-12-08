# -*- coding: utf-8 -*-
"""Агенты (Оркестратор и временные помощники) и сооружения (Деплойер)."""
from .config import CELL, DT
from .defs import (ALLY, CF_SPLASH, EF_DEAD, P_AUTO, P_BOLT, P_BULLET, P_DART, P_HEAVY, P_SPARK)
from .entities import Agent, Ctx, Player, Struct
from .hazards import Z_CIRCLE
from .util import atan2, cos, sin, sqrt

# специализации агентов (битовая маска; совместимые сочетаются)
AS_ROAM, AS_FOLLOW = 1, 2
AS_ASSAULT, AS_HEAVY, AS_SNIPER, AS_MEDIC, AS_GUARD, AS_BUFFER, AS_SABOTAGE, AS_BOMB = 4, 8, 16, 32, 64, 128, 256, 512
AS_NAMES = {AS_ASSAULT: 'Штурмовой', AS_HEAVY: 'Тяжёлый', AS_SNIPER: 'Снайперский', AS_MEDIC: 'Медицинский',
            AS_GUARD: 'Защитный', AS_BUFFER: 'Усиливающий', AS_SABOTAGE: 'Диверсионный', AS_BOMB: 'Взрывной'}

# виды сооружений
ST_TURRET, ST_ARTY, ST_LASER, ST_SERVICE, ST_SHIELD, ST_INTERCEPT, ST_NODE, ST_WALL = range(8)
ST_NAMES = ('Автоматическая турель', 'Артиллерийская установка', 'Лазерная турель', 'Станция обслуживания',
            'Генератор щита', 'Система перехвата', 'Вычислительный узел', 'Энергетическая стена')
ST_HP = (120.0, 150.0, 110.0, 140.0, 130.0, 120.0, 100.0, 260.0)
ST_R = (18.0, 22.0, 18.0, 20.0, 20.0, 18.0, 18.0, 26.0)

# базовые параметры агентов: (урон, частота/с, дальность, здоровье, скорость, радиус)
_AG = {
    AS_ASSAULT: (8.0, 2.0, 340.0, 40.0, 235.0, 10.0),
    AS_HEAVY: (22.0, 1.2, 0.0, 150.0, 160.0, 17.0),
    AS_SNIPER: (42.0, 0.5, 720.0, 28.0, 205.0, 9.0),
    AS_MEDIC: (9.0, 1.0, 400.0, 34.0, 225.0, 10.0),
    AS_GUARD: (0.0, 2.5, 0.0, 100.0, 210.0, 13.0),
    AS_BUFFER: (0.0, 0.33, 260.0, 34.0, 220.0, 10.0),
    AS_SABOTAGE: (6.0, 1.6, 320.0, 32.0, 245.0, 9.0),
    AS_BOMB: (0.0, 0.0, 0.0, 30.0, 280.0, 9.0),
}


def _main_spec(kind):
    for k in (AS_ASSAULT, AS_HEAVY, AS_SNIPER, AS_SABOTAGE, AS_BOMB, AS_MEDIC, AS_GUARD, AS_BUFFER):
        if kind & k:
            return k
    return AS_ASSAULT


def _bomb_death(w, u, ctx):
    c = u.d['ctx'].child('expl', CF_SPLASH, u.x, u.y)
    w.explode(u.x, u.y, 120.0 * (1.3 if u.super else 1.0), u.dmg, c, 2)


class UnitMixin:
    # ------------------------------------------------------------------ агенты
    def spawn_agent(self, owner, kind, x, y, mode=AS_ROAM, follow=None, life=0.0, sup=False, hp_mul=1.0):
        a = Agent()
        a.id = self.nid
        self.nid += 1
        a.owner = owner
        a.kind = kind
        a.mode = mode
        a.follow = follow
        a.life = life
        a.super = sup
        a.x, a.y = self.nav.resolve(x, y, 10.0)
        a.vx = a.vy = 0.0
        dmg, rate, rng, hp, spd, r = _AG[_main_spec(kind)]
        if kind & AS_BOMB:
            dmg = 60.0
        m = owner.mods
        k = (2.2 if sup else 1.0) * hp_mul
        a.max_hp = a.hp = hp * k * (1.0 + m.get('or_hp', 0.0) / 100.0)
        a.dmg = dmg * k * owner.s['dmg'] * (1.0 + m.get('or_dmg', 0.0) / 100.0) * (1.0 + 0.08 * a.lvl)
        a.rate = rate * owner.s['rate'] * (1.0 + m.get('or_rate', 0.0) / 100.0)
        a.rng = rng * (1.0 + m.get('or_range', 0.0) / 100.0)
        a.spd = spd * (1.0 + m.get('or_speed', 0.0) / 100.0) * (1.0 + 0.02 * a.lvl)
        a.r = r * (1.3 if sup else 1.0)
        a.cd = 0.3 + self.rnd.random() * 0.4
        a.ang = self.rnd.random() * 6.283
        a.name = AS_NAMES.get(_main_spec(kind), 'Агент')
        a.los = False
        a.d = {'ctx': Ctx(owner, 'agent', unit=a)}
        if kind & AS_BOMB:
            a.d['on_death'] = _bomb_death
        self.agents.append(a)
        if owner.hooks.get('unit_spawn'):
            self.evq.append(('unit_spawn', owner, None, a, 0, 0))
        return a

    def _agent_target(self, a):
        kind = a.kind
        if kind & (AS_MEDIC | AS_BUFFER | AS_GUARD):
            return None
        f = a.follow
        if f is not None and not f.dead:
            return self.nearest_enemy(f.x, f.y, 520.0)
        return self.nearest_enemy(a.x, a.y, 640.0)

    def step_agents(self):
        dt = DT
        nav = self.nav
        for a in self.agents:
            if a.dead:
                continue
            if a.life > 0.0:
                a.life -= dt
                if a.life <= 0.0:
                    a.dead = True
                    continue
            if a.flash > 0.0:
                a.flash -= dt
            if a.cd > 0.0:
                a.cd -= dt
            a.t -= dt
            o = a.owner
            kind = a.kind
            if a.t <= 0.0:
                a.t = 0.3
                a.tgt = self._agent_target(a)
                if a.tgt is not None:
                    a.los = nav.los(a.x, a.y, a.tgt.x, a.tgt.y)
            t = a.tgt
            if t is not None and (t.fl & EF_DEAD):
                t = a.tgt = None
            # ---- движение
            spd = a.spd
            if kind & AS_GUARD:
                f = a.follow
                if f is not None and not f.dead:
                    self._agent_follow(a, f, f.r + 26.0, spd, 8.0)
                if a.cd <= 0.0:
                    a.cd = 0.4
                    self.clear_enemy_bullets(a.x, a.y, 70.0, a.d['ctx'])
            elif t is not None:
                dx = t.x - a.x
                dy = t.y - a.y
                d = sqrt(dx * dx + dy * dy) or 1.0
                want = a.rng * 0.85 if a.rng > 0.0 else a.r + t.r
                if d > want or not a.los:
                    if a.los:
                        a.vx += (dx / d * spd - a.vx) * 0.35
                        a.vy += (dy / d * spd - a.vy) * 0.35
                    else:
                        self._agent_field(a, self.f_enemies, spd)
                else:
                    a.vx *= 0.8
                    a.vy *= 0.8
                a.ang = atan2(dy, dx)
                if not a.los:
                    pass
                elif kind & AS_HEAVY:
                    rr = a.r + t.r + 8.0
                    if d < rr and a.cd <= 0.0:
                        a.cd = 0.8
                        self.hurt_enemy(t, a.dmg, a.d['ctx'], t.x, t.y)
                elif kind & AS_BOMB and not (kind & (AS_ASSAULT | AS_HEAVY | AS_SNIPER | AS_SABOTAGE)):
                    if d < a.r + t.r + 14.0:
                        self.hurt_unit(a, a.hp + 1.0, None)
                        continue
                elif a.rng > 0.0 and d < a.rng and a.cd <= 0.0:
                    a.cd = 1.0 / a.rate
                    if kind & AS_SNIPER:
                        self.fire(P_BOLT, a.x, a.y, dx / d * 1500.0, dy / d * 1500.0, a.dmg, a.d['ctx'], life=0.6, r=6.0)
                    elif kind & AS_SABOTAGE:
                        self.fire(P_DART, a.x, a.y, dx / d * 640.0, dy / d * 640.0, a.dmg, a.d['ctx'], life=0.7,
                                  d={'status': (('slow', 0.35, 2.0), ('vuln', 0.2, 3.0))})
                    else:
                        self.fire(P_AUTO, a.x, a.y, dx / d * 700.0, dy / d * 700.0, a.dmg, a.d['ctx'], life=0.7)
            else:
                f = a.follow
                if f is not None and not f.dead:
                    self._agent_follow(a, f, 52.0, spd, 10.0)
                elif a.mode & AS_ROAM and self.f_enemies is not None:
                    self._agent_field(a, self.f_enemies, spd)
                else:
                    a.vx *= 0.8
                    a.vy *= 0.8
            # ---- поддержка
            if kind & AS_MEDIC:
                a.d['medic_cd'] = a.d.get('medic_cd', 0.0) - dt
            if kind & AS_MEDIC and a.d['medic_cd'] <= 0.0:
                heal, rate, reach, *_ = _AG[AS_MEDIC]
                best = None
                bf = 1.0
                for q in self.plist:
                    if q.downed or q.dead or not q.online:
                        continue
                    if (q.x - a.x) ** 2 + (q.y - a.y) ** 2 > reach * reach:
                        continue
                    f_ = q.hp / q.max_hp
                    if f_ < bf:
                        bf = f_
                        best = q
                if best is not None:
                    a.d['medic_cd'] = 1.0 / rate
                    self.heal_player(best, heal * (2.0 if a.super else 1.0), o)
                    self.fx.append(('link', a.x, a.y, best.x, best.y, 1))
            if kind & AS_BUFFER:
                a.d['buffer_cd'] = a.d.get('buffer_cd', 0.0) - dt
            if kind & AS_BUFFER and a.d['buffer_cd'] <= 0.0:
                a.d['buffer_cd'] = 3.0
                reach = _AG[AS_BUFFER][2]
                for q in self.plist:
                    if q.downed or q.dead or not q.online:
                        continue
                    if (q.x - a.x) ** 2 + (q.y - a.y) ** 2 < reach * reach:
                        self.add_status(q, 'dmg_up', 0.12 * (2.0 if a.super else 1.0), 4.0, o)
                        self.add_status(q, 'rate_up', 0.08 * (2.0 if a.super else 1.0), 4.0, o)
                        self.fx.append(('link', a.x, a.y, q.x, q.y, 1))
            if kind & AS_BOMB and not (kind & (AS_ASSAULT | AS_HEAVY | AS_SNIPER | AS_SABOTAGE)) and a.tgt is None:
                # «камикадзе» без цели просто ждёт
                pass
            a.x += a.vx * dt
            a.y += a.vy * dt
            a.x, a.y = nav.resolve(a.x, a.y, a.r)

    def _agent_follow(self, a, target, offset, spd, stop):
        nav = self.nav
        tx = target.x + cos(a.ang) * offset
        ty = target.y + sin(a.ang) * offset
        if not nav.is_free(tx, ty, a.r):
            tx, ty = target.x, target.y
        if nav.los(a.x, a.y, tx, ty):
            self._agent_goto(a, tx, ty, spd, stop)
        else:
            self._agent_field(a, nav.follow_field(tx, ty), spd)

    def _agent_goto(self, a, tx, ty, spd, stop):
        dx = tx - a.x
        dy = ty - a.y
        d2 = dx * dx + dy * dy
        if d2 < stop * stop:
            a.vx *= 0.7
            a.vy *= 0.7
            return
        d = sqrt(d2)
        a.vx += (dx / d * spd - a.vx) * 0.35
        a.vy += (dy / d * spd - a.vy) * 0.35

    def _agent_field(self, a, f, spd):
        if f is None:
            return
        nav = self.nav
        c = nav.cell_at(a.x, a.y)
        n = f.next(c, nav)
        if n == c:
            a.vx *= 0.8
            a.vy *= 0.8
            return
        gw = nav.gw
        tx = (n % gw + 0.5) * CELL - a.x
        ty = (n // gw + 0.5) * CELL - a.y
        d = sqrt(tx * tx + ty * ty) or 1.0
        a.vx += (tx / d * spd - a.vx) * 0.35
        a.vy += (ty / d * spd - a.vy) * 0.35

    # ------------------------------------------------------------------ сооружения
    def spawn_struct(self, owner, kind, x, y, temp=0.0):
        s = Struct()
        s.id = self.nid
        self.nid += 1
        s.owner = owner
        s.kind = kind
        s.x, s.y = x, y
        s.r = ST_R[kind]
        m = owner.mods
        s.max_hp = s.hp = ST_HP[kind] * (1.0 + m.get('dp_hp', 0.0) / 100.0) * (0.5 if temp > 0.0 else 1.0)
        s.dmg = 12.0 * owner.s['dmg'] * (1.0 + m.get('dp_dmg', 0.0) / 100.0)
        s.rate = 2.5 * owner.s['rate'] * (1.0 + m.get('dp_rate', 0.0) / 100.0)
        s.rng = 420.0 * (1.0 + m.get('dp_range', 0.0) / 100.0)
        s.cd = 0.5
        s.cd2 = 1.0
        s.ang = 0.0
        s.temp = temp
        s.net = -1
        s.d = {'ctx': Ctx(owner, 'struct', unit=s)}
        self.structs.append(s)
        self.net_dirty = True
        if owner.hooks.get('unit_spawn'):
            self.evq.append(('unit_spawn', owner, None, s, 0, 0))
        return s

    def _struct_target(self, s, exclude=None, reach=1.0):
        if s.kind in (ST_SERVICE, ST_SHIELD, ST_INTERCEPT, ST_NODE, ST_WALL):
            return None
        rng = reach * s.rng * (2.0 if s.kind == ST_ARTY else 1.0)
        visible = None if s.kind == ST_ARTY else lambda e: self.nav.los(s.x, s.y, e.x, e.y)
        return self.nearest_enemy(s.x, s.y, rng, exclude=exclude, pred=visible)

    def step_structs(self):
        dt = DT
        for s in self.structs:
            if s.dead:
                continue
            if s.temp > 0.0:
                s.temp -= dt
                if s.temp <= 0.0:
                    s.dead = True
                    self.net_dirty = True
                    continue
            if s.d.get('shut'):
                continue
            if s.flash > 0.0:
                s.flash -= dt
            if s.cd > 0.0:
                s.cd -= dt
            if s.cd2 > 0.0:
                s.cd2 -= dt
            s.t -= dt
            k = s.kind
            if s.t <= 0.0:
                s.t = 0.3
                s.tgt = self._struct_target(s)
            t = s.tgt
            if t is not None and (t.fl & EF_DEAD):
                t = s.tgt = None
            if t is not None and k == ST_LASER and not self.nav.los(s.x, s.y, t.x, t.y):
                t = s.tgt = None
            ctx = s.d['ctx']
            dmg = s.dmg * (1.0 + 0.15 * s.lvl)
            if k == ST_TURRET:
                if t is not None and s.cd <= 0.0:
                    s.cd = 1.0 / s.rate
                    a = atan2(t.y - s.y, t.x - s.x)
                    s.ang = a
                    self.fire(P_BULLET, s.x + cos(a) * s.r, s.y + sin(a) * s.r, cos(a) * 720.0, sin(a) * 720.0,
                              dmg, ctx, life=0.85)
                    self._struct_fired(s, s.cd, 1.0)
            elif k == ST_ARTY:
                if t is not None and s.cd <= 0.0:
                    s.cd = 1.0 / max(0.05, s.rate * 0.16)
                    a = atan2(t.y - s.y, t.x - s.x)
                    s.ang = a
                    self.zone(Z_CIRCLE, t.x, t.y, 120.0, 0.9, dmg * 3.0, ALLY, src=ctx, kind=2, owner=s.owner)
                    self._struct_fired(s, s.cd, 2.0)
            elif k == ST_LASER:
                if t is not None and s.cd <= 0.0:
                    s.cd = 0.5 / max(0.1, s.rate)
                    s.ang = atan2(t.y - s.y, t.x - s.x)
                    self.beam(ALLY, s.x, s.y, t.x, t.y, 8.0, dmg * 5.0, ctx, kind=1, owner=s.owner, life=0.2, iv=0.1)
                    self._struct_fired(s, s.cd, 1.0)
            elif k == ST_SERVICE:
                if s.cd <= 0.0:
                    s.cd = 1.0
                    for q in self.plist:
                        if not q.downed and not q.dead and q.online and (q.x - s.x) ** 2 + (q.y - s.y) ** 2 < 230.0 ** 2:
                            self.heal_player(q, dmg * 0.8, s.owner)
                    for u in self.agents:
                        if not u.dead and u.hp < u.max_hp and (u.x - s.x) ** 2 + (u.y - s.y) ** 2 < 230.0 ** 2:
                            u.hp = min(u.max_hp, u.hp + u.max_hp * 0.1)
                    for u in self.structs:
                        if not u.dead and u is not s and u.hp < u.max_hp and (u.x - s.x) ** 2 + (u.y - s.y) ** 2 < 230.0 ** 2:
                            u.hp = min(u.max_hp, u.hp + u.max_hp * 0.05)
            elif k == ST_SHIELD:
                if s.cd <= 0.0:
                    s.cd = 2.0
                    for q in self.plist:
                        if not q.downed and not q.dead and q.online and (q.x - s.x) ** 2 + (q.y - s.y) ** 2 < 250.0 ** 2:
                            self.add_barrier(q, dmg * 1.5)
            elif k == ST_INTERCEPT:
                if s.cd <= 0.0:
                    s.cd = 0.5
                    self.clear_enemy_bullets(s.x, s.y, 200.0, ctx)
            elif k == ST_NODE:
                if s.cd <= 0.0:
                    s.cd = 3.0
                    power = 1.0 + s.owner.mods.get('dp_t_node', 0.0) / 100.0
                    applied = False
                    for q in self.plist:
                        if not q.downed and not q.dead and q.online and (q.x - s.x) ** 2 + (q.y - s.y) ** 2 < 300.0 ** 2:
                            self.add_status(q, 'dmg_up', 0.10 * power, 4.0, s.owner, set=True)
                            self.add_status(q, 'rate_up', 0.06 * power, 4.0, s.owner, set=True)
                            applied = True
                    if applied:
                        self.fx.append(('pulse', s.x, s.y, 300.0, 1))

    def _struct_fired(self, s, period, wear):
        """Отмечает цикл реального выстрела и начисляет износ механизма."""
        if s.owner.mods.get('dp_l_overdrive'):
            s.d['firing_until'] = self.time + period + 1.5 * DT
        wv = s.owner.mods.get('dp_wear', 0.0)
        if wv > 0.0:
            s.wear += wear * wv * 0.05
            if s.wear >= 1.0:
                cycles = int(s.wear)
                s.wear -= cycles
                s.hp -= s.max_hp * 0.02 * cycles
                if s.hp <= 0.0:
                    self.hurt_unit(s, 1.0, None)

    def rebuild_networks(self):
        """Инфраструктурная сеть: сооружения рядом образуют сеть (пересчёт только при изменениях)."""
        self.net_dirty = False
        st = [s for s in self.structs if not s.dead and s.temp <= 0.0 and s.owner.mods.get('dp_net', 0.0) > 0]
        for s in self.structs:
            s.net = -1
        self.nets = {}
        self.wall_structs = [s for s in self.structs if not s.dead and s.kind == ST_WALL]
        if not st:
            return
        n = len(st)
        parent = list(range(n))

        def find(i):
            while parent[i] != i:
                parent[i] = parent[parent[i]]
                i = parent[i]
            return i

        for i in range(n):
            a = st[i]
            for j in range(i + 1, n):
                b = st[j]
                if a.owner is b.owner and (a.x - b.x) ** 2 + (a.y - b.y) ** 2 < 280.0 ** 2:
                    ra = find(i)
                    rb = find(j)
                    if ra != rb:
                        parent[ra] = rb
        for i in range(n):
            r = find(i)
            st[i].net = st[i].id if r == i else st[r].id
            self.nets.setdefault(st[i].net, []).append(st[i])

    # ------------------------------------------------------------------ урон по союзным единицам
    def unit_armor(self, u):
        """Множитель получаемого урона единицей: сеть сооружений и бонусы владельца."""
        if type(u) is Struct:
            k = 1.0 + u.owner.mods.get('dp_armor', 0.0) / 100.0
            if u.d.get('shut'):
                k *= 2.0
            if u.net >= 0:
                k *= 1.0 + 0.08 * (len(self.nets.get(u.net, ())) - 1)
            return 1.0 / k
        return 1.0 / (1.0 + u.owner.mods.get('or_armor', 0.0) / 100.0)

    def clear_units(self):
        """Удаляет погибшие единицы (с вызовом обработчиков гибели — в hurt_unit)."""
        if any(u.dead for u in self.agents):
            self.agents = [u for u in self.agents if not u.dead]
        if any(u.dead for u in self.structs):
            self.structs = [u for u in self.structs if not u.dead]
            self.net_dirty = True
