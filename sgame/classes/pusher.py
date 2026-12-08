# -*- coding: utf-8 -*-
"""Пушер — класс волн и резонанса.

ЛКМ — направленная расширяющаяся волна (фронт волны, w.front(ALLY, ...)): поражает всех
противников в своей полосе. Каждое попадание накладывает резонанс (счётчик — статус 'res'
в e.st). При достижении порога противник детонирует: урон самому противнику и окружающим
врагам (w.explode). Детонации проходят через управляемую очередь боевых событий
(w.evq / w.emit, контекст ctx.child('res')), у каждой цепочки реакций — свой идентификатор
ctx.chain; уже обработанные события повторно не выполняются. Базовые волны НЕ отталкивают
противников — отталкивание открывается улучшениями.

ПКМ — «Сингулярность»: область притяжения (w.area(..., area_pull, ...)), собирающая
противников вместе и подготавливающая резонансные цепные реакции.
Shift — «Реверс»: отражает вражеские снаряды обратно (w.reflect_bullets).

Особенность реализации волны. Ядро (hazards._front_hit) ищет цели в ограничивающем
прямоугольнике полосы, но вычисляет его с перепутанными знаками: прямоугольник покрывает
всего ~98 px вокруг конца фронта, а не всю полосу. Поэтому волна Пушера ведётся как
«скользящее окно»: в классе каждый тик фронт переносится вперёд по направлению волны
(его x/y/dist выставляются вручную), а полоса остаётся в ядре — ядро по-прежнему наносит
урон и вызывает хук 'fhit'. Никакие файлы ядра не меняются.

Дополнительные механики (эхо волн, дополнительные волны, отражение от стен, узкие мощные
волны, вторичные импульсы, интерференция, накопление резонанса, предсмертная детонация,
сохранение остаточного резонанса, распространение резонанса, повторные взрывы, восстановление
зарядов, отталкивание, притягивание, замедление, столкновения врагов со стенами и друг с
другом, уничтожение снарядов, усиление союзников волнами) открываются улучшениями.

Бюджеты производных объектов. Прямые волны (ЛКМ игрока) не ограничены. Ограничены только
ПРОИЗВОДНЫЕ объекты — те, что порождаются сами: эхо, боковые и вторичные волны, волны от
детонаций («Замкнутый контур») и области пересечений («Стоячая волна»). Без этого связка
«детонация → волна → попадание → детонация» в плотной толпе неумирающих противников
размножается лавинообразно (десятки тысяч фронтов и областей за секунду игрового времени,
тик в секунды). Поэтому: не больше PU_DERIVED_MAX живых производных волн,
не чаще PU_CIRCUIT_IV секунд между волнами от детонаций, не больше
PU_CIRCUIT_GEN поколений контура в одной цепочке. Производные волны наследуют глубину
цепной реакции. Стоячие волны объединяются на одной позиции без вытеснения других зон.
"""
from collections import deque

from ..config import DT, MAX_CHAIN_DEPTH
from ..defs import ALLY, EF_DEAD
from ..hazards import area_damage, area_pull
from ..util import atan2, cos, sin, sqrt
from .base import ClassDef, cast, ctx, register_class

# ---------------------------------------------------------------------- базовые числа
PU_BASE_DMG = 40.0        # урон одной волны
PU_RATE = 1.8             # волн в секунду (без учёта зарядов)
PU_SPEED = 540.0          # скорость фронта волны, px/с
PU_RANGE = 430.0          # дальность волны, px
PU_WIDTH = 58.0           # полуширина полосы волны, px
PU_THICK = 34.0           # длина полосы (толщина фронта), px
PU_CHARGES = 4.0          # зарядов у Пушера
PU_CHARGE_TIME = 1.1      # восстановление одного заряда, с
PU_RES_THR = 2            # порог резонанса (число попаданий)
PU_RES_TIME = 12.0        # время жизни накопленного резонанса, с
PU_BLAST_R = 100.0        # радиус детонации, px
PU_BLAST_DMG = 70.0       # урон детонации
PU_SING_CD = 12.0         # перезарядка Сингулярности, с
PU_SING_R = 220.0         # радиус Сингулярности, px
PU_SING_TIME = 5.0        # время жизни Сингулярности, с
PU_SING_PULL = 300.0      # сила притяжения за импульс
PU_REV_CD = 5.0           # перезарядка Реверса, с
PU_REV_R = 140.0          # радиус Реверса, px
PU_ECHO_DMG = 0.55        # урон эхо-волны (доля урона исходной волны)
PU_ECHO_DELAY = 0.55      # задержка эхо-волны, с
PU_SECOND_DMG = 0.45      # урон вторичного импульса (доля)
PU_SECOND_DELAY = 0.35    # задержка вторичного импульса, с
PU_SECOND_RANGE = 0.55    # дальность вторичного импульса (доля)
PU_REPEAT_DMG = 0.55      # урон повторного взрыва (доля)
PU_REPEAT_DELAY = 0.45    # задержка повторного взрыва, с
PU_INTERF = 0.5           # урон интерференции за пересечение (доля урона волны)
PU_CLEAR_R = 34.0         # радиус гашения вражеских снарядов в фронте волны
PU_PUSH = 190.0           # сила отталкивания от волны (за уровень +30%)
PU_PULL = 210.0           # сила притяжения к волне (за уровень +30%)
PU_SLOW = 0.25            # сила замедления от волны
PU_REFLECT_DMG = 0.7      # урон отражённой от стены волны (доля)
PU_CIRCLE_DMG = 0.7       # урон волны, созданной детонацией (доля)
PU_FAR = 60000.0          # «бесконечная» дальность фронта (окно скользит само)

# ---------------------------------------------------------------------- бюджеты производных объектов
# Прямые волны (ЛКМ игрока) бюджетами не ограничиваются. Ограничиваются только ПРОИЗВОДНЫЕ
# объекты — те, что рождаются сами: эхо, боковые и вторичные волны, волны от детонаций
# («Замкнутый контур») и области пересечений («Стоячая волна»). Без этих бюджетов связка
# «детонация → волна → попадание → детонация» в плотной толпе неумирающих противников
# размножается лавинообразно (тысячи фронтов и областей за секунду игрового времени).
PU_DERIVED_MAX = 24       # максимум одновременно живых производных волн на игрока
PU_DERIVED_PENDING = 64   # отложенные эхо, боковые и вторичные волны
PU_CIRCUIT_MAX = 12       # максимум одновременно живых волн от детонаций на игрока
PU_CIRCUIT_IV = 0.10      # минимальный интервал между волнами от детонаций, с
PU_CIRCUIT_GEN = 3        # максимум поколений «замкнутого контура» внутри одной цепочки
PU_STAND_CELL = 64        # шаг центров стоячих волн в мировых координатах
PU_STAND_LIFE = 1.4       # время жизни области «стоячей волны», с
PU_OVERLAP_CELL = 128.0


def _band(f, x, y, r=0.0):
    """Точка (x, y) попадает в полосу фронта волны f (та же проверка, что в ядре)."""
    ca = cos(f.ang)
    sa = sin(f.ang)
    dx = x - f.x
    dy = y - f.y
    al = dx * ca + dy * sa
    la = -dx * sa + dy * ca
    d0 = f.dist - f.thick
    if d0 < 0.0:
        d0 = 0.0
    return d0 - r <= al <= f.dist + r and abs(la) <= f.width + r


def _bbox(f):
    """Границы полосы фронта волны: (x0, y0, x1, y1). Служит только для грубой проверки,
    пересекаются ли полосы двух волн."""
    ca = cos(f.ang)
    sa = sin(f.ang)
    d0 = f.dist - f.thick
    if d0 < 0.0:
        d0 = 0.0
    w = f.width
    ax = f.x + ca * d0
    ay = f.y + sa * d0
    bx = f.x + ca * f.dist
    by = f.y + sa * f.dist
    return (min(ax, bx) - w, min(ay, by) - w, max(ax, bx) + w, max(ay, by) + w)


class Pusher(ClassDef):
    id = 'pusher'
    name = 'Пушер'
    color = '#2dd4bf'
    desc = ('Волны и резонанс: направленный расширяющийся фронт поражает всех противников '
            'в своей полосе, попадания заражают резонансом, а заражённые детонируют по площади.')
    role = 'Атака / Контроль'
    base = dict(max_hp=96.0, armor=8.0, regen=0.6, speed=232.0, mag=0.0, charges=PU_CHARGES, proj_count=1)
    keys = ('pu_dmg', 'pu_rate', 'pu_width', 'pu_range', 'pu_res_thr', 'pu_res_gain', 'pu_blast_dmg',
            'pu_echo', 'pu_wave2', 'pu_narrow', 'pu_push', 'pu_pull', 'pu_slow', 'pu_second',
            'pu_wall', 'pu_interf', 'pu_clear', 'pu_aura', 'pu_spread', 'pu_repeat', 'pu_charge_cd',
            'pu_charge_kill', 'pu_charges', 'pu_death', 'pu_res_save', 'pu_crash', 'pu_sing_cd', 'pu_sing_r',
            'pu_sing_time', 'pu_rev_cd', 'pu_rev_r', 'pu_rev_mul',
            'pu_l_impulse', 'pu_l_interf', 'pu_l_freq', 'pu_l_echo', 'pu_l_standing', 'pu_l_chain',
            'pu_l_collective', 'pu_l_super', 'pu_l_circuit', 'pu_l_absolute', 'pu_l_gravity', 'pu_l_kinetic',
            'pu_l_reverse', 'pu_l_common', 'pu_l_guard')
    cds = {'alt': PU_SING_CD, 'shift': PU_REV_CD, 'q': 0.0}

    # ------------------------------------------------------------------ состояние
    def init(self, w, p):
        c = p.c
        c['chg'] = []
        c['chg_max'] = 1
        c['fcd'] = 0.0
        c['chain'] = 0          # счётчик цепочек реакций
        c['chcnt'] = {}         # число детонаций по цепочкам
        c['tmr'] = []           # отложенные действия (эхо, импульсы, повторные взрывы)
        c['pending'] = deque()
        c['kb'] = {}            # отброшенные враги (для столкновений)
        c['wid'] = 0            # счётчик волн
        c['wvs'] = []           # активные волны
        c['q'] = []             # рабочий буфер обхода противников
        # бюджеты производных объектов
        c['nd'] = 0             # живые производные волны (эхо, боковые, вторичные, от детонаций)
        c['nc'] = 0             # живые волны от детонаций («Замкнутый контур»)
        c['ct'] = -99.0         # время последней волны от детонации
        c['cg'] = {}            # поколение «замкнутого контура» по цепочкам реакций
        c['sa'] = {}            # стоячие волны по клеткам
        c['pair_zones'] = {}    # одна реакция конкретной пары фронтов в одной клетке
        c['ov'] = None          # кэш кандидатов на пересечение волн (на тик)
        c['ovt'] = -1           # тик, для которого построен кэш пересечений
        # старые фронты (сброс забега или смена класса) больше не нужны
        for f in [f for f in w.fronts if f.owner is p]:
            try:
                w.fronts.remove(f)
            except ValueError:
                pass
        for et, fn in (('fhit', self._on_fhit), ('res', self._on_res), ('kill', self._on_kill),
                       ('shot', self._on_shot), ('phit', self._on_phit), ('intercept', self._on_intercept)):
            hs = p.hooks.setdefault(et, [])
            if fn not in hs:
                hs.append(fn)

    # ------------------------------------------------------------------ производные величины
    def recalc(self, w, p):
        c = p.c
        m = p.mods
        c['chg_max'] = max(1, int(p.s['charges'] + m['pu_charges']))
        c['chg_time'] = PU_CHARGE_TIME / (max(0.05, p.s['charge_regen']) * (1.0 + m['pu_charge_cd'] / 100.0))
        lst = c.get('chg')
        if lst is None:
            lst = c['chg'] = []
        while len(lst) < c['chg_max']:
            lst.append(0.0)
        del lst[c['chg_max']:]
        c['dmg'] = PU_BASE_DMG * p.s['dmg'] * (1.0 + m['pu_dmg'] / 100.0)
        c['rate'] = PU_RATE * p.s['rate'] * (1.0 + m['pu_rate'] / 100.0)
        c['speed'] = PU_SPEED
        c['range'] = PU_RANGE * p.s['range'] * (1.0 + m['pu_range'] / 100.0)
        c['width'] = PU_WIDTH * (1.0 + m['pu_width'] / 100.0)
        c['thick'] = PU_THICK
        if m['pu_narrow'] > 0.0:            # узкие мощные волны
            c['width'] *= 0.65
            c['dmg'] *= 1.0 + m['pu_narrow'] * 0.6
        c['res_thr'] = max(1, PU_RES_THR - int(m['pu_res_thr']))
        c['res_gain'] = 1 + int(m['pu_res_gain'])
        c['res_time'] = PU_RES_TIME
        c['blast_dmg'] = PU_BLAST_DMG * p.s['dmg'] * (1.0 + m['pu_blast_dmg'] / 100.0)
        c['sing_cd'] = PU_SING_CD / (1.0 + m['pu_sing_cd'] / 100.0)
        c['sing_r'] = PU_SING_R * (1.0 + m['pu_sing_r'] / 100.0)
        c['sing_time'] = PU_SING_TIME * (1.0 + m['pu_sing_time'] / 100.0)
        # нужна ли вообще проверка пересечения волн (без неё она не считается вовсе)
        c['ov_on'] = (m['pu_interf'] > 0.0 or m['pu_l_interf'] > 0.0 or m['pu_l_standing'] > 0.0)
        c['rev_cd'] = PU_REV_CD / (1.0 + m['pu_rev_cd'] / 100.0)
        c['rev_r'] = PU_REV_R * (1.0 + m['pu_rev_r'] / 100.0)

    # ------------------------------------------------------------------ тик
    def tick(self, w, p, dt):
        c = p.c
        m = p.mods
        if c['fcd'] > 0.0:
            c['fcd'] -= dt
        # восстановление зарядов
        lst = c['chg']
        for i in range(len(lst)):
            v = lst[i] - dt
            lst[i] = v if v > 0.0 else 0.0
        self._step_waves(w, p, dt)
        if (w.tick + p.id) % 30 == 0:
            c['sa'] = {cell: area for cell, area in c['sa'].items() if area.life > 0.0}
            c['pair_zones'] = {key: expiry for key, expiry in c['pair_zones'].items() if expiry > w.time}
        pending = c['pending']
        while pending and c['nd'] < PU_DERIVED_MAX:
            self._wave(w, p, *pending.popleft())
        self._timers(w, p, dt)
        if m['pu_clear'] > 0.0:
            self._clear_bullets(w, p)
        if m['pu_aura'] > 0.0 or m['pu_l_common'] > 0.0:
            self._ally_buff(w, p)
        if m['pu_crash'] > 0.0 or m['pu_l_kinetic'] > 0.0:
            self._collisions(w, p, dt)

    # ------------------------------------------------------------------ ЛКМ: волна
    def primary(self, w, p):
        c = p.c
        if c['fcd'] > 0.0:
            return
        lst = c['chg']
        bi = -1
        for i in range(len(lst)):
            if lst[i] <= 0.0:
                bi = i
                break
        if bi < 0:
            return                      # заряды не восстановились
        lst[bi] = c['chg_time']
        c['fcd'] = max(DT, 1.0 / max(0.05, c['rate']))
        self._wave(w, p, p.aim, p.x, p.y, 1.0, 0)
        if p.hooks.get('attack'):
            w.emit('attack', p, ctx(w, p, 'primary'), 1, 0, 0)

    def _wave(self, w, p, ang, x, y, mul=1.0, gen=0, chain=0, side=False, length=0.0, depth=0, kind='direct'):
        """Создаёт волну (фронт).

        gen — поколение эха, chain — идентификатор цепочки реакций, depth — глубина цепной
        реакции (наследуется производными волнами, чтобы цепочка оставалась конечной),
        kind — происхождение волны: 'direct' (ЛКМ игрока), 'echo', 'side', 'second', 'circuit'.
        Прямые волны игрока бюджетами не ограничены; производные — ограничены
        (PU_DERIVED_MAX, PU_CIRCUIT_MAX, PU_CIRCUIT_IV)."""
        c = p.c
        m = p.mods
        if not chain:
            c['chain'] += 1
            chain = c['chain']
        if kind != 'direct' and not self._derived_ok(w, p, kind):
            if kind != 'circuit' and len(c['pending']) < PU_DERIVED_PENDING:
                c['pending'].append((ang, x, y, mul, gen, chain, side, length, depth, kind))
            return None
        dmg = c['dmg'] * mul
        if m['pu_l_impulse'] > 0.0:
            # «Абсолютный импульс»: потраченные заряды усиливают каждую волну
            spent = c['chg_max'] - self._ready(c['chg'])
            dmg *= 1.0 + m['pu_l_impulse'] * 0.12 * spent
        cx = ctx(w, p, 'wave')
        cx.chain = chain
        cx.depth = depth
        c['wid'] += 1
        wv = {'x0': x, 'y0': y, 'ang': ang, 'dx': cos(ang), 'dy': sin(ang), 'pos': 0.0,
              'len': length if length > 0.0 else c['range'], 'dmg': dmg, 'chain': chain,
              'gen': gen, 'mul': mul, 'refl': 0, 'f': None, 'kind': kind}
        d = {'wv': wv, 'wid': c['wid'], 'gen': gen, 'chain': chain}
        f = w.front(ALLY, x, y, ang, c['speed'], PU_FAR, c['width'], dmg, cx, kind=0, owner=p,
                    thick=c['thick'], d=d)
        wv['f'] = f
        c['wvs'].append(wv)
        if kind != 'direct':
            c['nd'] += 1
            if kind == 'circuit':
                c['nc'] += 1
                c['ct'] = w.time
        if kind == 'direct':
            # эхо волны
            if m['pu_echo'] > 0.0:
                c['tmr'].append([PU_ECHO_DELAY, 'echo',
                                 (ang, x, y, gen + 1, mul * PU_ECHO_DMG, chain, depth)])
            # дополнительные волны
            if m['pu_wave2'] > 0.0:
                n = int(m['pu_wave2'])
                for i in range(n):
                    da = (0.42 + 0.24 * i) * (1.0 if i % 2 == 0 else -1.0)
                    self._wave(w, p, ang + da, x, y, mul * 0.7, gen, chain, True, depth=depth, kind='side')
            # вторичный импульс
            if m['pu_second'] > 0.0:
                c['tmr'].append([PU_SECOND_DELAY, 'second',
                                 (ang, x, y, mul * PU_SECOND_DMG, chain, depth)])
        elif kind == 'echo' and m['pu_l_echo'] > 0.0 and gen < 2:
            # «Бесконечное эхо»: эхо второго поколения (дальше цепочка не идёт)
            c['tmr'].append([PU_ECHO_DELAY, 'echo',
                             (ang, x, y, gen + 1, mul * PU_ECHO_DMG, chain, depth + 1)])
        return wv

    def _derived_ok(self, w, p, kind):
        """Бюджет производных волн: сколько их может жить и как часто можно порождать."""
        c = p.c
        if c['nd'] >= PU_DERIVED_MAX:
            return False
        if kind == 'circuit':
            if c['nc'] >= PU_CIRCUIT_MAX:
                return False
            if w.time - c['ct'] < PU_CIRCUIT_IV:
                return False
        return True

    def _drop(self, c, wv):
        """Волна исчезла — снимаем её со счёта бюджета."""
        k = wv.get('kind')
        if not k or k == 'direct':
            return
        if c['nd'] > 0:
            c['nd'] -= 1
        if k == 'circuit' and c['nc'] > 0:
            c['nc'] -= 1

    def _step_waves(self, w, p, dt):
        """Ведёт волны: полоса скользит вперёд по направлению (обход ограничения ядра)."""
        c = p.c
        m = p.mods
        lst = c['wvs']
        if not lst:
            return
        thick = c['thick']
        nav = w.nav
        active = set(w.fronts)
        survivors = []
        expired = set()
        for wv in lst:
            prev = wv['pos']
            wv['pos'] += c['speed'] * dt
            f = wv['f']
            if f not in active:
                self._drop(c, wv)
                continue
            if wv['pos'] >= wv['len']:
                expired.add(f)
                self._drop(c, wv)
                continue
            back = wv['pos'] - thick
            if back < 0.0:
                back = 0.0
            f.x = wv['x0'] + wv['dx'] * back
            f.y = wv['y0'] + wv['dy'] * back
            f.dist = thick
            survivors.append(wv)
            if m['pu_wall'] > 0.0 and wv['refl'] < 2:
                dx, dy = wv['dx'], wv['dy']
                tx, ty = wv['x0'] + dx * prev, wv['y0'] + dy * prev
                distance, nx, ny = nav.raycast(tx, ty, dx, dy, wv['pos'] - prev)
                if nx or ny:
                    dot = dx * nx + dy * ny
                    rx = dx - 2.0 * dot * nx
                    ry = dy - 2.0 * dot * ny
                    ang = atan2(ry, rx)
                    wv['dx'] = rx
                    wv['dy'] = ry
                    wv['ang'] = ang
                    wv['refl'] += 1
                    wv['pos'] = 0.0
                    # отражённая волна начинается перед стеной
                    f.x = wv['x0'] = tx + dx * distance + nx * 0.5
                    f.y = wv['y0'] = ty + dy * distance + ny * 0.5
                    f.ang = ang
                    f.dmg = wv['dmg'] * PU_REFLECT_DMG
        c['wvs'] = survivors
        if expired:
            w.fronts[:] = [f for f in w.fronts if f not in expired]

    # ------------------------------------------------------------------ отложенные действия
    def _timers(self, w, p, dt):
        c = p.c
        lst = c['tmr']
        if not lst:
            return
        c['tmr'] = []
        for t in lst:
            t[0] -= dt
            if t[0] > 1e-9:
                c['tmr'].append(t)
                continue
            kind = t[1]
            a = t[2]
            if kind == 'echo':
                ang, x, y, gen, mul, chain, depth = a
                self._wave(w, p, ang, x, y, mul, gen, chain, depth=depth, kind='echo')
            elif kind == 'second':
                ang, x, y, mul, chain, depth = a
                self._wave(w, p, ang, x, y, mul, 1, chain, True, c['range'] * PU_SECOND_RANGE,
                           depth=depth, kind='second')
            elif kind == 'boom':
                x, y, r, dmg, cx = a
                w.explode(x, y, r, dmg, cx, kind=2)

    # ------------------------------------------------------------------ попадание волны
    def _on_fhit(self, w, p, cx, f, e, _c):
        """Хук 'fhit': волна поразила противника — резонанс, интерференция, отталкивание."""
        c = p.c
        m = p.mods
        thr = c['res_thr']
        pd = self._pd(e)
        # --- резонанс
        w.add_status(e, 'res', 1.0, c['res_time'], p, stacks=c['res_gain'])
        st = e.st.get('res') if e.st is not None else None
        n = st[2] if st else 0
        if n >= thr and n > pd.get('mark', 0) and not pd.get('sched'):
            pd['sched'] = 1
            w.emit('res', p, cx.child('res'), e, 0, 0)
        # --- интерференция: пересечение волн
        partners = self._overlaps(w, p, f, e) if c['ov_on'] else ()
        nov = len(partners)
        if nov > 0:
            if m['pu_interf'] > 0.0:
                w.hurt_enemy(e, c['dmg'] * PU_INTERF * nov, cx.child('res'), e.x, e.y)
            if m['pu_l_interf'] > 0.0 or m['pu_l_standing'] > 0.0:
                pairs = self._new_intersections(w, c, f.id, partners, e.x, e.y)
                if pairs and m['pu_l_interf'] > 0.0:
                    self._impulse(w, p, cx, e.x, e.y, 70.0, c['dmg'] * 0.5 * pairs)
                if pairs and m['pu_l_standing'] > 0.0:
                    self._standing(w, p, cx, e.x, e.y, 84.0, pairs)
        # --- отталкивание (открывается улучшениями; базовые волны не толкают)
        if m['pu_push'] > 0.0:
            w.knock(e, e.x - f.x, e.y - f.y, PU_PUSH * (1.0 + m['pu_push'] / 100.0))
            self._mark_kb(p, e)
        if m['pu_pull'] > 0.0:
            w.pull(e, f.x, f.y, PU_PULL * (1.0 + m['pu_pull'] / 100.0))
        if m['pu_slow'] > 0.0:
            w.add_status(e, 'slow', PU_SLOW, 2.0, p)
        # --- «Разрушительная частота»: последовательные попадания усиливают урон цели
        if m['pu_l_freq'] > 0.0:
            k = min(12, pd.get('freq', 0) + 1)
            pd['freq'] = k
            w.hurt_enemy(e, c['dmg'] * 0.08 * k, cx.child('res'), e.x, e.y)

    def _overlaps(self, w, p, f, e):
        """Находит волны в клетках вокруг поражённой цели."""
        c = p.c
        cache = c['ov']
        cell = PU_OVERLAP_CELL
        if c['ovt'] != w.tick:
            cache = {}
            for g in w.fronts:
                if g.owner is not p or g.dist >= g.maxd:
                    continue
                x0, y0, x1, y1 = _bbox(g)
                for iy in range(int(y0 // cell), int(y1 // cell) + 1):
                    for ix in range(int(x0 // cell), int(x1 // cell) + 1):
                        cache.setdefault((ix, iy), []).append(g)
            c['ov'] = cache
            c['ovt'] = w.tick
        reach = e.r * 1.42
        nearby = set()
        for iy in range(int((e.y - reach) // cell), int((e.y + reach) // cell) + 1):
            for ix in range(int((e.x - reach) // cell), int((e.x + reach) // cell) + 1):
                nearby.update(cache.get((ix, iy), ()))
        return [g.id for g in nearby if g is not f and _band(g, e.x, e.y, e.r)]

    @staticmethod
    def _new_intersections(w, c, front, partners, x, y):
        cx, cy = int(x // PU_STAND_CELL), int(y // PU_STAND_CELL)
        seen = c['pair_zones']
        new = 0
        for partner in partners:
            a, b = (front, partner) if front < partner else (partner, front)
            key = cx, cy, a, b
            if seen.get(key, -1.0) <= w.time:
                seen[key] = w.time + PU_STAND_LIFE
                new += 1
        return new

    def _impulse(self, w, p, cx, x, y, r, dmg):
        """Точечный поражающий импульс (интерференция)."""
        if len(w.fx) < 400:
            w.fx.append(('pulse', x, y, r, 1))
        for o in self._near(w, p, x, y, r):
            w.hurt_enemy(o, dmg, cx.child('res'), o.x, o.y)

    def _standing(self, w, p, cx, x, y, r, stacks=1):
        """Пересечения в одной клетке добавляют урон существующему неподвижному полю."""
        c = p.c
        cell = int(x // PU_STAND_CELL), int(y // PU_STAND_CELL)
        a = c['sa'].get(cell)
        power = c['dmg'] * 0.25 * stacks
        if a is None or a.life <= 0.0:
            center_x = (cell[0] + 0.5) * PU_STAND_CELL
            center_y = (cell[1] + 0.5) * PU_STAND_CELL
            a = w.area('res', center_x, center_y, r, PU_STAND_LIFE, 0.3, ALLY, self._standing_damage,
                       owner=p, src=cx.child('res'), d={'expires': {}})
            c['sa'][cell] = a
        expiry = w.time + PU_STAND_LIFE
        expires = a.d['expires']
        expires[expiry] = expires.get(expiry, 0.0) + power
        a.life = PU_STAND_LIFE
        a.power += power
        return a

    @staticmethod
    def _standing_damage(w, a):
        expires = a.d['expires']
        while expires:
            t = next(iter(expires))
            if t > w.time:
                break
            a.power -= expires.pop(t)
        if a.power > 1e-8:
            area_damage(w, a)

    # ------------------------------------------------------------------ детонация
    def _on_res(self, w, p, cx, e, dead_ok, _c):
        """Хук 'res': событие детонации из очереди боевых событий."""
        if e is None:
            return
        pd = self._pd(e)
        if (e.fl & EF_DEAD) and not dead_ok and not pd.get('force'):
            return                      # цель погибла раньше — детонации не будет
        if not pd.get('sched'):
            return                      # событие уже обработано
        pd['sched'] = 0
        pd['force'] = 0
        c = p.c
        m = p.mods
        x, y = e.x, e.y
        r = PU_BLAST_R
        dmg = c['blast_dmg']
        thr = c['res_thr']
        st = e.st.get('res') if e.st is not None else None
        over = 0
        if st is not None:
            over = max(0, st[2] - thr)
        # «Сверхкритическое состояние»: излишки резонанса усиливают взрыв
        if m['pu_l_super'] > 0.0:
            dmg *= 1.0 + m['pu_l_super'] * 0.12 * over
        # «Коллективные колебания»: заражённые соседи усиливают детонацию
        if m['pu_l_collective'] > 0.0:
            nb = self._res_neighbors(w, p, x, y, r)
            dmg *= 1.0 + min(0.4, nb * 0.08)
        # «Абсолютный резонанс»: следующие детонации той же цепочки сильнее
        chain = cx.chain
        cnt = c['chcnt'].get(chain, 0) + 1
        if len(c['chcnt']) > 64:
            c['chcnt'] = {chain: cnt}
        else:
            c['chcnt'][chain] = cnt
        if m['pu_l_absolute'] > 0.0:
            dmg *= 1.0 + m['pu_l_absolute'] * 0.15 * (cnt - 1)
        # детонация: урон самому противнику и окружающим врагам
        w.explode(x, y, r, dmg, cx, kind=2)
        # сброс резонанса (остаток сохраняется с улучшением)
        residual = over if m['pu_res_save'] > 0.0 else 0
        if not (e.fl & EF_DEAD):
            w.clear_status(e, 'res')
            if residual > 0:
                w.add_status(e, 'res', 1.0, c['res_time'], p, stacks=residual)
        pd['mark'] = residual
        # распространение резонанса (цепные реакции)
        gain = int(m['pu_spread']) + int(m['pu_l_chain'])
        if gain > 0 and cx.depth < MAX_CHAIN_DEPTH - 1:
            self._spread(w, p, cx, x, y, r * 1.25, gain)
        # «Гравитационная аномалия»: детонация притягивает соседей
        if m['pu_l_gravity'] > 0.0:
            for o in self._near(w, p, x, y, r):
                if o is e:
                    continue
                w.pull(o, x, y, 420.0)
        # «Замкнутый контур»: детонация создаёт дополнительную волну.
        # Бюджеты: не чаще PU_CIRCUIT_IV секунд, не больше PU_CIRCUIT_MAX живых волн
        # и не больше PU_CIRCUIT_GEN поколений внутри одной цепочки реакций.
        if m['pu_l_circuit'] > 0.0 and cx.depth < MAX_CHAIN_DEPTH:
            cgen = c['cg'].get(chain, 0)
            if cgen < PU_CIRCUIT_GEN:
                dx = x - p.x
                dy = y - p.y
                ang = atan2(dy, dx) if (dx or dy) else p.aim
                wv = self._wave(w, p, ang, x, y, PU_CIRCLE_DMG, 0, chain, depth=cx.depth, kind='circuit')
                if wv is not None:
                    if len(c['cg']) > 64:
                        c['cg'] = {}
                    c['cg'][chain] = cgen + 1
        # повторный взрыв
        if m['pu_repeat'] > 0.0:
            c['tmr'].append([PU_REPEAT_DELAY, 'boom', (x, y, r, dmg * PU_REPEAT_DMG, cx)])

    def _res_neighbors(self, w, p, x, y, r):
        """Сколько соседей заражено резонансом."""
        n = 0
        for o in self._near(w, p, x, y, r):
            st = o.st.get('res') if o.st is not None else None
            if st is not None and st[2] > 0:
                n += 1
        return n

    def _spread(self, w, p, cx, x, y, r, gain):
        """Распространение резонанса: заражает соседей и запускает цепные детонации."""
        c = p.c
        thr = c['res_thr']
        for o in self._near(w, p, x, y, r):
            w.add_status(o, 'res', 1.0, c['res_time'], p, stacks=gain)
            st = o.st.get('res') if o.st is not None else None
            n = st[2] if st else 0
            pd = self._pd(o)
            if n >= thr and n > pd.get('mark', 0) and not pd.get('sched'):
                pd['sched'] = 1
                w.emit('res', p, cx.child('res'), o, 0, 0)

    # ------------------------------------------------------------------ убийства
    def _on_kill(self, w, p, cx, e, info, _b):
        m = p.mods
        if m['pu_charge_kill'] > 0.0:
            self._give_charge(p, int(m['pu_charge_kill']))
        if m['pu_death'] <= 0.0:
            return
        st = e.st.get('res') if e.st is not None else None
        if st is None or st[2] < 1:
            return
        pd = self._pd(e)
        if pd.get('sched'):
            pd['force'] = 1         # уже запланированная детонация сработает на месте гибели
            return
        pd['sched'] = 1
        # предсмертная детонация: враг детонирует уже после гибели
        w.emit('res', p, cx.child('res'), e, 1, 0)

    def _give_charge(self, p, n):
        lst = p.c['chg']
        for _ in range(n):
            for i in range(len(lst)):
                if lst[i] > 0.0:
                    lst[i] = 0.0
                    break

    # ------------------------------------------------------------------ отражённые снаряды
    def _on_shot(self, w, p, cx, pr):
        """«Абсолютный реверс»: отражённые снаряды наследуют совместимые модификации."""
        if p.mods['pu_l_reverse'] <= 0.0:
            return
        if cx is None or cx.origin != 'reflect':
            return
        pr.dmg *= 1.0 + p.mods['pu_l_reverse'] * 0.25
        d = pr.d
        if d is None:
            d = pr.d = {}
        d['status'] = (('burn', 5.0, 3.0),)

    def _on_phit(self, w, p, cx, pr, e, real):
        """Отражённый снаряд накладывает резонанс так же, как волна."""
        if p.mods['pu_l_reverse'] <= 0.0:
            return
        if cx is None or cx.origin != 'reflect':
            return
        c = p.c
        pd = self._pd(e)
        w.add_status(e, 'res', 1.0, c['res_time'], p, stacks=c['res_gain'])
        st = e.st.get('res') if e.st is not None else None
        n = st[2] if st else 0
        if n >= c['res_thr'] and n > pd.get('mark', 0) and not pd.get('sched'):
            pd['sched'] = 1
            w.emit('res', p, cx.child('res'), e, 0, 0)

    def _on_intercept(self, w, p, cx, x, y, n):
        """«Защитный резонанс»: отражённые и уничтоженные снаряды дают защитный импульс."""
        if p.mods['pu_l_guard'] <= 0.0:
            return
        amt = 4.0 * p.mods['pu_l_guard'] * n
        if amt <= 0.0:
            return
        w.add_barrier(p, amt)
        for q in w.plist:
            if q is p or q.downed or q.dead or not q.online:
                continue
            if (q.x - x) ** 2 + (q.y - y) ** 2 < 260.0 ** 2:
                w.add_barrier(q, amt * 0.5)

    # ------------------------------------------------------------------ ПКМ: Сингулярность
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['sing_cd']):
            return
        x, y = self._sing_point(p)
        cx = ctx(w, p, 'alt')
        w.area('pull', x, y, c['sing_r'], c['sing_time'], 0.2, ALLY, area_pull, power=PU_SING_PULL,
               owner=p, src=cx, d={'stop': 30.0})
        w.fx.append(('text', p.x, p.y, 'Сингулярность', 0))

    def _sing_point(self, p):
        """Точка Сингулярности: курсор (если он далеко от игрока) или сам Пушер."""
        ax, ay = p.ax, p.ay
        if (ax or ay) and (ax - p.x) ** 2 + (ay - p.y) ** 2 > 100.0 ** 2:
            return ax, ay
        return p.x, p.y

    # ------------------------------------------------------------------ Shift: Реверс
    def shift(self, w, p):
        c = p.c
        if not cast(w, p, 'shift', c['rev_cd']):
            return
        cx = ctx(w, p, 'shift')
        mul = 1.0 + p.mods['pu_rev_mul'] / 100.0
        n = w.reflect_bullets(p.x, p.y, c['rev_r'], cx, mul)
        if n and p.hooks.get('intercept'):
            w.emit('intercept', p, cx, p.x, p.y, n)
        w.fx.append(('text', p.x, p.y, 'Реверс', 0))

    # ------------------------------------------------------------------ прочие механики
    def _clear_bullets(self, w, p):
        """Волны уничтожают вражеские снаряды в своём фронте."""
        bullets = w.eb
        if not bullets:
            return
        cells = {}
        centers = []
        radius = PU_CLEAR_R
        for f in w.fronts:
            if f.owner is not p:
                continue
            ca = cos(f.ang)
            sa = sin(f.ang)
            for k in (-0.6, 0.0, 0.6):
                lx = k * f.width
                px = f.x + ca * f.dist - sa * lx
                py = f.y + sa * f.dist + ca * lx
                index = len(centers)
                centers.append([px, py, 0])
                for iy in range(int((py - radius) // radius), int((py + radius) // radius) + 1):
                    for ix in range(int((px - radius) // radius), int((px + radius) // radius) + 1):
                        cells.setdefault((ix, iy), []).append(index)
        if not centers:
            return
        radius2 = radius * radius
        for i in range(len(bullets) - 1, -1, -1):
            b = bullets[i]
            for index in cells.get((int(b.x // radius), int(b.y // radius)), ()):
                info = centers[index]
                dx, dy = b.x - info[0], b.y - info[1]
                if dx * dx + dy * dy < radius2:
                    info[2] += 1
                    w._despawn_eb(i, 3)
                    break
        if p.hooks.get('intercept'):
            cx = ctx(w, p, 'wave')
            for x, y, count in centers:
                if count:
                    w.emit('intercept', p, cx, x, y, count)

    def _ally_buff(self, w, p):
        """Волны усиливают союзников (в том числе самого Пушера)."""
        c = p.c
        m = p.mods
        fronts = [f for f in w.fronts if f.owner is p]
        if not fronts:
            return
        for q in w.plist:
            if q.downed or q.dead or not q.online:
                continue
            for f in fronts:
                if not _band(f, q.x, q.y, q.r):
                    continue
                d = f.d
                hit = d.get('ally') if d is not None else None
                if hit is None:
                    hit = {}
                    if d is not None:
                        d['ally'] = hit
                if q.id in hit:
                    break
                hit[q.id] = 1
                if m['pu_l_common'] > 0.0:
                    # «Общая частота»: накопительные боевые усиления союзников
                    w.add_status(q, 'dmg_up', 0.02, 4.0, p)
                    w.add_status(q, 'rate_up', 0.02, 4.0, p)
                else:
                    w.add_status(q, 'dmg_up', 0.05, 3.0, p)
                break

    def _mark_kb(self, p, e):
        """Отмечает отброшенного врага (для столкновений)."""
        kb = p.c['kb']
        rec = kb.get(e.id)
        if rec is None:
            kb[e.id] = [e, e.x, e.y]
        else:
            rec[0] = e
            rec[1] = e.x
            rec[2] = e.y

    def _collisions(self, w, p, dt):
        """Столкновения отброшенных врагов со стенами и друг с другом."""
        c = p.c
        m = p.mods
        kb = c['kb']
        if not kb:
            return
        dmg = c['dmg'] * (0.8 + m['pu_crash'] * 0.6 + m['pu_l_kinetic'] * 0.8)
        cx = ctx(w, p, 'wave')
        out = c['q']
        dead = []
        for eid, rec in kb.items():
            e = rec[0]
            if e.fl & EF_DEAD:
                dead.append(eid)
                continue
            dx = e.x - rec[1]
            dy = e.y - rec[2]
            moved = sqrt(dx * dx + dy * dy)
            spd = sqrt(e.kbx * e.kbx + e.kby * e.kby)
            exp = spd * dt
            hit = False
            if spd > 120.0 and exp > 0.5 and moved < exp * 0.35:
                hit = True           # упёрся в стену
            else:
                del out[:]
                w.hash.query(e.x, e.y, e.r + 34.0, out)
                for o in out:
                    if o is e or (o.fl & EF_DEAD) or o.id not in kb:
                        continue
                    ox = e.x - o.x
                    oy = e.y - o.y
                    rr = e.r + o.r
                    if ox * ox + oy * oy < rr * rr:
                        hit = True
                        break
            if hit:
                w.hurt_enemy(e, dmg, cx, e.x, e.y)
                e.kbx *= 0.2
                e.kby *= 0.2
            rec[1] = e.x
            rec[2] = e.y
        for eid in dead:
            kb.pop(eid, None)

    # ------------------------------------------------------------------ вспомогательное
    def _pd(self, e):
        """Личный словарь Пушера на противнике."""
        d = e.d
        if d is None:
            d = e.d = {}
        pd = d.get('pu')
        if pd is None:
            pd = d['pu'] = {}
        return pd

    def _near(self, w, p, x, y, r):
        """Противники в радиусе (без повторов: крупные противники лежат в нескольких клетках)."""
        out = p.c['q']
        w.enemies_in(x, y, r, out)
        res = []
        seen = set()
        for o in out:
            if o.id in seen:
                continue
            seen.add(o.id)
            res.append(o)
        return res

    def _ready(self, lst):
        n = 0
        for v in lst:
            if v <= 0.0:
                n += 1
        return n

    # ------------------------------------------------------------------ интерфейс
    def card_extra(self, w, p):
        c = p.c
        return (('Зарядов', '%d / %d' % (self._ready(c['chg']), c['chg_max'])),
                ('Порог резонанса', c['res_thr']),
                ('Урон волны', round(c['dmg'], 1)),
                ('Урон детонации', round(c['blast_dmg'], 1)))

    def hud(self, w, p):
        c = p.c
        lst = c['chg']
        ready = self._ready(lst)
        prog = 0.0
        if ready < c['chg_max']:
            best = 0.0
            for v in lst:
                if v > best:
                    best = v
            prog = 1.0 - best / max(0.01, c['chg_time'])
        return (ready, c['chg_max'], prog, 0.0)


register_class(Pusher())
