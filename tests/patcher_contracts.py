"""Patcher's talent contracts, exercised with fired syringes and attributed combat events."""
import math
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from sgame.classes import patcher as pt
from sgame.bosses import BOSSES
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.entities import make_ctx
from sgame.upgrades import UPS, eligible, give
from sgame.world import World


class PatcherContracts(unittest.TestCase):
    def setUp(self):
        self.w = World('complex', seed=211)
        self.p = self.w.add_player('p', 'Patcher', 'patcher')
        self.cdef = self.p.cdef
        self.w.start()
        self.w.time = 10.0
        self.p.x, self.p.y = 3250.0, 2370.0
        self.p.mods['crit_pct'] = -5.0
        self.w.recalc(self.p)

    def grant(self, *cards):
        for card in cards:
            give(self.w, self.p, card)

    def ally(self, cls='context', x=66, y=0):
        q = self.w.add_player(cls, cls, cls)
        q.x, q.y = self.p.x + x, self.p.y + y
        return q

    def enemy(self, x=67, y=0, boss=False, hp_mul=12.0):
        kind = BOSSES[0].key if boss else 'reptiloid'
        e = self.w.spawn_enemy(ETYPE_BY_KEY[kind].id, self.p.x + x, self.p.y + y, hp_mul=hp_mul)
        if boss:
            BOSSES[0].start(self.w, e, ())
        self.w._build_hash()
        return e

    def advance(self, span):
        self.w.time += span
        for q in self.w.plist:
            self.w._tick_player_statuses(q, q.st)
            if q.dirty:
                self.w.recalc(q)
        self.cdef.tick(self.w, self.p, span)

    def fire(self, target):
        self.advance(0.18)
        self.p.aim = math.atan2(target.y - self.p.y, target.x - self.p.x)
        self.cdef.primary(self.w, self.p)
        for _ in range(5):
            self.w.step_projectiles()
        self.w.drain_events()

    def kill(self, target):
        self.w.kill_enemy(target, make_ctx(self.p, 'primary'))
        self.w.drain_events()

    def pulse(self, effect):
        return any(fx[0] == 'pulse' and fx[-1] == effect for fx in self.w.fx)

    def test_patcher_l_overheal(self):
        ally = self.ally()
        self.fire(ally)
        self.assertEqual(ally.barrier, 0)
        self.grant('patcher_l_overheal')
        ally.hp -= 3.0
        self.fire(ally)
        self.assertAlmostEqual(ally.hp, ally.max_hp)
        self.assertAlmostEqual(ally.barrier, 4.0)
        self.assertTrue(self.pulse(pt.PT_FX_OVERHEAL))
        self.w.heal_player(ally, 7, self.p)
        self.w.drain_events()
        self.assertAlmostEqual(ally.barrier, 4.0)

    def test_patcher_l_collective(self):
        ally = self.ally()
        close = self.ally('spammer', x=120, y=120)
        far = self.ally('compiler', x=66, y=310)
        self.fire(ally)
        self.assertFalse(close.st)
        self.grant('patcher_l_collective')
        self.fire(ally)
        self.assertAlmostEqual(close.st['dmg_up'][0], ally.st['dmg_up'][0] * 0.75)
        self.assertEqual(close.st['dmg_up'][1], ally.st['dmg_up'][1])
        self.assertFalse(far.st)
        self.assertTrue(any(fx[0] == 'link' and fx[-1] == pt.PT_LINK_VACCINE for fx in self.w.fx))

    def test_patcher_l_synergy(self):
        self.grant('patcher_l_synergy')
        ally = self.ally('compiler')
        ally.hp = 75.0
        self.fire(ally)
        self.assertAlmostEqual(ally.hp, 82.0)
        self.fire(ally)
        self.assertAlmostEqual(ally.hp, 92.15)
        self.assertAlmostEqual(ally.st['dmg_up'][0], 0.05 * 1.45)
        self.assertTrue(self.pulse(pt.PT_FX_SYNERGY))
        self.advance(5.2)
        self.fire(ally)
        self.assertAlmostEqual(ally.st['dmg_up'][0], 0.05)

    def test_patcher_l_adaptive(self):
        self.grant('patcher_l_adaptive')
        ally = self.ally()
        ally.hp = 0.5 * ally.max_hp
        saved = ally.hp
        self.fire(ally)
        self.assertAlmostEqual(ally.hp - saved, 7.0)
        self.assertFalse(self.pulse(pt.PT_FX_ADAPTIVE))
        ally.hp = 0.3 * ally.max_hp
        saved = ally.hp
        self.fire(ally)
        self.assertAlmostEqual(ally.hp - saved, 14.0)
        self.assertAlmostEqual(ally.st['dmg_up'][0], 0.075)
        self.assertTrue(self.pulse(pt.PT_FX_ADAPTIVE))

    def test_patcher_l_second(self):
        self.grant('pt_self', 'patcher_l_second')
        self.cdef.secondary(self.w, self.p)
        self.w.hurt_player(self.p, 100000)
        self.assertAlmostEqual(self.p.hp, self.p.max_hp * 0.35)
        self.assertEqual(self.p.inv, 2.0)
        self.assertTrue(self.pulse(pt.PT_FX_SECOND_LIFE))
        self.p.inv = 0
        self.w.hurt_player(self.p, 100000)
        self.assertTrue(self.p.downed)

    def test_patcher_l_perfect(self):
        self.grant('patcher_l_perfect')
        self.assertAlmostEqual(self.p.c['dmg'], pt.PT_DMG)
        self.grant('pt_heal')
        self.assertAlmostEqual(self.p.c['dmg'], pt.PT_DMG * 1.02)
        self.grant('pt_heal')
        self.assertAlmostEqual(self.p.c['dmg'], pt.PT_DMG * 1.02)
        self.grant('pt_regen')
        self.assertAlmostEqual(self.p.c['rate'], pt.PT_RATE * 1.03)
        self.fire(self.enemy())
        self.assertAlmostEqual(self.p.c['dmg'], pt.PT_DMG * 1.04)

    def test_patcher_l_evo(self):
        self.grant('pt_self', 'patcher_l_evo')
        self.assertNotIn('dmg_up', self.p.st)
        self.kill(self.enemy())
        self.assertAlmostEqual(self.p.st['dmg_up'][0], 0.16)
        self.cdef.visuals(self.w, self.p)
        self.assertTrue(any(mark[1] == 'patcher_evolution' for mark in self.w.marks))
        self.advance(5.1)
        self.assertNotIn('dmg_up', self.p.st)

    def test_patcher_l_expkill(self):
        self.grant('pt_self', 'patcher_l_expkill', 'patcher_l_evo')
        self.kill(self.enemy())
        self.assertNotIn('patcher_experiment', self.p.st)
        self.cdef.secondary(self.w, self.p)
        until = self.p.st['patcher_experiment'][1]
        for _ in range(13):
            self.kill(self.enemy())
        self.assertAlmostEqual(self.p.st['patcher_experiment'][1] - until, 6.0)
        self.advance(6.5)
        self.assertAlmostEqual(self.p.s['dmg'], 1.12 * 1.50)
        self.advance(5.6)
        self.assertAlmostEqual(self.p.s['dmg'], 1.12)

    def test_patcher_l_abs(self):
        self.grant('pt_self', 'patcher_l_abs')
        self.cdef.secondary(self.w, self.p)
        self.assertAlmostEqual(self.p.st['dmg_up'][0], 0.16)
        self.grant('pt_regen', 'pt_speed')
        self.p.cd['alt'] = 0
        self.cdef.secondary(self.w, self.p)
        self.assertAlmostEqual(self.p.st['dmg_up'][0], 0.16 * 1.24)
        self.cdef.visuals(self.w, self.p)
        self.assertTrue(any(mark[1] == 'patcher_compatibility' for mark in self.w.marks))

    def test_patcher_l_roll(self):
        self.grant('patcher_l_roll')
        self.w.add_status(self.p, 'speed_up', 0.25, 2.0, self.p)
        self.w.add_status(self.p, 'invuln', 1, 2.0, self.p)
        self.w._remember(self.p)
        x = self.p.x
        self.advance(4.0)
        self.p.x += 110.0
        self.p.hp -= 20.0
        self.p.wallet = 87
        self.p.cd['alt'] = 5.0
        self.cdef.shift(self.w, self.p)
        self.assertAlmostEqual(self.p.x, x)
        self.assertAlmostEqual(self.p.hp, self.p.max_hp - 8.0)
        self.assertAlmostEqual(self.p.st['speed_up'][1] - self.w.time, 2.0)
        self.assertNotIn('invuln', self.p.st)
        self.assertEqual(self.p.wallet, 87)
        self.assertEqual(self.p.cd['alt'], 5.0)
        self.assertTrue(self.pulse(pt.PT_FX_REWIND))

    def test_patcher_l_pandemic(self):
        self.grant('pt_poison', 'patcher_l_pandemic')
        source = self.enemy()
        near = self.enemy(x=125, y=60)
        far = self.enemy(x=240, y=136)
        self.w.rnd.random = lambda: 0.1
        self.fire(source)
        self.kill(source)
        self.assertAlmostEqual(near.st['poison'][0], 0.75)
        self.assertEqual(near.st['poison'][1], source.st['poison'][1])
        self.assertFalse(far.st)
        failed = self.enemy(x=90, y=115)
        donor = self.enemy()
        self.fire(donor)
        self.w.rnd.random = lambda: 0.95
        self.kill(donor)
        self.assertFalse(failed.st)
        self.kill(far)
        self.assertFalse(failed.st)

    def test_patcher_l_mutation(self):
        self.assertFalse(eligible(self.p, UPS['patcher_l_mutation']))
        self.grant('patcher_l_pandemic', 'pt_poison')
        self.assertTrue(eligible(self.p, UPS['patcher_l_mutation']))
        self.grant('patcher_l_mutation')
        source, near = self.enemy(), self.enemy(y=85)
        self.fire(source)
        values = iter([0.1, 0.1])
        self.w.rnd.random = lambda: next(values)
        self.kill(source)
        self.assertAlmostEqual(near.st['poison'][0], 0.75 * 1.35)
        self.assertTrue(any(fx[0] == 'link' and fx[-1] == pt.PT_LINK_MUTATION for fx in self.w.fx))

    def test_patcher_l_toxic(self):
        self.grant('pt_poison', 'patcher_l_toxic')
        enemy = self.enemy()
        self.fire(enemy)
        self.fire(enemy)
        self.assertAlmostEqual(enemy.st['poison'][0], 1.875)
        self.assertEqual(enemy.st['poison'][2], 2)
        self.assertTrue(self.pulse(pt.PT_FX_TOXIC))
        self.advance(3.2)
        self.fire(enemy)
        self.assertAlmostEqual(enemy.st['poison'][0], 1.5)
        self.assertEqual(enemy.st['poison'][2], 1)

    def test_patcher_l_reaction(self):
        self.grant('pt_poison', 'patcher_l_reaction')
        enemy, near = self.enemy(), self.enemy(y=50)
        self.fire(enemy)
        self.assertEqual(near.hp, near.max_hp)
        self.grant('pt_weak')
        self.fire(enemy)
        after = near.hp
        self.assertLess(after, near.max_hp)
        self.assertTrue(any(fx[0] == 'boom' and fx[-1] == 7 for fx in self.w.fx))
        self.fire(enemy)
        self.assertEqual(near.hp, after)
        self.advance(1.5)
        self.fire(enemy)
        self.assertLess(near.hp, after)

    def test_patcher_l_rot(self):
        self.grant('patcher_l_rot', 'pt_weak', 'pt_poison')
        boss = self.enemy(boss=True, hp_mul=18.0)
        boss.armor = 0.0
        self.fire(boss)
        old = boss.hp
        self.cdef._rot(self.w, self.p)
        self.assertAlmostEqual(old - boss.hp, boss.max_hp * 0.005 * 3 * (1 + boss.st['vuln'][0]))
        self.assertTrue(self.pulse(pt.PT_FX_ROT))
        self.advance(4.5)
        self.assertNotIn(boss.id, self.p.c['rot'])


if __name__ == '__main__':
    unittest.main(verbosity=2)
