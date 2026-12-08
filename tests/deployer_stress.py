"""Production-rate deployer fixture, reproducible before/after (stdlib only).

Late uses 60 purchases (including 20 rate upgrades), extreme is a technical stress,
not a claim that this build is reachable in a normal session.
"""
import argparse
import json
import statistics
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sgame import net
from sgame.defs import PF_HOMING
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.units import ST_TURRET
from sgame.upgrades import give
from sgame.world import World


def setup(build):
    w = World('campus', seed=211)
    w.cfg['mode'] = 'sandbox'
    p = w.add_player('test', 'QA', 'deployer')
    w.start()
    w.phase = 'wave'
    if build != 'base':
        for uid, n in [('dp_up_structs', 8), ('dp_t_turret', 5), ('dp_up_rate', 10),
                       ('u_rate', 10), ('deployer_l_mega', 1), ('deployer_l_doom', 1),
                       ('deployer_l_infdeploy', 1), ('dp_up_dmg', 10), ('dp_up_charges', 5),
                       ('dp_up_charge_cd', 5), ('dp_up_build_cd', 4)]:
            for _ in range(n):
                give(w, p, uid)
    if build == 'extreme':
        for _ in range(90):
            give(w, p, 'u_rate')
            give(w, p, 'dp_up_rate')
    # A controlled open lane, target brains disabled; collision/homing/snapshot remain real.
    x, y = next((x, y) for y in range(200, int(w.map_h) - 200, 40)
                for x in range(200, int(w.map_w) - 650, 40)
                if all(w.nav.is_free(x + dx, y, 35) for dx in range(0, 601, 20)))
    p.x, p.y = x, y
    count = 8 if build == 'base' else 16
    for i in range(count + (0 if build == 'base' else 32)):
        s = w.spawn_struct(p, ST_TURRET, x + i % 4 * 4, y + i // 4 * 2,
                           temp=25 if i >= count else 0)
        s.lvl = 0 if build == 'base' else 4
    for i in range(80):
        e = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, x + 500 + i % 4 * 12, y + (i // 4 - 10) * 3)
        e.hp = e.max_hp = 1e12
        e.beh = lambda *args: None
        e.spd = 0
    w._build_hash()
    p.cdef._refresh_targets(w, p, w.structs)
    return w, p


def run(build, secs):
    w, p = setup(build)
    counts = [0, 0]
    original = w.fire
    def fire(*args, **kwargs):
        projectile = original(*args, **kwargs)
        if projectile is not None:
            counts[0] += 1
            counts[1] += bool(projectile.fl & PF_HOMING)
        return projectile
    w.fire = fire
    ticks, snapshots, sizes = [], [], []
    peak = 0
    started = time.perf_counter()
    for i in range(round(secs / w.dt)):
        p.c['boost_t'] = 1 if build != 'base' else 0
        t = time.perf_counter()
        w.step()
        ticks.append((time.perf_counter() - t) * 1000)
        peak = max(peak, len(w.pb))
        if w.tick % 2 == 0:
            t = time.perf_counter()
            data = net.build_snapshot(w)
            snapshots.append((time.perf_counter() - t) * 1000)
            sizes.append(len(data))
        w.fx.clear()
        p.msgs.clear()
    elapsed = time.perf_counter() - started
    def pct(values, q):
        return sorted(values)[min(len(values) - 1, int(len(values) * q))]
    return dict(build=build, seconds=secs, structures=len(w.structs), spawned=counts[0],
                shots_per_second=counts[0] / secs, homing=counts[1], peak_projectiles=peak,
                tick_p50=pct(ticks, .5), tick_p95=pct(ticks, .95), tick_p99=pct(ticks, .99),
                snapshot_mean=statistics.mean(snapshots), snapshot_bytes=statistics.mean(sizes),
                throughput_hz=len(ticks) / elapsed, profile=w.prof,
                damage=sum(1e12 - e.hp for e in w.enemies))


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--secs', type=float, default=10)
    args = parser.parse_args()
    print(json.dumps(dict(python=sys.version, runs=[run(b, args.secs) for b in ('base', 'late', 'extreme')]), indent=2))
