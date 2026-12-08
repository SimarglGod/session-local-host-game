# -*- coding: utf-8 -*-
"""Деплойер — инженерный класс со статической инфраструктурой.

ЛКМ строит сооружение в точке курсора (восстанавливающиеся строительные заряды,
развиваемый лимит сооружений), Q переключает доступный тип сооружения,
ПКМ «Разгон инфраструктуры» временно значительно усиливает все сооружения,
Shift «Резервное питание» даёт защитный барьер (мощность зависит от действующей
инфраструктуры) и повышает мобильность, E рядом с сооружением ремонтирует его
и открывает локальную модернизацию (s.lvl) за строительный заряд и время.

Собственный шаг сооружений Деплойера живёт в tick() класса: он пересчитывает
параметры сооружений (общий урон и частота игрока усиливают их), ведёт
инфраструктурную сеть (обмен целями, распределение огня, усиление брони, передача
положительных эффектов, распространение восстановления, удалённое обслуживание,
связывание участков карты), считает износ и ремонт. Никакого взаимного пересчёта
усилений: один проход за тик, сеть пересчитывается только при изменениях.
"""
from ..config import DT
from ..defs import CF_NOSTAT, EF_DEAD, P_BULLET, PF_HOMING, STATUS
from ..units import (ST_ARTY, ST_HP, ST_INTERCEPT, ST_NAMES, ST_NODE, ST_R, ST_SERVICE, ST_SHIELD,
                     ST_TURRET, ST_WALL)
from ..util import atan2, cos, sin
from ..abilities import notice
from .base import ClassDef, cast, ctx, register_class

# ---------------------------------------------------------------------- базовые числа
DP_MAX_HP = 140.0
DP_ARMOR = 20.0
DP_REGEN = 1.2
DP_SPEED = 218.0
DP_CHARGES = 3.0            # строительных зарядов
DP_CHARGE_TIME = 3.0        # восстановление одного заряда, с
DP_STRUCTS = 8              # базовый лимит сооружений
DP_BUILD_CD = 0.4           # минимальный интервал между постройками, с
DP_MIN_DIST = 100.0         # минимальная дистанция между сооружениями
DP_DEPLOY_R = 460.0         # максимальная дистанция постройки от игрока
DP_BOOST_CD = 20.0          # перезарядка «Разгона инфраструктуры», с
DP_BOOST_TIME = 8.0         # длительность разгона, с
DP_BOOST_DMG = 2.2          # множитель урона во время разгона
DP_BOOST_RATE = 1.8         # множитель скорострельности во время разгона
DP_BOOST_RNG = 1.25         # множитель дальности во время разгона
DP_RES_CD = 12.0            # перезарядка «Резервного питания», с
DP_RES_BAR = 22.0           # базовая прочность барьера «Резервного питания»
DP_RES_BAR_PER = 16.0       # прочности барьера за единицу инфраструктуры
DP_RES_SPEED = 0.45         # прирост скорости от «Резервного питания»
DP_RES_TIME = 4.0           # длительность прироста скорости, с
DP_REBUILD_TIME = 20.0
DP_REPAIR_RATE = 0.25       # доля прочности, восстанавливаемая ремонтом по E, в секунду
DP_REPAIR_R = 130.0         # радиус ремонта по E
DP_UPG_TIME = 3.0           # время локальной модернизации, с
DP_UPG_CAP = 4              # базовый предел локального уровня сооружения
DP_TEMP_CAP = 8             # отдельный предел временных турелей
DP_TURRET_HZ = 8.0          # физические снаряды одной турели в секунду
DP_OWNER_HZ = 96.0          # общий поток физических турельных выстрелов владельца
DP_TMP_LIFE = 25.0          # жизнь временной турели, с
DP_DRONE_IV = 12.0          # период создания ремонтного дрона, с
DP_DRONE_MAX = 2            # предел одновременных ремонтных дронов
DP_NET_R = 300.0            # радиус «подключения» игрока к сети
DP_TARGET_IV = 0.25         # период пересчёта целей сооружений, с
DP_LINK_IV = 0.5            # период отрисовки связей сети, с
DP_INFRA_MAX = 12.0         # предел силы инфраструктуры

# базовые параметры по типам сооружений: (урон, частота/с, дальность)
DP_BASE_DMG = (15.0, 34.0, 13.0, 9.0, 12.0, 5.0, 7.0, 0.0)
DP_BASE_RATE = (2.5, 2.5, 2.5, 1.0, 0.5, 2.0, 0.33, 1.0)
DP_BASE_RNG = (900.0, 500.0, 700.0, 240.0, 260.0, 210.0, 300.0, 0.0)
DP_TURRET_LIFE = 1.4        # время жизни снаряда турели (дальность выстрела ≈ 1250 px)
DP_TURRET_TURN = 30.0       # скорость самонаведения снаряда турели, рад/с
DP_SUPPORT = (ST_SERVICE, ST_SHIELD, ST_INTERCEPT, ST_NODE, ST_WALL)
DP_TYPE_KEY = ('dp_t_turret', 'dp_t_arty', 'dp_t_laser', 'dp_t_service',
               'dp_t_shield', 'dp_t_intercept', 'dp_t_node', 'dp_t_wall')
DP_HP_KEY = ('dp_h_turret', 'dp_h_arty', 'dp_h_laser', 'dp_h_service',
             'dp_h_shield', 'dp_h_intercept', 'dp_h_node', 'dp_h_wall')
DP_UNLOCK = (None, 'dp_u_arty', 'dp_u_laser', 'dp_u_service',
             'dp_u_shield', 'dp_u_intercept', 'dp_u_node', 'dp_u_wall')


class Deployer(ClassDef):
    id = 'deployer'
    name = 'Деплойер'
    color = '#ec4899'
    desc = ('Инженерный класс со статической инфраструктурой: строит турели, артиллерию, лазеры, '
            'станции обслуживания, генераторы щита, системы перехвата, вычислительные узлы и '
            'энергетические стены; при заполненном лимите новая постройка заменяет самую старую; '
            '«Разгон» усиливает инфраструктуру, «Резервное питание» даёт барьер по размеру построек.')
    role = 'Инфраструктура'
    primary_on_press = True
    base = dict(max_hp=DP_MAX_HP, armor=DP_ARMOR, regen=DP_REGEN, speed=DP_SPEED, mag=0.0,
                charges=DP_CHARGES, proj_count=1)
    keys = (
        # общие параметры инфраструктуры
        'dp_hp', 'dp_dmg', 'dp_rate', 'dp_range', 'dp_armor', 'dp_wear', 'dp_net',
        'dp_structs', 'dp_charges', 'dp_charge_cd', 'dp_build_cd', 'dp_min_dist',
        'dp_res_cd', 'dp_res_pow', 'dp_boost_cd', 'dp_boost_t', 'dp_boost_pow',
        'dp_lvl_cap', 'dp_upg_cd', 'dp_repair', 'dp_auto_repair', 'dp_drones',
        'dp_shutdown', 'dp_recover',
        # глобальные моды по типам сооружений
        'dp_t_turret', 'dp_t_arty', 'dp_t_laser', 'dp_t_service',
        'dp_t_shield', 'dp_t_intercept', 'dp_t_node', 'dp_t_wall',
        'dp_h_turret', 'dp_h_arty', 'dp_h_laser', 'dp_h_service',
        'dp_h_shield', 'dp_h_intercept', 'dp_h_node', 'dp_h_wall',
        # разблокировка типов
        'dp_u_arty', 'dp_u_laser', 'dp_u_service', 'dp_u_shield',
        'dp_u_intercept', 'dp_u_node', 'dp_u_wall',
        # легендарные таланты
        'dp_l_mega', 'dp_l_self', 'dp_l_infdeploy', 'dp_l_evo', 'dp_l_hot', 'dp_l_doom',
        'dp_l_cascade', 'dp_l_overdrive', 'dp_l_focus', 'dp_l_lastline', 'dp_l_grid',
        'dp_l_territory', 'dp_l_dist', 'dp_l_compute', 'dp_l_aegis',
    )
    cds = {'alt': DP_BOOST_CD, 'shift': DP_RES_CD, 'q': 0.6}

    # ------------------------------------------------------------------ состояние
    def init(self, w, p):
        c = p.c
        c['chg'] = [0.0] * max(1, int(p.s.get('charges', DP_CHARGES)))
        c['kind'] = ST_TURRET
        c['fcd'] = 0.0
        c['boost_t'] = 0.0
        c['reserve_fx'] = (0.0, 0.0)
        c['work'] = None            # [сооружение, прогресс] — локальная модернизация
        c['structs'] = []           # мои сооружения
        c['infra'] = 0.0            # сила действующей инфраструктуры
        c['tgt_t'] = 0.0
        c['link_t'] = 0.0
        c['terr_t'] = 0.0
        c['grid_t'] = 0.0
        c['aeg_t'] = 0.0
        c['node_t'] = 0.0
        c['dron_t'] = DP_DRONE_IV
        c['hot'] = []               # отложенное восстановление уничтоженных сооружений

    # ------------------------------------------------------------------ производные величины
    def recalc(self, w, p):
        c = p.c
        m = p.mods
        c['chg_max'] = max(1, int(p.s['charges'] + m['dp_charges']))
        c['chg_time'] = DP_CHARGE_TIME / (max(0.05, p.s['charge_regen']) *
                                           (1.0 + m['dp_charge_cd'] / 100.0))
        lst = c.get('chg')
        if lst is None:
            lst = c['chg'] = []
        while len(lst) < c['chg_max']:
            lst.append(0.0)
        del lst[c['chg_max']:]
        c['max_structs'] = max(1, DP_STRUCTS + int(m['dp_structs']))
        c['build_cd'] = DP_BUILD_CD / (1.0 + m['dp_build_cd'] / 100.0)
        c['min_dist'] = max(40.0, DP_MIN_DIST * (1.0 + m['dp_min_dist'] / 100.0))
        c['boost_cd'] = DP_BOOST_CD / (1.0 + m['dp_boost_cd'] / 100.0)
        c['boost_time'] = DP_BOOST_TIME * (1.0 + m['dp_boost_t'] / 100.0)
        c['res_cd'] = DP_RES_CD / (1.0 + m['dp_res_cd'] / 100.0)
        c['upg_time'] = DP_UPG_TIME / (1.0 + m['dp_upg_cd'] / 100.0)
        c['lvl_cap'] = max(1, DP_UPG_CAP + int(m['dp_lvl_cap']))
        if c.get('kind') not in self._avail(p):
            c['kind'] = ST_TURRET

    # ------------------------------------------------------------------ тик
    def tick(self, w, p, dt):
        c = p.c
        if c['fcd'] > 0.0:
            c['fcd'] -= dt
        if c['boost_t'] > 0.0:
            c['boost_t'] -= dt
            if c['boost_t'] < 0.0:
                c['boost_t'] = 0.0
        lst = c['chg']
        for i in range(len(lst)):
            v = lst[i] - dt
            lst[i] = v if v > 0.0 else 0.0
        mine = []
        for s in w.structs:
            if s.owner is p and not s.dead:
                mine.append(s)
        temporary = [s for s in mine if s.temp > 0.0 and s.kind == ST_TURRET]
        if len(temporary) > DP_TEMP_CAP:
            for old in sorted(temporary, key=lambda s: s.id)[:-DP_TEMP_CAP]:
                self._retire(w, p, old)
            mine = [s for s in mine if not s.dead]
        c['structs'] = mine
        if w.net_dirty:
            w.rebuild_networks()
        self._step_structs(w, p, dt, mine)
        c['tgt_t'] -= dt
        if c['tgt_t'] <= 0.0:
            c['tgt_t'] = DP_TARGET_IV
            self._refresh_targets(w, p, mine)
        self._links(w, p, mine)
        self._drones(w, p, dt, mine)
        self._hot(w, p, dt)
        self._talents(w, p, dt, mine)

    # ------------------------------------------------------------------ ЛКМ: строительство
    def primary(self, w, p):
        c = p.c
        if c['fcd'] > 0.0:
            return
        charge = next((i for i, t in enumerate(c['chg']) if t <= 0.0), None)
        if charge is None:
            self._notice(p, 'Строительный заряд восстанавливается')
            return
        ordinary = sorted(self._ordinary(w, p), key=lambda s: s.id)
        excess = max(0, len(ordinary) - c['max_structs'] + 1)
        temporary = excess > 0 and bool(p.mods['dp_l_infdeploy'])
        victims = ordinary[:excess] if not temporary else ()
        if temporary:
            reserve = sorted((s for s in w.structs if s.owner is p and not s.dead and s.temp > 0.0 and s.kind == ST_TURRET),
                             key=lambda s: s.id)
            victims = reserve[:max(0, len(reserve) - DP_TEMP_CAP + 1)]
        kind = ST_TURRET if temporary else c['kind']
        reason = self._placement_error(w, p, kind, victims)
        if reason:
            self._notice(p, reason)
            return
        s = w.spawn_struct(p, kind, p.ax, p.ay, temp=DP_TMP_LIFE if temporary else 0.0)
        if s is None:
            return
        for old in victims:
            self._retire(w, p, old)
        if temporary:
            s.d['tmp'] = 1
        c['chg'][charge] = c['chg_time']
        c['fcd'] = c['build_cd']
        w.fx.append(('pulse', s.x, s.y, s.r * 1.8, 1))
        if victims:
            self._notice(p, f'Заменено: {ST_NAMES[victims[0].kind]} → {ST_NAMES[kind]}')
        self._emit_attack(w, p)

    @staticmethod
    def _notice(p, msg):
        p.msgs.append({'t': 'control_notice', 'msg': msg})

    @staticmethod
    def _retire(w, p, s):
        s.dead = True
        s.tgt = None
        work = p.c.get('work')
        if work and work[0] is s:
            p.c['work'] = None
        w.net_dirty = True
        w.fx.append(('pulse', s.x, s.y, s.r * 1.4, 1))

    def dismantle(self, w, p):
        candidates = [s for s in self._ordinary(w, p)
                      if (s.x - p.ax) ** 2 + (s.y - p.ay) ** 2 <= (s.r + 10) ** 2]
        if not candidates:
            self._notice(p, 'Наведи курсор на свою постройку')
            return
        s = min(candidates, key=lambda s: ((s.x - p.ax) ** 2 + (s.y - p.ay) ** 2, s.id))
        self._retire(w, p, s)
        self._notice(p, f'Демонтировано: {ST_NAMES[s.kind]}')

    def _emit_attack(self, w, p):
        if p.hooks.get('attack'):
            w.emit('attack', p, ctx(w, p, 'primary'), 1, 0, 0)

    def _placement_error(self, w, p, kind, victims=()):
        x, y = p.ax, p.ay
        if (x - p.x) ** 2 + (y - p.y) ** 2 > DP_DEPLOY_R ** 2:
            return 'Вне дальности строительства'
        if not w.nav.is_free(x, y, ST_R[kind] + 6.0):
            return 'Стена или край карты'
        if self._occupied(w, x, y, p.c['min_dist'], victims):
            return 'Слишком близко к постройке'
        return ''

    @staticmethod
    def _occupied(w, x, y, spacing, ignored=()):
        return any(not s.dead and s not in ignored and (s.x - x) ** 2 + (s.y - y) ** 2 < spacing ** 2
                   for s in w.structs)

    @staticmethod
    def _ordinary(w, p):
        return (s for s in w.structs if s.owner is p and not s.dead and s.temp <= 0.0)

    def _count(self, w, p):
        return sum(1 for _ in self._ordinary(w, p))

    def _take_charge(self, p):
        c = p.c
        lst = c['chg']
        for i in range(len(lst)):
            if lst[i] <= 0.0:
                lst[i] = c['chg_time']
                return True
        return False

    # ------------------------------------------------------------------ Q: тип сооружения
    def q(self, w, p):
        c = p.c
        av = self._avail(p)
        if len(av) < 2:
            self._notice(p, 'Доступна автоматическая турель. Остальные схемы открываются талантами.')
            return
        i = av.index(c['kind']) if c['kind'] in av else 0
        c['kind'] = av[(i + 1) % len(av)]
        w.fx.append(('text', p.x, p.y, ST_NAMES[c['kind']], 0))

    def _avail(self, p):
        m = p.mods
        out = [ST_TURRET]
        for k in range(1, 8):
            key = DP_UNLOCK[k]
            if key is not None and m[key] > 0.0:
                out.append(k)
        return out

    # ------------------------------------------------------------------ ПКМ: разгон
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['boost_cd']):
            return
        c['boost_t'] = c['boost_time']
        if not any(s.owner is p and not s.dead for s in w.structs):
            notice(w, p, 'Разгон активен: построй сооружение, чтобы использовать усиление')
        w.fx.append(('text', p.x, p.y, 'Разгон инфраструктуры', 0))

    # ------------------------------------------------------------------ Shift: резервное питание
    def shift(self, w, p):
        c = p.c
        if not cast(w, p, 'shift', c['res_cd']):
            return
        m = p.mods
        bar = (DP_RES_BAR + DP_RES_BAR_PER * c['infra']) * (1.0 + m['dp_res_pow'] / 100.0)
        granted = w.add_barrier(p, bar)
        c['reserve_fx'] = (w.time + DP_RES_TIME, 34.0 + min(30.0, granted * 0.26))
        w.add_status(p, 'speed_up', DP_RES_SPEED, DP_RES_TIME, p)
        w.fx.append(('text', p.x, p.y, 'Резервное питание', 0))

    def visuals(self, w, p):
        until, radius = p.c['reserve_fx']
        if until > w.time and p.barrier > 0.0:
            w.mark(p, 'deployer_reserve', p.x, p.y, radius, min(1.0, (until - w.time) * 2.0))
        for remaining, kind, x, y, _ in p.c['hot']:
            w.mark(p, 'deployer_rebuild', x, y, ST_R[kind] * 1.65, 1.0 - remaining / DP_REBUILD_TIME)

    # ------------------------------------------------------------------ E: ремонт и модернизация
    def use(self, w, p):
        c = p.c
        s = self._near(w, p)
        if s is None:
            return
        m = p.mods
        work = c.get('work')
        if work is not None:
            if work[0] is s:
                work[1] += DT
                if work[1] >= c['upg_time']:
                    s.lvl = min(c['lvl_cap'], s.lvl + 1)
                    c['work'] = None
                    w.fx.append(('text', p.x, p.y, 'Модернизация: ур. %d' % s.lvl, 0))
                return
            c['work'] = None
        if s.hp < s.max_hp - 0.5:
            rate = DP_REPAIR_RATE * (1.0 + m['dp_repair'] / 100.0)
            s.hp = min(s.max_hp, s.hp + s.max_hp * rate * DT)
            return
        if s.lvl >= c['lvl_cap']:
            return
        if not self._take_charge(p):
            w.fx.append(('text', p.x, p.y, 'Нет строительных зарядов', 0))
            return
        c['work'] = [s, 0.0]

    def _near(self, w, p):
        """Ближайшее сооружение (своё предпочтительнее) в радиусе ремонта."""
        r2 = DP_REPAIR_R * DP_REPAIR_R
        own = None
        own_d = r2
        other = None
        other_d = r2
        for s in w.structs:
            if s.dead:
                continue
            dx = s.x - p.x
            dy = s.y - p.y
            d2 = dx * dx + dy * dy
            if d2 >= r2:
                continue
            if d2 < other_d:
                other_d = d2
                other = s
            if s.owner is p and d2 < own_d:
                own_d = d2
                own = s
        return own if own is not None else other

    # ------------------------------------------------------------------ шаг сооружений
    def _step_structs(self, w, p, dt, mine):
        c = p.c
        m = p.mods
        c['turret_count'] = sum(s.kind == ST_TURRET and not s.dead for s in mine)
        boost = c['boost_t'] > 0.0
        k = 1.0 + m['dp_boost_pow'] / 100.0
        bdmg = 1.0 + (DP_BOOST_DMG - 1.0) * k if boost else 1.0
        brate = 1.0 + (DP_BOOST_RATE - 1.0) * k if boost else 1.0
        brng = 1.0 + (DP_BOOST_RNG - 1.0) * k if boost else 1.0
        glow = min(1.0, (0.56 + 0.22 * (k - 1.0)) * min(1.0, c['boost_t'] / 0.65))
        nets = w.nets
        netn = {}
        for s in mine:
            if s.net >= 0:
                netn[s.net] = len(nets.get(s.net, ()))
        n_all = len(mine)
        infra = 0.0
        for s in mine:
            d = s.d
            d['boost_glow'] = glow
            kind = s.kind
            lvl = s.lvl
            dmg_mul = 1.0
            rate_mul = 1.0
            rng_mul = 1.0
            hp_mul = 1.0
            tk = DP_TYPE_KEY[kind]
            if m[tk]:
                f = 1.0 + m[tk] / 100.0
                dmg_mul *= f
                rate_mul *= f
                rng_mul *= f
            hk = DP_HP_KEY[kind]
            if m[hk]:
                hp_mul *= 1.0 + m[hk] / 100.0
            nn = netn.get(s.net, 0)
            # сеть: обмен боевыми данными — каждый сосед по сети добавляет урона
            if nn > 1:
                dmg_mul *= 1.0 + 0.08 * (nn - 1)
            # «Мегаструктура»: каждое сооружение усиливает остальные
            if n_all > 1 and m['dp_l_mega']:
                dmg_mul *= 1.0 + m['dp_l_mega'] * 0.06 * (n_all - 1)
                rate_mul *= 1.0 + m['dp_l_mega'] * 0.04 * (n_all - 1)
            # «Концентрация огня»: несколько сооружений по одной цели
            if m['dp_l_focus']:
                fc = d.get('fcnt', 0)
                if fc > 1:
                    dmg_mul *= 1.0 + m['dp_l_focus'] * 0.10 * (fc - 1)
            # «Последний рубеж»: повреждённые сооружения бьют сильнее
            if m['dp_l_lastline'] and s.max_hp > 0.0:
                dmg_mul *= 1.0 + m['dp_l_lastline'] * 0.5 * max(0.0, 1.0 - s.hp / s.max_hp)
            # «Орудие судного дня»: локальные модернизации дают сверх базовой прибавки
            if m['dp_l_doom'] and lvl:
                dmg_mul *= 1.0 + m['dp_l_doom'] * 0.12 * lvl
                rate_mul *= 1.0 + m['dp_l_doom'] * 0.08 * lvl
                hp_mul *= 1.0 + m['dp_l_doom'] * 0.15 * lvl
            # «Абсолютный разгон»: непрерывная стрельба усиливает и изнашивает
            if m['dp_l_overdrive']:
                heat = d.get('heat', 0.0)
                active = (s.tgt is not None and not s.tgt.dead and not d.get('shut') and
                          (not m['dp_shutdown'] or s.hp >= s.max_hp * 0.35) and d.get('firing_until', 0.0) > w.time)
                if active:
                    heat = min(20.0, heat + dt)
                    d['wear2'] = d.get('wear2', 0.0) + dt * 0.125
                else:
                    heat = max(0.0, heat - dt * 2.0)
                d['heat'] = heat
                dmg_mul *= 1.0 + m['dp_l_overdrive'] * 0.03 * heat
            # локальный уровень: +10% скорострельности и +20% прочности
            rate_mul *= 1.0 + 0.10 * lvl
            hp_mul *= 1.0 + 0.20 * lvl
            # ---- итоговые параметры сооружения
            s.dmg = DP_BASE_DMG[kind] * p.s['dmg'] * (1.0 + m['dp_dmg'] / 100.0) * dmg_mul * bdmg
            s.rate = DP_BASE_RATE[kind] * p.s['rate'] * (1.0 + m['dp_rate'] / 100.0) * rate_mul * brate
            s.rng = DP_BASE_RNG[kind] * (1.0 + m['dp_range'] / 100.0) * rng_mul * brng
            mh = ST_HP[kind] * (1.0 + m['dp_hp'] / 100.0) * hp_mul
            if s.temp > 0.0:
                mh *= 0.5
            if abs(s.max_hp - mh) > 0.01:
                f = s.hp / s.max_hp if s.max_hp > 0.0 else 1.0
                s.max_hp = mh
                s.hp = max(0.0, mh * f)
            # ---- урон: отметка времени последнего повреждения
            prev = d.get('hp')
            if prev is not None and s.hp < prev - 0.01:
                d['hurt_t'] = w.time
            d['hp'] = s.hp
            # ---- ремонт
            if s.hp < s.max_hp:
                if m['dp_auto_repair']:
                    s.hp = min(s.max_hp, s.hp + s.max_hp * (m['dp_auto_repair'] / 100.0) * dt)
                if m['dp_recover'] and w.time - d.get('hurt_t', -99.0) > 3.0:
                    s.hp = min(s.max_hp, s.hp + s.max_hp * 0.03 * dt)
                # удалённое обслуживание: сооружения сети ремонтируют друг друга
                if nn > 1:
                    s.hp = min(s.max_hp, s.hp + s.max_hp * 0.015 * dt)
            # ---- износ «Абсолютного разгона»
            if m['dp_l_overdrive']:
                w2 = d.get('wear2', 0.0)
                if w2 >= 1.0 - 1e-8:
                    d['wear2'] = max(0.0, w2 - 1.0)
                    w.hurt_unit(s, s.max_hp * 0.04, None)
                    if s.dead:
                        continue
            # ---- аварийное отключение
            if m['dp_shutdown'] and not s.dead:
                if s.hp < s.max_hp * 0.35 and not d.get('shut'):
                    d['shut'] = 1
                    w.fx.append(('pulse', s.x, s.y, s.r * 3, 1))
                if d.get('shut'):
                    s.tgt = None
                    s.hp = min(s.max_hp, s.hp + s.max_hp * 0.12 * dt)
                    if s.hp < s.max_hp * 0.7:
                        continue
                    d['shut'] = 0
            # ---- собственная стрельба турели (дальнобойный снаряд)
            if kind == ST_TURRET:
                self._turret_fire(w, s, dt)
            if not d.get('shut'):
                infra += (1.0 + 0.35 * lvl) * (0.5 if s.temp > 0.0 else 1.0)
        c['infra'] = min(DP_INFRA_MAX, infra)

    def _turret_fire(self, w, s, dt):
        """Турель Деплойера: собственный выстрел с увеличенной дальностью (ядро не стреляет ею)."""
        d = s.d
        count = max(1, s.owner.c.get('turret_count', 1))
        physical_rate = min(max(0.1, s.rate), DP_TURRET_HZ, DP_OWNER_HZ / count)
        period = 1.0 / physical_rate
        # Deterministic phases avoid a single synchronized burst of all structures.
        fcd = d.get('fcd', (s.id % 17) / 17.0 * period) - dt
        t = s.tgt
        if t is not None and (t.fl & EF_DEAD or not w.nav.los(s.x, s.y, t.x, t.y)):
            t = s.tgt = None
        if fcd <= 0.0:
            if t is not None:
                fcd += period
                a = atan2(t.y - s.y, t.x - s.x)
                s.ang = a
                # Old firing was already limited to one shot per simulation tick.
                # Preserve that logical ceiling rather than amplify beyond old DPS.
                power = min(1.0 / dt, max(0.1, s.rate)) / physical_rate
                dmg = s.dmg * (1.0 + 0.15 * s.lvl) * power
                w.fire(P_BULLET, s.x + cos(a) * s.r, s.y + sin(a) * s.r, cos(a) * 900.0, sin(a) * 900.0,
                       dmg, s.d['ctx'], r=8.0, life=DP_TURRET_LIFE, fl=PF_HOMING, tgt=t, turn=DP_TURRET_TURN)
                w._struct_fired(s, period, power)
            else:
                fcd = 0.1
        d['fcd'] = fcd
        s.cd = 999.0

    # ------------------------------------------------------------------ цели и сеть
    def _refresh_targets(self, w, p, mine):
        """Обмен целями и распределение огня внутри инфраструктурной сети."""
        m = p.mods
        own = {}
        for s in mine:
            if s.kind in DP_SUPPORT or s.d.get('shut'):
                own[s.id] = None
                continue
            own[s.id] = w._struct_target(s)
        if m['dp_net'] > 0.0:
            for nid, lst in w.nets.items():
                grp = [s for s in lst if s.owner is p and not s.dead]
                if len(grp) < 2:
                    continue
                cnt = {}
                for s in grp:
                    t = own.get(s.id)
                    if t is not None:
                        e = cnt.get(t.id)
                        cnt[t.id] = (t, (e[1] + 1) if e else 1)
                if not cnt:
                    continue
                best = None
                bn = 0
                for tid, (t, n) in cnt.items():
                    if n > bn:
                        bn = n
                        best = t
                # обмен целями: сооружение без цели берёт цель соседа по сети
                for s in grp:
                    if own.get(s.id) is None and best is not None and not s.d.get('shut'):
                        own[s.id] = w._struct_target(s, reach=1.2)
                # распределение огня: спорная цель достаётся одному сооружению
                for s in grp:
                    t = own.get(s.id)
                    if t is None:
                        continue
                    pair = cnt.get(t.id)
                    if pair is None or pair[1] <= 1:
                        continue
                    keeper = None
                    bd = 1e18
                    for u in grp:
                        if own.get(u.id) is not t:
                            continue
                        dd = (u.x - t.x) ** 2 + (u.y - t.y) ** 2
                        if dd < bd:
                            bd = dd
                            keeper = u
                    if keeper is s:
                        continue
                    alt = w._struct_target(s, exclude={t.id}, reach=1.2)
                    if alt is not None:
                        own[s.id] = alt
        fcnt = {}
        for s in mine:
            t = own.get(s.id)
            s.tgt = t
            s.t = 0.5
            if t is not None:
                fcnt[t.id] = fcnt.get(t.id, 0) + 1
        for s in mine:
            s.d['fcnt'] = fcnt.get(s.tgt.id, 0) if s.tgt is not None else 0

    def _links(self, w, p, mine):
        """Связи сети: соединяет удалённые участки карты."""
        c = p.c
        c['link_t'] -= DT
        if c['link_t'] > 0.0:
            return
        c['link_t'] = DP_LINK_IV
        if p.mods['dp_net'] <= 0.0:
            return
        n = 0
        for nid, lst in w.nets.items():
            grp = [s for s in lst if s.owner is p and not s.dead]
            if len(grp) < 2:
                continue
            root = grp[0]
            for s in grp[1:]:
                if n >= 16:
                    return
                w.fx.append(('link', root.x, root.y, s.x, s.y, 0))
                n += 1

    # ------------------------------------------------------------------ ремонтные дроны
    def _drones(self, w, p, dt, mine):
        c = p.c
        m = p.mods
        if not m['dp_drones']:
            return
        c['dron_t'] -= dt
        if c['dron_t'] > 0.0:
            return
        c['dron_t'] = DP_DRONE_IV
        n = 0
        for s in w.structs:
            if s.owner is p and not s.dead and s.kind == ST_SERVICE and s.d.get('drone'):
                n += 1
        if n >= DP_DRONE_MAX:
            return
        # дрон летит к самому повреждённому сооружению
        tgt = None
        worst = 1.0
        for s in mine:
            if s.max_hp <= 0.0:
                continue
            f = s.hp / s.max_hp
            if f < worst:
                worst = f
                tgt = s
        if tgt is None:
            return
        x = tgt.x + 60.0
        y = tgt.y
        pos = w.nav.nearest_free(x, y, ST_R[ST_SERVICE] + 6.0)
        if pos is None:
            return
        s = w.spawn_struct(p, ST_SERVICE, pos[0], pos[1], temp=20.0)
        if s is not None:
            s.d['drone'] = 1

    # ------------------------------------------------------------------ горячее резервирование
    def _hot(self, w, p, dt):
        c = p.c
        lst = c.get('hot')
        if not lst:
            return
        i = 0
        while i < len(lst):
            item = lst[i]
            item[0] -= dt
            if item[0] > 0.0:
                i += 1
                continue
            del lst[i]
            kind = item[1]
            x = item[2]
            y = item[3]
            if self._count(w, p) >= c['max_structs']:
                continue
            if not w.nav.is_free(x, y, ST_R[kind] + 6.0) or self._occupied(w, x, y, c['min_dist']):
                continue
            s = w.spawn_struct(p, kind, x, y)
            if s is not None:
                s.lvl = item[4]
                w.fx.append(('pulse', x, y, s.r * 2.7, 12))

    # ------------------------------------------------------------------ периодические таланты
    def _talents(self, w, p, dt, mine):
        c = p.c
        m = p.mods
        # «Защищённая территория»: игроки рядом с инфраструктурой
        c['terr_t'] -= dt
        if m['dp_l_territory'] and mine and c['terr_t'] <= 0.0:
            c['terr_t'] = 2.0
            r2 = DP_NET_R * DP_NET_R
            for q in w.plist:
                if q.downed or q.dead or not q.online:
                    continue
                near = False
                for s in mine:
                    if (q.x - s.x) ** 2 + (q.y - s.y) ** 2 < r2:
                        near = True
                        break
                if not near:
                    continue
                w.add_status(q, 'armor_up', 8.0 * m['dp_l_territory'], 2.5, p)
                w.add_barrier(q, 12.0 * m['dp_l_territory'])
        # «Единая энергосистема»: положительные эффекты распространяются по сети
        c['grid_t'] -= dt
        if m['dp_l_grid'] and m['dp_net'] > 0.0 and c['grid_t'] <= 0.0:
            c['grid_t'] = 0.5
            self._share_buffs(w, p)
        # «Эгида разработчика»: подключённые генераторы щищают разработчика
        c['aeg_t'] -= dt
        if m['dp_l_aegis'] and m['dp_net'] > 0.0 and c['aeg_t'] <= 0.0:
            c['aeg_t'] = 1.0
            self._dev_shield(w, p)
        # «Вычислительное превосходство»: узлы в сети усиливают союзников дополнительно
        c['node_t'] -= dt
        if m['dp_l_compute'] and c['node_t'] <= 0.0:
            c['node_t'] = 3.0
            self._node_effect(w, p, mine)

    def _share_buffs(self, w, p):
        r2 = DP_NET_R * DP_NET_R
        deliveries = {}
        for lst in w.nets.values():
            grp = [s for s in lst if s.owner is p and not s.dead]
            if len(grp) < 2:
                continue
            pl = []
            for q in w.plist:
                if q.downed or q.dead or not q.online:
                    continue
                for s in grp:
                    if (q.x - s.x) ** 2 + (q.y - s.y) ** 2 < r2:
                        pl.append(q)
                        break
            if len(pl) < 2:
                continue
            best = {}
            for donor in pl:
                for k, v in donor.st.items():
                    if STATUS[k][0] != 'buff' or k in ('invuln', 'thorns') or v[1] <= w.time:
                        continue
                    power = (v[0], v[1])
                    if power > best.get(k, (0.0, 0.0, None))[:2]:
                        best[k] = (*power, donor)
            for q in pl:
                for k, (power, until, donor) in best.items():
                    own = q.st.get(k)
                    if donor is q or (own and own[1] > w.time and own[0] >= power):
                        continue
                    dst = deliveries.setdefault(q.id, {})
                    if (power, until) > dst.get(k, (0.0, 0.0, None))[:2]:
                        dst[k] = (power, until, donor)
        for q in w.plist:
            received = deliveries.get(q.id, {})
            buffs = {k: (power, until) for k, (power, until, _) in received.items()}
            if buffs != q.grid_buffs:
                for donor in {donor for k, (power, _, donor) in received.items()
                              if power > q.grid_buffs.get(k, (0.0, 0.0))[0]}:
                    w.fx.append(('link', donor.x, donor.y, q.x, q.y, 7))
                q.grid_buffs = buffs
                q.dirty = True

    def _dev_shield(self, w, p):
        if not w.devs:
            return
        dv = w.devs[0]
        if dv.dead:
            return
        cnt = 0
        for nid, lst in w.nets.items():
            grp = [s for s in lst if s.owner is p and not s.dead]
            if len(grp) < 2:
                continue
            for s in grp:
                if s.kind == ST_SHIELD:
                    cnt += 1
        if not cnt:
            return
        cap = dv.max_hp * 0.2
        dv.shield = min(cap, dv.shield + cap * 0.04 * cnt)

    def _node_effect(self, w, p, mine):
        """«Вычислительное превосходство»: каждый узел в сети усиливает союзников рядом."""
        r2 = 300.0 * 300.0
        for s in mine:
            if s.kind != ST_NODE:
                continue
            nn = len(w.nets.get(s.net, ()))
            if nn < 2:
                continue
            k = nn - 1
            for q in w.plist:
                if q.downed or q.dead or not q.online:
                    continue
                if (q.x - s.x) ** 2 + (q.y - s.y) ** 2 < r2:
                    w.add_status(q, 'dmg_up', 0.04 * k, 4.0, p)
                    w.add_status(q, 'rate_up', 0.025 * k, 4.0, p)

    # ------------------------------------------------------------------ хуки событий (легендарные таланты)
    def on_kill(self, w, p, ctx, e):
        """«Промышленная эволюция»: убийство даёт локальный уровень сооружению."""
        m = p.mods
        if not m['dp_l_evo']:
            return
        c = p.c
        lst = c.get('structs')
        if not lst:
            return
        cap = c['lvl_cap']
        cand = [s for s in lst if s.lvl < cap and not s.dead]
        if not cand:
            return
        s = cand[w.rnd.randrange(len(cand))]
        s.lvl += 1

    def on_unit_die(self, w, p, u):
        """«Горячее резервирование»: уничтоженное сооружение вернётся позже."""
        m = p.mods
        if not m['dp_l_hot']:
            return
        c = p.c
        if getattr(u, 'temp', 0.0) > 0.0:
            return
        c['hot'].append([DP_REBUILD_TIME, u.kind, u.x, u.y, u.lvl])

    def on_proj_hit(self, w, p, ctx, pr, e, dmg):
        """«Самодостаточная инфраструктура»: сооружение лечится за нанесённый урон."""
        m = p.mods
        if not m['dp_l_self']:
            return
        u = getattr(ctx, 'unit', None)
        if u is None or getattr(u, 'dead', False) or u.owner is not p:
            return
        d = u.d
        now = w.time
        if now - d.get('self_t', -99.0) > 1.0:
            d['self_t'] = now
            d['self_amt'] = 0.0
        room = u.max_hp * 0.08 - d.get('self_amt', 0.0)
        if room <= 0.0:
            return
        heal = dmg * 0.03
        if heal > room:
            heal = room
        u.hp = min(u.max_hp, u.hp + heal)
        d['self_amt'] = d.get('self_amt', 0.0) + heal

    def on_hit(self, w, p, ctx, e, real, b):
        """«Каскадная бомбардировка»: попадание артиллерии рождает дополнительный взрыв."""
        m = p.mods
        if not m['dp_l_cascade']:
            return
        if ctx is None or getattr(ctx, 'depth', 0) > 0:
            return
        u = getattr(ctx, 'unit', None)
        if u is None or getattr(u, 'dead', False) or u.owner is not p:
            return
        if u.kind != ST_ARTY:
            return
        d = u.d
        now = w.time
        if now - d.get('casc_t', -99.0) < 0.5:
            return
        d['casc_t'] = now
        cx = ctx.child('expl', CF_NOSTAT, e.x, e.y)
        w.explode(e.x, e.y, 100.0, u.dmg * 1.6, cx, kind=2)

    def on_heal(self, w, p, ctx, target, real, over):
        """«Распределённое восстановление»: избыток лечения уходит союзникам сети."""
        m = p.mods
        if not m['dp_l_dist'] or over <= 0.0:
            return
        mine = p.c.get('structs')
        if not mine:
            return
        has_service = False
        for s in mine:
            if s.kind == ST_SERVICE and not s.dead:
                has_service = True
                break
        if not has_service:
            return
        r2 = 400.0 * 400.0
        for q in w.plist:
            if q is target or q.downed or q.dead or not q.online:
                continue
            near = False
            for s in mine:
                if (q.x - s.x) ** 2 + (q.y - s.y) ** 2 < r2:
                    near = True
                    break
            if near:
                w.heal_player(q, over * 0.5, p)
                over *= 0.5
                if over < 1.0:
                    break

    # ------------------------------------------------------------------ интерфейс
    def card_extra(self, w, p):
        c = p.c
        return (('Сооружений', '%d / %d' % (self._count(w, p), c.get('max_structs', DP_STRUCTS))),
                ('Строительных зарядов', '%d / %d' % (self._free_charges(p), c.get('chg_max', 1))),
                ('Временных турелей', '%d / %d' % (sum(s.owner is p and not s.dead and s.temp > 0.0 and s.kind == ST_TURRET for s in w.structs), DP_TEMP_CAP)),
                ('Поток турелей', 'до 8 пуль/с на турель, 96/с на владельца; избыток частоты усиливает выстрел'),
                ('Тип сооружения', ST_NAMES[c.get('kind', ST_TURRET)]),
                ('Сила инфраструктуры', round(c.get('infra', 0.0), 1)))

    def _free_charges(self, p):
        n = 0
        for v in p.c.get('chg', ()):
            if v <= 0.0:
                n += 1
        return n

    def controls(self, w, p):
        available = sum(1 << kind for kind in self._avail(p))
        if p.mods['dp_l_infdeploy']:
            available |= 1 << 8
        return (p.c['kind'], available, p.c['max_structs'], p.c['min_dist'])

    def hud(self, w, p):
        c = p.c
        bt = c.get('boost_t', 0.0)
        bp = 1.0 - bt / c['boost_time'] if bt > 0.0 else 0.0
        work = c.get('work')
        wp = 0.0
        if work is not None:
            wp = work[1] / c['upg_time']
        return (self._free_charges(p), c.get('chg_max', 1), bp, wp)


register_class(Deployer())
