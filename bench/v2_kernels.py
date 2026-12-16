"""Short paired microbenchmark, not a full-game tick or a wall-clock soak."""
import argparse
import ctypes
import json
import math
import os
import platform
import random
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from sgame.grid import SpatialHash
from sgame.maps import get_map
from sgame.nav import NavGrid

LOADS = {"A": (1, 100, 500), "B": (4, 300, 2000), "C": (8, 500, 5000), "D": (8, 1000, 10000)}
MASK = (1 << 64) - 1


def fixture(load, hz, seed, ticks):
    players, enemies, shots = LOADS[load]
    rng = random.Random(seed)
    m = get_map("campus")
    assert (m["gw"], m["gh"]) == (92, 64)
    nav = NavGrid(m["gw"], m["gh"], m["blocked"])
    field = nav.static_field(*m["devs"][0][1:])
    cells = [c for c, wall in enumerate(m["blocked"]) if not wall]
    return dict(players=players, hz=hz, ticks=ticks, warm=12,
                next=[field.next(c, nav) for c in range(nav.nc)],
                enemies=rng.choices(cells, k=enemies),
                shots=[[rng.randrange(40, 3630), rng.randrange(80, 2480)] for _ in range(shots)])


def python_kernel(scene):
    grid = SpatialHash(3680, 2560, 64)
    enemies, shots, path = scene["enemies"], scene["shots"], scene["next"]
    hz, warm, players = scene["hz"], scene["warm"], scene["players"]
    times, events, nearby = [], [], []
    hits = digest = 0
    for step in range(scene["ticks"] + warm):
        start = time.perf_counter_ns()
        grid.clear()
        for i, c in enumerate(enemies):
            if (step + i) % (hz // 2) == 0:
                c = enemies[i] = path[c]
            x, y = c % 92 * 40 + 20, c // 92 * 40 + 20
            grid.insert((i, x, y), x, y)
        dx = 760 * (step + 1) // hz - 760 * step // hz
        events.clear()
        for idx, shot in enumerate(shots):
            x, y = shot
            if x + dx >= 3630:
                x = 40
            end = x + dx
            nearby.clear()
            for target, a, b in grid.query_rect(x - 19, y - 19, end + 19, y + 19, nearby):
                # Exact swept distance for the horizontal segment.
                dist = x - a if a < x else a - end if a > end else 0
                if dist * dist + (y - b) ** 2 <= 361:
                    events.append((idx % players, idx, target))
            shot[0] = end
        batch = 0
        for owner, idx, target in events:
            batch = (batch * 31 + owner * 100000000 + idx * 10000 + target) & MASK
        if step >= warm:
            digest = (digest + batch) & MASK
            hits += len(events)
            times.append(time.perf_counter_ns() - start)
    return dict(times_ns=times, hits=hits, digest=digest)


def run(cmd, data):
    start = time.perf_counter()
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        raw = p.communicate(data)[0]
        if p.returncode:
            raise RuntimeError(cmd)
        elapsed = time.perf_counter() - start
        result = json.loads(raw)
        if os.name == "nt":
            class Counters(ctypes.Structure):
                _fields_ = [("size", ctypes.c_uint32), ("faults", ctypes.c_uint32),
                            ("peak", ctypes.c_size_t), ("rest", ctypes.c_size_t * 7)]
            counters = Counters()
            size = ctypes.sizeof(counters)
            if ctypes.windll.psapi.GetProcessMemoryInfo(ctypes.c_void_p(int(p._handle)),
                                                       ctypes.byref(counters), size):
                result["peak_working_set_bytes"] = counters.peak
    ms = sorted(t / 1e6 for t in result["times_ns"])
    for q in (50, 95, 99):
        result[f"p{q}_ms"] = ms[math.ceil(q / 100 * len(ms)) - 1]
    result.update(mean_ms=statistics.mean(ms), process_seconds=elapsed)
    return result


def compare():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("--ticks", type=int, default=128)
    parser.add_argument("--seconds", type=int, help="simulated seconds per repeat")
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--seed", type=int, default=211)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    cpu = platform.processor()
    if os.name == "nt":
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
            cpu = winreg.QueryValueEx(key, "ProcessorNameString")[0].strip()
    rows = []
    for load, counts in LOADS.items():
        for hz in (30, 40, 64):
            ticks = args.seconds * hz if args.seconds else args.ticks
            data = json.dumps(fixture(load, hz, args.seed, ticks)).encode()
            for repeat in range(args.repeat):
                py = run([sys.executable, __file__, "--worker"], data)
                rs = run([args.binary], data)
                if (py["hits"], py["digest"]) != (rs["hits"], rs["digest"]):
                    raise ValueError(f"{load} {hz} event mismatch")
                rows.append(dict(scene=load, counts=counts, hz=hz, repeat=repeat+1, ticks=ticks,
                                 python=py, rust=rs))
                print(load, hz, repeat+1, py["hits"], "p95 ms", round(py["p95_ms"], 3), round(rs["p95_ms"], 3), flush=True)
    report = dict(platform=platform.platform(), cpu=cpu, threads=os.cpu_count(),
                  python=platform.python_version(), seed=args.seed, seconds=args.seconds, warmup=12, runs=rows)
    args.out.write_text(json.dumps(report, separators=(",", ":")) + "\n", encoding="utf-8")


if __name__ == "__main__":
    if sys.argv[1:] == ["--worker"]:
        print(json.dumps(python_kernel(json.load(sys.stdin))))
    else:
        compare()
