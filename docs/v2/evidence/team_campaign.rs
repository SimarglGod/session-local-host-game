//! Executable campaign survey uses only real commands and intermission choices.
//! Only the separate test module can set a fixed VIII HP before its first tick.
#[cfg(test)]
use super::{Command, Game, HZ};
use serde_json::{Value, json};
#[cfg(not(test))]
use session_server::game::{Command, Game, HZ};
const PARTY: [&str; 8] = [
    "context",
    "spammer",
    "compiler",
    "autocomplete",
    "orchestrator",
    "deployer",
    "pusher",
    "patcher",
];

fn point(e: &Value) -> (f32, f32) {
    (
        e["x"].as_f64().unwrap() as f32,
        e["y"].as_f64().unwrap() as f32,
    )
}
fn campaign(map: &str, party: &[&str], difficulty: u8, #[cfg(test)] trial: f32) -> Value {
    let size = party.len();
    let mut g = Game::default();
    for id in 1..=size as u32 {
        g.join(id).unwrap();
    }
    let config =
        serde_json::from_value(json!({"op":"configure","map":map,"mode":"campaign"})).unwrap();
    g.command(1, 1, config).unwrap();
    g.command(1, 1, Command::Difficulty { value: difficulty })
        .unwrap();
    for (i, &role) in party.iter().enumerate() {
        let id = i as u32 + 1;
        g.command(id, 1, Command::Select { class: role.into() })
            .unwrap();
        g.command(id, 1, Command::Ready { value: true }).unwrap();
    }
    g.command(1, 1, Command::Start).unwrap();
    assert_eq!(g.phase, "practice");
    let mut waves = vec![];
    #[cfg(test)]
    let mut initial = Value::Null;
    let mut last_wave = 0;
    let mut start = 0;
    let mut seq = 0;
    let mut purchases = 0;
    let mut votes = 0;
    let mut choices = 0;
    let mut side = 0;
    #[cfg(not(test))]
    let mut kills = vec![];
    let priority = |k: &str, hp: u64| {
        let n = k.rsplit('.').next().unwrap().parse::<u32>().unwrap();
        match k {
            "common.wave.021" | "common.boss.005" | "common.boss.013" => 110,
            "context.boss.015" | "context.boss.008" | "context.wave.015" | "context.wave.004"
            | "context.wave.019" | "context.wave.023" => 98,
            "compiler.wave.001" | "spammer.wave.028" | "orchestrator.wave.050" => 97,
            "common.wave.020" if hp < 400 => 96,
            k if k.starts_with("common.shop.") => match n {
                5..=8 if hp < 500 => 120 + n,
                21..=24 => 80 + n,
                1..=4 => 98 + n,
                9..=16 => 70 + n,
                _ => 55,
            },
            k if k.starts_with("common.wave.") && n >= 17 => 0,
            k if k.starts_with("common.") => 65,
            _ => 85,
        }
    };
    for _ in 0..HZ * 3600 {
        if matches!(g.phase, "won" | "lost") {
            break;
        }
        let wave = g.wave;
        if g.phase == "practice" && wave != last_wave {
            #[cfg(test)]
            if wave == 32 {
                let b = g.enemies.iter_mut().find(|e| e.boss).unwrap();
                initial = json!({"tick":g.tick,"original_hp":b.max_hp,"projects":g.run.projects,"choices":choices,"purchases":purchases,
                    "objective_hp":g.objectives.iter().filter(|o|o.critical).map(|o|o.hp).collect::<Vec<_>>(),
                    "player_hp":g.players.values().map(|p|p.hp).collect::<Vec<_>>()});
                if trial > 0. {
                    b.hp = trial;
                    b.max_hp = trial;
                }
            }
            last_wave = wave;
            start = g.tick;
            assert_eq!(g.run.projects.len() as u32, wave / 4);
        }
        if g.phase == "reward" && waves.len() < wave as usize {
            assert_eq!(g.run.remaining, 0);
            assert_eq!(g.run.budget, g.run.credited);
            waves.push(g.tick - start);
        }
        #[cfg(test)]
        if g.wave == 32 && (g.phase == "reward" || g.tick - start >= 600 * HZ) {
            break;
        }
        if matches!(g.phase, "shop" | "vote" | "reward") {
            let view = g.snapshot();
            for row in view["players"].as_array().unwrap() {
                let id = row["id"].as_u64().unwrap() as u32;
                let hp = row["max_hp"].as_u64().unwrap();
                let cmd = if let Some(cards) = row["offer"]["choices"].as_array() {
                    let best = cards
                        .iter()
                        .map(|k| k.as_str().unwrap())
                        .max_by_key(|k| priority(k, hp))
                        .unwrap();
                    choices += 1;
                    Command::Choose {
                        offer: row["offer"]["id"].as_u64().unwrap() as u32,
                        talent: best.into(),
                    }
                } else if g.phase == "shop" && row["confirmed"] == false {
                    if row["wallet"].as_u64().unwrap() >= 150 {
                        purchases += 1;
                        Command::Buy {
                            wave,
                            tx: row["last_tx"].as_u64().unwrap() as u32 + 1,
                            price: 150,
                            focus: if hp < 400 { "defense" } else { "attack" }.into(),
                        }
                    } else {
                        Command::Continue { wave }
                    }
                } else if g.phase == "vote" && row["vote"].is_null() {
                    assert_eq!(g.run.ballot.len(), 3);
                    votes += 1;
                    Command::Vote {
                        wave,
                        project: *g
                            .run
                            .ballot
                            .iter()
                            .max_by_key(|&&j| {
                                [50, 90, 75, 20, 45, 0, 80, 85, 40, 0, 70, 65, 52, 60, 55]
                                    [j as usize]
                            })
                            .unwrap(),
                    }
                } else {
                    continue;
                };
                g.command(id, g.session, cmd).unwrap();
            }
        }
        if g.phase == "practice" && g.tick % 8 == 0 {
            seq += 1;
            let view = g.snapshot();
            let goals: Vec<_> = view["objectives"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["critical"] == true)
                .map(point)
                .collect();
            let foes = view["enemies"].as_array().unwrap();
            let patrol = size == 1 && goals.len() == 2;
            for (i, &role) in party.iter().enumerate() {
                let id = i as u32 + 1;
                let p = &g.players[&id];
                let (x, y) = (p.x, p.y);
                let (ox, oy) = if patrol {
                    // Hold a side while threats remain there. Cross only after securing it.
                    let danger = |j: usize| {
                        foes.iter()
                            .map(point)
                            .any(|(x, _)| (x - goals[j].0).abs() < 1200.)
                    };
                    if !danger(side) && danger(1 - side) {
                        side = 1 - side;
                    }
                    goals[side]
                } else {
                    goals[i % goals.len()]
                };
                let nearest = foes.iter().map(point).min_by(|a, b| {
                    (a.0 - x)
                        .hypot(a.1 - y)
                        .total_cmp(&(b.0 - x).hypot(b.1 - y))
                });
                let (tx, ty) = nearest.unwrap_or((ox, oy));
                let a = g.tick as f32 * 0.038 + i as f32 * 2.4;
                let (cx, cy) = if patrol
                    && (ox - x).abs() < 450.
                    && (tx - ox).abs() < 650.
                    && nearest.is_some()
                {
                    (tx, ty)
                } else if (wave % 4 == 0 || g.run.remaining <= 2) && nearest.is_some() {
                    (tx, ty)
                } else {
                    (ox, oy)
                };
                let dx = cx + a.cos() * 82. - x;
                let dy = cy + a.sin() * 82. - y;
                let d = dx.hypot(dy).max(1.);
                let builder = matches!(role, "deployer" | "orchestrator");
                let input = Command::Input {
                    seq,
                    dx: dx / d,
                    dy: dy / d,
                    angle: (ty - y).atan2(tx - x),
                    cursor: if builder {
                        130.
                    } else {
                        (tx - x).hypot(ty - y).min(450.)
                    },
                    fire: if builder {
                        g.tick % HZ == 0
                    } else {
                        nearest.is_some()
                    },
                    reload: false,
                    action: None,
                    shift: false,
                    secondary: nearest.is_some(),
                    interact: true,
                };
                g.command(id, g.session, input).unwrap();
            }
        }
        g.step();
    }
    #[cfg(test)]
    {
        assert_eq!(g.wave, 32);
        let b = g.enemies.iter().find(|e| e.boss);
        let v = json!({"map":map,"difficulty":difficulty,"size":size,"set_hp":trial,"initial":initial,
            "elapsed_ticks":g.tick-start,"remaining":b.map_or(0.,|e|e.hp),"phase":g.phase,
            "objective_hp":g.objectives.iter().filter(|o|o.critical).map(|o|o.hp).collect::<Vec<_>>(),
            "player_hp":g.players.values().map(|p|p.hp).collect::<Vec<_>>()});
        println!(
            "{} players, HP {trial}, {} ticks, {}",
            size,
            g.tick - start,
            g.phase
        );
        return v;
    }
    #[cfg(not(test))]
    {
        assert!(matches!(g.phase, "won" | "lost"));
        if g.phase == "won" {
            assert_eq!(waves.len(), 36);
            assert_eq!(votes, 9 * size);
            assert_eq!(choices, 36 * size + purchases);
        }
        let final_state = g.snapshot();
        for player in final_state["players"].as_array().unwrap() {
            kills.push(player["stats"]["score"]["defeated"].clone());
        }
        let goals: Vec<_> = final_state["objectives"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["critical"] == true)
            .map(|o| o["hp"].clone())
            .collect();
        println!(
            "{map} {difficulty} party={size} {} wave={} ticks={}",
            g.phase, g.wave, g.tick
        );
        json!({"map":map,"difficulty":difficulty,"size":size,"phase":g.phase,"wave":g.wave,"tick":g.tick,"kills":kills,"wave_ticks":waves,
        "projects":g.run.projects,"votes":votes,"purchases":purchases,"choices":choices,"objective_hp":goals})
    }
}
#[cfg(not(test))]
fn main() {
    let path = std::env::args().nth(1).expect("output JSON");
    let mut rows = vec![];
    for d in 0..=1 {
        for m in ["campus", "complex", "twin"] {
            for n in 1..=8 {
                rows.push(campaign(m, &PARTY[..n], d));
            }
        }
    }
    let report = json!({"seed":211,"party_order":PARTY,"hz":HZ,"runs":rows});
    std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
}

#[test]
#[ignore = "optional offline VIII balance trial"]
fn eighth_teacher() {
    let path = std::env::var("SESSION_BOSS_REPORT").unwrap();
    let mut rows = vec![];
    for (map, d, n, hp) in [
        ("complex", 1, 8, [0., 3e6, 4e6, 5e6]),
        ("campus", 0, 1, [0., 200000., 275000., 350000.]),
    ] {
        let mut baseline = None;
        for value in hp {
            let row = campaign(map, &PARTY[..n], d, value);
            if let Some(b) = &baseline {
                assert_eq!(b, &row["initial"]);
            } else {
                baseline = Some(row["initial"].clone());
            }
            rows.push(row);
        }
    }
    let report = json!({"hz":HZ,"seed":211,"party_order":PARTY,"runs":rows});
    std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
}
