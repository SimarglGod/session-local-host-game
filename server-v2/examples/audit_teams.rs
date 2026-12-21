//! Executable campaign survey uses only real commands and intermission choices.
use serde_json::{Value, json};
use session_server::game::{Command, Game, HZ};
use std::collections::BTreeMap;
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

#[derive(Default)]
struct ExamAudit {
    boss: Option<u64>,
    first_seen: u64,
    last_seen: u64,
    previous_id: u64,
    killed_at: Option<u64>,
    damage: BTreeMap<u64, [f64; 2]>,
}
impl ExamAudit {
    fn sample(&mut self, snapshot: &Value) {
        let tick = snapshot["tick"].as_u64().unwrap();
        if self.boss.is_none() {
            self.boss = snapshot["enemies"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["art"] == "chistoe_zlo")
                .and_then(|e| e["id"].as_u64());
            if self.boss.is_some() {
                self.first_seen = tick;
            }
        }
        let Some(boss) = self.boss else { return };
        self.last_seen = tick;
        for event in snapshot["events"].as_array().unwrap() {
            let id = event["id"].as_u64().unwrap();
            if id <= self.previous_id {
                continue;
            }
            self.previous_id = id;
            if event["target"].as_u64() != Some(boss) {
                continue;
            }
            let hit_at = event["tick"].as_u64().unwrap();
            if event["kind"] == "enemy_defeated" {
                self.killed_at = Some(hit_at);
            } else if event["kind"] == "enemy_hit" {
                let values = self
                    .damage
                    .entry(event["actor"].as_u64().unwrap())
                    .or_default();
                let amount = event["amount"].as_f64().unwrap();
                values[0] += amount;
                if hit_at.saturating_sub(self.first_seen) < 3 * HZ as u64 {
                    values[1] += amount;
                }
            }
        }
    }
    fn result(&self, party: &[&str]) -> Option<Value> {
        let boss = self.boss?;
        let ticks = self
            .killed_at
            .unwrap_or(self.last_seen)
            .saturating_sub(self.first_seen);
        let seconds = ticks as f64 / HZ as f64;
        let damage: Vec<_> = self
            .damage
            .iter()
            .map(|(&id, &[total, opening])| {
                let class = id.checked_sub(1).and_then(|i| party.get(i as usize));
                json!({"actor":id,"class":class,"credited_damage":total,"first_3s":opening,
                "damage_per_second":(seconds>0.).then(|| total/seconds)})
            })
            .collect();
        Some(
            json!({"boss":boss,"first_seen":self.first_seen,"killed_at":self.killed_at,
            "last_seen":self.last_seen,"seconds_from_first_seen":seconds,"by_owner":damage}),
        )
    }
}

#[test]
fn exam_audit_counts_overlapping_snapshots_once() {
    let mut audit = ExamAudit::default();
    let hit = |id, tick, actor, target, amount| json!({"id":id,"tick":tick,"actor":actor,"target":target,"kind":"enemy_hit","amount":amount});
    let first = hit(9, 100, 1, 80, 10.);
    audit.sample(&json!({"tick":100,"enemies":[{"id":80,"art":"chistoe_zlo"}],"events":[first]}));
    audit.sample(
        &json!({"tick":120,"enemies":[{"id":80,"art":"chistoe_zlo"}],
        "events":[first,hit(10,110,1,81,999.),hit(11,120,2,80,7.)]}),
    );
    audit.sample(
        &json!({"tick":320,"enemies":[],"events":[hit(12,300,1,80,30.),
        {"id":13,"tick":310,"actor":1,"target":80,"kind":"enemy_defeated","amount":0.}]}),
    );
    let result = audit.result(&["context", "spammer"]).unwrap();
    assert_eq!(result["killed_at"], 310);
    assert_eq!(result["by_owner"][0]["credited_damage"].as_f64(), Some(40.));
    assert_eq!(result["by_owner"][0]["first_3s"].as_f64(), Some(10.));
    assert_eq!(result["by_owner"][1]["credited_damage"].as_f64(), Some(7.));
}

fn campaign(map: &str, party: &[&str], difficulty: u8, diagnostics: bool) -> Value {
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
    let mut last_wave = 0;
    let mut start = 0;
    let mut seq = 0;
    let mut purchases = 0;
    let mut votes = 0;
    let mut choices = 0;
    let mut side = 0;
    let mut exam = ExamAudit::default();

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
            last_wave = wave;
            start = g.tick;
            assert_eq!(g.run.projects.len() as u32, wave / 4);
        }
        if g.phase == "reward" && waves.len() < wave as usize {
            assert_eq!(g.run.remaining, 0);
            assert_eq!(g.run.budget, g.run.credited);
            waves.push(g.tick - start);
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
            if diagnostics && wave == 36 {
                exam.sample(&view);
            }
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

    {
        if !matches!(g.phase, "won" | "lost") {
            let v = g.snapshot();
            eprintln!(
                "TIMEOUT {map} {difficulty} party {size} wave {} remaining {} at {:?} vs {:?}",
                g.wave,
                g.run.remaining,
                v["players"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(point)
                    .collect::<Vec<_>>(),
                v["enemies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .take(6)
                    .map(|e| (&e["art"], point(e)))
                    .collect::<Vec<_>>()
            );
        }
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
        let mut result = json!({"map":map,"difficulty":difficulty,"size":size,"phase":g.phase,"wave":g.wave,"tick":g.tick,"kills":kills,"wave_ticks":waves,
        "projects":g.run.projects,"votes":votes,"purchases":purchases,"choices":choices,"objective_hp":goals});
        if diagnostics {
            if g.wave == 36 {
                exam.sample(&final_state);
            }
            let critical_zero = goals.iter().any(|hp| hp.as_f64() == Some(0.));
            let all_players_zero = final_state["players"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["hp"].as_f64() == Some(0.));
            result["diagnostics"] = json!({"critical_zero":critical_zero,
                "all_players_zero":all_players_zero,"exam":exam.result(party)});
        }
        result
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("output JSON");
    let diagnostics = std::env::var_os("SESSION_AUDIT_DIAGNOSTICS").is_some();
    let map_filter = std::env::var("SESSION_AUDIT_MAP").ok();
    let size_filter = std::env::var("SESSION_AUDIT_PARTY")
        .ok()
        .map(|v| v.parse::<usize>().expect("party size"));
    let mut rows = vec![];
    for d in 0..=1 {
        for m in ["campus", "complex", "twin"] {
            for n in 1..=8 {
                if map_filter.as_deref().is_some_and(|x| x != m)
                    || size_filter.is_some_and(|x| x != n)
                {
                    continue;
                }
                if std::env::var_os("NORMAL_ONLY").is_none() || d == 1 {
                    rows.push((d, m, n));
                }
            }
        }
    }
    assert!(!rows.is_empty(), "no audit scenarios matched the filters");
    let mut output = vec![];
    for chunk in rows.chunks(4) {
        let jobs: Vec<_> = chunk
            .iter()
            .map(|&(d, m, n)| std::thread::spawn(move || campaign(m, &PARTY[..n], d, diagnostics)))
            .collect();
        for j in jobs {
            output.push(j.join().unwrap());
        }
    }
    let rows = output;
    let report = json!({"seed":211,"party_order":PARTY,"hz":HZ,"runs":rows});
    std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
}
