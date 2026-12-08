# -*- coding: utf-8 -*-
"""Этап III — Раздражение. Преподаватель: Надоеда (информационные системы и автоматизация).

Противники семейства:
  * Древний компьютер — долго заряжается, затем бьёт мощным залпом (с телеграфом).
  * Безумный курсор — быстрый направленный рывок с предупреждением.
  * Блок Ramus — прокладывает опасные связи между блоками.
  * Системная ошибка — временно подавляет способности игроков (зона с телеграфом).
  * Техническое задание — прикрепляется к разработчику и бьёт его периодически.
  * Модуль TRACE MODE 6 — ставит вражеские автоматические установки.

Вспомогательные типы (дубль блока Ramus и установка TRACE MODE) имеют cost = 0.
"""
from ..defs import E_BOLT_E, E_PACKET, EF_DEAD, ENEMY, pk
from ..hazards import Z_CIRCLE, link_danger
from ..util import atan2, cos, sin, sqrt
from .core import enemy

# виды снарядов для автоматики
E_LOGO = pk('elogix', 8, 'square', '#7df9ff')


def _state(e):
    """Личное состояние противника (создаётся один раз за жизнь)."""
    if e.d is None:
        e.d = {}
    return e.d


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


# ---------------------------------------------------------------- Древний компьютер
def _anc_salvo(w, e):
    """Мощный залп: два кольца крупных пакетов."""
    for k, (n, spd) in enumerate(((8, 205.0), (9, 285.0))):
        off = w.rnd.random() * 6.283 + k * 0.35
        for i in range(n):
            a = off + i * 6.283 / n
            w.efire(E_BOLT_E, e.x + cos(a) * e.r, e.y + sin(a) * e.r, cos(a) * spd, sin(a) * spd,
                    e.dmg * 0.8, src=e, ctx=e.ctx, life=3.0)


def _anc_start(w, e):
    """Начало зарядки: зона-предпрепреждение, в момент удара — залп."""
    pr = e.def_.params
    t = e.tgt
    if t is not None:
        x = t.x + getattr(t, 'vx', 0.0) * 0.3
        y = t.y + getattr(t, 'vy', 0.0) * 0.3
    else:
        x, y = e.x, e.y
    w.zone(Z_CIRCLE, x, y, pr['rad'], pr['charge_t'], e.dmg * 1.0, ENEMY, src=e.ctx, kind=2,
           d={'post': lambda w2, z: _anc_salvo(w2, e)})
    _warn(w, x, y, pr['rad'])
    _warn(w, e.x, e.y, e.r * 3.0, 1)


def beh_anc(w, e, dt):
    """Древний компьютер: едет медленно, долго «думает» и стреляет залпом."""
    pr = e.def_.params
    d = _state(e)
    if d.get('chg'):
        e.vx = e.vy = 0.0
        e.tele = 0.05
        d['chgt'] = d.get('chgt', 0.0) + dt
        if int(d['chgt'] * 3.0) != d.get('chw', 0):
            d['chw'] = int(d['chgt'] * 3.0)
            _warn(w, e.x, e.y, e.r * 3.2, 1)
        if d['chgt'] >= pr['charge_t']:
            d['chg'] = False
            d['chgt'] = 0.0
        return
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] <= 0.0 and e.tgt is not None and e.los:
        d['cd'] = pr['cd']
        d['chg'] = True
        d['chgt'] = 0.0
        d['chw'] = 0
        _anc_start(w, e)


# ---------------------------------------------------------------- Безумный курсор
def beh_cursor(w, e, dt):
    """Безумный курсор: подскакивает и делает быстрый направленный рывок."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    phase = d.get('ph', 0)
    if phase == 1:                                   # рывок
        e.vx = d['ux'] * pr['dash_spd']
        e.vy = d['uy'] * pr['dash_spd']
        d['dt'] = d.get('dt', 0.0) + dt
        if d['dt'] >= pr['dash_t']:
            d['ph'] = 0
            d['dt'] = 0.0
            e.vx = e.vy = 0.0
        return
    if phase == 2:                                   # предупреждение перед рывком
        e.vx = e.vy = 0.0
        e.tele = 0.1
        d['wt'] = d.get('wt', 0.0) + dt
        if d['wt'] >= pr['tele']:
            d['ph'] = 1
            d['dt'] = 0.0
        return
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] <= 0.0 and e.los and dist < pr['range']:
        d['cd'] = pr['cd']
        d['ph'] = 2
        d['wt'] = 0.0
        d['ux'] = dx / dist
        d['uy'] = dy / dist
        _warn(w, e.x, e.y, e.r * 3.2)
        _warn(w, e.x + d['ux'] * 150.0, e.y + d['uy'] * 150.0, 60.0, 1)


# ---------------------------------------------------------------- Блок Ramus
def _has_link(e, other):
    """Есть ли уже связь между блоками."""
    d = e.d
    if not d:
        return False
    for l in d.get('links', ()):
        if (l.a is other and l.b is e) or (l.a is e and l.b is other):
            return True
    return False


def _pairs_near(w, e):
    """Сколько дублей блока уже стоит рядом."""
    out = []
    w.enemies_in(e.x, e.y, 700.0, out)
    n = 0
    for o in out:
        if o.fl & EF_DEAD:
            continue
        if o.type == RAMUS_PAIR.id:
            n += 1
    return n


def _ramus_link(w, e, allow_dup):
    """Ищет соседний блок (или ставит дубль) и прокладывает опасную связь."""
    pr = e.def_.params
    out = []
    w.enemies_in(e.x, e.y, pr['rad'], out)
    partner = None
    for o in out:
        if o is e or (o.fl & EF_DEAD):
            continue
        if o.def_.key in ('ramus', 'ramus_pair') and not _has_link(e, o):
            partner = o
            break
    if partner is None:
        if not allow_dup or _pairs_near(w, e) >= pr['max_dup']:
            return
        a = w.rnd.random() * 6.283
        x = e.x + cos(a) * 110.0
        y = e.y + sin(a) * 110.0
        pos = w.nav.nearest_free(x, y, 14.0)
        if pos is None:
            return
        partner = w.spawn_enemy(RAMUS_PAIR.id, pos[0], pos[1], e.ctx)
    if _has_link(e, partner):
        return
    w.link(e, partner, 'link_danger', ENEMY, pr['life'], pr['iv'], e.dmg * pr['power'],
           link_danger, e.ctx, {'w': pr['w']})
    _warn(w, (e.x + partner.x) * 0.5, (e.y + partner.y) * 0.5, 100.0)


def beh_ramus(w, e, dt):
    """Блок Ramus: медленно ползёт и прокладывает опасные связи между блоками."""
    pr = e.def_.params
    d = _state(e)
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] <= 0.0:
        d['cd'] = pr['cd']
        _ramus_link(w, e, pr.get('dup', 0) > 0)


# ---------------------------------------------------------------- Системная ошибка
def beh_syserr(w, e, dt):
    """Системная ошибка: держится в стороне и глушит способности игроков (зона с телеграфом)."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        dist = sqrt(dx * dx + dy * dy) or 1.0
        if not e.los or dist > pr['rmax']:
            w.chase(e, e.spd)
        elif dist < pr['rmin']:
            e.vx += (-dx / dist * e.spd - e.vx) * 0.3
            e.vy += (-dy / dist * e.spd - e.vy) * 0.3
        else:
            sd = pr['strafe']
            e.vx += (-dy / dist * e.spd * sd * e.a - e.vx) * 0.3
            e.vy += (dx / dist * e.spd * sd * e.a - e.vy) * 0.3
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] > 0.0 or t is None:
        return
    d['cd'] = pr['cd']
    e.a = -e.a if e.a else 1.0
    x = t.x + getattr(t, 'vx', 0.0) * 0.35
    y = t.y + getattr(t, 'vy', 0.0) * 0.35
    w.zone(Z_CIRCLE, x, y, pr['rad'], pr['tele'], e.dmg * 0.5, ENEMY, src=e.ctx, kind=2,
           d={'status': [('suppress', 1.0, pr['sup_dur'])]})
    _warn(w, x, y, pr['rad'])


# ---------------------------------------------------------------- Техническое задание
def _att_slots(w, e, dev):
    """Можно ли ещё прикрепляться: на разработчика не садится больше max_att заданий."""
    out = []
    w.enemies_in(dev.x, dev.y, 240.0, out)
    n = 0
    for o in out:
        if o is e or (o.fl & EF_DEAD):
            continue
        if o.def_.key == 'techz' and (o.d or {}).get('att'):
            n += 1
    return 1 if n < e.def_.params['max_att'] else 0


def beh_tz(w, e, dt):
    """Техническое задание: находит разработчика, прикрепляется к нему и бьёт периодически.

    Работает «порциями»: после нескольких ударов задание отцепляется и переделывается,
    поэтому разработчика нельзя убить одним только заданием.
    """
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if d.get('att'):
        # прикреплено: стоим на месте и работаем по разработчику
        e.vx = e.vy = 0.0
        if t.dead:
            d['att'] = False
            return
        d['t'] = d.get('t', 0.0) - dt
        if d['t'] <= 0.0:
            d['t'] = pr['shot_cd']
            d['hits'] = d.get('hits', 0) + 1
            if d['hits'] >= pr['burst']:
                d['att'] = False
                d['hits'] = 0
                d['cool'] = pr['cool']
                return
            for p in w.plist:
                if p.downed or p.dead or not p.online:
                    continue
                a = atan2(p.y - e.y, p.x - e.x)
                w.enemy_shot(e, E_PACKET, a, pr['pspd'], dmg=e.dmg * 0.7, life=2.6)
                break
        return
    if d.get('cool', 0.0) > 0.0:
        # задание переделывается: мешает игроку, но разработчика не трогает
        d['cool'] -= dt
        w.chase(e, e.spd * 0.7)
        return
    w.chase(e, e.spd)
    if type(t).__name__ == 'Dev' and dist < e.r + t.r * 0.9 and _att_slots(w, e, t):
        d['att'] = True
        d['t'] = pr['shot_cd']
        d['hits'] = 0
        e.vx = e.vy = 0.0
        _warn(w, e.x, e.y, 70.0, 1)


# ---------------------------------------------------------------- TRACE MODE 6
def _inst_count(w, e):
    """Сколько автоматических установок TRACE MODE уже работает рядом."""
    out = []
    w.enemies_in(e.x, e.y, 760.0, out)
    n = 0
    for o in out:
        if o.fl & EF_DEAD:
            continue
        if o.type == TRACE_INST.id:
            n += 1
    return n


def beh_trace(w, e, dt):
    """Модуль TRACE MODE 6: ставит вражеские автоматические установки."""
    pr = e.def_.params
    d = _state(e)
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr['cd']
    if _inst_count(w, e) >= pr['max_inst']:
        return
    a = w.rnd.random() * 6.283
    x = e.x + cos(a) * 210.0
    y = e.y + sin(a) * 210.0
    pos = w.nav.nearest_free(x, y, 16.0)
    if pos is None:
        return
    w.spawn_enemy(TRACE_INST.id, pos[0], pos[1], e.ctx)
    _warn(w, pos[0], pos[1], 60.0, 1)


def beh_inst(w, e, dt):
    """Автоматическая установка TRACE MODE: стоит на месте и расстреливает игроков."""
    pr = e.def_.params
    d = _state(e)
    e.vx = e.vy = 0.0
    t = e.tgt
    if t is None:
        return
    d['cd'] = d.get('cd', pr['cd']) - dt
    if d['cd'] > 0.0 or not e.los:
        return
    d['cd'] = pr['cd'] * w.rnd.uniform(0.9, 1.1)
    a = atan2(t.y - e.y, t.x - e.x)
    w.enemy_shot(e, pr['kind'], a, pr['pspd'], dmg=e.dmg, life=3.0)
    e.ang = a


# ---------------------------------------------------------------- типы
RAMUS_PAIR = enemy('ramus_pair', 'Блок Ramus (дубль)', 2, 60.0, 74.0, 18.0, 12.0, beh_ramus,
                    cost=0.0, prog=0.0, cur=0, role='swarm',
                    cd=3.0, rad=340.0, life=7.0, iv=0.4, power=0.5, w=15.0, dup=0, max_dup=3)
TRACE_INST = enemy('trace_inst', 'Установка TRACE MODE', 2, 46.0, 0.0, 15.0, 10.0, beh_inst,
                   cost=0.0, prog=0.0, cur=0, role='siege',
                   cd=1.6, pspd=280.0, kind=E_LOGO)
ANC = enemy('ancient', 'Древний компьютер', 2, 175.0, 66.0, 26.0, 20.0, beh_anc,
            cost=2.6, prog=2.6, cur=3, role='siege',
            cd=5.0, charge_t=2.3, rad=120.0)
CURSOR = enemy('cursor', 'Безумный курсор', 2, 42.0, 168.0, 12.0, 13.0, beh_cursor,
               cost=1.8, prog=1.8, cur=2, role='swarm',
               cd=2.6, tele=0.5, dash_t=0.34, dash_spd=760.0, range=430.0)
RAMUS = enemy('ramus', 'Блок Ramus', 2, 88.0, 82.0, 20.0, 14.0, beh_ramus,
              cost=2.4, prog=2.4, cur=3, role='support',
              cd=2.6, rad=340.0, life=7.0, iv=0.4, power=0.5, w=15.0, dup=1, max_dup=3)
SYSERR = enemy('syserror', 'Системная ошибка', 2, 78.0, 112.0, 18.0, 12.0, beh_syserr,
               cost=2.2, prog=2.2, cur=2, role='siege',
               rmin=260.0, rmax=500.0, strafe=0.6, cd=4.2, tele=1.5, rad=105.0, sup_dur=3.2)
TECHZ = enemy('techz', 'Техническое задание', 2, 96.0, 132.0, 16.0, 14.0, beh_tz,
              cost=2.6, prog=2.6, cur=3, role='siege',
              tmode='dev', dev_dmg=14.0, dev_cd=1.2, shot_cd=1.4, burst=4, cool=4.0,
              max_att=2, pspd=230.0)
TRACE = enemy('tracemode', 'Модуль TRACE MODE 6', 2, 130.0, 78.0, 22.0, 16.0, beh_trace,
              cost=3.0, prog=3.0, cur=4, role='siege',
              cd=5.5, max_inst=3)
