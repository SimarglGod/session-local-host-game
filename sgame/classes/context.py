# -*- coding: utf-8 -*-
"""Контекст — живучий смешанный класс: постоянная поражающая аура, орбитальные шары, поддержка.

Основная механика: аура вокруг игрока, которая проходит через стены и периодически наносит урон.
ЛКМ — временное расширение ауры (после расширения аура сжимается и восстанавливается),
ПКМ — «Переполнение контекста» (чрезвычайно большая усиленная аура),
Shift — «Очистка контекста» (отталкивание, уничтожение снарядов, снятие отрицательных эффектов).
"""
from ..defs import ALLY, EF_DEAD, P_ECHO, P_ORB
from ..hazards import area_damage
from ..util import atan2, cos, num, sin
from ..abilities import notice
from .base import ClassDef, cast, ctx, register_class, ring

# ---------------------------------------------------------------------- базовые числа
CTX_R = 180.0          # базовый радиус ауры
CTX_DMG = 16.0         # базовый урон ауры за импульс
CTX_IV = 0.5           # базовый период нанесения урона ауры, с
CTX_EXPAND = 2.0       # во сколько раз аура расширяется при ЛКМ
CTX_EXPAND_T = 1.5     # максимальная длительность расширения, с
CTX_EXPAND_SPD = 1.4   # скорость расширения (доля базового радиуса в секунду)
CTX_COLLAPSE = 0.55    # во сколько раз аура сжимается после расширения
CTX_RECOVER = 0.55     # скорость восстановления радиуса (доля базового радиуса в секунду)
CTX_CENTER_FRAC = 0.35  # доля радиуса ауры, в которой действует бонус к центру
CTX_OVF_R = 3.0        # множитель радиуса при «Переполнении контекста»
CTX_OVF_T = 2.6        # длительность переполнения, с
CTX_OVF_DMG = 2.2      # множитель урона при переполнении
CTX_OVF_CD = 12.0      # базовая перезарядка ПКМ, с
CTX_CLEAN_R = 340.0    # радиус «Очистки контекста»
CTX_CLEAN_FORCE = 560.0  # сила отталкивания
CTX_CLEAN_CD = 8.0     # базовая перезарядка Shift, с
CTX_ORB_R = 100.0      # радиус орбиты шаров
CTX_ORB_BALL = 15.0    # радиус шара
CTX_ORB_DMG = 18.0     # урон шара за импульс
CTX_ORB_IV = 0.35      # период нанесения урона шарами, с
CTX_ORB_SPD = 2.1      # скорость вращения шаров, рад/с
CTX_ORB_SHOT_IV = 1.3  # период выстрелов шаров, с
CTX_GROW = 12.0        # прирост радиуса ауры за убийство, px
CTX_GROW_T = 3.0       # время, в течение которого прирост держится, с
CTX_ACCUM_RATE = 0.05  # прирост множителя урона за секунду в ауре
CTX_ARMOR_RATE = 4.0   # накопление брони в ауре, в секунду
CTX_ARMOR_DECAY = 12.0 # убывание накопленной брони после выхода из ауры, в секунду
CTX_SYNC_CD = 1.2      # ускорение способностей союзников при синхронизации, с


class Context(ClassDef):
    id = 'context'
    name = 'Контекст'
    color = '#a855f7'
    desc = ('Живучий смешанный класс: постоянно действующая поражающая аура, '
            'орбитальные шары и поддержка союзников.')
    role = 'Аура / Поддержка'
    base = dict(max_hp=140.0, armor=14.0, regen=1.2, speed=252.0, mag=0.0, charges=0.0, proj_count=1)
    keys = ('ctx_radius', 'ctx_dmg', 'ctx_rate', 'ctx_expand', 'ctx_collapse', 'ctx_center', 'ctx_pulse',
            'ctx_trail', 'ctx_ring', 'ctx_intercept', 'ctx_neg', 'ctx_neg_pow', 'ctx_orbit', 'ctx_orbit_n',
            'ctx_orbit_spd', 'ctx_orbit_size', 'ctx_orb_rev', 'ctx_orb_shot', 'ctx_orb_dmg', 'ctx_ovf_r',
            'ctx_ovf_cd', 'ctx_clean_cd', 'ctx_pos_dmg', 'ctx_pos_rate', 'ctx_pos_armor', 'ctx_pos_cdr',
            'ctx_pos_regen', 'ctx_pos_speed', 'ctx_pos_barrier', 'ctx_armor_stack', 'ctx_l_unlimited',
            'ctx_l_collapse', 'ctx_l_orbit', 'ctx_l_epidemic', 'ctx_l_distributed', 'ctx_l_cleanse',
            'ctx_l_accum', 'ctx_l_defense', 'ctx_l_collective', 'ctx_l_regen', 'ctx_l_sync', 'ctx_l_guard',
            'ctx_l_power', 'ctx_l_persist', 'ctx_l_compat')
    cds = {'alt': CTX_OVF_CD, 'shift': CTX_CLEAN_CD, 'q': 0.0}

    # ------------------------------------------------------------------ состояние
    def init(self, w, p):
        c = p.c
        c['radius'] = CTX_R
        c['phase'] = 'idle'          # idle | expand | collapse
        c['expand_t'] = 0.0
        c['dmg_t'] = 0.0
        c['orb_t'] = 0.0
        c['shot_t'] = 0.0
        c['pulse_t'] = 2.0
        c['ring_t'] = 3.0
        c['trail_t'] = 0.0
        c['bar_t'] = 2.0
        c['ovf_t'] = 0.0
        c['clean_visual_until'] = 0.0
        c['guard_cd'] = 0.0
        c['grow'] = 0.0              # накопленный радиус от убийств
        c['grow_t'] = 0.0
        c['acc'] = {}                # накопленное время врага в ауре
        c['members'] = []            # участники ауры (союзники)
        c['in_aura'] = set()         # id участников в прошлый тик
        c['armor_bank'] = {}         # накопленная броня по игрокам
        c['sync_cd'] = {}            # предыдущие перезарядки союзников
        c['orbs'] = []               # орбитальные поражающие шары

    # ------------------------------------------------------------------ производные величины
    def recalc(self, w, p):
        c = p.c
        m = p.mods
        s = p.s
        c['r0'] = CTX_R * (1.0 + m['ctx_radius'] / 100.0)
        c['dmg'] = CTX_DMG * s['dmg'] * (1.0 + m['ctx_dmg'] / 100.0)
        rate = s['rate'] * (1.0 + m['ctx_rate'] / 100.0)
        c['iv'] = max(0.12, CTX_IV / max(0.05, rate))
        c['expand_mul'] = CTX_EXPAND * (1.0 + m['ctx_expand'] / 100.0)
        c['collapse_mul'] = max(0.2, CTX_COLLAPSE * (1.0 - min(0.45, m['ctx_collapse'] / 100.0)))
        c['expand_t_max'] = CTX_EXPAND_T
        c['center_bonus'] = m['ctx_center'] / 100.0
        c['ovf_r'] = CTX_OVF_R * (1.0 + m['ctx_ovf_r'] / 100.0)
        c['ovf_dmg'] = CTX_OVF_DMG
        c['ovf_cd'] = CTX_OVF_CD / (1.0 + m['ctx_ovf_cd'] / 100.0)
        c['clean_cd'] = CTX_CLEAN_CD / (1.0 + m['ctx_clean_cd'] / 100.0)
        c['clean_r'] = CTX_CLEAN_R
        # ---- накопление брони в ауре
        if m['ctx_l_defense']:
            c['armor_rate'] = CTX_ARMOR_RATE
            c['armor_max'] = 1e12          # у легендарного таланта искусственного потолка нет
            c['armor_decay'] = CTX_ARMOR_DECAY
        else:
            c['armor_rate'] = 0.0
            c['armor_max'] = 0.0
            c['armor_decay'] = 0.0
        # ---- орбитальные шары
        n = 0
        if m['ctx_orbit']:
            n = 1 + int(m['ctx_orbit_n'])
        c['orb_n'] = n
        orbs = c.get('orbs')
        if orbs is None:
            orbs = []
            c['orbs'] = orbs
        c['orb_r'] = CTX_ORB_R * (1.0 + min(0.8, m['ctx_radius'] / 300.0))
        c['orb_ball'] = CTX_ORB_BALL * (1.0 + m['ctx_orbit_size'] / 100.0)
        c['orb_spd'] = CTX_ORB_SPD * (1.0 + m['ctx_orbit_spd'] / 100.0)
        c['orb_iv'] = max(0.1, CTX_ORB_IV / max(0.05, rate))
        c['orb_dmg'] = (CTX_ORB_DMG * s['dmg'] * (1.0 + m['ctx_orb_dmg'] / 100.0)
                        * (1.0 + m['ctx_orbit_size'] / 200.0))
        rev = 1.0 if m['ctx_orb_rev'] else 0.0
        sync = 1.0 if m['ctx_l_orbit'] else 0.0
        while len(orbs) < n:
            orbs.append({'a': 0.0, 'dir': 1.0, 'w': c['orb_spd'], 'dmg': c['orb_dmg']})
        while len(orbs) > n:
            orbs.pop()
        for i, o in enumerate(orbs):
            o['w'] = c['orb_spd']
            o['dir'] = -1.0 if (rev and i % 2 == 1) else 1.0
            # «Орбитальная система»: шары усиливают друг друга
            o['dmg'] = c['orb_dmg'] * (1.0 + sync * 0.15 * max(0, len(orbs) - 1))

    # ------------------------------------------------------------------ тик
    def tick(self, w, p, dt):
        c = p.c
        m = p.mods
        if c['guard_cd'] > 0.0:
            c['guard_cd'] -= dt
        # ---- рост радиуса от убийств («Неограниченный контекст»)
        if c['grow'] > 0.0:
            if c['grow_t'] > 0.0:
                c['grow_t'] -= dt
            else:
                c['grow'] = max(0.0, c['grow'] - 16.0 * dt)
        self._radius(w, p, dt)
        # ---- отпускание ЛКМ завершает расширение: аура сжимается
        if c['phase'] == 'expand' and not p.inp['fire']:
            self._collapse(w, p)
        # ---- урон ауры
        c['dmg_t'] -= dt
        if c['dmg_t'] <= 0.0:
            c['dmg_t'] = c['iv']
            self._aura(w, p)
        # ---- орбитальные шары
        self._orbs(w, p, dt)
        # ---- дополнительные механики
        if m['ctx_pulse']:
            c['pulse_t'] -= dt
            if c['pulse_t'] <= 0.0:
                c['pulse_t'] = 3.0
                w.explode(p.x, p.y, 120.0 * (1.0 + 0.1 * m['ctx_pulse']), c['dmg'] * 1.8, ctx(w, p, 'aura'))
        if m['ctx_ring']:
            c['ring_t'] -= dt
            if c['ring_t'] <= 0.0:
                c['ring_t'] = 4.0
                self._ring(w, p)
        if m['ctx_trail']:
            c['trail_t'] -= dt
            if c['trail_t'] <= 0.0:
                c['trail_t'] = 0.6
                w.area('ctx_trail', p.x, p.y, 30.0, 2.4, 0.5, ALLY, area_damage,
                       power=c['dmg'] * 0.7, owner=p, src=ctx(w, p, 'aura'))
        if m['ctx_pos_barrier']:
            c['bar_t'] -= dt
            if c['bar_t'] <= 0.0:
                c['bar_t'] = 3.0
                for q in c['members']:
                    w.add_barrier(q, m['ctx_pos_barrier'])
        # ---- «Общая регенерация»: избыток регенерации при полном здоровье → барьер
        if m['ctx_l_regen'] and p.hp >= p.max_hp - 0.5:
            w.add_barrier(p, p.s['regen'] * dt * 0.5)
        # ---- «Синхронизация»: способности союзников ускоряют способности участников ауры
        if m['ctx_l_sync']:
            self._sync(w, p)

    # ------------------------------------------------------------------ радиус ауры
    def _radius(self, w, p, dt):
        c = p.c
        base = c['r0'] + c['grow']
        if c['ovf_t'] > 0.0:
            c['ovf_t'] -= dt
            c['radius'] = base * c['ovf_r']
            return
        ph = c['phase']
        if ph == 'expand':
            target = base * c['expand_mul']
            if c['radius'] < target:
                c['radius'] = min(target, c['radius'] + base * CTX_EXPAND_SPD * dt)
            c['expand_t'] -= dt
            if c['expand_t'] <= 0.0:
                self._collapse(w, p)
        elif ph == 'collapse':
            c['radius'] = min(base, c['radius'] + base * CTX_RECOVER * dt)
            if c['radius'] >= base - 0.5:
                c['radius'] = base
                c['phase'] = 'idle'
        else:
            step = base * CTX_RECOVER * dt
            if c['radius'] < base:
                c['radius'] = min(base, c['radius'] + step)
            elif c['radius'] > base:
                c['radius'] = max(base, c['radius'] - step)

    def _collapse(self, w, p):
        """Сжатие ауры: радиус падает ниже обычного и затем восстанавливается."""
        c = p.c
        c['phase'] = 'collapse'
        c['radius'] = c['r0'] * c['collapse_mul'] + c['grow'] * 0.5
        if p.mods['ctx_l_collapse']:
            # «Коллапс»: сжатие наносит мощный дополнительный урон
            dmg = c['dmg'] * (2.0 + p.mods['ctx_collapse'] / 100.0)
            w.explode(p.x, p.y, c['radius'] + 30.0, num(dmg), ctx(w, p, 'aura').child('collapse'))
        w.fx.append(('boom', p.x, p.y, int(c['radius']), 2))

    # ------------------------------------------------------------------ удар ауры
    def _aura(self, w, p):
        c = p.c
        m = p.mods
        r = c['radius']
        cx = ctx(w, p, 'aura')
        dmg = c['dmg']
        if c['ovf_t'] > 0.0:
            dmg *= c['ovf_dmg']
        members = self._members(w, p, r)
        c['members'] = members
        # ---- урон противникам в ауре
        tgt = []
        w.enemies_in(p.x, p.y, r, tgt)
        acc = c['acc']
        seen = set()
        center_r = r * CTX_CENTER_FRAC
        cb = c['center_bonus']
        neg = m['ctx_neg']
        neg_pow = 0.06 * (1.0 + m['ctx_neg_pow'] / 100.0)
        accum = m['ctx_l_accum']
        for e in tgt:
            if e.fl & EF_DEAD or e.id in seen:
                continue
            seen.add(e.id)
            d = dmg
            if cb > 0.0:
                dx = e.x - p.x
                dy = e.y - p.y
                if dx * dx + dy * dy < center_r * center_r:
                    d *= 1.0 + cb
            t = acc.get(e.id, 0.0) + c['iv']
            acc[e.id] = t
            if accum:
                # «Бесконечное накопление»: время в ауре увеличивает получаемый урон
                d *= 1.0 + t * CTX_ACCUM_RATE
            w.hurt_enemy(e, num(d), cx, e.x, e.y)
            if neg and not (e.fl & EF_DEAD):
                w.add_status(e, 'slow', neg_pow, 1.5, p)
                w.add_status(e, 'weak', neg_pow, 1.5, p)
        if len(acc) > len(seen):
            for eid in [k for k in acc if k not in seen]:
                del acc[eid]
        # ---- положительные эффекты ауры (и на самого Контекста)
        self._buffs(w, p, members)
        # ---- перехват вражеских снарядов
        if m['ctx_intercept']:
            w.clear_enemy_bullets(p.x, p.y, r, cx)
        # ---- «Распределённый контекст»: ослабленные копии ауры у союзников
        if m['ctx_l_distributed']:
            for q in members:
                if q is p:
                    continue
                self._mini_aura(w, q, r * 0.45, dmg * 0.35, cx)

    def _mini_aura(self, w, q, r, dmg, cx):
        """Ослабленная копия ауры вокруг союзника."""
        tgt = []
        w.enemies_in(q.x, q.y, r, tgt)
        seen = set()
        for e in tgt:
            if e.fl & EF_DEAD or e.id in seen:
                continue
            seen.add(e.id)
            w.hurt_enemy(e, num(dmg), cx, e.x, e.y)

    def _members(self, w, p, r):
        """Участники ауры: союзники (и сам Контекст) внутри её радиуса."""
        out = []
        for q in w.plist:
            if q.downed or q.dead or not q.online:
                continue
            dx = q.x - p.x
            dy = q.y - p.y
            rr = r + q.r
            if dx * dx + dy * dy <= rr * rr:
                out.append(q)
        return out

    # ------------------------------------------------------------------ положительные эффекты ауры
    def _buffs(self, w, p, members):
        c = p.c
        m = p.mods
        persist = m['ctx_l_persist']
        dur = 8.0 if persist else 1.3
        effs = []
        if m['ctx_pos_dmg']:
            effs.append(('aura_dmg', m['ctx_pos_dmg'] / 100.0))
        if m['ctx_pos_rate']:
            effs.append(('rate_up', m['ctx_pos_rate'] / 100.0))
        if m['ctx_pos_cdr']:
            effs.append(('cdr_up', m['ctx_pos_cdr'] / 100.0))
        if m['ctx_pos_speed']:
            effs.append(('speed_up', m['ctx_pos_speed'] / 100.0))
        n = len(effs)
        if m['ctx_pos_regen']:
            n += 1
        if m['ctx_pos_barrier']:
            n += 1
        k = 1.0
        # «Абсолютная совместимость»: положительные эффекты усиливают друг друга
        if m['ctx_l_compat'] and n > 1:
            k += 0.12 * (n - 1)
        # «Коллективная мощность»: союзники в ауре усиливают её положительные эффекты
        if m['ctx_l_collective']:
            k *= 1.0 + 0.25 * max(0, len(members) - 1)
        # ---- накопленная броня
        bank = c['armor_bank']
        inside = set(q.id for q in members)
        rate = c['armor_rate']
        if rate > 0.0:
            for q in w.plist:
                if q.downed or q.dead or not q.online:
                    continue
                if q.id in inside:
                    v = min(c['armor_max'], bank.get(q.id, 0.0) + rate * c['iv'])
                    bank[q.id] = v
                else:
                    v = bank.get(q.id, 0.0)
                    if v > 0.0:
                        v = max(0.0, v - c['armor_decay'] * c['iv'])
                        if v <= 0.0:
                            del bank[q.id]
                        else:
                            bank[q.id] = v
        for q in members:
            for kind, power in effs:
                w.add_status(q, kind, power * k, dur, p, set=True)
            ar = bank.get(q.id, 0.0)
            if m['ctx_pos_armor']:
                ar += m['ctx_pos_armor'] * k
            if ar > 0.0:
                w.add_status(q, 'armor_up', ar, dur, p, set=True)
            if m['ctx_pos_regen']:
                w.heal_player(q, m['ctx_pos_regen'] * c['iv'], p)
        # вне ауры остаётся только затухающая накопленная броня
        if rate > 0.0:
            for q in w.plist:
                if q.id in inside or q.downed or q.dead or not q.online:
                    continue
                v = bank.get(q.id, 0.0)
                if v > 0.0:
                    w.add_status(q, 'armor_up', v, dur, p, set=True)
        # ---- выход из ауры: снимаем наложенные эффекты (если нет «Сохранённого контекста»)
        if not persist:
            old = c['in_aura']
            for qid in old - inside:
                q = w.players.get(qid)
                if q is None:
                    continue
                for kind, _ in effs:
                    w.clear_status(q, kind)
        c['in_aura'] = inside

    # ------------------------------------------------------------------ орбитальные шары
    def visuals(self, w, p):
        c = p.c
        w.mark(p, 'aura', p.x, p.y, c['radius'])
        if c['phase'] == 'expand':
            w.mark(p, 'aura_expand', p.x, p.y, c['radius'])
        if c['ovf_t'] > 0.0:
            w.mark(p, 'aura_overflow', p.x, p.y, c['radius'], c['ovf_t'] / CTX_OVF_T)
        if c['center_bonus'] > 0.0:
            strength = 0.62 + 0.38 * c['center_bonus'] / (0.65 + c['center_bonus'])
            w.mark(p, 'aura_core', p.x, p.y, c['radius'] * CTX_CENTER_FRAC, strength)
        if w.time < c['clean_visual_until']:
            w.mark(p, 'aura_cleanse', p.x, p.y, c['clean_r'], (c['clean_visual_until'] - w.time) / 0.6)
        if w.time < c.get('expand_guard_until', 0.0):
            w.mark(p, 'aura_guard', p.x, p.y, 31.0)
        orbit = 'orb_linked' if p.mods['ctx_l_orbit'] and len(c['orbs']) > 1 else 'orb'
        for orb in c['orbs']:
            x = p.x + cos(orb['a']) * c['orb_r']
            y = p.y + sin(orb['a']) * c['orb_r']
            w.mark(p, orbit, x, y, c['orb_ball'])

    def _orbs(self, w, p, dt):
        c = p.c
        orbs = c['orbs']
        if not orbs:
            return
        for o in orbs:
            o['a'] += o['w'] * o['dir'] * dt
        c['orb_t'] -= dt
        if c['orb_t'] <= 0.0:
            c['orb_t'] = c['orb_iv']
            cx = ctx(w, p, 'orbit')
            for o in orbs:
                ox = p.x + cos(o['a']) * c['orb_r']
                oy = p.y + sin(o['a']) * c['orb_r']
                tgt = []
                w.enemies_in(ox, oy, c['orb_ball'], tgt)
                seen = set()
                for e in tgt:
                    if e.fl & EF_DEAD or e.id in seen:
                        continue
                    seen.add(e.id)
                    w.hurt_enemy(e, o['dmg'], cx, e.x, e.y)
        # ---- выстрелы орбитальных шаров
        if p.mods['ctx_orb_shot']:
            c['shot_t'] -= dt
            if c['shot_t'] <= 0.0:
                c['shot_t'] = CTX_ORB_SHOT_IV
                cx = ctx(w, p, 'orbit')
                for o in orbs:
                    ox = p.x + cos(o['a']) * c['orb_r']
                    oy = p.y + sin(o['a']) * c['orb_r']
                    t = w.nearest_enemy(ox, oy, 520.0)
                    if t is None:
                        continue
                    a = atan2(t.y - oy, t.x - ox)
                    w.fire(P_ORB, ox, oy, cos(a) * 660.0, sin(a) * 660.0, o['dmg'] * 0.7, cx,
                           r=6.0, life=0.9)

    # ------------------------------------------------------------------ внешнее кольцо
    def _ring(self, w, p):
        """Расширяющееся кольцо урона вокруг Контекста."""
        c = p.c
        cx = ctx(w, p, 'aura')
        dmg = c['dmg'] * 1.3
        for a in ring(14):
            w.fire(P_ECHO, p.x, p.y, cos(a) * 420.0, sin(a) * 420.0, dmg, cx, r=7.0, life=1.4)
        w.fx.append(('boom', p.x, p.y, 60, 3))

    # ------------------------------------------------------------------ синхронизация
    def _sync(self, w, p):
        """Способности союзников в ауре ускоряют соответствующие способности участников ауры."""
        c = p.c
        sync = c['sync_cd']
        members = c['members']
        for q in w.plist:
            if q.downed or q.dead or not q.online:
                continue
            prev = sync.get(q.id)
            if prev is None:
                sync[q.id] = {'alt': q.cd['alt'], 'shift': q.cd['shift'], 'q': q.cd['q']}
                continue
            for slot in ('alt', 'shift', 'q'):
                v = q.cd[slot]
                if v > prev[slot] + 1e-6:
                    for t in members:
                        if t.cd[slot] > 0.0:
                            t.cd[slot] = max(0.0, t.cd[slot] - CTX_SYNC_CD)
                prev[slot] = v

    # ------------------------------------------------------------------ ЛКМ: расширение ауры
    def primary(self, w, p):
        c = p.c
        if c['phase'] != 'idle':
            notice(w, p, 'Аура ещё проходит цикл расширения и восстановления')
            return
        c['phase'] = 'expand'
        c['expand_t'] = c['expand_t_max']
        if p.mods['ctx_armor_stack'] and w.time >= c.get('expand_barrier_at', 0.0):
            c['expand_barrier_at'] = w.time + 8.0
            c['expand_guard_until'] = w.time + 2.0
            w.add_status(p, 'armor_up', p.mods['ctx_armor_stack'], 2.0, p)
            w.fx.append(('pulse', p.x, p.y, 74.0, 1))

    # ------------------------------------------------------------------ ПКМ: Переполнение контекста
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['ovf_cd']):
            return
        c['ovf_t'] = CTX_OVF_T
        c['phase'] = 'idle'

    # ------------------------------------------------------------------ Shift: Очистка контекста
    def shift(self, w, p):
        c = p.c
        if not cast(w, p, 'shift', c['clean_cd']):
            return
        cx = ctx(w, p, 'shift')
        r = c['clean_r']
        c['clean_visual_until'] = w.time + 0.6
        # ---- отталкивание ближайших противников
        out = []
        w.enemies_in(p.x, p.y, r, out)
        seen = set()
        for e in out:
            if e.fl & EF_DEAD or e.id in seen:
                continue
            seen.add(e.id)
            dx = e.x - p.x
            dy = e.y - p.y
            if dx * dx + dy * dy > 1e-6:
                w.knock(e, dx, dy, CTX_CLEAN_FORCE)
        # ---- уничтожение вражеских снарядов
        if p.mods['ctx_l_cleanse']:
            # «Абсолютная очистка»: каждый снаряд создаёт поражающий импульс
            def conv(b):
                w.explode(b.x, b.y, 46.0, num(c['dmg'] * 1.5), cx.child('cleanse'))
            w.clear_enemy_bullets(p.x, p.y, r, cx, conv)
        else:
            w.clear_enemy_bullets(p.x, p.y, r, cx)
        # ---- снятие отрицательных эффектов с Контекста
        w.cleanse(p)

    # ------------------------------------------------------------------ панель характеристик
    def card_extra(self, w, p):
        c = p.c
        return (('Радиус ауры', round(c.get('radius', 0.0))),
                ('Урон ауры', round(c.get('dmg', 0.0), 1)),
                ('Период ауры, с', round(c.get('iv', 0.0), 2)),
                ('Орбитальных шаров', len(c.get('orbs', ()))))


register_class(Context())
