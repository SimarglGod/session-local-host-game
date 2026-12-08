# -*- coding: utf-8 -*-
"""Этап VIII — Адская пытка. Преподаватель: Жирный самородок (цифровая обработка сигналов).

Атаки преподавателя:
  * АЧХ — изменение мощности и амплитуды;
  * ФЧХ — задержки атак;
  * ЛАЧХ — различные полосы интенсивности;
  * Весовая функция — затухающие повторные воздействия;
  * Фазовая плоскость — сложные замкнутые траектории;
  * Модули обработки сигналов;
  * Ослабление союзных атак в отдельных областях;
  * Спектральный хаос;
  * Взор — накапливает внимание к отдельному игроку;
  * Административный ресурс — создаёт защитные модули;
  * Разбирайтесь самостоятельно — краткая демонстрация перед полноценной атакой.

Преподаватель всегда уязвим, неуязвимых фаз нет; все опасные области создаются через
w.zone с телеграфом. Часть снарядов — кукурузные палочки «Кузя Лакомкин» (E_CORN).
Визуально: большая аморфная фигура (клиент рисует по цвету семейства и радиусу).
"""
import math

from ..defs import E_CORN, E_SHOT, E_SMALL, ENEMY
from ..enemies.fam7_dsp import MODULE, SIGNAL
from ..hazards import area_weaken
from ..util import atan2, cos, sin
from .core import BossDef, fan, register_boss, rep, ring, summons, zone_circle


def _warn(w, x, y, r, mode=2):
    if len(w.fx) < 320:
        w.fx.append(('warn', x, y, r, mode))


def _focus(w, e):
    """Игрок, на которого направлено внимание (механика «Взор»)."""
    d = e.d
    pid = d.get('mark')
    if pid is not None:
        for p in w.plist:
            if p.id == pid and not p.downed and not p.dead and p.online:
                return p
    return e.tgt


# ------------------------------------------------------------------ вспомогательные «снаряды»
def _spin_tick(rate):
    """Снаряд медленно поворачивается — так получаются полосы интенсивности."""
    def tick(w, p, dt):
        a = rate * dt
        ca = math.cos(a)
        sa = math.sin(a)
        vx = p.vx
        vy = p.vy
        p.vx = vx * ca - vy * sa
        p.vy = vx * sa + vy * ca
    return tick


def _lissajous_tick(ax, ay, fa, fb):
    """Снаряд идёт по замкнутой кривой (фигура Лиссажу) — «фазовая плоскость»."""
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


def _delay_tick(e, delay, n):
    """Снаряд «перезванивает» через задержку: появляется залп по цели."""
    def tick(w, p, dt):
        d = p.d
        if d is None or d.get('done'):
            return
        if p.age < delay:
            return
        d['done'] = True
        t = e.tgt
        if t is None:
            return
        a = atan2(t.y - p.y, t.x - p.x)
        for i in range(n):
            aa = a + (i - (n - 1) * 0.5) * 0.22
            w.efire(p.kind, p.x, p.y, cos(aa) * 260.0, sin(aa) * 260.0, p.dmg * 0.75,
                    src=e, ctx=p.ctx, r=p.r * 0.8, life=2.4)
    return tick


# ------------------------------------------------------------------ АЧХ
def atk_achh(w, e, at, dt):
    """АЧХ: от залпа к залпу растёт и амплитуда (число снарядов), и мощность (урон)."""
    if rep(e, 'ach', 1.15, at):
        step = min(2, int(at / 1.15))
        n = (10, 14, 18)[step]
        spd = (205.0, 235.0, 270.0)[step]
        dmg = e.dmg * (0.45, 0.62, 0.8)[step]
        ring(w, e, n, w.rnd.random() * 6.283, E_CORN if step == 2 else E_SHOT, spd, dmg)
        _warn(w, e.x, e.y, 380.0, 2)
    return at > 3.8


# ------------------------------------------------------------------ ФЧХ
def atk_fchh(w, e, at, dt):
    """ФЧХ: атаки с задержкой — кукурузные палочки «перезванивают» через 1–2 с."""
    if rep(e, 'fch', 1.35, at):
        for i in range(4):
            a = e.ang + i * 1.5708 + w.rnd.uniform(-0.25, 0.25)
            w.efire(E_CORN, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 185.0, sin(a) * 185.0, e.dmg * 0.5,
                    src=e, ctx=e.ctx, life=4.0,
                    d={'tick': _delay_tick(e, 0.9 + i * 0.25, 3)})
        _warn(w, e.x, e.y, 300.0, 1)
    return at > 4.2


# ------------------------------------------------------------------ ЛАЧХ
def atk_lachh(w, e, at, dt):
    """ЛАЧХ: три полосы интенсивности — кольца с разной скоростью вращения."""
    if rep(e, 'lach', 1.0, at):
        for i in range(3):
            a = at * 0.9 + i * 2.0944
            w.efire(E_SHOT, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 235.0, sin(a) * 235.0, e.dmg * 0.5,
                    src=e, ctx=e.ctx, life=3.4,
                    d={'tick': _spin_tick(0.9 + i * 0.55)})
    return at > 4.3


# ------------------------------------------------------------------ Весовая функция
def atk_weight(w, e, at, dt):
    """Весовая функция: пять волн подряд, каждая слабее предыдущей."""
    if rep(e, 'wt', 0.85, at):
        i = min(4, int(at / 0.85))
        dmg = e.dmg * max(0.2, 0.85 - i * 0.13)
        ring(w, e, 8 + i * 2, at * 0.7, E_SHOT, 265.0 - i * 12.0, dmg)
        _warn(w, e.x, e.y, 320.0, 1)
    return at > 4.7


# ------------------------------------------------------------------ Фазовая плоскость
def atk_phase_plane(w, e, at, dt):
    """Фазовая плоскость: снаряды идут по сложным замкнутым траекториям."""
    if rep(e, 'pp', 1.2, at):
        for i in range(6):
            a = i * 1.0472 + at * 0.6
            w.efire(E_CORN if i % 3 == 0 else E_SHOT, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * 195.0, sin(a) * 195.0, e.dmg * 0.55,
                    src=e, ctx=e.ctx, life=4.2,
                    d={'tick': _lissajous_tick(150.0, 85.0, 1.0, 2.0)})
        _warn(w, e.x, e.y, 340.0, 2)
    return at > 4.4


# ------------------------------------------------------------------ Модули обработки сигналов
def atk_modules(w, e, at, dt):
    """Модули обработки сигналов: преподаватель ставит модули, которые ведут огонь."""
    d = e.d
    if at < 0.05:
        d['mods'] = []
        for i in range(2):
            a = e.ang + i * math.pi
            x = e.x + cos(a) * 185.0
            y = e.y + sin(a) * 185.0
            pos = w.nav.nearest_free(x, y, 16.0)
            if pos is None:
                continue
            d['mods'].append(w.spawn_enemy(SIGNAL.id, pos[0], pos[1], e.ctx))
        _warn(w, e.x, e.y, 270.0, 2)
    if rep(e, 'mo', 0.95, at):
        fan(w, e, e.ang, 5, 0.2, E_SHOT, 255.0, e.dmg * 0.45)
    return at > 3.8


# ------------------------------------------------------------------ Ослабление союзных атак
def atk_weaken(w, e, at, dt):
    """Ослабление союзных атак: области, где снаряды игроков теряют силу."""
    d = e.d
    if at < 0.05:
        d['wk'] = []
        for i in range(3):
            a = i * 2.0944
            x = e.x + cos(a) * 250.0
            y = e.y + sin(a) * 250.0
            d['wk'].append(w.area('weaken', x, y, 190.0, 4.4, 0.1, ENEMY, area_weaken,
                                  power=0.5, src=e.ctx))
            _warn(w, x, y, 190.0, 3)
    if rep(e, 'wk', 1.05, at):
        zone_circle(w, e, e.x, e.y, 155.0, 0.9, e.dmg * 0.8, kind=1)
    return at > 4.3


# ------------------------------------------------------------------ Спектральный хаос
def atk_chaos(w, e, at, dt):
    """Спектральный хаос: плотный хаотичный обстрел во все стороны."""
    if rep(e, 'ch', 0.22, at):
        for _ in range(3):
            a = w.rnd.random() * 6.283
            spd = w.rnd.uniform(150.0, 300.0)
            w.efire(E_SMALL, e.x + cos(a) * e.r, e.y + sin(a) * e.r,
                    cos(a) * spd, sin(a) * spd, e.dmg * 0.4,
                    src=e, ctx=e.ctx, life=3.4)
    return at > 3.7


# ------------------------------------------------------------------ Взор
def atk_blast(w, e, at, dt):
    """Взор: преподаватель копит внимание к отдельному игроку и давит именно на него."""
    d = e.d
    p = _focus(w, e)
    if p is None:
        return at > 1.5
    if at < 0.05:
        d['mark'] = p.id
        w.announce('ВЗОР: ' + p.name)
        w.add_status(p, 'mark', 1.0, 9.0, None, set=True)
        w.fx.append(('text', p.x, p.y - 46.0, 'ВЗОР', 1))
        _warn(w, p.x, p.y, 150.0, 2)
    att = min(1.0, d.get('att', 0.0) + dt / 3.2)
    d['att'] = att
    if rep(e, 'bl', 0.8, at):
        a = atan2(p.y - e.y, p.x - e.x)
        spread = 0.34 * (1.0 - att) + 0.05
        for i in range(3):
            w.enemy_shot(e, E_CORN, a + w.rnd.uniform(-spread, spread),
                         290.0 + 70.0 * att, dmg=e.dmg * 0.55 * (1.0 + 0.4 * att), life=2.8)
        _warn(w, p.x, p.y, 95.0, 2)
    if at > 3.7:
        d['att'] = 0.25
        return True
    return False


# ------------------------------------------------------------------ Административный ресурс
def atk_adminres(w, e, at, dt):
    """Административный ресурс: создаёт защитные модули, прикрывающие преподавателя."""
    d = e.d
    if at < 0.05:
        d['am'] = []
        for i in range(3):
            a = i * 2.0944
            x = e.x + cos(a) * 160.0
            y = e.y + sin(a) * 160.0
            pos = w.nav.nearest_free(x, y, 16.0)
            if pos is None:
                continue
            d['am'].append(w.spawn_enemy(MODULE.id, pos[0], pos[1], e.ctx))
        w.announce('Административный ресурс!')
        _warn(w, e.x, e.y, 320.0, 3)
    if rep(e, 'am', 1.15, at):
        fan(w, e, e.ang, 4, 0.26, E_CORN, 235.0, e.dmg * 0.5)
    return at > 4.0


# ------------------------------------------------------------------ Разбирайтесь самостоятельно
def atk_figure(w, e, at, dt):
    """Разбирайтесь самостоятельно: сначала демонстрация схемы, потом полноценная атака."""
    d = e.d
    if at < 0.05:
        d['fg'] = []
        for _ in range(3):
            a = w.rnd.random() * 6.283
            r = w.rnd.uniform(160.0, 390.0)
            x = e.x + cos(a) * r
            y = e.y + sin(a) * r
            d['fg'].append((x, y))
            _warn(w, x, y, 105.0, 2)
        w.announce('Разбирайтесь самостоятельно')
    if rep(e, 'fgd', 0.5, at) and at < 2.2:
        for (x, y) in d.get('fg', ()):
            a = atan2(y - e.y, x - e.x)
            w.enemy_shot(e, E_CORN, a, 175.0, dmg=e.dmg * 0.25, life=3.0)
    if at > 2.4 and not d.get('fg_act'):
        d['fg_act'] = True
        for (x, y) in d.get('fg', ()):
            zone_circle(w, e, x, y, 100.0, 0.85, e.dmg * 0.9, kind=2)
        ring(w, e, 14, w.rnd.random() * 6.283, E_CORN, 225.0, e.dmg * 0.6)
    if at > 4.0:
        d.pop('fg', None)
        d.pop('fg_act', None)
        return True
    return False


# ------------------------------------------------------------------ преподаватель
class Samorodok(BossDef):
    stage = 7
    key = 'samorodok'
    name = 'Жирный самородок'
    discipline = 'цифровая обработка сигналов'
    r = 70.0
    spd = 86.0
    dmg = 26.0
    scale = 1.12
    color = '#e0a458'
    rest = 1.4
    keep = 300.0
    attacks = {'achh': (atk_achh, 3.9), 'fchh': (atk_fchh, 4.3), 'lachh': (atk_lachh, 4.4),
               'weight': (atk_weight, 4.8), 'phase': (atk_phase_plane, 4.5),
               'modules': (atk_modules, 3.9), 'weaken': (atk_weaken, 4.4),
               'chaos': (atk_chaos, 3.8), 'blast': (atk_blast, 3.8),
               'adminres': (atk_adminres, 4.1), 'figure': (atk_figure, 4.1)}

    def setup(self, w, e):
        """Запоминаем исходный урон: «Взор» меняет давление, а не базовую силу."""
        e.d['dmg0'] = e.dmg
        e.d['mark'] = None
        e.d['att'] = 0.0

    def rotation(self, w, e):
        """Порядок атак: чем меньше здоровья, тем больше разных механик."""
        frac = e.hp / e.max_hp if e.max_hp > 0.0 else 1.0
        base = ('achh', 'fchh', 'lachh', 'weight', 'phase', 'chaos', 'figure')
        if frac < 0.8:
            base = ('achh', 'fchh', 'lachh', 'weight', 'phase', 'modules', 'chaos',
                    'blast', 'figure')
        if frac < 0.5:
            base = base + ('weaken', 'adminres')
        return base

    def summon(self, w, e, n):
        """Призыв: обработчики сигналов из семейства этапа."""
        from ..enemies.fam7_dsp import HARMONIC, IMPULSE, NOISE
        picks = (IMPULSE.id, HARMONIC.id, NOISE.id)
        for i in range(n):
            summons(w, e, picks[i % len(picks)], 1)


register_boss(Samorodok)
