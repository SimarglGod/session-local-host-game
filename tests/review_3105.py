"""Dependency-free regression suite for the 64 Hz / Python 3.10.5 branch."""
import ast
import math
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from sgame import config, net
from sgame.defs import EF_BOSS, P_BULLET
from sgame.entities import EntityBase, LivingEntity, MovingEntity, Player, Enemy, Agent, Struct, Dev, Proj, make_ctx
from sgame.world import World

def game():
    w = World("campus", seed=211)
    w.cfg["mode"] = "sandbox"
    p = w.add_player("test", "Test", "spammer")
    w.start()
    w.phase = "wave"
    return w, p

class Review(unittest.TestCase):
    def test_standard_library_only(self):
        allowed = sys.stdlib_module_names | {"sgame", "__future__"}
        for path in [ROOT / "server.py", *sorted((ROOT / "sgame").rglob("*.py"))]:
            with self.subTest(path=path):
                text = path.read_text(encoding="utf-8")
                tree = ast.parse(text, filename=str(path), feature_version=(3, 10))
                compile(tree, str(path), "exec")
                for node in ast.walk(tree):
                    if isinstance(node, ast.Import):
                        for alias in node.names:
                            self.assertIn(alias.name.split(".")[0], allowed)
                    elif isinstance(node, ast.ImportFrom) and not node.level:
                        self.assertIn(node.module.split(".")[0], allowed)

    def test_fixed_tick_and_input_ack(self):
        w, p = game()
        self.assertEqual(config.TICK_HZ, 64)
        self.assertEqual(config.DT, 1/64)
        self.assertEqual(net.static_defs()["timing"], {"simulationHz": 64, "snapshotHz": 32})
        w.set_input(p, {"seq": 9, "mx": 1, "my": 0, "a": 0})
        self.assertNotEqual(p.seq, 9)
        w.step()
        self.assertEqual(p.seq, 9)
        t = w.time
        for _ in range(64):
            w.step()
        self.assertAlmostEqual(w.time - t, 1)

    def test_equal_cardinal_movement(self):
        distances = []
        for dx, dy in ((1,0),(-1,0),(0,1),(0,-1)):
            w, p = game()
            # Use the same open square for each direction, away from walls.
            point = next(( (x,y) for y in range(160, int(w.map_h)-160, 40)
                          for x in range(160, int(w.map_w)-160, 40)
                          if all(w.nav.is_free(x+u,y+v,p.r) for u,v in ((0,0),(80,0),(-80,0),(0,80),(0,-80)))), None)
            self.assertIsNotNone(point)
            p.x, p.y = point
            w.set_input(p, {"seq":1, "mx":dx, "my":dy, "a":math.atan2(dy,dx)})
            for _ in range(8):
                w.step()
            distances.append(math.hypot(p.x-point[0],p.y-point[1]))
        self.assertGreater(min(distances), 0)
        self.assertLess(max(distances)-min(distances), 1e-6)

    def test_entity_inheritance(self):
        for cls in (Player, Enemy, Agent, Struct, Dev, Proj):
            self.assertTrue(issubclass(cls, EntityBase))
        w,p = game()
        self.assertIsInstance(p, LivingEntity)
        self.assertFalse(hasattr(p, "__dict__"))
        self.assertTrue(issubclass(Proj, MovingEntity))

    def test_projectile_spawn_sample_position(self):
        w = World("campus", seed=211)
        pr = w.fire(P_BULLET, 1000, 700, 600, 0, 1, make_ctx(None, "primary"))
        pr.x += 20
        blob = net.build_snapshot(w)
        offset = net.S_HEADER.size + 2*net.S_B.size + 9*net.S_H2.size
        self.assertEqual(net.S_H2.unpack_from(blob, offset)[0], 0)
        offset += net.S_H2.size
        self.assertEqual(net.S_H2.unpack_from(blob, offset)[0], 1)
        record = net.S_PSPAWN.unpack_from(blob, offset+net.S_H2.size)
        self.assertEqual(record[0], pr.id)
        self.assertAlmostEqual(record[4]/8, 1020)

    def test_revive_and_boss_snapshot(self):
        w,p = game()
        p.dead = True
        p.bleed = 12
        p.rev = 0.5
        w.end_wave()
        self.assertFalse(p.dead or p.downed)
        self.assertEqual(p.bleed, 0)
        self.assertEqual(p.rev, 0)
        w.sbx.command(p, {"cmd":"boss","stage":1})
        boss = next(e for e in w.enemies if e.fl & EF_BOSS)
        offset = net.S_HEADER.size + net.S_B.size + net.S_PLAYER.size
        self.assertEqual(net.S_H2.unpack_from(net.build_snapshot(w), offset)[0], 1)
        w.kill_enemy(boss, None)
        self.assertEqual(net.S_H2.unpack_from(net.build_snapshot(w), offset)[0], 0)

    def test_upgrade_and_difficulty(self):
        w,p = game()
        p.wallet = 500
        net.handle_msg(w,p,{"t":"buy","pack":0,"tx":1},True)
        self.assertEqual(p.wallet,400)
        self.assertTrue(p.cards)
        choice = p.cards[0]
        self.assertTrue(w.pick(p,choice,p.card_set))
        self.assertEqual(p.ups[choice],1)
        scores=[]
        for difficulty in config.DIFFICULTIES:
            w.cfg["difficulty"] = difficulty
            w.dir.scale(1)
            scores.append(w.hp_mul*w.dir.count_mul*w.dmg_mul)
        self.assertEqual(scores, sorted(scores))
        w.cfg["difficulty"]="normal"
        p2=w.add_player("other","Other","compiler")
        w.dir.start_wave()
        self.assertEqual(w.dir.roster_size,2)
        p2.online=False
        w.dir.start_wave()
        self.assertEqual(w.dir.roster_size,1)

    def test_released_buffers_and_bounded_projectile_pool(self):
        w,p = game()
        buf=w.qtake(1)
        buf.append(p)
        w.qgive(1)
        self.assertEqual(buf,[])
        for _ in range(4200):
            w.fire(P_BULLET, p.x,p.y,1,0,1,make_ctx(None,"primary"))
        while w.pb:
            w._despawn_pb(len(w.pb)-1,2)
        self.assertLessEqual(len(w._ppool),4096)
        net.build_snapshot(w)
        self.assertEqual(w.pspawn,[])
        self.assertEqual(w.pdespawn,[])

if __name__ == "__main__":
    if "--strict" in sys.argv:
        sys.argv.remove("--strict")
        if sys.version_info[:3] != (3,10,5):
            raise SystemExit("Exact Python 3.10.5 required")
    unittest.main(verbosity=2)
