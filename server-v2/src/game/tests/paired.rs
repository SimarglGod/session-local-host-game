//! Offline comparison of two identical encounters. A changed observable
//! is evidence of a difference, not a balance oracle or an effect assertion.
use super::*;

fn grant(g: &mut Game, id: u32, key: &str) -> bool {
    g.grant(1, id, key.to_owned()).is_ok()
}

// Reuse the production eligibility rules. Remove unrelated grants in reverse
// dependency order, preserving the legal sequence for both runs.
fn prerequisites(g: &mut Game, id: u32, key: &str) -> Vec<&'static str> {
    g.mode = Mode::Sandbox;
    g.reset(true);
    if grant(g, id, key) {
        return vec![];
    }
    let class = CLASSES[(id - 1) as usize];
    let mut keys = vec![];
    for &candidate in talents::ACTIVE {
        if candidate == key || g.catalog.cards[candidate].scope != class {
            continue;
        }
        if grant(g, id, candidate) {
            keys.push(candidate);
        }
        if grant(g, id, key) {
            break;
        }
    }
    assert!(g.players[&id].level(key) > 0, "cannot open {key}");
    for skip in (0..keys.len()).rev() {
        let mut levels = std::collections::HashMap::new();
        let valid = keys
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != skip)
            .map(|(_, &k)| k)
            .chain(std::iter::once(key))
            .all(|k| {
                let build = g.catalog.build(class, 8, levels.clone());
                let ok = g.catalog.eligible(k, &g.catalog.cards[k].source, &build);
                levels.insert(k, 1);
                ok
            });
        if valid {
            keys.remove(skip);
        }
    }
    keys
}

fn prepare(g: &mut Game, id: u32, keys: &[&str]) {
    g.mode = Mode::Sandbox;
    g.reset(true);
    for &key in keys {
        assert!(grant(g, id, key), "{key}");
    }
    g.enemies.clear();
    for (i, p) in g.players.values_mut().enumerate() {
        p.x = if p.id == id { 1800. } else { 1860. };
        p.y = if p.id == id {
            2050.
        } else {
            2020. + 10. * i as f32
        };
        p.hp *= 0.55;
        p.stats.slow_until = 2 * HZ;
    }
    for i in 0..8 {
        g.spawn(
            if i == 7 { "shizik" } else { "reptiloid" },
            [1930. + i as f32 * 32., 2050.],
        )
        .unwrap();
        let e = g.enemies.last_mut().unwrap();
        e.hp = if i < 2 { 18. } else { 3000. };
        e.max_hp = e.hp;
        if i % 2 == 1 {
            e.protection.shield = 40.;
        }
    }
    g.warn_circle(1800., 2050.);
}

fn sustained(g: &mut Game, id: u32, t: u32) {
    let ally = if id == 1 { 8 } else { 1 };
    if t == 1 {
        for p in g.players.values_mut() {
            if p.id == ally {
                p.x = 1860.;
                p.y = 2050.;
                p.hp *= 0.5;
            } else if p.id != id {
                p.x = 1400.;
                p.y = 2100.;
            }
        }
        // Keep a durable target in the beam even when other units die.
        g.enemies[0].hp = 20000.;
        g.enemies[0].max_hp = 20000.;
    }
    let p = g.players.get_mut(&id).unwrap();
    p.last_input = t - 1;
    p.fire = t <= 200 || t >= 242;
    p.control.press = matches!(t, 1 | 65 | 129 | 255);
    p.control.cursor = if t < 64 {
        90.
    } else if t < 128 {
        160.
    } else {
        230.
    };
    p.control.aim = if t < 183 { 0. } else { 1.4 };
    p.shift = t == 8 || t == 290;
    p.secondary = t == 256;
    p.clinic.alt_held = id == 8 && p.experiment_hud(t)[0] > 0 && p.fire;
    p.interact = true;
    p.dir = if (176..215).contains(&t) {
        [0., -1.]
    } else {
        [0., 0.]
    };
    if t == 22 || t == 292 {
        p.hit(t, 8.);
    }
    if t % 32 == 2 {
        for _ in 0..4 {
            g.next += 1;
            g.bullets.push(Bullet {
                id: g.next,
                owner: g.enemies.first().map_or(0, |e| e.id),
                kind: "hostile",
                x: p.x + 115.,
                y: p.y,
                r: 4.,
                vx: -120.,
                vy: 0.,
                expires: t + 2 * HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
    }
    if t == 250 {
        p.hp = p.hp.min(12.);
        p.ammo = 0;
        p.stats.slow_until = t + HZ * 2;
    }
    g.step();
}

fn advance(g: &mut Game, id: u32, t: u32) {
    let p = g.players.get_mut(&id).unwrap();
    p.last_input = t - 1;
    p.control.cursor = 105.;
    p.control.press = matches!(t, 3 | 84 | 157);
    p.fire = t >= 3 && t % 80 < 65;
    p.secondary = t == 22;
    p.clinic.alt_held = id == 8 && p.experiment_hud(t)[0] > 0 && p.fire;
    p.shift = t == 100;
    p.interact = true;
    p.dir = if (110..145).contains(&t) {
        [0., 1.]
    } else {
        [0., 0.]
    };
    if t == 1 || t == 82 || t == 155 {
        p.control.action = Some(super::super::specialists::Action::Profile);
    }
    g.step();
}

// Late-game setup deliberately exercises a different set of triggers. Both
// sides receive the same support cards, with the candidate always excluded.
fn late_setup(g: &mut Game, id: u32, key: &str) -> Vec<String> {
    let class = (id - 1) as usize;
    let waves: &[usize] = match class {
        0 => &[5, 8, 19, 27],
        1 => &[19, 41, 53],
        2 => &[4, 4, 15, 32, 34],
        3 => &[1, 22, 28, 49, 50],
        4 => &[2, 9, 21, 29, 38],
        5 => &[8, 22],
        6 => &[1, 3, 7, 10, 26, 30],
        _ => &[9, 10, 17, 24, 43, 53],
    };
    let mut support = vec![];
    for n in waves {
        let other = format!("{}.wave.{n:03}", CLASSES[class]);
        if key != other && grant(g, id, &other) {
            support.push(other);
        }
    }
    let p = g.players.get_mut(&id).unwrap();
    p.stats.completed = 32;
    p.recalculate(&g.catalog);
    p.x = 2220.;
    p.y = 2050.;
    p.hp = p.max_hp as f32 * 0.9;
    p.bank(Source::Sandbox, 60., 60.);
    let ally = g.players.get_mut(&if id == 1 { 8 } else { 1 }).unwrap();
    ally.x = 2260.;
    ally.y = 2050.;
    ally.hp = 28.;
    for (i, e) in g.enemies.iter_mut().enumerate() {
        e.x = 2290. + (i % 4) as f32 * 32.;
        e.y = if i < 4 { 2050. } else { 2100. };
        e.hp = if i == 3 { 50. } else { 8000. };
        e.max_hp = e.hp;
        if id == 7 {
            g.field.resonance.insert(e.id, (7, 12 * HZ));
        }
    }
    support
}

fn late(g: &mut Game, id: u32, t: u32) {
    let p = g.players.get_mut(&id).unwrap();
    p.last_input = t - 1;
    p.fire = t <= 225 || t > 260;
    p.control.press = matches!(t, 2 | 66 | 130);
    p.control.cursor = match t {
        0..=64 => 65.,
        65..=128 => 126.,
        _ => 178.,
    };
    if t == 1 && matches!(id, 4 | 6) {
        p.control.action = Some(super::super::specialists::Action::Profile);
    }
    if t == 95 && id == 6 {
        p.control.action = Some(super::super::specialists::Action::Cycle);
    }
    p.secondary = t == 45 && id != 5 || t == 319;
    p.clinic.alt_held = id == 8 && p.experiment_hud(t)[0] > 0 && p.fire;
    p.shift = t == 35 && id != 8 || t == 285;
    p.interact = true;
    p.dir = if (220..255).contains(&t) {
        [0., -1.]
    } else {
        [0., 0.]
    };
    if t == 280 {
        p.hp = 8.;
        p.protection.shield = 0.;
        p.barriers = Default::default();
        p.ammo = 0;
        p.stats.slow_until = t + 2 * HZ;
    }
    if t == 350 && p.hp > 0. {
        p.hit(t, 99999.);
    }
    g.step();
}
// Separate reload, turn-rate, healing, hostile slowing rounds and turret range.
fn resources(g: &mut Game, id: u32, t: u32) {
    if t == 1 {
        g.mode = Mode::Campaign;
        for p in g.players.values_mut() {
            p.x = 1360.;
            p.y = 2250.;
        }
        let p = g.players.get_mut(&id).unwrap();
        p.x = 1500.;
        p.y = 2050.;
        p.stats.slow_until = 0;
        if id == 1 || id == 8 {
            p.ammo = 1;
        }
        if id == 1 {
            let healer = g.players.get_mut(&8).unwrap();
            healer.x = 1420.;
            healer.y = 2050.;
            healer.control.press = true;
        }
        g.next += 1;
        g.bullets.push(Bullet {
            id: g.next,
            owner: g.enemies[0].id,
            kind: "hostile",
            x: 1506.,
            y: 2050.,
            r: 7.,
            vx: -120.,
            vy: 0.,
            expires: 2 * HZ,
            flight: Default::default(),
            ignore: None,
        });
        if id == 6 {
            for e in &mut g.enemies {
                e.x = 2300.;
                e.y = 2050.;
            }
        }
    }
    let p = g.players.get_mut(&id).unwrap();
    p.last_input = t - 1;
    p.control.cursor = 110.;
    p.control.press = t == 1;
    p.fire = true;
    p.secondary = t == 2 && id == 2;
    if id == 5 {
        p.control.aim = 1.5;
        p.dir = [0., -1.];
    }
    g.step();
}

// Rescue, building upgrades and an ordinary reward. Only compare the
// number of reward choices: learned cards naturally alter the pool.
fn team(g: &mut Game, id: u32, t: u32) {
    if t == 1 {
        g.rng = StdRng::seed_from_u64(411);
        g.enemies.clear();
        g.threats.clear();
        let ally = if id == 1 { 2 } else { 1 };
        g.players.get_mut(&ally).unwrap().hit(t, 99999.);
        let p = g.players.get_mut(&id).unwrap();
        p.army.kills = 30;
        p.shift_until = 200;
        p.secondary_until = 200;
        p.hp = p.max_hp as f32;
        p.ammo = p.magazine();
        p.stats.slow_until = 0;
        if id == 6 {
            p.kit.profile = (1..=7).find(|&n| p.skill(n) > 0).unwrap_or(0) as u32;
        }
    }
    if t == 25 || t == 390 {
        for j in 0..8 {
            g.spawn(
                if j == 7 { "shizik" } else { "reptiloid" },
                [1930. + j as f32 * 32., 2050.],
            )
            .unwrap();
            let e = g.enemies.last_mut().unwrap();
            e.hp = if j < 3 { 2. } else { 1800. };
            e.max_hp = e.hp;
            if j == 7 {
                e.protection.shield = 500.;
            }
        }
    }
    if t % 12 == 6 && t < 220 {
        for j in 0..6 {
            g.next += 1;
            g.bullets.push(Bullet {
                id: g.next,
                owner: g.enemies.first().map_or(0, |e| e.id),
                kind: "hostile",
                x: 1950.,
                y: 2050. + j as f32,
                r: 5.,
                vx: -120.,
                vy: 0.,
                expires: t + HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
    }
    let p = g.players.get_mut(&id).unwrap();
    p.last_input = t - 1;
    p.interact = true;
    p.control.cursor = if t < 256 { 80. } else { 230. };
    p.control.press = matches!(t, 1 | 256 | 465);
    p.fire = !matches!(id, 4 | 6) && t > 22;
    p.secondary = t == 210;
    p.clinic.alt_held = id == 8 && p.experiment_hud(t)[0] > 0 && p.fire;
    p.shift = t == 330;
    if t == 246 {
        p.control.action = Some(super::super::specialists::Action::Cycle);
    }
    if id == 6 && t == 255 {
        p.kit.profile = 0;
    }
    if id == 4 && t == 420 {
        p.hit(t, 99999.);
    }
    if id == 4 && t == 421 {
        p.secondary = true;
    }
    if id == 8 && t == 310 {
        p.hit(t, 99999.);
    }
    g.step();
    if t == 10 * HZ {
        g.rewards();
    }
}

// Field fixtures for effects which need pre-existing stacks, a specific
// weapon, a second structure or a victim whose armour is nonzero.
fn specialist_setup(g: &mut Game, id: u32, key: &str) -> Vec<String> {
    let class = (id - 1) as usize;
    let waves: &[usize] = match class {
        1 => &[41, 53],
        2 => &[4, 5, 6, 15, 32, 82],
        3 => &[2, 3, 7, 28, 50],
        4 => &[2, 18, 21, 29, 38],
        5 => &[8, 19, 22],
        6 => &[10, 15, 26, 30],
        7 => &[9, 10, 24, 35, 54],
        _ => &[],
    };
    let mut support = vec![];
    for n in waves {
        let other = format!("{}.wave.{n:03}", CLASSES[class]);
        if key != other && grant(g, id, &other) {
            support.push(other);
        }
    }
    let p = g.players.get_mut(&id).unwrap();
    p.hp = p.max_hp as f32 * 0.8;
    if id == 8 {
        p.ammo = 1;
    }
    if id == 6 {
        p.kit.profile = (1..=7).find(|&n| p.skill(n) > 0).unwrap_or(0) as u32;
    }
    if id == 1 {
        g.grant(1, 3, "context.wave.047".into()).unwrap();
    }
    if id == 7 {
        g.players.get_mut(&id).unwrap().physics.kills = 9;
    }
    g.threats.clear();
    for (i, e) in g.enemies.iter_mut().enumerate() {
        e.x = if id == 6 { 2150. } else { 1900. } + 10. * i as f32;
        e.y = 2050.;
        e.elite = true;
        e.speed = 0.;
        e.hp = if id == 7 && i == 0 { 1. } else { 20000. };
        e.max_hp = e.hp;
        e.protection.shield = if id == 5 { 600. } else { 0. };
        if id == 5 {
            g.field.heat.insert(e.id, 99.9);
        }
        if id == 4 {
            g.field.plasma.insert(e.id, 50);
        }
        if id == 7 {
            g.field.resonance.insert(e.id, (7, 12 * HZ));
        }
    }
    support
}

fn specialist_step(g: &mut Game, id: u32, t: u32) {
    let p = g.players.get_mut(&id).unwrap();
    p.last_input = t - 1;
    p.fire = !matches!(id, 4 | 6) && t < 340;
    p.control.press = matches!(t, 2 | 8 | 310);
    p.control.cursor = match t {
        8 => 230.,
        310 => 350.,
        _ => 80.,
    };
    p.interact = true;
    p.shift = t == 1 || t == 205;
    p.secondary = t == 100;
    p.clinic.alt_held = id == 8 && p.experiment_hud(t)[0] > 0 && p.fire;
    if id == 4 && t == 2 {
        p.kit.profile = 2;
    }
    if id == 4 && t == 8 {
        p.kit.profile = 3;
    }
    if id == 6 && t == 8 {
        p.kit.profile = 0;
    }
    if t == 280 {
        p.control.action = Some(super::super::specialists::Action::Cycle);
    }
    if t == 10 && id == 6 {
        for u in &mut g.field.units {
            u.level = 3;
        }
    }
    if t == 300 && id == 6 {
        for u in &mut g.field.units {
            u.hp = u.max_hp * 0.3;
        }
    }
    if id == 3 || (id == 5 && (100..175).contains(&t)) {
        p.dir = [0., if t % 30 < 15 { -1. } else { 1. }];
    } else {
        p.dir = [0., 0.];
    }
    if t == 100 && id == 1 {
        p.secondary_until = 500;
        p.shift_until = 500;
        g.enemies[0].hp = 1.;
    }
    if t == 150 && id == 8 {
        g.enemies[0].hp = 1.;
    }
    if t == 180 && id == 8 {
        p.hit(t, 40.);
    }
    if matches!(id, 6 | 4) && t % 10 == 0 {
        for j in 0..5 {
            g.next += 1;
            g.bullets.push(Bullet {
                id: g.next,
                owner: g.enemies.first().map_or(0, |e| e.id),
                kind: "hostile",
                x: 2110.,
                y: 2050. + j as f32,
                r: 6.,
                vx: -120.,
                vy: 0.,
                expires: t + 3 * HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
    }
    g.step();
}

// Long approach without targets, maintenance and charges. Let return
// shots travel to their limit before an enemy enters the lane.
fn quiet(g: &mut Game, id: u32, t: u32) {
    if t == 1 {
        g.enemies.clear();
        g.threats.clear();
        for p in g.players.values_mut() {
            p.protection.immune_until = 700;
            p.x = 1700.;
            p.y = 2310.;
        }
        let p = g.players.get_mut(&id).unwrap();
        p.x = 1420.;
        p.y = 2050.;
        if id == 6 {
            p.kit.profile = (1..=7).find(|&n| p.skill(n) > 0).unwrap_or(0) as u32;
        }
    }
    let p = g.players.get_mut(&id).unwrap();
    p.last_input = t - 1;
    p.fire = match id {
        1 => t == 1 || t > 425,
        3 => true,
        5 => t <= 280,
        _ => false,
    };
    p.interact = true;
    p.control.cursor = match t {
        8 => 390.,
        15 => 230.,
        270 => 285.,
        _ => 80.,
    };
    p.control.press = matches!(t, 1 | 8 | 15 | 270) && id != 2;
    if id == 6 && t == 8 {
        p.kit.profile = 0;
    }
    if id == 6 && t == 16 {
        if let Some(u) = g.field.units.first_mut() {
            u.level = 4;
            u.hp = u.max_hp;
        }
    }
    if id == 4 && t == 25 {
        if let Some(u) = g.field.units.first_mut() {
            u.x = p.x + 660.;
            u.y = p.y;
        }
        p.shift = true;
    }
    if id == 5 {
        p.secondary = t == 20;
        p.shift = t == 55;
        if (30..100).contains(&t) {
            p.dir = [0., 1.];
            p.control.aim = 1.5;
        }
    }
    if id == 3 {
        p.dir = [0., if t % 40 < 20 { 1. } else { -1. }];
    }
    if id == 8 && matches!(t, 300 | 395) {
        p.hp = 15.;
        p.shift = true;
    }
    if t == 235 {
        p.control.action = Some(super::super::specialists::Action::Cycle);
    }
    if id == 6 && t == 320 {
        for u in &mut g.field.units {
            u.hp = u.max_hp * 0.55;
        }
    }
    if t == 405 {
        p.secondary_until = 640;
        p.shift_until = 640;
        // Put a wounded ally just outside the base radius of the station.
        for (i, p) in g.players.values_mut().enumerate() {
            if p.id != id {
                p.x = 1752. + 11. * i as f32;
                p.y = 2050.;
                p.hp = 20.;
            }
        }
        g.spawn("reptiloid", [1590., 2050.]).unwrap();
        g.enemies[0].hp = 1.;
        g.spawn("shizik", [1930., 2050.]).unwrap();
    }
    if id == 6 && matches!(t, 370 | 390 | 410) {
        for j in 0..10 {
            g.next += 1;
            g.bullets.push(Bullet {
                id: g.next,
                owner: 100,
                kind: "hostile",
                x: 1500. + 15. * j as f32,
                y: 2010.,
                r: 6.,
                vx: 0.,
                vy: 190.,
                expires: t + HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
    }
    g.step();
}

fn projection(g: &Game) -> Value {
    let mut v = g.snapshot();
    // Compare the actual combat multipliers hidden from network rendering.
    for (e, row) in g.enemies.iter().zip(v["enemies"].as_array_mut().unwrap()) {
        row["healing_factor"] = json!(e.condition.healing(g.tick));
        row["armor_factor"] = json!(e.condition.armor(g.tick));
        row["attack_ticks"] = json!(e.condition.interval(g.tick, HZ));
        row["interval_penalty"] = json!(e.status.attack_penalty(g.tick));
    }
    // Exclude the grant and raw shop modifiers themselves. The computed
    // characteristics, cooldowns, objects, hit events and scores remain.
    for p in v["players"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("levels");
        p.as_object_mut().unwrap().remove("gauges");
        if let Some(choices) = p["offer"]["choices"].as_array() {
            p["offer"] = json!({"count":choices.len()});
        }
        p["stats"].as_object_mut().unwrap().remove("bonuses");
    }
    v.as_object_mut().unwrap().remove("session");
    v
}

fn difference(a: &Value, b: &Value, path: String) -> Option<String> {
    if a == b {
        return None;
    }
    if let (Value::Object(a), Value::Object(b)) = (a, b) {
        for k in a.keys().chain(b.keys()) {
            if a.get(k) != b.get(k) {
                let field = format!("{path}/{k}");
                return match (a.get(k), b.get(k)) {
                    (Some(x), Some(y)) => difference(x, y, field),
                    _ => Some(field),
                };
            }
        }
    }
    if let (Value::Array(a), Value::Array(b)) = (a, b) {
        if a.len() != b.len() {
            return Some(format!("{path}/length"));
        }
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            if x != y {
                return difference(x, y, format!("{path}/{i}"));
            }
        }
    }
    Some(path)
}

// Only these cards need a focused assertion instead of a visible
// whole-room difference. Keep the test name in the exported trace.
fn focused_case(key: &str) -> Option<&'static str> {
    Some(match key {
        "common.wave.008" | "spammer.wave.008" => "kill_refunds_both_timers_and_round_returns_once",
        "autocomplete.wave.050" => "controlled_boss_command_doubles_only_actual_boss_hits",
        "autocomplete.wave.052" => "controlled_attack_gets_half_offense_bonus",
        "context.wave.040" => "moving_pulse_comes_after_one_and_a_half_seconds",
        "compiler.wave.003" | "compiler.wave.004" | "compiler.wave.058" => {
            "extra_bounces_and_shift_rays"
        }
        "compiler.wave.030" => "residual_zone_receives_quarter_bonus",
        "orchestrator.boss.005" | "orchestrator.boss.014" => {
            "agent_overflow_lifetime_and_sacrifice_cooldown"
        }
        "orchestrator.wave.012" | "orchestrator.wave.072" => {
            "agent_crosses_wall_and_swaps_beyond_base_radius"
        }
        "orchestrator.wave.029" | "orchestrator.wave.045" => {
            "sniper_bonus_and_interception_interval"
        }
        "orchestrator.wave.039" | "orchestrator.wave.040" => {
            "repairs_respect_critical_flag_and_health_threshold"
        }
        "deployer.wave.015" | "deployer.wave.018" => "upgrade_increments_and_local_cap",
        "deployer.wave.057" | "deployer.wave.086" => "regeneration_and_full_repair_damage",
        "deployer.wave.075" | "deployer.boss.010" => "node_charge_time_and_distinct_support_types",
        "deployer.wave.027" => "network_contact_once_per_second",
        "deployer.wave.042" | "deployer.wave.045" => {
            "artillery_clears_obstruction_and_splits_salvo"
        }
        "deployer.boss.004" => "fifty_turret_kills_grant_one_level",
        "pusher.wave.011" => "wave_rebounds_twice_and_schedules_echo",
        "pusher.wave.033" | "pusher.wave.037" => "collision_stuns_and_marks_other_victim_once",
        "pusher.wave.018" | "pusher.boss.003" => "rift_expands_across_gap_and_future_damage_scales",
        "patcher.wave.007" => "instant_reload_can_succeed_or_fail",
        "patcher.wave.063" | "patcher.wave.064" | "patcher.wave.066" => {
            "transfer_cloud_and_wall_have_distinct_triggers"
        }
        "patcher.wave.075" | "patcher.boss.007" => "reagents_and_mutations_modify_distinct_factors",
        "patcher.wave.091" => "rewind_restores_only_unexpired_historical_tonic",
        "patcher.boss.013" => "mutation_transfer_prefers_boss",
        _ => return None,
    })
}

#[test]
#[ignore = "explicit paired campaign-card probe"]
fn paired_talent_probe() {
    let mut a = room("campus", Mode::Sandbox, 8);
    let mut b = room("campus", Mode::Sandbox, 8);
    let mut keys: Vec<_> = a.catalog.cards.keys().cloned().collect();
    keys.sort();
    let mut results = BTreeMap::new();
    let mut observed = 0;
    for key in keys {
        let c = &a.catalog.cards[&key];
        // Take barrier-dependent common cards on the class that starts with a generator option.
        let fallback = if c.requires_text.contains("барьер") {
            5
        } else {
            0
        };
        let id = CLASSES
            .iter()
            .position(|&s| s == c.scope)
            .unwrap_or(fallback) as u32
            + 1;
        let level = c.max_level.unwrap_or(1);
        let needs = prerequisites(&mut a, id, &key);
        let mut first = None;
        let mut support = Vec::new();
        let mut extra = Vec::new();
        'cases: for (scene, ticks) in [
            ("volley", 3 * HZ),
            ("sustain", 6 * HZ),
            ("late", 8 * HZ),
            ("resources", 7 * HZ),
            ("team", 10 * HZ),
            ("specialist", 7 * HZ),
            ("quiet", 10 * HZ),
        ] {
            prepare(&mut a, id, &needs);
            prepare(&mut b, id, &needs);
            if scene == "late" {
                support = late_setup(&mut a, id, &key);
                assert_eq!(support, late_setup(&mut b, id, &key));
            }
            if scene == "specialist" {
                extra = specialist_setup(&mut a, id, &key);
                assert_eq!(extra, specialist_setup(&mut b, id, &key));
            }
            assert!(projection(&a) == projection(&b), "baseline drift {key}");
            assert_eq!(a.players[&id].level(&key), 0, "control already has {key}");
            for expected in 1..=level {
                assert!(grant(&mut b, id, &key), "{key}");
                assert_eq!(b.players[&id].level(&key), expected, "{key}");
            }
            let step = match scene {
                "volley" => advance,
                "sustain" => sustained,
                "late" => late,
                "resources" => resources,
                "team" => team,
                "specialist" => specialist_step,
                _ => quiet,
            };
            for t in 1..=ticks {
                step(&mut a, id, t);
                step(&mut b, id, t);
                if (t == 1 || t % 16 == 0)
                    && let Some(path) = difference(&projection(&a), &projection(&b), String::new())
                {
                    first = Some((scene, t, path));
                    observed += 1;
                    break 'cases;
                }
            }
        }
        let focused = focused_case(&key);
        results.insert(
            key,
            json!([id, level, needs, first, support, extra, focused]),
        );
    }
    assert_eq!(results.len(), 1044);
    let missing: Vec<_> = results
        .iter()
        .filter(|(_, row)| row[3].is_null() && row[6].is_null())
        .map(|(key, _)| key)
        .collect();
    assert!(
        missing.is_empty(),
        "lost observable effects for {missing:?}"
    );
    assert_eq!(
        results["common.wave.009"][3],
        json!(["team", 10 * HZ, "/players/0/offer/count"])
    );
    println!("{} of {} diverged", observed, results.len());
    if let Some(output) = std::env::var_os("SESSION_PAIRED_REPORT") {
        let mut out = format!(
            "{{\n  \"seed\":211,\"team_seed\":411,\"ticks\":[192,384,512,448,640,448,640],\"observed\":{},\n  \"columns\":[\"player\",\"level\",\"prerequisites\",\"first_difference_scene_tick_and_path\",\"late_support\",\"specialist_support\",\"focused_test\"],\n  \"cards\":{{\n",
            observed
        );
        for (i, (k, v)) in results.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            out.push_str(&format!("    {}:{v}", json!(k)));
        }
        out.push_str("\n  }\n}\n");
        std::fs::write(output, out).unwrap();
    }
}
