# -*- coding: utf-8 -*-
"""Этап VI — Страдание. Семейство fam=5: базы данных.

Противники:
  * Строка таблицы — массовый противник, «читается» короткими рывками;
  * Postgres-слон — тяжёлый осадный противник, идёт по разработчику и бьёт ударом;
  * pgAdmin — сетчатый обстрел (сетка из перекрёстных пакетов);
  * Внешний ключ — связывает противников опасными связями и делит с ними урон;
  * Индекс — отмечает приоритетную цель (помеченный игрок получает больше урона);
  * Блокировка — временно обездвиживает игрока (зона с телеграфом, статус root);
  * Дубликат — создаёт уменьшенные копии себя;
  * Близнецы — два существа с синхронными атаками;
  * Подвальная крыса — быстро стремится к разработчику.

Вспомогательные типы (копия Дубликата и партнёр Близнецов) зарегистрированы с cost=0:
в волны они не попадают, но считаются частью семейства.
"""
from ..defs import ENEMY, EF_BOSS, EF_DEAD, pk
from ..hazards import Z_CIRCLE, link_danger
from ..util import atan2, cos, sin, sqrt
from .core import enemy

# ------------------------------------------------------------------ виды снарядов
P_ADMIN = pk('dbadm', 7, 'star', '#00897b')
P_IDX = pk('dbidx', 7, 'ring', '#26a69a')
P_TWIN = pk('dbtwin', 7, 'tri', '#d81b60')

_FK_BUSY = False        # защита от рекурсивного перевода урона между ключами


# ------------------------------------------------------------------ общие помощники
def _state(e):
    """Личное состояние противника (создаётся один раз за жизнь)."""
    if e.d is None:
        e.d = {}
    return e.d


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _players(w):
    return [p for p in w.plist if p.online and not p.downed and not p.dead]


def _nearest_player(w, x, y):
    """Ближайший живой игрок (список игроков короткий — линейный поиск дешевле хеша)."""
    best = None
    bd = 1e18
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        d2 = (p.x - x) ** 2 + (p.y - y) ** 2
        if d2 < bd:
            bd = d2
            best = p
    return best


# ------------------------------------------------------------------ Строка таблицы
def beh_row(w, e, dt):
    """Строка таблицы: идёт к цели короткими рывками — «последовательное чтение»."""
    d = _state(e)
    d['t'] = d.get('t', 0.0) - dt
    if d['t'] <= 0.0:
        d['t'] = 0.55
        d['burst'] = not d.get('burst')
    mult = 1.45 if d.get('burst') else 0.25
    w.chase(e, e.spd * mult)


# ------------------------------------------------------------------ Postgres-слон
def beh_elephant(w, e, dt):
    """Postgres-слон: тяжело идёт по разработчику и бьёт ударом по земле."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr.get('cd', 3.4)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 3.4)
    x = t.x + getattr(t, 'vx', 0.0) * 0.25
    y = t.y + getattr(t, 'vy', 0.0) * 0.25
    rad = pr.get('rad', 135.0)
    w.zone(Z_CIRCLE, x, y, rad, pr.get('tele', 1.05), e.dmg * 0.55, ENEMY,
           src=e.ctx, kind=1, d={'devs': pr.get('dev_mult', 1.4)})
    _warn(w, x, y, rad)


# ------------------------------------------------------------------ pgAdmin
def beh_admin(w, e, dt):
    """pgAdmin: держится на расстоянии и накрывает цель сеткой из перекрёстных пакетов."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if not e.los or dist > pr.get('rmax', 520.0):
        w.chase(e, e.spd)
    elif dist < pr.get('rmin', 250.0):
        e.vx += (-dx / dist * e.spd - e.vx) * 0.3
        e.vy += (-dy / dist * e.spd - e.vy) * 0.3
    else:
        e.vx *= 0.9
        e.vy *= 0.9
    st = d.get('grid')
    if st is None:
        st = d['grid'] = {'state': 0, 't': pr.get('cd', 2.9)}
    st['t'] -= dt
    if st['state'] == 0:
        if st['t'] <= 0.0:
            st['state'] = 1
            st['t'] = pr.get('tele', 0.8)
            st['x'] = t.x + getattr(t, 'vx', 0.0) * 0.3
            st['y'] = t.y + getattr(t, 'vy', 0.0) * 0.3
            _warn(w, st['x'], st['y'], pr.get('rad', 190.0))
    elif st['state'] == 1 and st['t'] <= 0.0:
        st['state'] = 0
        st['t'] = pr.get('cd', 2.9)
        _admin_grid(w, e, st['x'], st['y'])


def _admin_grid(w, e, cx, cy):
    """Сетка: пакеты идут двумя взаимно перпендикулярными рядами — получается «сетка»."""
    pr = e.def_.params
    n = pr.get('n', 4)
    step = pr.get('step', 66.0)
    dx = cx - e.x
    dy = cy - e.y
    d = sqrt(dx * dx + dy * dy) or 1.0
    ux = dx / d
    uy = dy / d
    vx = -uy
    vy = ux
    k = (n - 1) * 0.5
    spd = pr.get('pspd', 250.0)
    for i in range(n):
        for j in range(n):
            ox = ux * ((i - k) * step) + vx * ((j - k) * step)
            oy = uy * ((i - k) * step) + vy * ((j - k) * step)
            if (i + j) & 1:
                ax = vx
                ay = vy
            else:
                ax = ux
                ay = uy
            w.enemy_shot(e, P_ADMIN, atan2(ay, ax), spd, dmg=e.dmg * 0.5, life=2.8)


# ------------------------------------------------------------------ Внешний ключ
def beh_fk(w, e, dt):
    """Внешний ключ: сращивает соседних противников опасными связями."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is not None:
        dx = t.x - e.x
        dy = t.y - e.y
        dist = sqrt(dx * dx + dy * dy) or 1.0
        if dist < pr.get('keep', 340.0):
            e.vx += (-dx / dist * e.spd - e.vx) * 0.3
            e.vy += (-dy / dist * e.spd - e.vy) * 0.3
        else:
            w.chase(e, e.spd)
    else:
        e.vx = e.vy = 0.0
    d['cd'] = d.get('cd', pr.get('cd', 3.0)) - dt
    if d['cd'] <= 0.0:
        d['cd'] = pr.get('cd', 3.0)
        _fk_link(w, e)


def _fk_link(w, e):
    """Связывает ключ с соседними противниками (связь опасна для игроков)."""
    pr = e.def_.params
    out = e.d.setdefault('q', [])
    w.enemies_in(e.x, e.y, pr.get('rad', 520.0), out)
    n = 0
    for o in out:
        if n >= pr.get('max_links', 2):
            break
        if o is e or (o.fl & EF_DEAD) or (o.fl & EF_BOSS):
            continue
        if _linked(e, o):
            continue
        w.link(e, o, 'fk', ENEMY, pr.get('life', 6.0), pr.get('iv', 0.4),
               e.dmg * pr.get('power', 0.5), link_danger, e.ctx, {'w': pr.get('w', 12.0)})
        w.fx.append(('link', e.x, e.y, o.x, o.y, 1))
        n += 1


def _linked(e, o):
    """Есть ли уже связь между этими противниками."""
    d = e.d
    if not d:
        return False
    for l in d.get('links', ()):
        if (l.a is o and l.b is e) or (l.a is e and l.b is o):
            return True
    return False


def _fk_on_hit(w, e, dmg, ctx):
    """Часть урона по внешнему ключу переходит к связанным с ним противникам."""
    global _FK_BUSY
    if _FK_BUSY:
        return dmg
    d = e.d
    links = d.get('links') if d else None
    if not links:
        return dmg
    alive = []
    for l in links:
        if (l.a.fl & EF_DEAD) or (l.b.fl & EF_DEAD):
            continue
        alive.append(l)
    if not alive:
        return dmg
    n = min(len(alive), 2)
    share = dmg * 0.4 / n
    _FK_BUSY = True
    try:
        for l in alive[:n]:
            other = l.b if l.a is e else l.a
            w.hurt_enemy(other, share, ctx, other.x, other.y)
    finally:
        _FK_BUSY = False
    return dmg * 0.6


# ------------------------------------------------------------------ Индекс
def beh_index(w, e, dt):
    """Индекс: отмечает приоритетную цель — помеченный игрок получает больше урона."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if dist < pr.get('keep', 300.0):
        e.vx += (-dx / dist * e.spd - e.vx) * 0.3
        e.vy += (-dy / dist * e.spd - e.vy) * 0.3
    else:
        w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr.get('cd', 3.6)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 3.6)
    p = _pick_unmarked(w, e)
    if p is None:
        return
    d['mark'] = p
    w.add_status(p, 'mark', 1.0, pr.get('mark_dur', 6.0), None, set=True)
    w.add_status(p, 'vuln', pr.get('vuln', 0.3), pr.get('vuln_dur', 5.0), None, set=True)
    _warn(w, p.x, p.y, 120.0, 1)
    a = atan2(p.y - e.y, p.x - e.x)
    w.enemy_shot(e, P_IDX, a, pr.get('pspd', 230.0), dmg=e.dmg * 0.7, life=2.6)


def _pick_unmarked(w, e):
    """Ближайший игрок без чужой отметки (метка одна на игрока)."""
    best = None
    bd = 1e18
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        if p.st and 'mark' in p.st:
            continue
        d2 = (p.x - e.x) ** 2 + (p.y - e.y) ** 2
        if d2 < bd:
            bd = d2
            best = p
    return best


# ------------------------------------------------------------------ Блокировка
def beh_lock(w, e, dt):
    """Блокировка: накрывает игрока зоной и держит его на месте (root)."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if dist < pr.get('rmin', 220.0):
        e.vx += (-dx / dist * e.spd - e.vx) * 0.3
        e.vy += (-dy / dist * e.spd - e.vy) * 0.3
    elif dist > pr.get('rmax', 460.0):
        w.chase(e, e.spd)
    else:
        e.vx *= 0.9
        e.vy *= 0.9
    d['cd'] = d.get('cd', pr.get('cd', 4.0)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 4.0)
    x = t.x + getattr(t, 'vx', 0.0) * 0.35
    y = t.y + getattr(t, 'vy', 0.0) * 0.35
    rad = pr.get('rad', 108.0)
    w.zone(Z_CIRCLE, x, y, rad, pr.get('tele', 1.35), e.dmg * 0.7, ENEMY,
           src=e.ctx, kind=2, d={'status': [('root', 1.0, pr.get('root_dur', 1.15))]})
    _warn(w, x, y, rad)


# ------------------------------------------------------------------ Дубликат
def beh_dup(w, e, dt):
    """Дубликат: периодически создаёт уменьшенные копии себя (не больше трёх рядом)."""
    pr = e.def_.params
    d = _state(e)
    w.chase(e, e.spd)
    d['cd'] = d.get('cd', pr.get('cd', 4.6)) - dt
    if d['cd'] > 0.0:
        return
    d['cd'] = pr.get('cd', 4.6)
    if _dup_count(w, e) >= pr.get('max_copies', 3):
        return
    a = w.rnd.random() * 6.283
    x = e.x + cos(a) * 28.0
    y = e.y + sin(a) * 28.0
    pos = w.nav.nearest_free(x, y, 9.0)
    if pos is None:
        return
    w.spawn_enemy(DUP_COPY.id, pos[0], pos[1], e.ctx,
                  hp_mul=pr.get('hp_mul', 0.55), scale=pr.get('scale', 0.7))


def _dup_count(w, e):
    """Сколько копий дубликата бродит рядом."""
    out = e.d.setdefault('q', [])
    w.enemies_in(e.x, e.y, 460.0, out)
    n = 0
    for o in out:
        if o.type == DUP_COPY.id and not (o.fl & EF_DEAD):
            n += 1
    return n


def beh_dup_copy(w, e, dt):
    """Копия дубликата: живёт недолго и тускнеет к концу жизни."""
    pr = e.def_.params
    d = _state(e)
    w.chase(e, e.spd)
    d['life'] = d.get('life', pr.get('life', 14.0)) - dt
    if d['life'] <= 0.0:
        w.kill_enemy(e, e.ctx)


# ------------------------------------------------------------------ Близнецы
def beh_twins(w, e, dt):
    """Близнецы: держат дистанцию и атакуют синхронно — по общему такту."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    dx = t.x - e.x
    dy = t.y - e.y
    dist = sqrt(dx * dx + dy * dy) or 1.0
    if dist > pr.get('rmax', 430.0):
        w.chase(e, e.spd)
    elif dist < pr.get('rmin', 230.0):
        e.vx += (-dx / dist * e.spd - e.vx) * 0.3
        e.vy += (-dy / dist * e.spd - e.vy) * 0.3
    else:
        e.vx *= 0.9
        e.vy *= 0.9
    beat = int(w.time / pr.get('period', 2.8))
    if d.get('beat') != beat:
        d['beat'] = beat
        _twin_volley(w, e)


def _twin_volley(w, e):
    """Залп близнеца: второй близнец зеркалит веер — веера пересекаются крест-накрест."""
    pr = e.def_.params
    t = e.tgt
    if t is None:
        return
    a = atan2(t.y - e.y, t.x - e.x)
    n = pr.get('n', 5)
    spread = pr.get('spread', 0.17)
    mir = -1.0 if pr.get('mirror', 0) else 1.0
    for i in range(n):
        k = (i - (n - 1) * 0.5) * spread * mir
        w.enemy_shot(e, P_TWIN, a + k, pr.get('pspd', 270.0), dmg=e.dmg * 0.6, life=2.4)


def _init_twins(w, e):
    """Близнецы: при рождении появляется партнёр (второе существо пары)."""
    e.d = {'beat': -1}
    a = w.rnd.random() * 6.283
    x = e.x + cos(a) * 48.0
    y = e.y + sin(a) * 48.0
    pos = w.nav.nearest_free(x, y, 10.0)
    if pos is not None:
        w.spawn_enemy(TWIN_PAIR.id, pos[0], pos[1], e.ctx)


def _init_twin_partner(w, e):
    """Партнёр близнецов: своего партнёра не порождает."""
    e.d = {'beat': -1}


# ------------------------------------------------------------------ Подвальная крыса
def beh_rat(w, e, dt):
    """Подвальная крыса: быстро несётся к разработчику и вгрызается в него."""
    pr = e.def_.params
    d = _state(e)
    t = e.tgt
    if t is None:
        e.vx = e.vy = 0.0
        return
    d['cd'] = d.get('cd', pr.get('dash_cd', 3.6)) - dt
    dash = 0.0
    if d['cd'] <= 0.0:
        d['cd'] = pr.get('dash_cd', 3.6)
        d['dash'] = pr.get('dash_t', 0.4)
    if d.get('dash', 0.0) > 0.0:
        d['dash'] -= dt
        dash = pr.get('dash_mul', 2.3)
    w.chase(e, e.spd * (1.0 + dash))


# ------------------------------------------------------------------ регистрация
ROW = enemy('dbrow', 'Строка таблицы', 5, 32.0, 158.0, 11.0, 9.0, beh_row,
            cost=1.0, prog=1.0, cur=1, role='swarm')
ELEPHANT = enemy('dbelephant', 'Postgres-слон', 5, 280.0, 54.0, 27.0, 26.0, beh_elephant,
                 cost=3.2, prog=3.2, cur=4, role='siege',
                 tmode='dev', dev_dmg=12.0, dev_cd=2.0, cd=3.4, rad=135.0, tele=1.05, dev_mult=1.4,
                 intercept_radius=140.0, intercept_release=200.0)
ADMIN = enemy('dbadmin', 'pgAdmin', 5, 78.0, 92.0, 16.0, 12.0, beh_admin,
              cost=2.6, prog=2.5, cur=3, role='ranged',
              cd=2.9, tele=0.8, n=4, step=66.0, pspd=250.0, rmin=250.0, rmax=520.0, rad=190.0)
FK = enemy('dbfkey', 'Внешний ключ', 5, 92.0, 82.0, 15.0, 10.0, beh_fk,
           cost=2.5, prog=2.4, cur=3, role='support', on_hit=_fk_on_hit,
           cd=3.0, rad=520.0, max_links=2, life=6.0, iv=0.4, power=0.5, w=12.0, keep=340.0)
INDEX = enemy('dbindex', 'Индекс', 5, 64.0, 100.0, 14.0, 9.0, beh_index,
              cost=2.2, prog=2.1, cur=2, role='support',
              cd=3.6, mark_dur=6.0, vuln=0.3, vuln_dur=5.0, pspd=230.0, keep=300.0)
LOCK = enemy('dblock', 'Блокировка', 5, 96.0, 74.0, 18.0, 12.0, beh_lock,
             cost=2.4, prog=2.3, cur=3, role='siege',
             cd=4.0, rad=108.0, tele=1.35, root_dur=1.15, rmin=220.0, rmax=460.0)
DUP = enemy('dbduplicate', 'Дубликат', 5, 82.0, 104.0, 15.0, 10.0, beh_dup,
            cost=2.6, prog=2.5, cur=3, role='special',
            cd=4.6, max_copies=3, hp_mul=0.55, scale=0.7)
DUP_COPY = enemy('dbdup_copy', 'Дубликат (копия)', 5, 24.0, 126.0, 9.0, 6.0, beh_dup_copy,
                 cost=0.0, prog=0.0, cur=0, role='swarm', life=14.0)
TWINS = enemy('dbtwins', 'Близнецы', 5, 124.0, 116.0, 17.0, 12.0, beh_twins,
              cost=2.7, prog=2.6, cur=3, role='special', init=_init_twins,
              period=2.8, n=5, spread=0.17, pspd=270.0, mirror=0, rmin=230.0, rmax=430.0)
TWIN_PAIR = enemy('dbtwin_pair', 'Близнец (партнёр)', 5, 124.0, 116.0, 17.0, 12.0, beh_twins,
                  cost=0.0, prog=0.0, cur=0, role='special', init=_init_twin_partner,
                  period=2.8, n=5, spread=0.17, pspd=270.0, mirror=1, rmin=230.0, rmax=430.0)
RAT = enemy('dbrat', 'Подвальная крыса', 5, 36.0, 208.0, 11.0, 11.0, beh_rat,
            cost=1.7, prog=1.6, cur=2, role='siege',
            tmode='dev', dev_dmg=6.0, dev_cd=1.6, dash_cd=3.6, dash_t=0.4, dash_mul=2.3)
