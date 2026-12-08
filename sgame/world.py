# -*- coding: utf-8 -*-
"""Мир: состояние забега и игровой цикл (фиксированный шаг симуляции)."""
import random
import time
from collections import deque

from . import upgrades
from . import bosses  # noqa: F401  (регистрация преподавателей до первого использования)
from . import upg  # noqa: F401  (регистрация контента улучшений)
from .combat import CombatMixin
from .config import (BOSS_RARITY, BREAK_TIME, BREAK_TIME_BOSS, COUNTDOWN, DT, FREE_RARITY, NORMAL_PER_STAGE,
                     STATUS_TICK)
from .defs import EF_BOSS, EF_DEAD, EF_ELITE, EF_SUMMONED
from .director import Director
from .economy import Economy
from .enemies.core import EnemyMixin
from .grid import SpatialHash
from .hazards import HazardMixin, ZF_CANCELLED
from .maps import get_map
from .nav import NavGrid
from .players import STATUS_EVERY, PlayerMixin
from .projects import Projects, make_devs
from .projectiles import ProjMixin
from .units import UnitMixin

TOTAL_WAVES = 9 * (NORMAL_PER_STAGE + 1)
GRAVE_TIME = 3.0          # сколько секунд погибший противник не возвращается в пул объектов


class World(CombatMixin, ProjMixin, HazardMixin, EnemyMixin, UnitMixin, PlayerMixin):
    def __init__(self, map_name='campus', seed=None):
        self.rnd = random.Random(seed)
        self.dt = DT
        self.players = {}
        self.plist = []
        self.next_pid = 1
        self.cfg = {'mode': 'session', 'map': map_name, 'bots': 0, 'difficulty': 'normal'}
        self.ghooks = {}
        self.has_bots = False           # есть ли боты (для поля пути к противникам)
        self.player_dmg_mul = 1.0      # множитель входящего урона по игрокам (песочница)
        self.dev_dirty_t = 0.0
        self._epool = []
        self._grave = []          # погибшие противники: 3 с лежат здесь, чтобы ссылки на них успели освободиться
        self._ppool = []
        self._q1 = []
        self._q2 = []
        self._qfree = {1: [self._q1], 2: [self._q2]}
        self._qbusy = {1: [], 2: []}
        self.load_map(map_name)
        self.dir = Director(self)
        self.proj = Projects(self)
        self.eco = Economy(self)
        self.bots = None
        self.sbx = None
        self.reset()

    # ------------------------------------------------------------------ карта и сброс
    def qtake(self, n):
        """Буфер для результата запроса по пространственному хешу (n = 1 или 2).

        Если оба буфера уже заняты перебором (вложенный вызов из хука — например, взрыв
        противника внутри удара зоны), выдаётся новый список: общий буфер нельзя очищать,
        пока по нему идёт цикл. После перебора буфер возвращается вызовом qgive(n)."""
        free = self._qfree[n]
        if free:
            out = free.pop()
            del out[:]
        else:
            out = []
        self._qbusy[n].append(out)
        return out

    def qgive(self, n):
        """Вернуть буфер, взятый qtake(n)."""
        out = self._qbusy[n].pop()
        out.clear()  # не удерживать мёртвые сущности между запросами
        self._qfree[n].append(out)

    def release_query_buffers(self):
        for n in self._qbusy:
            while self._qbusy[n]:
                self.qgive(n)

    def load_map(self, name):
        m = get_map(name)
        self.map_name = name
        self.map = m
        self.map_w = m['w']
        self.map_h = m['h']
        self.nav = NavGrid(m['gw'], m['gh'], bytearray(m['blocked']))
        self.hash = SpatialHash(m['w'], m['h'])
        self.thash = SpatialHash(m['w'], m['h'])
        self.emask = bytearray(self.hash.gw * self.hash.gh)      # клетки с противниками в досягаемости снаряда
        self.tmask = bytearray(self.thash.gw * self.thash.gh)    # клетки с игроками и союзными единицами
        self.emask_used = []
        self.tmask_used = []

    def reset(self):
        self.phase = 'lobby'
        self.phase_t = 0.0
        self.paused = False
        self.time = 0.0
        self.tick = 0
        self.nid = 1
        self.card_set = 0
        self.defeat_reason = ''
        self.enemies = []
        self._enemy_hash_dirty = True
        self._enemy_hash_size = 0
        self.bosses = []
        self._grave = []
        self.agents = []
        self.structs = []
        self.devs = []
        self.pb = []
        self.eb = []
        self.zones = []
        self.zone_aftermath = deque()
        self.areas = []
        self.links = []
        self.fronts = []
        self.beams = []
        self.st_enemies = []
        self.evq = deque()
        self.ev_left = 0
        self.fx = []
        self.marks = []
        self.pspawn = []
        self.pdespawn = []
        self.hp_mul = self.dmg_mul = self.spd_mul = 1.0
        self.nets = {}
        self.net_dirty = False
        self.wall_structs = []
        self.emask_used = []
        self.tmask_used = []
        self.dead_count = 0
        self.f_players = None
        self.f_big = None
        self.f_units = None
        self.f_enemies = None
        self.f_devs = None
        self.f_devs_big = None
        self.f_players_t = self.f_big_t = self.f_enemies_t = self.f_units_t = 0.0
        self.prof = dict(players=0.0, enemies=0.0, units=0.0, proj=0.0, hazards=0.0, status=0.0, events=0.0,
                         cleanup=0.0, total=0.0, max=0.0)
        self.dir.reset()
        self.proj.reset()
        self.eco.reset()
        self.release_query_buffers()
        for free in self._qfree.values():
            for buf in free:
                buf.clear()
        if self.bots is not None:
            self.bots.fields.clear()
            self.bots.tgts.clear()
            self.bots.pick_t.clear()

    def start(self):
        """Начинает забег: расставляет игроков, создаёт защищаемые объекты."""
        self.reset()
        n = max(1, len(self.plist))
        make_devs(self, n)
        sp = self.map['spawns']
        for i, p in enumerate(self.plist):
            self.reset_player(p)
            x, y = sp[i % len(sp)]
            p.x, p.y = self.nav.resolve(x, y, p.r)
            p.ready = False
            p.msgs.append(self.you_msg(p))
            p.msgs.append({'t': 'cards', 'c': None, 'src': ''})
        self.phase = 'countdown'
        self.phase_t = COUNTDOWN
        self.fx.append(('go',))
        if self.cfg.get('mode') == 'sandbox':
            from .sandbox import Sandbox
            self.sbx = Sandbox(self)
        else:
            self.sbx = None

    # ------------------------------------------------------------------ фазы
    def start_wave(self, carry=False):
        self.phase = 'wave'
        self.phase_t = 0.0
        for p in self.plist:
            p.ready = False
            if p.hooks.get('wave_start'):
                self.emit('wave_start', p, None, 0, 0, 0)
        self.dir.start_wave()

    def end_wave(self):
        """Волна завершена: награды, возрождение павших, перерыв (или победа)."""
        if self.eco.active is not None and self.eco.active['finished']:
            return
        for p in self.plist:
            p.ready = False
            if p.dead or p.downed:
                self.revive_player(p, 0.5 if p.dead else 0.4)
            if p.hp < p.max_hp:
                p.hp = min(p.max_hp, p.hp + p.max_hp * 0.25)
            self.offer_cards(p, 'wave', FREE_RARITY)
        if self.eco.active is None:
            self.eco.give_all(60 + 12 * self.dir.stage)
        else:
            self.eco.finish_wave()
        self.clear_hostile_projectiles()
        for z in self.zones:
            if z.team != 0 and not z.fl & ZF_CANCELLED:
                self._zone_visual(z, 2)
        self.zones = [z for z in self.zones if z.team == 0]
        self.areas = [a for a in self.areas if a.team == 0]
        self.fronts = [f for f in self.fronts if f.team == 0]
        self.links = [l for l in self.links if l.team == 0]
        self.beams = [b for b in self.beams if b.team == 0]
        if self.sbx is not None:
            self.sbx.play_wave = False
            self.announce('Тестовая волна завершена')
            return
        if self.cfg['mode'] == 'session' and self.dir.wave >= TOTAL_WAVES:
            self.phase = 'victory'
            self.phase_t = 0.0
            self.fx.append(('win',))
            self.announce('Сессия закрыта!')
            return
        self.phase = 'break'
        self.phase_t = BREAK_TIME_BOSS if self.dir.boss_wave else BREAK_TIME
        self.fx.append(('break',))

    def _step_break(self):
        self.phase_t -= self.dt
        humans = [p for p in self.plist if p.online and not p.bot]
        if not humans:
            self.phase_t = min(self.phase_t, 1.0)
        elif all(p.ready and p.cards is None and not p.pend for p in humans) and not self.paused:
            self.phase_t = min(self.phase_t, 0.5)
        if self.phase_t <= 0.0:
            self.start_wave()

    def victory(self):
        if self.phase in ('victory', 'defeat'):
            return
        self.phase = 'victory'
        self.phase_t = 0.0
        self.fx.append(('win',))

    def defeat(self, reason):
        if self.phase in ('victory', 'defeat', 'lobby') or self.sbx is not None:
            return
        self.phase = 'defeat'
        self.phase_t = 0.0
        self.defeat_reason = reason
        self.fx.append(('lose',))

    def to_lobby(self):
        self.reset()
        for p in self.plist:
            self.reset_player(p)

    # ------------------------------------------------------------------ карточки улучшений
    def offer_cards(self, p, src, dist, shop=False, cost=0):
        if p.pend is None:
            p.pend = deque()
        p.pend.append((src, dist, shop, cost))
        if p.cards is None:
            self._next_cards(p)
        else:
            p.msgs.append(self.pending_cards(p))

    def _next_cards(self, p):
        luck = self.proj.luck()
        while p.pend:
            src, dist, shop, cost = p.pend.popleft()
            if luck != 1.0 and dist:
                dist = [(r, wt * (luck if r >= 2 else 1.0)) for r, wt in dist]
            ups = upgrades.roll(self, p, 3, dist, shop)
            if not ups:
                if cost:
                    p.wallet += cost
                    p.msgs.append(self.you_msg(p))
                    p.msgs.append({'t': 'nope', 'msg': 'В пакете закончились улучшения. Ресурсы возвращены.'})
                continue
            p.cards = [u.id for u in ups]
            p.card_src = src
            self.card_set += 1
            p.card_set = self.card_set
            p.msgs.append(self.pending_cards(p))
            return
        p.cards = None
        p.msgs.append({'t': 'cards', 'c': None, 'src': ''})

    def pending_cards(self, p):
        message = upgrades.cards_msg(p, [upgrades.UPS[uid] for uid in p.cards], p.card_src)
        message['queued'] = len(p.pend)
        return message

    def pick(self, p, uid, cset=None):
        """Выбор улучшения. cset защищает от повторной обработки того же набора."""
        if not p.cards or uid not in p.cards:
            return False
        if cset is not None and cset != p.card_set:
            return False
        p.cards = None
        upgrades.give(self, p, uid)
        self.fx.append(('pick', p.id))
        p.msgs.append(self.you_msg(p))
        self._next_cards(p)
        return True

    def you_msg(self, p):
        """Личное состояние игрока для интерфейса (не каждый тик)."""
        from .stats import stat_list
        from .abilities import skill_info
        return {'t': 'you', 'skills': skill_info(self, p), 'cls': p.cls, 'wallet': p.wallet, 'tx': p.last_tx,
                'ups': [[u, upgrades.UPS[u].name, upgrades.UPS[u].rar, p.ups[u], upgrades.UPS[u].desc] for u in p.ups],
                'stats': [[k, round(v, 3)] for k, v in stat_list(p)],
                'extra': [[k, round(v, 3) if isinstance(v, float) else v] for k, v in p.cdef.card_extra(self, p)],
                'dmg': int(p.dmg), 'heal': int(p.heal), 'unit': int(p.unit_dmg), 'kills': p.kills,
                'tags': p.tags}

    def announce(self, text):
        self.fx.append(('ann', text))

    def mark(self, owner, kind, x, y, r, a=1.0):
        """Визуальная метка класса на один тик (аура, орбитальный шар, дрон): попадает в снимок."""
        self.marks.append((owner.id if owner is not None else 0, kind, x, y, r, a))

    # ------------------------------------------------------------------ события забега
    def on_enemy_killed(self, e, player):
        d = e.def_
        boss = e.fl & EF_BOSS
        k = 2.0 if e.fl & EF_ELITE else 1.0
        self.proj.add(d.prog * k * (3.0 if boss else 1.0))
        self.eco.enemy_reward(e)

    def on_boss_dead(self, e, ctx):
        for p in self.plist:
            self.offer_cards(p, 'boss', BOSS_RARITY)
        self.fx.append(('bossdead', e.x, e.y, e.type))
        self.announce(e.name + ' сдан!')

    def on_aux_destroyed(self, d):
        for p in self.plist:
            p.dirty = True

    def enemy_explode(self, e, rad, edmg, pdmg):
        """Взрыв противника (подрывник, ракета): урон по игрокам и союзным единицам."""
        self.fx.append(('boom', e.x, e.y, rad, 5))
        out = self.qtake(1)
        self.thash.query(e.x, e.y, rad + 20.0, out)
        for t in out:
            if t.dead:
                continue
            dx = t.x - e.x
            dy = t.y - e.y
            q = rad + t.r
            if dx * dx + dy * dy < q * q:
                if type(t).__name__ == 'Player':
                    self.hurt_player(t, pdmg, e.ctx, 92)
                else:
                    self.hurt_unit(t, pdmg, e.ctx)
        for d in self.devs:
            if not d.dead:
                dx = d.x - e.x
                dy = d.y - e.y
                q = rad + d.r
                if dx * dx + dy * dy < q * q:
                    self.hurt_dev(d, pdmg * 0.5, e.ctx)
        self.qgive(1)
        e.fl |= EF_SUMMONED          # самоуничтожение не приносит наград
        self.kill_enemy(e, None)

    # ------------------------------------------------------------------ шаг
    def _build_thash(self):
        th = self.thash
        th.clear()
        tm = self.tmask
        used = self.tmask_used
        for c in used:
            tm[c] = 0
        used = self.tmask_used = []
        inv = th.inv
        gw = th.gw
        gh = th.gh
        for p in self.plist:
            if p.online and not p.downed and not p.dead:
                th.insert(p, p.x, p.y)
                self._mark(tm, used, p.x, p.y, p.r + 70.0, inv, gw, gh)
        for a in self.agents:
            if not a.dead:
                th.insert(a, a.x, a.y)
                self._mark(tm, used, a.x, a.y, a.r + 70.0, inv, gw, gh)
        for s in self.structs:
            if not s.dead:
                th.insert(s, s.x, s.y)
                self._mark(tm, used, s.x, s.y, s.r + 70.0, inv, gw, gh)

    @staticmethod
    def _mark(mask, used, x, y, R, inv, gw, gh):
        """Отмечает клетки, в которых цель может быть задета снарядом или противником."""
        x0 = int((x - R) * inv)
        x1 = int((x + R) * inv)
        y0 = int((y - R) * inv)
        y1 = int((y + R) * inv)
        if x0 < 0:
            x0 = 0
        if y0 < 0:
            y0 = 0
        if x1 >= gw:
            x1 = gw - 1
        if y1 >= gh:
            y1 = gh - 1
        for cy in range(y0, y1 + 1):
            base = cy * gw
            for cx in range(x0, x1 + 1):
                c = base + cx
                if not mask[c]:
                    mask[c] = 1
                    used.append(c)

    def _step_statuses(self):
        if self.tick % STATUS_EVERY:
            return
        now = self.time
        lst = self.st_enemies
        i = 0
        while i < len(lst):
            e = lst[i]
            st = e.st
            if not st or e.fl & EF_DEAD:
                if e.fl & EF_DEAD:
                    e.st = None
                lst[i] = lst[-1]
                lst.pop()
                continue
            for k in ('burn', 'poison'):
                s = st.get(k)
                if s is not None:
                    self.hurt_enemy(e, s[0], s[4], e.x, e.y)
                    if e.fl & EF_DEAD:
                        break
            if not (e.fl & EF_DEAD):
                for k in list(st):
                    if st[k][1] <= now:
                        del st[k]
            i += 1

    def _cleanup(self):
        if self._grave:
            # объекты погибших противников возвращаются в пул не сразу: за это время все, кто
            # держал ссылку (элементы матриц, паразиты, снаряды, зоны), увидят EF_DEAD и отпустят её
            g = self._grave
            i = 0
            while i < len(g):
                if self.time - g[i][0] >= GRAVE_TIME:
                    e = g[i][1]                 # сначала запоминаем истёкший объект…
                    last = g.pop()
                    if i < len(g):
                        g[i] = last             # …и только потом заменяем его последним
                    if len(self._epool) < 1024:
                        self._epool.append(e)
                    continue
                i += 1
        if self.dead_count:
            en = self.enemies
            i = 0
            while i < len(en):
                e = en[i]
                if e.fl & EF_DEAD:
                    last = en.pop()
                    if i < len(en):
                        en[i] = last
                    e.st = None
                    e.d = None
                    e.tgt = None
                    e.ctx = None
                    e.src = None
                    e.owner = None
                    self._grave.append((self.time, e))
                    continue
                i += 1
            if any(b.fl & EF_DEAD for b in self.bosses):
                self.bosses = [b for b in self.bosses if not (b.fl & EF_DEAD)]
            self.dead_count = 0
        self.clear_units()

    def step(self):
        """Один тик симуляции. Игровая скорость не зависит от FPS клиента."""
        t0 = time.perf_counter()
        self.tick += 1
        self.time += self.dt
        ph = self.phase
        if ph == 'lobby':
            return
        if ph in ('victory', 'defeat'):
            self.phase_t += self.dt
            return
        if self.paused:
            return
        pf = self.prof
        self.marks = []
        if self._enemy_hash_dirty or self._enemy_hash_size != len(self.enemies):
            self._build_hash()
        self._build_thash()
        if ph == 'countdown':
            self.phase_t -= self.dt
            if self.phase_t <= 0.0:
                if self.sbx is None:
                    self.start_wave()
                else:
                    self.phase = 'wave'
        elif ph == 'wave':
            if self.sbx is None or self.sbx.play_wave:
                self.dir.step()
        elif ph == 'break':
            self._step_break()
        t1 = time.perf_counter()
        self.step_players()
        t2 = time.perf_counter()
        self.step_enemies()
        t3 = time.perf_counter()
        self.step_agents()
        self.step_structs()
        if self.net_dirty:
            self.rebuild_networks()
        t4 = time.perf_counter()
        self.step_projectiles()
        t5 = time.perf_counter()
        self.step_hazards()
        self.proj.aux_tick(self.dt)
        t6 = time.perf_counter()
        self._step_statuses()
        t7 = time.perf_counter()
        self.drain_events()
        t8 = time.perf_counter()
        self._cleanup()
        if self.bots is not None:
            self.bots.step()
        if self.sbx is not None:
            self.sbx.step()
            for p in self.plist:           # в песочнице игроки не погибают
                if p.downed or p.dead:
                    self.revive_player(p, 1.0)
        t9 = time.perf_counter()
        pf['players'] += t2 - t1
        pf['enemies'] += t3 - t2
        pf['units'] += t4 - t3
        pf['proj'] += t5 - t4
        pf['hazards'] += t6 - t5
        pf['status'] += t7 - t6
        pf['events'] += t8 - t7
        pf['cleanup'] += t9 - t8
        tot = t9 - t0
        pf['total'] += tot
        if tot > pf['max']:
            pf['max'] = tot
