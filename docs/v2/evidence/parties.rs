//! Opening wave survey. No direct state changes or administrative commands.
use serde_json::{Value, json};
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
fn opening(map: &str, party: &[&str], difficulty: u8, patrol: bool, measure: bool) -> Value {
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
    let mut stream = session_server::game::stream::Stream::default();
    stream.front_tables = true;
    let mut last = None;
    let mut bytes = 0;
    let mut times = vec![];
    let mut peak = 0;
    let mut side = 0;
    let mut switches = 0;
    while g.phase == "practice" && g.tick < 90 * HZ {
        if g.tick % 8 == 0 {
            let view = g.snapshot();
            let goals: Vec<_> = view["objectives"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["critical"] == true)
                .map(point)
                .collect();
            let foes = view["enemies"].as_array().unwrap();
            peak = peak.max(foes.len());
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
                        switches += 1;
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
                } else if goals.len() == 1 && foes.len() <= 2 && nearest.is_some() {
                    (tx, ty)
                } else {
                    (ox, oy)
                };
                let dx = cx + a.cos() * 82. - x;
                let dy = cy + a.sin() * 82. - y;
                let d = dx.hypot(dy).max(1.);
                let builder = matches!(role, "deployer" | "orchestrator");
                let input = Command::Input {
                    seq: 1 + g.tick / 8,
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
        let start = std::time::Instant::now();
        g.step();
        if measure {
            if g.snapshot_due() {
                let frame = stream.publish(&g, last.is_some());
                bytes += frame.wire(last, true).len();
                last = Some(frame.id);
            }
            times.push(start.elapsed().as_nanos() as u64);
        }
    }
    assert_eq!(g.wave, 1);
    let s = g.snapshot();
    let players = s["players"].as_array().unwrap();
    let hp: Vec<_> = s["objectives"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["critical"] == true)
        .map(|o| &o["hp"])
        .collect();
    let result = match g.phase {
        "reward" => "cleared",
        "lost" => "lost",
        "practice" => "timeout",
        phase => panic!("unexpected phase {phase}"),
    };
    if result == "cleared" {
        assert!(hp.iter().all(|v| v.as_f64().unwrap() > 0.));
    }
    assert!(
        players
            .iter()
            .all(|p| p["online"] == true && p["ack"].as_u64().unwrap() > 0)
    );
    let mut row = json!({"map":map,"difficulty":difficulty,"size":size,"result":result,"tick":g.tick,
        "enemies_peak_sampled":peak,"objectives_hp":hp,"players_hp":players.iter().map(|p|&p["hp"]).collect::<Vec<_>>(),
        "damage":players.iter().map(|p|&p["stats"]["score"]["dealt"]).collect::<Vec<_>>()});
    if measure {
        times.sort_unstable();
        let pct = |p: usize| times[(times.len() * p).div_ceil(100) - 1] as f64 / 1000.;
        row["load"] = json!({"frames":last,"bytes":bytes,"p95_us":pct(95),"p99_us":pct(99),
            "over_budget":times.iter().filter(|&&n|n>1_000_000_000/HZ as u64).count()});
    }
    if patrol {
        row["switches"] = json!(switches);
    }
    row
}
fn main() {
    let path = std::env::args().nth(1).expect("output JSON path");
    if std::env::args().nth(2).as_deref() == Some("--measure") {
        let mut rows = vec![];
        for map in ["campus", "complex", "twin"] {
            for difficulty in 0..=3 {
                for size in [1, 4, 8] {
                    rows.push(opening(map, &PARTY[..size], difficulty, false, true));
                }
            }
        }
        let report = json!({"seed":211,"party_order":PARTY,"hz":HZ,"wave":1,"runs":rows});
        std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
        return;
    }
    let mut regular = vec![];
    let mut solo = vec![];
    let mut patrol = vec![];
    let mut reversed = vec![];
    let mut backwards = PARTY;
    backwards.reverse();
    for m in ["campus", "complex", "twin"] {
        for difficulty in 0..=3 {
            for size in 1..=8 {
                regular.push(opening(m, &PARTY[..size], difficulty, false, false));
                let role = PARTY[size - 1];
                let mut row = opening(m, &[role], difficulty, false, false);
                row["role"] = json!(role);
                solo.push(row);
                if m == "twin" {
                    let mut alt = opening(m, &[role], difficulty, true, false);
                    alt["role"] = json!(role);
                    patrol.push(alt);
                }
                reversed.push(opening(m, &backwards[..size], difficulty, false, false));
            }
        }
        println!("{m} complete");
    }
    assert_eq!((regular.len(), solo.len(), reversed.len()), (96, 96, 96));
    let report = json!({"seed":211,"party_order":PARTY,"reverse_order":backwards,
        "hz":HZ,"wave":1,"runs":regular,"patrol":patrol,"solo":solo,"reverse":reversed});
    std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
}
