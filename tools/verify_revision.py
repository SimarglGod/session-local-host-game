"""Local v2.1 invariants. Does not claim access to the pre-v2.1 generator."""
import hashlib
import json
from v2_catalog import SPEC, DATA, check, generate


def read(name):
    return json.loads((DATA / (name + ".json")).read_text(encoding="utf-8"))


def main():
    raw = (SPEC / "talents.json").read_bytes()
    check(hashlib.sha256(raw).hexdigest() == "c837777cab6770f8e66157da348c7b373ae4d17a3f1653698f17bec9879820cc",
          "source differs from archived bc7fa32")
    cards = {c["id"]: c for c in json.loads(raw)["talents"]}
    data = generate()
    for name in ("effects", "requirements", "shop", "projects", "maps"):
        check(json.loads(json.dumps(data[name])) == read(name), name)
    check(cards["deployer.wave.109"]["max_level"] == 5, "mount levels")
    check("−3с" in cards["deployer.wave.109"]["effect"], "mount timer")
    check(len({c["scope"] for c in cards.values()}) == 9, "class count")
    migrated = read("legacy")
    check(migrated["pu_crash"] != migrated["pusher_l_kinetic"], "ambiguous collision talent")
    for uid in ("l_devotion", "pu_interf", "pt_hypno", "pt_poison", "ctx_intercept", "ac_drone_hp"):
        check(migrated[uid] == "removed", uid)
    for source, count in (("wave", 3), ("boss", 5), ("shop", 3), ("project", 3)):
        options = data["offers"][source]["options"]
        check(len(options) == len({o["id"] for o in options}) == count, source)
        if source == "boss":
            check(sum(cards[o["id"]]["scope"] == "common" for o in options) in (1, 2), source)
        if source == "shop":
            check(len({cards[o["id"]]["shop_family"] for o in options}) == count, source)
    print("PASS archived hash, revision, legacy collisions, all four reward fixtures")


if __name__ == "__main__":
    main()
