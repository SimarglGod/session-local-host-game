"""Export original enemy identities, roles and balance inputs for the campaign."""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from sgame import enemies, bosses
from sgame.enemies.core import ETYPES
from sgame.defs import EF_BOSS

sprites = json.loads((ROOT / "public/assets/sprites.json").read_text(encoding="utf-8"))
rows = []
profiles = {}
for enemy in ETYPES:
    boss = bool(enemy.flags & EF_BOSS)
    if not boss:
        profile = {k: getattr(enemy, k) for k in ("tmode", "dmg", "dev_dmg", "armor", "flags", "hp", "r", "spd", "params")}
        profiles[enemy.key] = dict(profile, behavior=enemy.beh.__name__,
                                   death=getattr(getattr(enemy, "on_death", None), "__name__", None),
                                   child=enemy.cost <= 0, sprite="et_" + enemy.key in sprites)
    if not boss and enemy.cost <= 0:
        continue
    assert "et_" + enemy.key in sprites
    row = {k: getattr(enemy, k) for k in ("key", "name", "fam", "role", "hp", "r", "spd", "cost")}
    rows.append(dict(row, boss=boss))
rows.sort(key=lambda t: (not t["boss"], t["fam"]))
assert len(rows) == 74 and sum(t["boss"] for t in rows) == 9
text = json.dumps(rows, ensure_ascii=False, indent=2) + "\n"
path = ROOT / "server-v2/data/enemies.json"
if "--write" in sys.argv:
    path.write_text(text, encoding="utf-8", newline="\n")
assert path.read_text(encoding="utf-8") == text
assert len(profiles) == 80
path = path.with_name("behaviors.json")
text = json.dumps(profiles, ensure_ascii=False, indent=2) + "\n"
if "--write" in sys.argv:
    path.write_text(text, encoding="utf-8", newline="\n")
assert path.read_text(encoding="utf-8") == text
print("PASS 65 enemy types, 15 auxiliaries and 9 teachers")
