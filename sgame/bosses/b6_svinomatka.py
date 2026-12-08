# -*- coding: utf-8 -*-
"""Этап VI — Страдание. Преподаватель: Свиноматка (базы данных).

Атаки:
  * SELECT — выделяет области;
  * INSERT — создаёт противников;
  * UPDATE — меняет характеристики (игроков и своих противников);
  * JOIN — связывает противников опасными связями;
  * DELETE — поражает выбранные области;
  * DROP TABLE — масштабная предупреждаемая атака полосами по арене;
  * Вложенные запросы — цепочка зон, каждая запускает следующую;
  * COMMIT и ROLLBACK — фиксация изменений и откат (откат возвращает усиления врагов);
  * История нарушений — запоминает ошибки отдельных игроков;
  * «А помните, что было в прошлый раз?» — направленная атака по старым позициям;
  * «Дома щёлкайте!» — призыв подвальных крыс;
  * «Работа не принимается» — разрушение модулей игроков, пока не разбиты блокировки.

Преподаватель всегда уязвим; все опасные области создаются через w.zone с телеграфом.
История нарушений ограничена: счётчик нарушений уменьшается после каждой проверки,
интервал персональных ударов не опускается ниже 1,8 с, а множитель урона не выше 2,0 —
это не превращается в гарантированную смерть.
"""
from ..defs import ENEMY, EF_BOSS, EF_DEAD, pk
from ..enemies.fam5_db import DUP, INDEX, LOCK, RAT, ROW
from ..hazards import Z_RECT, link_danger
from ..util import atan2, cos, sin
from .core import (BossDef, fan, players, register_boss, rep, ring, summons, zone_circle, zone_line)

P_SQL = pk('bsql', 8, 'square', '#ffb74d')
P_CURSOR = pk('bcursor', 7, 'tri', '#ffe082')

HIST_MAX = 5            # максимум нарушений, которые помнит преподаватель
HIST_MIN_IV = 1.8       # минимальный интервал персональных ударов
HIST_MAX_MULT = 2.0     # максимальный множитель урона персонального удара


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _centroid(w, ps):
    """Центр группы игроков."""
    if not ps:
        return None
    sx = 0.0
    sy = 0.0
    for p in ps:
        sx += p.x
        sy += p.y
    return sx / len(ps), sy / len(ps)


# ------------------------------------------------------------------ SELECT
def _select_areas(w, e, n):
    """Выбирает области «таблицы»: рядом с игроками и случайные."""
    ps = players(w)
    out = []
    for i in range(n):
        if i < len(ps):
            p = ps[i]
            x = p.x + p.vx * 0.3 + w.rnd.uniform(-130.0, 130.0)
            y = p.y + p.vy * 0.3 + w.rnd.uniform(-130.0, 130.0)
        else:
            a = w.rnd.random() * 6.283
            r = w.rnd.uniform(200.0, 640.0)
            x = e.x + cos(a) * r
            y = e.y + sin(a) * r
        out.append((x, y, 118.0))
    return out


def atk_select(w, e, at, dt):
    """SELECT: выделяет области арены; часть выделенного бьёт с телеграфом."""
    d = e.d
    if 'sel' not in d['rep']:
        d['rep']['sel'] = 1
        d['sel'] = _select_areas(w, e, 6)
        for (x, y, r) in d['sel']:
            _warn(w, x, y, r, 1)
    if at > 1.4 and 'selfire' not in d['rep']:
        d['rep']['selfire'] = 1
        for (x, y, r) in d['sel'][:3]:
            zone_circle(w, e, x, y, r, 1.3, e.dmg * 0.55, kind=1)
    if at > 3.5:
        return True
    return False


# ------------------------------------------------------------------ INSERT
def _insert_rows(w, e):
    """Вставляет строки таблицы решёткой перед преподавателем."""
    a = e.ang
    ux = cos(a)
    uy = sin(a)
    vx = -uy
    vy = ux
    for i in range(3):
        for j in range(2):
            x = e.x + ux * (150.0 + i * 80.0) + vx * ((j - 0.5) * 84.0)
            y = e.y + uy * (150.0 + i * 80.0) + vy * ((j - 0.5) * 84.0)
            pos = w.nav.nearest_free(x, y, 12.0)
            if pos is None:
                continue
            tid = DUP.id if (i + j) % 3 == 0 else ROW.id
            w.spawn_enemy(tid, pos[0], pos[1], e.ctx)


def atk_insert(w, e, at, dt):
    """INSERT: создаёт противников и поддерживает их залпами."""
    d = e.d
    if 'ins' not in d['rep']:
        d['rep']['ins'] = 1
        _insert_rows(w, e)
    if rep(e, 'iv', 0.85, at):
        fan(w, e, e.ang, 3, 0.2, P_SQL, 250.0, e.dmg * 0.4)
    return at > 3.2


# ------------------------------------------------------------------ UPDATE
def _update_cells(w, e):
    """Ячейки обновления: прямоугольные области с телеграфом."""
    ps = players(w)
    for i in range(5):
        if i < len(ps):
            p = ps[i]
            x = p.x + p.vx * 0.3
            y = p.y + p.vy * 0.3
        else:
            a = w.rnd.random() * 6.283
            r = w.rnd.uniform(220.0, 620.0)
            x = e.x + cos(a) * r
            y = e.y + sin(a) * r
        w.zone(Z_RECT, x, y, 130.0, 1.5, e.dmg * 0.5, ENEMY, src=e.ctx, kind=1,
               w=190.0, h=140.0, ang=w.rnd.uniform(0.0, 3.14),
               d={'status': [('dmg_down', 0.25, 3.0)]})
        _warn(w, x, y, 120.0)


def _update_buff(w, e):
    """UPDATE меняет и характеристики врагов: рядом с преподавателем они становятся сильнее."""
    out = []
    w.enemies_in(e.x, e.y, 520.0, out)
    for o in out:
        if o is e or (o.fl & EF_DEAD) or (o.fl & EF_BOSS):
            continue
        w.add_status(o, 'dmg_up', 0.3, 6.0, None, set=True)
        w.add_status(o, 'speed_up', 0.2, 6.0, None, set=True)


def atk_update(w, e, at, dt):
    """UPDATE: ячейки обновления бьют игроков и ослабляют их, враги рядом — крепнут."""
    d = e.d
    if 'upd' not in d['rep']:
        d['rep']['upd'] = 1
        _update_cells(w, e)
        _update_buff(w, e)
    return at > 3.4


# ------------------------------------------------------------------ JOIN
def _join_blocks(w, e):
    """Ставит строки и сращивает их опасными связями."""
    blocks = []
    for i in range(3):
        a = e.ang + i * 2.094
        x = e.x + cos(a) * 230.0
        y = e.y + sin(a) * 230.0
        pos = w.nav.nearest_free(x, y, 12.0)
        if pos is None:
            continue
        blocks.append(w.spawn_enemy(ROW.id, pos[0], pos[1], e.ctx))
    n = len(blocks)
    for i in range(n):
        a = blocks[i]
        b = blocks[(i + 1) % n]
        w.link(a, b, 'join', ENEMY, 9.0, 0.4, e.dmg * 0.5, link_danger, e.ctx, {'w': 13.0})
        w.fx.append(('link', a.x, a.y, b.x, b.y, 1))
    _warn(w, e.x, e.y, 280.0, 2)


def atk_join(w, e, at, dt):
    """JOIN: связывает противников — по линиям связей опасно ходить."""
    d = e.d
    if 'jn' not in d['rep']:
        d['rep']['jn'] = 1
        _join_blocks(w, e)
    return at > 3.2


# ------------------------------------------------------------------ DELETE
def atk_delete(w, e, at, dt):
    """DELETE: поражает области, выделенные SELECT (или выбирает их заново)."""
    d = e.d
    if 'del' not in d['rep']:
        d['rep']['del'] = 1
        sel = d.get('sel')
        if not sel:
            sel = d['sel'] = _select_areas(w, e, 5)
        for (x, y, r) in sel:
            zone_circle(w, e, x, y, r, 1.25, e.dmg * 0.8, kind=2)
            _warn(w, x, y, r, 2)
        for (x, y, r) in sel:
            a = atan2(y - e.y, x - e.x)
            w.efire(P_CURSOR, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 300.0, sin(a) * 300.0, e.dmg * 0.35, src=e, ctx=e.ctx, life=2.2)
        d['sel'] = []
    return at > 3.0


# ------------------------------------------------------------------ DROP TABLE
def _drop_bands(w, e):
    """DROP TABLE: широкие полосы по арене с большим телеграфом."""
    cx = w.map_w * 0.5
    cy = w.map_h * 0.5
    band = min(w.map_h / 4.6, 240.0)
    for i in range(3):
        y = cy + (i - 1) * band * 1.4
        w.zone(Z_RECT, cx, y, w.map_w * 0.5, 2.2, e.dmg * 0.7, ENEMY, src=e.ctx, kind=1,
               w=w.map_w * 0.94, h=band, ang=0.0)
        _warn(w, cx, y, band * 0.7, 2)


def atk_drop(w, e, at, dt):
    """DROP TABLE: масштабная предупреждаемая атака; между полосами есть безопасные промежутки."""
    d = e.d
    if 'dr' not in d['rep']:
        d['rep']['dr'] = 1
        _drop_bands(w, e)
    if rep(e, 'dv', 1.1, at):
        fan(w, e, e.ang, 5, 0.18, P_SQL, 250.0, e.dmg * 0.4)
    return at > 4.0


# ------------------------------------------------------------------ Вложенные запросы
def _nested_next(w, e, pts, i):
    """Каждый удар запускает следующий запрос."""
    if i >= len(pts):
        return
    x, y = pts[i]

    def post(w2, z):
        _nested_next(w2, e, pts, i + 1)

    zone_circle(w, e, x, y, 92.0, 1.05, e.dmg * 0.7, kind=2, d={'post': post})
    _warn(w, x, y, 92.0, 2)


def atk_nested(w, e, at, dt):
    """Вложенные запросы: цепочка зон, удар по одной запускает следующий."""
    d = e.d
    if 'ns' not in d['rep']:
        d['rep']['ns'] = 1
        pts = [(p.x + p.vx * 0.4, p.y + p.vy * 0.4) for p in players(w)] or [(e.x, e.y)]
        _nested_next(w, e, pts, 0)
    return at > 3.6


# ------------------------------------------------------------------ COMMIT / ROLLBACK
def _commit_buff(w, e):
    """COMMIT: фиксирует изменения — враги рядом крепнут (эффект отменяется откатом)."""
    out = []
    w.enemies_in(e.x, e.y, 560.0, out)
    touched = []
    for o in out:
        if o is e or (o.fl & EF_DEAD) or (o.fl & EF_BOSS):
            continue
        w.add_status(o, 'dmg_up', 0.35, 10.0, None, set=True)
        w.add_status(o, 'armor_up', 8.0, 10.0, None, set=True)
        touched.append(o)
    zone_circle(w, e, e.x, e.y, 300.0, 1.2, e.dmg * 0.6, kind=1)
    _warn(w, e.x, e.y, 300.0)
    return touched


def atk_commit(w, e, at, dt):
    """COMMIT: изменения записываются — игроки получают урон, враги рядом усиливаются."""
    d = e.d
    if 'cm' not in d['rep']:
        d['rep']['cm'] = 1
        d['bufs'] = _commit_buff(w, e)
    if rep(e, 'cv', 0.8, at):
        ring(w, e, 12, at, P_SQL, 240.0, e.dmg * 0.35)
    return at > 3.0


def _rollback(w, e):
    """ROLLBACK: откат — преподаватель восстанавливается, усиления врагов снимаются."""
    d = e.d
    e.hp = min(e.max_hp, e.hp + e.max_hp * 0.05)
    for k in ('armor_down', 'shred', 'weak'):
        w.clear_status(e, k)
    for o in d.get('bufs', ()):
        if not (o.fl & EF_DEAD):
            w.clear_status(o, 'dmg_up')
            w.clear_status(o, 'armor_up')
    d['bufs'] = []
    zone_circle(w, e, e.x, e.y, 260.0, 1.0, e.dmg * 0.45, kind=1)
    _warn(w, e.x, e.y, 260.0)
    for p in players(w):
        w.add_status(p, 'regen_up', 0.35, 2.5, None, set=True)


def atk_rollback(w, e, at, dt):
    """ROLLBACK: откат изменений — часть урона возвращается, но враги теряют усиления."""
    d = e.d
    if 'rb' not in d['rep']:
        d['rep']['rb'] = 1
        _rollback(w, e)
    return at > 3.0


# ------------------------------------------------------------------ История нарушений
def _hist_note(e):
    """Запоминает нарушение игрока, попавшего в зону проверки."""
    def cb(w, z, t):
        if t.__class__.__name__ != 'Player':
            return
        hist = e.d.setdefault('hist', {})
        c = hist.get(t.id, 0)
        if c < HIST_MAX:
            hist[t.id] = c + 1
    return cb


def _worst(hist):
    """Самый «провинившийся» игрок и число его нарушений."""
    pid = None
    cnt = 0
    for k, v in hist.items():
        if v > cnt:
            cnt = v
            pid = k
    return pid, cnt


def atk_history(w, e, at, dt):
    """История нарушений: проверка запоминает провинившихся и бьёт их персонально.

    Счётчики уменьшаются после каждой проверки, интервал ударов не меньше HIST_MIN_IV,
    множитель урона не больше HIST_MAX_MULT — спирали гарантированной смерти нет.
    """
    d = e.d
    hist = d.setdefault('hist', {})
    if 'hi' not in d['rep']:
        d['rep']['hi'] = 1
        c = _centroid(w, players(w))
        if c is None:
            c = (e.x, e.y)
        w.zone(Z_RECT, c[0], c[1], 560.0, 1.7, 0.0, ENEMY, src=e.ctx, kind=1,
               w=900.0, h=700.0, ang=0.0, d={'on_hit': _hist_note(e)})
        _warn(w, c[0], c[1], 330.0, 3)
        d['ht'] = 2.0
    d['ht'] = d.get('ht', 2.0) - dt
    if d['ht'] <= 0.0:
        pid, cnt = _worst(hist)
        d['ht'] = max(HIST_MIN_IV, 3.4 - 0.3 * cnt)
        p = w.players.get(pid) if pid is not None else None
        if p is not None and not p.downed and not p.dead:
            x = p.x + p.vx * 0.4
            y = p.y + p.vy * 0.4
            dmg = e.dmg * min(HIST_MAX_MULT, 0.9 + 0.25 * cnt)
            zone_circle(w, e, x, y, 108.0, 1.1, dmg, kind=2)
            _warn(w, x, y, 108.0, 2)
    if at > 4.4:
        for k in list(hist.keys()):
            c = hist[k] - 1
            if c <= 0:
                del hist[k]
            else:
                hist[k] = c
        return True
    return False


# ------------------------------------------------------------------ «А помните, что было в прошлый раз?»
def atk_remember(w, e, at, dt):
    """Направленная атака по позициям, где игроки были в начале атаки."""
    d = e.d
    if 'rm' not in d['rep']:
        d['rep']['rm'] = 1
        d['mem'] = [(p.x, p.y) for p in players(w)]
    if at > 1.3 and 'rm2' not in d['rep']:
        d['rep']['rm2'] = 1
        for (x, y) in d.get('mem', ()):
            a = atan2(y - e.y, x - e.x)
            zone_line(w, e, e.x, e.y, a, 820.0, 54.0, 1.25, e.dmg * 0.75, kind=2)
            _warn(w, x, y, 120.0, 2)
    if rep(e, 'rv', 0.9, at):
        for (x, y) in d.get('mem', ()):
            a = atan2(y - e.y, x - e.x)
            w.efire(P_CURSOR, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 320.0, sin(a) * 320.0, e.dmg * 0.4, src=e, ctx=e.ctx, life=2.4)
    return at > 3.6


# ------------------------------------------------------------------ «Дома щёлкайте!»
def _summon_rats(w, e, n):
    """Призывает подвальных крыс кольцом вокруг преподавателя."""
    for i in range(n):
        a = w.rnd.random() * 6.283
        x = e.x + cos(a) * 210.0
        y = e.y + sin(a) * 210.0
        pos = w.nav.nearest_free(x, y, 12.0)
        if pos is None:
            continue
        w.spawn_enemy(RAT.id, pos[0], pos[1], e.ctx)


def atk_mice(w, e, at, dt):
    """«Дома щёлкайте!»: призыв подвальных крыс."""
    d = e.d
    if 'mc' not in d['rep']:
        d['rep']['mc'] = 1
        _summon_rats(w, e, 5)
        w.announce('Дома щёлкайте!')
    if rep(e, 'mv', 0.7, at):
        fan(w, e, e.ang, 3, 0.25, P_SQL, 230.0, e.dmg * 0.3)
    return at > 2.8


# ------------------------------------------------------------------ «Работа не принимается»
def _spawn_locks(w, e, n):
    """Ставит блокировки: пока они живы, «работа» (модули игроков) не принимается."""
    out = []
    for i in range(n):
        a = e.ang + (i - (n - 1) * 0.5) * 0.8
        x = e.x + cos(a) * 240.0
        y = e.y + sin(a) * 240.0
        pos = w.nav.nearest_free(x, y, 16.0)
        if pos is None:
            continue
        out.append(w.spawn_enemy(LOCK.id, pos[0], pos[1], e.ctx))
    return out


def atk_rejected(w, e, at, dt):
    """«Работа не принимается»: модули игроков подавлены, пока живы блокировки.

    Успейте разбить блокировки — тогда опасная транзакция не состоится, а преподаватель
    потеряет контроль. Транзакция бьёт обычным уроном: здоровье и защита игрока учитываются.
    """
    d = e.d
    if 'rj' not in d['rep']:
        d['rep']['rj'] = 1
        d['locks'] = _spawn_locks(w, e, 3)
        w.announce('Работа не принимается: разрушьте блокировки!')
    alive = [o for o in d.get('locks', ()) if not (o.fl & EF_DEAD)]
    if alive:
        d['sup'] = d.get('sup', 0.0) - dt
        if d['sup'] <= 0.0:
            d['sup'] = 0.25
            for p in players(w):
                w.add_status(p, 'suppress', 1.0, 0.7, None, set=True)
    if at > 3.6 and 'rj2' not in d['rep']:
        d['rep']['rj2'] = 1
        if alive:
            for p in players(w):
                x = p.x + p.vx * 0.3
                y = p.y + p.vy * 0.3
                zone_circle(w, e, x, y, 120.0, 1.0, e.dmg * 1.0, kind=2)
            _warn(w, e.x, e.y, 320.0, 3)
        else:
            w.announce('Транзакция отменена!')
            w.add_status(e, 'stun', 1.0, 1.6, None, set=True)
    if at > 5.0:
        for o in d.get('locks', ()):
            if not (o.fl & EF_DEAD):
                w.kill_enemy(o, e.ctx)
        d['locks'] = []
        return True
    return False


# ------------------------------------------------------------------ преподаватель
class Svinomatka(BossDef):
    stage = 5
    key = 'svinomatka'
    name = 'Свиноматка'
    discipline = 'базы данных'
    r = 64.0
    spd = 92.0
    dmg = 30.0
    color = '#ffb74d'
    rest = 1.5
    keep = 290.0
    attacks = {'select': (atk_select, 3.6), 'insert': (atk_insert, 3.3), 'update': (atk_update, 3.5),
               'join': (atk_join, 3.3), 'delete': (atk_delete, 3.1), 'drop': (atk_drop, 4.1),
               'nested': (atk_nested, 3.7), 'commit': (atk_commit, 3.1), 'rollback': (atk_rollback, 3.1),
               'history': (atk_history, 4.5), 'remember': (atk_remember, 3.7), 'mice': (atk_mice, 2.9),
               'rejected': (atk_rejected, 5.1)}

    def rotation(self, w, e):
        frac = e.hp / e.max_hp if e.max_hp > 0.0 else 1.0
        if frac < 0.55:
            return ('select', 'delete', 'update', 'join', 'drop', 'nested', 'history',
                    'commit', 'rollback', 'remember', 'mice', 'insert', 'rejected')
        return ('select', 'insert', 'update', 'join', 'delete', 'nested', 'commit', 'rollback',
                'history', 'remember', 'mice', 'drop', 'rejected')

    def summon(self, w, e, n):
        """Модификатор «Призыв противников»: строки, крысы и дубликаты."""
        picks = (ROW.id, RAT.id, DUP.id, INDEX.id)
        for i in range(n):
            summons(w, e, picks[i % len(picks)], 1)


register_boss(Svinomatka)
