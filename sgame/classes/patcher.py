# -*- coding: utf-8 -*-
"""Патчер — класс активной поддержки с самостоятельным развитием.

ЛКМ — стрельба шприцами (магазин, перезарядка R). Попадание по союзнику лечит его
и даёт положительные эффекты; попадание по противнику наносит небольшой урон,
накладывает отрицательные эффекты (в том числе уязвимость) и постепенно активирует
на самом Патчере изученные положительные препараты (основа самостоятельного развития).
Шприц целиком летит сквозь противника и задевает союзников по пути.

ПКМ — «Экспериментальная сборка»: все изученные положительные эффекты применяются
к самому Патчеру, его боевые характеристики сильно растут, а каждое попадание
дополнительно наносит ~1% максимального здоровья цели (работает и против преподавателей).

Shift — «Откат версии»: возврат в позицию нескольких секунд назад (история p.hist)
и восстановление части потерянного за это время здоровья; доступность конечной
позиции проверяется через w.teleport.
"""
from ..config import DT
from ..defs import ALLY, EF_DEAD, P_SYRINGE, PF_PIERCE, STATUS
from ..util import cos, num, sin
from .base import ClassDef, cast, ctx, register_class, volley_angles

# ---------------------------------------------------------------------- базовые числа
PT_DMG = 9.0             # урон шприца по противнику (небольшой)
PT_RATE = 7.0            # выстрелов в секунду
PT_SPEED = 720.0         # скорость шприца, px/с
PT_LIFE = 0.9            # время жизни шприца, с
PT_RELOAD = 1.2          # базовая перезарядка магазина, с
PT_MAG = 36.0            # ёмкость магазина
PT_HEAL = 7.0            # лечение союзника за укол
PT_RESEARCH = 0.05       # прогресс изучения препарата за попадание по противнику
PT_EFF_DUR = 6.0         # длительность изученных положительных эффектов, с
PT_VULN = 0.08           # базовая уязвимость за укол
PT_DEB_DUR = 4.0         # длительность отрицательных эффектов, с
PT_ALLY_DUR = 5.0        # длительность положительных эффектов союзника, с
PT_EXP_CD = 12.0         # перезарядка «Экспериментальной сборки», с
PT_EXP_DUR = 6.0         # длительность «Экспериментальной сборки», с
PT_EXP_PCT = 0.01        # урон от максимального здоровья цели за попадание (1%)
PT_EXP_DMG = 0.5         # +50% урона во время сборки
PT_EXP_RATE = 0.4        # +40% скорострельности во время сборки
PT_EXP_SPD = 0.25        # +25% скорости во время сборки
PT_ROLL_CD = 8.0         # перезарядка «Отката версии», с
PT_ROLL_T = 4.0          # глубина отката, с
PT_ROLL_HEAL = 0.6       # доля восстановленного здоровья
PT_FF_DMG = 3.0          # множитель дружественного огня («Побочные эффекты»)
# положительные эффекты, которые Патчер даёт союзнику уколом
PT_ALLY_BUFFS = (('dmg_up', 0.05), ('rate_up', 0.05), ('regen_up', 0.5), ('armor_up', 3.0))
# отрицательные эффекты, которые Патчер накладывает на противника
DEBUFFS = ('vuln', 'slow', 'weak', 'poison', 'burn', 'armor_down', 'shred', 'paral', 'hypno')


# ---------------------------------------------------------------------- помощники
def _reg(p, et, fn):
    """Регистрирует хук события игрока (один раз)."""
    lst = p.hooks.setdefault(et, [])
    if fn not in lst:
        lst.append(fn)


def _seg_dist2(x0, y0, x1, y1, px, py):
    """Квадрат расстояния от точки до отрезка (быстрая проверка промаха)."""
    dx = x1 - x0
    dy = y1 - y0
    l2 = dx * dx + dy * dy
    if l2 < 1e-9:
        return (px - x0) ** 2 + (py - y0) ** 2
    t = ((px - x0) * dx + (py - y0) * dy) / l2
    if t < 0.0:
        t = 0.0
    elif t > 1.0:
        t = 1.0
    qx = x0 + dx * t - px
    qy = y0 + dy * t - py
    return qx * qx + qy * qy


def _debuffs(w, p, target, factor=1.0, dur=PT_DEB_DUR):
    """Накладывает отрицательные эффекты Патчера на противника.

    Мощность и длительность хранятся в компактном словаре статусов движка,
    источник всегда указывается на Патчера — по нему же отличаются «свои» эффекты.
    """
    if target is None or (target.fl & EF_DEAD):
        return
    m = p.mods
    c = p.c
    w.add_status(target, 'vuln', c['vuln'] * factor, dur, p, set=True)
    if m['pt_slow']:
        w.add_status(target, 'slow', m['pt_slow'] / 100.0 * factor, 1.5, p, set=True)
    if m['pt_weak']:
        w.add_status(target, 'weak', m['pt_weak'] / 100.0 * factor, dur, p, set=True)
    if m['pt_poison']:
        pw = m['pt_poison']
        if m['pt_l_toxic']:
            # «Необратимое заражение»: каждое повторное наложение усиливает яд
            n = c['tox'].get(target.id, 0)
            c['tox'][target.id] = n + 1
            pw *= 1.0 + 0.25 * n
        if pw > 0.0:
            w.add_status(target, 'poison', pw * factor, 3.0, p, set=True)
    if m['pt_burn']:
        w.add_status(target, 'burn', m['pt_burn'] * factor, 3.0, p, set=True)
    if m['pt_corr']:
        w.add_status(target, 'armor_down', m['pt_corr'] * factor, dur, p, set=True)
    if m['pt_paral'] and w.rnd.random() < 0.2:
        w.add_status(target, 'paral', 1.0, 1.0, p)
    if m['pt_hypno'] and w.rnd.random() < 0.15:
        w.add_status(target, 'hypno', 1.0, 3.0, p)
    if m['pt_l_rot']:
        # «Разрушение организма»: цель под постоянным наблюдением
        c['rot'][target.id] = target


def _aerosol_fn(w, a):
    """Облако препарата: накладывает отрицательные эффекты на противников в облаке."""
    p = a.owner
    if p is None or p.downed or p.dead:
        return
    out = w.qtake(2)
    w.hash.query(a.x, a.y, a.r + 60.0, out)
    fac = a.power
    tox = bool(a.d.get('tox')) if a.d else False
    for e in out:
        if e.fl & EF_DEAD:
            continue
        dx = e.x - a.x
        dy = e.y - a.y
        q = a.r + e.r
        if dx * dx + dy * dy >= q * q:
            continue
        if tox:
            if p.mods['pt_poison']:
                w.add_status(e, 'poison', p.mods['pt_poison'] * fac, 2.0, p, set=True)
            w.add_status(e, 'weak', 0.05 * fac, 2.0, p, set=True)
        else:
            _debuffs(w, p, e, fac)
    w.qgive(2)


def _drug_fn(w, a):
    """Остаточное облако препаратов: усиливает союзников рядом с Патчером."""
    p = a.owner
    if p is None or p.downed or p.dead:
        return
    d = a.d or {}
    mult = d.get('mult', 1.0)
    dur = d.get('dur', 2.0)
    r2 = a.r * a.r
    for q in w.plist:
        if q.downed or q.dead or not q.online:
            continue
        dx = q.x - a.x
        dy = q.y - a.y
        if dx * dx + dy * dy > r2:
            continue
        for kind, power in PT_ALLY_BUFFS:
            w.add_status(q, kind, power * mult, dur, p, set=True)


class Patcher(ClassDef):
    id = 'patcher'
    name = 'Патчер'
    color = '#22c55e'
    desc = ('Активная поддержка: шприцы лечат союзников и калечат противников, '
            'а попадания по врагам развивают самого Патчера.')
    role = 'Поддержка / Яд'
    base = dict(max_hp=118.0, armor=8.0, regen=1.0, speed=238.0, mag=PT_MAG, charges=0.0, proj_count=1)
    keys = ('pt_dmg', 'pt_pierce', 'pt_heal', 'pt_vuln', 'pt_slow', 'pt_weak', 'pt_poison', 'pt_burn',
            'pt_corr', 'pt_paral', 'pt_hypno', 'pt_mass', 'pt_spread', 'pt_tox', 'pt_cloud', 'pt_seq',
            'pt_regen', 'pt_armor', 'pt_antidote', 'pt_barrier', 'pt_selfheal', 'pt_stack', 'pt_corpse',
            'pt_research', 'pt_exp_dmg', 'pt_exp_cd', 'pt_exp_dur', 'pt_roll_t', 'pt_sidefx',
            'pt_l_overheal', 'pt_l_collective', 'pt_l_synergy',
            'pt_l_adaptive', 'pt_l_second', 'pt_l_perfect', 'pt_l_evo', 'pt_l_expkill', 'pt_l_abs',
            'pt_l_roll', 'pt_l_pandemic', 'pt_l_mutation', 'pt_l_toxic', 'pt_l_reaction', 'pt_l_rot')
    cds = {'alt': PT_EXP_CD, 'shift': PT_ROLL_CD, 'q': 0.0}

    # ------------------------------------------------------------------ состояние
    def init(self, w, p):
        c = p.c
        c['ammo'] = int(p.s.get('mag', PT_MAG))
        c['reload_t'] = 0.0
        c['fcd'] = 0.0
        c['research'] = 0.0          # прогресс изучения препаратов (0..1)
        c['learn_n'] = 0             # число активаций: постоянный рост характеристик
        c['exp_t'] = 0.0             # активна «Экспериментальная сборка»
        c['evo_t'] = 0.0             # «Ускоренная эволюция»
        c['cloud_t'] = 0.0
        c['rot_t'] = 0.0
        c['ff_cd'] = 0.0             # перезарядка «Второй жизни»
        c['seq'] = {}                # id союзника -> число уколов
        c['tox'] = {}                # id противника -> число наложений отравления
        c['react'] = {}              # id противника -> время следующей токсической реакции
        c['rot'] = {}                # id противника -> цель (для «Разрушения организма»)
        c['clouds'] = []             # живые облака препаратов
        c['drug'] = None             # остаточное облако, следующее за Патчером
        c['s_tick'] = self._syr_tick
        _reg(p, 'phit', self._on_phit)
        _reg(p, 'kill', self._on_kill)
        _reg(p, 'heal', self._on_heal)
        _reg(p, 'lethal', self._on_lethal)
        _reg(p, 'revive', self._on_revive)

    # ------------------------------------------------------------------ производные величины
    def _learned(self, p):
        """Изученные положительные препараты: [(вид, сила, длительность)]."""
        m = p.mods
        out = []
        if p.ups.get('pt_heal', 0) > 0:
            out.append(('heal_up', 0.12, PT_EFF_DUR))
        if p.ups.get('pt_self', 0) > 0:
            out.append(('dmg_up', 0.10, PT_EFF_DUR))
        if p.ups.get('pt_rate', 0) > 0:
            out.append(('rate_up', 0.10, PT_EFF_DUR))
        if p.ups.get('pt_regen', 0) > 0:
            out.append(('regen_up', 1.0 + 0.5 * m['pt_regen'], PT_EFF_DUR))
        if p.ups.get('pt_armor', 0) > 0:
            out.append(('armor_up', 6.0 + 2.0 * m['pt_armor'], PT_EFF_DUR))
        if p.ups.get('pt_speed', 0) > 0:
            out.append(('speed_up', 0.10, PT_EFF_DUR))
        if p.ups.get('pt_cdr', 0) > 0:
            out.append(('cdr_up', 0.20, PT_EFF_DUR))
        if p.ups.get('pt_immune', 0) > 0:
            out.append(('invuln', 0.0, 1.2))
        return out

    def recalc(self, w, p):
        c = p.c
        m = p.mods
        s = p.s
        c['mag_max'] = max(1, int(s['mag']))
        ln = c.get('learn_n', 0)
        perfect = 1.0 + 0.02 * ln if m['pt_l_perfect'] else 1.0
        prate = 1.0 + 0.015 * ln if m['pt_l_perfect'] else 1.0
        c['dmg'] = PT_DMG * s['dmg'] * (1.0 + m['pt_dmg'] / 100.0) * perfect
        c['rate'] = PT_RATE * s['rate'] * prate
        c['spread'] = 0.03
        c['speed'] = PT_SPEED * s['proj_speed']
        c['life'] = PT_LIFE * s['range']
        c['size'] = s['proj_size']
        c['reload'] = PT_RELOAD / s['reload']
        c['heal'] = PT_HEAL * (1.0 + m['pt_heal'] / 100.0)
        c['vuln'] = PT_VULN * (1.0 + m['pt_vuln'] / 100.0)
        c['res_rate'] = PT_RESEARCH * (1.0 + m['pt_research'] / 100.0)
        c['exp_cd'] = PT_EXP_CD / (1.0 + m['pt_exp_cd'] / 100.0)
        c['exp_dur'] = PT_EXP_DUR * (1.0 + m['pt_exp_dur'] / 100.0)
        c['exp_pct'] = PT_EXP_PCT * (1.0 + m['pt_exp_dmg'] / 100.0)
        c['roll_cd'] = PT_ROLL_CD
        c['roll_t'] = PT_ROLL_T + m['pt_roll_t']
        c['roll_heal'] = PT_ROLL_HEAL
        learned = self._learned(p)
        c['learned'] = learned
        n = len(set(k for k, _, _ in learned))
        c['learn_pot'] = 1.0 + (0.12 * max(0, n - 1) if m['pt_l_abs'] else 0.0)
        c['syn_pot'] = 1.0 + (0.15 * max(0, n - 1) if m['pt_l_synergy'] else 0.0)
        if c.get('ammo', 0) > c['mag_max']:
            c['ammo'] = c['mag_max']

    # ------------------------------------------------------------------ тик
    def tick(self, w, p, dt):
        c = p.c
        m = p.mods
        if c['fcd'] > 0.0:
            c['fcd'] -= dt
        if c['reload_t'] > 0.0:
            c['reload_t'] -= dt
            if c['reload_t'] <= 0.0:
                c['ammo'] = c['mag_max']
                if p.hooks.get('reloaded'):
                    w.emit('reloaded', p, None, 0, 0)
        if c['exp_t'] > 0.0:
            c['exp_t'] -= dt
        if c['evo_t'] > 0.0:
            c['evo_t'] -= dt
        if c['ff_cd'] > 0.0:
            c['ff_cd'] -= dt
        # остаточное облако препаратов за Патчером
        if m['pt_cloud']:
            c['cloud_t'] -= dt
            if c['cloud_t'] <= 0.0:
                c['cloud_t'] = 0.5
                self._drug(w, p)
        # «Разрушение организма»: периодический урон от максимального здоровья цели
        if m['pt_l_rot']:
            c['rot_t'] -= dt
            if c['rot_t'] <= 0.0:
                c['rot_t'] = 0.5
                self._rot(w, p)

    # ------------------------------------------------------------------ ЛКМ: шприцы
    def primary(self, w, p):
        c = p.c
        if c['reload_t'] > 0.0 or c['fcd'] > 0.0:
            return
        if c['ammo'] <= 0:
            self.start_reload(w, p)
            return
        m = p.mods
        c['fcd'] = max(DT, 1.0 / max(0.2, c['rate']))    # не чаще одного выстрела за тик
        n = p.s['proj_count']
        used = min(n, c['ammo'])
        c['ammo'] -= used
        last = c['ammo'] == 0
        dmg = c['dmg']
        fl = 0
        pierce = int(m['pt_pierce'])
        if pierce > 0:
            fl |= PF_PIERCE
        cx = ctx(w, p, 'primary')
        sp = c['speed']
        r = 5.0 * c['size']
        spread = c['spread']
        tick_cb = c['s_tick']
        for da in volley_angles(used, 0.07):
            a = p.aim + da + w.rnd.uniform(-spread, spread)
            ca = cos(a)
            sa = sin(a)
            w.fire(P_SYRINGE, p.x + ca * 18.0, p.y + sa * 18.0, ca * sp, sa * sp, dmg, cx,
                   r=r, life=c['life'], fl=fl, pierce=pierce,
                   d={'tick': tick_cb, 'ah': set()})
        if p.hooks.get('attack'):
            w.emit('attack', p, cx, used, 0, 0)
        if last:
            self.start_reload(w, p)

    def start_reload(self, w, p):
        c = p.c
        if c['reload_t'] > 0.0 or c['ammo'] >= c['mag_max']:
            return
        c['reload_t'] = c['reload']
        w.fx.append(('reload', p.id))
        if p.hooks.get('reload'):
            w.emit('reload', p, None, 0, 0)

    def reload(self, w, p):
        self.start_reload(w, p)

    # ------------------------------------------------------------------ ПКМ: Экспериментальная сборка
    def secondary(self, w, p):
        c = p.c
        if not cast(w, p, 'alt', c['exp_cd']):
            return
        c['exp_t'] = c['exp_dur']
        # все изученные положительные эффекты — на себя
        self._apply_learned(w, p, 1.6)
        # значительное усиление собственных боевых характеристик
        dur = c['exp_dur']
        w.add_status(p, 'dmg_up', PT_EXP_DMG, dur, p, set=True)
        w.add_status(p, 'rate_up', PT_EXP_RATE, dur, p, set=True)
        w.add_status(p, 'speed_up', PT_EXP_SPD, dur, p, set=True)
        w.add_status(p, 'cdr_up', 0.2, dur, p, set=True)
        w.fx.append(('boom', p.x, p.y, 100, 1))

    # ------------------------------------------------------------------ Shift: Откат версии
    def shift(self, w, p):
        c = p.c
        if not cast(w, p, 'shift', c['roll_cd']):
            return
        h = p.hist
        if not h:
            return
        target = w.time - c['roll_t']
        cands = []
        for (t, x, y, hp) in h:
            cands.append((abs(t - target), x, y, hp))
        cands.sort(key=lambda it: it[0])
        saved = None
        if p.mods['pt_l_roll']:
            saved = self._save_buffs(w, p)
        ok = False
        for (_d, x, y, hp) in cands[:8]:
            if w.teleport(p, x, y):
                ok = True
                lost = hp - p.hp
                if lost > 0.0:
                    w.heal_player(p, lost * c['roll_heal'], p)
                break
        if ok and saved:
            for (kind, power, dur) in saved:
                w.add_status(p, kind, power, dur, p, set=True)
        w.fx.append(('text', p.x, p.y, 'ОТКАТ ВЕРСИИ', 0))

    def _save_buffs(self, w, p):
        """Снимок действующих положительных эффектов Патчера (для «Идеальной версии»)."""
        out = []
        now = w.time
        for k, v in p.st.items():
            if STATUS[k][0] != 'buff' or k == 'invuln':
                continue
            dur = v[1] - now
            if dur > 0.0:
                out.append((k, v[0], dur))
        return out

    # ------------------------------------------------------------------ E
    def use(self, w, p):
        """E: антидот себе (если изучен «Антидот»)."""
        if not p.mods['pt_antidote']:
            return
        w.cleanse(p)
        w.heal_player(p, p.max_hp * 0.05, p)

    # ------------------------------------------------------------------ попадание по союзнику
    def _syr_tick(self, w, pr, dt):
        """Шприц задевает союзников на своём пути: укол лечит и даёт эффекты."""
        p = pr.owner
        if p is None:
            return
        d = pr.d
        if not d:
            return
        hit = d.get('ah')
        if hit is None:
            return
        x0 = pr.x
        y0 = pr.y
        x1 = x0 + pr.vx * dt
        y1 = y0 + pr.vy * dt
        for q in w.plist:
            if q is p or q.downed or q.dead or not q.online:
                continue
            if q.id in hit:
                continue
            rr = pr.r + q.r
            if _seg_dist2(x0, y0, x1, y1, q.x, q.y) >= rr * rr:
                continue
            hit.add(q.id)
            self._ally_hit(w, p, q, pr)

    def _ally_hit(self, w, p, q, pr):
        c = p.c
        m = p.mods
        if m['pt_sidefx']:
            # «Побочные эффекты»: единственное исключение из отсутствия дружественного огня.
            # Урон наносится только прямым попаданием шприца — облака и токсины команду не трогают.
            w.hurt_player(q, c['dmg'] * PT_FF_DMG, ctx(w, p, 'primary'), 91)
            return
        amount = c['heal']
        mult = c['syn_pot']
        if m['pt_l_adaptive'] and q.hp < q.max_hp * 0.4:
            amount *= 2.0
            mult *= 1.5
        if m['pt_seq']:
            n = c['seq'].get(q.id, 0)
            c['seq'][q.id] = n + 1
            mult *= 1.0 + 0.15 * min(n, 4)
        w.heal_player(q, amount, p)
        self._positive(w, p, q, mult)
        if m['pt_antidote']:
            w.cleanse(q)
        if m['pt_barrier']:
            w.add_barrier(q, m['pt_barrier'])

    def _positive(self, w, p, target, mult=1.0):
        """Положительные эффекты союзнику (и — с «Коллективной вакцинацией» — его соседям)."""
        m = p.mods
        stack = bool(m['pt_stack'])
        for kind, power in PT_ALLY_BUFFS:
            w.add_status(target, kind, power * mult, PT_ALLY_DUR, p, set=not stack)
        if not m['pt_l_collective']:
            return
        r2 = 260.0 * 260.0
        for q in w.plist:
            if q is target or q is p or q.downed or q.dead or not q.online:
                continue
            dx = q.x - target.x
            dy = q.y - target.y
            if dx * dx + dy * dy > r2:
                continue
            for kind, power in PT_ALLY_BUFFS:
                w.add_status(q, kind, power * mult * 0.75, PT_ALLY_DUR, p, set=not stack)

    # ------------------------------------------------------------------ попадание по противнику
    def _on_phit(self, w, p, cx, pr, e, real):
        """Хук 'phit': попадание шприца по противнику."""
        c = p.c
        m = p.mods
        if e.fl & EF_DEAD:
            return
        # «Экспериментальная сборка»: урон от максимального здоровья цели
        if c['exp_t'] > 0.0 and c['exp_pct'] > 0.0:
            mx = getattr(e, 'max_hp', 0.0)
            if mx > 0.0:
                w.hurt_enemy(e, num(mx * c['exp_pct']), cx.child('expl'), e.x, e.y)
        # отрицательные эффекты
        _debuffs(w, p, e, 1.0)
        # «Массовое распространение эффектов»
        if m['pt_mass']:
            self._spread(w, p, e, 120.0, 0.5)
        # «Аэрозольное распространение» и «Токсины»: облако на месте попадания
        if m['pt_spread']:
            self._cloud(w, p, e.x, e.y, 0.6, 3.0, 80.0, False)
        if m['pt_tox']:
            self._cloud(w, p, e.x, e.y, 0.6, 2.5, 70.0, True)
        # «Токсическая реакция»
        if m['pt_l_reaction'] and self._our_debuffs(e, p) >= 3:
            t = c['react'].get(e.id, 0.0)
            if w.time >= t:
                c['react'][e.id] = w.time + 1.5
                w.explode(e.x, e.y, 90.0, num(c['dmg'] * 0.6), cx.child('expl'))
        # самостоятельное развитие: прогресс изучения препаратов
        c['research'] += c['res_rate']
        if c['research'] >= 1.0:
            c['research'] -= 1.0
            self._activate(w, p)
        # «Самолечение»
        if m['pt_selfheal']:
            w.heal_player(p, c['heal'] * m['pt_selfheal'] / 100.0, p)

    def _our_debuffs(self, e, p):
        """Сколько разных отрицательных эффектов Патчера наложено на цель."""
        st = e.st
        if not st:
            return 0
        n = 0
        for k in DEBUFFS:
            v = st.get(k)
            if v is not None and v[3] is p:
                n += 1
        return n

    def _spread(self, w, p, e, r, factor):
        """«Массовое распространение»: передача эффектов соседним противникам."""
        out = w.qtake(2)
        w.hash.query(e.x, e.y, r + 60.0, out)
        for o in out:
            if o is e or (o.fl & EF_DEAD):
                continue
            dx = o.x - e.x
            dy = o.y - e.y
            q = r + o.r
            if dx * dx + dy * dy >= q * q:
                continue
            _debuffs(w, p, o, factor)
        w.qgive(2)

    def _cloud(self, w, p, x, y, factor, life, r, tox):
        """Облако препарата на месте попадания (аэрозоль / токсины)."""
        c = p.c
        lst = c['clouds']
        i = 0
        while i < len(lst):
            if lst[i].life <= 0.0:
                del lst[i]
            else:
                i += 1
        if len(lst) >= 10:
            return
        lst.append(w.area('drug', x, y, r, life, 0.4, ALLY, _aerosol_fn, power=factor, owner=p,
                          src=ctx(w, p, 'aura'), d={'tox': 1 if tox else 0}))

    def _drug(self, w, p):
        """Остаточное облако препаратов, следующее за Патчером."""
        c = p.c
        a = c['drug']
        if a is None or a.life <= 0.0:
            c['drug'] = w.area('drug', p.x, p.y, 110.0, 3.0, 0.4, ALLY, _drug_fn, owner=p,
                               src=ctx(w, p, 'aura'), follow=p,
                               d={'mult': 1.0 + c['syn_pot'] * 0.5, 'dur': 2.0})

    # ------------------------------------------------------------------ самостоятельное развитие
    def _activate(self, w, p):
        """Активация изученных препаратов на самом Патчере."""
        c = p.c
        c['learn_n'] += 1
        p.dirty = True
        self._apply_learned(w, p, 1.0)
        w.fx.append(('text', p.x, p.y, 'ПРЕПАРАТ ИЗУЧЕН', 0))

    def _apply_learned(self, w, p, mult=1.0):
        """Применяет изученные положительные эффекты к самому Патчеру."""
        c = p.c
        pot = c['learn_pot'] * mult
        if c['evo_t'] > 0.0:
            pot *= 1.6
        for kind, power, dur in c['learned']:
            w.add_status(p, kind, power * pot, dur, p, set=True)

    # ------------------------------------------------------------------ прочие хуки
    def _on_kill(self, w, p, cx, e, info, b):
        """Хук 'kill': убийство противника."""
        c = p.c
        m = p.mods
        if m['pt_l_evo']:
            # «Ускоренная эволюция»: свои положительные эффекты усиливаются
            c['evo_t'] = 5.0
            self._apply_learned(w, p, 1.0)
        if m['pt_l_expkill'] and c['exp_t'] > 0.0:
            # «Бессрочный эксперимент»: сборка продлевается убийствами
            c['exp_t'] = min(c['exp_t'] + 0.5, c['exp_dur'] + 6.0)
        self._infect(w, p, e)

    def _infect(self, w, p, e):
        """«Посмертное заражение» и «Пандемия»: распространение эффектов с трупа."""
        m = p.mods
        if not (m['pt_corpse'] or m['pt_l_pandemic']):
            return
        st = e.st
        if not st:
            return
        kinds = []
        for k in DEBUFFS:
            v = st.get(k)
            if v is not None and v[3] is p:
                kinds.append(k)
        if not kinds:
            return
        r = 140.0 if m['pt_l_pandemic'] else 130.0
        factor = 0.5
        if m['pt_l_mutation']:
            factor = 0.5 * 1.35
        out = w.qtake(2)
        w.hash.query(e.x, e.y, r + 60.0, out)
        for o in out:
            if o is e or (o.fl & EF_DEAD):
                continue
            dx = o.x - e.x
            dy = o.y - e.y
            q = r + o.r
            if dx * dx + dy * dy >= q * q:
                continue
            if m['pt_corpse'] and 'poison' in kinds:
                if m['pt_poison']:
                    w.add_status(o, 'poison', m['pt_poison'] * factor, 3.0, p, set=True)
            if m['pt_l_pandemic']:
                _debuffs(w, p, o, factor)
        w.qgive(2)

    def _on_heal(self, w, p, cx, target, real, over):
        """Хук 'heal': «Избыточное восстановление»."""
        if not p.mods['pt_l_overheal']:
            return
        if over > 0.0 and target is not None:
            w.add_barrier(target, over)

    def _on_lethal(self, w, p, cx, dmg):
        """Хук 'lethal': «Вторая жизнь»."""
        m = p.mods
        if not m['pt_l_second']:
            return False
        c = p.c
        if c['ff_cd'] > 0.0:
            return False
        if not self._has_drug(p):
            return False
        c['ff_cd'] = 60.0
        p.hp = p.max_hp * 0.35
        p.inv = 2.0
        w.fx.append(('text', p.x, p.y, 'ВТОРАЯ ЖИЗНЬ!', 0))
        return True

    def _on_revive(self, w, p, cx, target, a, b):
        """Хук 'revive': спасённый союзник получает лечение и усиленные положительные эффекты."""
        if p.ups.get('pt_revive', 0) <= 0 or target is None:
            return
        w.heal_player(target, target.max_hp * 0.15, p)
        self._positive(w, p, target, 1.5)

    def _has_drug(self, p):
        """Есть ли активный изученный препарат."""
        st = p.st
        if not st:
            return False
        for kind, _power, _dur in p.c['learned']:
            if kind in st:
                return True
        return False

    def _rot(self, w, p):
        """«Разрушение организма»: урон от максимального здоровья цели."""
        c = p.c
        rot = c['rot']
        if not rot:
            return
        cx = ctx(w, p, 'dot')
        for eid in list(rot):
            e = rot[eid]
            if e is None or (e.fl & EF_DEAD):
                del rot[eid]
                continue
            if self._our_debuffs(e, p) <= 0:
                del rot[eid]          # эффекты истекли — цель больше не под наблюдением
                continue
            mx = getattr(e, 'max_hp', 0.0)
            if mx > 0.0:
                w.hurt_enemy(e, num(mx * 0.01), cx, e.x, e.y)

    # ------------------------------------------------------------------ панели
    def card_extra(self, w, p):
        c = p.c
        return (('Изучено препаратов', len(c.get('learned', ()))),
                ('Активаций', c.get('learn_n', 0)),
                ('Прогресс исследования', round(c.get('research', 0.0), 2)),
                ('Сборка', round(c.get('exp_t', 0.0), 1)))

    def hud(self, w, p):
        c = p.c
        rl = c.get('reload_t', 0.0)
        prog = 1.0 - rl / c['reload'] if rl > 0.0 and c.get('reload', 0.0) > 0.0 else 0.0
        return (c.get('ammo', 0), c.get('mag_max', 0), prog, c.get('research', 0.0))


register_class(Patcher())
