# -*- coding: utf-8 -*-
"""Focused acceptance regressions for SESSION_FINAL_SPEC."""
import math
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from sgame import net, upgrades
from sgame.config import FREE_RARITY
from sgame.defs import ENEMY, P_BULLET
from sgame.director import SESSION_COUNTS
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.enemies.fam1_english import _hw_buff, _hw_unbuff, beh_book
from sgame.entities import make_ctx
from sgame.hazards import Z_RECT
from sgame.maps import MAP_ORDER
from sgame.units import AS_FOLLOW, AS_ROAM, ST_ARTY, ST_TURRET
from sgame.upgrades import give
from sgame.world import World


def scenario(cls, map_name='campus', party=1):
    w = World(map_name, seed=211)
    p = w.add_player('lead', 'Студент', cls)
    for i, other in enumerate(c for c in net.CLASS_ORDER if c != cls):
        if i >= party - 1:
            break
        w.add_player(str(i), other, other)
    w.start()
    w.phase = 'wave'
    return w, p


class FinalSpecRegressions(unittest.TestCase):
    def test_textbook_warns_before_firing_and_keeps_its_aim(self):
        w, p = scenario('spammer', 'complex')
        e = w.spawn_enemy(ETYPE_BY_KEY['textbook'].id, p.x - 245.0, p.y)
        e.tgt, e.los, e.d = p, True, {'cd': 0.0}
        beh_book(w, e, 1.0 / 30.0)
        self.assertAlmostEqual(e.tele, 0.32)
        self.assertEqual(len(w.eb), 0)
        w.time = 0.22
        p.y += 60.0
        beh_book(w, e, 1.0 / 30.0)
        self.assertEqual(len(w.eb), 0)
        w.time = 0.36
        beh_book(w, e, 1.0 / 30.0)
        self.assertEqual(len(w.eb), 3)
        self.assertAlmostEqual(w.eb[1].vx, e.def_.params['pspd'])
        self.assertAlmostEqual(w.eb[1].vy, 0.0)
        self.assertEqual(e.tele, 0.0)

    def test_health_cards_change_real_health_and_barrier_synergy(self):
        w, p = scenario('deployer')
        self.assertEqual(p.max_hp, 140.0)
        w.hurt_player(p, 30)
        loss = p.max_hp - p.hp
        give(w, p, 'u_hp')
        self.assertEqual(p.max_hp, 165.0)
        self.assertAlmostEqual(p.hp, p.max_hp - loss)
        base_regen = p.s['regen']
        give(w, p, 'l_endurance')
        self.assertAlmostEqual(p.s['regen'], base_regen * 1.0165)
        self.assertAlmostEqual(w.add_barrier(p, 100.0), 101.65)
        give(w, p, 'u_barrier')
        self.assertAlmostEqual(w.add_barrier(p, 100.0), 101.65 * 1.25)

    def test_devotion_uses_most_damaged_critical_developer(self):
        w, p = scenario('spammer', 'twin')
        give(w, p, 'l_devotion')
        self.assertEqual(p.s['dmg'], 1.0)
        d = [target for target in w.devs if target.kind == 'dev'][1]
        w.hurt_dev(d, d.max_hp * 0.5)
        w.step()
        self.assertAlmostEqual(p.s['dmg'], 1.3)
        self.assertTrue(any(mark[1] == 'devotion' for mark in w.marks))

    def test_snowball_stacks_expire_individually(self):
        from sgame.enemies.core import ETYPE_BY_KEY
        from sgame.entities import make_ctx

        w, p = scenario('spammer', 'complex')
        give(w, p, 'l_snowball')
        for expected in (1.02, 1.04):
            enemy = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 120.0, p.y)
            w.hurt_enemy(enemy, 999, make_ctx(p, 'primary'))
            for _ in range(3):
                w.step()
            self.assertAlmostEqual(p.s['dmg'], expected)
            for _ in range(60):
                w.step()
        while w.time < 7.0:
            w.step()
        self.assertAlmostEqual(p.s['dmg'], 1.02)
        while w.time < 9.0:
            w.step()
        self.assertAlmostEqual(p.s['dmg'], 1.0)

    def test_last_chance_prevents_one_lethal_hit_and_has_reuse_time(self):
        w, p = scenario('spammer')
        give(w, p, 'l_last_chance')
        w.hurt_player(p, 10000)
        self.assertFalse(p.dead or p.downed)
        self.assertAlmostEqual(p.hp, p.max_hp * 0.3)
        self.assertEqual(p.prevent_cd, 90.0)
        self.assertEqual(p.inv, 2.0)
        self.assertTrue(any(fx[0] == 'pulse' for fx in w.fx))
        for _ in range(62):
            w.step()
        w.hurt_player(p, 10000)
        self.assertTrue(p.dead or p.downed)

    def test_double_efficiency_counts_distinct_buffs_and_they_expire(self):
        w, p = scenario('spammer')
        give(w, p, 'l_double')
        w.add_status(p, 'armor_up', 10, 0.1, p)
        w.add_status(p, 'armor_up', 10, 0.1, p)
        w.add_status(p, 'speed_up', 0.15, 2, p)
        w.step()
        self.assertEqual(p.s['buff_count'], 2)
        self.assertAlmostEqual(p.s['rate'], 1.06)
        self.assertTrue(any(mark[1] == 'buff_synergy' for mark in w.marks))
        for _ in range(7):
            w.step()
        self.assertAlmostEqual(p.s['rate'], 1.03)

    def test_quiz_and_attack_announcements_have_typed_wire_events(self):
        from sgame.net import _pack_fx

        self.assertEqual(_pack_fx(('boss_atk', 512, 'fan')), b'\x12\x00\x02\x00\x00\x03fan')
        text = _pack_fx(('text', 1.0, 2.0, 'Q', 3))
        self.assertEqual(text[0], 15)
        self.assertEqual(text[-3:], b'\x03\x01Q')
        quiz = _pack_fx(('quiz', 1.0, 2.0, 50.0, '2 + 2', ['4', '8'], 0, 0.0))
        self.assertEqual(quiz[0], 28)
        self.assertIn(b'\x052 + 2\x02\x014\x018', quiz)

    def test_much_uses_range_and_line_of_sight(self):
        from sgame.enemies.fam1_english import MUCH, beh_much

        w, p = scenario('spammer', 'complex')
        e = w.spawn_enemy(MUCH.id, p.x + 420, p.y)
        e.tgt, e.los, e.d = p, True, {'cd': 0.0}
        beh_much(w, e, w.dt)
        self.assertFalse(w.zones)
        e.x = p.x + 145
        e.los = False
        beh_much(w, e, w.dt)
        self.assertFalse(w.zones)
        e.los = True
        beh_much(w, e, w.dt)
        self.assertEqual(len(w.zones), 1)
        self.assertEqual(w.zones[0].r, MUCH.params['rad'])

    def test_quick_alt_press_survives_release_before_the_tick(self):
        w, p = scenario('context', 'complex')
        w.set_input(p, {'seq': 1, 'ap': 1})
        w.set_input(p, {'seq': 2, 'alt': False})
        w.step()
        self.assertGreater(p.c['ovf_t'], 0)
        overflow = next(mark for mark in w.marks if mark[1] == 'aura_overflow')
        self.assertAlmostEqual(overflow[4], p.c['radius'])
        self.assertFalse(p.inp['alt_press'])

    def test_deployer_overclock_changes_output_and_visual_only_while_active(self):
        w, p = scenario('deployer', 'complex')
        s = w.spawn_struct(p, ST_TURRET, p.x + 150, p.y)
        w.step()
        base_damage = s.dmg
        give(w, p, 'dp_t_overclock')
        w.step()
        self.assertAlmostEqual(s.dmg, base_damage)
        self.assertEqual(s.d['boost_glow'], 0)
        p.cdef.secondary(w, p)
        w.step()
        self.assertAlmostEqual(s.dmg / base_damage, 2.68)
        self.assertGreater(s.d['boost_glow'], 0)

    def test_antilev_dies_before_its_telegraphed_explosion(self):
        from sgame.enemies.fam0_physics import ANTILEV
        from sgame.enemies.core import bomber

        w, p = scenario('spammer', 'complex')
        e = w.spawn_enemy(ANTILEV.id, p.x + 30.0, p.y)
        e.tgt, e.los = p, True
        bomber(w, e, w.dt)
        self.assertEqual(w.zones[0].r, ANTILEV.params['rad'])
        self.assertEqual(w.zones[0].follow, e)
        w.kill_enemy(e, make_ctx(p, 'primary'))
        w.step_hazards()
        self.assertEqual(w.zone_aftermath[-1][1], 2)
        self.assertEqual(p.hp, p.max_hp)

    def test_circuit_detonations_do_not_share_a_slot_budget(self):
        w, p = scenario('pusher', 'complex')
        give(w, p, 'pusher_l_circuit')
        w.rnd.random = lambda: 0.0
        source = make_ctx(p, 'wave')
        source.chain = 1
        for i in range(32):
            enemy = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 130.0 + i, p.y, hp_mul=100)
            p.cdef._pd(enemy)['sched'] = 1
            p.cdef._on_res(w, p, source, enemy, 0, 0)
        self.assertEqual(len(w.fronts), 32)
        self.assertTrue(all(front.kind == 'wave_circuit' for front in w.fronts))

    def test_echo_can_continue_past_two_generations(self):
        w, p = scenario('pusher', 'complex')
        give(w, p, 'pu_echo')
        give(w, p, 'pusher_l_echo')
        w.rnd.random = lambda: 0.0
        p.cdef.primary(w, p)
        for _ in range(60):
            w.step()
        self.assertTrue(any(f.d['gen'] >= 3 and f.kind == 'wave_echo' for f in w.fronts))

    def test_mixed_orchestrator_modules_keep_attack_and_support(self):
        from sgame.units import AS_HEAVY, AS_MEDIC, AS_BUFFER

        w, p = scenario('orchestrator', 'complex', party=2)
        ally = w.plist[1]
        ally.x, ally.y, ally.hp = p.x + 20, p.y, ally.max_hp / 2
        for card in ('or_up_spec_hv', 'or_up_spec_md', 'or_up_spec_bf'):
            give(w, p, card)
        unit = p.cdef._spawn(w, p, p.x, p.y, p.c['spec'])
        self.assertEqual(unit.kind, AS_HEAVY | AS_MEDIC | AS_BUFFER)
        self.assertGreater(unit.dmg, 0)
        unit.cd = 0.8
        w.step_agents()
        self.assertGreater(ally.hp, ally.max_hp / 2)
        self.assertIn('rate_up', ally.st)
        self.assertGreater(unit.cd, 0)

    def test_compiler_retains_fixed_energy_and_legendary_decay_only_above_it(self):
        w, p = scenario('compiler', 'complex')
        give(w, p, 'cp_store')
        p.c['energy'] = 1.0
        p.cdef._stop_beam(w, p)
        for _ in range(10):
            w.step()
        self.assertAlmostEqual(p.c['energy'], 0.25)

        give(w, p, 'compiler_l_saved')
        p.c['energy'] = 1.0
        p.cdef._stop_beam(w, p)
        self.assertAlmostEqual(p.c['energy'], 1.0)
        for _ in range(15):
            w.step()
        self.assertAlmostEqual(p.c['energy'], 0.7)
        for _ in range(60):
            w.step()
        self.assertAlmostEqual(p.c['energy'], 0.25)

    def test_probability_previews_three_areas_and_selects_only_one(self):
        from sgame.bosses.b9_zlo import Zlo, atk_probability

        w, p = scenario('spammer', 'complex')
        e = w.spawn_enemy(ETYPE_BY_KEY[Zlo.key].id, p.x + 260, p.y, hp_mul=4600)
        e.d, e.tgt = {'rep': {}}, p
        atk_probability(w, e, 0.09, w.dt)
        self.assertEqual(len([area for area in w.areas if area.kind == 'probability_hint']), 3)
        self.assertFalse(w.zones)
        self.assertFalse(w.eb)
        atk_probability(w, e, 1.05, w.dt)
        self.assertEqual(len(w.zones), 1)
        self.assertIn((w.zones[0].x, w.zones[0].y), e.d['rep']['probability'])
        self.assertEqual(len(w.eb), 1)

    def test_d01_fifo_and_dismantle_on_three_maps(self):
        for map_name in MAP_ORDER:
            with self.subTest(map=map_name):
                w, p = scenario('deployer', map_name)
                p.x, p.y = w.devs[0].x, w.devs[0].y
                p.c['max_structs'] = 3
                x, y = p.x, p.y
                seq = 0

                def input_at(px, py, **action):
                    nonlocal seq
                    p.c['fcd'] = 0.0
                    p.c['chg'][:] = [0.0] * 3
                    seq += 1
                    msg = {'seq': seq, 'ax': px, 'ay': py, **action}
                    w.set_input(p, msg)
                    w.step_players()
                    return msg

                def alive():
                    return [s for s in w.structs if not s.dead]

                input_at(x - 180, y - 120, fp=True, f=True)
                w.step_players()
                self.assertEqual(len(alive()), 1)
                input_at(x, y - 180, fp=True)
                input_at(x + 180, y - 120, fp=True)
                self.assertEqual(len(alive()), 3)
                a, b, c = alive()
                a.lvl = 3
                input_at(0, 0, fp=True)
                self.assertEqual(alive(), [a, b, c])
                self.assertTrue(all(t <= 0.0 for t in p.c['chg']))

                replay = input_at(x - 150, y + 100, fp=True)
                d = alive()[-1]
                self.assertEqual(alive(), [b, c, d])
                self.assertEqual((d.kind, d.lvl), (ST_TURRET, 0))
                p.c['fcd'] = 0.0
                w.set_input(p, replay)
                w.step_players()
                self.assertEqual(alive(), [b, c, d])

                p.mods['dp_u_arty'] = 1.0
                input_at(x + 150, y + 100, q=True, fp=True)
                e = alive()[-1]
                self.assertEqual(alive(), [c, d, e])
                self.assertEqual((e.kind, e.lvl), (ST_ARTY, 0))
                p.mods['dp_l_hot'] = 1.0
                input_at(c.x, c.y, x=True)
                self.assertEqual(alive(), [d, e])
                self.assertFalse(p.c['hot'])
                self.assertTrue(all(t <= 0.0 for t in p.c['chg']))

    def test_o01_modes_are_for_new_agents_and_q_replay_is_ignored(self):
        w, p = scenario('orchestrator')
        a = w.spawn_agent(p, AS_ROAM, p.x - 55, p.y, mode=AS_ROAM)
        p.c['max_agents'] = 1
        q = {'seq': 1, 'q': True, 'ax': p.x + 60, 'ay': p.y}
        w.set_input(p, q)
        w.step_players()
        self.assertEqual(p.c['mode'], AS_FOLLOW)
        self.assertEqual(a.mode, AS_ROAM)
        w.set_input(p, q)
        w.step_players()
        self.assertEqual(p.c['mode'], AS_FOLLOW)
        p.cdef.primary(w, p)
        self.assertTrue(a.dead)
        self.assertEqual(w.agents[-1].mode, AS_FOLLOW)
        p.ax, p.ay = 0, 0
        p.cdef.shift(w, p)
        self.assertEqual(p.cd['shift'], 0.0)

    def test_project_keeps_choices_and_queue_at_next_wave(self):
        w, p = scenario('context')
        w.offer_cards(p, 'project', FREE_RARITY)
        w.offer_cards(p, 'wave', FREE_RARITY)
        previous = w.pending_cards(p)
        w.start_wave()
        self.assertEqual(w.pending_cards(p), previous)
        self.assertEqual(previous['queued'], 1)
        self.assertTrue(w.pick(p, previous['c'][0][0], previous['s']))
        self.assertEqual(w.pending_cards(p)['src'], 'wave')
        self.assertFalse(w.pick(p, previous['c'][0][0], previous['s']))

    def test_project_overhealing_grows_developer_from_starting_health(self):
        w, _ = scenario('context')
        d = w.devs[0]
        self.assertEqual(d.base_hp, 3000)
        for expected in (3600, 4200):
            w.proj.complete()
            self.assertEqual((d.hp, d.max_hp), (expected, expected))
        d.hp -= 300
        w.proj.complete()
        self.assertEqual((d.hp, d.max_hp), (4500, 4500))

    def test_rect_impact_survives_full_fx_queue_and_only_hits_inside(self):
        w, p = scenario('spammer', party=2)
        q = w.plist[1]
        q.x, q.y = p.x + 230, p.y
        p.inv = q.inv = 0
        hp, other_hp = p.hp, q.hp
        z = w.zone(Z_RECT, p.x, p.y, 0, 0.1, 21, ENEMY, w=110, h=62, ang=0.25, rep=2, gap=0.4)
        w.fx[:] = [('pulse', p.x, p.y, 10.0, 1)] * 400
        w._build_thash()
        w.step_hazards()
        self.assertEqual(p.hp, hp)
        for _ in range(3):
            w.time += w.dt
            w.step_hazards()
        self.assertLess(p.hp, hp)
        self.assertEqual(q.hp, other_hp)
        self.assertFalse(any(fx[0] == 'strike' for fx in w.fx))
        frame_time, state, frame = w.zone_aftermath[-1]
        self.assertEqual((frame.id, frame.w, frame.h, frame.ang, state), (z.id, 110, 62, 0.25, 1))
        payload = net.build_snapshot(w)
        self.assertIn(net.S_ZONE.pack(frame.id, Z_RECT, ENEMY, 0,
                                      round(frame.x * 8), round(frame.y * 8), 0, 880, 496,
                                      net._ang8(frame.ang), 0, round((w.time - frame_time) * 1000),
                                      230, 1), payload)

    def test_schedule_uses_party_size_and_all_stage_targets(self):
        for party in (1, 2, 4, 8):
            w, _ = scenario('spammer', party=party)
            factors = (1, 1.5, 1.95, 2.4, 2.8, 3.15, 3.5, 3.85)
            for stage, counts in enumerate(SESSION_COUNTS):
                for i, count in enumerate(counts):
                    w.dir.wave = stage * 4 + i
                    w.dir.start_wave()
                    self.assertEqual(w.dir.total, round(count * factors[party - 1]))
                    self.assertGreater(len({round(it[2]) for it in w.dir.sched}), 20)
            w.plist[-1].online = False
            w.dir.wave = 0
            w.dir.start_wave()
            self.assertEqual(w.dir.total, round(SESSION_COUNTS[0][0] * factors[max(1, party - 1) - 1]))

    def test_context_core_damage_and_render_radius_match(self):
        w, p = scenario('context')
        upgrades.give(w, p, 'ctx_center')
        r = p.c['radius']
        tid = ETYPE_BY_KEY['reptiloid'].id
        inner = w.spawn_enemy(tid, p.x + r * 0.2, p.y)
        outer = w.spawn_enemy(tid, p.x + r * 0.6, p.y)
        w._build_hash()
        p.cdef._aura(w, p)
        p.cdef.visuals(w, p)
        self.assertTrue(math.isclose(inner.max_hp - inner.hp, (outer.max_hp - outer.hp) * 1.35))
        mark = next(m for m in w.marks if m[1] == 'aura_core')
        self.assertEqual(mark[2:5], (p.x, p.y, r * 0.35))

    def test_coop_cards_and_structure_upgrades_are_gated(self):
        w, p = scenario('deployer')
        ids = {u.id for u in upgrades.candidates(p, w=w)}
        self.assertNotIn('u_near', ids)
        self.assertNotIn('u_revive', ids)
        self.assertNotIn('dp_t_node', ids)
        upgrades.give(w, p, 'dp_u_node')
        self.assertIn('dp_t_node', {u.id for u in upgrades.candidates(p, w=w)})
        w.add_player('other', 'Контекст', 'context')
        self.assertIn('u_near', {u.id for u in upgrades.candidates(p, w=w)})

    def test_delayed_duplicate_has_its_own_launch(self):
        w, p = scenario('autocomplete')
        upgrades.give(w, p, 'ac_extra')
        tid = ETYPE_BY_KEY['reptiloid'].id
        first = w.spawn_enemy(tid, p.x + 95, p.y)
        second = w.spawn_enemy(tid, p.x + 170, p.y)
        w._build_hash()
        p.cdef.primary(w, p)
        self.assertEqual(len(w.pb), 1)
        self.assertIs(w.pb[0].tgt, first)
        w.time += 0.17
        p.cdef.tick(w, p, w.dt)
        self.assertEqual(len(w.pb), 1)
        w.time += 0.02
        p.cdef.tick(w, p, w.dt)
        self.assertEqual(len(w.pb), 2)
        self.assertIs(w.pb[1].tgt, second)

    def test_autocomplete_projectile_hooks_accept_generic_projectile_data(self):
        w, p = scenario('autocomplete')
        upgrades.give(w, p, 'ac_chain')
        upgrades.give(w, p, 'ac_hypno')
        tid = ETYPE_BY_KEY['reptiloid'].id
        x, y = p.x + 120, p.y
        first = w.spawn_enemy(tid, x, y, hp_mul=10.0)
        near = w.spawn_enemy(tid, x, y + 100, hp_mul=10.0)
        w._build_hash()
        cx = make_ctx(p, 'reflection')
        w.fire(P_BULLET, x - 30, y, 1000, 0, 4, cx, d={'status': (('slow', 0.1, 1.0),)})
        w.step_projectiles()
        self.assertLess(first.hp, first.max_hp)
        self.assertNotIn('hypno', first.st or {})
        self.assertEqual(near.hp, near.max_hp)
        p.cdef.fire_missile(w, p, x - 12, y, 0, 5, first, cx)
        w.step_projectiles()
        self.assertIn('hypno', first.st)
        self.assertLess(near.hp, near.max_hp)
        self.assertTrue(any(fx[0] == 'link' for fx in w.fx))

    def test_emergency_repair_has_hysteresis_and_reduces_damage(self):
        w, p = scenario('deployer')
        upgrades.give(w, p, 'dp_up_shutdown')
        s = w.spawn_struct(p, ST_TURRET, p.x + 100, p.y)
        s.hp = s.max_hp * 0.32
        p.cdef.tick(w, p, w.dt)
        self.assertTrue(s.d['shut'])
        hp = s.hp
        w.hurt_unit(s, 10.0)
        self.assertAlmostEqual(s.hp, hp - 5)
        for _ in range(round(2.0 / w.dt)):
            p.cdef.tick(w, p, w.dt)
        self.assertTrue(s.d['shut'])
        self.assertGreater(s.hp, hp)
        for _ in range(round(2.0 / w.dt)):
            p.cdef.tick(w, p, w.dt)
        self.assertFalse(s.d['shut'])
        self.assertGreaterEqual(s.hp, s.max_hp * 0.7)

    def test_standing_waves_stay_in_place_and_stack_locally(self):
        w, p = scenario('pusher')
        cx = make_ctx(p, 'primary')
        a = p.cdef._standing(w, p, cx, 96, 96, 84)
        original = a.x, a.y
        power = a.power
        for i in range(1, 25):
            p.cdef._standing(w, p, cx, 96 + 64 * i, 96, 84)
        self.assertEqual(len(w.areas), 25)
        w.time = 0.2
        again = p.cdef._standing(w, p, cx, 100, 94, 84)
        self.assertIs(again, a)
        self.assertEqual((a.x, a.y), original)
        self.assertAlmostEqual(a.power, power * 2)
        w.time = 1.41
        p.cdef._standing_damage(w, a)
        self.assertAlmostEqual(a.power, power)
        self.assertEqual(p.cdef._new_intersections(w, p.c, 101, [102], 96, 96), 1)
        self.assertEqual(p.cdef._new_intersections(w, p.c, 102, [101], 100, 94), 0)
        self.assertEqual(p.cdef._new_intersections(w, p.c, 102, [103], 100, 94), 1)

    def test_o02_escort_keeps_existing_orders(self):
        w, p = scenario('orchestrator', party=2)
        mate = w.plist[1]
        a = w.spawn_agent(p, AS_ROAM, p.x - 55, p.y, mode=AS_ROAM)
        upgrades.give(w, p, 'or_up_assign')
        p.cdef.q(w, p)
        p.cdef.q(w, p)
        p.ax, p.ay = mate.x, mate.y
        p.cdef.primary(w, p)
        escort = w.agents[-1]
        self.assertIs(escort.follow, mate)
        self.assertEqual(a.mode, AS_ROAM)
        self.assertIsNone(a.follow)
        p.cdef.q(w, p)
        self.assertIs(escort.follow, mate)

    def test_sandbox_dispatches_and_spawns_the_requested_late_wave(self):
        w, p = scenario('compiler', 'complex')
        w.cfg['mode'] = 'sandbox'
        w.start()
        w.phase = 'wave'
        net.handle_msg(w, p, {'t': 'sbx', 'cmd': 'wave', 'wave': 35}, True)
        self.assertEqual((w.dir.wave, w.dir.total), (35, 1420))
        for _ in range(90):
            w.step()
        self.assertGreater(len(w.enemies), 0)

    def test_isolated_support_group_keeps_advancing_without_teleport(self):
        w, p = scenario('deployer')
        tid = ETYPE_BY_KEY['homework'].id
        group = [w.spawn_enemy(tid, p.x - distance, p.y) for distance in (110, 150, 195, 220)]
        for e in group:
            e.tgt, e.los = p, True
        start = [e.x for e in group]
        w._build_hash()
        for e in group:
            e.beh(w, e, w.dt)
        self.assertTrue(all(e.vx > 0.0 for e in group))
        self.assertEqual([e.x for e in group], start)

    def test_homework_reapplications_do_not_multiply_the_damage(self):
        w, p = scenario('context')
        tid = ETYPE_BY_KEY['homework'].id
        one = w.spawn_enemy(tid, p.x - 125, p.y)
        two = w.spawn_enemy(tid, p.x - 140, p.y)
        much = w.spawn_enemy(ETYPE_BY_KEY['much'].id, p.x - 210, p.y)
        for _ in range(8):
            _hw_buff(w, one, much, 1.35, 1.14, 4.5)
        _hw_buff(w, two, much, 1.2, 1.05, 2.0)
        w.step_enemies()
        self.assertAlmostEqual(much.dmg, much.dmg0 * 1.35)
        _hw_unbuff(much, one.id)
        w.step_enemies()
        self.assertAlmostEqual(much.dmg, much.dmg0 * 1.2)
        w.time = 2.1
        w.step_enemies()
        self.assertAlmostEqual(much.dmg, much.dmg0)


if __name__ == '__main__':
    unittest.main(verbosity=2)
