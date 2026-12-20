//! Offline replay of trusted F2 exports. No live socket or wall clock.
use serde_json::{Value, json};
use session_server::{CLASSES, game::Game};

fn issue(g: &mut Game, id: u32, v: Value) {
    g.command(id, g.session, serde_json::from_value(v).unwrap())
        .unwrap();
}
fn advance(g: &mut Game, t: u64) {
    assert!(t >= g.tick as u64 && t <= 3600 * 64);
    while (g.tick as u64) < t {
        let before = g.tick;
        g.step();
        assert!(g.tick > before, "recording stalled");
    }
}
// Browser JSON.stringify emits 20 for 20.0. Compare event coordinates
// and damage at simulation precision, preserving exact ticks, IDs and counts.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w))
        }
        (Value::Number(x), Value::Number(y)) if x.is_f64() || y.is_f64() => {
            x.as_f64().unwrap() as f32 == y.as_f64().unwrap() as f32
        }
        _ => a == b,
    }
}
fn main() {
    let path = std::env::args_os().nth(1).expect("path to F2 export");
    let log: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(
        log["incomplete"], false,
        "missing commands or offline player"
    );
    let mut g = Game::default();
    let host = log["host"].as_u64().unwrap() as u32;
    g.join(host).unwrap();
    issue(
        &mut g,
        host,
        json!({"op":"configure","mode":"sandbox","map":log["scenario"]["map"]}),
    );
    for p in log["levels"].as_array().unwrap() {
        let id = p["id"].as_u64().unwrap() as u32;
        if id != host {
            g.join(id).unwrap();
        }
        issue(
            &mut g,
            id,
            json!({"op":"select","class":CLASSES[p["class"].as_u64().unwrap() as usize]}),
        );
        issue(&mut g, id, json!({"op":"ready","value":true}));
    }
    issue(&mut g, host, json!({"op":"start"}));
    issue(
        &mut g,
        host,
        json!({"op":"scenario","case":log["scenario"]}),
    );
    for row in log["inputs"].as_array().unwrap() {
        advance(&mut g, row["tick"].as_u64().unwrap());
        issue(
            &mut g,
            row["player"].as_u64().unwrap() as u32,
            row["command"].clone(),
        );
    }
    advance(&mut g, log["tick"].as_u64().unwrap());
    let actual = g.lab_report(host, g.session).unwrap();
    for key in ["events", "levels", "dropped"] {
        if !same(&actual[key], &log[key]) {
            if let (Some(a), Some(b)) = (actual[key].as_array(), log[key].as_array()) {
                eprintln!(
                    "{} vs {}. First difference {:?}",
                    a.len(),
                    b.len(),
                    a.iter().zip(b).find(|(x, y)| !same(x, y))
                );
            }
            panic!("replay mismatch in {key}, tick {}", g.tick);
        }
    }
    println!(
        "PASS {} ticks, {} commands, {} events ({} older events dropped)",
        g.tick,
        log["inputs"].as_array().unwrap().len(),
        log["events"].as_array().unwrap().len(),
        log["dropped"]
    );
}
