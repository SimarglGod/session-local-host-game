# -*- coding: utf-8 -*-
"""Боевые операции: урон, гибель, взрывы, лечение, статусы, очередь боевых событий.

Все производные эффекты (хуки улучшений и талантов) проходят через очередь событий
с бюджетом на тик — это исключает бесконтрольную рекурсию и зависания при цепных реакциях.
"""
from collections import deque

from .config import ARMOR_K, DOWN_TIME, MAX_CHAIN_DEPTH, MAX_EVENTS_PER_TICK, REVIVE_INV
from .defs import (CF_DOT, CF_NOLIFESTEAL, CF_NOKILLPROC, CF_NOSTAT, EF_BOSS, EF_DEAD, EF_ELITE, EF_NOKNOCK,
                   EF_SUMMONED, STATUS)
from .entities import Ctx, Player
from .util import num

NEUTRAL = Ctx(None, 'none')
FX_CAP = 400
_UNIT_ORIGINS = ('agent', 'struct', 'drone', 'auto', 'orbit', 'turret')


def _cc_res(ent, kind):
    """Сопротивление контролю: 0 — полностью подвержен, 0.9 — почти не подвержен."""
    if type(ent) is Player:
        return ent.s.get('cc_res', 0.0)
    d = getattr(ent, 'def_', None)
    if d is not None and kind in ('stun', 'root', 'hypno', 'suppress', 'paral'):
        return d.cc_res
    return 0.0


class CombatMixin:
    # ------------------------------------------------------------------ события
    def emit(self, et, owner, ctx, a=None, b=None, c=None):
        """Ставит событие в очередь. owner — игрок, чьи хуки сработают (или None)."""
        self.evq.append((et, owner, ctx, a, b, c))

    def drain_events(self):
        q = self.evq
        n = 0
        lim = MAX_EVENTS_PER_TICK
        ghooks = self.ghooks
        while q and n < lim:
            et, owner, ctx, a, b, c = q.popleft()
            n += 1
            if owner is not None:
                hs = owner.hooks.get(et)
                if hs:
                    for h in hs:
                        h(self, owner, ctx, a, b, c)
            g = ghooks.get(et)
            if g:
                for h in g:
                    h(self, ctx, a, b, c)
        self.ev_left = len(q)
        return n

    # ------------------------------------------------------------------ статусы
    def add_status(self, ent, kind, power, dur, src=None, stacks=1, set=False):
        """Накладывает статус. power — мощность одного наложения.
        set=True — задать мощность (для обновляемых эффектов), иначе прибавить к текущей."""
        if ent.dead if type(ent) is not Player else (ent.dead or ent.downed):
            return False
        sd = STATUS[kind]
        typ = sd[0]
        if src is not None and type(src) is Player:
            if typ in ('debuff', 'cc', 'dot'):
                power *= src.s.get('debuff', 1.0)
            elif typ == 'buff':
                power *= src.s.get('buff', 1.0)
        if typ == 'cc':
            dur *= 1.0 - _cc_res(ent, kind)
            if dur < 0.15:
                return False
        st = ent.st
        if st is None:
            st = ent.st = {}
        now = self.time
        cur = st.get(kind)
        if cur is None:
            st[kind] = [power * stacks, now + dur, stacks, src, Ctx(src, 'dot', 0, 0, CF_DOT) if typ == 'dot' else None]
            if typ in ('buff', 'debuff') and type(ent) is Player:
                ent.dirty = True
            if type(ent) is not Player and getattr(ent, 'def_', None) is not None and ent not in self.st_enemies:
                self.st_enemies.append(ent)
            if src is not None and type(src) is Player:
                hs = src.hooks.get('status')
                if hs:
                    self.evq.append(('status', src, None, ent, kind, 0))
            return True
        cap = sd[2]
        p = power * stacks if set else cur[0] + power * stacks
        if cap is not None and p > cap:
            p = cap
        cur[0] = p
        if not set:
            cur[2] = min(sd[1], cur[2] + stacks)
        if now + dur > cur[1]:
            cur[1] = now + dur
        if src is not None:
            cur[3] = src
        if typ in ('buff', 'debuff') and type(ent) is Player:
            ent.dirty = True
        return True

    def clear_status(self, ent, kind):
        st = ent.st
        if st and kind in st:
            del st[kind]
            if type(ent) is Player:
                ent.dirty = True
            return True
        return False

    def cleanse(self, ent):
        """Снимает все отрицательные эффекты и контроль."""
        st = ent.st
        if not st:
            return 0
        n = 0
        for k in list(st):
            if STATUS[k][0] != 'buff':
                del st[k]
                n += 1
        if type(ent) is Player:
            ent.dirty = True
        return n

    def has_status(self, ent, kind):
        st = ent.st
        return st is not None and kind in st

    # ------------------------------------------------------------------ урон по противникам
    def hurt_enemy(self, e, dmg, ctx, x=0.0, y=0.0):
        """Наносит урон противнику. Возвращает фактический урон по здоровью."""
        if e.fl & EF_DEAD or dmg <= 0.0:
            return 0.0
        if ctx is None:
            ctx = NEUTRAL
        if dmg > 1e300:
            dmg = num(dmg)
        src = ctx.src
        if type(src) is Player:
            k = src.s.get('dmg_elite', 0.0) if (e.fl & (EF_BOSS | EF_ELITE)) else src.s.get('dmg_norm', 0.0)
            if k:
                dmg *= 1.0 + k
        oh = e.def_.on_hit
        if oh is not None:
            dmg = oh(self, e, dmg, ctx)
            if dmg <= 0.0:
                return 0.0
        st = e.st
        if st:
            v = st.get('vuln')
            if v:
                dmg *= 1.0 + v[0]
            rs = st.get('resist')
            if rs:
                dmg *= 1.0 - rs[0]
            a = st.get('amp')
            if a:
                dmg *= 1.0 + a[0]
            ad = st.get('armor_down')
            au = st.get('armor_up')
            sh = st.get('shred')
            ar = e.armor - (ad[0] if ad else 0.0) + (au[0] if au else 0.0)
            if sh:
                ar *= 1.0 - sh[0]
            if ar > -80.0:
                dmg *= ARMOR_K / (ARMOR_K + ar)
            else:
                dmg *= 5.0
        elif e.armor > 0.0:
            dmg *= ARMOR_K / (ARMOR_K + e.armor)
        sh = e.shield
        if sh > 0.0:
            if sh >= dmg:
                e.shield = sh - dmg
                e.flash = 0.05
                return 0.0
            e.shield = 0.0
            dmg -= sh
        real = dmg if dmg < e.hp else e.hp
        e.hp -= dmg
        e.flash = 0.08
        src = ctx.src
        if type(src) is Player:
            if not (ctx.fl & CF_NOSTAT):
                src.dmg += real
                if ctx.origin in _UNIT_ORIGINS:
                    src.unit_dmg += real
            if src.s.get('lifesteal', 0.0) > 0.0 and not (ctx.fl & CF_NOLIFESTEAL):
                self.heal_player(src, real * src.s['lifesteal'], src)
            if len(self.fx) < FX_CAP:
                self.fx.append(('hit', x if x else e.x, y if y else e.y, real, src.id))
            if src.hooks.get('hit'):
                self.evq.append(('hit', src, ctx, e, real, 0))
        if e.hp <= 0.0:
            self.kill_enemy(e, ctx)
        return real

    def kill_enemy(self, e, ctx):
        if e.fl & EF_DEAD:
            return
        e.fl |= EF_DEAD
        e.dead = True
        e.hp = 0.0
        self.dead_count += 1
        if ctx is None:
            ctx = NEUTRAL
        src = ctx.src
        player = src if type(src) is Player else None
        if player is not None:
            player.kills += 1
        boss = e.fl & EF_BOSS
        summoned = e.fl & EF_SUMMONED
        if not summoned:
            self.on_enemy_killed(e, player)
        if len(self.fx) < FX_CAP:
            self.fx.append(('kill', e.x, e.y, e.type, 1 if boss else 0))
        if player is not None and not (ctx.fl & CF_NOKILLPROC) and ctx.depth <= MAX_CHAIN_DEPTH and player.hooks.get('kill'):
            pr = ctx.proj
            info = (pr.kind, pr.dmg, pr.fl, pr.r, pr.pierce) if pr is not None else None
            self.evq.append(('kill', player, ctx, e, info, 0))
        od = e.def_.on_death
        if od is not None:
            od(self, e, ctx)
        if boss:
            self.cancel_boss_telegraphs(e)
        if boss and not summoned:
            self.on_boss_dead(e, ctx)

    def explode(self, x, y, r, dmg, ctx, kind=0, hit_players=0.0):
        """Взрыв по противникам в радиусе r. hit_players > 0 — урон по игрокам (для вражеских взрывов)."""
        if ctx is None:
            ctx = NEUTRAL
        if ctx.depth > MAX_CHAIN_DEPTH:
            return 0
        if len(self.fx) < FX_CAP:
            self.fx.append(('boom', x, y, r, kind))
        out = self.qtake(1)
        self.hash.query(x, y, r + 80.0, out)
        n = 0
        for e in out:
            if e.fl & EF_DEAD:
                continue
            dx = e.x - x
            dy = e.y - y
            q = r + e.r
            if dx * dx + dy * dy < q * q:
                self.hurt_enemy(e, dmg, ctx, e.x, e.y)
                n += 1
        if hit_players > 0.0:
            for p in self.plist:
                dx = p.x - x
                dy = p.y - y
                q = r + p.r
                if dx * dx + dy * dy < q * q:
                    self.hurt_player(p, hit_players, ctx)
        src = ctx.src
        if type(src) is Player and src.hooks.get('explode'):
            self.evq.append(('explode', src, ctx, x, y, r))
        self.qgive(1)
        return n

    def clear_enemy_bullets(self, x, y, r, ctx=None, convert=None):
        """Уничтожает вражеские снаряды в радиусе. Возвращает их число.
        convert(kind, bx, by, bvx, bvy) — callback для преобразования в союзные."""
        n = 0
        eb = self.eb
        r2 = r * r
        for i in range(len(eb) - 1, -1, -1):
            b = eb[i]
            dx = b.x - x
            dy = b.y - y
            if dx * dx + dy * dy < r2:
                if convert is not None:
                    convert(b)
                self._despawn_eb(i, 3)
                n += 1
        if n and ctx is not None and type(ctx.src) is Player:
            src = ctx.src
            if src.hooks.get('intercept'):
                self.evq.append(('intercept', src, ctx, x, y, n))
        return n

    # ------------------------------------------------------------------ урон по игрокам и союзникам
    def hurt_player(self, p, dmg, ctx=None, kind=0):
        if p.downed or p.dead or not p.online or p.inv > 0.0:
            return 0.0
        st = p.st
        if st and 'invuln' in st:
            return 0.0
        if dmg > 1e300:
            dmg = num(dmg)
        if dmg <= 0.0:
            return 0.0
        if st:
            v = st.get('vuln')
            if v:
                dmg *= 1.0 + v[0]
        ar = p.s['armor']
        if ar < -80.0:
            ar = -80.0
        dmg *= ARMOR_K / (ARMOR_K + ar)
        if self.player_dmg_mul != 1.0:
            dmg *= self.player_dmg_mul
        if p.barrier > 0.0:
            if p.barrier >= dmg:
                p.barrier -= dmg
                return 0.0
            dmg -= p.barrier
            p.barrier = 0.0
        if dmg <= 0.0:
            return 0.0
        p.hp -= dmg
        p.dmg_taken += dmg
        p.last_hurt = self.time
        if len(self.fx) < FX_CAP:
            self.fx.append(('hurt', p.id, dmg, kind))
        if p.hooks.get('hurt'):
            self.evq.append(('hurt', p, ctx, dmg, 0, 0))
        if p.hp <= 0.0:
            self._lethal(p, ctx, dmg)
        return dmg

    def _lethal(self, p, ctx, dmg):
        hs = p.hooks.get('lethal')
        if hs:
            for h in hs:
                if h(self, p, ctx, dmg):
                    return
        self.down_player(p, ctx)

    def down_player(self, p, ctx=None):
        if p.downed or p.dead:
            return
        p.downed = True
        p.hp = 0.0
        p.barrier = 0.0
        p.bleed = DOWN_TIME
        p.rev = 0.0
        p.reviver = None
        p.downs += 1
        p.dash_t = 0.0
        self.fx.append(('down', p.id))
        if p.hooks.get('down'):
            self.evq.append(('down', p, ctx, 0, 0, 0))
        self.check_defeat()

    def revive_player(self, p, frac, by=None):
        p.downed = False
        p.dead = False
        p.hp = max(1.0, p.max_hp * frac)
        p.inv = REVIVE_INV
        p.rev = 0.0
        p.bleed = 0.0
        p.rev_tick = -1
        p.reviver = None
        p.vx = p.vy = p.kvx = p.kvy = 0.0
        p.st.clear()
        p.dirty = True
        self.fx.append(('revive', p.id))
        if by is not None and by.hooks.get('revive'):
            self.evq.append(('revive', by, None, p, 0, 0))

    def check_defeat(self):
        """Поражение: все игроки пали и спасти некому, либо уничтожен разработчик."""
        if self.phase in ('victory', 'defeat', 'lobby'):
            return
        alive = 0
        for p in self.plist:
            if p.online and not p.downed and not p.dead:
                alive += 1
        if alive == 0:
            self.defeat('all_down')

    def heal_player(self, p, amount, src=None, ctx=None):
        """Лечение игрока. Возвращает (восстановлено, избыток)."""
        if p.downed or p.dead or not p.online or amount <= 0.0:
            return 0.0, 0.0
        amount *= p.s.get('heal', 1.0)
        room = p.max_hp - p.hp
        if amount <= room:
            p.hp += amount
            real = amount
            over = 0.0
        else:
            real = room if room > 0.0 else 0.0
            p.hp = p.max_hp
            over = amount - real
        if src is not None and type(src) is Player:
            src.heal += real
            if src.hooks.get('heal'):
                self.evq.append(('heal', src, ctx, p, real, over))
        if p.hooks.get('healed'):
            self.evq.append(('healed', p, None, real, over, 0))
        return real, over

    def add_barrier(self, p, amount):
        """Защитный барьер поверх здоровья (прочность масштабируется характеристикой)."""
        if p.downed or p.dead:
            return 0.0
        amount *= p.s.get('barrier', 1.0)
        p.barrier += amount
        return amount

    def hurt_unit(self, u, dmg, ctx=None):
        """Урон по агенту или сооружению."""
        if u.dead or dmg <= 0.0:
            return 0.0
        dmg *= self.unit_armor(u)
        u.hp -= dmg
        u.flash = 0.08
        if u.hp <= 0.0:
            u.dead = True
            u.hp = 0.0
            owner = u.owner
            self.fx.append(('unit_die', u.x, u.y, 0 if type(u).__name__ == 'Agent' else 1))
            if owner is not None and owner.hooks.get('unit_die'):
                self.evq.append(('unit_die', owner, ctx, u, 0, 0))
            od = u.d.get('on_death') if u.d else None
            if od is not None:
                od(self, u, ctx)
        return dmg

    def clear_ally_bullets(self, x, y, r):
        """Уничтожает союзные снаряды в радиусе (Фильтр и подобные эффекты). Возвращает их число."""
        n = 0
        pb = self.pb
        r2 = r * r
        for i in range(len(pb) - 1, -1, -1):
            b = pb[i]
            dx = b.x - x
            dy = b.y - y
            if dx * dx + dy * dy < r2:
                self._despawn_pb(i, 3)
                n += 1
        return n

    def pull_player(self, p, x, y, force):
        """Притягивает игрока к точке (Сингулярность и подобные эффекты)."""
        if p.downed or p.dead:
            return
        dx = x - p.x
        dy = y - p.y
        d2 = dx * dx + dy * dy
        if d2 < 400.0 or d2 < 1e-9:
            return
        d = d2 ** 0.5
        p.kvx += dx / d * force
        p.kvy += dy / d * force

    def reflect_bullets(self, x, y, r, ctx, mul=1.0):
        """Отражает вражеские снаряды в радиусе: они становятся союзными."""
        n = 0
        eb = self.eb
        r2 = r * r
        for i in range(len(eb) - 1, -1, -1):
            b = eb[i]
            dx = b.x - x
            dy = b.y - y
            if dx * dx + dy * dy < r2:
                self.fire(b.kind, b.x, b.y, -b.vx * mul, -b.vy * mul, b.dmg * mul, ctx.child('reflect'),
                          r=b.r, life=b.life, fl=0)
                self._despawn_eb(i, 4)
                n += 1
        return n

    def hurt_dev(self, d, dmg, ctx=None):
        """Урон по защищаемому объекту. Обычное лечение игроков сюда не попадает."""
        if type(d).__name__ != 'Dev':
            # загипнотизированный противник атакует другого противника
            return self.hurt_enemy(d, dmg, ctx, getattr(d, 'x', 0.0), getattr(d, 'y', 0.0))
        if d.dead or dmg <= 0.0:
            return 0.0
        if d.shield > 0.0:
            if d.shield >= dmg:
                d.shield -= dmg
                d.flash = 0.08
                return 0.0
            dmg -= d.shield
            d.shield = 0.0
        d.hp -= dmg
        d.flash = 0.12
        d.hit_t = self.time
        if d.kind == 'dev':
            for p in self.plist:
                if p.mods['dev_syn']:
                    p.dirty = True
        if self.time - self.dev_dirty_t > 0.5:
            self.dev_dirty_t = self.time
            for p in self.plist:
                p.dirty = True
        if len(self.fx) < FX_CAP:
            self.fx.append(('dev_hit', d.id, dmg))
        if d.hp <= 0.0:
            d.hp = 0.0
            d.dead = True
            if d.kind == 'dev':
                self.defeat('dev')
            else:
                self.fx.append(('ann', d.name + ' уничтожен'))
                self.on_aux_destroyed(d)
        return dmg

    # ------------------------------------------------------------------ перемещение
    def knock(self, e, dx, dy, force):
        """Отталкивание противника (единичный вектор dx,dy)."""
        if e.fl & (EF_DEAD | EF_NOKNOCK | EF_BOSS):
            if e.fl & EF_BOSS:
                force *= 0.12
            else:
                return
        d2 = dx * dx + dy * dy
        if d2 < 1e-9:
            return
        d = d2 ** 0.5
        e.kbx += dx / d * force
        e.kby += dy / d * force

    def pull(self, e, x, y, force, stop=24.0):
        """Притяжение противника к точке."""
        if e.fl & (EF_DEAD | EF_NOKNOCK):
            return
        dx = x - e.x
        dy = y - e.y
        d2 = dx * dx + dy * dy
        if d2 < stop * stop or d2 < 1e-9:
            return
        d = d2 ** 0.5
        k = 1.0 if not (e.fl & EF_BOSS) else 0.25
        e.kbx += dx / d * force * k
        e.kby += dy / d * force * k
