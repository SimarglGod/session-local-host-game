"""Wave purse, carry-over and transaction contracts at production rate."""
import sys
import unittest
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sgame.classes.base import CLASS_ORDER
from sgame.config import PACK_COST
from sgame.defs import EF_BOSS
from sgame.enemies.core import ETYPE_BY_KEY
from sgame.entities import make_ctx
from sgame.world import World


def game(party=1, seed=211, mode='session'):
    w = World('campus', seed=seed)
    w.cfg['mode'] = mode
    for i in range(party):
        w.add_player(str(i), 'QA', CLASS_ORDER[i])
    w.start()
    w.phase = 'wave'
    w.dir.start_wave()
    return w


class EconomyContracts(unittest.TestCase):
    def test_complete_wave_has_same_purse_for_each_party_and_seed(self):
        for seed in (7, 211, 901):
            for party in (1, 4, 8):
                w = game(party, seed)
                w.plist[-1].dead = True
                for it in w.dir.sched:
                    e = w.dir._spawn(it)
                    w.kill_enemy(e, None)
                self.assertEqual([p.wallet for p in w.plist], [40] * party)
                w.end_wave()
                self.assertEqual([p.wallet for p in w.plist], [100] * party)
                pending = [len(p.pend) for p in w.plist]
                w.end_wave()
                self.assertEqual([p.wallet for p in w.plist], [100] * party)
                self.assertEqual([len(p.pend) for p in w.plist], pending)

    def test_summons_and_unscheduled_enemies_cannot_refill_budget(self):
        w = game()
        for summoned in (False, True):
            for _ in range(20):
                e = w.spawn_enemy(ETYPE_BY_KEY['reptiloid'].id, 600, 600, summoned=summoned)
                w.kill_enemy(e, None)
        self.assertEqual(w.plist[0].wallet, 0)
        self.assertEqual(w.eco.active['earned'], 0)

    def test_fractional_rewards_retain_remainder_and_claim_is_once(self):
        w = game(8)
        for it in w.dir.sched:
            e = w.dir._spawn(it)
            w.eco.enemy_reward(e)
            w.eco.enemy_reward(e)
        self.assertEqual(w.plist[0].wallet, 40)
        self.assertFalse(w.eco.claims)

    def test_boss_purse_is_separate_and_finite(self):
        w = game()
        w.dir.wave = 3
        w.dir.start_wave()
        for it in w.dir.sched:
            e = w.dir._spawn(it)
            w.kill_enemy(e, None)
        self.assertEqual(w.plist[0].wallet, 140)
        w.end_wave()
        self.assertEqual(w.plist[0].wallet, 200)

    def test_endless_carryover_keeps_original_claim(self):
        w = game(mode='endless')
        old = w.eco.active
        e = w.dir._spawn(w.dir.sched[0])
        w.dir.start_wave()
        current = w.eco.active
        w.plist[0].online = False
        w.kill_enemy(e, None)
        self.assertGreater(old['earned'], 0)
        self.assertEqual(current['earned'], 0)
        self.assertIs(w.eco.active, current)

    def test_reset_releases_claims_and_prices_are_authoritative(self):
        from sgame.net import static_defs
        w = game()
        w.dir._spawn(w.dir.sched[0])
        w.start()
        self.assertFalse(w.eco.claims)
        self.assertIsNone(w.eco.active)
        self.assertEqual(static_defs()['economy']['prices'], list(PACK_COST))

    def test_duplicate_buy_and_transfer_are_rejected(self):
        w = game(4)
        p, q = w.plist[:2]
        p.wallet = 500
        self.assertTrue(w.eco.buy(p, 0, tx=1))
        self.assertFalse(w.eco.buy(p, 0, tx=1))
        self.assertTrue(w.eco.transfer(p, q.id, 50, tx=2))
        self.assertFalse(w.eco.transfer(p, q.id, 50, tx=2))
        self.assertEqual(p.wallet, 350)
        self.assertEqual(q.wallet, 50)


if __name__ == '__main__':
    unittest.main(verbosity=2)
