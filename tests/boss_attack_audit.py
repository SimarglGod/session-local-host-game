# -*- coding: utf-8 -*-
"""Exercise every boss attack in the real simulation and export observable effects."""
import argparse
import csv
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from sgame.bosses import BOSSES
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.world import World


def run_attack(w, boss, name, duration):
    p = w.plist[0]
    w.rnd.seed(211)
    w.start()
    w.phase = 'wave'
    p.x, p.y = w.devs[0].x, w.devs[0].y - 175
    tid = ETYPE_BY_KEY[boss.key].id
    e = w.spawn_enemy(tid, p.x + 260, p.y - 80, hp_mul=4600.0, scale=boss.scale)
    boss.start(w, e, ())
    e.d.update(atk=name, at=0.0, dur=duration, rep={})
    e.tgt = p
    e.los = True
    w.player_dmg_mul = 0.02
    peaks = dict(projectiles=0, telegraphs=0, afterglows=0, fronts=0, beams=0, persistent_areas=0,
                 links=0, enemies=0)
    effects = set()
    for _ in range(math.ceil((duration + 1.0) / w.dt)):
        w.step()
        counts = (len(w.eb), len(w.zones), len(w.zone_aftermath), len(w.fronts), len(w.beams),
                  len(w.areas), len(w.links), len(w.enemies) - 1)
        for key, n in zip(peaks, counts):
            peaks[key] = max(peaks[key], n)
        effects.update(fx[0] for fx in w.fx)
        w.fx.clear()
        w.pspawn.clear()
        w.pdespawn.clear()
        p.msgs.clear()
    observable = any(peaks.values()) or bool(effects)
    return dict(boss=boss.name, stage=boss.stage + 1, attack=name, seed=211,
                simulation='OBSERVED' if observable else 'NO_EFFECT_OBSERVED',
                effects=' '.join(sorted(effects)), browser='NOT_RUN', **peaks)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('--browser-report', type=Path)
    args = parser.parse_args()
    w = World('campus', seed=211)
    w.cfg['mode'] = 'sandbox'
    w.add_player('audit', 'Студент', 'spammer')
    rows = [run_attack(w, boss, name, duration)
            for boss in BOSSES for name, (_, duration) in boss.attacks.items()]
    browser = {}
    if args.browser_report:
        report = json.loads(args.browser_report.read_text(encoding='utf-8'))
        browser = {(a['stage'], a['attack']): a for a in report['attacks']}
    for row in rows:
        result = browser.get((row['stage'], row['attack']))
        row['browser_frame'] = result['frame'] if result else ''
        row['browser_peaks'] = json.dumps(result['peaks']) if result else ''
        if result:
            row['browser'] = result['status']
    with args.output.open('w', newline='', encoding='utf-8-sig') as file:
        writer = csv.DictWriter(file, rows[0], delimiter=';')
        writer.writeheader()
        writer.writerows(rows)
    missing = [f'{r["boss"]}/{r["attack"]}' for r in rows if r['simulation'] != 'OBSERVED']
    print(f'Атак: {len(rows)}, экземпляров без наблюдаемого эффекта: {len(missing)}')
    for key in missing:
        print(key)


if __name__ == '__main__':
    main()
