"""Cross-check the live welcome fixture with the design catalog, generate availability report."""
import json
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
def load(path):
    return json.loads((ROOT / path).read_text(encoding="utf-8-sig"))

fixture = load("public/v2/replay.json")[0]
design = {card["id"]: card for card in load("docs/v2/spec/talents.json")["talents"]}
enabled = {card["id"]: card for card in fixture["playable"]}
assert len(enabled) == len(fixture["playable"]) and enabled.keys() <= design.keys()
assert len(design) == 1044 and len(fixture["projects"]) == 15
for key, card in enabled.items():
    for field in ("scope", "source", "name", "effect", "rarity"):
        expected = design[key][field]
        # The archived design is hash-pinned. Beta 3's single explicit
        # balance correction keeps the ID and exact archived text while
        # verifying the live welcome advertises the newly measured damage.
        if key == "pusher.wave.006" and field == "effect":
            assert expected == "Дополнительная круговая волна с 40% урона"
            expected = "Дополнительная круговая волна с 20% урона"
        assert card[field] == expected, (key, field, card[field], expected)
    assert card["max"] == design[key]["max_level"]

lines = ["# Доступность талантов", "",
         f"В списке серверной выдачи {len(enabled)} из {len(design)} ID. Условия класса, требований и предельного уровня проверяются отдельно. Наличие ID в списке не подтверждает полноту всех взаимодействий.", ""]
for key, title, labels in [
    ("source", "Источник", ["wave", "boss", "shop"]),
    ("rarity", "Редкость", list("CUREL")),
    ("scope", "Область", fixture["classes"] + ["common"]),
]:
    actual = Counter(c[key] for c in enabled.values())
    total = Counter(c[key] for c in design.values())
    lines.extend([f"| {title} | В выдаче | В каталоге | Осталось |", "|---|---:|---:|---:|"])
    for label in labels:
        lines.append(f"| {label} | {actual[label]} | {total[label]} | {total[label]-actual[label]} |")
    lines.append("")
lines.extend(["## Проверка по ID", "", "| ID | Название | Редкость | В выдаче |", "|---|---|---|---|"])
for key, c in sorted(design.items()):
    name = c["name"].replace("|", "&#124;")
    lines.append(f"| {key} | {name} | {c['rarity']} | {'да' if key in enabled else 'нет'} |")

path = ROOT / "docs/v2/coverage.md"
text = "\n".join(lines)+"\n"
if "--write" in sys.argv:
    path.write_text(text, encoding="utf-8", newline="\n")
assert path.read_text(encoding="utf-8") == text, "Run python tools/v2_coverage.py --write after replay regeneration"
print(f"PASS {len(enabled)}/{len(design)} IDs, {len(design)-len(enabled)} unavailable")
