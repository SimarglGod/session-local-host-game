# -*- coding: utf-8 -*-
"""Игроки: движение, способности, статусы, падение и спасение."""
from collections import deque

from .classes.base import CLASSES
from .abilities import state as ability_state
from .config import ATTACK_VISUAL_TIME, DOWN_TIME, DT, NO_HIT_REGEN_DELAY, REVIVE_HP, REVIVE_RANGE, REVIVE_TIME, STATUS_TICK
from .defs import STATUS
from .entities import Player
from .stats import init_mods, recalc_stats
from .util import num

STATUS_EVERY = max(1, int(round(STATUS_TICK / DT)))
HIST_EVERY = max(1, round(0.2 / DT))  # сохраняем интервалы истории при подтиках
KNOCKBACK_DECAY = 0.8 ** (DT * 30)
HIST_LEN = 48           # ~9.6 с при 30 Гц


class PlayerMixin:
    def recalc(self, p):
        return recalc_stats(self, p)

    # ------------------------------------------------------------------ состав
    def add_player(self, cid, name, cls_id, bot=False):
        cdef = CLASSES[cls_id]
        p = Player(self.next_pid, cid, name, cls_id, cdef, bot)
        self.next_pid += 1
        self.players[p.id] = p
        self.plist.append(p)
        if bot:
            self.has_bots = True
        self.reset_player(p)
        return p

    def reset_player(self, p):
        """Полный сброс состояния забега (класс сохраняется)."""
        init_mods(p)
        p.ups = {}
        p.up_list = []
        p.hooks = {}
        p.tags = {}
        p.builds = {}
        p.c = {}
        p.st = {}
        p.grid_buffs = {}
        p.cd = {'alt': 0.0, 'shift': 0.0, 'q': 0.0}
        p.cdmax = {'alt': 1.0, 'shift': 1.0, 'q': 1.0}
        p.wallet = 0
        p.cards = None
        p.card_src = ''
        p.card_set = 0
        p.pend = None
        p.ready = False
        p.kills = 0
        p.dmg = 0.0
        p.dmg_taken = 0.0
        p.heal = 0.0
        p.downs = 0
        p.unit_dmg = 0.0
        p.projects = 0
        p.downed = False
        p.dead = False
        p.barrier = 0.0
        p.inv = 0.0
        p.last_hurt = -99.0
        p.attack_until = 0.0
        p.bleed = 0.0
        p.rev = 0.0
        p.rev_tick = -1
        p.prevent_cd = 0.0
        p.dash_t = 0.0
        p.dash_vx = p.dash_vy = 0.0
        p.kvx = p.kvy = 0.0
        p.move_mul = 1.0
        p.fx = 0
        p.vx = p.vy = 0.0
        p.inp.update(mx=0.0, my=0.0, fire=False, alt=False, shift=False, q=False, reload=False, use=False,
                     fire_press=False, alt_press=False, dismantle=False)
        self.recalc(p)
        p.cdef.init(self, p)
        self.recalc(p)
        p.hp = p.max_hp
        p.hist = deque(maxlen=HIST_LEN) if p.cls == 'patcher' else None

    def set_class(self, p, cls_id):
        if p.cls == cls_id or cls_id not in CLASSES:
            return False
        p.cls = cls_id
        p.cdef = CLASSES[cls_id]
        self.reset_player(p)
        return True

    def remove_player(self, p):
        self.players.pop(p.id, None)
        try:
            self.plist.remove(p)
        except ValueError:
            pass

    def free_class(self, cls_id, exclude=None):
        """Класс свободен, если его не выбрал никто из живых игроков (кроме exclude)."""
        for q in self.plist:
            if q is not exclude and q.cls == cls_id and (q.online or q.bot):
                return False
        return True

    # ------------------------------------------------------------------ ввод
    def set_input(self, p, m):
        inp = p.inp
        seq = m.get('seq')
        if type(seq) is not int or not inp['seq'] < seq < 1 << 30:
            return
        try:
            mx = float(m.get('mx', 0.0))
            my = float(m.get('my', 0.0))
            aim = float(m.get('a', 0.0))
            ax = float(m.get('ax', 0.0))
            ay = float(m.get('ay', 0.0))
        except (TypeError, ValueError):
            return
        if mx != mx or my != my or aim != aim or ax != ax or ay != ay:
            return
        inp['mx'] = -1.0 if mx < -1.0 else (1.0 if mx > 1.0 else mx)
        inp['my'] = -1.0 if my < -1.0 else (1.0 if my > 1.0 else my)
        if -1e6 < aim < 1e6:
            inp['aim'] = aim
        inp['ax'] = min(self.map_w, max(0.0, ax))
        inp['ay'] = min(self.map_h, max(0.0, ay))
        inp['fire_press'] |= bool(m.get('fp')) or (bool(m.get('f')) and not inp['fire'])
        inp['fire'] = bool(m.get('f'))
        inp['alt_press'] |= bool(m.get('ap')) or (bool(m.get('alt')) and not inp['alt'])
        inp['alt'] = bool(m.get('alt'))
        inp['use'] = bool(m.get('use'))
        if m.get('sh'):
            inp['shift'] = True
        if m.get('q'):
            inp['q'] = True
        if m.get('rl'):
            inp['reload'] = True
        if m.get('x'):
            inp['dismantle'] = True
        inp['seq'] = seq  # ACK только после применения ввода в симуляции

    # ------------------------------------------------------------------ шаг
    def step_players(self):
        dt = DT
        nav = self.nav
        tick = self.tick
        for p in self.plist:
            if not p.online:
                p.off_t += dt
                continue
            if p.grid_buffs:
                expired = [k for k, (_, until) in p.grid_buffs.items() if until <= self.time]
                for k in expired:
                    del p.grid_buffs[k]
                p.dirty |= bool(expired)
            if p.dirty:
                self.recalc(p)
            st = p.st
            if st:
                self._tick_player_statuses(p, st)
            if p.inv > 0.0:
                p.inv -= dt
            cd = p.cd
            if cd['alt'] > 0.0:
                cd['alt'] -= dt
            if cd['shift'] > 0.0:
                cd['shift'] -= dt
            if cd['q'] > 0.0:
                cd['q'] -= dt
            if p.prevent_cd > 0.0:
                p.prevent_cd -= dt
            inp = p.inp
            p.seq = max(0, inp['seq'])
            fire_press = inp['fire_press']
            alt_press = inp['alt_press']
            dismantle = inp['dismantle']
            inp['fire_press'] = inp['alt_press'] = inp['dismantle'] = False
            if p.downed:
                inp['shift'] = inp['q'] = inp['reload'] = False
                self._step_downed(p, dt)
                continue
            if p.dead:
                inp['shift'] = inp['q'] = inp['reload'] = False
                continue
            if p.hp < p.max_hp:
                rg = p.s['regen']
                if rg > 0.0:
                    # регенерация идёт всегда, а без урона — втрое быстрее
                    if self.time - p.last_hurt >= NO_HIT_REGEN_DELAY:
                        rg *= 3.0
                    p.hp += rg * dt
                    if p.hp > p.max_hp:
                        p.hp = p.max_hp
            p.move_mul = 1.0
            # прицел обновляется до способностей: выстрел должен идти туда, куда смотрит игрок сейчас
            p.aim = inp['aim']
            p.ax = inp['ax']
            p.ay = inp['ay']
            cdef = p.cdef
            stun = 'stun' in st or 'paral' in st
            sup = 'suppress' in st
            if stun:
                inp['shift'] = inp['q'] = inp['reload'] = False
            else:
                if inp['q']:
                    inp['q'] = False
                    cdef.q(self, p)
                if dismantle:
                    cdef.dismantle(self, p)
                fire = fire_press or (inp['fire'] and (not cdef.primary_on_press or p.bot))
                if fire:
                    next_id = self.nid
                    cdef.primary(self, p)
                    if self.nid != next_id:
                        p.attack_until = self.time + ATTACK_VISUAL_TIME
                if (inp['alt'] or alt_press) and not sup:
                    cdef.secondary(self, p)
                if inp['shift']:
                    inp['shift'] = False
                    if not sup:
                        cdef.shift(self, p)
                if inp['reload']:
                    inp['reload'] = False
                    cdef.reload(self, p)
            if inp['use'] and not stun:
                if not self._try_revive(p, dt):
                    cdef.use(self, p)
            cdef.tick(self, p, dt)
            if self.tick % max(1, round(0.25 / dt)) == 0:
                active = ability_state(self, p)
                if active != p.c.get('_skill_state'):
                    p.c['_skill_state'] = active
                    p.msgs.append({'t': 'skill_state', 'active': active})
            hs = p.hooks.get('tick')
            if hs:
                for h in hs:
                    h(self, p, None, dt, 0, 0)
            if p.s['buff_count']:
                self.mark(p, 'buff_synergy', p.x, p.y, 31.0, min(1.0, p.s['buff_count'] * 0.22))
            if p.s['devotion']:
                self.mark(p, 'devotion', p.x, p.y, 36.0, min(1.0, 0.25 + p.s['devotion']))
            # ---- движение
            mx = inp['mx']
            my = inp['my']
            l2 = mx * mx + my * my
            if l2 > 1.0:
                l = l2 ** 0.5
                mx /= l
                my /= l
            if p.dash_t > 0.0:
                p.dash_t -= dt
                vx = p.dash_vx
                vy = p.dash_vy
            else:
                sp = p.s['speed'] * p.move_mul
                vx = mx * sp
                vy = my * sp
            if p.kvx or p.kvy:
                vx += p.kvx
                vy += p.kvy
                p.kvx *= KNOCKBACK_DECAY
                p.kvy *= KNOCKBACK_DECAY
                if -2.0 < p.kvx < 2.0 and -2.0 < p.kvy < 2.0:
                    p.kvx = p.kvy = 0.0
            if stun or 'root' in st:
                vx = vy = 0.0
            p.vx = vx
            p.vy = vy
            p.x += vx * dt
            p.y += vy * dt
            p.x, p.y = nav.resolve(p.x, p.y, p.r)
            cdef.visuals(self, p)
            h_ = p.hist
            if h_ is not None and tick % HIST_EVERY == 0:
                self._remember(p)

    def _remember(self, p):
        buffs = ()
        if p.mods['pt_l_roll']:
            buffs = tuple((k, v[0], v[1] - self.time, v[3]) for k, v in p.st.items()
                          if STATUS[k][0] == 'buff' and k not in ('invuln', 'patcher_experiment') and v[1] > self.time)
        p.hist.append((self.time, p.x, p.y, p.hp, buffs))

    def teleport(self, p, x, y):
        """Перемещение игрока в точку (Skip, Откат версии, Перенос процесса).
        Возвращает True, если конечная позиция доступна; иначе игрок остаётся на месте."""
        pos = self.nav.nearest_free(x, y, p.r)
        if pos is None or p.downed or p.dead:
            return False
        x0 = p.x
        y0 = p.y
        p.x, p.y = pos
        p.vx = p.vy = 0.0
        p.kvx = p.kvy = 0.0
        p.dash_t = 0.0
        if p.hist is not None:
            self._remember(p)
        self.fx.append(('teleport', p.id, x0, y0, p.x, p.y))
        return True

    def _tick_player_statuses(self, p, st):
        if self.tick % STATUS_EVERY == 0:
            for k in ('burn', 'poison'):
                e = st.get(k)
                if e is not None:
                    self.hurt_player(p, e[0], None, 91)
        now = self.time
        for k in list(st):
            if st[k][1] <= now:
                del st[k]
                p.dirty = True

    def _step_downed(self, p, dt):
        p.bleed -= dt
        if p.rev_tick != self.tick - 1:
            if p.rev > 0.0:
                p.rev = max(0.0, p.rev - dt / 4.0)
        if p.bleed <= 0.0:
            p.downed = False
            p.dead = True
            p.rev = 0.0
            self.fx.append(('dead', p.id))
            self.check_defeat()

    def _try_revive(self, p, dt):
        """E рядом с павшим союзником: спасение занимает REVIVE_TIME секунд."""
        best = None
        bd = REVIVE_RANGE * REVIVE_RANGE
        for q in self.plist:
            if q is p or not q.downed or not q.online:
                continue
            d2 = (q.x - p.x) ** 2 + (q.y - p.y) ** 2
            if d2 < bd:
                bd = d2
                best = q
        if best is None:
            return False
        best.rev_tick = self.tick
        best.rev += dt / REVIVE_TIME * (1.0 + p.mods.get('revive_speed', 0.0) / 100.0)
        if best.rev >= 1.0:
            self.revive_player(best, REVIVE_HP, p)
        return True
