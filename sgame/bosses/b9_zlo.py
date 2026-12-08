# -*- coding: utf-8 -*-
"""Этап IX — Полный моральный распад. Преподаватель: Чистое зло (математика).

Финальный и самый сложный преподаватель. Эмоциональная структура боя:
  Лекция → Практика → Подготовка → Экзамен.
Во время «Экзамена» ранее показанные механики сочетаются одновременно.

Атаки: Интегральные области, Матричные преобразования, Теория вероятностей,
Расходящиеся ряды, Графы, Математическая индукция, Пределы, Статистические распределения,
Сложные функции, Сочетание механик предыдущих преподавателей, Экзамен.

Преподаватель всегда уязвим, искусственных фаз неуязвимости нет; все опасные области
создаются через w.zone с телеграфом.
"""
import math

from ..defs import E_MATH, E_SHOT, EF_DEAD, ENEMY
from ..enemies.fam8_math import GRAPH_NODE
from ..hazards import area_damage, area_weaken, link_danger
from ..util import atan2, cos, sin
from .core import BossDef, register_boss, rep, ring, summons, zone_circle

PHASE_TEXT = {
    'lecture': 'ЛЕКЦИЯ',
    'practice': 'ПРАКТИКА',
    'prep': 'ПОДГОТОВКА',
    'exam': 'ЭКЗАМЕН',
}

PROB_QUESTIONS = (
    ('Вероятность суммы 6 и 6? (0.17)', 'сумма 12'),
    ('Вероятность двух шестёрок? (0.03)', 'две шестёрки'),
    ('Вероятность выпадения чётного числа? (0.5)', 'чётное число'),
)


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _focus(w, e):
    """Игрок, на которого направлен удар."""
    d = e.d
    pid = d.get('mark')
    if pid is not None:
        for p in w.plist:
            if p.id == pid and not p.downed and not p.dead and p.online:
                return p
    return e.tgt


def _pull_players(w, a):
    """Притягивает игроков к центру области (канал добавочной скорости игрока)."""
    r2 = a.r * a.r
    force = a.power
    for p in w.plist:
        if p.downed or p.dead or not p.online:
            continue
        dx = a.x - p.x
        dy = a.y - p.y
        d2 = dx * dx + dy * dy
        if d2 < r2 and d2 > 1.0:
            d = math.sqrt(d2)
            f = force * (1.0 - d / a.r)
            p.kvx += dx / d * f
            p.kvy += dy / d * f


def _homing_tick(p0, turn):
    """Снаряд мягко ведёт себя к цели — «эхо» предыдущих преподавателей."""
    def tick(w, p, dt):
        if p0 is None or p0.downed or p0.dead or not p0.online:
            return
        dx = p0.x - p.x
        dy = p0.y - p.y
        if dx * dx + dy * dy < 1.0:
            return
        cur = math.atan2(p.vy, p.vx)
        want = math.atan2(dy, dx)
        d = (want - cur + math.pi) % 6.283185307179586 - math.pi
        step = turn * dt
        if d > step:
            d = step
        elif d < -step:
            d = -step
        a = cur + d
        sp = math.sqrt(p.vx * p.vx + p.vy * p.vy) or 240.0
        p.vx = math.cos(a) * sp
        p.vy = math.sin(a) * sp
    return tick


def _lissajous_tick(ax, ay, fa, fb):
    """Замкнутая сложная траектория — «сложные функции»."""
    def tick(w, p, dt):
        d = p.d
        if d is None:
            return
        t = p.age
        ox = math.sin(t * fa * 2.2) * ax
        oy = math.sin(t * fb * 2.2 + 1.1) * ay
        px = d.get('ox', 0.0)
        py = d.get('oy', 0.0)
        d['ox'] = ox
        d['oy'] = oy
        p.x += ox - px
        p.y += oy - py
    return tick


def _gauss_volley(w, e, n, dmg):
    """Залп, распределённый по Гауссу вокруг направления на цель."""
    t = e.tgt
    base = atan2(t.y - e.y, t.x - e.x) if t is not None else e.ang
    for i in range(n):
        a = base + w.rnd.gauss(0.0, 0.34)
        sp = 250.0 + w.rnd.uniform(-40.0, 60.0)
        w.enemy_shot(e, E_MATH, a, sp, dmg=dmg * w.rnd.uniform(0.7, 1.1), life=3.2)


# ------------------------------------------------------------------ Интегральные области
def atk_integral(w, e, at, dt):
    """Интегральные области: урон накапливается в растущих областях, потом взрыв."""
    d = e.d
    if at < 0.05:
        d['ig'] = []
        for i in range(3):
            a = w.rnd.random() * 6.283
            r = w.rnd.uniform(140.0, 340.0)
            x = e.x + cos(a) * r
            y = e.y + sin(a) * r
            d['ig'].append(w.area('dmg', x, y, 110.0, 3.6, 0.5, ENEMY, area_damage,
                                  power=e.dmg * 0.32, src=e.ctx, grow=26.0))
            _warn(w, x, y, 110.0, 2)
    if at > 3.5:
        for a in d.get('ig', ()):
            w.explode(a.x, a.y, a.r + 30.0, e.dmg * 0.5, e.ctx, 2, e.dmg * 0.4)
        d['ig'] = []
        return True
    return False


# ------------------------------------------------------------------ Матричные преобразования
def atk_matrix(w, e, at, dt):
    """Матричные преобразования: сетка опасных ячеек, которая поворачивается."""
    d = e.d
    if at < 0.05:
        d['mx'] = []
        for i in range(3):
            for j in range(3):
                d['mx'].append([e.x + (i - 1) * 175.0, e.y + (j - 1) * 175.0])
        _warn(w, e.x, e.y, 360.0, 3)
    if rep(e, 'mx', 0.8, at):
        ang = at * 0.7
        ca = cos(ang)
        sa = sin(ang)
        for cell in d.get('mx', ()):
            rx = cell[0] - e.x
            ry = cell[1] - e.y
            cx = e.x + rx * ca - ry * sa
            cy = e.y + rx * sa + ry * ca
            cell[0] = cx
            cell[1] = cy
            zone_circle(w, e, cx, cy, 90.0, 0.85, e.dmg * 0.6, kind=1)
    return at > 4.3


# ------------------------------------------------------------------ Теория вероятностей
def atk_probability(w, e, at, dt):
    """Три возможных области, затем выбранная зона и случайный по длине залп."""
    d = e.d['rep']
    if 'probability' not in d:
        q, _ = w.rnd.choice(PROB_QUESTIONS)
        w.announce('Вероятность: три возможные области')
        w.fx.append(('text', e.x, e.y - 60.0, q, 1))
        target = e.tgt or e
        angle = w.rnd.random() * math.tau
        candidates = [(target.x + cos(angle + i * math.tau / 3) * 145.0,
                       target.y + sin(angle + i * math.tau / 3) * 145.0) for i in range(3)]
        d['probability'] = candidates
        for x, y in candidates:
            w.area('probability_hint', x, y, 105.0, 1.0, 1.0, ENEMY, None, owner=e)
        d['remaining'] = w.rnd.randint(5, 11)
        d['interval'] = 2.65 / d['remaining']
        d['revealed'] = False
    if at >= 1.0 and not d['revealed']:
        d['revealed'] = True
        x, y = w.rnd.choice(d['probability'])
        zone_circle(w, e, x, y, 105.0, 1.05, e.dmg * 0.85, kind=2)
    if d['revealed'] and d['remaining'] > 0 and rep(e, 'pr', d['interval'], at - 1.0):
        d['remaining'] -= 1
        t = e.tgt
        if t is not None:
            a = atan2(t.y - e.y, t.x - e.x)
            w.enemy_shot(e, E_MATH, a + w.rnd.uniform(-0.18, 0.18), 265.0,
                         dmg=e.dmg * 0.45, life=3.0)
    return at > 4.0


# ------------------------------------------------------------------ Расходящиеся ряды
def atk_series(w, e, at, dt):
    """Расходящиеся ряды: волны, расходящиеся одна за другой."""
    if rep(e, 'sr', 1.15, at):
        off = at * 0.85
        for i in range(2):
            a = off + i * math.pi
            w.front(ENEMY, e.x, e.y, a, 300.0, 820.0, 115.0, e.dmg * 0.6, e.ctx,
                    kind=1, thick=46.0)
        _warn(w, e.x, e.y, 400.0, 2)
    if rep(e, 'sr2', 0.6, at):
        ring(w, e, 12, at * 1.1, E_SHOT, 245.0, e.dmg * 0.45)
    return at > 4.4


# ------------------------------------------------------------------ Графы
def atk_graphs(w, e, at, dt):
    """Графы: преподаватель ставит вершины и сращивает их поражающими связями."""
    d = e.d
    if at < 0.05:
        d['gn'] = []
        for i in range(4):
            a = i * math.pi / 2 + w.rnd.random() * 0.4
            x = e.x + cos(a) * 250.0
            y = e.y + sin(a) * 250.0
            pos = w.nav.nearest_free(x, y, 14.0)
            if pos is None:
                continue
            d['gn'].append(w.spawn_enemy(GRAPH_NODE.id, pos[0], pos[1], e.ctx))
        _warn(w, e.x, e.y, 330.0, 3)
    nodes = d.get('gn') or []
    if len(nodes) >= 2 and rep(e, 'gl', 1.6, at):
        for i in range(len(nodes) - 1):
            a = nodes[i]
            b = nodes[i + 1]
            if (a.fl & EF_DEAD) or (b.fl & EF_DEAD):
                continue
            w.link(a, b, 'link_danger', ENEMY, 3.0, 0.4, e.dmg * 0.5, link_danger, e.ctx, {'w': 12.0})
            _warn(w, (a.x + b.x) * 0.5, (a.y + b.y) * 0.5, 120.0)
    if at > 4.6:
        d['gn'] = []
        return True
    return False


# ------------------------------------------------------------------ Математическая индукция
def atk_induction(w, e, at, dt):
    """Математическая индукция: шаг за шагом, каждый следующий шаг сильнее."""
    if rep(e, 'ind', 1.0, at):
        step = int(at / 1.0)
        n = 6 + step * 3
        ring(w, e, n, at * 0.55, E_MATH, 225.0 + step * 12.0, e.dmg * (0.45 + 0.05 * step))
        w.fx.append(('text', e.x, e.y - 52.0, 'ШАГ %d' % (step + 1), 1))
        _warn(w, e.x, e.y, 330.0, 2)
    return at > 4.7


# ------------------------------------------------------------------ Пределы
def atk_limits(w, e, at, dt):
    """Пределы: снаряды медленно сходятся к предельной точке, затем удар в ней."""
    d = e.d
    if at < 0.05:
        for i in range(8):
            a = i * 0.7854 + w.rnd.random() * 0.25
            w.efire(E_MATH, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 165.0, sin(a) * 165.0, e.dmg * 0.5,
                    src=e, ctx=e.ctx, life=3.6,
                    d={'tick': _homing_tick(e.tgt, 0.75)})
        _warn(w, e.x, e.y, 300.0, 1)
    if at > 2.7:
        p = _focus(w, e)
        if p is not None:
            x = p.x + p.vx * 0.3
            y = p.y + p.vy * 0.3
        else:
            x = e.x
            y = e.y
        zone_circle(w, e, x, y, 125.0, 0.85, e.dmg * 1.0, kind=2)
        _warn(w, x, y, 125.0, 2)
        return at > 3.9
    return False


# ------------------------------------------------------------------ Статистические распределения
def atk_distribution(w, e, at, dt):
    """Статистические распределения: залпы по нормальному распределению."""
    if rep(e, 'ds', 1.05, at):
        n = 7 + int(at) * 2
        _gauss_volley(w, e, min(n, 17), e.dmg * 0.5)
        _warn(w, e.x, e.y, 300.0, 2)
    return at > 4.1


# ------------------------------------------------------------------ Сложные функции
def atk_complex(w, e, at, dt):
    """Сложные функции: снаряды идут по сложным замкнутым кривым."""
    if rep(e, 'cx', 1.25, at):
        for i in range(6):
            a = i * 1.0472 + at * 0.5
            w.efire(E_MATH, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 190.0, sin(a) * 190.0, e.dmg * 0.55,
                    src=e, ctx=e.ctx, life=4.4,
                    d={'tick': _lissajous_tick(165.0, 95.0, 1.0, 2.0)})
        _warn(w, e.x, e.y, 350.0, 2)
    return at > 4.4


# ------------------------------------------------------------------ Сочетание механик предыдущих преподавателей
def atk_combo(w, e, at, dt):
    """Сочетание механик предыдущих преподавателей: притяжение, эхо-снаряды и глушение."""
    d = e.d
    if at < 0.05:
        d['cb'] = w.area('grav', e.x, e.y, 420.0, 4.6, 0.1, ENEMY, _pull_players,
                         power=170.0, follow=e, src=e.ctx)
        d['cw'] = w.area('weaken', e.x, e.y, 300.0, 4.6, 0.1, ENEMY, area_weaken,
                         power=0.55, follow=e, src=e.ctx)
        _warn(w, e.x, e.y, 420.0, 3)
    if rep(e, 'ch', 1.1, at):
        p = _focus(w, e)
        if p is not None:
            for i in range(2):
                a = atan2(p.y - e.y, p.x - e.x) + w.rnd.uniform(-0.6, 0.6)
                w.efire(E_MATH, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                        cos(a) * 235.0, sin(a) * 235.0, e.dmg * 0.55,
                        src=e, ctx=e.ctx, life=4.2,
                        d={'tick': _homing_tick(p, 1.7)})
    if rep(e, 'cr', 1.4, at):
        ring(w, e, 16, at * 0.9, E_SHOT, 250.0, e.dmg * 0.5)
    return at > 4.8


# ------------------------------------------------------------------ Экзамен
def atk_exam(w, e, at, dt):
    """Экзамен: одновременно сочетаются механики предыдущих этапов."""
    d = e.d
    if at < 0.05:
        st = d['ex'] = {'areas': [], 'nodes': []}
        for i in range(3):
            a = w.rnd.random() * 6.283
            x = e.x + cos(a) * 230.0
            y = e.y + sin(a) * 230.0
            st['areas'].append(w.area('dmg', x, y, 105.0, 8.4, 0.5, ENEMY, area_damage,
                                      power=e.dmg * 0.3, src=e.ctx, grow=24.0))
            _warn(w, x, y, 105.0, 2)
        for i in range(3):
            a = i * 2.0944
            x = e.x + cos(a) * 270.0
            y = e.y + sin(a) * 270.0
            pos = w.nav.nearest_free(x, y, 14.0)
            if pos is None:
                continue
            st['nodes'].append(w.spawn_enemy(GRAPH_NODE.id, pos[0], pos[1], e.ctx))
    st = d.get('ex') or {'areas': [], 'nodes': []}
    nodes = st['nodes']
    if len(nodes) >= 2 and rep(e, 'exl', 2.0, at):
        for i in range(len(nodes) - 1):
            a = nodes[i]
            b = nodes[i + 1]
            if (a.fl & EF_DEAD) or (b.fl & EF_DEAD):
                continue
            w.link(a, b, 'link_danger', ENEMY, 3.0, 0.4, e.dmg * 0.5, link_danger, e.ctx, {'w': 12.0})
    if rep(e, 'exs', 1.3, at):
        off = at * 0.8
        for i in range(2):
            a = off + i * math.pi
            w.front(ENEMY, e.x, e.y, a, 300.0, 780.0, 110.0, e.dmg * 0.6, e.ctx,
                    kind=1, thick=44.0)
    if rep(e, 'exd', 0.85, at):
        _gauss_volley(w, e, 9, e.dmg * 0.5)
    if rep(e, 'exh', 1.05, at):
        p = _focus(w, e)
        if p is not None:
            for i in range(2):
                a = atan2(p.y - e.y, p.x - e.x) + w.rnd.uniform(-0.5, 0.5)
                w.efire(E_MATH, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                        cos(a) * 235.0, sin(a) * 235.0, e.dmg * 0.55,
                        src=e, ctx=e.ctx, life=4.0,
                        d={'tick': _homing_tick(p, 1.6)})
    if at > 8.2:
        st['areas'] = []
        st['nodes'] = []
        return True
    return False


# ------------------------------------------------------------------ преподаватель
class Zlo(BossDef):
    stage = 8
    key = 'chistoe_zlo'
    name = 'Чистое зло'
    discipline = 'математика'
    r = 62.0
    spd = 92.0
    dmg = 30.0
    color = '#cfd8dc'
    rest = 1.3
    keep = 300.0
    attacks = {'integral': (atk_integral, 3.7), 'matrix': (atk_matrix, 4.4),
               'probability': (atk_probability, 4.1), 'series': (atk_series, 4.5),
               'graphs': (atk_graphs, 4.7), 'induction': (atk_induction, 4.8),
               'limits': (atk_limits, 4.0), 'distribution': (atk_distribution, 4.2),
               'complex': (atk_complex, 4.5), 'combo': (atk_combo, 4.9),
               'exam': (atk_exam, 8.3)}

    def setup(self, w, e):
        e.d['mark'] = None
        e.d['phase'] = None

    def rotation(self, w, e):
        """Эмоциональная структура боя: лекция → практика → подготовка → экзамен."""
        frac = e.hp / e.max_hp if e.max_hp > 0.0 else 1.0
        if frac > 0.75:
            phase = 'lecture'
            rot = ('complex', 'series', 'integral', 'distribution')
        elif frac > 0.5:
            phase = 'practice'
            rot = ('complex', 'series', 'integral', 'probability', 'graphs', 'limits',
                   'distribution')
        elif frac > 0.25:
            phase = 'prep'
            rot = ('series', 'induction', 'matrix', 'integral', 'probability', 'limits',
                   'complex', 'combo')
        else:
            phase = 'exam'
            rot = ('exam', 'combo', 'induction', 'exam')
        d = e.d
        if d.get('phase') != phase:
            d['phase'] = phase
            w.announce(PHASE_TEXT[phase])
        return rot

    def summon(self, w, e, n):
        """Призыв: математические противники семейства этапа."""
        from ..enemies.fam8_math import FUNCTION, GRAPH, INTEGRAL, SERIES
        picks = (INTEGRAL.id, SERIES.id, GRAPH.id, FUNCTION.id)
        for i in range(n):
            summons(w, e, picks[i % len(picks)], 1)


register_boss(Zlo)
