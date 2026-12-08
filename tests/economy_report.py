"""Deterministic scheduled economy report; no simulated victories or spending assumed.

python tests/economy_report.py > tests/_logs/economy-before.json
"""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sgame.classes.base import CLASS_ORDER
from sgame.config import PACK_COST
from sgame.defs import EF_BOSS, EF_ELITE
from sgame.enemies.core import ETYPES
from sgame.world import World


def report(seed, party):
    w = World('campus', seed=seed)
    w.cfg['mode'] = 'session'
    for i in range(party):
        w.add_player(str(i), 'QA', CLASS_ORDER[i])
    w.start()
    rows = []
    for wave in range(1, 37):
        w.dir.start_wave()
        kills = bosses = progress = 0.0
        for _, tid, _, _, fl, _ in w.dir.sched:
            if tid < 0:
                continue
            d = ETYPES[tid]
            k = 2 if fl & EF_ELITE else 1
            kills += int(d.cur * k)
            progress += d.prog * k * (3 if d.flags & EF_BOSS else 1)
            if d.flags & EF_BOSS:
                bosses += 150 + 60 * w.dir.stage
        victory = 40 + 12 * w.dir.stage + (150 if w.dir.boss_wave else 0)
        # New policy exposes its budget; legacy report remains reproducible from old checkout.
        if hasattr(w.eco, 'kill_budget'):
            kills = w.eco.kill_budget
            bosses = w.eco.boss_budget
            victory = w.eco.victory_budget
        total = kills + bosses + victory
        rows.append(dict(wave=wave, stage=w.dir.stage, scheduled=w.dir.total,
                         kills=kills, bosses=bosses, victory=victory, per_player=total,
                         basic_equivalent=round(total / PACK_COST[0], 2), progress=round(progress, 2)))
    return dict(seed=seed, party=party, waves=rows,
                total_per_player=sum(r['per_player'] for r in rows))


if __name__ == '__main__':
    print(json.dumps(dict(python=sys.version, prices=PACK_COST,
                         runs=[report(seed, party) for seed in (7, 211, 901) for party in (1, 4, 8)]), indent=2))
