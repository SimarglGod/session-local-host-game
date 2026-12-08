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
from sgame.classes.pusher import PU_BLAST_R
from sgame.defs import ALLY, EF_BOSS, EF_SUMMONED
from sgame.director import SESSION_COUNTS
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.entities import make_ctx
from sgame.hazards import Z_CIRCLE, ZF_CANCELLED, ZONE_AFTERGLOW
from sgame.units import ST_ARTY, ST_LASER, ST_TURRET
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

    def test_pusher_frequency_scales_a_weak_echo_by_its_actual_damage(self):
        w, p = game('pusher')
        give(w, p, 'pusher_l_freq')
        e = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 120, p.y, hp_mul=50)
        e.armor = 0
        w._build_hash()
        for i, power in enumerate((1.0, 0.4, 0.16), 1):
            wave = p.cdef._wave(w, p, 0.0, p.x, p.y, power, i - 1, i, kind='echo')['f']
            wave.dist = 125.0
            before = e.hp
            w._front_hit(wave)
            w.drain_events()
            # The third hit also detonates. Only the increment before that threshold is isolated here.
            if i < p.c['res_thr']:
                self.assertAlmostEqual(before - e.hp, wave.dmg * (1.0 + 0.08 * i))
            self.assertEqual(p.cdef._pd(e)['freq'], i)
            w.time += 0.25
        diameters = [fx[3] for fx in w.fx if fx[0] == 'pulse' and fx[-1] == 18]
        self.assertEqual(diameters, [e.r + 10.0 + 2.0 * i for i in range(1, 4)])

    def test_pusher_chain_spreads_to_neighbors_and_collective_counts_only_live_marks(self):
        for cards, neighbors, factor in (((), 0, 1.0), (('pusher_l_collective',), 0, 1.0),
                                          (('pusher_l_collective', 'pusher_l_chain'), 2, 1.16)):
            with self.subTest(cards=cards, neighbors=neighbors):
                w, p = game('pusher')
                for uid in cards:
                    give(w, p, uid)
                kind = ETYPE_BY_KEY['reptiloid'].id
                center = w.spawn_enemy(kind, p.x + 120, p.y, hp_mul=50)
                crowd = [w.spawn_enemy(kind, center.x, center.y + y, hp_mul=50) for y in (30, -30, PU_BLAST_R * 1.10)]
                center.armor = 0
                w._build_hash()
                w.add_status(center, 'res', 1.0, 4.0, p, stacks=p.c['res_thr'])
                for e in crowd[:neighbors]:
                    w.add_status(e, 'res', 1.0, 4.0, p)
                p.cdef._pd(center)['sched'] = 1
                p.cdef._on_res(w, p, make_ctx(p, 'res'), center, 0, 0)
                self.assertAlmostEqual(center.max_hp - center.hp, p.c['blast_dmg'] * factor)
                self.assertFalse(center.st.get('res'))
                if 'pusher_l_chain' in cards:
                    self.assertEqual([e.st['res'][2] for e in crowd], [2, 2, 1])
                    self.assertEqual(sum(fx[0] == 'link' and fx[-1] == 6 for fx in w.fx), 3)
                    self.assertCountEqual([evt[3] for evt in w.evq if evt[0] == 'res'], crowd[:2])

    def test_deployer_overdrive_heats_on_fire_then_cools_without_a_target(self):
        w, p = game('deployer')
        give(w, p, 'deployer_l_overdrive')
        turret = w.spawn_struct(p, ST_TURRET, p.x + 110, p.y)
        target = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 250, p.y, hp_mul=50)
        w._build_hash()
        p.cdef._refresh_targets(w, p, [turret])
        self.assertIs(turret.tgt, target)
        turret.d['fcd'] = 0.4
        p.cdef._step_structs(w, p, w.dt, [turret])
        self.assertEqual(turret.d['heat'], 0.0)
        base = turret.dmg
        initial = turret.hp
        for _ in range(round(9.0 / w.dt)):
            w.time += w.dt
            p.cdef._step_structs(w, p, w.dt, [turret])
        self.assertGreater(turret.dmg, base * 1.25)
        self.assertAlmostEqual(turret.hp, initial * 0.96)
        self.assertGreater(len(w.pb), 10)
        target.dead = True
        heat = turret.d['heat']
        wear = turret.d['wear2']
        for _ in range(round(2.0 / w.dt)):
            w.time += w.dt
            p.cdef._step_structs(w, p, w.dt, [turret])
        self.assertAlmostEqual(turret.d['heat'], heat - 4.0)
        self.assertEqual(turret.d['wear2'], wear)

    def test_deployer_laser_respects_cover_and_megastructure_rate(self):
        w, p = game('deployer', 'campus')
        laser = w.spawn_struct(p, ST_LASER, p.x, p.y)
        arty = w.spawn_struct(p, ST_ARTY, p.x, p.y)
        kind = ETYPE_BY_KEY['reptiloid'].id
        hidden = next((p.x + math.cos(a) * d, p.y + math.sin(a) * d)
                      for a in (i * math.tau / 32 for i in range(32)) for d in range(100, 681, 15)
                      if w.nav.is_free(p.x + math.cos(a) * d, p.y + math.sin(a) * d, 14) and
                      not w.nav.los(p.x, p.y, p.x + math.cos(a) * d, p.y + math.sin(a) * d))
        e = w.spawn_enemy(kind, *hidden, hp_mul=50)
        w._build_hash()
        p.cdef._refresh_targets(w, p, [laser, arty])
        self.assertIsNone(laser.tgt)
        self.assertIs(arty.tgt, e)
        laser.tgt = e
        laser.cd = laser.cd2 = 0.0
        w.step_structs()
        self.assertFalse(w.beams)
        e.x, e.y = p.x + 32, p.y
        w._build_hash()
        periods = []
        for ids in ((), ('deployer_l_mega',)):
            for uid in ids:
                give(w, p, uid)
            p.cdef._refresh_targets(w, p, [laser, arty])
            p.cdef._step_structs(w, p, w.dt, [laser, arty])
            laser.cd = 0.0
            w.step_structs()
            periods.append(laser.cd)
        self.assertGreater(len(w.beams), 1)
        self.assertAlmostEqual(periods[0] / periods[1], 1.04)

    def test_deployer_grid_copies_live_values_without_looping_or_replacing_own_statuses(self):
        w, p = game('deployer')
        give(w, p, 'dp_up_net')
        give(w, p, 'deployer_l_grid')
        donor = w.add_player('donor', 'Medic', 'patcher')
        bridge = w.add_player('bridge', 'Bridge', 'spammer')
        remote = w.add_player('remote', 'Remote', 'context')
        x, y = p.x, p.y
        p.x, p.y = x - 180, y
        donor.x, donor.y = x - 200, y
        bridge.x, bridge.y = x, y
        remote.x, remote.y = x + 250, y
        for dx in (-270, -190, 190, 270):
            w.spawn_struct(p, ST_TURRET, x + dx, y)
        w.rebuild_networks()
        self.assertEqual(len(w.nets), 2)
        w.time = 10.0
        donor.s['buff'] = 1.5
        p.s['buff'] = 4.0
        w.add_status(donor, 'dmg_up', 0.20, 1.0, donor)
        w.add_status(bridge, 'dmg_up', 0.10, 4.0)
        native = bridge.st['dmg_up'][:]
        p.cdef._share_buffs(w, p)
        w.recalc(bridge)
        w.recalc(remote)
        self.assertAlmostEqual(bridge.s['dmg'], 1.30)
        self.assertAlmostEqual(remote.s['dmg'], 1.10)
        self.assertEqual(bridge.st['dmg_up'], native)
        self.assertIn(('link', donor.x, donor.y, bridge.x, bridge.y, 7), w.fx)
        w.time += 1.01
        w.step_players()
        self.assertAlmostEqual(bridge.s['dmg'], 1.10)
        p.cdef._share_buffs(w, p)
        self.assertFalse(bridge.grid_buffs)
        self.assertAlmostEqual(donor.grid_buffs['dmg_up'][0], 0.10)
        w.nets.clear()
        p.cdef._share_buffs(w, p)
        self.assertTrue(all(not q.grid_buffs for q in w.plist))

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
