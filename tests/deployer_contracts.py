"""Bounded turret work, power and temporary replacement contracts (64 Hz)."""
import math
import sys
import unittest
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sgame.classes.deployer import DP_OWNER_HZ, DP_TEMP_CAP, DP_TURRET_HZ
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.units import ST_TURRET
from sgame.upgrades import give
from sgame.world import World


def game():
    w = World('campus', seed=211)
    w.cfg['mode'] = 'sandbox'
    p = w.add_player('a', 'QA', 'deployer')
    w.start()
    w.phase = 'wave'
    return w, p


class Turrets(unittest.TestCase):
    def test_owner_budget_and_power_are_shared_fairly(self):
        w, p = game()
        target = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 200, p.y)
        turrets = [w.spawn_struct(p, ST_TURRET, p.x, p.y) for _ in range(24)]
        calls = {s.id: [0, 0.0] for s in turrets}
        def record(kind, x, y, vx, vy, damage, ctx, **kw):
            calls[ctx.unit.id][0] += 1
            calls[ctx.unit.id][1] += damage
        w.fire = record
        p.c['turret_count'] = len(turrets)
        for s in turrets:
            s.tgt, s.rate, s.dmg = target, 64, 10
        for _ in range(64 * 10):
            for s in turrets:
                p.cdef._turret_fire(w, s, w.dt)
        self.assertLessEqual(sum(n for n, _ in calls.values()), DP_OWNER_HZ * 10 + len(turrets))
        self.assertLessEqual(max(n for n, _ in calls.values()) - min(n for n, _ in calls.values()), 1)
        for n, damage in calls.values():
            self.assertGreater(n, 0)
            self.assertAlmostEqual(damage / 10, 640, delta=16)
            self.assertLessEqual(n, DP_TURRET_HZ * 10 + 1)

    def test_no_target_produces_no_projectile(self):
        w, p = game()
        s = w.spawn_struct(p, ST_TURRET, p.x, p.y)
        for _ in range(128):
            p.cdef._turret_fire(w, s, w.dt)
        self.assertFalse(w.pb)

    def test_temporary_turrets_are_pruned_without_affecting_other_owners(self):
        w, p = game()
        q = w.add_player('b', 'Other', 'spammer')
        other = w.spawn_struct(q, ST_TURRET, p.x, p.y, temp=25)
        ordinary = w.spawn_struct(p, ST_TURRET, p.x, p.y)
        temporary = [w.spawn_struct(p, ST_TURRET, p.x, p.y, temp=25) for _ in range(20)]
        p.cdef.tick(w, p, w.dt)
        live = [s for s in temporary if not s.dead]
        self.assertEqual(len(live), DP_TEMP_CAP)
        self.assertEqual(live, temporary[-DP_TEMP_CAP:])
        self.assertFalse(other.dead)
        self.assertFalse(ordinary.dead)

    def test_failed_placement_does_not_retire_or_spend(self):
        w, p = game()
        give(w, p, 'deployer_l_infdeploy')
        for _ in range(p.c['max_structs']):
            w.spawn_struct(p, ST_TURRET, p.x, p.y)
        for _ in range(DP_TEMP_CAP):
            s = w.spawn_struct(p, ST_TURRET, p.x, p.y, temp=25)
            s.d['tmp'] = 1
        before = list(p.c['chg'])
        p.ax, p.ay = -500, -500
        p.cdef.primary(w, p)
        self.assertEqual(p.c['chg'], before)
        self.assertFalse(any(s.dead for s in w.structs))
        self.assertTrue(any(m.get('t') == 'control_notice' for m in p.msgs))

    def test_aggregated_wear_keeps_fractional_remainder(self):
        w, p = game()
        s = w.spawn_struct(p, ST_TURRET, p.x, p.y)
        p.mods['dp_wear'] = 2
        s.wear = .8
        before = s.hp
        w._struct_fired(s, .125, 16)
        self.assertAlmostEqual(s.wear, .4)
        self.assertAlmostEqual(s.hp, before - s.max_hp * .04)


if __name__ == '__main__':
    unittest.main(verbosity=2)
