# -*- coding: utf-8 -*-
"""Преподаватели: каркас босса и библиотека атак.

Босс — обычный противник с флагом EF_BOSS и собственным поведением. Он всегда уязвим:
обязательных неуязвимых фаз нет. Атака — функция atk(w, e, at, dt), где at — время атаки
(в секундах, с учётом ускорения от потери здоровья); возвращает True, когда атака закончена.
Все опасные области создаются через w.zone(...) с телеграфом.
"""
import math

from ..defs import (E_BIG, E_SHOT, E_SMALL, EF_BOSS, EF_GHOST, ENEMY, PK)
from ..enemies.core import enemy
from ..hazards import Z_CIRCLE, Z_LINE, Z_RECT, Z_SECTOR
from ..util import atan2, cos, sin, sqrt

BOSSES = [None] * 9


class BossDef:
    stage = 0
    key = ''
    name = ''
    discipline = ''
    r = 60.0
    spd = 95.0
    dmg = 26.0
    armor = 0.0
    scale = 1.0
    color = '#ff5252'
    cc_res = 0.5
    rest = 1.6            # пауза между атаками
    keep = 260.0          # желаемая дистанция до игрока
    attacks = {}          # имя -> (функция, длительность)

    def start(self, w, e, mods):
        e.d = {'atk': None, 'at': 0.0, 'wait': 2.0, 'seq': 0, 'rep': {}, 'modifiers': tuple(mods or ()),
                'rfl': False,
                'done': set(), 'st': 0.0, 'ang': 0.0}
        self.setup(w, e)

    def setup(self, w, e):
        pass

    def rotation(self, w, e):
        """Список атак по кругу (может зависеть от здоровья)."""
        return ()

    def rate(self, w, e):
        """Ускорение атак: растёт по мере потери здоровья."""
        return 1.0 + 0.5 * (1.0 - e.hp / e.max_hp)

    def tick(self, w, e, dt):
        """Вызывается каждый тик. Владеет переключением атак."""
        d = e.d
        mods = d['modifiers']
        rate = self.rate(w, e)
        if 'Ускорение' in mods:
            rate *= 1.25
        if 'Регенерация' in mods and e.hp < e.max_hp:
            e.hp = min(e.max_hp, e.hp + e.max_hp * 0.006 * dt)
        at = d['at'] + dt * rate
        d['at'] = at
        if d['atk'] is None:
            d['wait'] -= dt * rate
            self.move(w, e, dt)
            if d['wait'] <= 0.0:
                rot = self.rotation(w, e)
                if rot:
                    name = rot[d['seq'] % len(rot)]
                    d['seq'] += 1
                    d['atk'] = name
                    d['at'] = 0.0
                    d['rep'] = {}
                    d['dur'] = self.attacks[name][1]
                    if 'Повторение атак' in mods:
                        if d['rfl']:
                            d['seq'] -= 1          # повторить ту же атаку
                        d['rfl'] = not d['rfl']
                    w.fx.append(('boss_atk', e.id, name))
            return
        fn = self.attacks[d['atk']][0]
        if fn(w, e, at, dt) or at >= d['dur']:
            d['atk'] = None
            d['wait'] = self.rest * (0.5 if 'Сокращение перерывов' in mods else 1.0)
            if 'Дополнительные импульсы' in mods:
                ring(w, e, 16, 0.0, E_SMALL, 210.0, e.dmg * 0.5)
            if 'Призыв противников' in mods:
                self.summon(w, e, 3)

    def move(self, w, e, dt):
        """Босс держит дистанцию до ближайшего игрока и наносит контактный урон."""
        t = e.tgt
        if t is None:
            return
        dx = t.x - e.x
        dy = t.y - e.y
        d = sqrt(dx * dx + dy * dy) or 1.0
        if d > self.keep + 80.0 or not e.los:
            w.chase(e, e.spd)
        elif d < self.keep - 100.0:
            e.vx += (-dx / d * e.spd * 0.7 - e.vx) * 0.2
            e.vy += (-dy / d * e.spd * 0.7 - e.vy) * 0.2
        else:
            e.vx *= 0.85
            e.vy *= 0.85
        e.ang = atan2(dy, dx)

    def summon(self, w, e, n):
        pass


def register_boss(cls):
    b = cls()
    BOSSES[b.stage] = b
    d = enemy(b.key, b.name, b.stage, 1.0, b.spd, b.r, b.dmg, beh=boss_tick, flags=EF_BOSS, cost=0.0,
              prog=30.0, cur=120, armor=b.armor, cc_res=b.cc_res, big=True, sprite=b.key, role='boss')
    d.params['boss'] = b
    return b


def boss_tick(w, e, dt):
    e.def_.params['boss'].tick(w, e, dt)


# ---------------------------------------------------------------------- библиотека атак
def rep(e, key, interval, at):
    """Повторитель: True, когда с момента прошлого срабатывания прошло interval секунд."""
    nxt = e.d['rep'].get(key)
    if nxt is None:
        e.d['rep'][key] = interval
        return True
    if at >= nxt:
        e.d['rep'][key] = at + interval
        return True
    return False


def quiz_choices(w, questions):
    question, answers = w.rnd.choice(questions)
    order = list(range(len(answers)))
    w.rnd.shuffle(order)
    return question, [answers[i] for i in order], order.index(0)


def ring(w, e, n, off, kind, spd, dmg, **kw):
    """Кольцо из n снарядов."""
    x = e.x
    y = e.y
    r = e.r
    for i in range(n):
        a = off + i * math.pi * 2.0 / n
        w.efire(kind, x + cos(a) * r, y + sin(a) * r, cos(a) * spd, sin(a) * spd, dmg, src=e, ctx=e.ctx, **kw)


def fan(w, e, ang, n, spread, kind, spd, dmg, **kw):
    """Веер из n снарядов вокруг угла ang."""
    x = e.x
    y = e.y
    r = e.r
    for i in range(n):
        a = ang + (i - (n - 1) / 2.0) * spread
        w.efire(kind, x + cos(a) * r, y + sin(a) * r, cos(a) * spd, sin(a) * spd, dmg, src=e, ctx=e.ctx, **kw)


def aimed(w, e, t, kind, spd, dmg, n=1, spread=0.12, **kw):
    """Прицельный залп по цели t."""
    if t is None:
        return
    a = atan2(t.y - e.y, t.x - e.x)
    fan(w, e, a, n, spread, kind, spd, dmg, **kw)
    return a


def players(w):
    return [p for p in w.plist if p.online and not p.downed and not p.dead]


def rand_player(w):
    ps = players(w)
    return ps[w.rnd.randrange(len(ps))] if ps else None


def zone_circle(w, e, x, y, r, delay, dmg, **kw):
    return w.zone(Z_CIRCLE, x, y, r, delay, dmg, ENEMY, src=e.ctx, **kw)


def zone_line(w, e, x, y, ang, length, width, delay, dmg, **kw):
    return w.zone(Z_LINE, x, y, length, delay, dmg, ENEMY, src=e.ctx, w=width, ang=ang, **kw)


def zone_sector(w, e, x, y, r, ang, arc, delay, dmg, **kw):
    return w.zone(Z_SECTOR, x, y, r, delay, dmg, ENEMY, src=e.ctx, ang=ang, arc=arc, **kw)


def zone_rect(w, e, x, y, wd, ht, ang, delay, dmg, **kw):
    return w.zone(Z_RECT, x, y, 0.0, delay, dmg, ENEMY, src=e.ctx, w=wd, h=ht, ang=ang, **kw)


def zones_on_players(w, e, r, delay, dmg, **kw):
    """Зоны под каждым живым игроком (с опережением по их скорости)."""
    for p in players(w):
        zone_circle(w, e, p.x + p.vx * 0.35, p.y + p.vy * 0.35, r, delay, dmg, **kw)


def summons(w, e, tid, n, rad=90.0):
    """Призыв n противников вокруг босса."""
    out = []
    for i in range(n):
        a = w.rnd.random() * 6.283
        x = e.x + cos(a) * (e.r + rad * 0.4)
        y = e.y + sin(a) * (e.r + rad * 0.4)
        pos = w.nav.nearest_free(x, y, 12.0)
        if pos is not None:
            out.append(w.spawn_enemy(tid, pos[0], pos[1], e.ctx))
    return out


def shockwave(w, e, speed, maxd, width, dmg):
    """Расширяющаяся волна от босса (фронт, поражающий один раз)."""
    w.front(ENEMY, e.x, e.y, 0.0, speed, maxd, width, dmg, e.ctx, kind=1, owner=None, thick=40.0)


def grav_pull(w, e, r, force, dur, iv=0.1):
    """Область притяжения к боссу."""
    return w.area('grav', e.x, e.y, r, dur, iv, ENEMY, _pull_fn, power=force, follow=e)


def _pull_fn(w, a):
    from ..hazards import area_pull
    area_pull(w, a)


def dash_charge(w, e, tele, spd, dur, dmg=None):
    """Предупреждаемый рывок к цели. Возвращает True, когда рывок закончен."""
    d = e.d
    t = e.tgt
    if d.get('dash') is None:
        if t is None:
            return True
        dx = t.x - e.x
        dy = t.y - e.y
        l = sqrt(dx * dx + dy * dy) or 1.0
        d['dash'] = [tele, dur, dx / l, dy / l]
        e.vx = e.vy = 0.0
        w.fx.append(('warn', e.x, e.y, e.r * 2.2, 2))
        return False
    st = d['dash']
    if st[0] > 0.0:
        st[0] -= w.dt
        e.vx = e.vy = 0.0
        e.tele = 0.15
        return False
    e.vx = st[2] * spd
    e.vy = st[3] * spd
    st[1] -= w.dt
    if st[1] <= 0.0:
        d['dash'] = None
        e.vx = e.vy = 0.0
        return True
    return False


def beam_line(w, e, ang, length, width, dps, dur):
    """Луч от босса: сначала телеграф (зона-линия), затем сам луч."""
    return w.beam(ENEMY, e.x, e.y, e.x + cos(ang) * length, e.y + sin(ang) * length, width, dps, e.ctx,
                  kind=2, life=dur, iv=0.1, src=e)
