# -*- coding: utf-8 -*-
"""Этап I — Спокойствие. Преподаватель: Шизик (физика).

Противники: рептилоид, летающая тарелка, антилев, космохлам, неудачный запуск (+ обломки).
"""
from ..defs import E_SHOT, EF_GHOST, EF_NOCONTACT
from .core import bomber, chase, drifter, enemy, ranged, seeker, splitter_death

REPT = enemy('reptiloid', 'Рептилоид', 0, 26.0, 150.0, 11.0, 8.0, chase, cost=1.0, prog=1.0, cur=1, role='swarm')
UFO = enemy('ufo', 'Летающая тарелка', 0, 34.0, 112.0, 14.0, 9.0, ranged, cost=1.7, prog=1.6, cur=2, role='ranged',
            rmin=230.0, rmax=470.0, cd=2.4, n=3, spread=0.16, pspd=250.0, kind=E_SHOT, strafe=0.6)
ANTILEV = enemy('antilev', 'Антилев', 0, 40.0, 136.0, 13.0, 26.0, bomber, cost=1.9, prog=1.8, cur=2, role='special',
                flags=EF_NOCONTACT, fuse=0.95, rad=120.0, pdmg=26.0, trig=28.0)
DEBRIS = enemy('debris', 'Обломок', 0, 10.0, 175.0, 7.0, 4.0, chase, cost=0.0, prog=0.0, cur=0, role='swarm')
JUNK = enemy('spacejunk', 'Космохлам', 0, 95.0, 62.0, 24.0, 14.0, drifter, cost=2.6, prog=2.6, cur=3, role='elite',
             flags=EF_GHOST, debris=DEBRIS.id, debris_cd=3.0, debris_max=4, on_death=splitter_death(3, DEBRIS.id, 1.0))
ROCKET = enemy('badlaunch', 'Неудачный запуск', 0, 30.0, 185.0, 10.0, 16.0, seeker, cost=2.2, prog=2.0, cur=2,
               role='siege', tmode='dev', dev_dmg=110.0, rad=120.0, edmg=30.0)
