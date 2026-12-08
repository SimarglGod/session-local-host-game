# -*- coding: utf-8 -*-
"""Этап IV — Превозмогание. Семейство fam=3: программирование (C++, C#, ОС, алгоритмы).

Противники:
  * Баг — хаотичное движение;
  * Процесс — циклические атаки и периоды отдыха;
  * Указатель — направленный рывок с предупреждением;
  * Рекурсия — создаёт собственные уменьшенные копии (поколения ограничены);
  * Утечка памяти — постепенно растёт и становится опаснее;
  * Планировщик — усиливает выбранных противников.

Вспомогательные поколения Рекурсии (копии 2-го и 3-го уровня) регистрируются с cost=0:
в волны они не попадают, но считаются частью семейства и не ломают лимит размножения.
"""
from ..defs import ENEMY, EF_BOSS, EF_DEAD, pk
from ..hazards import Z_CIRCLE
from ..util import atan2, cos, sin, sqrt
from .core import enemy

# ------------------------------------------------------------------ виды снарядов
P_BUG = pk('ebug', 6, 'blob', '#9575cd')
P_PROC = pk('eproc', 7, 'square', '#4dd0e1')
P_PTR = pk('eptr', 7, 'tri', '#ffd54f')
P_REC = pk('erec', 6, 'diamond', '#ff8a65')
P_LEAK = pk('eleak', 8, 'drop', '#b388ff')
P_SCHED = pk('esched', 7, 'star', '#ffb74d')

REC_MAX_GEN = 2            # глубина рекурсии снарядов
REC_LOCAL_MAX = 6          # сколько копий рекурсии может жить рядом


# ------------------------------------------------------------------ общие помощники
def rec_shot(w, e, kind, ang, spd, dmg, gen=0, max_gen=REC_MAX_GEN, spread=0.7, n=2, life=1.6):
    """«Рекурсивный» снаряд: в полёте делится на два, пока хватает поколений."""
    w.efire(kind, e.x + cos(ang) * e.r, e.y + sin(ang) * e.r, cos(ang) * spd, sin(ang) * spd, dmg,
            src=e, ctx=e.ctx, life=life,
            d={'tick': _rec_tick(e, kind, gen, max_gen, spread, n), 'gen': gen})


def _rec_tick(e, kind, gen, max_gen, spread, n):
    """Обновление рекурсивного снаряда: на заданном возрасте делится на потомков."""
    def tick(w, p, dt):
        d = p.d
        if d is None or d.get('done') or gen >= max_gen:
            return
        if p.age < 0.7:
            return
        d['done'] = True
        base = atan2(p.vy, p.vx)
        sp = (p.vx * p.vx + p.vy * p.vy) ** 0.5 or 200.0
        for i in range(n):
            a = base + (i - (n - 1) * 0.5) * spread
            w.efire(kind, p.x, p.y, cos(a) * sp * 0.85, sin(a) * sp * 0.85, p.dmg * 0.62,
                    src=e, ctx=p.ctx, life=1.2,
                    d={'tick': _rec_tick(e, kind, gen + 1, max_gen, spread, n), 'gen': gen + 1})
    return tick


# ------------------------------------------------------------------ Баг
def beh_bug(w, e, dt):
    """Хаотичное движение: резкие рывки в случайные стороны, стрельба из ходу."""
    e.t -= dt
    if e.t <= 0.0:
        e.t = w.rnd.uniform(0.22, 0.55)
        a = w.rnd.random() * 6.283
        e.a = cos(a)
        e.b = sin(a)
        e.c = w.rnd.uniform(0.55, 1.75)
    sp = e.spd * e.c
    e.vx += (e.a * sp - e.vx) * 0.3
    e.vy += (e.b * sp - e.vy) * 0.3
    t = e.tgt
    if t is not None and e.cd <= 0.0 and e.los:
        e.cd = w.rnd.uniform(1.3, 2.1)
        base = w.aim_at(e, t)
        for _ in range(2):
            a = base + w.rnd.uniform(-1.0, 1.0)
            w.enemy_shot(e, P_BUG, a, w.rnd.uniform(170.0, 290.0))


# ------------------------------------------------------------------ Процесс
def beh_process(w, e, dt):
    """Цикл работы процесса: фаза атаки (залпы) сменяется фазой отдыха (тишина)."""
    pr = e.def_.params
    e.t -= dt
    if e.t <= 0.0:
        if e.c <= 0.0:                      # начало рабочей фазы
            e.c = 1.0
            e.t = pr.get('atk_t', 2.4)
            e.cd = 0.0
            e.b = 0.0
        else:                              # отдых
            e.c = 0.0
            e.t = pr.get('rest_t', 1.5)
    if e.c > 0.0:
        e.vx *= 0.82
        e.vy *= 0.82
        if e.cd <= 0.0:
            e.cd = pr.get('cd', 0.55)
            e.b += 1.0
            n = int(e.b)
            t = e.tgt
            if n == 1:                     # первый залп — кольцо
                for i in range(10):
                    w.enemy_shot(e, P_PROC, i * 0.6283 + e.ang, 220.0)
            elif n == 2:                   # второй — веер по цели
                if t is not None:
                    a = w.aim_at(e, t)
                    for i in range(-2, 3):
                        w.enemy_shot(e, P_PROC, a + i * 0.15, 300.0)
            else:                          # третий и дальше — расходящееся кольцо
                for i in range(14):
                    w.enemy_shot(e, P_PROC, i * 0.4488 + e.ang + 0.22, 250.0)
    else:
        w.chase(e, e.spd * 0.3)


# ------------------------------------------------------------------ Указатель
def beh_pointer(w, e, dt):
    """Направленный рывок: короткая остановка с предупреждением, затем удар по направлению."""
    pr = e.def_.params
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    if e.t > 0.0:                          # фаза рывка
        e.t -= dt
        sp = e.spd * pr.get('dash_mul', 3.4)
        e.vx = e.a * sp
        e.vy = e.b * sp
        if e.t <= 0.0:
            e.cd = pr.get('rest', 1.9)
            e.vx = e.vy = 0.0
        return
    if e.t < 0.0:                          # предупреждение
        e.t += dt
        e.vx = e.vy = 0.0
        e.tele = 0.12
        if e.t >= 0.0:
            e.t = pr.get('dash_t', 0.42)
            sp = e.spd * pr.get('dash_mul', 3.4)
            e.vx = e.a * sp
            e.vy = e.b * sp
        return
    if e.cd <= 0.0 and e.los:
        dx = t.x - e.x
        dy = t.y - e.y
        d = sqrt(dx * dx + dy * dy) or 1.0
        if d < pr.get('range', 430.0):
            e.a = dx / d
            e.b = dy / d
            e.ang = atan2(dy, dx)
            e.t = -pr.get('tele', 0.55)
            w.fx.append(('warn', e.x, e.y, 54.0, 2))
            return
    w.chase(e, e.spd)


# ------------------------------------------------------------------ Рекурсия
def beh_recursion(w, e, dt):
    """Рекурсия: преследует цель и периодически порождает уменьшенную копию себя."""
    pr = e.def_.params
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    w.chase(e, e.spd)
    e.t -= dt
    if e.cd <= 0.0 and e.los:
        e.cd = pr.get('shot_cd', 2.6)
        base = w.aim_at(e, t)
        rec_shot(w, e, P_REC, base, 220.0, e.dmg * 0.8)
    if e.t <= 0.0:
        e.t = pr.get('cd', 4.5)
        _spawn_copy(w, e, pr.get('child'))


def _spawn_copy(w, e, tid):
    """Порождение копии с ограничением: рядом не может быть больше REC_LOCAL_MAX копий."""
    if tid is None:
        return
    out = w.qtake(2)
    w.enemies_in(e.x, e.y, 430.0, out)
    n = 0
    for o in out:
        if o.type in REC_IDS and not (o.fl & EF_DEAD):
            n += 1
    w.qgive(2)
    if n >= REC_LOCAL_MAX:
        return
    a = w.rnd.random() * 6.283
    x = e.x + cos(a) * (e.r + 18.0)
    y = e.y + sin(a) * (e.r + 18.0)
    pos = w.nav.nearest_free(x, y, 8.0)
    if pos is None:
        return
    w.spawn_enemy(tid, pos[0], pos[1], e.ctx, hp_mul=0.55, scale=0.68)


# ------------------------------------------------------------------ Утечка памяти
def beh_leak(w, e, dt):
    """Утечка памяти: растёт, ускоряется и оставляет за собой лужи урона."""
    pr = e.def_.params
    e.t -= dt
    if e.t <= 0.0:
        e.t = pr.get('grow_t', 3.0)
        rmax = pr.get('r_max', 34.0)
        d = e.d
        if e.r < rmax:
            e.r = min(rmax, e.r + pr.get('grow', 1.5))
            gain = pr.get('hp_gain', 4.0)
            e.max_hp = min(d['hp0'] * 2.5, e.max_hp + gain)
            e.hp = min(e.max_hp, e.hp + gain)
        e.dmg = min(d['dmg0'] * 2.5, e.dmg + pr.get('dmg_gain', 1.4))
        e.spd = min(pr.get('spd_max', 118.0), e.spd + pr.get('spd_gain', 3.5))
        if e.c < pr.get('puddles', 6):
            e.c += 1.0
            w.zone(Z_CIRCLE, e.x, e.y, e.r + 24.0, 0.95, e.dmg * 0.7, ENEMY, src=e.ctx, kind=1)
    w.chase(e, e.spd)


# ------------------------------------------------------------------ Планировщик
def beh_sched(w, e, dt):
    """Планировщик: держится в стороне и усиливает выбранных противников."""
    pr = e.def_.params
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        d = sqrt(dx * dx + dy * dy) or 1.0
        if d < pr.get('keep', 420.0):
            e.vx += (-dx / d * e.spd - e.vx) * 0.3
            e.vy += (-dy / d * e.spd - e.vy) * 0.3
        else:
            e.vx = e.vy = 0.0
    else:
        e.vx = e.vy = 0.0
    e.t -= dt
    if e.t <= 0.0:
        e.t = 0.4
        _sched_maintain(w, e)
    if e.cd <= 0.0:
        e.cd = pr.get('cd', 2.2)
        _sched_pick(w, e)


def _sched_pick(w, e):
    """Выбирает несколько противников рядом и усиливает именно их."""
    pr = e.def_.params
    out = w.qtake(2)
    w.enemies_in(e.x, e.y, pr.get('rad', 340.0), out)
    cand = []
    for o in out:
        if o is e or (o.fl & EF_BOSS) or (o.fl & EF_DEAD):
            continue
        cand.append(o)
    w.qgive(2)
    if not cand:
        return
    n = min(pr.get('n', 3), len(cand))
    for _ in range(n):
        o = cand[w.rnd.randrange(len(cand))]
        _sched_buff(w, e, o)
    w.fx.append(('pulse', e.x, e.y, pr.get('rad', 340.0), 0))


def _sched_buff(w, e, o):
    """Усиление выбранного противника: урон и скорость (+35% / +25%) на 5 с.

    Статусы 'dmg_up'/'speed_up' помечают усиление, а реальный эффект задаётся прямо:
    ядро не применяет эти статусы к характеристикам противников.
    """
    pr = e.def_.params
    dur = pr.get('dur', 5.0)
    power = pr.get('power', 0.35)
    w.add_status(o, 'dmg_up', power, dur, None, set=True)
    w.add_status(o, 'speed_up', pr.get('spd_mul', 0.25), dur, None, set=True)
    d = o.d
    if d is None:
        d = o.d = {}
    base = d.get('sched_base')
    if base is None:
        base = d['sched_base'] = (o.dmg, o.spd)
    o.dmg = base[0] * (1.0 + power)
    o.spd = base[1] * (1.0 + pr.get('spd_mul', 0.25))
    d['sched_until'] = w.time + dur
    buffed = e.d.get('buffed')
    if buffed is None:
        buffed = e.d['buffed'] = {}
    buffed[o.id] = o


def _sched_maintain(w, e):
    """Снимает усиление с тех, у кого оно истекло."""
    buffed = e.d.get('buffed')
    if not buffed:
        return
    now = w.time
    for oid in list(buffed.keys()):
        o = buffed[oid]
        if o.fl & EF_DEAD:
            del buffed[oid]
            continue
        d = o.d
        if d is None or d.get('sched_until', 0.0) <= now:
            _sched_restore(o)
            del buffed[oid]


def _sched_restore(o):
    d = o.d
    if d is None:
        return
    base = d.get('sched_base')
    if base is not None:
        o.dmg = base[0]
        o.spd = base[1]
        del d['sched_base']
    if o.st:
        o.st.pop('dmg_up', None)
        o.st.pop('speed_up', None)


def _sched_on_death(w, e, ctx):
    """Планировщик погиб — усиления снимаются."""
    buffed = e.d.get('buffed') if e.d else None
    if not buffed:
        return
    for o in buffed.values():
        if not (o.fl & EF_DEAD):
            _sched_restore(o)
    buffed.clear()


# ------------------------------------------------------------------ регистрация
def _init_recursion(w, e):
    """Состояние копии: таймер порождения и запас урона."""
    d = e.d = {}
    d['gen'] = 0
    e.t = e.def_.params.get('cd', 4.5) * 0.7


def _init_leak(w, e):
    """Утечка: первый рост — не сразу, чтобы противник был виден до увеличения."""
    e.d = {'dmg0': e.dmg, 'hp0': e.max_hp}
    e.t = e.def_.params.get('grow_t', 3.0) * 0.5


def _init_sched(w, e):
    """Планировщик: список усиленных противников."""
    e.d = {'buffed': {}}


# Рекурсия: сначала вложенные поколения (ссылаются на следующие), затем основной тип.
REC3 = enemy('recursion3', 'Рекурсия (глубокая копия)', 3, 12.0, 132.0, 7.0, 4.0, beh_recursion,
             cost=0.0, prog=0.0, cur=0, role='swarm', cd=6.0, shot_cd=4.0, child=None,
             init=_init_recursion)
REC2 = enemy('recursion2', 'Рекурсия (копия)', 3, 22.0, 118.0, 10.0, 6.0, beh_recursion,
             cost=0.0, prog=0.0, cur=0, role='swarm', cd=5.0, shot_cd=3.2, child=REC3.id,
             init=_init_recursion)
RECURSE = enemy('recursion', 'Рекурсия', 3, 40.0, 100.0, 15.0, 9.0, beh_recursion,
                cost=2.3, prog=2.1, cur=2, role='special', cd=4.5, shot_cd=2.6, child=REC2.id,
                init=_init_recursion)
REC_IDS = frozenset((RECURSE.id, REC2.id, REC3.id))

BUG = enemy('bug', 'Баг', 3, 26.0, 150.0, 11.0, 8.0, beh_bug,
            cost=1.0, prog=1.0, cur=1, role='swarm')
PROCESS = enemy('process', 'Процесс', 3, 34.0, 108.0, 14.0, 9.0, beh_process,
                cost=1.8, prog=1.7, cur=2, role='ranged', atk_t=2.4, rest_t=1.5, cd=0.55)
POINTER = enemy('pointer', 'Указатель', 3, 30.0, 118.0, 12.0, 14.0, beh_pointer,
                cost=1.9, prog=1.8, cur=2, role='siege',
                range=430.0, tele=0.55, dash_t=0.42, dash_mul=3.4, rest=1.9)
LEAK = enemy('memleak', 'Утечка памяти', 3, 55.0, 72.0, 16.0, 12.0, beh_leak,
             cost=2.7, prog=2.6, cur=3, role='elite', init=_init_leak,
             grow_t=3.0, grow=1.5, r_max=34.0, hp_gain=4.0, dmg_gain=1.4, spd_gain=3.5,
             spd_max=118.0, puddles=6)
SCHED = enemy('scheduler', 'Планировщик', 3, 45.0, 96.0, 15.0, 8.0, beh_sched,
              cost=2.4, prog=2.2, cur=3, role='support', init=_init_sched,
              keep=420.0, cd=3.0, rad=300.0, n=2, power=0.35, dur=5.0, spd_mul=0.25,
              on_death=_sched_on_death)
