"""Behavioral activation/rejection checks for all eight class kits at 64 Hz."""
import sys
import unittest
from pathlib import Path
from unittest.mock import patch
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sgame.abilities import SKILLS, definitions, skill_info, state
from sgame.classes.base import CLASS_ORDER
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.upgrades import UP_LIST, give
from sgame.world import World


def game(cls):
    w = World('campus', seed=211)
    w.cfg['mode'] = 'sandbox'
    p = w.add_player('a', 'QA', cls)
    w.start()
    w.phase = 'wave'
    p.aim = 0
    p.ax, p.ay = p.x + 120, p.y
    return w, p


class Skills(unittest.TestCase):
    def test_reference_covers_real_classes_and_actions(self):
        self.assertEqual(set(SKILLS), set(CLASS_ORDER))
        for cls in CLASS_ORDER:
            w, p = game(cls)
            self.assertEqual(len(skill_info(w, p)), len(SKILLS[cls]))
            for spec in definitions()[cls]:
                self.assertTrue(spec['detail'])
                self.assertTrue((Path(__file__).resolve().parents[1] / 'public/assets/icons' / (spec['icon'] + '.svg')).exists())

    def test_primary_has_an_authoritative_result_for_each_class(self):
        for cls in CLASS_ORDER:
            with self.subTest(cls=cls):
                w, p = game(cls)
                e = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, p.x + 160, p.y, hp_mul=100)
                w._build_hash()
                p.inp['fire'] = True
                for _ in range(40 if cls == 'compiler' else 1):
                    p.cdef.primary(w, p)
                if cls in ('spammer', 'autocomplete', 'patcher'):
                    self.assertTrue(w.pb)
                elif cls == 'context':
                    self.assertEqual(p.c['phase'], 'expand')
                elif cls == 'compiler':
                    self.assertTrue(p.c['active'])
                elif cls == 'pusher':
                    self.assertTrue(w.fronts)
                elif cls == 'deployer':
                    self.assertTrue(w.structs)
                else:
                    self.assertTrue(w.agents)

    def test_secondary_effect_and_cooldown_prevent_repeated_activation(self):
        timers = dict(context='ovf_t', compiler='alt_t', deployer='boost_t', patcher='exp_t')
        for cls in CLASS_ORDER:
            with self.subTest(cls=cls):
                w, p = game(cls)
                w.fx.clear()
                p.cdef.secondary(w, p)
                self.assertGreater(p.cd['alt'], 0)
                if cls in timers:
                    self.assertGreater(p.c[timers[cls]], 0)
                    self.assertIn('alt', state(w, p))
                elif cls == 'autocomplete':
                    self.assertEqual(len(w.pb), p.c['all_n'])
                elif cls == 'orchestrator':
                    self.assertEqual(len(w.agents), 1)
                elif cls == 'pusher':
                    self.assertEqual(len(w.areas), 1)
                else:
                    self.assertTrue(any(f[0] == 'as' for f in w.fx))
                before = (len(w.fx), len(w.pb), len(w.agents), len(w.areas))
                p.cdef.secondary(w, p)
                self.assertEqual(before, (len(w.fx), len(w.pb), len(w.agents), len(w.areas)))

    def test_failed_skip_and_rewind_do_not_consume_cooldown(self):
        w, p = game('autocomplete')
        with patch.object(w.nav, 'is_free', return_value=False):
            p.cdef.shift(w, p)
        self.assertEqual(p.cd['shift'], 0)
        self.assertTrue(any(m.get('t') == 'control_notice' for m in p.msgs))
        w, p = game('patcher')
        p.hist.clear()
        p.cdef.shift(w, p)
        self.assertEqual(p.cd['shift'], 0)
        p.hist.append((0, p.x, p.y, p.max_hp, ()))
        with patch.object(w, 'teleport', return_value=False):
            p.cdef.shift(w, p)
        self.assertEqual(p.cd['shift'], 0)

    def test_shift_effects_and_no_recast_for_all_classes(self):
        for cls in CLASS_ORDER:
            with self.subTest(cls=cls):
                w, p = game(cls)
                if cls == 'orchestrator':
                    p.cdef.primary(w, p)
                    a = w.agents[0]
                    p.ax, p.ay = a.x, a.y
                if cls == 'patcher':
                    p.hist.append((0, p.x, p.y, p.max_hp, ()))
                p.cdef.shift(w, p)
                self.assertGreater(p.cd['shift'], 0)
                before = p.cd['shift']
                p.cdef.shift(w, p)
                self.assertEqual(p.cd['shift'], before)
                if cls == 'spammer':
                    self.assertGreater(p.dash_t, 0)
                if cls == 'compiler':
                    self.assertGreater(p.c['shift_t'], 0)
                if cls == 'deployer':
                    self.assertGreater(p.barrier, 0)

    def test_charge_rejection_keeps_state_and_feedback_is_throttled(self):
        w, p = game('autocomplete')
        p.c['chg'] = [1] * p.c['chg_max']
        p.msgs.clear()
        for _ in range(64):
            p.cdef.primary(w, p)
        self.assertFalse(w.pb)
        self.assertEqual(len(p.msgs), 1)

    def test_every_numeric_card_applies_its_declared_modifiers(self):
        # Registration/storage contract only, not proof that every modifier is consumed in combat.
        for u in UP_LIST:
            if not u.mods:
                continue
            with self.subTest(upgrade=u.id):
                w, p = game(u.cls or 'spammer')
                before = {k: p.mods.get(k, 0) for k in u.mods}
                give(w, p, u.id)
                for k, delta in u.mods.items():
                    self.assertAlmostEqual(p.mods[k], before[k] + delta)


if __name__ == '__main__':
    unittest.main(verbosity=2)
