# -*- coding: utf-8 -*-
"""Быстрая проверка ядра: один бот проходит несколько волн на карте «Корпус».

    python tests/smoke.py [число ботов] [номер волны, до которой идти]
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from sgame import enemies, bosses  # noqa: F401,E402  (регистрация контента)
from sgame.bots import Bots  # noqa: E402
from sgame.classes.base import CLASS_ORDER  # noqa: E402
from sgame.world import World  # noqa: E402


def main(nbots=1, max_wave=6, map_name='campus', cls='spammer', quiet=False, god=1.0):
    w = World(map_name, seed=1)
    w.bots = Bots(w)
    w.player_dmg_mul = god
    for i in range(nbots):
        bot_class = CLASS_ORDER[i % len(CLASS_ORDER)] if cls == 'mixed' else cls
        w.add_player('bot%d' % i, 'Бот-%d' % i, bot_class, bot=True)
    w.start()
    t0 = time.perf_counter()
    steps = 0
    max_e = 0
    max_b = 0
    last_wave = 0
    while w.phase not in ('victory', 'defeat') and w.dir.wave < max_wave:
        w.step()
        steps += 1
        for p in w.plist:
            p.msgs.clear()
        if len(w.enemies) > max_e:
            max_e = len(w.enemies)
        nb = len(w.pb) + len(w.eb)
        if nb > max_b:
            max_b = nb
        if w.dir.wave != last_wave and not quiet:
            last_wave = w.dir.wave
            print('волна %d: этап %d, врагов %d, снарядов %d, фаза %s' % (w.dir.wave, w.dir.stage + 1, len(w.enemies), nb, w.phase), flush=True)
        w.fx = []
        w.pspawn = []
        w.pdespawn = []
    el = time.perf_counter() - t0
    print('итог: фаза %s, волна %d, время игры %.1f с, шагов %d, ср. шаг %.3f мс, макс. врагов %d, макс. снарядов %d'
          % (w.phase, w.dir.wave, w.time, steps, el / max(1, steps) * 1000, max_e, max_b))
    for p in w.plist:
        print('  %s: убийств %d, урон %.0f, лежал %d, улучшений %d, кошелёк %d' % (
            p.name, p.kills, p.dmg, p.downs, len(p.up_list), p.wallet))
    if w.devs:
        print('  разработчик: %.0f / %.0f' % (w.devs[0].hp, w.devs[0].max_hp))
    print('  проектов сдано: %d, прогресс %.1f / %.1f' % (w.proj.done, w.proj.prog, w.proj.need))
    return w


if __name__ == '__main__':
    a = sys.argv[1:]
    main(int(a[0]) if a else 1, int(a[1]) if len(a) > 1 else 6, a[2] if len(a) > 2 else 'campus',
         a[3] if len(a) > 3 else 'spammer', god=float(a[4]) if len(a) > 4 else 1.0)
