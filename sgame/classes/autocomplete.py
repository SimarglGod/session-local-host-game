# -*- coding: utf-8 -*-
"""Автокомплит — атакующий класс с автоматизацией.

Базовые способности:
  * ЛКМ — медленные гарантированно самонаводящиеся ракеты, проходящие сквозь стены
    (PF_GHOST + PF_HOMING). При гибели цели снаряд перенаводится на другую.
    Стрельба тратит небольшое число индивидуально восстанавливающихся зарядов
    (не магазин): каждый заряд восстанавливается сам по себе.
  * ПКМ «Выполнить всё» — массовый залп самонаводящихся ракет по всем направлениям.
  * Shift «Skip» — короткая телепортация (в том числе сквозь стены), если конечная
    точка доступна.

Дроны не входят в базовую механику класса: они открываются улучшениями, живут
как сопровождающие владельца агенты (AS_ASSAULT | AS_FOLLOW) и управляются
в tick() этого класса — независимыми агентами Оркестратора они не становятся.
"""
from collections import deque

from ..config import DT, MAX_PROJECTILES
from ..defs import EF_DEAD, PF_GHOST, PF_HOMING, PF_HYPNO, pk
from ..units import AS_ASSAULT, AS_FOLLOW
from ..util import TAU, atan2, cos, sin
from ..abilities import notice
from .base import ClassDef, cast, ctx, register_class

# ---------------------------------------------------------------------- виды снарядов
P_AC = pk('acmissile', 6, 'rocket', '#5cc8ff')
P_AC_BULK = pk('acburst', 7, 'rocket', '#a8e8ff')

# ---------------------------------------------------------------------- числа класса
AC_BASE_DMG = 22.0        # базовый урон ракеты
AC_RATE = 2.0             # базовая скорострельность (залпов в секунду)
AC_SPEED = 430.0          # медленная скорость ракет
AC_LIFE = 2.4             # время жизни ракеты (умножается на дальность)
AC_TURN = 5.0             # скорость самонаведения, рад/с
AC_CHARGE_TIME = 1.5     # восстановление одного заряда, с
AC_TARGET_R = 760.0       # радиус поиска цели
AC_RETARGET_R = 620.0     # радиус поиска новой цели после гибели прежней
AC_ALL_CD = 12.0          # перезарядка «Выполнить всё»
AC_ALL_N = 10             # число ракет в «Выполнить всё»
AC_SKIP_CD = 5.0          # перезарядка Skip
AC_SKIP_DIST = 280.0      # дальность Skip
AC_AUTO_INT = 1.6         # интервал автоматических атак, с
AC_AUTO_DMG = 0.9         # урон автоматической атаки от урона обычной ракеты
AC_DRONE_DMG = 13.0       # базовый урон дрона
AC_DRONE_HP = 46.0        # базовое здоровье дрона
AC_DRONE_LEASH = 300.0    # на каком расстоянии дрон возвращается к владельцу
AC_DRONE_RNG = 2000.0     # «дальность» дрона: держит его у владельца (обход пробела ядра)
AC_DRONE_ORBIT = 78.0     # радиус орбиты дрона вокруг владельца
AC_DRONE_SPIN = 0.7       # скорость вращения дрона по орбите, рад/с
AC_DRONE_BUILD = 3.0      # время восстановления потерянного дрона, с
AC_DRONE_AUTO = 1.5       # период самонаводящихся ракет дрона (распределённые вычисления)
AC_CHAIN_R = 190.0        # радиус цепной молнии
AC_HYPNO_DUR = 3.0        # базовая длительность гипноза

# ---------------------------------------------------------------------- бюджет производных объектов
# Таланты «Самовоспроизводящийся алгоритм», «Защитная сеть» и обычное улучшение «Ответные
# атаки» создают ДОПОЛНИТЕЛЬНЫЕ ракеты, и их количество зависит не от действий игрока, а от
# числа убийств и перехватов — то есть от плотности боя. В сценарии с 300 противниками каскад
# «убийство → ракета → убийство → ракета» разгоняет число снарядов до тысяч: каждая такая
# ракета стоит отдельного тика в step_projectiles (у самонаводящихся — ещё и запись в снимок
# состояния), и сервер начинает пропускать бюджет 30 тиков/с.
# Производные ракеты сверх мгновенного бюджета ждут выпуска в очереди.

_SHOT_FIXED = False


def ensure_core_shot_fix():
    """Временные заплатки ядра, без которых механика гипноза не работает (см. отчёт).

    1. sgame/enemies/core.py: enemy_shot() передаёт ctx дважды, если противник загипнотизирован
       (`self.efire(..., ctx=e.ctx, **kw)` и `kw['ctx']` → TypeError).
       Нужная правка ядра: `ctx=kw.pop('ctx', e.ctx)`.
    2. sgame/combat.py: hurt_dev() получает не Dev, а противника — загипнотизированная «ракета»
       атакует других противников и передаёт их в hurt_dev → AttributeError: у Enemy нет hit_t.

    Обычные пути не меняются: выстрел без гипноза уходит в исходный метод ядра,
    hurt_dev с настоящим Dev — тоже. Заплатки снимаются, когда правки попадут в ядро.
    """
    global _SHOT_FIXED
    if _SHOT_FIXED:
        return
    from ..combat import CombatMixin
    from ..enemies.core import EnemyMixin
    from ..entities import Ctx, Dev, Enemy
    orig_shot = EnemyMixin.enemy_shot
    orig_hurt_dev = CombatMixin.hurt_dev

    def enemy_shot(self, e, kind, ang, spd, dmg=None, **kw):
        st = e.st
        hyp = st.get('hypno') if st else None
        if hyp is None:
            return orig_shot(self, e, kind, ang, spd, dmg=dmg, **kw)
        kw['fl'] = kw.get('fl', 0) | PF_HYPNO
        kw['ctx'] = Ctx(hyp[3], 'hypno')
        return self.efire(kind, e.x + cos(ang) * e.r, e.y + sin(ang) * e.r,
                          cos(ang) * spd, sin(ang) * spd,
                          e.dmg if dmg is None else dmg, src=e, ctx=kw.pop('ctx', e.ctx), **kw)

    def hurt_dev(self, d, dmg, ctx=None):
        if type(d) is not Dev:
            if isinstance(d, Enemy):
                return self.hurt_enemy(d, dmg, ctx, d.x, d.y)
            return 0.0
        return orig_hurt_dev(self, d, dmg, ctx)

    if not getattr(orig_shot, '_ac_fix', False):
        enemy_shot._ac_fix = True
        EnemyMixin.enemy_shot = enemy_shot
    if not getattr(orig_hurt_dev, '_ac_fix', False):
        hurt_dev._ac_fix = True
        CombatMixin.hurt_dev = hurt_dev
    _SHOT_FIXED = True


def _msl_tick(w, pr, dt):
    """Собственное обновление ракеты: поиск новой цели и предиктивный бонус урона.

    Ядро вызывает эту функцию для каждой ракеты класса каждый тик (флаг PF_CUSTOM), поэтому
    здесь важна скорость: все ключи словаря d заполняются заранее (без .get в горячем пути),
    а предиктивный расчёт выполняется только при включённом таланте.
    """
    d = pr.d
    t = pr.tgt
    if t is None or t.dead or (t.fl & EF_DEAD):
        # прежняя цель погибла: ищем новую в радиусе класса (ядро ищет в 460 px)
        nt = w.nearest_enemy(pr.x, pr.y, d['rr'])
        if nt is None:
            return
        pr.tgt = nt
        t = nt
        d['tt'] = 0.0
        d['tg'] = nt.id
    elif d['tg'] != t.id:
        # сменилась цель — отсчёт преследования сбрасывается
        d['tg'] = t.id
        d['tt'] = 0.0
    if not d['pd']:
        return
    # предиктивный алгоритм: долгое преследование одной цели усиливает снаряд
    tt = d['tt'] + dt
    d['tt'] = tt
    k = 1.0 + 0.12 * min(4, int(tt * 1.6666666667))
    if k > d['pk']:
        d['pk'] = k
        pr.dmg = d['dm0'] * k


class AutoComplete(ClassDef):
    id = 'autocomplete'
    name = 'Автокомплит'
    color = '#3b82f6'
    desc = ('Атакующий класс с автоматизацией: медленные самонаводящиеся ракеты сквозь стены, '
            'индивидуальные заряды, «Выполнить всё» и Skip.')
    role = 'Атака'
    base = dict(max_hp=100.0, armor=8.0, regen=0.6, speed=245.0, mag=0.0, charges=3.0, proj_count=1)
    keys = ('ac_missile_dmg', 'ac_turn', 'ac_retarget', 'ac_extra_missiles', 'ac_repeat', 'ac_all_cd', 'ac_all_extra',
            'ac_all_dmg', 'ac_skip_cd', 'ac_skip_dist', 'ac_chain', 'ac_chain_dmg', 'ac_hypno', 'ac_hypno_dur',
            'ac_drone', 'ac_drones', 'ac_drone_dmg', 'ac_drone_hp', 'ac_elite', 'ac_auto', 'ac_auto_rate',
            'ac_auto_dmg', 'ac_intercept', 'ac_intercept_r', 'ac_retaliate', 'ac_respawn', 'ac_collective',
            'ac_distributed', 'ac_mass_hypno', 'ac_autonomous', 'ac_permanent', 'ac_predictive', 'ac_async',
            'ac_evolution', 'ac_supercomp', 'ac_adaptive', 'ac_defnet', 'ac_overload', 'ac_continuous')
    cds = {'alt': AC_ALL_CD, 'shift': AC_SKIP_CD, 'q': 0.0}

    # ------------------------------------------------------------------ состояние
    def init(self, w, p):
        c = p.c
        c['chg'] = [0.0] * max(1, int(p.s.get('charges', 3.0)))
        c['fcd'] = 0.0
        c['over'] = 0.0        # избыточное восстановление зарядов
        c['auto_t'] = 0.0
        c['drones'] = []
        c['hyp'] = {}          # id загипнотизированного противника -> [враг, базовый урон]
        c['solo'] = 0          # сколько противников рядом
        c['haste'] = 0.0       # ускорение автоматических атак после убийств
        c['t_tgt'] = 0.0
        c['t_int'] = 0.0
        c['t_mh'] = 0.0
        c['derived'] = deque()
        c['repeat'] = deque()

    def recalc(self, w, p):
        c = p.c
        m = p.mods
        c['chg_max'] = max(1, int(p.s['charges']))
        c['dmg'] = AC_BASE_DMG * p.s['dmg'] * (1.0 + m['ac_missile_dmg'] / 100.0)
        c['rate'] = AC_RATE * p.s['rate']
        c['speed'] = AC_SPEED * p.s['proj_speed']
        c['life'] = AC_LIFE * p.s['range']
        c['size'] = p.s['proj_size']
        c['turn'] = AC_TURN * (1.0 + m['ac_turn'] / 100.0)
        # скорострельность ускоряет и цикл стрельбы, и восстановление зарядов
        c['chg_time'] = AC_CHARGE_TIME / max(0.05, p.s['charge_regen'] * p.s['rate'])
        c['extra'] = int(m['ac_extra_missiles'])
        c['retarget'] = AC_RETARGET_R + m['ac_retarget'] * 80.0
        c['all_cd'] = AC_ALL_CD / (1.0 + m['ac_all_cd'] / 100.0)
        c['all_n'] = AC_ALL_N + int(m['ac_all_extra'])
        c['all_dmg'] = 1.0 + m['ac_all_dmg'] / 100.0
        c['skip_cd'] = AC_SKIP_CD / (1.0 + m['ac_skip_cd'] / 100.0)
        c['skip_dist'] = AC_SKIP_DIST * (1.0 + m['ac_skip_dist'] / 100.0)
        lst = c.get('chg')
        if lst is None:
            lst = c['chg'] = []
        while len(lst) < c['chg_max']:
            lst.append(0.0)
        del lst[c['chg_max']:]

    # ------------------------------------------------------------------ тик
    def tick(self, w, p, dt):
        c = p.c
        m = p.mods
        repeats = c['repeat']
        while repeats and repeats[0][0] <= w.time:
            at, count = repeats.popleft()
            if w.time - at > 0.25:
                continue
            targets = self._targets(w, p)
            targets = targets[1:] + targets[:1]
            self.volley(w, p, count, targets[0] if targets else None, c['dmg'], 'repeat', targets)
            w.fx.append(('pulse', p.x, p.y, 53.0, 1))
        if c['fcd'] > 0.0:
            c['fcd'] -= dt
        # --- индивидуальное восстановление зарядов
        lst = c['chg']
        for i in range(len(lst)):
            v = lst[i] - dt
            if v <= 0.0:
                c['over'] += -v      # избыток восстановления
                v = 0.0
            lst[i] = v
        if m['ac_permanent'] and c['over'] >= c['chg_time']:
            c['over'] -= c['chg_time']
            self.auto_shot(w, p)
        # --- число противников рядом (для «интеллектуальной концентрации»)
        c['t_tgt'] -= dt
        if c['t_tgt'] <= 0.0:
            c['t_tgt'] = 0.25
            c['solo'] = self._count(w, p, AC_TARGET_R)
        # --- автоматические атаки
        if m['ac_auto'] > 0.0:
            c['auto_t'] -= dt
            if c['auto_t'] <= 0.0:
                c['auto_t'] = self.auto_interval(w, p)
                self.auto_shot(w, p)
        # --- дроны
        if m['ac_drones'] > 0.0 or c['drones']:
            self.step_drones(w, p, dt)
        # --- гипноз
        if c['hyp']:
            self.step_hypno(w, p)
        # --- перехват вражеских снарядов
        if m['ac_intercept'] > 0.0:
            c['t_int'] -= dt
            if c['t_int'] <= 0.0:
                c['t_int'] = 0.25
                w.clear_enemy_bullets(p.x, p.y, 120.0 + m['ac_intercept_r'], ctx(w, p, 'auto'))
        # --- распространение гипноза атаками загипнотизированных
        if m['ac_mass_hypno']:
            c['t_mh'] -= dt
            if c['t_mh'] <= 0.0:
                c['t_mh'] = 0.2
                self.spread_hypno(w, p)
        if c['haste'] > 0.0:
            c['haste'] -= dt
        pending = c['derived']
        while pending and len(w.pb) < MAX_PROJECTILES:
            x, y, ang, dmg, tgt, tid, cx, auto = pending.popleft()
            if tgt is not None and (tgt.dead or tgt.id != tid):
                tgt = None
            self.fire_missile(w, p, x, y, ang, dmg, tgt, cx, auto)

    def derived_missile(self, w, p, x, y, ang, dmg, tgt, cx, auto=False):
        """Откладывает пуск только при заполнении общего пула снарядов."""
        pending = p.c['derived']
        if not pending and len(w.pb) < MAX_PROJECTILES:
            self.fire_missile(w, p, x, y, ang, dmg, tgt, cx, auto)
        else:
            pending.append((x, y, ang, dmg, tgt, tgt.id if tgt is not None else 0, cx, auto))

    # ------------------------------------------------------------------ ЛКМ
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
            notice(w, p, 'Ракетные заряды восстанавливаются')
            return
        # список целей запрашивается один раз и переиспользуется залпом (было два запроса хеша)
        cands = self._targets(w, p)
        if not cands:
            notice(w, p, 'Нет врагов в зоне поиска ракет')
            return
        tgt = cands[0]
        n = max(1, int(p.s['proj_count'])) + c['extra']
        c['fcd'] = max(DT, 1.0 / max(0.05, c['rate']))
        lst[bi] = c['chg_time']
        self.volley(w, p, n, tgt, c['dmg'], 'primary', cands)
        repeat = int(p.mods['ac_repeat'])
        if repeat:
            c['repeat'].append((w.time + 0.18, repeat))
        if p.hooks.get('attack'):
            w.emit('attack', p, ctx(w, p, 'primary'), n, 0, 0)
        # асинхронное выполнение: ручной залп может создать бесплатную автоатаку
        if p.mods['ac_async'] and w.rnd.random() < 0.25:
            self.auto_shot(w, p)

    # ------------------------------------------------------------------ ПКМ: «Выполнить всё»
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['all_cd']):
            return
        n = c['all_n']
        dmg = c['dmg'] * c['all_dmg']
        cands = self._targets(w, p)
        first = cands[0] if cands else None
        cx = ctx(w, p, 'alt')          # один контекст на весь залп
        for i in range(n):
            a = p.aim + i * TAU / n
            tgt = cands[i] if i < len(cands) else first
            self.fire_missile(w, p, p.x + cos(a) * 20.0, p.y + sin(a) * 20.0, a, dmg, tgt, cx, False, True)
        if p.hooks.get('attack'):
            w.emit('attack', p, ctx(w, p, 'alt'), n, 0, 0)

    # ------------------------------------------------------------------ Shift: Skip
    def shift(self, w, p):
        c = p.c
        if p.cd['shift'] > 0.0:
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
        base = atan2(dy, dx)
        nav = w.nav
        dist = c['skip_dist']
        dest = None
        for dd in (1.0, 0.8, 0.6):
            for da in (0.0, 0.45, -0.45, 0.95, -0.95, 1.7, -1.7):
                a = base + da
                x = p.x + cos(a) * dist * dd
                y = p.y + sin(a) * dist * dd
                if nav.is_free(x, y, p.r):
                    dest = (x, y)
                    break
            if dest is not None:
                break
        if dest is None:
            notice(w, p, 'Нет свободной точки для Skip')
            return
        if not cast(w, p, 'shift', c['skip_cd']):
            return
        if w.teleport(p, dest[0], dest[1]):
            p.inv = max(p.inv, 0.2)

    # ------------------------------------------------------------------ стрельба
    def volley(self, w, p, n, first, dmg, origin, cands=None):
        """Залп самонаводящихся ракет: по возможности разные цели.

        cands — уже найденные цели (список отсортирован по расстоянию); если не передан,
        цели запрашиваются сами."""
        if cands is None:
            cands = self._targets(w, p)
        cx = ctx(w, p, origin)      # один контекст на весь залп
        for i in range(n):
            a = p.aim + (i - (n - 1) * 0.5) * 0.14
            tgt = cands[i] if i < len(cands) else first
            self.fire_missile(w, p, p.x + cos(a) * 18.0, p.y + sin(a) * 18.0, a, dmg, tgt, cx, False)

    def fire_missile(self, w, p, x, y, ang, dmg, tgt, cx, auto=False, bulk=False):
        """Создаёт самонаводящуюся ракету, проходящую сквозь стены.

        Словарь d заполняется сразу всеми ключами: его читает _msl_tick каждый тик для каждой
        ракеты, поэтому в нём не должно быть .get() и лишних проверок."""
        c = p.c
        m = p.mods
        d = {'ac': 1, 'rr': c['retarget'], 'dm0': dmg, 'tt': 0.0, 'tg': -1, 'pk': 1.0,
             'auto': 1 if auto else 0, 'pd': 1 if m['ac_predictive'] else 0,
             'tick': _msl_tick}
        kind = P_AC_BULK if bulk else P_AC
        w.fire(kind, x, y, cos(ang) * c['speed'], sin(ang) * c['speed'], dmg, cx,
               r=6.0 * c['size'], life=c['life'], fl=PF_GHOST | PF_HOMING, tgt=tgt, turn=c['turn'], d=d)

    def auto_shot(self, w, p):
        """Бесплатный автоматический выстрел (не расходует заряд)."""
        c = p.c
        m = p.mods
        tgt = w.nearest_enemy(p.x, p.y, AC_TARGET_R)
        if tgt is None:
            return
        dmg = c['dmg'] * AC_AUTO_DMG * (1.0 + m['ac_auto_dmg'] / 100.0)
        cx = ctx(w, p, 'auto')
        a = p.aim
        self.fire_missile(w, p, p.x + cos(a) * 18.0, p.y + sin(a) * 18.0, a, dmg, tgt, cx, True)

    def auto_interval(self, w, p):
        c = p.c
        m = p.mods
        it = AC_AUTO_INT / max(0.05, p.s['rate'] * (1.0 + m['ac_auto_rate'] / 100.0))
        if c['haste'] > 0.0:
            it *= 0.55
        return max(0.15, it)

    # ------------------------------------------------------------------ дроны
    def step_drones(self, w, p, dt):
        c = p.c
        m = p.mods
        elite = int(m['ac_elite'])
        want = max(1, int(m['ac_drones']) - elite) if m['ac_drones'] > 0.0 else 0
        lst = c['drones']
        alive = [a for a in lst if not a.dead]
        if len(alive) != len(lst):
            c['drones'] = alive
        while len(alive) > want:
            # лишние дроны (элитные дроны сокращают число) — снимаем
            a = alive.pop()
            w.hurt_unit(a, a.hp + 1.0, None)
        lost = want - len(alive)
        if lost > 0:
            if c.get('dr_built', 0) < want:
                # первичная сборка — сразу
                while len(alive) < want:
                    alive.append(self.spawn_drone(w, p))
            else:
                # дрон не восстанавливается мгновенно: пока он строится, оставшиеся сильнее
                c['dr_wait'] = c.get('dr_wait', 0.0) + dt
                if c['dr_wait'] >= AC_DRONE_BUILD:
                    c['dr_wait'] = 0.0
                    while len(alive) < want:
                        alive.append(self.spawn_drone(w, p))
        else:
            c['dr_wait'] = 0.0
        n = len(alive)
        if not n:
            return
        k_col = 1.0 + (0.06 * (n - 1) if m['ac_collective'] else 0.0)
        r_col = 1.0 + (0.05 * (n - 1) if m['ac_collective'] else 0.0)
        k_sup = 1.0 + (0.18 * max(0, want - n) if m['ac_supercomp'] else 0.0)
        ne = c['solo']
        k_ad = 1.0
        r_ad = 1.0
        if m['ac_adaptive']:
            if ne <= 3:
                k_ad = 1.3
            elif ne >= 8:
                r_ad = 1.2
        base = AC_DRONE_DMG * p.s['dmg'] * (1.0 + m['ac_drone_dmg'] / 100.0) * (1.0 + 0.75 * elite)
        max_hp = AC_DRONE_HP * (1.0 + m['ac_drone_hp'] / 100.0) * (1.0 + 0.5 * elite)
        for a in alive:
            a.d['elite_drone'] = bool(elite)
            if a.max_hp != max_hp:
                a.hp = max(1.0, min(max_hp, a.hp + max_hp - a.max_hp))
                a.max_hp = max_hp
            a.dmg = base * k_col * k_sup * k_ad * (1.0 + 0.08 * a.lvl)
            a.rate = a.d.get('rate', 2.0) * r_col * r_ad
            # сопровождение: дрон держится на орбите вокруг владельца
            d = a.d
            ang = d.get('ang', 0.0) + dt * AC_DRONE_SPIN
            d['ang'] = ang
            tx = p.x + cos(ang) * AC_DRONE_ORBIT
            ty = p.y + sin(ang) * AC_DRONE_ORBIT
            a.x += (tx - a.x) * 0.12
            a.y += (ty - a.y) * 0.12
            dx = p.x - a.x
            dy = p.y - a.y
            if dx * dx + dy * dy > AC_DRONE_LEASH * AC_DRONE_LEASH:
                a.x += dx * 0.3
                a.y += dy * 0.3
            if m['ac_distributed']:
                d = a.d
                d['at'] = d.get('at', 0.0) - dt
                if d['at'] <= 0.0:
                    d['at'] = AC_DRONE_AUTO
                    tgt = w.nearest_enemy(a.x, a.y, 520.0)
                    if tgt is not None:
                        cx = ctx(w, p, 'drone')
                        cx.unit = a
                        ang = atan2(tgt.y - a.y, tgt.x - a.x)
                        self.fire_missile(w, p, a.x + cos(ang) * 12.0, a.y + sin(ang) * 12.0, ang,
                                          a.dmg * 1.2, tgt, cx, False)

    def spawn_drone(self, w, p):
        c = p.c
        m = p.mods
        elite = int(m['ac_elite'])
        a = w.spawn_agent(p, AS_ASSAULT | AS_FOLLOW, p.x + w.rnd.uniform(-50.0, 50.0),
                          p.y + w.rnd.uniform(-50.0, 50.0), AS_FOLLOW, follow=p)
        a.name = 'Дрон'
        a.lvl = 0
        a.d['ac'] = 1
        a.d['at'] = w.rnd.uniform(0.2, 0.8)
        a.d['rate'] = a.rate
        a.d['ang'] = w.rnd.uniform(0.0, TAU)
        # Большая «дальность» держит агента рядом с владельцем и заодно обходит
        # пробел в ядре: у Agent нет поля los, а units.py читает a.los для целей
        # дальше 0,85*rng (см. отчёт: требуется 'los' в __slots__ Agent).
        a.rng = AC_DRONE_RNG
        a.max_hp = a.hp = AC_DRONE_HP * (1.0 + m['ac_drone_hp'] / 100.0) * (1.0 + 0.5 * elite)
        a.r = 10.0 * (1.2 if elite else 1.0)
        c['drones'].append(a)
        c['dr_built'] = c.get('dr_built', 0) + 1
        return a

    # ------------------------------------------------------------------ гипноз
    def mark_hypno(self, w, p, e):
        """Запоминает загипнотизированного противника (для усилений и восстановления урона)."""
        ensure_core_shot_fix()
        h = p.c['hyp']
        if e.id not in h:
            h[e.id] = [e, e.dmg]

    def step_hypno(self, w, p):
        c = p.c
        m = p.mods
        h = c['hyp']
        for k in list(h.keys()):
            rec = h[k]
            e = rec[0]
            if e.fl & EF_DEAD or e.dead:
                del h[k]
                continue
            if not w.has_status(e, 'hypno'):
                e.dmg = rec[1]
                del h[k]
                continue
            if m['ac_overload']:
                e.dmg = rec[1] * 1.35
                w.add_status(e, 'dmg_up', 0.35, 1.2, p, set=True)

    def spread_hypno(self, w, p):
        """Атаки загипнотизированных противников иногда распространяют гипноз."""
        m = p.mods
        dur = AC_HYPNO_DUR + m['ac_hypno_dur']
        n = 0
        for b in w.eb:
            if n >= 12:
                break
            if not (b.fl & PF_HYPNO):
                continue
            n += 1
            e = w.nearest_enemy(b.x, b.y, 56.0)
            if e is None:
                continue
            if w.rnd.random() < 0.3:
                w.add_status(e, 'hypno', 1.0, dur, p)
                self.mark_hypno(w, p, e)

    # ------------------------------------------------------------------ вспомогательное
    def _targets(self, w, p):
        """Противники рядом, отсортированные по расстоянию."""
        out = []
        w.hash.query(p.x, p.y, AC_TARGET_R, out)
        lst = [e for e in out if not (e.fl & EF_DEAD)]
        if len(lst) > 1:
            lst.sort(key=lambda e: (e.x - p.x) ** 2 + (e.y - p.y) ** 2)
        return lst

    def _count(self, w, p, r):
        out = []
        w.hash.query(p.x, p.y, r, out)
        n = 0
        for e in out:
            if not (e.fl & EF_DEAD):
                n += 1
        return n

    def card_extra(self, w, p):
        c = p.c
        return (('Зарядов', c.get('chg_max', 0)),
                ('Восстановление заряда, с', round(c.get('chg_time', 0.0), 2)),
                ('Урон ракеты', round(c.get('dmg', 0.0), 1)),
                ('Дронов', len(c.get('drones', ()))))


register_class(AutoComplete())
