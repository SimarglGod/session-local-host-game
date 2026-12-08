# -*- coding: utf-8 -*-
"""Компилятор — атакующий класс с наивысшим одиночным DPS.

Базовые способности:
  * ЛКМ — непрерывный энергетический луч с короткой подготовкой. Пока луч работает,
    Компилятор заметно медленнее перемещается (p.move_mul) и медленнее поворачивает
    луч (собственный угол c['aim'] с ограничением скорости поворота: ядро не умеет
    ограничивать поворот, поэтому угол луча считается здесь). Прекращение стрельбы
    сбрасывает подготовку. По умолчанию луч останавливается на первом противнике
    или стене (конец отрезка — через w.nav.raycast и перебор противников в хеше).
    Магазина и перегрева нет.
  * ПКМ «Полная компиляция» — гигантский пробивающий лазер чрезвычайной мощности;
    во время применения Компилятор практически неподвижен и медленно поворачивается.
  * Shift «Снятие ограничений» — временно снимает штрафы движения и поворота,
    не прерывая атаку.

Лучи строятся как цепочка сегментов: основной сегмент → отражения от стен →
преломления при попадании → дополнительные параллельные лучи. Число сегментов
на один тик ограничено (CP_MAX_SEG), поэтому обработка конечна на каждом шаге
симуляции. Каждый сегмент — обычный луч ядра (w.beam), урон идёт раз в c['iv'].
"""
from ..config import DT
from ..defs import ALLY, EF_DEAD, pk
from ..hazards import BF_CASCADE, BF_TRACED, area_damage, seg_dist2
from ..util import atan2, cos, sin, sqrt, turn_toward
from .base import ClassDef, cast, ctx, register_class

# ---------------------------------------------------------------------- виды лучей
P_CP_BEAM = pk('cpbeam', 7, 'bolt', '#ff9a3c')
P_CP_BIG = pk('cpbigbeam', 13, 'bolt', '#ffd08a')
P_CP_PRISM = pk('cpprism', 8, 'bolt', '#ff8b74')
P_CP_RECUR = pk('cprecur', 8, 'bolt', '#ffe8ad')
P_CP_CASCADE = pk('cpcascade', 10, 'bolt', '#ffcf9c')
P_CP_KINETIC = pk('cpkinetic', 9, 'bolt', '#ffd769')

# ---------------------------------------------------------------------- числа класса
CP_PREP = 0.45           # базовое время подготовки луча, с
CP_DPS = 220.0           # базовый урон луча в секунду (при уроне 1.0 и частоте 1.0)
CP_HZ = 8.0              # базовая частота нанесения урона, Гц
CP_WIDTH = 16.0          # базовая ширина луча, px
CP_RANGE = 760.0         # базовая дальность луча, px
CP_TURN = 3.2            # базовая скорость поворота луча при стрельбе, рад/с
CP_TURN_IDLE = 14.0      # скорость поворота луча без стрельбы, рад/с
CP_TURN_SHIFT = 7.0      # скорость поворота при «Снятии ограничений», рад/с
CP_MOVE = 0.34           # множитель скорости передвижения при стрельбе
CP_ENERGY_RATE = 0.55    # накопление энергии, единиц в секунду
CP_ENERGY_CAP = 1.0      # потолок накопленной энергии (без таланта «Бесконечная компиляция»)
CP_ENERGY_DECAY = 0.6    # скорость спада накопленной энергии, единиц в секунду
CP_ALT_CD = 12.0         # перезарядка «Полной компиляции», с
CP_ALT_DUR = 1.4         # длительность «Полной компиляции», с
CP_ALT_DPS = 7.0         # во сколько раз «Полная компиляция» мощнее обычного луча
CP_ALT_WIDTH = 58.0      # ширина «Полной компиляции», px
CP_ALT_RANGE = 1700.0    # дальность «Полной компиляции», px
CP_ALT_TURN = 0.9        # скорость поворота во время «Полной компиляции», рад/с
CP_ALT_MOVE = 0.06       # множитель скорости во время «Полной компиляции»
CP_SHIFT_CD = 10.0       # перезарядка «Снятия ограничений», с
CP_SHIFT_DUR = 4.0       # длительность «Снятия ограничений», с
CP_REFLECT_PWR = 0.8     # доля мощности отражённого сегмента
CP_REFRACT_PWR = 0.5     # доля мощности преломлённого сегмента
CP_EXTRA_PWR = 0.7       # доля мощности дополнительного параллельного луча
CP_EXPLODE_TIME = 1.6    # время воздействия до теплового взрыва, с
CP_EXPLODE_R = 70.0      # радиус теплового взрыва, px
CP_EXPLODE_DMG = 60.0    # базовый урон теплового взрыва
CP_HEAT_R = 34.0         # базовый радиус тепловой зоны, px
CP_HEAT_DMG = 12.0       # базовый урон тепловой зоны за тик
CP_HEAT_LIFE = 2.0       # время жизни тепловой зоны, с
CP_HEAT_IV = 0.5         # период срабатывания тепловой зоны, с
CP_RESIDUE_LIFE = 1.2    # время жизни остаточного луча, с
CP_CASCADE_N = 3         # число лучей при каскадной компиляции
CP_CASCADE_LIFE = 0.55   # время жизни каскадного луча, с
CP_CROSS_R = 46.0        # радиус усиления в точке пересечения лучей, px
CP_STAT_IV = 0.25        # период наложения статусов на цель, с
CP_BULLET_IV = 0.1       # период уничтожения вражеских снарядов лучом, с
CP_HEAT_IV_TIMER = 0.3   # период создания тепловых зон, с
CP_CROSS_IV = 0.25       # период проверки пересечений лучей, с
CP_PENETRATE = 40.0      # предел снижения брони («Абсолютное проникновение»)


def _hit_key(it):
    return it[0]


def _seg_cross(ax, ay, bx, by, cx, cy, dx, dy):
    """Точка пересечения двух отрезков или None."""
    rx = bx - ax
    ry = by - ay
    sx = dx - cx
    sy = dy - cy
    den = rx * sy - ry * sx
    if abs(den) < 1e-9:
        return None
    qx = cx - ax
    qy = cy - ay
    t = (qx * sy - qy * sx) / den
    if t < 0.0 or t > 1.0:
        return None
    u = (qx * ry - qy * rx) / den
    if u < 0.0 or u > 1.0:
        return None
    return (ax + rx * t, ay + ry * t)


def _seg_overlap(a, b):
    """Середина участка наложения двух почти сонаправленных отрезков или None."""
    dax = a['x1'] - a['ox']
    day = a['y1'] - a['oy']
    la = dax * dax + day * day
    if la < 1e-6:
        return None
    la = la ** 0.5
    ux = dax / la
    uy = day / la
    ox = b['ox'] - a['ox']
    oy = b['oy'] - a['oy']
    ex = b['x1'] - a['ox']
    ey = b['y1'] - a['oy']
    if max(abs(ox * uy - oy * ux), abs(ex * uy - ey * ux)) > 10.0:
        return None                      # не сонаправлены
    t0 = ox * ux + oy * uy
    t1 = ex * ux + ey * uy
    lo = max(0.0, min(t0, t1))
    hi = min(la, max(t0, t1))
    if hi - lo < 8.0:
        return None
    mid = (lo + hi) * 0.5
    return (a['ox'] + ux * mid, a['oy'] + uy * mid)


def _thermal_pulse(w, area):
    layers = area.d['layers']
    layers[:] = [(expiry, power) for expiry, power in layers if expiry > w.time]
    area.power = sum(power for _, power in layers)
    if area.power > 0.0:
        area_damage(w, area)


class Compiler(ClassDef):
    id = 'compiler'
    name = 'Компилятор'
    color = '#f97316'
    desc = ('Атакующий класс с наивысшим одиночным DPS: непрерывный энергетический луч с подготовкой, '
            '«Полная компиляция» и «Снятие ограничений».')
    role = 'Атака'
    base = dict(max_hp=110.0, armor=14.0, regen=0.5, speed=210.0, mag=0.0, charges=0.0, proj_count=1)
    keys = ('cp_dmg', 'cp_hz', 'cp_range', 'cp_width', 'cp_prep', 'cp_turn', 'cp_move', 'cp_pierce',
            'cp_refract', 'cp_reflect', 'cp_extra', 'cp_heat', 'cp_heat_r', 'cp_energy', 'cp_store',
            'cp_shred', 'cp_vuln', 'cp_burn', 'cp_boom', 'cp_intercept', 'cp_residue', 'cp_kinetic',
            'cp_alt_dmg', 'cp_alt_dur', 'cp_alt_cd', 'cp_alt_width', 'cp_shift_cd', 'cp_shift_dur',
            'cp_pierce_all', 'cp_infinite', 'cp_decompose', 'cp_crit_temp', 'cp_penetrate', 'cp_saved',
            'cp_recursive', 'cp_mirror', 'cp_cascade', 'cp_supercond', 'cp_thermal', 'cp_nolimit',
            'cp_kinetic_t', 'cp_feedback', 'cp_continuous', 'cp_optimize')
    cds = {'alt': CP_ALT_CD, 'shift': CP_SHIFT_CD, 'q': 0.0}

    # ------------------------------------------------------------------ состояние
    def init(self, w, p):
        c = p.c
        c['prep'] = 0.0
        c['active'] = False
        c['fire_t'] = 0.0
        c['energy'] = 0.0
        c['energy_floor'] = 0.0
        c['aim'] = p.aim
        c['alt_t'] = 0.0
        c['shift_t'] = 0.0
        c['segs'] = []
        c['beams'] = []
        c['expo'] = {}
        c['motion_origin'] = None
        c['kin'] = 1.0
        c['t_int'] = 0.0
        c['t_heat'] = 0.0
        c['t_cross'] = 0.0
        c['_q'] = []
        c['_seen'] = set()
        # старые лучи этого игрока (после смены класса или сброса забега)
        for b in list(w.beams):
            if b.owner is p:
                w.beams.remove(b)
        p.hooks.setdefault('bhit', []).append(self._on_bhit)
        p.hooks.setdefault('kill', []).append(self._on_kill)

    # ------------------------------------------------------------------ пересчёт
    def recalc(self, w, p):
        c = p.c
        m = p.mods
        s = p.s
        c['prep_time'] = CP_PREP / max(0.05, 1.0 + m['cp_prep'] / 100.0)
        c['dps'] = CP_DPS * s['dmg'] * s['rate'] * (1.0 + m['cp_dmg'] / 100.0)
        c['hz'] = max(0.5, CP_HZ * s['rate'] * (1.0 + m['cp_hz'] / 100.0))
        c['iv'] = 1.0 / c['hz']
        c['range'] = CP_RANGE * (1.0 + m['cp_range'] / 100.0)
        c['width'] = CP_WIDTH * (1.0 + m['cp_width'] / 100.0)
        c['turn'] = max(0.25, CP_TURN * (1.0 + m['cp_turn'] / 100.0))
        c['move'] = min(1.0, max(0.05, CP_MOVE * (1.0 + m['cp_move'] / 100.0)))
        c['pierce'] = 999 if m['cp_pierce_all'] else int(m['cp_pierce'])
        # «Зеркальный мир» и «Рекурсивное преломление» открывают базовую оптику, если её нет
        c['reflect'] = int(m['cp_reflect']) + (1 if (m['cp_mirror'] and not m['cp_reflect']) else 0)
        c['extra'] = int(m['cp_extra'])
        c['refract'] = int(m['cp_refract']) + (1 if (m['cp_recursive'] and not m['cp_refract']) else 0)
        c['heat'] = m['cp_heat']
        c['energy_rate'] = CP_ENERGY_RATE * (1.0 + m['cp_energy'] / 100.0)
        c['store'] = min(1.0, m['cp_store'] / 100.0)
        c['shred'] = min(0.75, m['cp_shred'] / 100.0)
        c['vuln'] = min(1.5, m['cp_vuln'] / 100.0)
        c['burn'] = m['cp_burn']
        c['boom'] = 1.0 + m['cp_boom'] / 100.0
        c['intercept'] = m['cp_intercept']
        if m['cp_feedback'] and c['intercept'] <= 0.0:
            # «Энергетическая обратная связь» открывает гашение снарядов, иначе талант не работает
            c['intercept'] = 12.0
        c['residue'] = int(m['cp_residue'])
        c['kinetic'] = m['cp_kinetic'] / 100.0
        c['alt_cd'] = CP_ALT_CD / max(0.15, 1.0 + m['cp_alt_cd'] / 100.0)
        c['alt_dur'] = CP_ALT_DUR * (1.0 + m['cp_alt_dur'] / 100.0)
        c['alt_dmg'] = CP_ALT_DPS * (1.0 + m['cp_alt_dmg'] / 100.0)
        c['alt_width'] = CP_ALT_WIDTH * (1.0 + m['cp_alt_width'] / 100.0)
        c['alt_range'] = CP_ALT_RANGE
        c['shift_cd'] = CP_SHIFT_CD / max(0.15, 1.0 + m['cp_shift_cd'] / 100.0)
        c['shift_dur'] = CP_SHIFT_DUR * (1.0 + m['cp_shift_dur'] / 100.0)
        # «Абсолютная оптимизация»: ускорение подготовки усиливает мощность
        prep_f = CP_PREP / c['prep_time']
        c['opt'] = 1.0 + (0.3 * (prep_f - 1.0) if m['cp_optimize'] else 0.0)
        c['kinetic'] += 0.15 if m['cp_kinetic_t'] else 0.0
        c['power'] = (1.0 + c.get('energy', 0.0)) * c['opt'] * c.get('kin', 1.0)

    # ------------------------------------------------------------------ тик
    def tick(self, w, p, dt):
        c = p.c
        m = p.mods
        previous = c['motion_origin']
        c['motion_origin'] = (p.x, p.y)
        if c['kinetic'] > 0.0 and previous is not None and (p.inp['mx'] or p.inp['my']):
            dist = sqrt((p.x - previous[0]) ** 2 + (p.y - previous[1]) ** 2)
            speed = min(p.s['speed'], dist / dt)
            c['kin'] = 1.0 + c['kinetic'] * 10.0 * speed / self.base['speed']
        else:
            c['kin'] = 1.0
        self._clean(w, p, dt)
        # --- таймеры способностей
        if c['alt_t'] > 0.0:
            c['alt_t'] -= dt
            if c['alt_t'] <= 0.0:
                c['alt_t'] = 0.0
        if c['shift_t'] > 0.0:
            c['shift_t'] = max(0.0, c['shift_t'] - dt)
        firing = bool(p.inp['fire'])
        alt = c['alt_t'] > 0.0
        # --- направление луча (ограничение скорости поворота)
        if alt:
            turn = CP_ALT_TURN * (1.0 + m['cp_turn'] / 200.0)
        elif firing:
            turn = CP_TURN_IDLE if m['cp_nolimit'] else c['turn']
        else:
            turn = CP_TURN_IDLE
        if c['shift_t'] > 0.0 and not alt:
            turn = max(turn, CP_TURN_SHIFT)
        c['aim'] = turn_toward(c['aim'], p.aim, turn * dt)
        if firing and m['cp_nolimit'] and not alt:
            c['aim'] = p.aim
        # --- штраф движения
        mul = 1.0
        if firing:
            mul = 1.0 if (m['cp_nolimit'] or c['shift_t'] > 0.0) else c['move']
        if alt:
            mul = min(mul, CP_ALT_MOVE)
        p.move_mul = mul
        # --- состояние стрельбы
        if not firing:
            if c['active']:
                self._stop_beam(w, p)
            if c['prep'] > 0.0:
                c['prep'] = 0.0
            if c['energy'] > c['energy_floor']:
                c['energy'] = max(c['energy_floor'], c['energy'] - CP_ENERGY_DECAY * dt)
            c['power'] = (1.0 + c['energy']) * c['opt'] * c['kin']
            if alt:
                # «Полная компиляция» продолжается и без удержания ЛКМ
                segs = self._build(w, p, False)
                self._apply(w, p, segs)
                self._effects(w, p, segs, dt)
            return
        if not c['active']:
            # идёт подготовка: обычного луча ещё нет, но «Полная компиляция» уже работает
            if alt:
                segs = self._build(w, p, False)
                self._apply(w, p, segs)
                self._effects(w, p, segs, dt)
            return
        # --- накопление энергии
        self._add_energy(c, m, c['energy_rate'] * dt)
        c['fire_t'] += dt
        c['power'] = (1.0 + c['energy']) * c['opt'] * c['kin']
        # --- лучи
        segs = self._build(w, p)
        self._apply(w, p, segs)
        self._effects(w, p, segs, dt)

    # ------------------------------------------------------------------ ЛКМ
    def primary(self, w, p):
        c = p.c
        if not p.inp['fire'] or c['active']:
            return
        c['prep'] += DT
        if c['prep'] >= c['prep_time']:
            c['prep'] = 0.0
            c['active'] = True
            c['fire_t'] = 0.0
            if p.hooks.get('attack'):
                w.emit('attack', p, ctx(w, p, 'primary'), 1, 0, 0)

    # ------------------------------------------------------------------ ПКМ: «Полная компиляция»
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['alt_cd']):
            return
        c['alt_t'] = c['alt_dur']
        c['aim'] = p.aim
        if p.mods['cp_continuous'] and p.cd['shift'] > 0.0:
            p.cd['shift'] = max(0.0, p.cd['shift'] - 2.0)
            w.fx.append(('pulse', p.x, p.y, 52.0, 16))
        if p.hooks.get('attack'):
            w.emit('attack', p, ctx(w, p, 'alt'), 1, 0, 0)

    # ------------------------------------------------------------------ Shift: «Снятие ограничений»
    def shift(self, w, p):
        c = p.c
        if not cast(w, p, 'shift', c['shift_cd']):
            return
        c['shift_t'] = c['shift_dur']
        if p.mods['cp_continuous'] and p.cd['alt'] > 0.0:
            p.cd['alt'] = max(0.0, p.cd['alt'] - 2.0)
            w.fx.append(('pulse', p.x, p.y, 52.0, 16))

    def visuals(self, w, p):
        c = p.c
        if c['shift_t'] > 0.0:
            w.mark(p, 'compiler_unbound', p.x, p.y, 37.0, min(1.0, c['shift_t'] * 2.0))
        if c['prep'] > 0.0:
            name = 'compiler_charge_opt' if p.mods['cp_optimize'] else 'compiler_charge'
            w.mark(p, name, p.x + 20.0 * cos(c['aim']), p.y + 20.0 * sin(c['aim']),
                   15.0, c['prep'] / c['prep_time'])
        if c['kin'] > 1.0 and (c['active'] or c['alt_t'] > 0.0):
            w.mark(p, 'compiler_kinetic', p.x, p.y, 30.0, min(1.0, c['kin'] - 1.0))
        if p.mods['cp_nolimit'] and c['active'] and c['alt_t'] <= 0.0:
            w.mark(p, 'compiler_freeflow', p.x, p.y, 24.0)
        if p.mods['cp_saved'] and not c['active'] and c['energy'] > c['energy_floor']:
            strength = c['energy'] / (0.8 + c['energy'])
            w.mark(p, 'compiler_saved', p.x, p.y, 28.0, strength)

    # ------------------------------------------------------------------ энергия
    def _add_energy(self, c, m, amount):
        if amount <= 0.0:
            return
        e = c['energy'] + amount
        if not m['cp_infinite']:
            if e > CP_ENERGY_CAP:
                e = CP_ENERGY_CAP
        c['energy'] = e

    def _stop_beam(self, w, p):
        """Прекращение стрельбы: подготовка сбрасывается, накопленная мощность — по правилам."""
        c = p.c
        m = p.mods
        c['active'] = False
        c['prep'] = 0.0
        c['fire_t'] = 0.0
        beams = c['beams']
        for b in beams:
            try:
                w.beams.remove(b)
            except ValueError:
                pass
        del beams[:]
        last = c.get('segs') or []
        c['segs'] = []
        # остаточные лучи
        n = c['residue']
        if n > 0 and last:
            for s in last[:n]:
                w.beam(ALLY, s['ox'], s['oy'], s['x1'], s['y1'], s['w'], c['dps'] * s['pw'] * 0.4,
                       ctx(w, p, 'res'), kind=P_CP_BEAM, owner=p, life=CP_RESIDUE_LIFE, iv=c['iv'] * 2.0)
        # накопленная мощность
        c['energy_floor'] = c['energy'] * c['store']
        keep = c['energy'] if m['cp_saved'] else c['energy_floor']
        c['energy'] = keep
        c['power'] = (1.0 + keep) * c['opt'] * c['kin']

    def _clean(self, w, p, dt):
        """Уборка накопительных счётчиков по ушедшим противникам."""
        c = p.c
        c['t_clean'] = c.get('t_clean', 0.0) - dt
        if c['t_clean'] > 0.0:
            return
        c['t_clean'] = 1.0
        now = w.time
        expo = c['expo']
        for key in list(expo):
            if now - expo[key]['last'] > 3.0:
                del expo[key]

    # ------------------------------------------------------------------ построение сегментов
    def _build(self, w, p, main=True):
        """Строит цепочку сегментов луча: основной → отражения → преломления."""
        c = p.c
        m = p.mods
        segs = []
        aim = c['aim']
        dx = cos(aim)
        dy = sin(aim)
        ox = p.x + dx * 20.0
        oy = p.y + dy * 20.0
        pw = c['power']
        cx = ctx(w, p, 'primary')
        s = None
        if main:
            # --- основной сегмент
            s = self._seg(ox, oy, dx, dy, c['range'], c['width'], pw, 0)
            s['ctx'] = cx
            s['kind'] = P_CP_KINETIC if c['kin'] > 1.0 else P_CP_BEAM
            s['muzzle'] = (ox - p.x, oy - p.y)
            s['pierce'] = c['pierce']
            s['refl'] = c['reflect']
            segs.append(s)
            # --- дополнительные параллельные лучи (сходятся к основному — образуют пересечения)
            for k in range(c['extra']):
                sgn = 1.0 if k % 2 == 0 else -1.0
                off = c['width'] * 0.9 + (k // 2 + 1) * 8.0
                cross = max(120.0, c['range'] * 0.4)
                th = atan2(off, cross)
                na = aim - sgn * th
                px = -sin(aim)
                py = cos(aim)
                s2 = self._seg(ox + px * off * sgn, oy + py * off * sgn, cos(na), sin(na),
                               c['range'] * 0.95, c['width'] * 0.6, pw * CP_EXTRA_PWR, 1)
                s2['ctx'] = cx
                s2['muzzle'] = (s2['ox'] - p.x, s2['oy'] - p.y)
                s2['pierce'] = 0
                self._cast(w, p, s2)
                segs.append(s2)
        # --- отражения от стен
        chain = [s] if s is not None else []
        i = 0
        mirror = m['cp_mirror']
        while i < len(chain):
            cs = chain[i]
            self._cast(w, p, cs)
            if cs['wall'] and cs['refl'] > 0:
                dot = cs['dx'] * cs['nx'] + cs['dy'] * cs['ny']
                ndx = cs['dx'] - 2.0 * dot * cs['nx']
                ndy = cs['dy'] - 2.0 * dot * cs['ny']
                nl = (ndx * ndx + ndy * ndy) ** 0.5
                if nl > 1e-6:
                    ndx /= nl
                    ndy /= nl
                    rx = cs['ox'] + cs['dx'] * cs['t'] + ndx * 2.0
                    ry = cs['oy'] + cs['dy'] * cs['t'] + ndy * 2.0
                    fp = CP_REFLECT_PWR + (0.25 * mirror)
                    ns = self._seg(rx, ry, ndx, ndy, max(60.0, cs['rng'] - cs['t']), cs['w'] * 0.8,
                                   cs['pw'] * fp, cs['gen'] + 1)
                    ns['ctx'] = cs['ctx'].child('reflect')
                    ns['mirror'] = bool(mirror)
                    ns['refl'] = cs['refl'] - 1
                    ns['pierce'] = c['pierce']
                    chain.append(ns)
                    segs.append(ns)
            i += 1
        # --- преломление при попадании
        if main and c['refract'] > 0:
            maxgen = 2 if m['cp_recursive'] else 1
            idx = 0
            while idx < len(segs):
                cs = segs[idx]
                idx += 1
                if cs['gen'] >= maxgen or not cs['hits']:
                    continue
                ht, target = cs['hits'][0]
                hx = cs['ox'] + cs['dx'] * ht
                hy = cs['oy'] + cs['dy'] * ht
                base = atan2(cs['dy'], cs['dx'])
                for i in range(c['refract'] + 1):
                    sgn = 1.0 if (i + target.id) % 2 == 0 else -1.0
                    na = base + sgn * (0.32 + (i // 2) * 0.24)
                    ns = self._seg(hx, hy, cos(na), sin(na), c['range'] * 0.55, cs['w'] * 0.6,
                                   cs['pw'] * CP_REFRACT_PWR * (1.0 + c['refract'] * 0.05), cs['gen'] + 1)
                    ns['ctx'] = cs['ctx'].child('refract')
                    ns['kind'] = P_CP_PRISM if ns['gen'] == 1 else P_CP_RECUR
                    ns['skip'] = target
                    self._cast(w, p, ns)
                    segs.append(ns)
        # --- «Полная компиляция»
        if c['alt_t'] > 0.0:
            s3 = self._seg(ox, oy, dx, dy, c['alt_range'], c['alt_width'], pw * c['alt_dmg'], 0)
            s3['ctx'] = ctx(w, p, 'alt')
            s3['muzzle'] = (ox - p.x, oy - p.y)
            s3['kind'] = P_CP_BIG
            s3['pierce'] = 999
            self._cast(w, p, s3)
            segs.append(s3)
        c['segs'] = segs
        return segs

    def _seg(self, ox, oy, dx, dy, rng, width, pw, gen):
        return {'ox': ox, 'oy': oy, 'dx': dx, 'dy': dy, 'rng': rng, 'w': width, 'pw': pw, 'gen': gen,
                'kind': P_CP_BEAM, 'refl': 0, 'pierce': 0, 'skip': None, 'hits': [], 't': 0.0, 'nx': 0.0, 'ny': 0.0,
                'wall': False, 'x1': ox, 'y1': oy, 'ctx': None, 'dps': 0.0}

    def _cast(self, w, p, s):
        """Расчёт отрезка: стена, противники на луче, конечная точка."""
        ox = s['ox']
        oy = s['oy']
        dx = s['dx']
        dy = s['dy']
        t_wall, nx, ny = w.nav.raycast(ox, oy, dx, dy, s['rng'])
        s['t'] = t_wall
        s['nx'] = nx
        s['ny'] = ny
        s['wall'] = (t_wall < s['rng'] - 0.5) and (nx != 0.0 or ny != 0.0)
        hits = s['hits']
        del hits[:]
        if t_wall <= 0.0:
            return
        hw = s['w'] * 0.5
        ex = ox + dx * t_wall
        ey = oy + dy * t_wall
        out = p.c['_q']
        del out[:]
        seen = p.c['_seen']
        seen.clear()
        pad = hw + 40.0
        w.hash.query_rect(min(ox, ex) - pad, min(oy, ey) - pad, max(ox, ex) + pad, max(oy, ey) + pad, out)
        for e in out:
            if e.fl & EF_DEAD or e is s['skip']:
                continue
            eid = e.id
            if eid in seen:
                continue
            seen.add(eid)
            rx = e.x - ox
            ry = e.y - oy
            t = rx * dx + ry * dy
            if t < -e.r or t > t_wall + e.r:
                continue
            perp = rx * dy - ry * dx
            q = hw + e.r
            d2 = q * q - perp * perp
            if d2 <= 0.0:
                continue
            tt = t - d2 ** 0.5
            if tt > t_wall or t + d2 ** 0.5 < 0.0:
                continue
            along = max(0.0, min(t, t_wall - 0.5))
            if w.nav.los(ox + dx * along, oy + dy * along, e.x, e.y):
                hits.append((max(0.0, tt), e))
        hits.sort(key=_hit_key)
        pier = s['pierce']
        end = t_wall
        if pier < 100 and len(hits) > pier:
            end = min(t_wall, hits[pier][0] + min(6.0, hits[pier][1].r))
            del hits[pier + 1:]
        s['wall'] = s['wall'] and end == t_wall
        s['t'] = end
        s['x1'] = ox + dx * end
        s['y1'] = oy + dy * end

    def _apply(self, w, p, segs):
        """Обновляет лучи ядра по построенным сегментам."""
        c = p.c
        beams = c['beams']
        iv = c['iv']
        n = len(segs)
        for i in range(n):
            s = segs[i]
            dps = c['dps'] * s['pw']
            s['dps'] = dps
            intensity = max(0.0, s['pw'] - 1.0)
            s['glow'] = round(31 * intensity / (intensity + 1.5))
            if i < len(beams):
                b = beams[i]
                if b.life <= 0.0:
                    w.beams.append(b)
                b.x0 = s['ox']
                b.y0 = s['oy']
                b.x1 = s['x1']
                b.y1 = s['y1']
                b.width = s['w']
                b.dps = dps
                b.iv = iv
                b.life = 0.2
                b.ctx = s['ctx']
                b.d = s
                b.kind = s['kind']
            else:
                b = w.beam(ALLY, s['ox'], s['oy'], s['x1'], s['y1'], s['w'], dps, s['ctx'],
                           kind=s['kind'], owner=p, life=0.2, iv=iv, fl=BF_TRACED, d=s)
                beams.append(b)
        while len(beams) > n:
            b = beams.pop()
            try:
                w.beams.remove(b)
            except ValueError:
                pass

    # ------------------------------------------------------------------ эффекты лучей
    def _effects(self, w, p, segs, dt):
        c = p.c
        m = p.mods
        # --- тепловые зоны
        c['t_heat'] -= dt
        if c['t_heat'] <= 0.0:
            c['t_heat'] = CP_HEAT_IV_TIMER
            if c['heat'] > 0.0 or m['cp_thermal']:
                for s in segs:
                    if s['hits']:
                        ht = s['hits'][0][0]
                        self._heat_zone(w, p, s['ox'] + s['dx'] * ht, s['oy'] + s['dy'] * ht)
                        break
        # --- уничтожение вражеских снарядов
        c['t_int'] -= dt
        if c['t_int'] <= 0.0:
            c['t_int'] = CP_BULLET_IV
            if c['intercept'] > 0.0:
                self._clear_bullets(w, p, segs)
        # --- пересечения лучей («Сверхпроводимость»)
        c['t_cross'] -= dt
        if c['t_cross'] <= 0.0:
            c['t_cross'] = CP_CROSS_IV
            if m['cp_supercond']:
                self._cross(w, p, segs)

    def _heat_zone(self, w, p, x, y):
        c = p.c
        m = p.mods
        r = CP_HEAT_R * (1.0 + m['cp_heat_r'] / 100.0)
        power = CP_HEAT_DMG * (1.0 + c['heat'] / 100.0) * c['power']
        stacks = bool(m['cp_thermal'])
        for a in w.areas:
            if a.kind in ('cp_heat', 'cp_thermal') and a.owner is p and (a.x - x) ** 2 + (a.y - y) ** 2 < 42.0 ** 2:
                if stacks:
                    if a.kind == 'cp_heat':
                        a.d['layers'] = [(w.time + a.life, a.power)]
                        a.kind, a.fn = 'cp_thermal', _thermal_pulse
                    a.d['layers'].append((w.time + CP_HEAT_LIFE, power))
                elif power > a.power:
                    a.power = power
                a.life = max(a.life, CP_HEAT_LIFE)
                a.r = r
                return
        data = {'status': (('burn', max(1.0, c['burn'] * 0.5), 2.0),)}
        if stacks:
            data['layers'] = [(w.time + CP_HEAT_LIFE, power)]
        w.area('cp_thermal' if stacks else 'cp_heat', x, y, r, CP_HEAT_LIFE, CP_HEAT_IV, ALLY,
               _thermal_pulse if stacks else area_damage, power=power, owner=p, src=ctx(w, p, 'thermal'), d=data)

    def _clear_bullets(self, w, p, segs):
        c = p.c
        m = p.mods
        eb = w.eb
        n = len(eb)
        if not n:
            return
        segments = []
        for s in segs:
            x0, y0, x1, y1 = s['ox'], s['oy'], s['x1'], s['y1']
            segments.append((x0, y0, x1, y1, s['w'] * 0.5 + c['intercept'],
                             min(x0, x1), min(y0, y1), max(x0, x1), max(y0, y1)))
        killed = 0
        i = n - 1
        while i >= 0:
            b = eb[i]
            hit = False
            for x0, y0, x1, y1, width, left, top, right, bottom in segments:
                q = width + b.r
                if not (left - q < b.x < right + q and top - q < b.y < bottom + q):
                    continue
                if seg_dist2(x0, y0, x1, y1, b.x, b.y) < q * q:
                    hit = True
                    break
            if hit:
                if m['cp_feedback']:
                    if len(w.fx) < 400:
                        w.fx.append(('pulse', b.x, b.y, max(14.0, b.r * 2.0), 15))
                    self._add_energy(c, m, 0.04 * m['cp_feedback'])
                w._despawn_eb(i, 3)
                killed += 1
            i -= 1
        if killed:
            if p.hooks.get('intercept'):
                w.emit('intercept', p, ctx(w, p, 'primary'), p.x, p.y, killed)

    def _cross(self, w, p, segs):
        """Усиленное воздействие в точке пересечения (или наложения) двух лучей."""
        c = p.c
        cx = ctx(w, p, 'primary')
        out = p.c['_q']
        n = len(segs)
        for i in range(n):
            for j in range(i + 1, n):
                a = segs[i]
                b = segs[j]
                pt = _seg_cross(a['ox'], a['oy'], a['x1'], a['y1'], b['ox'], b['oy'], b['x1'], b['y1'])
                if pt is None:
                    pt = _seg_overlap(a, b)
                if pt is None:
                    continue
                c['cross_n'] = c.get('cross_n', 0) + 1
                px, py = pt
                if len(w.fx) < 400:
                    w.fx.append(('pulse', px, py, CP_CROSS_R, 17))
                dmg = 0.25 * c['dps'] * (a['pw'] + b['pw']) * CP_CROSS_IV
                del out[:]
                w.hash.query(px, py, CP_CROSS_R + 40.0, out)
                for e in out:
                    if e.fl & EF_DEAD:
                        continue
                    if (e.x - px) ** 2 + (e.y - py) ** 2 > (CP_CROSS_R + e.r) ** 2:
                        continue
                    if not w.nav.los(px, py, e.x, e.y):
                        continue
                    w.hurt_enemy(e, dmg, cx.child('auto'), e.x, e.y)
                    old = e.st.get('vuln') if e.st else None
                    if old is None or old[1] <= w.time or old[0] <= 0.2 * p.s['debuff']:
                        w.add_status(e, 'vuln', 0.2, 2.0, p, set=True)

    # ------------------------------------------------------------------ хуки
    def _on_bhit(self, w, p, cx, beam, e, dmg):
        """Попадание луча: статусы, время воздействия, взрывы, декомпозиция."""
        if e.fl & EF_DEAD:
            return
        c = p.c
        m = p.mods
        seg = beam.d if isinstance(beam.d, dict) else None
        pw = 1.0
        if seg is not None:
            pw = seg.get('pw', 1.0)
        expo = c['expo']
        record = expo.get(e.id)
        if record is None or w.time - record['last'] > max(0.35, beam.iv * 2.5):
            record = expo[e.id] = dict(last=w.time, start=w.time, heat=w.time, status=w.time)
        record['last'] = w.time
        if w.time >= record['status']:
            record['status'] = w.time + CP_STAT_IV
            show = len(w.fx) < 400
            if c['shred'] > 0.0:
                w.add_status(e, 'shred', c['shred'], 2.0, p, set=True)
                if show:
                    w.fx.append(('pulse', e.x, e.y, e.r + 10.0, 22))
            if c['vuln'] > 0.0:
                old = e.st.get('vuln') if e.st else None
                if old is None or old[1] <= w.time or old[0] <= c['vuln'] * p.s['debuff']:
                    w.add_status(e, 'vuln', c['vuln'], 2.0, p, set=True)
                    if show:
                        w.fx.append(('pulse', e.x, e.y, e.r + 16.0, 21))
            if c['burn'] > 0.0:
                w.add_status(e, 'burn', c['burn'] * pw, 2.0, p, set=True)
                if show:
                    w.fx.append(('pulse', e.x, e.y, e.r + 14.0, 20))
            penetration = min(CP_PENETRATE, (w.time - record['start']) * 3.0)
            if m['cp_penetrate'] and penetration > 0.0:
                old = e.st.get('armor_down') if e.st else None
                if old is None or old[1] <= w.time or old[0] <= penetration * p.s['debuff']:
                    w.add_status(e, 'armor_down', penetration, 1.5, p, set=True)
                    if show:
                        w.fx.append(('pulse', e.x, e.y, e.r + penetration * 0.45, 14))
            if m['cp_decompose'] and show:
                w.fx.append(('pulse', e.x, e.y, min(64.0, 24.0 + sqrt(e.max_hp)), 13))
        # «Декомпозиция»: дополнительный урон от максимального здоровья цели
        if m['cp_decompose']:
            w.hurt_enemy(e, e.max_hp * 0.01, cx.child('auto'), e.x, e.y)
        # тепловой взрыв при длительном воздействии
        if w.time - record['heat'] >= CP_EXPLODE_TIME and (c['boom'] > 1.0 or m['cp_crit_temp']):
            record['heat'] = w.time
            bd = CP_EXPLODE_DMG * c['boom'] * pw
            if m['cp_crit_temp']:
                bd *= (1.0 + c['energy'])
            w.explode(e.x, e.y, CP_EXPLODE_R, bd, cx.child('expl', 0, e.x, e.y), kind=9 if m['cp_crit_temp'] else 0)

    def _on_kill(self, w, p, cx, e, info, b):
        """«Каскадная компиляция»: убийство создаёт дополнительные лучи."""
        if not p.mods['cp_cascade'] or cx.origin not in ('primary', 'alt', 'reflect', 'refract', 'cascade', 'res'):
            return
        c = p.c
        ccx = cx.child('cascade', 0, e.x, e.y)
        dps = c['dps'] * c['power'] * 0.5
        base = c['aim']
        for i in range(CP_CASCADE_N):
            a = base + (i - (CP_CASCADE_N - 1) * 0.5) * 0.6
            dx, dy = cos(a), sin(a)
            distance, _, _ = w.nav.raycast(e.x, e.y, dx, dy, 460.0)
            if distance > 0.0:
                w.beam(ALLY, e.x, e.y, e.x + dx * distance, e.y + dy * distance, 12.0, dps, ccx,
                       kind=P_CP_CASCADE, owner=p, life=CP_CASCADE_LIFE, iv=c['iv'] * 2.0, fl=BF_CASCADE)

    # ------------------------------------------------------------------ панель
    def card_extra(self, w, p):
        c = p.c
        return (('Урон луча в секунду', round(c.get('dps', 0.0) * c.get('power', 1.0), 1)),
                ('Частота нанесения урона, Гц', round(c.get('hz', 0.0), 2)),
                ('Время подготовки, с', round(c.get('prep_time', 0.0), 2)),
                ('Накопленная энергия', round(c.get('energy', 0.0), 2)))

    def hud(self, w, p):
        c = p.c
        prep = 0.0
        if c.get('active'):
            prep = 1.0
        elif c.get('prep', 0.0) > 0.0:
            prep = min(1.0, c['prep'] / max(0.01, c.get('prep_time', 1.0)))
        return (round(c.get('energy', 0.0) * 100.0), 100, round(prep, 3), 0.0)


register_class(Compiler())
