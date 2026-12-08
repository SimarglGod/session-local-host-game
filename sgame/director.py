# -*- coding: utf-8 -*-
"""Режиссёр забега: волны, этапы, масштабирование сложности, бесконечный режим.

Сложность зависит только от номера волны, этапа, числа игроков, режима и цикла — и никогда
от текущего урона игроков или числа легендарных талантов.
"""
from .config import MAX_ENEMIES, NORMAL_PER_STAGE, STAGES, DIFFICULTIES
from .defs import EF_BOSS, EF_DEAD, EF_ELITE, EF_GHOST
from .enemies.core import ETYPES, ETYPE_BY_KEY
from .util import cos, sin, sqrt

BOSS_HP = 4600.0
BOSS_DMG_MUL = 0.7       # общий множитель урона преподавателей (предварительно)
# Стартовый баланс численности для знакомства, смешанной волны и осады.
SESSION_COUNTS = (
    (78, 105, 140), (140, 180, 215), (170, 225, 280),
    (250, 320, 420), (300, 410, 525), (450, 560, 690),
    (520, 670, 850), (700, 910, 1150), (850, 1120, 1420),
)
GROUP_INTERVAL_MAX = 6.5
EMPTY_SKIP = 1.4
ENDLESS_REINFORCEMENTS = 20.0  # пауза после запланированного прибытия последней группы
SPAWN_LEAD = 0.8
SPAWN_WARNING_TIME = 1.2
SPAWN_CELL = 256.0
BOSS_MODS = ('Ускорение', 'Увеличенный размер', 'Дополнительная броня', 'Регенерация', 'Повторение атак',
             'Дополнительные импульсы', 'Сокращение перерывов', 'Призыв противников', 'Ослабленные копии')


class Director:
    def __init__(self, w):
        self.w = w
        self.reset()

    def reset(self):
        self.wave = 0
        self.stage = 0
        self.k = 0
        self.cycle = 0
        self.sched = []
        self.si = 0
        self.t = 0.0
        self.pend = []
        self.boss_wave = False
        self.total = 0
        self.left = 0
        self.cap = 0
        self.boss_order = []
        self.boss_mods = []
        self.roster_size = 0
        self.peak_alive = 0
        self.warn_at = {}
        self.empty_t = 0.0
        self.reinforce_at = None

    # ------------------------------------------------------------------ масштабирование
    def scale(self, n):
        w = self.w
        s = self.stage
        cyc = max(0, self.cycle - 1) if w.cfg['mode'] == 'endless' else 0
        growth = 1.5 if self.boss_wave else 1.31
        n = max(1, min(8, n))
        hp, dmg, count = DIFFICULTIES.get(w.cfg.get('difficulty'), DIFFICULTIES['normal'])
        party_hp = 1 + (0.38 if self.boss_wave else 0.12) * (n - 1)
        w.hp_mul = growth ** s * (1.0 + 0.12 * self.k) * party_hp * (1.3 ** cyc) * hp
        w.dmg_mul = (0.6 + 0.11 * s) * (1.0 + 0.035 * (n - 1)) * (1.1 ** cyc) * dmg
        w.spd_mul = min(1.35, 1.0 + 0.02 * s + 0.02 * cyc)
        self.count_mul = (1, 1.5, 1.95, 2.4, 2.8, 3.15, 3.5, 3.85)[n - 1] * count
        self.cap = min(MAX_ENEMIES, round((180 + 65 * s + 55 * (n - 1)) * count))
        self.elite = min(0.16, 0.012 * s + 0.02 * self.k + 0.01 * cyc)

    def players(self):
        return max(1, len([p for p in self.w.plist if p.online or p.bot]))

    # ------------------------------------------------------------------ волна
    def start_wave(self):
        w = self.w
        self.wave += 1
        endless = w.cfg['mode'] == 'endless'
        self.boss_wave = self.wave % (NORMAL_PER_STAGE + 1) == 0
        if endless:
            self.cycle = (self.wave - 1) // (NORMAL_PER_STAGE + 1) + 1
            self.stage = min(8, self.cycle - 1)
            self.k = (self.wave - 1) % (NORMAL_PER_STAGE + 1)
        else:
            self.stage = min(8, (self.wave - 1) // (NORMAL_PER_STAGE + 1))
            self.k = (self.wave - 1) % (NORMAL_PER_STAGE + 1)
        self.roster_size = self.players()  # новая волна учитывает текущий состав, не исторический максимум
        n = self.roster_size
        self.scale(n)
        self.sched = []
        self.pend = []
        self.si = 0
        self.t = 0.0
        self.peak_alive = 0
        self.warn_at.clear()
        self.empty_t = 0.0
        self.reinforce_at = None
        if self.boss_wave:
            self._schedule_bosses(n)
            escorts = round((8 + 5 * self.stage) * self.count_mul)
            self._schedule_army(escorts, escort=True)
        else:
            growth = 1.0 + 0.06 * (self.cycle - 1) if endless else 1.0
            count = round(SESSION_COUNTS[self.stage][self.k] * self.count_mul * growth)
            self._schedule_army(count, escort=False)
        self.sched.sort(key=lambda it: it[0])
        if endless and self.cycle > 9 and self.boss_wave:
            self.reinforce_at = self.sched[-1][0] + ENDLESS_REINFORCEMENTS
        self.total = len(self.sched)
        self.left = self.total
        w.eco.begin_wave(self)
        w.fx.append(('wave', self.wave, 1 if self.boss_wave else 0, self.stage))
        if self.boss_wave:
            w.announce(STAGES[self.stage] + ': ' + self.boss_title())

    def boss_title(self):
        from .bosses import BOSSES
        names = []
        for i in self.boss_order:
            if BOSSES[i] is not None:
                names.append(BOSSES[i].name)
        if self.w.cfg['mode'] == 'endless' and self.cycle == 9:
            return 'Заседание кафедры'
        if len(names) > 9:
            return 'Преподаватели · %d' % len(names)
        return ', '.join(names) if names else 'преподаватель'

    def _schedule_bosses(self, n):
        from .bosses import BOSSES
        w = self.w
        rnd = w.rnd
        self.boss_order = []
        self.boss_mods = []
        if w.cfg['mode'] == 'endless':
            avail = [i for i, boss in enumerate(BOSSES) if boss is not None]
            cnt = min(MAX_ENEMIES, self.cycle)
            if self.cycle == 9:
                self.boss_order = avail
            else:
                self.boss_order = rnd.sample(avail, min(cnt, len(avail)))
                self.boss_order += rnd.choices(avail, k=max(0, cnt - len(avail)))
            self.boss_mods = [self._roll_mods() for _ in self.boss_order]
        else:
            self.boss_order = [self.stage]
            self.boss_mods.append(())
        t0 = 2.5
        for j, i in enumerate(self.boss_order):
            boss = BOSSES[i]
            if boss is None:
                continue
            x, y = self.pick_spawn(620.0)
            offset = 0.0 if w.cfg['mode'] == 'endless' and self.cycle == 9 else j * 4.0
            self.sched.append((t0 + offset, ETYPE_BY_KEY[boss.key].id, x, y, 0, self.boss_mods[j]))

    def _roll_mods(self):
        rnd = self.w.rnd
        bonus = max(0, self.cycle - 9)
        cnt = min(len(BOSS_MODS), min(3, max(0, self.cycle - 2)) + bonus)
        if cnt <= 0:
            return ()
        if bonus:
            cnt = rnd.randint(3, cnt)
        return tuple(rnd.sample(BOSS_MODS, cnt))

    def _type_pool(self, escort):
        """Веса типов противников: текущее семейство + предыдущие (с затуханием)."""
        s = self.stage
        k = self.k
        pool = []
        for d in ETYPES:
            if d.flags & EF_BOSS or d.cost <= 0.0:
                continue
            if self.w.cfg['mode'] == 'endless':
                pool.append((d.id, 1.0))
                continue
            if d.fam == s:
                wt = 1.0
                if s == 0 and k == 0:
                    wt = {'swarm': 4.2, 'elite': 0.3, 'siege': 0.5, 'special': 0.7}.get(d.role, 1.0)
                elif k == 0:
                    wt = {'elite': 0.28, 'support': 0.55, 'siege': 0.75}.get(d.role, 1.0)
                elif k == 1 and d.role in ('support', 'siege', 'special'):
                    wt = 2.6
                elif k >= 2 and d.role == 'swarm':
                    wt = 1.6
            elif d.fam < s:
                wt = (0.45 if k >= 2 else 0.25) * (0.8 ** (s - d.fam - 1))
                if escort:
                    wt *= 0.5
            else:
                continue
            pool.append((d.id, wt))
        return pool

    def _schedule_army(self, count, escort):
        w, rnd = self.w, self.w.rnd
        pool = self._type_pool(escort)
        if not pool:
            return
        types, weights = zip(*pool)
        regular = tuple(tid for tid in types if ETYPES[tid].role != 'elite')
        introductory = w.cfg['mode'] == 'session' and self.stage <= 1 and not escort
        pressure_roles = ('elite', 'special', 'siege')
        light = tuple(tid for tid in types if ETYPES[tid].role not in pressure_roles)
        # Weighted selection at the squad level creates readable, mixed formations.
        opening = []
        if not escort:
            if w.cfg['mode'] == 'endless':
                for fam in range(len(STAGES)):
                    options = [tid for tid in types if ETYPES[tid].fam == fam]
                    if options:
                        opening.append(rnd.choice(options))
            elif self.k == 0:
                opening = [tid for tid in types if ETYPES[tid].fam == self.stage]
        if not escort and self.k == 2:
            siege = [tid for tid in types if ETYPES[tid].role == 'siege']
            if siege:
                opening += rnd.sample(siege, min(3, len(siege)))

        pulses = min(count, 3 + self.stage // 3 if escort else 12 + self.stage // 2)
        main_spawns = list(w.map['esp'])
        rnd.shuffle(main_spawns)
        t = 6.0 if escort else 1.0
        for i in range(pulses):
            amount = count // pulses + (i < count % pulses)
            fronts = min(amount, 1 + (self.roster_size > 1) + (self.roster_size >= 5 and self.k > 0))
            for j in range(fronts):
                size = amount // fronts + (j < amount % fronts)
                raids = w.map['raids']
                if raids and i > 0 and not escort and i % (6 if self.roster_size == 1 else 4) == 2 and j == 0:
                    min_d = 520.0
                    x, y = self.pick_spawn(min_d, raids)
                else:
                    min_d = 420.0
                    index = (i + j) % len(main_spawns)
                    x, y = self.pick_spawn(min_d, main_spawns[index:] + main_spawns[:index], ordered=True)
                platoon = rnd.choices(types, weights, k=3)
                spread = min(210.0, 36.0 + sqrt(size) * 13.0)
                heavy_left = max(1, round(size * 0.12))
                pressure_left = max(1, round(size * (0.28 if self.k == 2 else 0.22)))
                for n in range(size):
                    tid = opening.pop(0) if opening and n == 0 else platoon[n % len(platoon)]
                    if introductory and ETYPES[tid].role in pressure_roles:
                        if pressure_left <= 0:
                            tid = rnd.choice(light)
                        else:
                            pressure_left -= 1
                    elif not escort and self.stage > 0 and self.k == 0 and ETYPES[tid].role == 'elite' and regular:
                        if heavy_left == 0:
                            tid = rnd.choice(regular)
                        else:
                            heavy_left -= 1
                    px, py = self._army_position(tid, x, y, spread, min_d)
                    elite = EF_ELITE if rnd.random() < self.elite else 0
                    self.sched.append((t + rnd.random() * 0.9, tid, px, py, elite, ()))
            t += (5.0 if escort else GROUP_INTERVAL_MAX) * rnd.uniform(0.82, 1.0)

    def _army_position(self, tid, x, y, spread, min_d):
        """Проверяем итоговую позицию, а не только центр отряда; поиск ограничен."""
        w, d = self.w, ETYPES[tid]
        best, score = (x, y), -1.0
        for attempt in range(6):
            if attempt == 0:
                px, py = x, y
            else:
                angle = w.rnd.random() * 6.283
                dist = sqrt(w.rnd.random()) * spread
                px, py = x + cos(angle) * dist, y + sin(angle) * dist
            if not d.flags & EF_GHOST:
                pos = w.nav.nearest_free(px, py, d.r + 2.0)
                if pos is None:
                    continue
                px, py = pos
            else:
                px = max(d.r, min(w.map_w - d.r, px))
                py = max(d.r, min(w.map_h - d.r, py))
            clearance = self._spawn_clearance(px, py, min_d, d.r)
            if clearance > score:
                best, score = (px, py), clearance
            # Try dispersed positions first; the validated center is a fallback.
            if attempt and clearance >= 1.0:
                return px, py
        return best

    def _spawn_clearance(self, x, y, min_d, radius=0.0):
        score = 1e18
        for p in self.w.plist:
            if p.online and not (p.dead or p.downed):
                score = min(score, ((p.x - x) ** 2 + (p.y - y) ** 2) / (min_d + radius) ** 2)
        for d in self.w.devs:
            if not d.dead:
                score = min(score, ((d.x - x) ** 2 + (d.y - y) ** 2) / (260.0 + radius) ** 2)
        return score

    def _prepare_spawn(self, it):
        """Resolve once before warning: spawning must not move outside the preview."""
        when, tid, x, y, fl, mods = it
        d = ETYPES[tid]
        radius = d.r
        if d.flags & EF_BOSS:
            from .bosses import BOSSES
            radius *= BOSSES[d.fam].scale * (1.25 if 'Увеличенный размер' in mods else 1.0)
        if not d.flags & EF_GHOST:
            x, y = self.w.nav.nearest_free(x, y, radius + 2.0) or (x, y)
        return (when, tid, x, y, fl, mods), radius

    def pick_spawn(self, min_d, points=None, ordered=False):
        """Точка появления вдали от игроков и защищаемых объектов."""
        w = self.w
        rnd = w.rnd
        pts = points if points is not None else w.map['esp']
        md2 = min_d * min_d
        best = None
        bd = -1.0
        cands = []
        for (x, y) in pts:
            near = False
            dmin = 1e18
            for p in w.plist:
                if p.downed or p.dead or not p.online:
                    continue
                d2 = (p.x - x) ** 2 + (p.y - y) ** 2
                if d2 < dmin:
                    dmin = d2
                if d2 < md2:
                    near = True
            for d in w.devs:
                if not d.dead and (d.x - x) ** 2 + (d.y - y) ** 2 < 260.0 ** 2:
                    near = True
            if not near:
                cands.append((x, y))
            if dmin > bd:
                bd = dmin
                best = (x, y)
        if cands:
            return cands[0] if ordered else rnd.choice(cands)
        return best if best is not None else (w.map_w * 0.5, w.map_h * 0.5)

    # ------------------------------------------------------------------ шаг
    def step(self):
        """Выпуск групп по расписанию; при быстром уничтожении — досрочно."""
        w = self.w
        dt = w.dt
        self.t += dt
        sched = self.sched
        alive = sum(1 for e in w.enemies if not e.fl & EF_DEAD)
        if self.reinforce_at is None and self.si < len(sched) and not (alive or self.pend) and sched[self.si][0] > self.t + 0.4:
            # поле пусто: ждём немного и только затем подтягиваем следующую группу
            self.empty_t += dt
            if self.empty_t > EMPTY_SKIP:
                self.t = sched[self.si][0] - 0.4
                self.empty_t = 0.0
        else:
            self.empty_t = 0.0
        slots = self.cap - alive - len(self.pend)
        while self.si < len(sched) and sched[self.si][0] <= self.t and slots > 0:
            it = sched[self.si]
            self.si += 1
            if it[1] >= 0:
                it, radius = self._prepare_spawn(it)
                # Grid clusters cover the *resolved* position plus its collision radius.
                cx = (it[2] // SPAWN_CELL + 0.5) * SPAWN_CELL
                cy = (it[3] // SPAWN_CELL + 0.5) * SPAWN_CELL
                extent = round(SPAWN_CELL * 0.708 + radius + 2.0)
                source = (cx, cy, extent)
                now = w.time  # director time can jump forward when the arena is empty
                if self.warn_at.get(source, -1.0) < now + SPAWN_LEAD:
                    self.warn_at[source] = now + SPAWN_WARNING_TIME
                    w.fx.append(('warn', cx, cy, float(extent), 1))
                self.pend.append((now + SPAWN_LEAD, it))
                slots -= 1
        if self.pend:
            rest = []
            for it in self.pend:
                if it[0] <= w.time:
                    alive += self._spawn(it[1]) is not None
                else:
                    rest.append(it)
            self.pend = rest
        self.peak_alive = max(self.peak_alive, alive)
        self.left = (len(sched) - self.si) + len(self.pend) + alive
        if self.si >= len(sched) and not self.pend and alive == 0 and self.wave > 0:
            w.end_wave()
        elif self.si >= len(sched) and not self.pend and self.reinforce_at is not None and self.t >= self.reinforce_at:
            w.announce('Подкрепление · следующая волна')
            w.start_wave(carry=True)

    def _spawn(self, it):
        from .bosses import BOSSES
        w = self.w
        _, tid, x, y, fl, mods = it
        d = ETYPES[tid]
        if d.flags & EF_BOSS:
            b = BOSSES[d.fam]
            if b is None:
                return None
            scale = b.scale * (1.25 if 'Увеличенный размер' in mods else 1.0)
            e = w.spawn_enemy(tid, x, y, None, 0, hp_mul=BOSS_HP / d.hp, scale=scale)
            e.dmg = e.dmg0 = e.dmg * BOSS_DMG_MUL
            if 'Дополнительная броня' in mods:
                e.armor += 35.0
            b.start(w, e, mods)
            w.fx.append(('boss', e.type, e.id))
            if mods:
                w.announce(e.name + ' · ' + ', '.join(mods))
            if 'Ослабленные копии' in mods and len(w.enemies) < MAX_ENEMIES:
                copy = w.spawn_enemy(tid, e.x + e.r * 2.0, e.y, hp_mul=BOSS_HP * 0.25 / d.hp,
                                     scale=b.scale * 0.8, summoned=True)
                copy.dmg = copy.dmg0 = e.dmg0 * 0.5
                copy.name += ' · копия'
                b.start(w, copy, ())
            w.eco.register_spawn(e)
            return e
        x, y = w.nav.nearest_free(x, y, d.r + 2.0) or (x, y)
        e = w.spawn_enemy(tid, x, y, None, fl)
        w.eco.register_spawn(e)
        return e

    def wave_done(self):
        return self.si >= len(self.sched) and not self.pend
