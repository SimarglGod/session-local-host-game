# -*- coding: utf-8 -*-
"""Проверка боя с конкретным преподавателем: бот с пониженным входящим уроном дерётся N секунд.

    python tests/bosstest.py <этап 1..9> [секунд=60] [класс=spammer] [ботов=1] [карта=campus]
Печатает: время до победы/поражения, здоровье босса, число выпущенных снарядов, ошибки.
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from sgame import enemies, bosses  # noqa: F401,E402
from sgame.bots import Bots  # noqa: E402
from sgame.defs import EF_BOSS  # noqa: E402
from sgame.director import BOSS_HP  # noqa: E402
from sgame.enemies.core import ETYPES  # noqa: E402
from sgame.world import World  # noqa: E402


def main(stage, secs=60.0, cls='spammer', nbots=1, map_name='campus', god=0.05):
    w = World(map_name, seed=3)
    w.bots = Bots(w)
    w.player_dmg_mul = god
    for i in range(nbots):
        w.add_player('bot%d' % i, 'Бот-%d' % i, cls, bot=True)
    w.start()
    w.phase = 'wave'
    w.dir.wave = stage * 4 - 1          # следующая волна — босс этого этапа
    w.dir.sched = []
    w.dir.pend = []
    n = len(w.plist)
    w.dir.scale(n)
    w.dir.boss_order = [stage - 1]
    w.dir.boss_mods = [()]
    b = bosses.BOSSES[stage - 1]
    if b is None:
        print('преподаватель этапа %d не реализован' % stage)
        return 1
    tid = [d.id for d in ETYPES if (d.flags & EF_BOSS) and d.fam == stage - 1][0]
    x, y = w.dir.pick_spawn(500.0)
    e = w.spawn_enemy(tid, x, y, None, 0, hp_mul=BOSS_HP)
    b.start(w, e, ())
    boss = e
    maxb = 0
    maxeb = 0
    t0 = time.perf_counter()
    steps = 0
    while w.time < secs + 6.0 and w.phase == 'wave' and not boss.dead:
        w.step()
        steps += 1
        for p in w.plist:
            p.msgs.clear()
        maxb = max(maxb, len(w.pb))
        maxeb = max(maxeb, len(w.eb))
        w.fx = []
        w.pspawn = []
        w.pdespawn = []
    el = time.perf_counter() - t0
    print('%s: %s за %.1f с игры; здоровье босса %.0f / %.0f; макс. своих снарядов %d, чужих %d; врагов %d; шаг %.3f мс' % (
        b.name, 'ПОВЕРЖЕН' if boss.dead else 'жив', w.time - 6.0, max(0.0, boss.hp), boss.max_hp, maxb, maxeb,
        len(w.enemies), el / max(1, steps) * 1000))
    for p in w.plist:
        print('  %s: урон %.0f, лежал %d, убийств %d' % (p.name, p.dmg, p.downs, p.kills))
    return 0


if __name__ == '__main__':
    a = sys.argv[1:]
    main(int(a[0]) if a else 1, float(a[1]) if len(a) > 1 else 60.0, a[2] if len(a) > 2 else 'spammer',
         int(a[3]) if len(a) > 3 else 1, a[4] if len(a) > 4 else 'campus')
