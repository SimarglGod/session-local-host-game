# -*- coding: utf-8 -*-
"""Диагностика зависаний: прогон с дампом стека через 20 с после старта заданной волны."""
import faulthandler
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
faulthandler.dump_traceback_later(20, exit=True)

from sgame import enemies, bosses  # noqa: F401,E402
from sgame.bots import Bots  # noqa: E402
from sgame.world import World  # noqa: E402

w = World('campus', seed=1)
w.bots = Bots(w)
w.player_dmg_mul = float(sys.argv[2]) if len(sys.argv) > 2 else 0.05
p = w.add_player('bot0', 'Бот-0', 'spammer', bot=True)
w.start()
skip = int(sys.argv[1]) if len(sys.argv) > 1 else 0
last = 0
t0 = time.perf_counter()
while w.phase not in ('victory', 'defeat') and w.dir.wave < 6:
    w.step()
    for q in w.plist:
        q.msgs.clear()
    if w.dir.wave != last:
        last = w.dir.wave
        if last <= skip:
            continue
        print('волна %d: врагов %d, снарядов %d/%d, зон %d, областей %d, очередь %d, улучшения: %s' % (
            last, len(w.enemies), len(w.pb), len(w.eb), len(w.zones), len(w.areas), len(w.evq),
            ' '.join('%s×%d' % (k, v) for k, v in p.ups.items())), flush=True)
    w.fx = []
    w.pspawn = []
    w.pdespawn = []
    if w.time > 60.0 * 40:
        break
print('готово: волна %d, время %d с' % (w.dir.wave, w.time))
print({k: round(v, 2) for k, v in w.prof.items()})
