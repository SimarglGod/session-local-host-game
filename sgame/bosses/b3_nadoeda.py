# -*- coding: utf-8 -*-
"""Этап III — Раздражение. Преподаватель: Надоеда (информационные системы и автоматизация).

Атаки: Блок-схемы, Ramus, Функциональные зависимости, Старые программные интерфейсы,
Программа не отвечает, TRACE MODE 6, 20-sim, Sila Union, Переделать задание, Изменение ТЗ.
Преподаватель всегда уязвим; все опасные области создаются через w.zone с телеграфом.
"""
import math

from ..defs import E_BOLT_E, E_PACKET, EF_DEAD, ENEMY
from ..enemies.fam2_isa import RAMUS, TRACE
from ..hazards import Z_CIRCLE, Z_LINE, Z_RECT, link_danger
from ..util import atan2, cos, sin
from .core import BossDef, fan, players, register_boss, rep, ring, summons

# правила, которые вводит «Изменение ТЗ»
TZ_RULES = (
    ('mirror', 'Схемы зеркалятся!'),
    ('fast', 'Процессы ускорились!'),
    ('double', 'Объём работ удвоен!'),
    ('reverse', 'Порядок операций изменён!'),
)


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _zone(w, e, shape, x, y, r, delay, dmg, kw=None, post=None, wr=None):
    """Опасная область с телеграфом.

    После «Изменения ТЗ» любая новая область предупреждает дополнительно: телеграф
    увеличен, рядом выводится метка, а по действующему правилу область дублируется
    (зеркальная копия или вторая, ослабленная).
    """
    rule = e.d.get('rule', '')
    if rule:
        delay = max(delay, 1.25)
    d = {}
    if post is not None:
        d['post'] = post
    extra = dict(kw) if kw else {}
    z = w.zone(shape, x, y, r, delay, dmg, ENEMY, src=e.ctx, kind=2, d=d, **extra)
    rr = wr if wr is not None else max(60.0, r)
    _warn(w, x, y, rr)
    if rule == 'mirror':
        t = e.tgt
        if t is not None:
            mx = 2.0 * t.x - x
            my = 2.0 * t.y - y
            w.zone(shape, mx, my, r, delay, dmg, ENEMY, src=e.ctx, kind=2, d={}, **extra)
            _warn(w, mx, my, rr)
    elif rule == 'double':
        w.zone(shape, x, y, r, delay, dmg * 0.6, ENEMY, src=e.ctx, kind=2, d={}, **extra)
    return z


# ---------------------------------------------------------------- атаки
def atk_flow(w, e, at, dt):
    """Блок-схемы: из прямоугольных блоков собирается схема, каждый блок опасен."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'fl' not in d:
        d['fl'] = {'blocks': [], 'fired': 0}
    st = d['fl']
    if not st['blocks']:
        t = e.tgt
        ox = t.x if t is not None else e.x
        oy = t.y if t is not None else e.y
        for i in range(4):
            a = w.rnd.random() * 6.283
            bx = ox + cos(a) * (110.0 + i * 60.0)
            by = oy + sin(a) * (110.0 + i * 60.0)
            ang = w.rnd.random() * math.pi
            _zone(w, e, Z_RECT, bx, by, 0.0, 1.5, e.dmg * 0.85,
                  {'w': 120.0, 'h': 80.0, 'ang': ang}, wr=95.0)
            st['blocks'].append((bx, by))
    if at > 1.8 and not st['fired']:
        st['fired'] = 1
        for (bx, by) in st['blocks']:
            ps = players(w)
            if not ps:
                break
            p = ps[0]
            a = atan2(p.y - by, p.x - bx)
            w.efire(E_PACKET, bx, by, cos(a) * 250.0, sin(a) * 250.0, e.dmg * 0.5,
                    src=e, ctx=e.ctx, life=2.8)
    return at > 3.3


def _link_blocks(w, e, blocks, life=9.0):
    """Соединяет блоки опасными связями."""
    links = []
    for i in range(len(blocks) - 1):
        a = blocks[i]
        b = blocks[i + 1]
        l = w.link(a, b, 'link_danger', ENEMY, life, 0.4, e.dmg * 0.5, link_danger, e.ctx, {'w': 16.0})
        links.append(l)
        _warn(w, (a.x + b.x) * 0.5, (a.y + b.y) * 0.5, 110.0)
    return links


def atk_ramus(w, e, at, dt):
    """Ramus: преподаватель ставит блоки и связывает их опасными связями."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'rm' not in d:
        d['rm'] = 1
        blocks = d.get('blocks')
        if blocks is None:
            blocks = d['blocks'] = []
        for i in range(3):
            a = w.rnd.random() * 6.283
            x = e.x + cos(a) * 210.0
            y = e.y + sin(a) * 210.0
            pos = w.nav.nearest_free(x, y, 18.0)
            if pos is None:
                continue
            blocks.append(w.spawn_enemy(RAMUS.id, pos[0], pos[1], e.ctx))
        d['links'] = _link_blocks(w, e, blocks)
        w.announce('Схема Ramus собрана')
    return at > 2.7


def _fd_next(w, e, pts, i):
    """Следующее звено цепочки функциональных зависимостей."""
    if i >= len(pts):
        return
    x, y = pts[i]

    def post(w2, z):
        _fd_next(w2, e, pts, i + 1)

    _zone(w, e, Z_CIRCLE, x, y, 88.0, 1.0, e.dmg * 0.8, post=post)


def atk_func(w, e, at, dt):
    """Функциональные зависимости: удар по одной позиции запускает следующий."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'fd' not in d:
        d['fd'] = 1
        pts = [(p.x, p.y) for p in players(w)] or [(e.x, e.y)]
        _fd_next(w, e, pts, 0)
    return at > 3.1


def atk_gui(w, e, at, dt):
    """Старые программные интерфейсы: на поле вылезают окна с кнопками."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'og' not in d:
        d['og'] = {'wins': [], 'fired': 0}
        st = d['og']
        t = e.tgt
        ox = t.x if t is not None else e.x
        oy = t.y if t is not None else e.y
        for i in range(4):
            bx = ox + (i % 2) * 215.0 - 107.0
            by = oy + (i // 2) * 170.0 - 85.0
            _zone(w, e, Z_RECT, bx, by, 0.0, 1.6, e.dmg * 0.7,
                  {'w': 185.0, 'h': 135.0, 'ang': 0.0}, wr=120.0)
            st['wins'].append((bx, by))
    st = d['og']
    if at > 1.9 and not st['fired']:
        st['fired'] = 1
        for (bx, by) in st['wins']:
            ps = players(w)
            if not ps:
                break
            p = ps[0]
            a = atan2(p.y - by, p.x - bx)
            w.efire(E_PACKET, bx, by, cos(a) * 240.0, sin(a) * 240.0, e.dmg * 0.6,
                    src=e, ctx=e.ctx, life=2.8)
    return at > 3.3


def atk_notresp(w, e, at, dt):
    """Программа не отвечает: на поле вылезают окна «не отвечает»."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'nr' not in d:
        d['nr'] = 0
        for i in range(6):
            x = e.x + w.rnd.uniform(-340.0, 340.0)
            y = e.y + w.rnd.uniform(-340.0, 340.0)
            _zone(w, e, Z_CIRCLE, x, y, 72.0, 1.9, e.dmg * 0.7)
    if at > 2.2 and not d['nr']:
        d['nr'] = 1
        ring(w, e, 26, w.rnd.random() * 6.283, E_PACKET, 255.0, e.dmg * 0.5)
    return at > 3.1


def atk_trace(w, e, at, dt):
    """TRACE MODE 6: модуль разворачивает вражеские автоматические установки."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'tm' not in d:
        d['tm'] = 1
        for i in range(2):
            a = w.rnd.random() * 6.283
            x = e.x + cos(a) * 230.0
            y = e.y + sin(a) * 230.0
            pos = w.nav.nearest_free(x, y, 20.0)
            if pos is not None:
                w.spawn_enemy(TRACE.id, pos[0], pos[1], e.ctx)
        _warn(w, e.x, e.y, 270.0)
    if rep(e, 'tb', 0.7, at):
        fan(w, e, e.ang, 5, 0.22, E_BOLT_E, 300.0, e.dmg * 0.55)
    return at > 3.1


def atk_sim20(w, e, at, dt):
    """20-sim: двадцать быстрых выстрелов по расширяющейся спирали."""
    e.vx = e.vy = 0.0
    d = e.d
    if 's20' not in d:
        d['s20'] = {'i': 0, 'ang': w.rnd.random() * 6.283}
    st = d['s20']
    if rep(e, 's20', 0.075, at) and st['i'] < 20:
        i = st['i']
        st['i'] += 1
        a = st['ang'] + i * 0.29
        w.efire(E_PACKET, e.x + cos(a) * e.r, e.y + sin(a) * e.r, cos(a) * 285.0, sin(a) * 285.0,
                e.dmg * 0.45, src=e, ctx=e.ctx, life=2.6)
    return at > 2.5


def atk_sila(w, e, at, dt):
    """Sila Union: объединение связей — несколько лучей одновременно."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'sl' not in d:
        n = 4 if d.get('rule') == 'fast' else 3
        d['sl'] = {'ang': e.ang, 'n': n, 'fired': 0}
        st = d['sl']
        for i in range(n):
            a = st['ang'] + (i - (n - 1) * 0.5) * 0.5
            _zone(w, e, Z_LINE, e.x, e.y, 620.0, 1.2, e.dmg * 0.35, {'w': 40.0, 'ang': a}, wr=120.0)
    st = d['sl']
    if at > 1.3 and not st['fired']:
        st['fired'] = 1
        for i in range(st['n']):
            a = st['ang'] + (i - (st['n'] - 1) * 0.5) * 0.5
            w.beam(ENEMY, e.x, e.y, e.x + cos(a) * 620.0, e.y + sin(a) * 620.0, 34.0, e.dmg * 0.55,
                   e.ctx, kind=2, life=1.4, iv=0.1, src=e)
    return at > 3.1


def atk_redo(w, e, at, dt):
    """Переделать задание: преподаватель перестраивает уничтожаемую схему."""
    e.vx = e.vy = 0.0
    d = e.d
    if 'rd' not in d:
        d['rd'] = 1
        w.announce('Переделать задание!')
        _warn(w, e.x, e.y, 330.0)
        for l in d.get('links', ()):          # старые связи сносим
            l.life = 0.0
        d['links'] = []
        blocks = [b for b in d.get('blocks', ()) if not (b.fl & EF_DEAD)]
        while len(blocks) < 3:
            a = w.rnd.random() * 6.283
            x = e.x + cos(a) * 210.0
            y = e.y + sin(a) * 210.0
            pos = w.nav.nearest_free(x, y, 18.0)
            if pos is None:
                break
            blocks.append(w.spawn_enemy(RAMUS.id, pos[0], pos[1], e.ctx))
        d['blocks'] = blocks
        d['links'] = _link_blocks(w, e, blocks, 8.0)
    return at > 2.7


def atk_tz(w, e, at, dt):
    """Изменение ТЗ: внезапная смена правил текущих атак.

    Перед изменением — крупное визуальное предупреждение и звуковой сигнал (объявление).
    После изменения новые опасные области предупреждают дополнительно.
    """
    e.vx = e.vy = 0.0
    d = e.d
    if 'tz' not in d:
        d['tz'] = 1
        n = d.get('tzn', 0) + 1
        d['tzn'] = n
        rule, text = TZ_RULES[(n - 1) % len(TZ_RULES)]
        d['rule'] = rule
        w.announce('ИЗМЕНЕНИЕ ТЗ! ' + text)
        _warn(w, e.x, e.y, 640.0)
        for p in players(w):
            _warn(w, p.x, p.y, 190.0)
    if at > 1.5 and 'tz2' not in d:
        d['tz2'] = 1
        for p in players(w):
            x = p.x + p.vx * 0.4
            y = p.y + p.vy * 0.4
            _zone(w, e, Z_CIRCLE, x, y, 96.0, 1.6, e.dmg * 0.9)
    return at > 3.3


class Nadoeda(BossDef):
    stage = 2
    key = 'nadoeda'
    name = 'Надоеда'
    discipline = 'информационные системы и автоматизация'
    r = 60.0
    spd = 92.0
    dmg = 28.0
    color = '#6aa9ff'
    rest = 1.5
    keep = 270.0
    attacks = {'flow': (atk_flow, 3.4), 'ramus': (atk_ramus, 2.8), 'func': (atk_func, 3.2),
               'gui': (atk_gui, 3.4), 'nr': (atk_notresp, 3.2), 'tm': (atk_trace, 3.2),
               'sim20': (atk_sim20, 2.6), 'sila': (atk_sila, 3.2), 'redo': (atk_redo, 2.8),
               'tz': (atk_tz, 3.4)}

    def rate(self, w, e):
        """Правило «Процессы ускорились» сокращает паузы между атаками."""
        r = 1.0 + 0.5 * (1.0 - (e.hp / e.max_hp if e.max_hp > 0.0 else 1.0))
        if e.d.get('rule') == 'fast':
            r *= 1.2
        return r

    def rotation(self, w, e):
        """Порядок атак; «Переделать задание» — каждый третий заход, «Изменение ТЗ» — по порогу здоровья."""
        d = e.d
        frac = e.hp / e.max_hp if e.max_hp > 0.0 else 1.0
        base = ('flow', 'ramus', 'func', 'gui', 'nr', 'tm', 'sim20', 'sila')
        if d.get('rule') == 'reverse':
            base = tuple(reversed(base))
        if d['seq'] % 3 == 2:
            base = base + ('redo',)
        if frac < 0.7 and 'tz1' not in d['done']:
            d['done'].add('tz1')
            return ('tz',) + base
        if frac < 0.4 and 'tz2' not in d['done']:
            d['done'].add('tz2')
            return ('tz',) + base
        return base

    def summon(self, w, e, n):
        """Модификатор «Призыв противников»: ставит блоки Ramus."""
        summons(w, e, RAMUS.id, n)


register_boss(Nadoeda)
