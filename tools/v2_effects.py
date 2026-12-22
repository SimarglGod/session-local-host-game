"""Stable effect routes grouped by audited ordinal ranges within the frozen v2.1 scope."""
import re

# Inclusive end ordinal and visual event family. Every route is a design obligation.
WAVE = {
    "common": "1:heal 2:revive 4:stats 7:status 8:cooldown 9:offer 21:stats",
    "spammer": "7:bullet 8:return 14:ammo 17:bullet 22:status 26:dash 27:blast 29:shard 30:burn 31:blast 32:burn 35:antispam 41:bullet",
    "autocomplete": "13:missile 18:auto 25:drone 30:intercept 35:missile 40:skip 52:control 69:chain 70:missile 71:auto 72:drone 74:missile",
    "context": "3:core 14:orbit 26:strip 31:orbit 33:pulse 40:ring 55:aura 58:support 64:expand 71:overload 79:dash 83:aura 84:orbit 87:strip 91:aura",
    "orchestrator": "12:agent 16:agent_fire 18:heal 21:agent 27:medic 30:intercept 33:barrier 40:support 48:agent_fire 65:plasma 71:escort 77:swap 85:agent 88:plasma",
    "compiler": "8:beam 14:prism 20:beam 28:heat 34:trail 40:energy 42:intercept 43:heal 44:barrier 51:beam 58:freedom 67:beam",
    "deployer": "14:building 21:upgrade 32:link 38:turret 45:artillery 51:beam 57:medic 64:barrier 70:intercept 76:compute 83:wall 88:repair 93:overdrive 99:barrier 108:building 109:cooldown",
    "pusher": "14:wave 17:resonance 25:rift 38:impact 43:status 48:charge 57:singularity 65:inertia 69:intercept 77:wave 81:rift",
    "patcher": "8:syringe 31:drug 39:reaction 47:cloud 52:dose 73:virus 87:mutation 95:rollback 103:syringe 105:virus 106:mutation 107:virus 109:mutation",
}
BOSS = {
    "common": "revive status stats stats stats crit barrier cooldown stats heal stats stats stats stats stats",
    "spammer": "shard ammo bullet status blast bullet bullet antispam antispam burn bullet bullet bullet stats ammo",
    "autocomplete": "missile drone drone control auto missile missile control chain drone drone beam intercept control auto",
    "context": "aura strip expand orbit aura aura intercept aura status support barrier cooldown revive status overload",
    "orchestrator": "agent agent agent plasma agent agent agent plasma agent agent escort escort swap revive agent_fire",
    "compiler": "beam beam heat energy energy prism beam beam heat beam freedom beam energy trail stats",
    "deployer": "building building upgrade upgrade repair turret artillery overdrive building building link barrier building server barrier",
    "pusher": "resonance wave wave wave rift resonance rift rift rift resonance wave impact inertia wave barrier",
    "patcher": "drug drug dose heal rollback mutation reaction mutation drug rollback virus virus mutation mutation mutation",
}
SHAPES = {
    "hud": "stats cooldown offer ammo energy charge dose",
    "actor": "heal revive status crit burn auto drone support agent medic escort heat freedom building upgrade compute repair overdrive server resonance drug reaction mutation",
    "circle": "blast core pulse ring aura expand overload barrier plasma artillery singularity cloud",
    "segment": "return dash antispam intercept skip control chain strip swap beam prism trail link turret wall impact inertia virus rollback",
    "projectile": "bullet shard missile agent_fire syringe",
    "arc": "wave", "polygon": "rift", "orbit": "orbit",
}
GEOMETRY = {k: shape for shape, keys in SHAPES.items() for k in keys.split()}
# Named prerequisites may also be granted by a higher-tier card, without buying the base level.
GRANTS = {
    "common": {"barrier": "b7"},
    "spammer": {"repeat": "2 4 b11", "@27": "b5"},
    "autocomplete": {
        "@14": "71 b5 b15", "@19": "72 b2 b3 b10 b11 b12", "@26": "b13",
        "control": "41 42 43 44 45 b4 b8 b14", "electric": "40 53 54 55 56 57 58 68 69 b9 b14",
    },
    "context": {
        "orbs": "4 6 84 b4 b7", "strips": "15 19 30 85 b2", "rings": "10 34 39 61 b4",
        "pulses": "32 40", "support": "47 48 49 50 51 52 53 54 55 b10", "barrier": "53 67 74 b11",
    },
    "orchestrator": {"support_module": "22 28 31 34 35 36 37 39", "barrier": "27 31",
                     "support": "22 28 31 34 35 36 37 39",
                     "plasma": "49 50 53 55 56 61 63 65 b4 b8", "unlimited_plasma": "53"},
    "compiler": {"reflect": "2 b7 b14", "extra_beams": "15 16 18 19 20", "barrier": "44",
                 "@21": "34 b3 b9", "@9": "b6", "@2": "b7 b14", "@41": "b13"},
    "deployer": {"@22": "b1 b3 b11 b14 b15", "@1": "b7", "@4": "b15", "extra_barrels": "34 35"},
    "pusher": {"knockback": "26 30 31 75 b12", "wave_pull": "28",
               "collision_damage": "30 31 75 b12", "@7": "b4", "@66": "b15",
               "@31": "75 b12", "barrier": "b15"},
    "patcher": {"positive_drugs": "9 10 11 12 13 16 17 18 19 20 21",
                "negative_drugs": "24 25 26 27 28 29 30 31", "stimulants": "17 18 19 20 21",
                "timed_drugs": "9 10 13 17 18 19 20 21 24 25 26 27 28 29 31",
                "clouds": "43 47 66", "virus": "53 54 55 56 b11 b12", "barrier": "11"},
}


def compile_effects(cards, shop):
    effects = {}
    for c in cards:
        uid, scope, source = c["id"], c["scope"], c["source"]
        number = int(uid[-3:])
        if source == "shop":
            key = "stats"
        elif source == "wave":
            key = next(k for pair in WAVE[scope].split() for end, k in [pair.split(":")] if number <= int(end))
        else:
            key = BOSS[scope].split()[number - 1]
        # Preserve numeric lexemes. A duration is not interchangeable with a cooldown.
        values = re.findall(r"[+−×]?\d+(?:,\d+)?(?:%| п\.п\.| HP/с| HP|с| px)?", c["effect"])
        effects[uid] = dict(route=key, shape=GEOMETRY[key], params=shop.get(uid, values))
    for scope, rules in GRANTS.items():
        for key, sources in rules.items():
            grant = f"{scope}.wave.{int(key[1:]):03}" if key.startswith("@") else key
            if key.startswith("@") and grant not in effects:
                raise ValueError(grant)
            for ref in sources.split():
                src = "boss" if ref.startswith("b") else "wave"
                effects[f"{scope}.{src}.{int(ref.lstrip('b')):03}"].setdefault("grants", []).append(grant)
    return effects
