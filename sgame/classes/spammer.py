# -*- coding: utf-8 -*-
"""Спамер — универсальный атакующий класс: частые слабые снаряды, магазин, Антиспам, рывок."""
from ..config import DT
from ..defs import (P_BULLET, P_HEAVY, P_SHARD, PF_ENEMY_BOUNCE, PF_EXPLODE, PF_PIERCE, PF_PUSH,
                    PF_SPLIT, PF_WALL_BOUNCE)
from ..util import ang_diff, atan2, cos, sin
from .base import ClassDef, cast, ctx, register_class, ring, volley_angles

SP_BASE_DMG = 10.0
SP_RATE = 8.0
SP_SPEED = 760.0
SP_LIFE = 0.9
SP_RELOAD = 1.5
AS_RANGE = 560.0
AS_ARC = 1.3            # полный угол конуса Антиспама, рад
AS_DMG = 150.0
DASH_SPEED = 760.0
DASH_TIME = 0.16
DASH_CD = 4.0
EF_DEAD = 8


class Spammer(ClassDef):
    id = 'spammer'
    name = 'Спамер'
    color = '#ef4444'
    desc = 'Универсальный атакующий класс: частые слабые снаряды, магазин, Антиспам и рывок.'
    role = 'Атака'
    base = dict(max_hp=100.0, armor=10.0, regen=0.5, speed=240.0, mag=40.0, charges=0.0, proj_count=1)
    keys = ('sp_pierce', 'sp_bounce', 'sp_wallb', 'sp_shard', 'sp_boom', 'sp_split', 'sp_burn', 'sp_shred',
            'sp_push', 'sp_spread', 'sp_ammo_kill', 'sp_last', 'sp_reload_blast', 'sp_as_cd', 'sp_as_dmg',
            'sp_as_arc', 'sp_as_range', 'sp_dash_cd', 'sp_dash_dmg', 'sp_inherit', 'sp_free', 'sp_xf', 'sp_streak',
            'sp_bullet_dmg', 'sp_size_dmg', 'sp_size_boom', 'sp_boom_area', 'sp_wall_boost', 'sp_bounce_boost',
            'sp_ammo_hit', 'sp_emergency', 'sp_thorns', 'sp_as_convert', 'sp_domino', 'sp_frenzy', 'sp_as_burn')
    cds = {'alt': 10.0, 'shift': DASH_CD, 'q': 0.0}

    def init(self, w, p):
        c = p.c
        c['ammo'] = int(p.s.get('mag', 40))
        c['reload_t'] = 0.0
        c['fcd'] = 0.0
        c['streak'] = 0.0
        c['idle'] = 0.0

    def recalc(self, w, p):
        c = p.c
        m = p.mods
        c['mag_max'] = max(1, int(p.s['mag']))
        c['dmg'] = SP_BASE_DMG * p.s['dmg'] * (1.0 + m['sp_bullet_dmg'] / 100.0)
        c['rate'] = SP_RATE * p.s['rate']
        c['spread'] = 0.035 * (1.0 + m['sp_spread'] / 100.0)
        c['speed'] = SP_SPEED * p.s['proj_speed']
        c['life'] = SP_LIFE * p.s['range']
        c['size'] = p.s['proj_size']
        c['reload'] = SP_RELOAD / p.s['reload']
        if c.get('ammo', 0) > c['mag_max']:
            c['ammo'] = c['mag_max']
        c['as_cd'] = self.cds['alt'] / (1.0 + m['sp_as_cd'] / 100.0)
        c['as_dmg'] = AS_DMG * p.s['dmg'] * (1.0 + m['sp_as_dmg'] / 100.0)
        c['as_arc'] = AS_ARC * (1.0 + m['sp_as_arc'] / 100.0)
        c['as_range'] = AS_RANGE * (1.0 + m['sp_as_range'] / 100.0)
        c['dash_cd'] = DASH_CD / (1.0 + m['sp_dash_cd'] / 100.0)
        c['burn'] = m['sp_burn']
        c['shred'] = min(1.0, m['sp_shred'] / 100.0)

    def tick(self, w, p, dt):
        c = p.c
        if c['fcd'] > 0.0:
            c['fcd'] -= dt
        if c['reload_t'] > 0.0:
            c['reload_t'] -= dt
            if c['reload_t'] <= 0.0:
                c['ammo'] = c['mag_max']
                if p.hooks.get('reloaded'):
                    w.emit('reloaded', p, None, 0, 0, 0)
        c['idle'] += dt
        if c['idle'] > 0.6:
            c['streak'] = 0.0

    # ---------------------------------------------------------------- ЛКМ
    def primary(self, w, p):
        c = p.c
        if c['reload_t'] > 0.0 or c['fcd'] > 0.0:
            return
        if c['ammo'] <= 0:
            self.start_reload(w, p)
            return
        m = p.mods
        rate = c['rate'] * (1.0 + 0.06 * c['streak'] * (1.0 if m['sp_streak'] else 0.0))
        c['fcd'] = max(DT, 1.0 / rate)          # не чаще одного залпа за тик
        c['idle'] = 0.0
        n = p.s['proj_count']
        used = min(n, c['ammo'])
        c['ammo'] -= used
        last = c['ammo'] == 0
        dmg = c['dmg']
        if last:
            dmg *= 1.0 + m['sp_last'] / 100.0
        if m['sp_size_dmg']:
            dmg *= c['size'] ** 2
        fl = 0
        props = {}
        pierce = int(m['sp_pierce'])
        if pierce > 0:
            fl |= PF_PIERCE
        if m['sp_wallb'] > 0:
            fl |= PF_WALL_BOUNCE
        if m['sp_bounce'] > 0:
            fl |= PF_ENEMY_BOUNCE
            props['br'] = 260.0
        if m['sp_boom'] > 0:
            fl |= PF_EXPLODE
            props['er'] = 60.0 * (1.0 + m['sp_boom'] / 100.0) * (c['size'] if m['sp_size_boom'] else 1.0)
            props['em'] = 0.6
        if m['sp_shard'] > 0:
            fl |= PF_SPLIT
            props['sn'] = int(m['sp_shard'])
            props['sk'] = P_SHARD
            props['when'] = 'hit'
        elif m['sp_split'] > 0:
            fl |= PF_SPLIT
            props['sn'] = int(m['sp_split'])
            props['sk'] = P_SHARD
            props['when'] = 'end'
        if m['sp_push'] > 0:
            fl |= PF_PUSH
            props['push'] = 120.0 * (1.0 + m['sp_push'] / 100.0)
        if m['sp_inherit']:
            props['inherit'] = True
        if m['sp_xf']:
            props['vol'] = {}
        sts = []
        if m['sp_burn'] > 0:
            sts.append(('burn', m['sp_burn'], 3.0))
        if c['shred'] > 0:
            sts.append(('shred', c['shred'], 4.0))
        if sts:
            props['status'] = tuple(sts)
        cx = ctx(w, p, 'primary')
        sp = c['speed']
        r = 5.0 * c['size']
        spread = c['spread']
        for da in volley_angles(used, 0.09):
            a = p.aim + da + w.rnd.uniform(-spread, spread)
            ca = cos(a)
            sa = sin(a)
            w.fire(P_BULLET, p.x + ca * 18.0, p.y + sa * 18.0, ca * sp, sa * sp, dmg, cx,
                   r=r, life=c['life'], fl=fl, pierce=pierce, d=props)
        c['streak'] += 1.0
        if p.hooks.get('attack'):
            w.emit('attack', p, cx, used, 0, 0)
        if m['sp_free'] > 0 and w.rnd.random() < m['sp_free'] / 100.0:
            c['ammo'] = min(c['mag_max'], c['ammo'] + used)
        if last:
            if m['sp_emergency'] > 0:
                self.emergency(w, p)
            self.start_reload(w, p)

    def start_reload(self, w, p):
        c = p.c
        if c['reload_t'] > 0.0 or c['ammo'] >= c['mag_max']:
            return
        c['reload_t'] = c['reload']
        w.fx.append(('reload', p.id))
        if p.hooks.get('reload'):
            w.emit('reload', p, None, 0, 0, 0)
        m = p.mods
        if m['sp_reload_blast'] > 0:
            cx = ctx(w, p, 'reload')
            for a in ring(14):
                w.fire(P_HEAVY, p.x, p.y, cos(a) * 520.0, sin(a) * 520.0, c['dmg'] * m['sp_reload_blast'], cx,
                       life=0.7)

    def reload(self, w, p):
        self.start_reload(w, p)

    def emergency(self, w, p):
        """Аварийный выброс: круговой залп при опустошении магазина."""
        c = p.c
        n = max(12, p.s['proj_count'] * 4)
        cx = ctx(w, p, 'emergency')
        for a in ring(n):
            w.fire(P_HEAVY, p.x, p.y, cos(a) * 620.0, sin(a) * 620.0, c['dmg'] * 2.0, cx, r=8.0, life=0.8,
                   fl=PF_PIERCE, pierce=2)

    # ---------------------------------------------------------------- ПКМ: Антиспам
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['as_cd']):
            return
        m = p.mods
        rng = c['as_range']
        half = c['as_arc'] * 0.5
        aim = p.aim
        dmg = c['as_dmg']
        cx = ctx(w, p, 'alt')
        out = w.qtake(1)
        w.hash.query(p.x + cos(aim) * rng * 0.5, p.y + sin(aim) * rng * 0.5, rng * 0.5 + 80.0, out)
        for e in out:
            if e.fl & EF_DEAD:
                continue
            dx = e.x - p.x
            dy = e.y - p.y
            d2 = dx * dx + dy * dy
            if d2 > (rng + e.r) ** 2:
                continue
            if d2 > 900.0 and abs(ang_diff(atan2(dy, dx), aim)) > half + 0.12:
                continue
            w.hurt_enemy(e, dmg, cx, e.x, e.y)
        w.qgive(1)
        if m['sp_as_convert']:
            def conv(b):
                w.fire(b.kind, b.x, b.y, -b.vx, -b.vy, c['dmg'] * 1.5, cx.child('asconv'), r=b.r, life=b.life)
        else:
            conv = None
        eb = w.eb
        n = 0
        r2 = (rng + 14.0) ** 2
        for i in range(len(eb) - 1, -1, -1):
            b = eb[i]
            dx = b.x - p.x
            dy = b.y - p.y
            d2 = dx * dx + dy * dy
            if d2 > r2:
                continue
            if d2 > 900.0 and abs(ang_diff(atan2(dy, dx), aim)) > half:
                continue
            if conv is not None:
                conv(b)
            w._despawn_eb(i, 3)
            n += 1
        if n and p.hooks.get('intercept'):
            w.emit('intercept', p, cx, p.x, p.y, n)
        w.fx.append(('as', p.id, int(rng), int(c['as_arc'] * 100)))

    # ---------------------------------------------------------------- Shift: рывок
    def shift(self, w, p):
        c = p.c
        if not cast(w, p, 'shift', c['dash_cd']):
            return
        inp = p.inp
        mx = inp['mx']
        my = inp['my']
        if mx or my:
            l = (mx * mx + my * my) ** 0.5
            dx = mx / l
            dy = my / l
        else:
            dx = cos(p.aim)
            dy = sin(p.aim)
        p.dash_t = DASH_TIME
        p.dash_vx = dx * DASH_SPEED
        p.dash_vy = dy * DASH_SPEED
        p.inv = max(p.inv, 0.25)
        if p.mods['sp_dash_dmg'] > 0:
            cx = ctx(w, p, 'shift')
            for a in ring(10, p.aim):
                w.fire(P_SHARD, p.x, p.y, cos(a) * 560.0, sin(a) * 560.0,
                       c['dmg'] * p.mods['sp_dash_dmg'], cx, life=0.5)

    def card_extra(self, w, p):
        c = p.c
        return (('Снарядов в магазине', c.get('mag_max', 0)), ('Перезарядка, с', c.get('reload', 0.0)),
                ('Разброс', c.get('spread', 0.0)))

    def hud(self, w, p):
        c = p.c
        rl = c.get('reload_t', 0.0)
        return (c.get('ammo', 0), c.get('mag_max', 0), 1.0 - rl / c['reload'] if rl > 0.0 else 0.0, 0.0)


register_class(Spammer())
