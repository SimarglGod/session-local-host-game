# -*- coding: utf-8 -*-
"""Длительный тест устойчивости: бесконечный забег с ботами в реальном темпе.

    python tests/soak.py [--minutes 30] [--bots 4] [--map complex] [--mode endless]

Игрокам и разработчику тест не даёт погибнуть (иначе забег закончился бы раньше времени):
цель — проверить, что за долгую работу не растут память и очереди, а время тика не деградирует.
Каждую минуту печатается строка: время, волна, этап, противники, снаряды, зоны/фронты/лучи,
очередь событий, среднее и худшее время тика за минуту, память процесса.
"""
import gc
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import sgame.config as C  # noqa: E402

from sgame import enemies, bosses  # noqa: F401,E402
from sgame.bots import Bots  # noqa: E402
from sgame.world import World  # noqa: E402


def rss_mb():
    """Рабочий набор процесса, МБ (Windows: psapi; иначе — tracemalloc)."""
    try:
        import ctypes
        from ctypes import wintypes

        class PMC(ctypes.Structure):
            _fields_ = [('cb', wintypes.DWORD), ('PageFaultCount', wintypes.DWORD),
                        ('PeakWorkingSetSize', ctypes.c_size_t), ('WorkingSetSize', ctypes.c_size_t),
                        ('QuotaPeakPagedPoolUsage', ctypes.c_size_t), ('QuotaPagedPoolUsage', ctypes.c_size_t),
                        ('QuotaPeakNonPagedPoolUsage', ctypes.c_size_t), ('QuotaNonPagedPoolUsage', ctypes.c_size_t),
                        ('PagefileUsage', ctypes.c_size_t), ('PeakPagefileUsage', ctypes.c_size_t)]

        pmc = PMC()
        pmc.cb = ctypes.sizeof(pmc)
        k32 = ctypes.windll.kernel32
        k32.GetCurrentProcess.restype = ctypes.c_void_p
        h = k32.GetCurrentProcess()
        get = ctypes.windll.psapi.GetProcessMemoryInfo
        get.argtypes = [ctypes.c_void_p, ctypes.POINTER(PMC), wintypes.DWORD]
        get.restype = wintypes.BOOL
        if get(h, ctypes.byref(pmc), pmc.cb):
            return pmc.WorkingSetSize / 1048576.0
    except Exception:  # noqa: BLE001
        pass
    import tracemalloc
    if not tracemalloc.is_tracing():
        tracemalloc.start()
    return tracemalloc.get_traced_memory()[0] / 1048576.0


def main():
    minutes = 30.0
    bots = 4
    map_name = 'complex'
    mode = 'endless'
    a = sys.argv[1:]
    for i, x in enumerate(a):
        if x == '--minutes':
            minutes = float(a[i + 1])
        elif x == '--bots':
            bots = int(a[i + 1])
        elif x == '--map':
            map_name = a[i + 1]
        elif x == '--mode':
            mode = a[i + 1]
    w = World(map_name, seed=11)
    w.bots = Bots(w)
    w.cfg['mode'] = mode
    w.player_dmg_mul = 0.0
    cls = ('spammer', 'autocomplete', 'context', 'orchestrator', 'compiler', 'deployer', 'pusher', 'patcher')
    for i in range(bots):
        w.add_player('bot%d' % i, 'Бот-%d' % i, cls[i % 8], bot=True)
    w.start()
    dt = C.DT
    t_end = time.perf_counter() + minutes * 60.0
    print('длительный тест: %.0f мин, %d ботов, карта %s, режим %s, тик %d Гц' % (minutes, bots, map_name, mode, C.TICK_HZ))
    print('%8s %6s %6s %8s %9s %9s %8s %10s %10s %9s' % (
        'мин', 'волна', 'этап', 'врагов', 'снарядов', 'зон/фронт', 'очередь', 'тик ср. мс', 'тик макс мс', 'память МБ'))
    t0 = time.perf_counter()
    next_rep = t0 + 60.0
    ts = []
    rows = []
    last = t0
    acc = 0.0
    while True:
        now = time.perf_counter()
        if now >= t_end:
            break
        acc += now - last
        last = now
        n = 0
        while acc >= dt and n < 4:
            s0 = time.perf_counter()
            w.step()
            ts.append((time.perf_counter() - s0) * 1000.0)
            acc -= dt
            n += 1
            for p in w.plist:
                p.msgs.clear()
            # списки событий очищаются при сборке снимка; в тесте клиентов нет, поэтому чистим сами
            w.fx = []
            w.pspawn = []
            w.pdespawn = []
            for d in w.devs:
                if not d.dead:
                    d.hp = d.max_hp
            if w.phase in ('victory', 'defeat'):
                print('забег завершился: %s на волне %d' % (w.phase, w.dir.wave))
                return 1
        if acc > dt * 4.0:
            acc = 0.0
        if time.perf_counter() >= next_rep:
            next_rep += 60.0
            gc.collect()
            ts_sorted = sorted(ts)
            avg = sum(ts) / len(ts) if ts else 0.0
            mx = ts_sorted[-1] if ts else 0.0
            row = (len(rows) + 1, w.dir.wave, w.dir.stage + 1, len(w.enemies), len(w.pb) + len(w.eb),
                   len(w.zones) + len(w.areas) + len(w.fronts) + len(w.beams), len(w.evq), avg, mx, rss_mb())
            rows.append(row)
            print('%8d %6d %6d %8d %9d %9d %8d %10.2f %10.2f %9.1f' % row, flush=True)
            ts = []
        time.sleep(max(0.0, dt - (time.perf_counter() - now)))
    if ts:                                   # последняя неполная минута
        gc.collect()
        ts_sorted = sorted(ts)
        row = (len(rows) + 1, w.dir.wave, w.dir.stage + 1, len(w.enemies), len(w.pb) + len(w.eb),
               len(w.zones) + len(w.areas) + len(w.fronts) + len(w.beams), len(w.evq),
               sum(ts) / len(ts), ts_sorted[-1], rss_mb())
        rows.append(row)
        print('%8d %6d %6d %8d %9d %9d %8d %10.2f %10.2f %9.1f' % row, flush=True)
    if len(rows) >= 4:
        half = len(rows) // 2
        m1 = sum(r[9] for r in rows[:half]) / half
        m2 = sum(r[9] for r in rows[half:]) / len(rows[half:])
        a1 = sum(r[7] for r in rows[:half]) / half
        a2 = sum(r[7] for r in rows[half:]) / len(rows[half:])
        print('память: первая половина %.1f МБ, вторая %.1f МБ (изменение %+.1f МБ); средний тик: %.2f → %.2f мс' % (
            m1, m2, m2 - m1, a1, a2))
        print('ИТОГ: %s' % ('утечек не видно' if m2 - m1 < max(30.0, m1 * 0.25) and a2 < a1 * 1.5 + 0.5
                             else 'есть рост памяти или времени тика'))
    return 0


if __name__ == '__main__':
    sys.exit(main())
