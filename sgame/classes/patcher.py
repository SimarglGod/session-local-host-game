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
from ..defs import ALLY, EF_DEAD, P_SYRINGE, PF_PIERCE, pk
from ..util import cos, num, sin
from ..abilities import notice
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
PT_ROLL_CD = 8.0         # перезарядка «Отката версии», с
PT_ROLL_T = 4.0          # глубина отката, с
PT_ROLL_HEAL = 0.6       # доля восстановленного здоровья
PT_FF_DMG = 3.0          # множитель дружественного огня («Побочные эффекты»)
P_PT_EXPERIMENT = pk('pt_experiment', 6, 'capsule', '#bfff6b')
P_PT_SIDEFX = pk('pt_sidefx', 7, 'capsule', '#ff696c')
PT_FX_OVERHEAL, PT_FX_ADAPTIVE, PT_FX_SECOND_LIFE, PT_FX_REWIND = 2, 3, 4, 5
PT_FX_ROT, PT_FX_SYNERGY, PT_FX_RESEARCH = 6, 7, 8
PT_FX_TOXIC = 9
PT_LINK_VACCINE, PT_LINK_PANDEMIC, PT_LINK_MUTATION = 3, 4, 5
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
        _poison(w, p, target, m['pt_poison'] * factor, 3.0)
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


def _poison(w, p, target, power, duration):
    old = target.st.get('poison') if target.st else None
    continuing = old and old[3] is p and old[1] > w.time
    stacks = old[2] + 1 if continuing and p.mods['pt_l_toxic'] else 1
    power *= 1.0 + 0.25 * (stacks - 1)
    if continuing:
        power = max(power, old[0] / p.s['debuff'])
    if w.add_status(target, 'poison', power, duration, p, set=True):
        target.st['poison'][2] = stacks
        if stacks > 1:
            w.fx.append(('pulse', target.x, target.y, target.r + min(32.0, stacks * 3.0), PT_FX_TOXIC))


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
                _poison(w, p, e, p.mods['pt_poison'] * fac, 2.0)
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
        c['exp_ext'] = 0.0           # продление за текущую активацию
        c['evo_t'] = 0.0             # «Ускоренная эволюция»
        c['cloud_t'] = 0.0
        c['rot_t'] = 0.0
        c['ff_cd'] = 0.0             # перезарядка «Второй жизни»
        c['seq'] = {}                # id союзника -> число уколов
        c['rot'] = {}                # id противника -> цель (для «Разрушения организма»)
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
        learned = self._learned(p)
        ln = len(learned)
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
        c['learned'] = learned
        c['learn_pot'] = 1.0 + (0.12 * max(0, ln - 1) if m['pt_l_abs'] else 0.0)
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
        kind = P_PT_SIDEFX if m['pt_sidefx'] else P_PT_EXPERIMENT if c['exp_t'] > 0.0 else P_SYRINGE
        for da in volley_angles(used, 0.07):
            a = p.aim + da + w.rnd.uniform(-spread, spread)
            ca = cos(a)
            sa = sin(a)
            w.fire(kind, p.x + ca * 18.0, p.y + sa * 18.0, ca * sp, sa * sp, dmg, cx,
                   r=r, life=c['life'], fl=fl, pierce=pierce,
                   d={'tick': tick_cb, 'ah': set(), 'experimental': c['exp_pct'] if c['exp_t'] > 0 else 0.0})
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
        c['exp_ext'] = 0.0
        # все изученные положительные эффекты — на себя
        self._apply_learned(w, p, 1.6)
        # значительное усиление собственных боевых характеристик
        w.add_status(p, 'patcher_experiment', 1.0, c['exp_t'], p, set=True)

    # ------------------------------------------------------------------ Shift: Откат версии
    def shift(self, w, p):
        c = p.c
        if not p.hist:
            notice(w, p, 'История для отката ещё не накоплена')
            return
        if p.cd['shift'] > 0.0:
            return
        h = p.hist
        target = w.time - c['roll_t']
        candidates = sorted(h, key=lambda sample: abs(sample[0] - target))[:8]
        for _, x, y, hp, buffs in candidates:
            if w.teleport(p, x, y):
                cast(w, p, 'shift', c['roll_cd'])
                lost = hp - p.hp
                if lost > 0.0:
                    w.heal_player(p, lost * c['roll_heal'], p)
                restored = 0
                for kind, power, dur, source in buffs:
                    current = p.st.get(kind)
                    if current and current[1] > w.time and current[0] > power:
                        continue
                    if w.add_status(p, kind, power, dur, set=True):
                        p.st[kind][3] = source
                        restored += 1
                if restored:
                    w.fx.append(('pulse', p.x, p.y, 35.0 + restored * 7.0, PT_FX_REWIND))
                return
        notice(w, p, 'Нет доступной исторической точки для отката')

    def visuals(self, w, p):
        c = p.c
        if c['exp_t'] > 0.0:
            w.mark(p, 'patcher_experiment', p.x, p.y, 35.0, min(1.0, c['exp_t'] / c['exp_dur']))
        if c['evo_t'] > 0.0 and c['learned']:
            w.mark(p, 'patcher_evolution', p.x, p.y, 33.0, min(1.0, c['evo_t']))
        if p.mods['pt_l_abs'] and c['learn_pot'] > 1.0:
            active = sum(kind in p.st and p.st[kind][3] is p for kind, _, _ in c['learned'])
            if active > 1:
                w.mark(p, 'patcher_compatibility', p.x, p.y, 24.0 + 3.0 * active)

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
        if pr.kind == P_PT_SIDEFX:
            # «Побочные эффекты»: единственное исключение из отсутствия дружественного огня.
            # Урон наносится только прямым попаданием шприца — облака и токсины команду не трогают.
            w.hurt_player(q, pr.dmg * PT_FF_DMG, ctx(w, p, 'primary'), 91)
            return
        amount = c['heal']
        mult = 1.0
        if m['pt_l_synergy']:
            count = sum(kind in q.st and q.st[kind][3] is p and q.st[kind][1] > w.time for kind, _ in PT_ALLY_BUFFS)
            if count > 1:
                mult += 0.15 * (count - 1)
                amount *= mult
                w.fx.append(('pulse', q.x, q.y, 26.0 + 5.0 * count, PT_FX_SYNERGY))
        if m['pt_l_adaptive'] and q.hp < q.max_hp * 0.4:
            amount *= 2.0
            mult *= 1.5
            w.fx.append(('pulse', q.x, q.y, 50.0, PT_FX_ADAPTIVE))
        if m['pt_seq']:
            n = c['seq'].get(q.id, 0)
            c['seq'][q.id] = n + 1
            mult *= 1.0 + 0.15 * min(n, 4)
        w.heal_player(q, amount, p, ctx(w, p, 'syringe'))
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
            w.fx.append(('link', target.x, target.y, q.x, q.y, PT_LINK_VACCINE))

    # ------------------------------------------------------------------ попадание по противнику
    def _on_phit(self, w, p, cx, pr, e, real):
        """Хук 'phit': попадание шприца по противнику."""
        c = p.c
        m = p.mods
        if e.fl & EF_DEAD:
            return
        # «Экспериментальная сборка»: урон от максимального здоровья цели
        experimental = (pr.d or {}).get('experimental', 0.0)
        if experimental > 0.0:
            mx = getattr(e, 'max_hp', 0.0)
            if mx > 0.0:
                w.hurt_enemy(e, num(mx * experimental), cx.child('expl'), e.x, e.y)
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
        if m['pt_l_reaction'] and self._our_debuffs(w, e, p) >= 3:
            if e.d is None:
                e.d = {}
            cooldowns = e.d.setdefault('pt_react', {})
            t = cooldowns.get(p.id, 0.0)
            if w.time >= t:
                cooldowns[p.id] = w.time + 1.5
                w.explode(e.x, e.y, 90.0, num(c['dmg'] * 0.6), cx.child('expl'), kind=7)
        # самостоятельное развитие: прогресс изучения препаратов
        c['research'] += c['res_rate']
        if c['research'] >= 1.0:
            c['research'] -= 1.0
            self._activate(w, p)
        # «Самолечение»
        if m['pt_selfheal']:
            w.heal_player(p, c['heal'] * m['pt_selfheal'] / 100.0, p)

    def _our_debuffs(self, w, e, p):
        """Сколько разных отрицательных эффектов Патчера наложено на цель."""
        st = e.st
        if not st:
            return 0
        n = 0
        for k in DEBUFFS:
            v = st.get(k)
            if v is not None and v[3] is p and v[1] > w.time:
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
            mutated = p.mods['pt_l_mutation'] and w.rnd.random() < 0.30
            _debuffs(w, p, o, factor * 1.35 if mutated else factor)
            if mutated:
                w.fx.append(('link', e.x, e.y, o.x, o.y, PT_LINK_MUTATION))
        w.qgive(2)

    def _cloud(self, w, p, x, y, factor, life, r, tox):
        """Облако препарата на месте попадания (аэрозоль / токсины)."""
        w.area('toxic_aerosol' if tox else 'aerosol', x, y, r, life, 0.4, ALLY, _aerosol_fn,
               power=factor, owner=p, src=ctx(w, p, 'aura'), d={'tox': 1 if tox else 0})

    def _drug(self, w, p):
        """Остаточное облако препаратов, следующее за Патчером."""
        c = p.c
        a = c['drug']
        if a is None or a.life <= 0.0:
            c['drug'] = w.area('drug', p.x, p.y, 110.0, 3.0, 0.4, ALLY, _drug_fn, owner=p,
                               src=ctx(w, p, 'aura'), follow=p,
                               d={'mult': 1.5, 'dur': 2.0})

    # ------------------------------------------------------------------ самостоятельное развитие
    def _activate(self, w, p):
        """Активация изученных препаратов на самом Патчере."""
        c = p.c
        if not c['learned']:
            return
        c['learn_n'] += 1
        self._apply_learned(w, p, 1.0)
        w.fx.append(('pulse', p.x, p.y, 26.0 + len(c['learned']) * 4.0, PT_FX_RESEARCH))

    def _apply_learned(self, w, p, mult=1.0):
        """Применяет изученные положительные эффекты к самому Патчеру."""
        c = p.c
        pot = c['learn_pot'] * mult
        evolution = c['evo_t'] > 0.0
        if evolution:
            pot *= 1.6
        for kind, power, dur in c['learned']:
            span = min(dur, c['evo_t']) if evolution else dur
            if w.add_status(p, kind, power * pot, span, p, set=True) and evolution:
                p.st[kind][1] = w.time + span

    # ------------------------------------------------------------------ прочие хуки
    def _on_kill(self, w, p, cx, e, info, b):
        """Хук 'kill': убийство противника."""
        c = p.c
        m = p.mods
        if m['pt_l_evo']:
            # «Ускоренная эволюция»: свои положительные эффекты усиливаются
            c['evo_t'] = 5.0
            self._apply_learned(w, p, 1.0)
        if m['pt_l_expkill'] and c['exp_t'] > 0.0 and c['exp_ext'] < 6.0:
            c['exp_t'] += 0.5
            c['exp_ext'] += 0.5
            w.add_status(p, 'patcher_experiment', 1.0, c['exp_t'], p, set=True)
        self._infect(w, p, e)

    def _infect(self, w, p, e):
        """«Посмертное заражение» и «Пандемия»: распространение эффектов с трупа."""
        m = p.mods
        if not (m['pt_corpse'] or m['pt_l_pandemic']):
            return
        st = e.st
        if not st:
            return
        effects = {k: v for k, v in st.items() if k in DEBUFFS and v[3] is p and v[1] > w.time}
        if not effects:
            return
        r = 140.0 if m['pt_l_pandemic'] else 130.0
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
            pandemic = m['pt_l_pandemic'] and w.rnd.random() < 0.65
            if not pandemic and not (m['pt_corpse'] and 'poison' in effects and m['pt_poison']):
                continue
            mutated = m['pt_l_mutation'] and w.rnd.random() < 0.30
            factor = 0.675 if mutated else 0.5
            if pandemic:
                transmitted = False
                for kind, effect in effects.items():
                    power = effect[0] * factor
                    duration = effect[1] - w.time
                    previous = o.st.get(kind) if o.st else None
                    if previous and previous[1] > w.time and previous[0] >= power:
                        continue
                    # Сила родительского статуса уже учитывает характеристики источника.
                    transmitted |= w.add_status(o, kind, power / p.s['debuff'], duration, p, set=True)
                if not transmitted:
                    continue
                if m['pt_l_rot']:
                    p.c['rot'][o.id] = o
            else:
                _poison(w, p, o, m['pt_poison'] * factor, 3.0)
            w.fx.append(('link', e.x, e.y, o.x, o.y, PT_LINK_MUTATION if mutated else PT_LINK_PANDEMIC))
        w.qgive(2)

    def _on_heal(self, w, p, cx, target, real, over):
        """Хук 'heal': «Избыточное восстановление»."""
        if not p.mods['pt_l_overheal']:
            return
        if over > 0.0 and target is not p and cx is not None and cx.origin == 'syringe':
            gained = w.add_barrier(target, over)
            if gained > 0.0:
                w.fx.append(('pulse', target.x, target.y, 28.0 + min(gained, 28.0), PT_FX_OVERHEAL))

    def _on_lethal(self, w, p, cx, dmg):
        """Хук 'lethal': «Вторая жизнь»."""
        m = p.mods
        if not m['pt_l_second']:
            return False
        c = p.c
        if c['ff_cd'] > 0.0:
            return False
        if not self._has_drug(w, p):
            return False
        c['ff_cd'] = 60.0
        p.hp = p.max_hp * 0.35
        p.inv = 2.0
        w.fx.append(('pulse', p.x, p.y, 82.0, PT_FX_SECOND_LIFE))
        return True

    def _on_revive(self, w, p, cx, target, a, b):
        """Хук 'revive': спасённый союзник получает лечение и усиленные положительные эффекты."""
        if p.ups.get('pt_revive', 0) <= 0 or target is None:
            return
        w.heal_player(target, target.max_hp * 0.15, p)
        self._positive(w, p, target, 1.5)

    def _has_drug(self, w, p):
        """Есть ли активный изученный препарат."""
        st = p.st
        if not st:
            return False
        for kind, _power, _dur in p.c['learned']:
            if kind in st and st[kind][3] is p and st[kind][1] > w.time:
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
            count = self._our_debuffs(w, e, p)
            if count <= 0:
                del rot[eid]          # эффекты истекли — цель больше не под наблюдением
                continue
            mx = getattr(e, 'max_hp', 0.0)
            if mx > 0.0:
                damage = w.hurt_enemy(e, num(mx * 0.005 * count), cx, e.x, e.y)
                if damage > 0.0:
                    w.fx.append(('pulse', e.x, e.y, e.r + 4.0 * count, PT_FX_ROT))

    # ------------------------------------------------------------------ панели
    def card_extra(self, w, p):
        c = p.c
        return (('Изучено препаратов', len(c.get('learned', ()))),
                ('Активаций', c.get('learn_n', 0)),
                ('Прогресс исследования', round(c.get('research', 0.0), 2)),
                ('Сборка', round(c.get('exp_t', 0.0), 1)),
                ('Вторая жизнь', round(max(0.0, c['ff_cd']), 1)))

    def hud(self, w, p):
        c = p.c
        rl = c.get('reload_t', 0.0)
        prog = 1.0 - rl / c['reload'] if rl > 0.0 and c.get('reload', 0.0) > 0.0 else 0.0
        return (c.get('ammo', 0), c.get('mag_max', 0), prog, c.get('research', 0.0))


register_class(Patcher())
