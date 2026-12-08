# -*- coding: utf-8 -*-
"""Этап I — Спокойствие. Преподаватель: Шизик (физика, конспирология, рептилоиды)."""
import math

from ..defs import E_BIG, E_MATH, E_SHOT
from ..enemies.fam0_physics import REPT
from ..util import atan2, cos, sin
from .core import (BossDef, fan, grav_pull, register_boss, rep, ring, summons, zone_circle, zone_sector,
                   zones_on_players)

QUIZ = (
    ('Сила тяжести направлена...', ('вниз', 'вверх', 'вбок', 'по диагонали')),
    ('Ускорение свободного падения (м/с²)?', ('9,8', '3,14', '42', '100')),
    ('Что измеряется в ньютонах?', ('сила', 'масса', 'энергия', 'время')),
    ('Скорость света (км/с)?', ('300 000', '30 000', '3 000', '3 000 000')),
    ('Первый закон Ньютона — это...', ('закон инерции', 'закон Ома', 'закон Архимеда', 'закон Гесса')),
    ('Что тяжелее: килограмм ваты или килограмм железа?', ('одинаково', 'вата', 'железо', 'зависит от формы')),
    ('Единица измерения энергии?', ('джоуль', 'ватт', 'паскаль', 'тесла')),
    ('Зачем рептилоид пришёл на лекцию?', ('греться', 'сдавать', 'спать', 'кусаться')),
)


def atk_fan(w, e, at, dt):
    """Веер снарядов на тему физики: три прицельных веера с качанием."""
    if rep(e, 'f', 0.55, at):
        t = e.tgt
        sw = 0.22 * (1 if int(at / 0.55) % 2 else -1)
        if t is not None:
            a = atan2(t.y - e.y, t.x - e.x) + sw
            fan(w, e, a, 7, 0.15, E_SHOT if int(at) % 2 else E_MATH, 250.0, e.dmg * 0.6)
    return at > 3.4


def atk_fall(w, e, at, dt):
    """Свободное падение: предупреждаемые области под игроками и вокруг них."""
    if rep(e, 'z', 0.95, at):
        zones_on_players(w, e, 95.0, 1.15, e.dmg * 1.4, kind=1)
        for _ in range(5):
            a = w.rnd.random() * 6.283
            r = w.rnd.uniform(140.0, 520.0)
            zone_circle(w, e, e.x + cos(a) * r, e.y + sin(a) * r, 80.0, 1.5, e.dmg * 1.2, kind=1)
    return at > 2.9


def atk_grav(w, e, at, dt):
    """Гравитационное притяжение с последующим импульсом."""
    if e.d.get('g') is None:
        e.d['g'] = grav_pull(w, e, 440.0, 150.0, 2.2)
        w.fx.append(('warn', e.x, e.y, 440.0, 3))
    if at > 2.2:
        ring(w, e, 30, w.rnd.random(), E_BIG, 300.0, e.dmg * 0.9)
        e.d['g'] = None
        return True
    return False


def atk_summon(w, e, at, dt):
    """Призыв рептилоидов."""
    if at < 0.1 and 's' not in e.d['rep']:
        e.d['rep']['s'] = 1.0
        e.tele = 0.3
    if rep(e, 'q', 0.5, at):
        summons(w, e, REPT.id, 3)
    return at > 1.6


def atk_quiz(w, e, at, dt):
    """Школьный вопрос: четыре сектора, три «неправильных» бьют после предупреждения."""
    if 'qz' not in e.d:
        q, ans = QUIZ[w.rnd.randrange(len(QUIZ))]
        ok = w.rnd.randrange(4)
        off = w.rnd.random() * 6.283
        e.d['qz'] = (off, ok)
        e.vx = e.vy = 0.0
        w.fx.append(('quiz', e.x, e.y, 520.0, q, ans, ok, off))
        for i in range(4):
            if i == ok:
                continue
            a = off + i * math.pi / 2
            zone_sector(w, e, e.x, e.y, 520.0, a, math.pi / 2 * 0.97, 2.6, e.dmg * 1.8, kind=2)
            w.fx.append(('warn', e.x + math.cos(a) * 300.0, e.y + math.sin(a) * 300.0, 120.0, 2))
    if at > 3.0:
        del e.d['qz']
        return True
    return False


class Shizik(BossDef):
    stage = 0
    key = 'shizik'
    name = 'Шизик'
    discipline = 'физика'
    r = 58.0
    spd = 86.0
    dmg = 22.0
    color = '#7bd88f'
    rest = 1.7
    keep = 280.0
    attacks = {'fan': (atk_fan, 3.5), 'fall': (atk_fall, 3.0), 'grav': (atk_grav, 2.3),
               'summon': (atk_summon, 1.7), 'quiz': (atk_quiz, 3.1)}

    def rotation(self, w, e):
        if e.hp < e.max_hp * 0.5:
            return ('fan', 'fall', 'quiz', 'grav', 'fan', 'summon')
        return ('fan', 'fall', 'quiz', 'grav', 'summon')

    def summon(self, w, e, n):
        summons(w, e, REPT.id, n)


register_boss(Shizik)
