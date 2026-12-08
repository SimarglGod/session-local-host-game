# -*- coding: utf-8 -*-
"""Стресс-замер СТАРОЙ версии (session-game-original/server.py).

Показывает, как время шага и размер снимка старой симуляции растут
с числом противников и снарядов. Запуск:
    python bench/old_stress.py
"""
import importlib.util
import json
import os
import random
import statistics
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
OLD = os.path.join(os.path.dirname(os.path.dirname(HERE)), 'session-game-original', 'server.py')

spec = importlib.util.spec_from_file_location('old_server', OLD)
S = importlib.util.module_from_spec(spec)
spec.loader.exec_module(S)

S.MAX_ENEMIES = 100000


def pct(vals, q):
    vals = sorted(vals)
    if not vals:
        return 0.0
    i = min(len(vals) - 1, int(len(vals) * q))
    return vals[i]


def run(n_enemies, n_pb, n_eb, steps=400, players=1):
    g = S.Game()
    g.rand.seed(7)
    for _ in range(players):
        g.add_bot()
    g.start()
    g.phase = 'wave'
    g.wave = 12
    g.sched = []
    g.pending = []
    g.hp_mult = 1000.0   # враги не умирают, чтобы нагрузка держалась ровной
    rnd = random.Random(3)
    for _ in range(n_enemies):
        x = rnd.uniform(200, S.WORLD_W - 200)
        y = rnd.uniform(200, S.WORLD_H - 200)
        g.spawn_enemy(x, y, rnd.choice((0, 0, 1, 1, 3, 4)))  # без «Справки»: она взрывается и выжигает соседей
    step_t = []
    snap_t = []
    sizes = []
    nid = [10 ** 7]

    def refill():
        while len(g.bullets) < n_pb:
            a = rnd.random() * 6.283
            g.bullets.append([rnd.uniform(100, S.WORLD_W - 100), rnd.uniform(100, S.WORLD_H - 100),
                              rnd.uniform(-400, 400), rnd.uniform(-400, 400), 1, 0.0, 0, 0.9, [], False, False, nid[0]])
            nid[0] += 1
        while len(g.ebullets) < n_eb:
            a = rnd.random() * 6.283
            g.ebullets.append([rnd.uniform(100, S.WORLD_W - 100), rnd.uniform(100, S.WORLD_H - 100),
                               rnd.uniform(-200, 200), rnd.uniform(-200, 200), 0.0, 4.0, 7, 1, nid[0]])
            nid[0] += 1

    for i in range(steps):
        refill()
        for q in g.players.values():   # бот не умирает, иначе игра встанет в «поражение»
            q.hp = q.max_hp
            q.downed = False
            q.inv = 1.0
        g.pickups = []
        t0 = time.perf_counter()
        g.step()
        step_t.append(time.perf_counter() - t0)
        g.events = []
        for p in g.players.values():
            p.msgs.clear()
        if i % 10 == 0:
            t1 = time.perf_counter()
            snap = g.snapshot()
            data = json.dumps(snap, separators=(',', ':'), ensure_ascii=False).encode('utf-8')
            snap_t.append(time.perf_counter() - t1)
            sizes.append(len(data))
    return {
        'enemies': len(g.enemies), 'pb': len(g.bullets), 'eb': len(g.ebullets),
        'step_ms': statistics.mean(step_t) * 1000, 'p95': pct(step_t, 0.95) * 1000, 'p99': pct(step_t, 0.99) * 1000,
        'max': max(step_t) * 1000, 'snap_ms': statistics.mean(snap_t) * 1000,
        'snap_kb': statistics.mean(sizes) / 1024, 'snap_kb_s': statistics.mean(sizes) / 1024 * S.TICK ** -1,
    }


if __name__ == '__main__':
    print('%-28s %8s %8s %8s %8s %8s %10s %12s' % ('сценарий', 'враги', 'свои', 'чужие', 'шаг мс', 'p99 мс', 'снимок мс', 'снимок КБ/с'))
    cases = [
        ('штатный максимум (130 врагов)', 130, 60, 120, 1),
        ('A: 100 врагов, 500 снарядов', 100, 200, 300, 1),
        ('B: 300 врагов, 2000 снарядов', 300, 800, 1200, 4),
        ('C: 500 врагов, 5000 снарядов', 500, 2000, 3000, 8),
        ('D: 1000 врагов, 10000 снарядов', 1000, 4000, 6000, 8),
    ]
    only = sys.argv[1] if len(sys.argv) > 1 and not sys.argv[1].startswith('--') else ''
    if '--profile' in sys.argv:
        # профиль шага и снимка выбранного сценария: где именно тратится время старой версии
        import cProfile
        import pstats
        for name, ne, npb, neb, pl in cases:
            if only and only not in name:
                continue
            pr = cProfile.Profile()
            pr.enable()
            run(ne, npb, neb, steps=200, players=pl)
            pr.disable()
            print('профиль сценария «%s» (шаг + снимок), первые 14 функций по собственному времени:' % name)
            pstats.Stats(pr).sort_stats('tottime').print_stats(14)
    else:
        for name, ne, npb, neb, pl in cases:
            if only and only not in name:
                continue
            r = run(ne, npb, neb, players=pl)
            print('%-28s %8d %8d %8d %8.2f %8.2f %10.2f %12.0f' % (
                name, r['enemies'], r['pb'], r['eb'], r['step_ms'], r['p99'], r['snap_ms'], r['snap_kb_s']), flush=True)
