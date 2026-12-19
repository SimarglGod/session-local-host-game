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
fn opening(map: &str, size: usize, difficulty: u8) -> Value {
    let mut g = Game::default();
    for id in 1..=size as u32 {
        g.join(id).unwrap();
    }
    let config =
        serde_json::from_value(json!({"op":"configure","map":map,"mode":"campaign"})).unwrap();
    g.command(1, 1, config).unwrap();
    g.command(1, 1, Command::Difficulty { value: difficulty })
        .unwrap();
    for (i, &role) in PARTY[..size].iter().enumerate() {
        let id = i as u32 + 1;
        g.command(id, 1, Command::Select { class: role.into() })
            .unwrap();
        g.command(id, 1, Command::Ready { value: true }).unwrap();
    }
    g.command(1, 1, Command::Start).unwrap();
    assert_eq!(g.phase, "practice");
    let mut peak = 0;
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
            for (i, &role) in PARTY[..size].iter().enumerate() {
                let id = i as u32 + 1;
                let p = &g.players[&id];
                let (x, y) = (p.x, p.y);
                let (ox, oy) = goals[i % goals.len()];
                let nearest = foes.iter().map(point).min_by(|a, b| {
                    (a.0 - x)
                        .hypot(a.1 - y)
                        .total_cmp(&(b.0 - x).hypot(b.1 - y))
                });
                let (tx, ty) = nearest.unwrap_or((ox, oy));
                let a = g.tick as f32 * 0.038 + i as f32 * 2.4;
                let (cx, cy) = if goals.len() == 1 && foes.len() <= 2 && nearest.is_some() {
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
        g.step();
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
    json!({"map":map,"difficulty":difficulty,"size":size,"result":result,"tick":g.tick,
        "enemies_peak_sampled":peak,"objectives_hp":hp,"players_hp":players.iter().map(|p|&p["hp"]).collect::<Vec<_>>(),
        "damage":players.iter().map(|p|&p["stats"]["score"]["dealt"]).collect::<Vec<_>>()})
}
fn main() {
    let mut runs = vec![];
    for m in ["campus", "complex", "twin"] {
        for difficulty in 0..=3 {
            for size in 1..=8 {
                runs.push(opening(m, size, difficulty));
            }
        }
    }
    assert_eq!(runs.len(), 96);
    let report = json!({"seed":211,"party_order":PARTY,"hz":HZ,"wave":1,"runs":runs});
    std::fs::write(
        std::env::args().nth(1).expect("output JSON path"),
        serde_json::to_string_pretty(&report).unwrap() + "\n",
    )
    .unwrap();
}
