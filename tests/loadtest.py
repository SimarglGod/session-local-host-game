# -*- coding: utf-8 -*-
"""Нагрузочные тесты сервера: сценарии A–D из спецификации и классовые стресс-тесты.

    python tests/loadtest.py [A B C D] [--secs 60] [--classes] [--mixed-build]

Сценарий держит заданное число противников и снарядов (песочница, противники не умирают),
измеряет время тика (среднее, медиана, p95, p99, максимум), время и размер снимка состояния,
трафик на одного клиента и память Python.
"""
import gc
import os
import statistics
import sys
import time
import tracemalloc

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import sgame.config as C  # noqa: E402

from sgame import enemies, bosses, net  # noqa: F401,E402
from sgame.bots import Bots  # noqa: E402
from sgame.classes.base import CLASS_ORDER  # noqa: E402
from sgame.sandbox import SCENARIOS, Sandbox  # noqa: E402
from sgame.upgrades import UP_LIST, give  # noqa: E402
from sgame.world import World  # noqa: E402
from util import rss_mb  # noqa: E402

MAPS = {'A': 'campus', 'B': 'twin', 'C': 'complex', 'D': 'complex'}
TICK = C.DT


def pct(vals, q):
    s = sorted(vals)
    return s[min(len(s) - 1, int(len(s) * q))]


def run(name, secs=60.0, classes=None, build=None, map_name=None, mem=False):
    sc = SCENARIOS[name]
    w = World(map_name or MAPS[name], seed=7)
    w.bots = Bots(w)
    w.cfg['mode'] = 'sandbox'
    w.player_dmg_mul = 0.02
    cls = classes or CLASS_ORDER[:sc['players']]
    for i in range(sc['players']):
        w.add_player('bot%d' % i, 'Бот-%d' % i, cls[i % len(cls)], bot=True)
    w.start()
    for p in w.plist:
        if build:
            for u in build(p):
                give(w, p, u)
    w.phase = 'wave'
    w.sbx = Sandbox(w)
    w.sbx.load = dict(sc)
    w.hp_mul = 1000.0
    w.sbx._fill_bots(sc['players'] - len(w.plist))
    w.netstat = {'tick_ms': 0.0, 'snap_ms': 0.0, 'kbps': 0.0}
    if mem:
        tracemalloc.start()
    steps = int(secs / TICK)
    warm = int(5.0 / TICK)
    ts, ss, sz, frames = [], [], [], []
    en, pr = [], []
    c0 = time.process_time()
    w0 = time.perf_counter()
    for i in range(steps + warm):
        t0 = time.perf_counter()
        w.step()
        t1 = time.perf_counter()
        d = net.build_snapshot(w) if w.tick % C.SNAP_EVERY == 0 else None
        t2 = time.perf_counter()
        for p in w.plist:
            p.msgs.clear()
        if i >= warm:
            ts.append(t1 - t0)
            if d is not None:
                ss.append(t2 - t1)
                sz.append(len(d))
            frames.append(t2 - t0)
            en.append(len(w.enemies))
            pr.append(len(w.pb) + len(w.eb))
    peak = 0
    if mem:
        peak = tracemalloc.get_traced_memory()[1] / 1048576
        tracemalloc.stop()
    cpu = (time.process_time() - c0) / max(1e-9, time.perf_counter() - w0) * 100.0
    rss = rss_mb()
    gc.collect()
    r = dict(name=name, players=len(w.plist), enemies=statistics.mean(en), pb=statistics.mean(pr),
             tick=statistics.mean(ts) * 1000, med=pct(ts, 0.5) * 1000, p95=pct(ts, 0.95) * 1000, p99=pct(ts, 0.99) * 1000,
             max=max(ts) * 1000, over=sum(1 for t in ts if t > TICK) / len(ts) * 100,
             combined_p99=pct(frames, 0.99) * 1000,
             combined_over=sum(1 for t in frames if t > TICK) / len(frames) * 100,
             snap=statistics.mean(ss) * 1000, snap_p99=pct(ss, 0.99) * 1000, kb=statistics.mean(sz) / 1024,
             kbps=statistics.mean(sz) / 1024 * (C.TICK_HZ / C.SNAP_EVERY), mem=peak, rss=rss, cpu=cpu, prof=dict(w.prof),
             total=sum(ts) + sum(ss))
    return r


def strong_build(p):
    """Сильный билд: все обычные улучшения класса и все легендарные таланты (по одному уровню)."""
    out = []
    for u in UP_LIST:
        if (u.cls == p.cls or u.cls is None) and u.kind in ('legendary', 'tradeoff'):
            out.append(u.id)
    n = 0
    for u in UP_LIST:
        if u.cls == p.cls and u.kind not in ('legendary', 'tradeoff') and n < 14:
            out.append(u.id)
            n += 1
    return out


def show(r):
    print('%-26s игроков %d  врагов %5.0f  снарядов %5.0f | тик %6.2f мс (p95 %6.2f, p99 %6.2f, макс %6.2f) | '
          'снимок %5.2f мс (p99 %5.2f) %6.1f КБ = %5.0f КБ/с на клиента | тиков сверх бюджета: %4.1f%% | '
          'CPU %3.0f%% ядра, память процесса %.0f МБ' % (
              r['name'], r['players'], r['enemies'], r['pb'], r['tick'], r['p95'], r['p99'], r['max'], r['snap'],
              r['snap_p99'], r['kb'], r['kbps'], r['over'], r['cpu'], r['rss']), flush=True)
    print('  тик со снимком: p99 %.2f мс, превышений бюджета %.1f%%' %
          (r['combined_p99'], r['combined_over']), flush=True)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    secs = 60.0
    for i, a in enumerate(sys.argv):
        if a == '--secs':
            secs = float(sys.argv[i + 1])
    names = [a for a in args if a in SCENARIOS] or list(SCENARIOS)
    print('частота симуляции %d Гц, снимок раз в %d тик., длительность сценария %.0f с' % (C.TICK_HZ, C.SNAP_EVERY, secs))
    print('%-26s %s' % ('сценарий', 'результаты'))
    for n in names:
        show(run(n, secs, build=strong_build if '--mixed-build' in sys.argv else None))
    if '--mem' in sys.argv:
        print('память Python (tracemalloc, отдельный короткий прогон):')
        for n in names:
            r = run(n, min(10.0, secs), mem=True)
            print('  %s: пик %.0f МБ при %d врагах и %d снарядах' % (n, r['mem'], r['enemies'], r['pb']), flush=True)
    if '--profile' in sys.argv:
        for n in names:
            r = run(n, 15.0)
            tot = r['total'] or 1.0
            print('профиль тика %s: %s' % (n, ', '.join('%s %.1f%%' % (k, v / tot * 100) for k, v in r['prof'].items() if k not in ('total', 'max'))))
    if '--classes' in sys.argv:
        print('классовые стресс-тесты (сценарий B, сильный билд):')
        for c in CLASS_ORDER:
            show(run('B', max(20.0, secs / 3), classes=[c], build=strong_build))


if __name__ == '__main__':
    main()
