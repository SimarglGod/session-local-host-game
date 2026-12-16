"""Check the frozen design, compile eligibility rules and export original maps."""
import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from sgame import maps, upg, upgrades, config
from v2_effects import compile_effects

SPEC = ROOT / "docs/v2/spec"
DATA = ROOT / "server-v2/data"
SCOPES = dict(zip(
    "common spammer autocomplete context orchestrator compiler deployer pusher patcher".split(),
    "Общие Спамер Автокомплит Контекст Оркестратор Компилятор Деплойер Пушер Патчер".split(),
))
CAP = {
    "источник барьеров": "barrier", "повторные залпы": "repeat",
    "электричество": "electric", "источник контроля": "control",
    "шары": "orbs", "полосы": "strips", "кольца": "rings",
    "импульсы": "pulses", "поддержка": "support", "модуль поддержки": "support_module",
    "плазма": "plasma", "отражение": "reflect", "дополнительные лучи": "extra_beams",
    "дополнительные стволы": "extra_barrels", "урон столкновений": "collision_damage",
    "отталкивание": "knockback", "притяжение волн": "wave_pull",
    "положительные препараты": "positive_drugs", "отрицательные препараты": "negative_drugs",
    "длительные препараты": "timed_drugs", "облака": "clouds", "вирус": "virus",
    "стимуляторы": "stimulants",
}
# Indexed by the first stable ID in each family, never by display order.
STATS = {
    "common": "damage hp armor regen move primary_rate secondary_haste shift_haste healing barrier resistance",
    "spammer": "magazine reload speed range size secondary_damage",
    "autocomplete": "charges charge_haste secondary_damage skip_range",
    "context": "area primary_area primary_haste secondary_damage secondary_duration",
    "orchestrator": "slots hp armor move charge_haste secondary_duration",
    "compiler": "width range energy_haste turn mobility secondary_damage secondary_duration",
    "deployer": "slots hp armor range charge_haste secondary_duration",
    "pusher": "width range charge_haste charges rift_damage rift_area",
    "patcher": "magazine reload healing positive negative duration",
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def predicate(card, names):
    text = card["requires_text"]
    if not text:
        return None
    if text == "кооператив":
        return {"players_min": 2}
    if text == "есть плазма и лимит не снят":
        return {"all": [{"cap": "plasma"}, {"absent": "unlimited_plasma"}]}
    capability = text.startswith("есть ")

    def atom(value):
        if value == "любой источник шаров":
            return {"cap": "orbs"}
        if capability:
            return {"cap": CAP[value]}
        return {"learned": names[card["scope"], value]}

    for sep, key in [(" или ", "any"), (" и ", "all")]:
        if sep in text:
            return {key: [atom(part) for part in text.removeprefix("есть ").split(sep)]}
    return atom(text.removeprefix("есть "))


def shop_params(card):
    scope, _, ordinal = card["id"].split(".")
    stat = STATS[scope].split()[(int(ordinal) - 1) // 4]
    units = {"": "flat", " HP": "hp", " HP/с": "hp/s", "%": "percent",
             "% haste": "haste_percent", "с": "seconds", " патронов": "rounds",
             " номинальных п.п.": "percentage_points"}
    values = []
    for part in card["effect"].split(" и "):
        n, suffix = re.fullmatch(r"\+(\d+(?:,\d+)?)(.*)", part).groups()
        unit = units[suffix.split(" (")[0]]
        values.append([float(n.replace(",", ".")), unit])
    return {"stat": scope + "." + stat, "values": values}


def validate(doc, markdown):
    cards = doc["talents"]
    check(doc["schema_version"] == 1 and len(cards) == 1044, "schema/count")
    check(Counter(c["rarity"] for c in cards) == dict(C=77, U=207, R=310, E=315, L=135), "rarity")
    check(Counter(c["source"] for c in cards) == dict(shop=228, wave=681, boss=135), "sources")
    names, families, seen = {}, defaultdict(list), set()
    for c in cards:
        uid, scope, source = c["id"], c["scope"], c["source"]
        check(scope in SCOPES and uid not in seen and re.fullmatch(
            rf"{scope}\.{source}\.[0-9]{{3}}", uid), uid)
        seen.add(uid)
        check(c["name"].strip() and c["effect"].strip() and c["implementation_status"] == "design", uid)
        limit = c["max_level"]
        check(limit is None or (type(limit) is int and limit > 0), uid)
        check((c["rarity"] == "L") == (source == "boss") and (source != "boss" or limit == 1), uid)
        key = scope, c["name"]
        if source == "shop":
            check(c["shop_family"] == c["name"] and limit is None, uid)
            families[key].append(c)
        else:
            check(key not in names and c["shop_family"] is None, uid)
            names[key] = uid
    check(len(families) == 57 and names.keys().isdisjoint(families), "families")
    rows = [s for s in markdown.splitlines() if s.startswith("| ") and not
            s.startswith(("| ID ", "| Семейство ", "| Пул "))]
    expected = []

    def row(*values):
        return "| " + " | ".join(str(x) for x in values) + " |"

    for scope, label in [*SCOPES.items(), (None, "**Всего**")]:
        group = [c for c in cards if not scope or c["scope"] == scope]
        rarities = Counter(c["rarity"] for c in group)
        sources = Counter(c["source"] for c in group)
        check(sources["boss"] == (15 if scope else 135), label)
        expected.append(row(label, *(rarities[r] for r in "CUREL"), len(group),
                            *(sources[s] for s in ("shop", "wave", "boss"))))
    for c in cards:
        if c["source"] == "shop":
            family = families[c["scope"], c["name"]]
            check("".join(f["rarity"] for f in family) == "CURE" and
                  all(f["requires_text"] == c["requires_text"] for f in family), c["id"])
            if c["rarity"] == "C":
                expected.append(row(c["name"], *(f["effect"] for f in family), c["requires_text"] or "—"))
        else:
            expected.append(row(c["id"], c["rarity"], c["max_level"] or "∞", c["name"],
                                c["effect"], c["requires_text"] or "—"))
    check(len(rows) == len(expected), (len(rows), len(expected)))
    for a, b in zip(rows, expected):
        check(a == b, (a, b))
    check(names["deployer", "Ускорение монтажа"] == "deployer.wave.109", "revision")
    return names


def screens(doc, effects, projects):
    cards = {c['id']: c for c in doc['talents']}
    def offer(source, ids, **extra):
        options = []
        for uid in ids:
            c = cards[uid]
            check(c['source'] == source, uid)
            opt = {key: c[key] for key in ('id', 'name', 'effect', 'rarity', 'max_level')}
            opt.update(route=effects[uid]['route'], before=0, after=1, unit='level')
            if source == "shop":
                value, unit = effects[uid]["params"]["values"][0]
                base = {"common.hp": 100, "common.armor": 10, "common.damage": 100}[effects[uid]["params"]["stat"]]
                opt.update(before=base, after=base + value, unit=unit)
            options.append(opt)
        return dict(source=source, options=options, **extra)
    return {
        "wave": offer("wave", ["spammer.wave.001", "common.wave.001", "spammer.wave.016"], offer_id=1),
        "boss": offer("boss", ["spammer.boss.001", "spammer.boss.002", "spammer.boss.004",
                               "spammer.boss.007", "common.boss.003"], offer_id=2),
        "shop": offer("shop", ["common.shop.006", "common.shop.003", "common.shop.010"],
                      offer_id=3, price=300, transaction_id=42, balance=500),
        "project": dict(source="project", vote_id=4, remaining_seconds=20,
                        options=[dict(id=k, **v, votes=n) for n,(k,v) in enumerate(list(projects.items())[:3])])
    }


def generate():
    doc = json.loads((SPEC / "talents.json").read_text(encoding="utf-8"))
    names = validate(doc, next(SPEC.glob("02_*.md")).read_text(encoding="utf-8"))
    rules, shop = {}, {}
    for c in doc["talents"]:
        if c["requires_text"]:
            rules[c["id"]] = predicate(c, names)
        if c["source"] == "shop":
            shop[c["id"]] = shop_params(c)
    check(not upg.LOAD_ERRORS and len(upgrades.UPS) == 421, upg.LOAD_ERRORS)
    migration = json.loads((DATA / "legacy.json").read_text(encoding="utf-8"))
    check(set(migration) == set(upgrades.UPS), "v7 migration coverage")
    effects = compile_effects(doc["talents"], shop)
    for key, targets in migration.items():
        if targets == "removed":
            continue
        check(isinstance(targets, list) and targets and len(set(targets)) == len(targets), key)
        for target in targets:
            check(target in effects and target.split(".")[0] in ("common", upgrades.UPS[key].cls), key)
    original = {}
    for name in maps.MAP_ORDER:
        m = maps.get_map(name)
        original[name] = {k: m[k] for k in ("w", "h", "rects", "devs", "spawns", "esp", "title")}
        original[name]["cell"] = config.CELL
    print(f"1044 cards, 57 families, 135 legendary, {len(rules)} explicit requirements, "
          f"{len(migration)} legacy decisions, {len(effects)} routes")
    spec = next(SPEC.glob("01_*.md")).read_text(encoding="utf-8").split("### 2.4 ")[1].split("## 3.")[0]
    projects = {f"project.{i:02}":dict(name=name, effect=effect)
                for i,(name,effect) in enumerate(re.findall(r"^\| ([^|]+) \| ([^|]+) \|$",spec,re.M)[1:],1)}
    check(len(projects)==15, "projects")
    return {"requirements": rules, "shop": shop, "maps": original, "effects": effects,
            "projects":projects, "offers":screens(doc,effects,projects)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    for name, data in generate().items():
        path = (ROOT / 'public/v2' if name == 'offers' else DATA) / (name + ".json")
        content = "{\n" + ",\n".join("  " + json.dumps(k) + ": " + json.dumps(v, ensure_ascii=False)
                                       for k, v in sorted(data.items())) + "\n}\n"
        if args.write:
            DATA.mkdir(exist_ok=True)
            path.write_text(content, encoding="utf-8", newline="\n")
        else:
            check(path.read_text(encoding="utf-8") == content, f"stale: {path}")
