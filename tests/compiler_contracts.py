"""Compiler cards with controlled geometry, clock and real laser damage."""
import math
import unittest

from featured_contracts import game
from sgame.classes import compiler as cp
from sgame.defs import E_SHOT
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.entities import make_ctx
from sgame.players import STATUS_EVERY
from sgame.upgrades import UPS, eligible, give


class CompilerContracts(unittest.TestCase):
    def setUp(self):
        self.start()

    def start(self, *cards, map_name='complex'):
        self.w, self.p = game('compiler', map_name)
        self.w.time = 10.0
        self.c = self.p.c
        self.cdef = self.p.cdef
        for card in cards:
            give(self.w, self.p, card)

    def enemy(self, x, y=0, hp=40):
        t = self.w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, self.p.x + x, self.p.y + y, hp_mul=hp)
        t.armor = 0
        self.w._build_hash()
        return t

    def build(self):
        segs = self.cdef._build(self.w, self.p)
        self.cdef._apply(self.w, self.p, segs)
        return segs

    def hit(self, index=0, advance=0.0):
        self.w.time += advance
        self.w._beam_hit(self.c['beams'][index])
        self.w.drain_events()

    def test_base_optics_respects_first_target_and_wall(self):
        first = self.enemy(105)
        next_target = self.enemy(138)
        self.build()
        self.hit()
        self.assertLess(first.hp, first.max_hp)
        self.assertEqual(next_target.hp, next_target.max_hp)

        self.start(map_name='campus')
        a = next(a for i in range(16) if 120 < self.w.nav.raycast(self.p.x, self.p.y,
                 math.cos(a := i * math.tau / 16), math.sin(a), 435)[0] < 435)
        self.c['aim'] = a
        dx, dy = math.cos(a), math.sin(a)
        d, _, _ = self.w.nav.raycast(self.p.x, self.p.y, dx, dy, 435)
        # A ghost near the back face can overlap the beam width despite the wall.
        e = self.enemy(40)
        e.x, e.y = self.p.x + (d + 4) * dx, self.p.y + (d + 4) * dy
        self.w._build_hash()
        self.build()
        self.hit()
        self.assertEqual(e.hp, e.max_hp)
        self.assertFalse(self.c['segs'][0]['hits'])

    def test_cp_pierce_and_total_make_successive_targets_take_damage(self):
        for cards, affected in (((), 1), (('cp_pierce',), 2), (('cp_pierce_all',), 4)):
            self.start(*cards)
            targets = [self.enemy(125 + i * 75) for i in range(4)]
            self.build()
            self.hit()
            self.assertEqual([e.hp < e.max_hp for e in targets], [i < affected for i in range(4)])

    def test_source_and_endpoint_padding_are_symmetric_in_both_directions(self):
        for aim, side in ((0.0, 1), (math.pi, -1)):
            self.start()
            self.c['aim'] = aim
            edge = self.enemy(side * (20.0 + self.c['range'] + 4.0))
            self.build()
            self.hit()
            self.assertLess(edge.hp, edge.max_hp)

    def test_cp_reflect_requires_reaching_the_wall(self):
        self.start('cp_reflect', map_name='campus')
        aim = next(a for i in range(16) if 110 < self.w.nav.raycast(self.p.x, self.p.y,
                   math.cos(a := i * math.tau / 16), math.sin(a), 400)[0] < 400)
        self.c['aim'] = aim
        self.assertEqual(len(self.build()), 2)
        self.enemy(75 * math.cos(aim), 75 * math.sin(aim))
        self.assertEqual(len(self.build()), 1)

    def test_cp_dmg_increases_real_damage_by_a_quarter(self):
        e = self.enemy(145)
        self.build()
        initial = e.hp
        self.hit()
        base = initial - e.hp
        give(self.w, self.p, 'cp_dmg')
        self.build()
        initial = e.hp
        self.hit()
        self.assertAlmostEqual(initial - e.hp, base * 1.25)

    def test_cp_width_and_range_change_distinct_boundaries(self):
        edge = cp.CP_WIDTH / 2 + ETYPE_BY_KEY['reptiloid'].r + 0.75
        for uid, x, y in (('cp_width', 150, edge), ('cp_range', cp.CP_RANGE + 75, 0)):
            with self.subTest(card=uid):
                self.start()
                e = self.enemy(x, y)
                self.build()
                self.hit()
                self.assertEqual(e.hp, e.max_hp)
                give(self.w, self.p, uid)
                self.build()
                self.hit()
                self.assertLess(e.hp, e.max_hp)

    def test_cp_burn_and_vulnerability_cause_distinct_real_damage(self):
        e = self.enemy(150)
        self.build()
        start = e.hp
        self.hit()
        base = start - e.hp
        give(self.w, self.p, 'cp_vuln')
        give(self.w, self.p, 'cp_burn')
        self.build()
        self.hit(advance=0.3)
        self.assertAlmostEqual(e.st['vuln'][0], 0.1)
        self.assertAlmostEqual(e.st['burn'][0], 4.0)
        self.assertTrue({20, 21} <= {fx[-1] for fx in self.w.fx if fx[0] == 'pulse'})
        before = e.hp
        self.hit(advance=0.125)
        self.assertAlmostEqual(before - e.hp, base * 1.10)
        before = e.hp
        self.w.tick = STATUS_EVERY
        self.w._step_statuses()
        self.assertLess(e.hp, before)

    def test_cp_shred_removes_armor_and_marks_its_target(self):
        e = self.enemy(150)
        e.armor = 120
        self.build()
        before = e.hp
        self.hit()
        base = before - e.hp
        give(self.w, self.p, 'cp_shred')
        self.build()
        self.hit(advance=0.3)
        before = e.hp
        self.hit(advance=0.125)
        self.assertGreater(before - e.hp, base)
        self.assertIn(22, [fx[-1] for fx in self.w.fx if fx[0] == 'pulse'])

    def test_cp_heat_radius_requires_a_source_and_reaches_a_new_target(self):
        card = UPS['cp_heat_r']
        self.assertFalse(eligible(self.p, card))
        give(self.w, self.p, 'cp_heat')
        self.assertTrue(eligible(self.p, card))
        self.cdef._heat_zone(self.w, self.p, self.p.x + 120.0, self.p.y)
        area = self.w.areas[0]
        edge = self.enemy(120, cp.CP_HEAT_R + 14)
        area.fn(self.w, area)
        self.assertEqual(edge.hp, edge.max_hp)
        give(self.w, self.p, 'cp_heat_r')
        self.cdef._heat_zone(self.w, self.p, area.x, area.y)
        self.assertAlmostEqual(area.r, cp.CP_HEAT_R * 1.15)
        area.fn(self.w, area)
        self.assertLess(edge.hp, edge.max_hp)

    def test_compiler_l_decompose_applies_one_percent_per_hit_to_different_maxima(self):
        for hp in (22, 65):
            self.start('compiler_l_decompose')
            e = self.enemy(150, hp=hp)
            self.build()
            b = self.c['beams'][0]
            self.hit()
            self.assertAlmostEqual(e.max_hp - e.hp, b.dps * b.iv + e.max_hp * 0.01)
            self.assertTrue(any(fx[0] == 'pulse' and fx[-1] == 13 for fx in self.w.fx))

    def test_compiler_l_crit_temp_multiplies_actual_explosion_at_the_same_charge(self):
        observed = []
        for cards in (('cp_boom',), ('cp_boom', 'compiler_l_crit_temp')):
            self.start(*cards)
            e, splash = self.enemy(155), self.enemy(155, 50)
            self.c['energy'] = 0.5
            self.c['power'] = 1.5
            self.build()
            self.hit()
            for _ in range(14):
                self.hit(advance=0.125)
            self.assertLess(e.hp, e.max_hp)
            observed.append(splash.max_hp - splash.hp)
        self.assertGreater(observed[0], 0.0)
        self.assertAlmostEqual(observed[1], observed[0] * 1.5)

    def test_compiler_l_penetrate_continues_through_explosions_and_expires(self):
        give(self.w, self.p, 'compiler_l_penetrate')
        give(self.w, self.p, 'compiler_l_crit_temp')
        e = self.enemy(155, hp=400)
        e.armor = 65.0
        self.build()
        for _ in range(116):
            self.hit(advance=0.125)
        self.assertAlmostEqual(e.st['armor_down'][0], cp.CP_PENETRATE)
        hp = e.hp
        self.hit(advance=0.125)
        self.assertGreater(hp - e.hp, self.c['beams'][0].dps * self.c['beams'][0].iv * 0.64)
        self.w.time += 2.0
        self.w._step_statuses()
        self.assertNotIn('armor_down', e.st)

    def test_cp_refract_increases_the_number_and_strength_of_distinct_rays(self):
        first = self.enemy(150)
        give(self.w, self.p, 'cp_refract')
        a = self.build()
        give(self.w, self.p, 'cp_refract')
        b = self.build()
        self.assertEqual((len(a), len(b)), (3, 4))
        self.assertEqual(len({(s['dx'], s['dy']) for s in b}), 4)
        self.assertAlmostEqual(b[1]['pw'] / a[1]['pw'], 1.10 / 1.05)
        self.assertTrue(all(s['skip'] is first for s in b[1:]))

    def test_compiler_l_recursive_refracts_again_only_at_the_next_target(self):
        self.enemy(155)
        self.enemy(255, 44)
        self.enemy(255, -44)
        give(self.w, self.p, 'cp_refract')
        self.assertFalse(any(s['gen'] == 2 for s in self.build()))
        give(self.w, self.p, 'compiler_l_recursive')
        upgraded = self.build()
        nested = [s for s in upgraded if s['gen'] == 2]
        self.assertGreaterEqual(len(nested), 2)
        self.assertTrue(all(s['kind'] == cp.P_CP_RECUR for s in nested))
        self.assertFalse(any(s['gen'] > 2 for s in upgraded))

    def test_compiler_l_cascade_fans_out_from_a_beam_kill_and_stops_at_walls(self):
        self.start('compiler_l_cascade', map_name='campus')
        e = self.enemy(0, -55, hp=0.25)
        self.c['aim'] = -math.pi / 2
        self.build()
        self.hit()
        cascades = [b for b in self.w.beams if b.kind == cp.P_CP_CASCADE]
        self.assertEqual(len(cascades), 3)
        self.assertTrue(all((b.x0, b.y0) == (e.x, e.y) for b in cascades))
        for b in cascades:
            distance = math.hypot(b.x1 - b.x0, b.y1 - b.y0)
            real, _, _ = self.w.nav.raycast(b.x0, b.y0, (b.x1 - b.x0) / distance, (b.y1 - b.y0) / distance, 460)
            self.assertAlmostEqual(real, distance)
        unrelated = self.enemy(100)
        self.w.kill_enemy(unrelated, make_ctx(self.p, 'dot'))
        self.w.drain_events()
        self.assertEqual(len([b for b in self.w.beams if b.kind == cp.P_CP_CASCADE]), 3)

    def test_compiler_l_supercond_requires_real_intersection_and_respects_stronger_vulnerability(self):
        give(self.w, self.p, 'compiler_l_supercond')
        e = self.enemy(135)
        x, y = e.x, e.y
        a = dict(ox=x-110, oy=y, x1=x+110, y1=y, pw=1.0)
        divergent = dict(ox=x-110, oy=y+5, x1=x+50, y1=y+80, pw=1.0)
        self.cdef._cross(self.w, self.p, [a, divergent])
        self.assertEqual(e.hp, e.max_hp)
        b = dict(ox=x, oy=y-70, x1=x, y1=y+100, pw=0.5)
        self.w.add_status(e, 'vuln', 0.35, 3.0, self.p, set=True)
        self.cdef._cross(self.w, self.p, [a, b])
        self.assertAlmostEqual(e.max_hp - e.hp, self.c['dps'] * 0.25 * 1.5 * cp.CP_CROSS_IV * 1.35)
        self.assertEqual(e.st['vuln'][0], 0.35)
        self.assertTrue(any(fx[0] == 'pulse' and fx[-1] == 17 for fx in self.w.fx))

    def test_compiler_l_thermal_adds_and_expires_each_layer_independently(self):
        give(self.w, self.p, 'compiler_l_thermal')
        e = self.enemy(155)
        self.cdef._heat_zone(self.w, self.p, e.x, e.y)
        self.w.time += 1.0
        self.cdef._heat_zone(self.w, self.p, e.x, e.y)
        self.assertEqual(len(self.w.areas), 1)
        area = self.w.areas[0]
        self.assertEqual(area.kind, 'cp_thermal')
        area.fn(self.w, area)
        self.assertAlmostEqual(e.max_hp - e.hp, cp.CP_HEAT_DMG * 2)
        self.w.time += 1.1
        before = e.hp
        area.fn(self.w, area)
        self.assertAlmostEqual(before - e.hp, cp.CP_HEAT_DMG)
        self.w.time += 1.0
        before = e.hp
        area.fn(self.w, area)
        self.assertEqual(e.hp, before)

    def test_compiler_l_nolimit_restores_primary_movement_and_keeps_alt_constraints(self):
        self.p.inp['fire'] = True
        self.p.aim = math.pi / 2
        self.cdef.tick(self.w, self.p, self.w.dt)
        self.assertLess(self.p.move_mul, 1.0)
        self.assertLess(self.c['aim'], self.p.aim)
        give(self.w, self.p, 'compiler_l_nolimit')
        self.cdef.tick(self.w, self.p, self.w.dt)
        self.assertEqual(self.p.move_mul, 1.0)
        self.assertEqual(self.c['aim'], self.p.aim)
        self.cdef.secondary(self.w, self.p)
        self.cdef.tick(self.w, self.p, self.w.dt)
        self.assertEqual(self.p.move_mul, cp.CP_ALT_MOVE)

    def test_compiler_l_kinetic_uses_movement_and_combines_with_shift(self):
        give(self.w, self.p, 'compiler_l_kinetic')
        self.p.inp['fire'] = True
        self.cdef.tick(self.w, self.p, self.w.dt)
        self.assertEqual(self.c['kin'], 1.0)
        self.p.inp['mx'] = 1
        self.p.x += 2.0
        self.cdef.tick(self.w, self.p, self.w.dt)
        throttled = self.c['kin']
        self.cdef.shift(self.w, self.p)
        self.p.x += self.p.s['speed'] * self.w.dt
        self.cdef.tick(self.w, self.p, self.w.dt)
        self.assertGreater(self.c['kin'], throttled)
        self.cdef.tick(self.w, self.p, self.w.dt)
        self.assertEqual(self.c['kin'], 1.0)

    def test_compiler_l_feedback_destroys_only_intersecting_projectiles_and_charges_per_hit(self):
        give(self.w, self.p, 'compiler_l_feedback')
        x, y = self.p.x, self.p.y
        keep = self.w.efire(E_SHOT, x+140, y+80, -250, 0, 10)
        for i in range(4):
            self.w.efire(E_SHOT, x+100+i*25, y+6, -250, 0, 10)
        self.cdef._clear_bullets(self.w, self.p, self.build())
        self.assertEqual(self.w.eb, [keep])
        self.assertAlmostEqual(self.c['energy'], 0.16)
        self.assertEqual(sum(fx[0] == 'pulse' and fx[-1] == 15 for fx in self.w.fx), 4)

    def test_compiler_l_continuous_reduces_the_other_cooldown_only_on_successful_cast(self):
        give(self.w, self.p, 'compiler_l_continuous')
        self.p.cd['shift'] = 4.0
        self.cdef.secondary(self.w, self.p)
        self.assertEqual(self.p.cd['shift'], 2.0)
        self.cdef.secondary(self.w, self.p)
        self.assertEqual(self.p.cd['shift'], 2.0)
        self.p.cd['shift'] = 0.0
        self.p.cd['alt'] = 1.2
        self.cdef.shift(self.w, self.p)
        self.assertEqual(self.p.cd['alt'], 0.0)
        self.assertEqual(sum(fx[0] == 'pulse' and fx[-1] == 16 for fx in self.w.fx), 2)

    def test_compiler_l_optimize_converts_faster_preparation_to_beam_damage(self):
        def firing_ticks():
            self.p.inp['fire'] = True
            n = 0
            while not self.c['active']:
                self.cdef.primary(self.w, self.p)
                n += 1
            return n

        base = firing_ticks()
        self.start('cp_prep', 'compiler_l_optimize')
        self.assertLess(firing_ticks(), base)
        self.assertAlmostEqual(self.build()[0]['pw'], 1.0 + 0.3 * 0.45)


if __name__ == '__main__':
    unittest.main(verbosity=2)
