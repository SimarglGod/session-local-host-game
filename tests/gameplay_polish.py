"""Deterministic production-rate contracts for readable defence (stdlib only)."""
import math
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sgame.world import World
from sgame.classes.base import CLASS_ORDER
from sgame.enemies.core import ETYPE_BY_KEY, RETARGET_EVERY
from sgame.director import SPAWN_LEAD
from sgame.defs import EF_DEAD


def game(seed=211, party=1):
    w = World('campus', seed=seed)
    w.cfg['mode'] = 'session'
    for i in range(party):
        w.add_player(str(i), 'QA', CLASS_ORDER[i])
    w.start()
    w.phase = 'wave'
    w.fx.clear()
    return w, w.plist[0]


def square(w):
    return next((x, y) for y in range(300, int(w.map_h) - 300, 40)
                for x in range(300, int(w.map_w) - 300, 40)
                if all(w.nav.is_free(x + dx, y + dy, 30)
                       for dx, dy in ((0, 0), (140, 0), (180, 0), (220, 0))))


class Defence(unittest.TestCase):
    def test_resolved_spawn_keeps_safe_center_when_spread_is_unsafe(self):
        for seed in (7, 211, 901):
            w, p = game(seed)
            x, y = square(w)
            p.x, p.y = x + 100, y
            for d in w.devs:
                d.dead = True
            tid = ETYPE_BY_KEY['reptiloid'].id
            # A valid center must remain a candidate even when all sampled offsets fail.
            center = w.dir.pick_spawn(420)
            for _ in range(20):
                pos = w.dir._army_position(tid, *center, 210, 420)
                self.assertTrue(w.nav.is_free(*pos, ETYPE_BY_KEY['reptiloid'].r))
                self.assertGreaterEqual(w.dir._spawn_clearance(*pos, 420, ETYPE_BY_KEY['reptiloid'].r), 1)

    def test_warnings_cover_actual_position_and_use_world_time(self):
        w, _ = game()
        tid = ETYPE_BY_KEY['reptiloid'].id
        x, y = square(w)
        w.dir.cap = 1
        w.dir.wave = 1
        w.dir.sched = [(0, tid, x, y, 0, ()), (0, tid, x + 25, y, 0, ())]
        w.dir.t = 1000  # accelerated director clock must not shorten warning time
        created = []
        original = w.dir._spawn
        def record(it):
            e = original(it)
            created.append((w.time, e))
            return e
        with patch.object(w.dir, '_spawn', side_effect=record):
            w.dir.step()
            warning = next(fx for fx in w.fx if fx[0] == 'warn')
            self.assertFalse(created)
            for _ in range(math.ceil(SPAWN_LEAD / w.dt) - 1):
                w.time += w.dt
                w.dir.step()
            self.assertFalse(created)
            w.time += w.dt
            w.dir.step()
        self.assertEqual(len(created), 1)
        when, e = created[0]
        self.assertGreaterEqual(when, SPAWN_LEAD)
        self.assertLessEqual(math.hypot(e.x - warning[1], e.y - warning[2]) + e.r, warning[3])
        self.assertEqual(w.dir.si, 1)  # cap reserves pending slots too

    def test_schedules_keep_count_and_valid_positions(self):
        for seed in (7, 211):
            for party in (1, 4, 8):
                w, _ = game(seed, party)
                w.dir.start_wave()
                expected = round(78 * (1, 1.5, 1.95, 2.4, 2.8, 3.15, 3.5, 3.85)[party-1])
                self.assertEqual(w.dir.total, expected)
                for it in w.dir.sched:
                    d = next(d for d in ETYPE_BY_KEY.values() if d.id == it[1])
                    # Ghosts are allowed to cross walls, but not map edges.
                    self.assertTrue(0 <= it[2] <= w.map_w and 0 <= it[3] <= w.map_h)

    def test_elephant_can_be_intercepted_and_releases_distant_player(self):
        w, p = game()
        x, y = square(w)
        e = w.spawn_enemy(ETYPE_BY_KEY['dbelephant'].id, x, y)
        p.x, p.y = x + 100, y
        self.assertIs(w.pick_target(e), p)
        e.tgt = p
        p.x = x + 180
        self.assertIs(w.pick_target(e), p)  # outer hysteresis band
        p.x = x + 220
        dev = w.pick_target(e)
        self.assertIn(dev, w.devs)
        e.beh = lambda *args: None
        w.tick = (-e.id) % RETARGET_EVERY
        w.step_enemies()
        self.assertIs(e.tgt, dev)  # distance-only 28% gate must not trap the target

    def test_interception_excludes_hidden_dead_and_offline_players(self):
        w, p = game()
        x, y = square(w)
        e = w.spawn_enemy(ETYPE_BY_KEY['dbelephant'].id, x, y)
        p.x, p.y = x + 100, y
        with patch.object(w.nav, 'los', return_value=False):
            self.assertIn(w.pick_target(e), w.devs)
        for attr in ('dead', 'downed'):
            setattr(p, attr, True)
            self.assertIn(w.pick_target(e), w.devs)
            setattr(p, attr, False)
        p.online = False
        self.assertIn(w.pick_target(e), w.devs)

    def test_other_siege_enemies_keep_their_intent(self):
        w, p = game()
        x, y = square(w)
        p.x, p.y = x + 80, y
        for key in ('badlaunch', 'techz'):
            e = w.spawn_enemy(ETYPE_BY_KEY[key].id, x, y)
            self.assertIn(w.pick_target(e), w.devs)

    def test_project_and_wave_rewards_are_shared_once(self):
        for party in (1, 4, 8):
            w, p = game(party=party)
            w.plist[-1].dead = True
            before = [q.wallet for q in w.plist]
            w.proj.add(w.proj.need / w.proj.speed())
            self.assertEqual(w.proj.done, 1)
            for q in w.plist:
                self.assertEqual(q.projects, 1)
                self.assertEqual(q.mods['armor_flat'], 2)
            w.dir.wave = 1
            w.end_wave()
            self.assertEqual([q.wallet - amount for q, amount in zip(w.plist, before)], [60] * party)
            done = w.proj.done
            for _ in range(4):
                w.step()
            self.assertEqual(w.proj.done, done)
            self.assertEqual([q.wallet - amount for q, amount in zip(w.plist, before)], [60] * party)


if __name__ == '__main__':
    unittest.main(verbosity=2)
