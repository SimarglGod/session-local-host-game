//! Explicit, offline, release-only profiling. Never adjust live limits to match these counts.
use super::*;
use rand::Rng;
use std::time::Instant;

fn stats(mut us: Vec<f64>) -> Value {
    us.sort_by(f64::total_cmp);
    let at = |p: usize| us[(p * us.len()).div_ceil(100) - 1];
    json!({"mean":us.iter().sum::<f64>()/us.len() as f64,"p50":at(50),"p95":at(95),"p99":at(99),"max":us.last(),
        "over_budget":us.iter().filter(|&&t|t>1e6/HZ as f64).count()})
}

fn run(players: usize, enemies: usize, bullets: usize, seconds: u32) -> Value {
    run_observed(players, enemies, bullets, seconds, |_, _| {})
}

fn run_observed(
    players: usize,
    enemies: usize,
    bullets: usize,
    seconds: u32,
    mut observe: impl FnMut(&mut Game, f64),
) -> Value {
    let mut g = room("campus", Mode::Sandbox, players);
    for &id in talents::ACTIVE {
        let c = &g.catalog.cards[id];
        let player = CLASSES.iter().position(|k| *k == c.scope).unwrap() + 1;
        if player <= players {
            for _ in 0..c.max_level.unwrap_or(1) {
                g.grant(1, player as u32, id.into()).unwrap();
            }
        }
    }
    let mut rng = StdRng::seed_from_u64(211);
    let mut sim = Vec::new();
    let (mut fronts, mut shocks, mut echoes, mut shots) = (0, 0, 0, 0);
    let mut full = Vec::new();
    let mut encoding = Vec::new();
    let mut stream = stream::Stream::default();
    stream.front_tables = true;
    let mut last = None;
    let mut uncompressed_bytes = 0usize;
    let mut bytes = 0usize;
    let [cx, cy] = g.center();
    let wall = Instant::now();
    for tick in 1..=HZ * seconds {
        // Replenishment and bot inputs are external to the measured tick.
        for p in g.players.values_mut() {
            p.hp = p.max_hp as f32;
            p.fire = true;
            p.last_input = tick - 1;
            p.secondary = tick % HZ == 1;
            p.control.aim = tick as f32 * 0.02;
            if p.class != Some(4) {
                p.angle = p.control.aim;
            }
            p.control.cursor = 140.;
            p.control.press = tick % HZ == 1;
            p.shift = tick % (5 * HZ) == 0;
        }
        g.objectives[0].hp = DEV_MAX;
        while g.enemies.len() < enemies {
            let [x, y] = g.map.esp[rng.random_range(0..g.map.esp.len())];
            let art = if rng.random_ratio(1, 8) {
                "ufo"
            } else {
                "reptiloid"
            };
            let pos = if rng.random_bool(0.5) {
                [x, y]
            } else {
                [cx + rng.random_range(-310.0..310.0), cy - 170.]
            };
            g.spawn(art, pos).unwrap();
        }
        while g.bullets.len() < bullets {
            let angle = rng.random_range(0.0..std::f32::consts::TAU);
            let hostile = rng.random_bool(0.4);
            let speed = if hostile { 210. } else { 760. };
            g.next += 1;
            g.bullets.push(Bullet {
                flight: Default::default(),
                ignore: None,
                id: g.next,
                owner: if hostile { g.enemies[0].id } else { 1 },
                kind: if hostile { "hostile" } else { "bullet" },
                expires: tick + HZ * 4,
                r: if hostile { 6. } else { 3. },
                x: cx + rng.random_range(-280.0..280.0),
                y: cy + rng.random_range(-200.0..150.0),
                vx: angle.cos() * speed,
                vy: angle.sin() * speed,
            });
        }
        let start = Instant::now();
        g.step();
        let logic = start.elapsed().as_secs_f64() * 1e6;
        observe(&mut g, logic);
        if g.snapshot_due() {
            let frame = stream.publish(&g, last.is_some());
            let packet = frame.wire(last, true);
            assert!(!packet.is_empty());
            uncompressed_bytes += frame.select(last).len();
            last = Some(frame.id);
            bytes += std::hint::black_box(packet).len();
            encoding.push(start.elapsed().as_secs_f64() * 1e6 - logic);
        }
        fronts = fronts.max(g.field.front_count());
        shocks = shocks.max(g.field.aftershocks.len());
        echoes = echoes.max(g.field.echoes.len());
        shots = shots.max(g.bullets.len());
        full.push(start.elapsed().as_secs_f64() * 1e6);
        sim.push(logic);
        assert_eq!(g.phase, "practice");
    }
    let elapsed = wall.elapsed().as_secs_f64();
    assert!(g.journal.seq > 0);
    json!({"players":players,"enemy_floor":enemies,"bullet_floor":bullets,"seconds_simulated":seconds,
        "peaks":{"fronts":fronts,"aftershocks":shocks,"echoes":echoes,"bullets":shots},
        "elapsed_s":elapsed,"frames":encoding.len(),"ticks_s":g.tick as f64/elapsed,"events":g.journal.seq,
        "uncompressed_bytes_s":uncompressed_bytes/seconds as usize,"bytes_per_second_per_client":bytes/seconds as usize,
        "step_us":stats(sim),"tick_us":stats(full),"packet_us":stats(encoding)})
}

#[test]
#[ignore = "explicit release profiling only"]
fn engine_series() {
    assert!(!cfg!(debug_assertions));
    let mut rows = vec![];
    for (n, e, b) in [(1, 100, 500), (4, 300, 2000), (8, 500, 5000)] {
        run(n, e, b, 2);
        for _ in 0..3 {
            let row = run(n, e, b, 60);
            println!("{n} players, p95 {} us", row["tick_us"]["p95"]);
            rows.push(row);
        }
    }
    let report = json!({"talents":talents::ACTIVE,"seed":211,"hz":HZ,"snapshot_profiles":[32,20,16],"warmup_seconds_per_profile":2,"runs":rows});
    if let Some(path) = std::env::var_os("SESSION_ENGINE_REPORT") {
        std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n").unwrap();
    }
}

#[test]
#[ignore = "short release smoke before the longer series"]
fn stacked_smoke() {
    assert!(!cfg!(debug_assertions));
    let mut rows = vec![];
    for (n, e, b) in [(1, 100, 500), (4, 300, 2000), (8, 500, 5000)] {
        let row = run(n, e, b, 3);
        println!("{n} players, {} ticks/s", row["ticks_s"]);
        rows.push(row);
    }
    if let Some(path) = std::env::var_os("SESSION_SMOKE_REPORT") {
        std::fs::write(
            path,
            serde_json::to_string_pretty(
                &json!({"hz":HZ,"snapshot_profiles":[32,20,16],"seed":211,"runs":rows}),
            )
            .unwrap()
                + "\n",
        )
        .unwrap();
    }
}

/// Reproducible snapshot comparison for recursive prisms. The only omitted
/// entries are additional copies of a visible beam occupying the same pixels.
/// Use this same file on both commits. Do not use the traced run for packet timing.
#[test]
#[ignore = "optional optical replay, 64 full frames"]
fn prism_replay() {
    use std::io::Write;
    assert!(!cfg!(debug_assertions));
    let mut output = std::env::var_os("SESSION_PRISM_TRACE")
        .map(|path| std::io::BufWriter::new(std::fs::File::create(path).unwrap()));
    let mut frames = 0;
    run_observed(8, 500, 5000, 1, |g, us| {
        let mut seen = std::collections::BTreeSet::new();
        let raw = g.field.lines.len();
        g.field.lines.retain(|l| {
            !matches!(l.kind, "beam" | "aim" | "overdrive" | "thermal")
                || seen.insert((
                    l.kind,
                    l.start.map(f32::to_bits),
                    l.end.map(f32::to_bits),
                    l.width.to_bits(),
                ))
        });
        if raw > 3000 || us > 30000. {
            println!(
                "tick {} logic {us:.1} us, {raw} lines, {} distinct, {} reflected",
                g.tick,
                g.field.lines.len(),
                g.players[&5].optics.reflected.len()
            );
        }
        if let Some(writer) = output.as_mut() {
            serde_json::to_writer(&mut *writer, &g.snapshot()).unwrap();
            writeln!(writer).unwrap();
        }
        frames += 1;
    });
    assert_eq!(frames, 64);
    if let Some(writer) = output.as_mut() {
        writer.flush().unwrap();
    }
}

#[test]
#[ignore = "profile distributions by owner and kind"]
fn projectile_census() {
    let mut rows = vec![];
    let report = run_observed(8, 500, 5000, 3, |g, us| {
        if g.tick % 32 == 0 {
            let mut group = BTreeMap::new();
            for b in &g.bullets {
                *group
                    .entry((b.kind, b.owner, b.flight.generation))
                    .or_insert(0u32) += 1;
            }
            let mut groups = group.into_iter().collect::<Vec<_>>();
            groups.sort_by_key(|v| std::cmp::Reverse(v.1));
            groups.truncate(6);
            let rates = g.players.values().map(|p| p.rate()).collect::<Vec<_>>();
            println!("{} {:.0}us {:?} {:?}", g.tick, us, groups, rates);
            rows.push(json!({"tick":g.tick,"time_us":us,"kinds":groups,"rate":rates}));
        }
    });
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("projectiles.json"),
            serde_json::to_string_pretty(&json!({"frames":rows,"run":report})).unwrap() + "\n",
        )
        .unwrap();
    }
}
