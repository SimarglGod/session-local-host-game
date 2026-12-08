"""Focused build mechanics, boss telegraphs and all 36 session wave transitions."""
import math
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from sgame.bosses import BOSSES
from sgame.bosses.b1_shizik import atk_fall
from sgame.bosses.b9_zlo import atk_probability
from sgame.classes.compiler import CP_ENERGY_CAP, CP_REFLECT_PWR
from sgame.classes.deployer import DP_REBUILD_TIME
from sgame.defs import ALLY, EF_BOSS, EF_SUMMONED
from sgame.director import SESSION_COUNTS
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.entities import make_ctx
from sgame.hazards import Z_CIRCLE, ZF_CANCELLED, ZONE_AFTERGLOW
from sgame.units import ST_TURRET
from sgame.upgrades import give
from sgame.world import World


def game(cls, map_name='complex'):
    w = World(map_name, seed=211)
    p = w.add_player('lead', 'QA', cls)
    w.start()
    w.phase = 'wave'
    return w, p


class FeaturedContracts(unittest.TestCase):
    def test_hot_reserve_retains_the_original_level_and_obeys_occupancy(self):
        for occupied in (False, True):
            with self.subTest(occupied=occupied):
                w, p = game('deployer')
                give(w, p, 'deployer_l_hot')
                x, y = p.x + 110.0, p.y
                old = w.spawn_struct(p, ST_TURRET, x, y)
                old.lvl = 3
                w.hurt_unit(old, 100000)
                w.drain_events()
                p.cdef._hot(w, p, DP_REBUILD_TIME - 0.1)
                self.assertFalse(any(not s.dead for s in w.structs))
                p.cdef.visuals(w, p)
                self.assertTrue(any(m[1] == 'deployer_rebuild' and (m[2], m[3]) == (x, y) for m in w.marks))
                if occupied:
                    replacement = w.spawn_struct(p, ST_TURRET, x, y)
                p.cdef._hot(w, p, 0.11)
                current = [s for s in w.structs if not s.dead]
                self.assertEqual(len(current), 1)
                if occupied:
                    self.assertIs(current[0], replacement)
                    self.assertEqual(current[0].lvl, 0)
                else:
                    self.assertNotEqual(current[0].id, old.id)
                    self.assertEqual((current[0].x, current[0].y, current[0].lvl), (x, y, 3))

    def test_mirror_gains_power_at_the_wall_and_extends_the_same_geometry(self):
        w, p = game('compiler', 'campus')
        aim = next(a for a in (i * math.tau / 16 for i in range(16))
                   if 70 < w.nav.raycast(p.x, p.y, math.cos(a), math.sin(a), 430)[0] < 430)
        p.c['aim'] = aim
        give(w, p, 'cp_reflect')
        base = p.cdef._build(w, p)
        self.assertGreaterEqual(len(base), 2)
        self.assertAlmostEqual(base[1]['pw'], base[0]['pw'] * CP_REFLECT_PWR)
        give(w, p, 'compiler_l_mirror')
        changed = p.cdef._build(w, p)
        self.assertAlmostEqual(changed[1]['pw'], changed[0]['pw'] * (CP_REFLECT_PWR + 0.25))
        for key in ('ox', 'oy', 'x1', 'y1'):
            self.assertAlmostEqual(base[1][key], changed[1][key])
        self.assertTrue(changed[1]['mirror'])

    def test_infinite_compilation_burns_past_the_normal_cap_and_resets(self):
        energies = []
        glows = []
        for ids in ((), ('compiler_l_infinite',)):
            w, p = game('compiler')
            for uid in ids:
                give(w, p, uid)
            p.aim = 0.0
            p.inp['fire'] = True
            for _ in range(190):
                p.cdef.primary(w, p)
                p.cdef.tick(w, p, w.dt)
            energies.append(p.c['energy'])
            glows.append(p.c['segs'][0]['glow'])
            p.inp['fire'] = False
            p.cdef.tick(w, p, w.dt)
            self.assertFalse(p.c['beams'])
            self.assertEqual(p.c['energy'], 0.0)
        self.assertEqual(energies[0], CP_ENERGY_CAP)
        self.assertGreater(energies[1], 2 * CP_ENERGY_CAP)
        self.assertGreater(glows[1], glows[0])

    def test_pusher_excess_resonance_and_gravity_are_separate_contributions(self):
        damage = []
        for talents in ((), ('pusher_l_super', 'pusher_l_gravity')):
            w, p = game('pusher')
            give(w, p, 'pu_res_gain')
            give(w, p, 'pu_res_gain')
            for uid in talents:
                give(w, p, uid)
            kind = ETYPE_BY_KEY['reptiloid'].id
            e = w.spawn_enemy(kind, p.x + 110, p.y, hp_mul=40)
            neighbor = w.spawn_enemy(kind, p.x + 110, p.y + 79, hp_mul=40)
            w._build_hash()
            p.aim = 0
            p.cdef.primary(w, p)
            for _ in range(14):
                w.time += w.dt
                w.step_hazards()
                w.drain_events()
            damage.append(e.max_hp - e.hp)
            self.assertTrue(any(fx[0] == 'boom' and fx[-1] == (8 if talents else 6) for fx in w.fx))
            self.assertEqual(neighbor.kby < 0, bool(talents))
        self.assertGreater(damage[1], damage[0])

    def test_shizik_fall_warning_hit_dodge_fade_and_death_cancellation(self):
        for outcome in ('hit', 'dodge', 'death'):
            with self.subTest(outcome=outcome):
                w, p = game('spammer')
                b = BOSSES[0]
                e = w.spawn_enemy(ETYPE_BY_KEY[b.key].id, p.x + 345, p.y, hp_mul=4600)
                b.start(w, e, ())
                e.tgt = p
                atk_fall(w, e, 0.08, w.dt)
                zone = next(z for z in w.zones if (z.x, z.y) == (p.x, p.y))
                before = p.hp
                w._build_thash()
                for _ in range(20):
                    w.time += w.dt
                    w.step_hazards()
                self.assertEqual(p.hp, before)
                self.assertIn(zone, w.zones)
                if outcome == 'dodge':
                    p.x -= 155.0
                    w._build_thash()
                elif outcome == 'death':
                    # Allied artillery kills the caster inside the hazard iteration.
                    w._build_hash()
                    w.zone(Z_CIRCLE, e.x, e.y, 100, 0.05, 999999, ALLY, src=make_ctx(p, 'expl'))
                    for _ in range(2):
                        w.time += w.dt
                        w.step_hazards()
                    self.assertTrue(e.dead)
                    self.assertFalse(any(not z.fl & ZF_CANCELLED for z in w.zones))
                    self.assertTrue(any(z.id == zone.id and state == 2 for _, state, z in w.zone_aftermath))
                for _ in range(15):
                    w.time += w.dt
                    w.step_hazards()
                self.assertEqual(p.hp < before, outcome == 'hit')
                if outcome != 'death':
                    self.assertTrue(any(z.id == zone.id and state == 1 for _, state, z in w.zone_aftermath))
                w.time += ZONE_AFTERGLOW + 0.05
                w.step_hazards()
                self.assertFalse(any(z.id == zone.id for _, _, z in w.zone_aftermath))

    def test_probability_does_not_leave_hints_when_its_caster_dies(self):
        w, p = game('spammer')
        b = BOSSES[8]
        e = w.spawn_enemy(ETYPE_BY_KEY[b.key].id, p.x - 330, p.y, hp_mul=4600)
        b.start(w, e, ())
        e.tgt = p
        atk_probability(w, e, 0.08, w.dt)
        self.assertEqual(len(w.areas), 3)
        w.kill_enemy(e, None)
        w.step_hazards()
        self.assertFalse(w.areas)
        self.assertFalse(w.zones)

    def test_all_36_session_waves_dispatch_their_army_and_end(self):
        w, _ = game('spammer', 'campus')
        for wave in range(1, 37):
            w.start_wave()
            d = w.dir
            stage, position = divmod(wave - 1, 4)
            seen = set()
            bosses = []
            steps = 0
            while w.phase == 'wave':
                next_spawn = d.sched[d.si][0] if d.si < len(d.sched) else math.inf
                next_warned = min((t for t, _ in d.pend), default=math.inf)
                due = min(next_spawn, next_warned)
                advance = max(w.dt, due - d.t) if math.isfinite(due) else w.dt
                d.t += advance - w.dt
                w.time += advance
                d.step()
                for e in w.enemies:
                    if not e.dead:
                        if not e.fl & EF_SUMMONED:
                            seen.add(e.id)
                            if e.fl & EF_BOSS:
                                bosses.append(e.def_.fam)
                        w.kill_enemy(e, None)
                w._cleanup()
                w.fx.clear()
                w.plist[0].msgs.clear()
                steps += 1
                self.assertLess(steps, d.total + 200, f'Wave {wave} did not finish')
            self.assertEqual(d.wave, wave)
            self.assertEqual(d.left, 0)
            self.assertEqual(len(seen), d.total)
            if position < 3:
                self.assertEqual(len(seen), SESSION_COUNTS[stage][position])
                self.assertFalse(bosses)
            else:
                self.assertEqual(bosses, [stage])
            self.assertEqual(w.phase, 'victory' if wave == 36 else 'break')


if __name__ == '__main__':
    unittest.main(verbosity=2)
