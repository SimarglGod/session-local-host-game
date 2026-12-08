# -*- coding: utf-8 -*-
"""Оркестратор — класс поддержки и автономного управления.

Прямой атаки нет: ЛКМ создаёт автономного агента в точке курсора (индивидуально
восстанавливающиеся заряды, развиваемый лимит одновременно существующих агентов),
Q переключает режим создаваемых агентов (самостоятельное перемещение по карте /
следование за Оркестратором), ПКМ «Масштабирование» выдаёт каждому живому союзнику
персонального агента, а самому Оркестратору — усиленного супер-агента,
Shift «Перенос процесса» меняет Оркестратора местами с ближайшим к курсору агентом
(с проверкой корректности конечной позиции).

Собственный шаг агентов Оркестратора живёт в tick() класса: он управляет агентами,
у которых owner is p (координация целей, назначение союзникам, формирования, лечение,
барьеры, спасение павших, ремонт сооружений), и дополняет ядро.
"""
from ..config import REVIVE_HP, REVIVE_TIME
from ..defs import CF_NOSTAT, EF_DEAD, P_AUTO, P_BOLT, P_DART, PF_GHOST, PF_HOMING
from ..entities import Player
from ..units import (AS_ASSAULT, AS_BUFFER, AS_BOMB, AS_FOLLOW, AS_GUARD, AS_HEAVY, AS_MEDIC, AS_ROAM,
                     AS_SABOTAGE, AS_SNIPER)
from ..units import _AG as _AGENT_TABLE
from ..units import _main_spec as _main_spec
from ..util import TAU, atan2, cos, sin, sqrt
from .base import ClassDef, cast, ctx, register_class

# ---------------------------------------------------------------------- базовые числа
OR_MAX_HP = 88.0            # низкая личная живучесть
OR_ARMOR = 6.0
OR_REGEN = 0.9
OR_SPEED = 272.0            # высокая мобильность
OR_CHARGES = 3.0            # зарядов на создание агента
OR_AGENTS = 5               # базовый лимит одновременно существующих агентов
OR_CHARGE_TIME = 2.5        # восстановление одного заряда, с
OR_AGENT_DMG = 1.7          # множитель урона агентов (классовый бонус)
OR_AGENT_HP = 1.8           # множитель здоровья агентов (классовый бонус)
OR_AGENT_RATE = 1.3         # множитель скорострельности агентов (классовый бонус)
OR_AGENT_RANGE = 1.35       # множитель дальности агентов (классовый бонус)
OR_SHOT_SPEED = 700.0       # скорость снаряда агента
OR_SNIPER_SPEED = 1500.0    # скорость снаряда снайперского агента
OR_SABOTAGE_SPEED = 640.0   # скорость снаряда диверсионного агента
OR_SHOT_TURN = 6.0          # скорость поворота снаряда, рад/с
OR_SNIPER_TURN = 9.0
OR_SCALE_CD = 18.0          # перезарядка «Масштабирования», с
OR_SCALE_TIME = 14.0        # длительность временных агентов «Масштабирования», с
OR_SWAP_CD = 6.0            # перезарядка «Переноса процесса», с
OR_SWAP_R = 560.0           # радиус выбора агента для «Переноса процесса»
OR_ESCORT_MODE = 3          # выбранный режим развёртывания, в бою используется AS_FOLLOW
OR_SPAWN_R = 130.0          # радиус поиска свободной точки рядом с курсором
OR_SUPPORT_R = 190.0        # радиус поддержки союзников агентами
OR_HEAL = 3.0               # лечение за импульс (0,5 с)
OR_BARRIER = 14.0           # барьер за импульс (3 с)
OR_BUFF_DMG = 0.05
OR_BUFF_RATE = 0.03
OR_FOCUS_R = 700.0          # радиус поиска общей цели
OR_FOCUS_NEAR = 460.0       # общая цель выбирается не дальше этого расстояния от игрока
OR_LEASH = 2600.0           # предел удаления агента от Оркестратора (агент может уйти
                            # далеко, но обязан вернуться и не исчезает с карты)
OR_TARGET_R = 780.0         # радиус поиска цели рядом с самим агентом (ядро ищет цель
                            # вокруг сопровождаемого игрока — этого не хватает отряду)
OR_HUNT_R = 1400.0          # радиус поиска цели вокруг игрока, когда рядом с агентом
                            # врагов нет (иначе отряд уходит в эскорт и волна зависает)
OR_GUARD_R = 70.0           # радиус перехвата снарядов защитным агентом
OR_GUARD_IV = 0.4
OR_EVO_MAX = 5              # предел уровня эволюции
OR_EVO_DMG = 0.08
OR_EVO_HP = 0.05
OR_CASCADE_CD = 5.0         # перезарядка каскадного развёртывания
OR_CASCADE_LIFE = 12.0      # жизнь временного агента
OR_REC_CD = 8.0             # перезарядка рекурсивного делегирования
OR_MAX_GEN = 1              # предел поколения: агенты второго поколения не размножаются
OR_CHILD_MAX = 4            # предел числа «младших» агентов
OR_TMP_MAX = 6              # предел числа временных агентов
OR_RESPAWN_CD = 10.0        # восстановление уничтоженного агента
OR_SUP_CD = 6.0             # пересоздание супер-агента
OR_AUTO_IV = 6.0            # период самостоятельного создания агентов
OR_BOOM_R = 90.0            # радиус взрыва при гибели агента
OR_ELITE_DMG = 1.5          # усиление элитного агента
OR_RESCUE_R = 110.0         # радиус спасения павших агентами
OR_REPAIR_R = 220.0         # радиус ремонта сооружений
OR_REPAIR_IV = 0.5
OR_REPAIR_AMT = 7.0
OR_EXCHANGE_IV = 0.5        # период обмена характеристиками с игроком
OR_BILAT_DMG = 0.2          # доля урона игрока, получаемая агентом
OR_BILAT_RATE = 0.06        # скорострельность, получаемая игроком от агента
OR_BILAT_ARMOR = 4.0
OR_ADAPT_DMG = 0.08
OR_ADAPT_RATE = 0.08
OR_ADAPT_ARMOR = 6.0
OR_ADAPT_SPEED = 0.08
OR_ECHO_CHANCE = 0.15       # вероятность повтора выстрела другим агентом
OR_ECHO_N = 2               # сколько агентов повторяют выстрел
OR_MERGE_STEP = 0.10        # прирост урона при слиянии процессов
OR_MERGE_MAX = 1.0

OR_SPEC_MASK = (AS_ASSAULT | AS_HEAVY | AS_SNIPER | AS_MEDIC | AS_GUARD | AS_BUFFER | AS_SABOTAGE | AS_BOMB)
# боевые специализации задают профиль агента, поддерживающие — добавляются поверх него
OR_ATK_MASK = AS_ASSAULT | AS_HEAVY | AS_SNIPER | AS_SABOTAGE | AS_BOMB
OR_ATTACK_PROFILES = (AS_ASSAULT, AS_HEAVY, AS_SNIPER, AS_SABOTAGE, AS_BOMB)
OR_SUP_MASK = AS_MEDIC | AS_BUFFER
# теги агентов, которые не входят в обычный лимит отряда
OR_FREE_TAGS = ('scale', 'queue', 'cascade', 'assist', 'super')


def _defer_boom(w, u, ctx_):
    """Обработчик гибели взрывного агента.

    Ядро вызывает w.explode прямо из шага опасностей. Раньше взрыв портил общий буфер
    обхода (по нему уже шёл цикл); теперь ядро выдаёт вложенному запросу отдельный буфер
    (w.qtake), но взрыв всё равно переносится на следующий тик — собственный шаг класса,
    чтобы гибель агента не выполнялась внутри чужого цикла.
    """
    o = u.owner
    if o is None:
        return
    pend = o.c.get('boom')
    if pend is None:
        pend = o.c['boom'] = []
    if len(pend) < 8:
        pend.append((u.x, u.y, 120.0 * (1.3 if u.super else 1.0), u.dmg))


class Orchestrator(ClassDef):
    id = 'orchestrator'
    name = 'Оркестратор'
    color = '#facc15'
    desc = ('Класс поддержки и автономного управления: создаёт боевых агентов, '
            'масштабирует отряд и меняется местами с агентом.')
    role = 'Контроль / Поддержка'
    base = dict(max_hp=OR_MAX_HP, armor=OR_ARMOR, regen=OR_REGEN, speed=OR_SPEED, mag=0.0,
                charges=OR_CHARGES, proj_count=1)
    keys = ('or_max', 'or_charges', 'or_charge_cd', 'or_dmg', 'or_rate', 'or_hp', 'or_armor', 'or_speed',
            'or_range', 'or_spec', 'or_cd', 'or_scale_t', 'or_coord', 'or_dev', 'or_focus', 'or_form',
            'or_assign', 'or_auto', 'or_heal', 'or_bar', 'or_buff', 'or_revive', 'or_repair', 'or_boom',
            'or_elite',
            'or_l_recursive', 'or_l_horizontal', 'or_l_cascade', 'or_l_distributed', 'or_l_queue',
            'or_l_vertical', 'or_l_evolution', 'or_l_resilient', 'or_l_merge', 'or_l_super',
            'or_l_assistant', 'or_l_bilateral', 'or_l_adaptive', 'or_l_rescue', 'or_l_collective')
    cds = {'alt': OR_SCALE_CD, 'shift': OR_SWAP_CD, 'q': 1.0}

    # ------------------------------------------------------------------ состояние
    def init(self, w, p):
        c = p.c
        c['chg'] = [0.0] * max(1, int(p.s.get('charges', OR_CHARGES)))
        c['mode'] = AS_ROAM
        c['spec'] = AS_ASSAULT
        c['profile_index'] = 0
        c['fcd'] = 0.0
        c['agents'] = []
        c['focus'] = None
        c['sup'] = None
        c['assist'] = {}
        c['merge'] = 0.0
        c['keep'] = 0
        c['sup_t'] = 1.0
        c['asst_t'] = 1.0
        c['auto_t'] = OR_AUTO_IV
        c['respawn'] = []
        c['sup_tm'] = 0.0
        c['bar_t'] = OR_BARRIER
        c['buff_t'] = 1.0
        c['rep_t'] = OR_REPAIR_IV
        c['exc_t'] = OR_EXCHANGE_IV
        c['fb'] = {}

    # ------------------------------------------------------------------ производные величины
    def recalc(self, w, p):
        c = p.c
        m = p.mods
        c['chg_max'] = max(1, int(p.s['charges'] + m['or_charges']))
        c['chg_time'] = OR_CHARGE_TIME / (max(0.05, p.s['charge_regen']) * (1.0 + m['or_charge_cd'] / 100.0))
        lst = c.get('chg')
        if lst is None:
            lst = c['chg'] = []
        cap = c['chg_max'] + (2 if m['or_l_queue'] else 0)
        while len(lst) < cap:
            lst.append(0.0)
        del lst[cap:]
        c['max_agents'] = max(1, min(12, OR_AGENTS + int(m['or_max'])))
        c['scale_cd'] = OR_SCALE_CD / (1.0 + m['or_cd'] / 100.0)
        c['scale_time'] = OR_SCALE_TIME * (1.0 + m['or_scale_t'] / 100.0)
        # специализации: боевые задают профиль агента, поддерживающие добавляются поверх,
        # «защитный» реализуется собственным перехватом снарядов (ядро не даёт ему атаковать)
        mask = int(m['or_spec']) & OR_SPEC_MASK
        atk = mask & OR_ATK_MASK
        if not atk:
            atk = AS_ASSAULT
        c['spec'] = atk | (mask & OR_SUP_MASK)
        c['guard'] = 1.0 if (mask & AS_GUARD) else 0.0

    # ------------------------------------------------------------------ тик
    def tick(self, w, p, dt):
        c = p.c
        if c['fcd'] > 0.0:
            c['fcd'] -= dt
        # индивидуальное восстановление зарядов
        lst = c['chg']
        for i in range(len(lst)):
            v = lst[i] - dt
            lst[i] = v if v > 0.0 else 0.0
        # свои агенты
        mine = []
        for a in w.agents:
            if a.owner is p and not a.dead:
                mine.append(a)
        c['agents'] = mine
        self._stats(w, p, mine)
        self._orders(w, p, dt, mine)
        self._fire(w, p, mine)
        self._guards(w, p, dt, mine)
        self._exchange(w, p, dt, mine)
        self._support(w, p, dt, mine)
        self._permanent(w, p, dt)
        self._respawn(w, p)
        self._blasts(w, p)

    def _blasts(self, w, p):
        """Отложенные взрывы погибших агентов (выполняются вне обхода опасностей)."""
        pend = p.c.get('boom')
        if not pend:
            return
        cx = ctx(w, p, 'expl')
        for x, y, r, dmg in pend:
            w.explode(x, y, r, dmg, cx.child('expl', CF_NOSTAT), 2)
        del pend[:]

    # ------------------------------------------------------------------ ЛКМ: создание агента
    def primary(self, w, p):
        c = p.c
        m = p.mods
        if c['fcd'] > 0.0:
            return
        lst = c['chg']
        bi = -1
        for i in range(len(lst)):
            if lst[i] <= 0.0:
                bi = i
                break
        if bi < 0:
            return
        pos = self._spawn_point(w, p)
        if pos is None:
            return
        mode, follow = self._new_order(w, p)
        if c['mode'] == OR_ESCORT_MODE and follow is None:
            p.msgs.append({'t': 'control_notice', 'msg': 'Наведи курсор на живого союзника для сопровождения'})
            return
        kind = c['spec'] | mode
        oldest = None
        if self._count(w, p) >= c['max_agents']:
            # лимит reached: слияние процессов усиливает существующих
            if m['or_l_merge']:
                lst[bi] = c['chg_time']
                c['merge'] = min(OR_MERGE_MAX, c['merge'] + OR_MERGE_STEP)
                w.fx.append(('text', p.x, p.y, 'Слияние процессов', 0))
                return
            # бесконечная очередь: избыточный заряд даёт временного агента сверх лимита
            if m['or_l_queue'] and bi >= c['chg_max'] and self._tmp_count(w, p) < OR_TMP_MAX:
                lst[bi] = c['chg_time']
                c['fcd'] = 0.25
                self._spawn(w, p, pos[0], pos[1], kind, mode=mode, follow=follow, life=OR_CASCADE_LIFE, tag='queue')
                return
            oldest = self._oldest(w, p)
        lst[bi] = c['chg_time']
        c['fcd'] = 0.25
        elite = m['or_elite'] > 0.0 and w.rnd.random() < m['or_elite'] / 100.0
        lvl = c['keep'] if m['or_l_evolution'] else 0
        a = self._spawn(w, p, pos[0], pos[1], kind, mode=mode, follow=follow, lvl=lvl, elite=elite)
        if a is not None and oldest is not None:
            oldest.dead = True
            w.fx.append(('pulse', oldest.x, oldest.y, oldest.r * 2.2, 0))
        if a is not None and p.hooks.get('attack'):
            w.emit('attack', p, ctx(w, p, 'primary'), 1, 0, 0)

    # ------------------------------------------------------------------ Q: режим агентов
    def q(self, w, p):
        c = p.c
        modes = self._modes(w, p)
        c['mode'] = modes[(modes.index(c['mode']) + 1) % len(modes)] if c['mode'] in modes else modes[0]

    def _modes(self, w, p):
        if p.mods['or_assign'] and any(q is not p and q.online and not q.dead and not q.downed for q in w.plist):
            return (AS_ROAM, AS_FOLLOW, OR_ESCORT_MODE)
        return (AS_ROAM, AS_FOLLOW)

    def _new_order(self, w, p):
        mode = p.c['mode']
        if mode == AS_ROAM:
            return mode, None
        if mode == AS_FOLLOW:
            return mode, p
        near = [q for q in w.plist if q is not p and q.online and not q.dead and not q.downed
                and (q.x - p.ax) ** 2 + (q.y - p.ay) ** 2 <= 64.0 ** 2
                and (q.x - p.x) ** 2 + (q.y - p.y) ** 2 <= OR_SWAP_R ** 2]
        follow = min(near, default=None, key=lambda q: ((q.x - p.ax) ** 2 + (q.y - p.ay) ** 2, q.id))
        return AS_FOLLOW, follow

    # ------------------------------------------------------------------ ПКМ: «Масштабирование»
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['scale_cd']):
            return
        life = c['scale_time']
        n = 0
        for q in w.plist:
            if q.downed or q.dead or not q.online:
                continue
            if q is p:
                # самому Оркестратору — усиленный супер-агент
                pos = self._free_near(w, p.x, p.y, 70.0) or (p.x, p.y)
                a = self._spawn(w, p, pos[0], pos[1], c['spec'] | AS_FOLLOW, mode=AS_FOLLOW, follow=p,
                                life=life, sup=True, tag='scale')
            else:
                # каждому живому союзнику — персональный агент
                pos = self._free_near(w, q.x, q.y, 60.0) or (q.x, q.y)
                a = self._spawn(w, p, pos[0], pos[1], c['spec'] | AS_FOLLOW, mode=AS_FOLLOW, follow=q,
                                life=life, tag='scale')
            if a is not None:
                n += 1
        w.fx.append(('text', p.x, p.y, 'Масштабирование: %d' % n, 0))

    # ------------------------------------------------------------------ Shift: «Перенос процесса»
    def shift(self, w, p):
        if p.cd['shift'] > 0.0:
            return
        best = self._selected(w, p)
        if best is None:
            p.msgs.append({'t': 'control_notice', 'msg': 'Наведи курсор на своего агента в зоне переноса'})
            return
        px, py = p.x, p.y
        if not (w.nav.is_free(best.x, best.y, p.r) and w.nav.is_free(px, py, best.r)):
            p.msgs.append({'t': 'control_notice', 'msg': 'Перенос невозможен рядом со стеной'})
            return
        if not w.teleport(p, best.x, best.y):
            return
        cast(w, p, 'shift', OR_SWAP_CD)
        best.x, best.y = px, py
        best.vx = best.vy = 0.0
        w.fx.append(('pulse', px, py, 64.0, 0))
        w.fx.append(('pulse', p.x, p.y, 64.0, 0))

    @staticmethod
    def _selected(w, p, ordinary=False):
        candidates = [a for a in w.agents if a.owner is p and not a.dead
                      and (not ordinary or a.d.get('tag', '') not in OR_FREE_TAGS)
                      and (a.x - p.x) ** 2 + (a.y - p.y) ** 2 <= OR_SWAP_R ** 2
                      and (a.x - p.ax) ** 2 + (a.y - p.ay) ** 2 <= (a.r + 18) ** 2]
        return min(candidates, default=None, key=lambda a: ((a.x - p.ax) ** 2 + (a.y - p.ay) ** 2, a.id))

    def dismantle(self, w, p):
        a = self._selected(w, p, ordinary=True)
        if a is not None:
            a.dead = True
            w.fx.append(('pulse', a.x, a.y, a.r * 2.2, 0))
        else:
            p.msgs.append({'t': 'control_notice', 'msg': 'Наведи курсор на своего обычного агента'})

    # ------------------------------------------------------------------ работа с агентами
    def _spawn(self, w, p, x, y, kind, mode=AS_ROAM, follow=None, life=0.0, sup=False, hpmul=1.0,
               lvl=0, gen=0, tag='', elite=False):
        """Создание агента Оркестратора с сохранением базовых характеристик."""
        profiles = [profile for profile in OR_ATTACK_PROFILES if kind & profile]
        if len(profiles) > 1:
            kind = (kind & ~OR_ATK_MASK) | profiles[p.c['profile_index'] % len(profiles)]
        a = w.spawn_agent(p, kind, x, y, mode=mode, follow=follow, life=life, sup=sup, hp_mul=hpmul)
        if a is None:
            return None
        if len(profiles) > 1:
            p.c['profile_index'] += 1
        d = a.d
        d['lvl'] = lvl
        d['gen'] = gen
        d['tag'] = tag
        d['hpmul'] = hpmul
        d['elite'] = elite
        d['cas_t'] = 0.0
        d['rec_t'] = 0.0
        d['bilat'] = 1.0
        d['guard'] = p.c.get('guard', 0.0)
        d['grd_t'] = 0.0
        a.lvl = lvl
        if elite:
            a.name = 'Элитный ' + a.name
        if a.d.get('on_death') is not None:
            # взрывной агент: свой отложенный взрыв вместо немедленного (см. _defer_boom)
            a.d['on_death'] = _defer_boom
        self._base(w, p, a)
        self._apply_stats(w, p, a)
        return a

    def _base(self, w, p, a):
        """Базовые характеристики агента: таблица ядра × характеристики игрока × моды класса."""
        dmg, rate, rng, hp, spd, _r = _AGENT_TABLE[_main_spec(a.kind)]
        if a.kind & AS_BOMB:
            dmg = 60.0
        m = p.mods
        k = (2.2 if a.super else 1.0) * a.d.get('hpmul', 1.0)
        b = a.d.get('b')
        if b is None:
            b = a.d['b'] = {}
        b['dmg'] = dmg * k * p.s['dmg'] * (1.0 + m['or_dmg'] / 100.0) * OR_AGENT_DMG
        b['rate'] = rate * p.s['rate'] * (1.0 + m['or_rate'] / 100.0) * OR_AGENT_RATE
        b['rng'] = rng * (1.0 + m['or_range'] / 100.0) * OR_AGENT_RANGE
        b['hp'] = hp * k * (1.0 + m['or_hp'] / 100.0) * OR_AGENT_HP
        b['spd'] = spd * (1.0 + m['or_speed'] / 100.0)

    def _apply_stats(self, w, p, a, md=1.0, mr=1.0, mh=1.0, ms=1.0):
        b = a.d.get('b')
        if b is None:
            return
        a.dmg = b['dmg'] * md
        a.rate = max(0.05, b['rate'] * mr)
        a.rng = b['rng']
        a.spd = b['spd'] * ms
        mx = b['hp'] * mh
        if mx > 0.0:
            f = a.hp / a.max_hp if a.max_hp > 0.0 else 1.0
            a.max_hp = mx
            a.hp = max(1.0, mx * f)

    def _stats(self, w, p, mine):
        """Множители агентов: один проход по исходным характеристикам (без обратной связи)."""
        c = p.c
        m = p.mods
        n = len(mine)
        hor = 1.0 + m['or_l_horizontal'] * 0.08 * max(0, n - 1)
        vert = 1.0 + m['or_l_vertical'] * 0.6 * max(0.0, 1.0 - float(n) / max(1, c['max_agents']))
        merge = 1.0 + min(OR_MERGE_MAX, c['merge'])
        for a in mine:
            self._base(w, p, a)
            d = a.d
            lvl = d.get('lvl', 0)
            elite = OR_ELITE_DMG if d.get('elite') else 1.0
            bilat = d.get('bilat', 1.0)
            focus = self._focus_dmg(w, p, a)
            md = hor * vert * merge * elite * bilat * focus
            mr = hor
            mh = vert * (1.0 + OR_EVO_HP * lvl) * elite
            ms = 1.0 + 0.02 * lvl
            self._apply_stats(w, p, a, md, mr, mh, ms)

    def _focus_dmg(self, w, p, a):
        """«Совместный огонь»: агенты сильнее, когда рядом союзник."""
        m = p.mods
        if not m['or_focus']:
            return 1.0
        for q in w.plist:
            if q is p or q.downed or q.dead or not q.online:
                continue
            if (q.x - a.x) ** 2 + (q.y - a.y) ** 2 < 260.0 ** 2:
                return 1.0 + m['or_focus'] * 0.25
        return 1.0

    def _orders(self, w, p, dt, mine):
        """Приказы отряду: общая цель, назначение союзникам, формирование, самостоятельное создание."""
        c = p.c
        m = p.mods
        focus = None
        if m['or_coord']:
            focus = self._focus(w, p, mine)
        c['focus'] = focus
        dev = w.devs[0] if (m['or_dev'] and w.devs) else None
        if dev is not None and dev.dead:
            dev = None
        ring = 0
        n = len(mine)
        for a in mine:
            if a.d.get('tag', '') in OR_FREE_TAGS:
                continue
            anchor = a.follow
            if anchor and (anchor.dead or not getattr(anchor, 'online', True)):
                a.follow = anchor = p
            if anchor and (a.x - anchor.x) ** 2 + (a.y - anchor.y) ** 2 > OR_LEASH ** 2:
                a.tgt = None
                a.t = 0.3
                continue
            # ---- выбор цели
            # Общая цель (при «Координации целей») назначается только агентам рядом с
            # игроком. Всем остальным — и в первую очередь поддерживающим, которым ядро
            # цели не даёт вовсе, — назначаем ближайшего врага к самому агенту:
            # иначе агент, стоящий в 600 px от врага, остаётся без цели и волна
            # не заканчивается (ядро ищет цель вокруг сопровождаемого игрока).
            tgt = None
            if focus is not None and not (a.kind & (AS_MEDIC | AS_BUFFER)):
                if (a.x - p.x) ** 2 + (a.y - p.y) ** 2 <= OR_FOCUS_NEAR ** 2:
                    tgt = focus
            if tgt is None:
                tgt = w.nearest_enemy(a.x, a.y, OR_TARGET_R)
            if tgt is None:
                # врагов рядом с агентом нет: берём ближайшего к игроку, иначе отряд
                # уходит в эскорт и волна не заканчивается. Цель не должна уводить
                # отряд за пределы поводка.
                tgt = w.nearest_enemy(p.x, p.y, OR_HUNT_R)
                if tgt is not None and (tgt.x - p.x) ** 2 + (tgt.y - p.y) ** 2 > OR_LEASH ** 2:
                    tgt = None
            if tgt is not None:
                a.tgt = tgt
                a.t = 0.3
            else:
                if a.tgt is not None and (a.tgt.fl & EF_DEAD):
                    a.tgt = None
                a.t = 0.0
            if dev is not None and a.mode == AS_ROAM and a.tgt is None:
                # «Защита разработчика»: свободные агенты прикрывают разработчика
                a.follow = dev
                a.mode = AS_FOLLOW
                a.t = 0.0
            if m['or_form'] and a.tgt is None:
                a.ang = TAU * ring / max(1, n)
                ring += 1
        if m['or_auto']:
            c['auto_t'] -= dt
            if c['auto_t'] <= 0.0:
                c['auto_t'] = OR_AUTO_IV
                self._auto_create(w, p)

    def _fire(self, w, p, mine):
        """Стрельба агентов самонаводящимися снарядами.

        Снаряды ядра летят вслепую (в текущую точку цели) и часто промахиваются,
        поэтому Оркестратор стреляет сам: снаряд ведёт цель, упреждение не требуется.
        Таймер a.cd общий с ядром, поэтому выстрел и лечение чередуются.
        """
        for a in mine:
            t = a.tgt
            if t is None or (t.fl & EF_DEAD):
                continue
            # ядро уменьшает a.cd уже после нашего тика, поэтому готовность
            # выстрела проверяем с запасом в один шаг — иначе выстреливает ядро
            if a.cd > w.dt:
                continue
            rng = a.rng
            if rng <= 0.0:
                continue
            dx = t.x - a.x
            dy = t.y - a.y
            d = sqrt(dx * dx + dy * dy)
            if d < 1.0 or d > rng:
                continue
            a.cd = 1.0 / max(0.05, a.rate)
            kind = P_AUTO
            sp = OR_SHOT_SPEED
            turn = OR_SHOT_TURN
            if a.kind & AS_SNIPER:
                kind = P_BOLT
                sp = OR_SNIPER_SPEED
                turn = OR_SNIPER_TURN
            elif a.kind & AS_SABOTAGE:
                kind = P_DART
                sp = OR_SABOTAGE_SPEED
            l = d or 1.0
            cx = a.d['ctx']
            # самонаводящийся снаряд проходит сквозь стены: агент не тратит выстрелы
            # на перегородки между ним и целью
            fl = PF_HOMING | PF_GHOST
            if a.kind & AS_SABOTAGE:
                w.fire(kind, a.x, a.y, dx / l * sp, dy / l * sp, a.dmg, cx, life=0.9, fl=fl,
                       tgt=t, turn=turn,
                       d={'status': (('slow', 0.35, 2.0), ('vuln', 0.2, 3.0))})
            else:
                w.fire(kind, a.x, a.y, dx / l * sp, dy / l * sp, a.dmg, cx, life=1.3, fl=fl,
                       tgt=t, turn=turn)

    def _guards(self, w, p, dt, mine):
        """«Защитный» агент перехватывает вражеские снаряды рядом с собой."""
        for a in mine:
            d = a.d
            if not d.get('guard'):
                continue
            t = d.get('grd_t', 0.0) - dt
            if t > 0.0:
                d['grd_t'] = t
                continue
            d['grd_t'] = OR_GUARD_IV
            if w.clear_enemy_bullets(a.x, a.y, OR_GUARD_R, a.d['ctx']):
                w.fx.append(('pulse', a.x, a.y, OR_GUARD_R, 0))

    def _focus(self, w, p, mine):
        """Общая цель: самая частая цель агентов рядом с Оркестратором, иначе ближайший противник.

        Цель выбирается поблизости от Оркестратора: иначе весь отряд уходит за карту
        и оставляет игрока без поддержки.
        """
        cnt = {}
        best = None
        bn = 0
        for a in mine:
            t = a.tgt
            if t is None or (t.fl & EF_DEAD):
                continue
            if (t.x - p.x) ** 2 + (t.y - p.y) ** 2 > OR_FOCUS_NEAR ** 2:
                continue
            k = cnt.get(t.id, 0) + 1
            cnt[t.id] = k
            if k > bn:
                bn = k
                best = t
        if best is not None:
            return best
        return w.nearest_enemy(p.x, p.y, OR_FOCUS_R)

    def _auto_create(self, w, p):
        """«Самостоятельное создание»: агент сам создаёт нового агента."""
        c = p.c
        mine = c['agents']
        if not mine:
            return
        if self._count(w, p) >= c['max_agents']:
            return
        a = mine[0]
        pos = self._free_near(w, a.x, a.y, 40.0)
        if pos is None:
            return
        mode, follow = self._new_order(w, p)
        if mode == AS_FOLLOW and follow is None:
            follow = p
        self._spawn(w, p, pos[0], pos[1], c['spec'] | mode, mode=mode,
                    follow=follow, hpmul=0.8, gen=1, tag='auto')

    # ------------------------------------------------------------------ поддержка
    def _support(self, w, p, dt, mine):
        c = p.c
        m = p.mods
        if not (m['or_heal'] or m['or_bar'] or m['or_buff'] or m['or_l_collective'] or m['or_revive']
                or m['or_l_rescue'] or m['or_repair']):
            return
        mult = self._collective(w, p, mine)
        if m['or_heal']:
            c['sup_tm'] -= dt
            if c['sup_tm'] <= 0.0:
                c['sup_tm'] = 0.5
                amt = OR_HEAL * (1.0 + m['or_heal'] * 0.25) * mult
                for q in w.plist:
                    if q.downed or q.dead or not q.online:
                        continue
                    if self._near(mine, q.x, q.y, OR_SUPPORT_R):
                        w.heal_player(q, amt, p)
        if m['or_bar']:
            c['bar_t'] -= dt
            if c['bar_t'] <= 0.0:
                c['bar_t'] = 3.0
                amt = OR_BARRIER * (1.0 + m['or_bar'] * 0.25) * mult
                for q in w.plist:
                    if q.downed or q.dead or not q.online:
                        continue
                    if self._near(mine, q.x, q.y, OR_SUPPORT_R):
                        w.add_barrier(q, amt)
        if m['or_buff']:
            c['buff_t'] -= dt
            if c['buff_t'] <= 0.0:
                c['buff_t'] = 1.0
                for q in w.plist:
                    if q.downed or q.dead or not q.online:
                        continue
                    if self._near(mine, q.x, q.y, OR_SUPPORT_R):
                        w.add_status(q, 'dmg_up', OR_BUFF_DMG * mult, 2.0, p, set=True)
                        w.add_status(q, 'rate_up', OR_BUFF_RATE * mult, 2.0, p, set=True)
        if m['or_revive'] or m['or_l_rescue']:
            self._rescue(w, p, dt, mine)
        if m['or_repair']:
            self._repair(w, p, dt, mine)

    def _rescue(self, w, p, dt, mine):
        """Спасение павших союзников агентами.

        Ядро уменьшает прогресс спасения на dt/4, если в прошлом тике никто не помогал,
        поэтому вклад агента должен быть заметно больше этого затухания: k = 1 — вклад
        равен полному удержанию клавиши спасения, k = 2 — вдвое больше.
        """
        m = p.mods
        k = 1.0
        if m['or_l_rescue']:
            k = 2.0
        for q in w.plist:
            if not q.downed or q.dead or not q.online:
                continue
            if not self._near(mine, q.x, q.y, OR_RESCUE_R):
                continue
            q.rev_tick = w.tick
            q.rev += dt / REVIVE_TIME * k
            if q.rev >= 1.0:
                w.revive_player(q, REVIVE_HP, p)

    def _repair(self, w, p, dt, mine):
        """Ремонт союзных сооружений."""
        c = p.c
        m = p.mods
        c['rep_t'] -= dt
        if c['rep_t'] > 0.0:
            return
        c['rep_t'] = OR_REPAIR_IV
        amt = OR_REPAIR_AMT * (1.0 + m['or_repair'] * 0.5)
        for s in w.structs:
            if s.dead or s.owner is p:
                continue
            if self._near(mine, s.x, s.y, OR_REPAIR_R):
                s.hp = min(s.max_hp, s.hp + amt)

    def _collective(self, w, p, mine):
        """«Коллективная оркестрация»: число сопровождаемых игроков усиливает поддержку."""
        m = p.mods
        if not m['or_l_collective']:
            return 1.0
        seen = set()
        for a in mine:
            f = a.follow
            if isinstance(f, Player) and not f.downed and not f.dead:
                seen.add(f.id)
        return 1.0 + 0.25 * max(0, len(seen) - 1)

    # ------------------------------------------------------------------ двусторонний обмен
    def _exchange(self, w, p, dt, mine):
        """«Двусторонняя оптимизация» и «Адаптивная поддержка».

        Считаются только исходные характеристики игрока: наложенный нами бонус вычитается,
        поэтому обратной связи не возникает.
        """
        m = p.mods
        if not (m['or_l_bilateral'] or m['or_l_adaptive']):
            return
        c = p.c
        c['exc_t'] -= dt
        if c['exc_t'] > 0.0:
            return
        c['exc_t'] = OR_EXCHANGE_IV
        fb = c['fb']
        for a in mine:
            f = a.follow
            if not isinstance(f, Player) or f.downed or f.dead:
                # агент без назначенного сопровождаемого обменивается характеристиками
                # со своим создателем
                f = p
            if f.downed or f.dead:
                a.d['bilat'] = 1.0
                continue
            pw = fb.get(f.id, (0.0, 0.0))
            raw = f.s['dmg'] / ((1.0 + pw[0]) * (1.0 + pw[1]))
            bilat = 1.0
            if m['or_l_bilateral']:
                # каждые 100% урона сопровождаемого игрока дают агенту +20% урона
                bilat = 1.0 + OR_BILAT_DMG * max(1.0, raw)
                w.add_status(f, 'rate_up', OR_BILAT_RATE, 1.2, p, set=True)
                w.add_status(f, 'armor_up', OR_BILAT_ARMOR, 1.2, p, set=True)
            a.d['bilat'] = bilat
            if not m['or_l_adaptive']:
                continue
            # лучшая характеристика сопровождаемого игрока
            dn = raw
            rn = f.s['rate']
            an = f.s['armor'] / 20.0
            sn = f.s['speed'] / 240.0
            best = 'dmg'
            bv = dn
            if rn > bv:
                best = 'rate'
                bv = rn
            if an > bv:
                best = 'armor'
                bv = an
            if sn > bv:
                best = 'speed'
                bv = sn
            if best == 'dmg':
                # отдельный статус, чтобы не затирать усиления других источников
                w.add_status(f, 'aura_dmg', OR_ADAPT_DMG, 1.2, p, set=True)
                fb[f.id] = (pw[0], OR_ADAPT_DMG)
            elif best == 'rate':
                w.add_status(f, 'rate_up', OR_ADAPT_RATE, 1.2, p, set=True)
            elif best == 'armor':
                w.add_status(f, 'armor_up', OR_ADAPT_ARMOR, 1.2, p, set=True)
            else:
                w.add_status(f, 'speed_up', OR_ADAPT_SPEED, 1.2, p, set=True)

    # ------------------------------------------------------------------ постоянные агенты
    def _permanent(self, w, p, dt):
        c = p.c
        m = p.mods
        if m['or_l_super']:
            sup = c.get('sup')
            if sup is None or sup.dead:
                c['sup_t'] -= dt
                if c['sup_t'] <= 0.0:
                    c['sup_t'] = OR_SUP_CD
                    pos = self._free_near(w, p.x, p.y, 70.0)
                    if pos is not None:
                        c['sup'] = self._spawn(w, p, pos[0], pos[1], c['spec'] | AS_FOLLOW, mode=AS_FOLLOW,
                                               follow=p, sup=True, tag='super')
            else:
                c['sup_t'] = OR_SUP_CD
        if m['or_l_assistant']:
            c['asst_t'] -= dt
            if c['asst_t'] <= 0.0:
                c['asst_t'] = 1.0
                assist = c['assist']
                for q in w.plist:
                    if q.downed or q.dead or not q.online:
                        continue
                    a = assist.get(q.id)
                    if a is None or a.dead:
                        pos = self._free_near(w, q.x, q.y, 60.0)
                        if pos is None:
                            continue
                        assist[q.id] = self._spawn(w, p, pos[0], pos[1], c['spec'] | AS_FOLLOW, mode=AS_FOLLOW,
                                                  follow=q, tag='assist')

    # ------------------------------------------------------------------ восстановление агентов
    def _respawn(self, w, p):
        c = p.c
        lst = c.get('respawn')
        if not lst:
            return
        i = 0
        while i < len(lst):
            it = lst[i]
            if w.time >= it[0]:
                del lst[i]
                if self._count(w, p) >= c['max_agents']:
                    # отряд полон: восстановление заменяет самого старого агента,
                    # иначе агент просто потерялся бы и отряд не восстановился
                    old = self._oldest(w, p)
                    if old is not None:
                        try:
                            w.agents.remove(old)
                        except ValueError:
                            pass
                pos = self._free_near(w, it[1], it[2], 40.0)
                if pos is not None:
                    self._spawn(w, p, pos[0], pos[1], it[3], mode=AS_ROAM, follow=None,
                                lvl=it[4], gen=it[5], tag='norm')
            else:
                i += 1

    def _oldest(self, w, p):
        """Самый старый агент обычного отряда (по id) — кандидат на замену."""
        best = None
        for a in w.agents:
            if a.owner is not p or a.dead:
                continue
            if a.d.get('tag', '') in OR_FREE_TAGS:
                continue
            if best is None or a.id < best.id:
                best = a
        return best

    # ------------------------------------------------------------------ хуки (вызываются из улучшений)
    def on_agent_kill(self, w, p, cx, e):
        """Убийство агентом: эволюция, каскадное развёртывание, рекурсивное делегирование."""
        m = p.mods
        a = cx.unit if cx is not None else None
        if a is None or a.owner is not p or a.dead:
            return
        c = p.c
        d = a.d
        dt = w.dt
        if m['or_l_evolution']:
            lvl = d.get('lvl', 0)
            if lvl < OR_EVO_MAX:
                d['lvl'] = lvl + 1
                a.lvl = lvl + 1
                # накопленный уровень сохраняется и переходит новым агентам
                c['keep'] = max(c['keep'], lvl + 1)
        d['cas_t'] = max(0.0, d.get('cas_t', 0.0) - dt)
        if m['or_l_cascade'] and d['cas_t'] <= 0.0:
            d['cas_t'] = OR_CASCADE_CD
            if self._tmp_count(w, p) < OR_TMP_MAX:
                kind = c['spec'] | a.mode
                pos = self._free_near(w, e.x, e.y, 30.0)
                if pos is not None:
                    self._spawn(w, p, pos[0], pos[1], kind, mode=a.mode, follow=a.follow,
                                life=OR_CASCADE_LIFE, tag='cascade')
        d['rec_t'] = max(0.0, d.get('rec_t', 0.0) - dt)
        if m['or_l_recursive'] and d.get('gen', 0) < OR_MAX_GEN and d['rec_t'] <= 0.0:
            d['rec_t'] = OR_REC_CD
            if self._child_count(w, p) < OR_CHILD_MAX and self._count(w, p) < c['max_agents'] + 2:
                self._spawn(w, p, a.x, a.y, a.kind, mode=a.mode, follow=a.follow, hpmul=0.6,
                            lvl=d.get('lvl', 0), gen=d.get('gen', 0) + 1, tag='child')

    def on_agent_death(self, w, p, u):
        """Гибель агента: взрыв при гибели и восстановление по «Отказоустойчивой архитектуре»."""
        m = p.mods
        if u.owner is not p:
            return
        c = p.c
        d = u.d
        if m['or_boom']:
            # взрыв откладываем до следующего тика: прямой вызов w.explode внутри шага
            # опасностей портит общий буфер обхода ядра
            pend = c.get('boom')
            if pend is None:
                pend = c['boom'] = []
            if len(pend) < 8:
                pend.append((u.x, u.y, OR_BOOM_R, u.dmg * 1.2))
        if m['or_l_resilient']:
            c['respawn'].append([w.time + OR_RESPAWN_CD, u.x, u.y, u.kind, d.get('lvl', 0), d.get('gen', 0)])
            if m['or_l_evolution']:
                c['keep'] = max(c['keep'], d.get('lvl', 0))

    def on_agent_shot(self, w, p, cx, proj):
        """«Распределённая архитектура»: выстрел одного агента повторяют другие."""
        m = p.mods
        if not m['or_l_distributed']:
            return
        a = cx.unit if cx is not None else None
        if a is None or a.owner is not p or a.dead:
            return
        pd = proj.d
        if pd is not None and pd.get('echo'):
            return
        if w.rnd.random() > OR_ECHO_CHANCE:
            return
        others = []
        for x in w.agents:
            if x.owner is not p or x.dead or x is a:
                continue
            if x.kind & (AS_ASSAULT | AS_SNIPER | AS_SABOTAGE | AS_HEAVY):
                others.append(x)
        if not others:
            return
        sp = sqrt(proj.vx * proj.vx + proj.vy * proj.vy) or 600.0
        ang = atan2(proj.vy, proj.vx)
        for i in range(min(OR_ECHO_N, len(others))):
            o = others[i]
            dd = dict(pd) if pd else {}
            dd['echo'] = True
            w.fire(proj.kind, o.x, o.y, cos(ang) * sp, sin(ang) * sp, proj.dmg * 0.6,
                   o.d['ctx'].child('echo'), r=proj.r, life=proj.life, fl=proj.fl,
                   pierce=proj.pierce, d=dd)

    # ------------------------------------------------------------------ вспомогательное
    def _cursor(self, p):
        ax = p.ax
        ay = p.ay
        if ax <= 0.0 and ay <= 0.0:
            ax = p.inp.get('ax', 0.0)
            ay = p.inp.get('ay', 0.0)
        return ax, ay

    def _spawn_point(self, w, p):
        """Свободная точка для агента: курсор, затем ближайшие свободные точки вокруг него."""
        nav = w.nav
        ax, ay = self._cursor(p)
        if nav.is_free(ax, ay, 11.0):
            return ax, ay
        for rad in (26.0, 52.0, 78.0, 104.0, OR_SPAWN_R):
            for i in range(8):
                a = i * TAU / 8.0
                x = ax + cos(a) * rad
                y = ay + sin(a) * rad
                if nav.is_free(x, y, 11.0):
                    return x, y
        return None

    def _free_near(self, w, x, y, rad):
        nav = w.nav
        if nav.is_free(x, y, 11.0):
            return x, y
        for r in (30.0, 60.0, 90.0):
            for i in range(8):
                a = i * TAU / 8.0
                nx = x + cos(a) * r
                ny = y + sin(a) * r
                if nav.is_free(nx, ny, 11.0):
                    return nx, ny
        return nav.nearest_free(x, y, 11.0, 8)

    def _near(self, mine, x, y, r):
        r2 = r * r
        for a in mine:
            if (a.x - x) ** 2 + (a.y - y) ** 2 < r2:
                return True
        return False

    def _count(self, w, p):
        """Число агентов в обычном лимите отряда."""
        n = 0
        for a in w.agents:
            if a.owner is not p or a.dead:
                continue
            if a.d.get('tag', '') in OR_FREE_TAGS:
                continue
            n += 1
        return n

    def _tmp_count(self, w, p):
        n = 0
        for a in w.agents:
            if a.owner is not p or a.dead:
                continue
            if a.d.get('tag', '') in ('scale', 'queue', 'cascade'):
                n += 1
        return n

    def _child_count(self, w, p):
        n = 0
        for a in w.agents:
            if a.owner is not p or a.dead:
                continue
            if a.d.get('tag', '') == 'child':
                n += 1
        return n

    # ------------------------------------------------------------------ интерфейс
    def card_extra(self, w, p):
        c = p.c
        ready = sum(1 for v in c.get('chg', ()) if v <= 0.0)
        return (('Агентов', len(c.get('agents', ()))), ('Лимит агентов', c.get('max_agents', 0)),
                ('Зарядов готово', '%d / %d' % (ready, c.get('chg_max', 0))),
                ('Режим агентов', {AS_ROAM: 'патруль', AS_FOLLOW: 'следование',
                                   OR_ESCORT_MODE: 'сопровождение'}.get(c.get('mode'), 'патруль')))

    def controls(self, w, p):
        return (p.c['mode'], sum(1 << m for m in self._modes(w, p)), p.c['max_agents'], OR_SWAP_R)

    def hud(self, w, p):
        c = p.c
        ready = sum(1 for v in c.get('chg', ()) if v <= 0.0)
        mx = max(1, c.get('chg_max', 1))
        return (ready, mx, 1.0 - ready / float(mx), len(c.get('agents', ())))


register_class(Orchestrator())
