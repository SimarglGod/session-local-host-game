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
for enemy in ETYPES:
    boss = bool(enemy.flags & EF_BOSS)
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
print("PASS 65 enemy types and 9 teachers")
