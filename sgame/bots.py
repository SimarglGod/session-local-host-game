# -*- coding: utf-8 -*-
"""Боты: ИИ для заполнения команды и для автоматических прогонов.

Бот играет любым классом: держит дистанцию до цели, отходит от ближайших врагов, уклоняется
от снарядов, зон, фронтов и лучей, применяет способности по готовности, выбирает улучшения
случайно, покупает пакеты.

Уклонение — перебор направлений: для каждого из 16 направлений (и «стоять на месте») бот
мысленно проходит вперёд и считает стоимость:
  * попадания вражеских снарядов в ближайшие 0,4 с (точное сближение по интервалам);
  * непрерывный штраф за сближение с врагами на горизонте до 0,8 с (толпа сходится за секунду,
    поэтому короткого горизонта мало);
  * зоны, фронты, лучи, области, упор в стены;
  * расхождение с выбранной целью.
Берётся направление с наименьшей стоимостью; если оно всё равно ведёт к скорому попаданию —
нажимается рывок (или классовая защитная способность).
"""
from .config import CELL, PACK_COST, DT
from .defs import EF_DEAD, EF_GHOST, ENEMY
from .enemies.core import bomber
from .hazards import in_zone, seg_dist2
from .util import atan2, cos, sin, sqrt

# предпочтительная дистанция до цели, дистанция, ближе которой бот не стреляет, и дальность стрельбы
BOT_STYLE = {
    'spammer': (300.0, 0.0, 680.0), 'autocomplete': (340.0, 0.0, 700.0), 'context': (150.0, 0.0, 400.0),
    'orchestrator': (400.0, 0.0, 760.0), 'compiler': (380.0, 90.0, 760.0), 'deployer': (380.0, 0.0, 760.0),
    'pusher': (300.0, 0.0, 430.0), 'patcher': (320.0, 0.0, 640.0),
}

# радиус, ближе которого враг «мешает» (Контекст держится вплотную: его сила — аура)
BOT_FOE_LIM = {'context': 110.0}

# как класс использует Shift: рывок, отталкивание и очистка, усиление, барьер, обмен местами,
# отражение снарядов, лечение с возвратом в прошлое
BOT_SHIFT = {
    'spammer': 'dash', 'autocomplete': 'dash', 'context': 'burst', 'compiler': 'buff', 'deployer': 'barrier',
    'orchestrator': 'swap', 'pusher': 'reflect', 'patcher': 'heal',
}

HORIZON = 0.4                      # на сколько секунд вперёд просчитываются снаряды и зоны
STEP_T = HORIZON / 4.0
HIT_COST = (600.0, 400.0, 250.0, 150.0)      # стоимость попадания снаряда по интервалам времени
DIRS = [(cos(i * 6.283185307179586 / 16.0), sin(i * 6.283185307179586 / 16.0)) for i in range(16)]
ORDER = (16,) + tuple(range(16))   # «стоять» первым: при равенстве выбирается покой
STILL_COST = 60.0                  # небольшой штраф за стояние на месте
MARGIN = 12.0                      # запас при оценке попадания снаряда (дискретность шага и «чирк»)
MAX_SHOTS = 48                     # сколько снарядов бот просчитывает за одно решение
NEAR = 260.0                       # враги ближе этой дистанции учитываются при уклонении
FOE_R = 300.0                      # радиус учёта врагов при уклонении
MAX_FOES = 28                      # сколько ближайших врагов просчитывается за одно решение
ENEMY_T = (0.1, 0.2, 0.4, 0.6, 0.8)             # моменты оценки сближения с врагами
ENEMY_W = (700.0, 500.0, 350.0, 240.0, 170.0)  # веса этих моментов
FOE_LIM = 230.0                    # радиус, ближе которого враг «мешает»
INTENT_BONUS = 130.0               # наибольшая скидка за совпадение с намерением (для отсечения)


class Bots:
    def __init__(self, w):
        self.w = w
        self.pick_t = {}
        self.fields = {}
        self.tgts = {}                   # текущая цель каждого бота (чтобы не перескакивать с цели на цель)
        self.dbg = None                 # последнее решение (для диагностики)
        self._shots = ()
        self._cand = ()
        self._near_shots = 0

    def field_to(self, t):
        """Поле пути к конкретной цели (пересчитывается не чаще раза в 0,7 с)."""
        if len(self.fields) > 64:
            self.fields.clear()
        key = id(t)
        now = self.w.time
        c = self.fields.get(key)
        if c is None or now - c[0] > 0.7:
            nav = self.w.nav
            tx, ty = t.x, t.y
            if nav.blocked_at(tx, ty):
                tx, ty = nav.nearest_free(tx, ty, 16.0) or (tx, ty)
            c = (now, nav.static_field(tx, ty))
            self.fields[key] = c
        return c[1]

    def step(self):
        w = self.w
        rnd = w.rnd
        for p in w.plist:
            if not p.bot or not p.online:
                continue
            if p.cards is not None and w.time >= self.pick_t.get(p.id, 0.0):
                w.pick(p, p.cards[rnd.randrange(len(p.cards))])
                self.pick_t[p.id] = w.time + rnd.uniform(0.3, 1.5)
            if w.phase == 'break':
                if p.wallet >= PACK_COST[0] and rnd.random() < 1 - 0.92 ** (DT * 30):
                    w.eco.buy(p, 0)
                elif p.wallet >= PACK_COST[1] and rnd.random() < 1 - 0.97 ** (DT * 30):
                    w.eco.buy(p, 1)
                p.ready = True
            # под огромной нагрузкой (стресс-тесты) боты думают вдвое реже
            every = max(1, round((0.2 if (len(w.enemies) > 300 or len(w.eb) > 1500) else 0.1) / DT))
            if (w.tick + p.id) % every == 0:
                self.think(p)

    # ------------------------------------------------------------------ выбор цели и намерение
    def _intent(self, p, want):
        """Возвращает (цель, вектор намерения, ближайший враг, «взаимодействие», прицел, враги рядом,
        число врагов ближе 150 px)."""
        w = self.w
        t = None
        bd = 1e18
        near = 1e9
        near2 = NEAR * NEAR
        foe2 = FOE_R * FOE_R
        close2 = 150.0 * 150.0
        close = 0
        foes = []
        pr = p.r
        rx = ry = 0.0
        for e in w.enemies:
            if e.fl & EF_DEAD:
                continue
            dx = e.x - p.x
            dy = e.y - p.y
            d2 = dx * dx + dy * dy
            sc = d2
            tg = e.tgt
            if tg is not None and tg.__class__.__name__ == 'Dev':
                sc = d2 * 0.02          # враги, бьющие по разработчику, — первоочередная цель
            bom = e.def_.beh is bomber
            if bom and d2 < 320.0 * 320.0:
                sc *= 0.3               # подрывника надо убить до взрыва
            if sc < bd:
                bd = sc
                t = e
            if d2 < foe2 and not e.fl & EF_GHOST:
                if d2 < near2:
                    d = sqrt(d2)
                    if d < near:
                        near = d
                if d2 < close2:
                    close += 1
                # отталкивание от подходящих врагов (кайт): держим дистанцию
                if d2 < 200.0 * 200.0 or (bom and d2 < 280.0 * 280.0):
                    d = sqrt(d2) or 1.0
                    k = (200.0 - d) / 200.0
                    if k < 0.0:
                        k = 0.0
                    if bom:
                        k *= 2.5
                    rx -= dx / d * k
                    ry -= dy / d * k
                if bom:
                    rad = e.def_.params.get('rad', 120.0) + pr + 18.0
                else:
                    rad = e.r + pr + 26.0
                foes.append((e.x, e.y, e.vx, e.vy, rad, bom, e.t > 0.0))
        mx = my = 0.0
        use = False
        ax = p.ax
        ay = p.ay
        # ближайшая цель за стеной: берём видимую, чтобы не тратить время на обход
        if t is not None and len(w.enemies) <= 150 and not w.nav.los(p.x, p.y, t.x, t.y):
            best2 = None
            bd2 = 700.0 * 700.0
            for e in w.enemies:
                if e.fl & EF_DEAD or e is t:
                    continue
                d2 = (e.x - p.x) ** 2 + (e.y - p.y) ** 2
                if d2 < bd2 and w.nav.los(p.x, p.y, e.x, e.y):
                    bd2 = d2
                    best2 = e
            if best2 is not None:
                t = best2
        # удержание цели: прежняя цель остаётся, пока она жива, видна и не дальше новой более чем вдвое
        prev = self.tgts.get(p.id)
        if prev is not None and prev is not t and not prev.fl & EF_DEAD:
            pd2 = (prev.x - p.x) ** 2 + (prev.y - p.y) ** 2
            if pd2 < 760.0 * 760.0 and pd2 < bd * 2.2 and w.nav.los(p.x, p.y, prev.x, prev.y):
                t = prev
        self.tgts[p.id] = t
        # ---- спасение союзника
        mate = None
        md = 1e18
        for q in w.plist:
            if q is not p and q.downed and q.online:
                d2 = (q.x - p.x) ** 2 + (q.y - p.y) ** 2
                if d2 < md:
                    md = d2
                    mate = q
        if mate is not None and (t is None or md < 260.0 ** 2):
            d = sqrt(md) or 1.0
            mx = (mate.x - p.x) / d
            my = (mate.y - p.y) / d
            use = md < 80.0 ** 2
            ax = mate.x
            ay = mate.y
        elif t is not None:
            dx = t.x - p.x
            dy = t.y - p.y
            d = sqrt(dx * dx + dy * dy) or 1.0
            ax = t.x
            ay = t.y
            if not w.nav.los(p.x, p.y, t.x, t.y) or d > want + 220.0:
                # враг далеко или за стеной: идём по полю пути к выбранной цели
                f = self.field_to(t)
                if f is not None:
                    nav = w.nav
                    c = nav.cell_at(p.x, p.y)
                    n = f.next(c, nav)
                    if n != c:
                        gw = nav.gw
                        tx = (n % gw + 0.5) * CELL - p.x
                        ty = (n // gw + 0.5) * CELL - p.y
                        l = sqrt(tx * tx + ty * ty) or 1.0
                        mx = tx / l
                        my = ty / l
                else:
                    mx = dx / d
                    my = dy / d
            else:
                if d < want - 70.0:
                    mx -= dx / d
                    my -= dy / d
                elif d > want + 120.0:
                    mx += dx / d
                    my += dy / d
                side = 1.0 if (w.tick // 90 + p.id) % 2 else -1.0
                mx += -dy / d * 0.6 * side
                my += dx / d * 0.6 * side
        else:
            dv = w.devs[0] if w.devs else None
            if dv is not None:
                dx = dv.x - p.x
                dy = dv.y - p.y
                d = sqrt(dx * dx + dy * dy)
                if d > 240.0:
                    mx = dx / d
                    my = dy / d
        mx += rx * 1.6
        my += ry * 1.6
        return t, mx, my, near, use, ax, ay, foes, close

    # ------------------------------------------------------------------ уклонение
    def _dodge(self, p, ix, iy, foes, close, foe_lim=FOE_LIM):
        """Перебор направлений. Возвращает (mx, my, стоимость)."""
        w = self.w
        px = p.x
        py = p.y
        pr = p.r
        sp = p.s['speed']
        # ---- снаряды, которые могут достать игрока в ближайшие HORIZON секунд
        # Фильтр учитывает, что сам бот тоже движется (может нагнать снаряд сзади), поэтому
        # берём всё, что окажется в пределах суммарного сближения; точная проверка — ниже.
        eb = w.eb
        n = len(eb)
        step = 1 if n < 400 else n // 400
        reach = sp * HORIZON
        cand = []
        near_shots = 0
        for i in range(0, n, step):
            b = eb[i]
            dx = b.x - px
            dy = b.y - py
            d2 = dx * dx + dy * dy
            lim = b.r + pr + MARGIN + reach + sqrt(b.vx * b.vx + b.vy * b.vy) * HORIZON
            if d2 < lim * lim:
                cand.append((d2, b))
                if d2 < 130.0 * 130.0:
                    near_shots += 1
        self._near_shots = near_shots
        if len(cand) > MAX_SHOTS:
            cand.sort(key=lambda it: it[0])          # ближайшие первыми
            del cand[MAX_SHOTS:]
        shots = [(b.x, b.y, b.vx, b.vy, b.r + pr + MARGIN) for _, b in cand]
        self._cand = cand
        self._shots = shots
        # ---- зоны, фронты, лучи, области
        zones = [z for z in w.zones if z.team == ENEMY]
        fronts = [f for f in w.fronts if f.team == ENEMY]
        beams = [b for b in w.beams if b.team == ENEMY]
        areas = [a for a in w.areas if a.team == ENEMY]
        # ---- ближайшие враги
        if len(foes) > MAX_FOES:
            foes = sorted(foes, key=lambda f: (f[0] - px) ** 2 + (f[1] - py) ** 2)[:MAX_FOES]
        nav = w.nav
        best = None
        best_c = 1e18
        # сначала «стоять», затем направления по убыванию совпадения с намерением:
        # хороший кандидат находится рано и остальные отсекаются по стоимости
        if ix or iy:
            order = [16] + sorted(range(16), key=lambda k: -(DIRS[k][0] * ix + DIRS[k][1] * iy))
        else:
            order = list(ORDER)
        for k in order:
            if k < 16:
                ux, uy = DIRS[k]
            else:
                ux = uy = 0.0
            vx = ux * sp
            vy = uy * sp
            if k < 16:
                c = 0.0
            else:
                c = (STILL_COST if (ix or iy) else 0.0) + 40.0 * close
            lim_c = best_c + INTENT_BONUS      # кандидат дороже этого уже не может стать лучшим
            pruned = False
            # снаряды: ближайшее сближение на каждом интервале
            for sx, sy, svx, svy, sr in shots:
                rx = sx - px
                ry = sy - py
                wx = svx - vx
                wy = svy - vy
                w2 = wx * wx + wy * wy
                t0 = 0.0
                for j in range(4):
                    t1 = t0 + STEP_T
                    if w2 < 1e-6:
                        tm = t0
                    else:
                        tm = -(rx * wx + ry * wy) / w2
                        if tm < t0:
                            tm = t0
                        elif tm > t1:
                            tm = t1
                    qx = rx + wx * tm
                    qy = ry + wy * tm
                    if qx * qx + qy * qy < sr * sr:
                        c += HIT_COST[j]
                        if c > lim_c:
                            pruned = True
                        break
                    t0 = t1
                if pruned:
                    break
            # зоны, фронты, лучи, области: положения игрока в конце каждого интервала
            for j in range(1, 5):
                if pruned or c > lim_c:
                    pruned = True
                    break
                t = STEP_T * j
                x = px + vx * t
                y = py + vy * t
                for z in zones:
                    if in_zone(z, x, y, pr + 12.0):
                        c += 700.0 if z.delay - z.t < 0.5 else 260.0
                        break
                for f in fronts:
                    dx = x - f.x
                    dy = y - f.y
                    ca = cos(f.ang)
                    sa = sin(f.ang)
                    al = dx * ca + dy * sa
                    la = -dx * sa + dy * ca
                    d1 = f.dist + f.speed * t
                    if f.dist - f.thick - pr - 10.0 <= al <= d1 + pr + 10.0 and abs(la) <= f.width + pr + 10.0:
                        c += 500.0
                        break
                for b in beams:
                    hw = b.width * 0.5 + pr + 8.0
                    if seg_dist2(b.x0, b.y0, b.x1, b.y1, x, y) < hw * hw:
                        c += 450.0
                        break
                for a in areas:
                    q = a.r + pr + 8.0
                    if (x - a.x) ** 2 + (y - a.y) ** 2 < q * q:
                        c += 220.0
                        break
            # враги: непрерывный штраф за сближение, короткий и длинный горизонт
            for fx, fy, fvx, fvy, fr, bom, fuse in foes:
                lim = fr + 90.0 if bom else foe_lim
                wm = (2.0 if fuse else 1.5) if bom else 1.0
                lim2 = lim * lim
                for jj in range(5):
                    t = ENEMY_T[jj]
                    dx = px + vx * t - (fx + fvx * t)
                    dy = py + vy * t - (fy + fvy * t)
                    q2 = dx * dx + dy * dy
                    if q2 < lim2:
                        f = 1.0 - sqrt(q2) / lim
                        c += ENEMY_W[jj] * wm * f * f
                if c > lim_c:
                    pruned = True
                    break
            if pruned:
                continue
            # стены: весь путь до 0,4 с должен быть свободен (иначе бот упрётся в стену);
            # дальняя точка — лишь слабый штраф: прямая за углом часто попадает в стену
            blocked = False
            for jj in range(1, 5):
                t = STEP_T * jj
                if not nav.is_free(px + vx * t, py + vy * t, pr):
                    blocked = True
                    break
            if blocked:
                c += 400.0
            elif not nav.is_free(px + vx * 0.8, py + vy * 0.8, pr):
                c += 100.0
            if ix or iy:
                c -= INTENT_BONUS * (ux * ix + uy * iy)
            if c < best_c:
                best_c = c
                best = (ux, uy)
        return best[0], best[1], best_c

    # ------------------------------------------------------------------ применение Shift по классу
    def _spot_safe(self, p, x, y, clear=100.0):
        """Свободна ли точка от противников, их зон и снарядов."""
        w = self.w
        if not w.nav.is_free(x, y, p.r):
            return False
        c2 = clear * clear
        for e in w.enemies:
            if e.fl & (EF_DEAD | EF_GHOST):
                continue
            if (e.x - x) ** 2 + (e.y - y) ** 2 < c2:
                return False
        for z in w.zones:
            if z.team == ENEMY and in_zone(z, x, y, p.r + 20.0):
                return False
        for b in w.eb:
            if (b.x - x) ** 2 + (b.y - y) ** 2 < 80.0 * 80.0:
                return False
        return True

    def _swap_ok(self, p, inp):
        """Оркестратор: есть ли агент, на место которого безопасно перенестись."""
        w = self.w
        for a in w.agents:
            if a.owner is not p or a.dead:
                continue
            if self._spot_safe(p, a.x, a.y, 110.0):
                inp['ax'] = a.x
                inp['ay'] = a.y
                return True
        return False

    def _heal_ok(self, p):
        """Патчер: есть ли куда откатиться и сколько здоровья это вернёт."""
        w = self.w
        h = p.hist
        if not h:
            return False
        target = w.time - p.c.get('roll_t', 4.0)
        best = None
        bd = 1e18
        for (t, x, y, hp, _buffs) in h:
            d = abs(t - target)
            if d < bd:
                bd = d
                best = (x, y, hp)
        if best is None:
            return False
        x, y, hp = best
        if hp - p.hp < p.max_hp * 0.15:
            return False
        return self._spot_safe(p, x, y, 110.0)

    def think(self, p):
        w = self.w
        inp = p.inp
        rnd = w.rnd
        if p.downed or p.dead:
            inp['mx'] = inp['my'] = 0.0
            inp['fire'] = inp['alt'] = inp['use'] = False
            return
        want, flee, frange = BOT_STYLE.get(p.cls, (300.0, 0.0, 760.0))
        t, ix, iy, near, use, ax, ay, foes, close = self._intent(p, want)
        fire = False
        if t is not None:
            dx = t.x - p.x
            dy = t.y - p.y
            d = sqrt(dx * dx + dy * dy) or 1.0
            # стреляем только по цели в пределах дальности класса и не дальше рабочей дистанции:
            # выстрелы «вдаль» истекают впустую
            fire = False
            if not use:
                # упреждение: снаряду — по времени полёта, лучу — по времени доворота (1 / скорость поворота)
                bs = p.c.get('speed', 0.0)
                if bs > 1.0:
                    tt = min(0.6, d / bs)
                elif p.c.get('turn', 0.0) > 0.1:
                    tt = 1.0 / p.c['turn']
                else:
                    tt = 0.0
                ax = t.x
                ay = t.y
                if tt > 0.0 and (t.vx or t.vy):
                    lx = t.x + t.vx * tt
                    ly = t.y + t.vy * tt
                    if w.nav.is_free(lx, ly, 4.0) and w.nav.los(p.x, p.y, lx, ly):
                        ax = lx
                        ay = ly
            if d < frange and near > flee:
                # «широкий» коридор видимости до точки прицеливания: иначе снаряды с разбросом уходят в стены
                ex = ax - p.x
                ey = ay - p.y
                el = sqrt(ex * ex + ey * ey) or 1.0
                nx = -ey / el * 12.0
                ny = ex / el * 12.0
                nav = w.nav
                fire = (nav.los(p.x, p.y, ax, ay) and nav.los(p.x + nx, p.y + ny, ax + nx, ay + ny)
                        and nav.los(p.x - nx, p.y - ny, ax - nx, ay - ny))
            if d < 560.0 and p.cd['alt'] <= 0.0 and rnd.random() < 0.25:
                inp['alt'] = True
        il = sqrt(ix * ix + iy * iy)
        if il > 1e-6:
            ix /= il
            iy /= il
        mx, my, cost = self._dodge(p, ix, iy, foes, close, BOT_FOE_LIM.get(p.cls, FOE_LIM))
        inp['mx'] = mx
        inp['my'] = my
        if t is not None:
            inp['aim'] = atan2(ay - p.y, ax - p.x) + rnd.uniform(-0.012, 0.012)
        inp['ax'] = ax
        inp['ay'] = ay
        inp['fire'] = fire
        inp['use'] = use
        if p.cd['shift'] <= 0.0:
            hp_frac = p.hp / p.max_hp if p.max_hp > 0.0 else 1.0
            kind = BOT_SHIFT.get(p.cls, 'dash')
            ns = self._near_shots
            if kind == 'dash':
                press = cost >= 400.0 or near < 85.0 or (hp_frac < 0.4 and near < 170.0)
            elif kind == 'burst':
                press = near < 110.0 or close >= 3 or ns >= 3
            elif kind == 'buff':
                press = cost >= 300.0 or near < 200.0 or close >= 1
            elif kind == 'barrier':
                press = hp_frac < 0.6 or cost >= 400.0
            elif kind == 'reflect':
                press = ns >= 2 or cost >= 400.0
            elif kind == 'swap':
                press = (cost >= 400.0 or near < 85.0) and self._swap_ok(p, inp)
            else:                                   # 'heal'
                press = hp_frac < 0.5 and self._heal_ok(p)
            if press:
                inp['shift'] = True
        self.dbg = (round(cost, 1), len(self._shots), len(foes), round(mx, 2), round(my, 2),
                    round(p.s['speed'], 1), round(near, 1), round(p.dash_t, 2))
        if rnd.random() < 0.01:
            inp['q'] = True
