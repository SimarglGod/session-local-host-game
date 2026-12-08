# -*- coding: utf-8 -*-
"""Этап VIII — Адская пытка. Семейство fam=7: цифровая обработка сигналов.

Противники:
  * Импульс — короткие залпы: несколько выстрелов подряд с короткой паузой;
  * Гармоника — снаряды летят по синусоидальным траекториям;
  * Фильтр — поглощает и ослабляет снаряды игроков в радиусе;
  * Усилитель — усиливает соседних противников (урон и скорострельность);
  * Белый шум — хаотичный обстрел по случайным направлениям;
  * Фазовый фантом — чередует видимое и невидимое состояние;
  * Ретранслятор — повторяет вражеские атаки: переиздаёт снаряды союзников;
  * Спектральный паразит — прикрепляется к противнику и ослабляет его;
  * Администратор — создаёт защитные модули;
  * Наблюдатель — накапливает внимание к игроку и обрушивает на него удар.

Вспомогательные типы (защитный модуль и модуль обработки сигналов) зарегистрированы
с cost = 0: в волны они не попадают, их создают Администратор и преподаватель.
"""
import math

from ..defs import EF_BOSS, EF_DEAD, EF_GHOST, EF_NOCONTACT, ENEMY, pk
from ..hazards import Z_CIRCLE
from ..util import atan2, cos, sin, sqrt
from .core import enemy

# ------------------------------------------------------------------ виды снарядов
P_IMP = pk('eimp', 7, 'circle', '#ffd24a')
P_HARM = pk('eharm', 7, 'glow', '#7df9ff')
P_NOISE = pk('enoise', 7, 'square', '#cfd8dc')
P_PHASE = pk('ephase', 8, 'ring', '#c77dff')
P_RELAY = pk('erelay', 7, 'diamond', '#9be7ff')
P_OBS = pk('eobs', 8, 'glyph', '#e0a458', ch='Ω')


# ------------------------------------------------------------------ общие помощники
def _state(e):
    """Личное состояние противника (создаётся один раз за жизнь)."""
    if e.d is None:
        e.d = {}
    return e.d


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _nearest_player(w, e):
    """Ближайший живой игрок."""
    best = None
    bd = 1e18
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        d2 = (p.x - e.x) ** 2 + (p.y - e.y) ** 2
        if d2 < bd:
            bd = d2
            best = p
    return best


def _nearest_ally(w, e, r, skip_boss=True):
    """Ближайший чужой противник (для паразита, усилителя, узлов графа)."""
    out = []
    w.enemies_in(e.x, e.y, r, out)
    best = None
    bd = 1e18
    for o in out:
        if o is e or (o.fl & EF_DEAD):
            continue
        if skip_boss and (o.fl & EF_BOSS):
            continue
        d2 = (o.x - e.x) ** 2 + (o.y - e.y) ** 2
        if d2 < bd:
            bd = d2
            best = o
    return best


def _keep_dist(w, e, t, keep, near=90.0):
    """Держит дистанцию до цели (если близко — отходит, если далеко — подходит)."""
    dx = t.x - e.x
    dy = t.y - e.y
    d = sqrt(dx * dx + dy * dy) or 1.0
    if d < keep - near:
        e.vx += (-dx / d * e.spd - e.vx) * 0.3
        e.vy += (-dy / d * e.spd - e.vy) * 0.3
    elif d > keep + near or not e.los:
        w.chase(e, e.spd)
    else:
        e.vx *= 0.9
        e.vy *= 0.9


# ------------------------------------------------------------------ Импульс
def beh_impulse(w, e, dt):
    """Импульс: держится на средней дистанции и стреляет короткими залпами."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_dist(w, e, t, pr['keep'], 70.0)
    d['t'] = d.get('t', 0.0) - dt
    if d['t'] > 0.0:
        return
    n = d.get('nb', 0)
    if n < pr['n']:
        d['nb'] = n + 1
        d['t'] = pr['gap']
        base = w.aim_at(e, t)
        w.enemy_shot(e, P_IMP, base + w.rnd.uniform(-0.05, 0.05), pr['pspd'],
                     dmg=e.dmg * 0.5, life=2.6)
    else:
        d['nb'] = 0
        d['t'] = pr['cycle']


# ------------------------------------------------------------------ Гармоника
def _sine_tick(amp, freq):
    """Смещение снаряда поперёк направления полёта по синусоиде."""
    def tick(w, p, dt):
        d = p.d
        if d is None:
            return
        off = math.sin(p.age * freq * 6.283) * amp
        prev = d.get('off', 0.0)
        d['off'] = off
        if prev == off:
            return
        sp = (p.vx * p.vx + p.vy * p.vy) ** 0.5 or 1.0
        nx = -p.vy / sp
        ny = p.vx / sp
        p.x += nx * (off - prev)
        p.y += ny * (off - prev)
    return tick


def beh_harmonic(w, e, dt):
    """Гармоника: залпы, чьи снаряды летят по синусоиде; угол залпа тоже колеблется."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_dist(w, e, t, pr['keep'], 80.0)
    if e.cd > 0.0 or not e.los:
        return
    e.cd = pr['cd']
    d['ph'] = d.get('ph', 0.0) + pr['phase']
    base = w.aim_at(e, t) + math.sin(d['ph']) * pr['amp']
    for i in range(pr['n']):
        a = base + (i - (pr['n'] - 1) * 0.5) * pr['spread']
        w.enemy_shot(e, P_HARM, a, pr['pspd'], dmg=e.dmg * 0.55, life=3.0,
                     d={'tick': _sine_tick(pr['amp_w'], pr['freq'])})
    e.ang = base


# ------------------------------------------------------------------ Фильтр
def _filter_fn(w, a):
    """Фильтр: слабит союзные снаряды в радиусе и частично поглощает их."""
    r2 = a.r * a.r
    weaken = a.power or 0.5
    limit = a.d.get('absorb', 2) if a.d else 2
    lst = w.pb
    i = len(lst) - 1
    eaten = 0
    while i >= 0:
        p = lst[i]
        dx = p.x - a.x
        dy = p.y - a.y
        if dx * dx + dy * dy < r2:
            pd = p.d
            if pd is None:
                pd = p.d = {}
            pd['wm'] = weaken
            if eaten < limit:
                w._despawn_pb(i, 3)          # снаряд поглощён фильтром
                eaten += 1
                i -= 1
                continue
        i -= 1


def beh_filter(w, e, dt):
    """Фильтр: держится в стороне и глушит союзные снаряды вокруг себя."""
    pr = e.def_.params
    d = _state(e)
    if d.get('area') is None:
        d['area'] = w.area('dspfilter', e.x, e.y, pr['rad'], 3600.0, pr['iv'], ENEMY,
                           _filter_fn, power=pr['weaken'], follow=e, src=e.ctx,
                           d={'absorb': pr['absorb']})
        _warn(w, e.x, e.y, pr['rad'], 3)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    _keep_dist(w, e, t, pr['keep'], 90.0)


# ------------------------------------------------------------------ Усилитель
def beh_amplifier(w, e, dt):
    """Усилитель: стоит рядом со своими и усиливает их; усиление держится, пока он жив."""
    pr = e.def_.params
    d = _state(e)
    buffed = d.get('buffed')
    if buffed is None:
        buffed = d['buffed'] = {}
    now = w.time
    # снимаем усиление с тех, кто вышел из-под него или погиб
    for oid in list(buffed.keys()):
        o = buffed[oid]
        od = o.d or {}
        base = od.get('amp_base')
        expired = od.get('amp_until', 0.0) <= now
        if (o.fl & EF_DEAD) or base is None or expired:
            if base is not None and not (o.fl & EF_DEAD):
                o.dmg = base[0]
                o.spd = base[1]
                od.pop('amp_base', None)
                od.pop('amp_until', None)
                w.clear_status(o, 'rate_up')
            del buffed[oid]
    # держимся рядом со своими
    mate = _nearest_ally(w, e, 700.0)
    if mate is not None:
        dx = mate.x - e.x
        dy = mate.y - e.y
        d2 = dx * dx + dy * dy
        if d2 > pr['mate_keep'] ** 2:
            w.move_to(e, mate.x, mate.y, e.spd)
        else:
            e.vx *= 0.85
            e.vy *= 0.85
    elif e.tgt is not None:
        _keep_dist(w, e, e.tgt, pr['keep'], 120.0)
    if e.cd > 0.0:
        return
    e.cd = pr['cd']
    out = []
    w.enemies_in(e.x, e.y, pr['rad'], out)
    n = 0
    for o in out:
        if o is e or (o.fl & EF_DEAD) or (o.fl & EF_BOSS):
            continue
        od = o.d
        if od is None:
            od = o.d = {}
        base = od.get('amp_base')
        if base is None:
            base = od['amp_base'] = (o.dmg, o.spd)
        o.dmg = base[0] * (1.0 + pr['power'])
        o.spd = base[1] * (1.0 + pr['spd_mul'])
        od['amp_until'] = now + pr['dur']
        w.add_status(o, 'rate_up', pr['rate'], pr['dur'], None, set=True)
        buffed[o.id] = o
        n += 1
    if n:
        w.fx.append(('pulse', e.x, e.y, pr['rad'], 0))


def _amp_death(w, e, ctx):
    """Усилитель погиб — усиление соседей снимается."""
    d = e.d
    if not d:
        return
    buffed = d.get('buffed')
    if not buffed:
        return
    for o in list(buffed.values()):
        od = o.d or {}
        base = od.get('amp_base')
        if base is not None and not (o.fl & EF_DEAD):
            o.dmg = base[0]
            o.spd = base[1]
            od.pop('amp_base', None)
            od.pop('amp_until', None)
            w.clear_status(o, 'rate_up')
    buffed.clear()


# ------------------------------------------------------------------ Белый шум
def beh_noise(w, e, dt):
    """Белый шум: хаотичное движение и случайный обстрел во все стороны."""
    pr = e.def_.params
    e.t -= dt
    if e.t <= 0.0:
        e.t = w.rnd.uniform(pr['turn_t'], pr['turn_t'] * 1.9)
        a = w.rnd.random() * 6.283
        e.a = cos(a)
        e.b = sin(a)
        e.c = w.rnd.uniform(0.5, 1.35)
    sp = e.spd * e.c
    e.vx += (e.a * sp - e.vx) * 0.35
    e.vy += (e.b * sp - e.vy) * 0.35
    if e.cd > 0.0:
        return
    e.cd = pr['cd'] * w.rnd.uniform(0.8, 1.25)
    n = pr['n']
    base = w.rnd.random() * 6.283
    for i in range(n):
        a = base + i * 6.283 / n + w.rnd.uniform(-pr['spread'], pr['spread'])
        w.enemy_shot(e, P_NOISE, a, w.rnd.uniform(pr['pspd'] * 0.7, pr['pspd'] * 1.3),
                     dmg=e.dmg * w.rnd.uniform(0.5, 0.9), life=3.0)


# ------------------------------------------------------------------ Фазовый фантом
def beh_phase(w, e, dt):
    """Фазовый фантом: чередует видимое (обычное) и невидимое (призрачное) состояние."""
    pr = e.def_.params
    d = _state(e)
    e.t -= dt
    if e.t <= 0.0:
        e.t = pr['period']
        ghost = not d.get('ghost')
        d['ghost'] = ghost
        if ghost:
            e.fl |= EF_GHOST | EF_NOCONTACT
            w.add_status(e, 'resist', pr['resist'], pr['period'] * 1.2, None, set=True)
            e.dmg = d['dmg0'] * pr['dmg_mul']
            e.spd = d['spd0'] * pr['spd_mul']
            _warn(w, e.x, e.y, e.r * 2.4, 1)
        else:
            e.fl &= ~(EF_GHOST | EF_NOCONTACT)
            w.clear_status(e, 'resist')
            e.dmg = d['dmg0']
            e.spd = d['spd0']
            w.fx.append(('pulse', e.x, e.y, e.r * 2.4, 0))
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    if d.get('ghost'):
        w.chase(e, e.spd)                    # призрак идёт напрямую, сквозь стены
        return
    _keep_dist(w, e, t, pr['keep'], 70.0)
    if e.cd <= 0.0 and e.los:
        e.cd = pr['cd']
        a = w.aim_at(e, t)
        for i in range(3):
            w.enemy_shot(e, P_PHASE, a + (i - 1) * 0.18, pr['pspd'], dmg=e.dmg * 0.6, life=2.6)


# ------------------------------------------------------------------ Ретранслятор
def beh_relay(w, e, dt):
    """Ретранслятор: переиздаёт вражеские снаряды, пролетающие рядом с ним."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is not None:
        _keep_dist(w, e, t, pr['keep'], 80.0)
    d['t'] = d.get('t', 0.0) - dt
    if d['t'] > 0.0:
        return
    d['t'] = pr['iv']
    _relay_copy(w, e)


def _relay_copy(w, e):
    """Копирует ближайшие вражеские снаряды с поворотом — «повтор атаки»."""
    pr = e.def_.params
    r2 = pr['rad'] * pr['rad']
    eb = w.eb
    n = len(eb)
    step = 1 if n < 300 else n // 300
    made = 0
    for i in range(0, n, step):
        b = eb[i]
        dx = b.x - e.x
        dy = b.y - e.y
        if dx * dx + dy * dy >= r2:
            continue
        ang = atan2(b.vy, b.vx)
        sp = sqrt(b.vx * b.vx + b.vy * b.vy) or 240.0
        a2 = ang + pr['turn'] * (1.0 if (b.id & 1) else -1.0)
        w.efire(b.kind, b.x, b.y, cos(a2) * sp * pr['mul'], sin(a2) * sp * pr['mul'],
                b.dmg * pr['dmg_mul'], src=e, ctx=e.ctx, r=b.r, life=b.life * 0.8)
        made += 1
        if made >= pr['n']:
            break
    if made:
        w.fx.append(('pulse', e.x, e.y, pr['rad'], 0))


# ------------------------------------------------------------------ Спектральный паразит
def beh_parasite(w, e, dt):
    """Спектральный паразит: прикрепляется к соседнему противнику и тянет его силы."""
    pr = e.def_.params
    d = _state(e)
    host = d.get('host')
    if host is not None and (host.fl & EF_DEAD):
        host = None
        d['host'] = None
    if host is not None:
        # сидит на хозяине: следует за ним, тянет силы и ослабляет его
        e.fl |= EF_NOCONTACT
        d['t'] = d.get('t', 0.0) - dt
        dx = host.x - e.x
        dy = host.y - e.y
        if dx * dx + dy * dy > 36.0:
            w.move_to(e, host.x, host.y, e.spd)
        else:
            e.vx *= 0.8
            e.vy *= 0.8
        if d['t'] <= 0.0:
            d['t'] = pr['feed_cd']
            drain = max(pr['drain'], host.max_hp * pr['drain_share'])
            w.hurt_enemy(host, drain, e.ctx, host.x, host.y)
            w.add_status(host, 'weak', pr['weaken'], pr['weaken_dur'], None, set=True)
            e.hp = min(e.max_hp, e.hp + drain * 0.6)
        return
    e.fl &= ~EF_NOCONTACT
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        dist = sqrt(dx * dx + dy * dy) or 1.0
        if dist > pr['keep']:
            w.chase(e, e.spd)
        else:
            e.vx += (-dx / dist * e.spd - e.vx) * 0.3
            e.vy += (-dy / dist * e.spd - e.vy) * 0.3
    host = _nearest_ally(w, e, pr['attach_r'])
    if host is not None:
        d['host'] = host
        d['t'] = pr['feed_cd']
        w.fx.append(('pulse', e.x, e.y, e.r * 2.6, 0))
        return
    if e.cd <= 0.0 and e.los and t is not None:
        e.cd = pr['cd']
        a = w.aim_at(e, t)
        w.enemy_shot(e, P_PHASE, a, pr['pspd'], dmg=e.dmg * 0.6, life=2.4)


def _parasite_death(w, e, ctx):
    """Паразит погиб — хозяин больше не ослаблен."""
    d = e.d
    if not d:
        return
    host = d.get('host')
    if host is not None and not (host.fl & EF_DEAD):
        w.clear_status(host, 'weak')
        host.dmg = host.dmg0


# ------------------------------------------------------------------ Администратор
def beh_admin(w, e, dt):
    """Администратор: держится в стороне и ставит защитные модули."""
    pr = e.def_.params
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        dist = sqrt(dx * dx + dy * dy) or 1.0
        if dist < pr['keep']:
            e.vx += (-dx / dist * e.spd - e.vx) * 0.3
            e.vy += (-dy / dist * e.spd - e.vy) * 0.3
        else:
            e.vx = e.vy = 0.0
    if e.cd > 0.0:
        return
    e.cd = pr['cd']
    if _module_count(w, e, pr['mod_r']) >= pr['max_mod']:
        return
    a = w.rnd.random() * 6.283
    x = e.x + cos(a) * 140.0
    y = e.y + sin(a) * 140.0
    pos = w.nav.nearest_free(x, y, 14.0)
    if pos is None:
        return
    m = w.spawn_enemy(MODULE.id, pos[0], pos[1], e.ctx)
    if m.d is None:
        m.d = {}
    m.d['own'] = e
    _warn(w, pos[0], pos[1], 62.0, 1)


def _module_count(w, e, r):
    """Сколько защитных модулей уже работает рядом."""
    out = []
    w.enemies_in(e.x, e.y, r, out)
    n = 0
    for o in out:
        if o.fl & EF_DEAD:
            continue
        if o.type == MODULE.id:
            n += 1
    return n


# ------------------------------------------------------------------ Наблюдатель
def beh_observer(w, e, dt):
    """Наблюдатель: копит внимание к игроку и обрушивает на него точечный удар."""
    pr = e.def_.params
    d = _state(e)
    p = _nearest_player(w, e)
    att = d.get('att', 0.0)
    if p is not None:
        dx = p.x - e.x
        dy = p.y - e.y
        dist = sqrt(dx * dx + dy * dy) or 1.0
        seen = e.los and dist < pr['see']
        if seen:
            att += dt / pr['att_t']
        else:
            att -= dt / pr['att_t'] * 0.4
        att = min(1.0, max(0.0, att))
        d['att'] = att
        if dist < pr['keep'] - 70.0:
            e.vx += (-dx / dist * e.spd - e.vx) * 0.3
            e.vy += (-dy / dist * e.spd - e.vy) * 0.3
        elif dist > pr['keep'] + 150.0 or not e.los:
            w.chase(e, e.spd)
        else:
            e.vx *= 0.9
            e.vy *= 0.9
    d['cool'] = d.get('cool', 0.0) - dt
    d['tick'] = d.get('tick', 0.0) - dt
    if d['tick'] <= 0.0:
        d['tick'] = 0.5
        if p is not None:
            _warn(w, e.x, e.y, 40.0 + att * 150.0, 1)
    if att >= 1.0 and d['cool'] <= 0.0:
        _observer_strike(w, e, p)
        d['att'] = 0.45
        d['cool'] = pr['strike_cd']


def _observer_strike(w, e, p):
    """Внимание приковано: луч в игрока, веер и зона в точке, где он окажется."""
    pr = e.def_.params
    if p is None:
        return
    a = atan2(p.y - e.y, p.x - e.x)
    w.beam(ENEMY, e.x, e.y, p.x, p.y, 26.0, e.dmg * 0.85, e.ctx, kind=2, life=0.6, iv=0.15, src=e)
    for i in range(5):
        w.enemy_shot(e, P_OBS, a + (i - 2) * 0.16, pr['pspd'], dmg=e.dmg * 0.5, life=2.6)
    x = p.x + p.vx * 0.4
    y = p.y + p.vy * 0.4
    w.zone(Z_CIRCLE, x, y, 105.0, 1.0, e.dmg * 0.8, ENEMY, src=e.ctx, kind=1)
    _warn(w, x, y, 105.0, 2)
    w.fx.append(('text', p.x, p.y - 44.0, 'ВНИМАНИЕ', 1))


# ------------------------------------------------------------------ Защитный модуль
def beh_module(w, e, dt):
    """Защитный модуль: идёт за своим хозяином и даёт щиты соседним противникам."""
    pr = e.def_.params
    d = e.d
    if d is None:
        d = e.d = {}
    life = d.get('life', pr.get('life', 14.0)) - dt
    d['life'] = life
    if life <= 0.0:
        w.kill_enemy(e, None)
        return
    own = d.get('own')
    if own is not None and not (own.fl & EF_DEAD):
        dx = own.x - e.x
        dy = own.y - e.y
        if dx * dx + dy * dy > 4900.0:
            w.move_to(e, own.x, own.y, e.spd)
        else:
            e.vx *= 0.85
            e.vy *= 0.85
    else:
        e.vx = e.vy = 0.0
    out = []
    w.enemies_in(e.x, e.y, pr['rad'], out)
    for o in out:
        if o is e or (o.fl & EF_DEAD):
            continue
        boss = o.fl & EF_BOSS
        cap = pr['boss_cap'] if boss else pr['cap']
        rate = pr['boss_rate'] if boss else pr['rate']
        if o.shield < cap:
            o.shield = min(cap, o.shield + rate * dt)


# ------------------------------------------------------------------ Модуль обработки сигналов
def beh_signal(w, e, dt):
    """Модуль обработки сигналов: стоит на месте и медленно расстреливает сигналами."""
    pr = e.def_.params
    d = e.d
    if d is None:
        d = e.d = {}
    life = d.get('life', pr.get('life', 14.0)) - dt
    d['life'] = life
    if life <= 0.0:
        w.kill_enemy(e, None)
        return
    e.vx = e.vy = 0.0
    if e.cd > 0.0:
        return
    e.cd = pr['cd']
    off = w.rnd.random() * 6.283
    for i in range(pr['n']):
        w.enemy_shot(e, P_IMP, off + i * 6.283 / pr['n'], pr['pspd'], dmg=e.dmg * 0.5, life=3.0)


# ------------------------------------------------------------------ инициализация
def _init_phase(w, e):
    """Фантом: запоминаем исходные характеристики для смены состояний."""
    e.d = {'ghost': False, 'dmg0': e.dmg, 'spd0': e.spd}
    e.t = e.def_.params.get('period', 2.6) * 0.5


# ------------------------------------------------------------------ регистрация
MODULE = enemy('dspmodule', 'Защитный модуль', 7, 44.0, 120.0, 14.0, 6.0, beh_module,
               cost=0.0, prog=0.0, cur=0, role='support',
               rad=240.0, cap=60.0, rate=16.0, boss_cap=300.0, boss_rate=26.0, life=14.0)
SIGNAL = enemy('dspsignal', 'Модуль обработки сигналов', 7, 40.0, 0.0, 14.0, 9.0, beh_signal,
               cost=0.0, prog=0.0, cur=0, role='siege',
               cd=1.8, n=8, pspd=210.0, life=14.0)

IMPULSE = enemy('impulse', 'Импульс', 7, 30.0, 165.0, 11.0, 9.0, beh_impulse,
                cost=1.2, prog=1.1, cur=1, role='swarm',
                keep=320.0, n=3, gap=0.11, cycle=1.5, pspd=330.0)
HARMONIC = enemy('harmonic', 'Гармоника', 7, 42.0, 100.0, 14.0, 10.0, beh_harmonic,
                 cost=2.0, prog=1.9, cur=2, role='ranged',
                 cd=1.9, n=4, spread=0.16, pspd=250.0, amp=0.6, phase=0.7,
                 amp_w=26.0, freq=0.55, keep=340.0)
FILTER = enemy('filter', 'Фильтр', 7, 58.0, 86.0, 16.0, 8.0, beh_filter,
               cost=2.1, prog=2.0, cur=2, role='support',
               rad=165.0, iv=0.25, weaken=0.6, absorb=1, keep=380.0)
AMPLIFIER = enemy('amplifier', 'Усилитель', 7, 62.0, 94.0, 15.0, 9.0, beh_amplifier,
                  cost=2.3, prog=2.2, cur=2, role='support', on_death=_amp_death,
                  cd=2.2, rad=300.0, power=0.35, spd_mul=0.15, rate=0.3, dur=4.5,
                  mate_keep=260.0, keep=420.0)
NOISE = enemy('whitenoise', 'Белый шум', 7, 46.0, 118.0, 14.0, 12.0, beh_noise,
              cost=2.2, prog=2.1, cur=2, role='ranged',
              cd=1.25, n=6, spread=0.9, pspd=280.0, turn_t=0.45)
PHANTOM = enemy('phantom', 'Фазовый фантом', 7, 34.0, 152.0, 12.0, 11.0, beh_phase,
                cost=1.7, prog=1.6, cur=2, role='swarm', init=_init_phase,
                period=2.6, resist=0.3, dmg_mul=0.7, spd_mul=1.3, cd=1.8, pspd=300.0, keep=260.0)
RELAY = enemy('relay', 'Ретранслятор', 7, 52.0, 96.0, 15.0, 11.0, beh_relay,
              cost=2.4, prog=2.3, cur=3, role='special',
              iv=0.45, rad=230.0, n=2, turn=0.9, mul=1.05, dmg_mul=0.8, keep=340.0)
PARASITE = enemy('parasite', 'Спектральный паразит', 7, 38.0, 138.0, 12.0, 8.0, beh_parasite,
                 cost=1.9, prog=1.8, cur=2, role='special', on_death=_parasite_death,
                 attach_r=330.0, keep=300.0, drain=4.0, drain_share=0.015, feed_cd=1.0,
                 weaken=0.25, weaken_dur=3.0, cd=2.0, pspd=270.0)
ADMIN = enemy('admin', 'Администратор', 7, 92.0, 74.0, 21.0, 10.0, beh_admin,
              cost=2.9, prog=2.8, cur=3, role='support',
              cd=4.5, mod_r=420.0, max_mod=3, keep=460.0)
OBSERVER = enemy('observer', 'Наблюдатель', 7, 70.0, 88.0, 17.0, 13.0, beh_observer,
                 cost=2.6, prog=2.5, cur=3, role='ranged',
                 att_t=6.0, see=560.0, keep=380.0, strike_cd=4.0, pspd=300.0)
