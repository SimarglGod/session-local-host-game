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
    observe: impl FnMut(&mut Game, f64),
) -> Value {
    trial(players, enemies, bullets, seconds, true, observe)
}

fn trial(
    players: usize,
    enemies: usize,
    bullets: usize,
    seconds: u32,
    stacked: bool,
    mut observe: impl FnMut(&mut Game, f64),
) -> Value {
    let mut g = room("campus", Mode::Sandbox, players);
    if std::env::var_os("PROFILE_PUSHER").is_some() {
        g.bench_pusher = Some([0; 6]);
    }
    if !stacked {
        let case=serde_json::from_value(json!({"map":"campus","count":0,"wave":20,"difficulty":1,"seed":211,"enemy":"reptiloid"})).unwrap();
        g.experiment(1, case).unwrap();
        // Artificial durable targets keep all eight roles active for 60 s,
        // with real contact, wall, projectile, support and damage processing.
        for p in g.players.values_mut() {
            p.max_hp = 100_000;
        }
        g.objectives[0].max_hp = 100_000.;
    }
    for &id in talents::ACTIVE.iter().filter(|_| stacked) {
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
    let mut packing = Vec::new();
    let mut compression = Vec::new();
    let mut stream = stream::Stream::default();
    stream.front_tables = true;
    stream.binary_front_rows = std::env::var("PROFILE_BINARY_FRONT_ROWS").as_deref() != Ok("0");
    stream.binary_aftershocks = std::env::var("PROFILE_BINARY_AFTERSHOCKS").as_deref() != Ok("0");
    stream.binary_full_shots = std::env::var("PROFILE_BINARY_FULL_SHOTS").as_deref() == Ok("1");
    stream.binary_full_fronts = std::env::var("PROFILE_BINARY_FULL_FRONTS").as_deref() == Ok("1");
    stream.binary_moving = std::env::var("PROFILE_BINARY_MOVING").as_deref() == Ok("1");
    let mut last = None;
    let mut formats = [0u32; 5];
    let mut full_shot_frames = 0u32;
    let mut full_front_frames = 0u32;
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
        g.objectives[0].hp = g.objectives[0].max_hp;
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
            if stacked {
                g.spawn(art, pos).unwrap();
            } else {
                let idx = campaign::roster()
                    .iter()
                    .position(|v| v.key == art)
                    .unwrap();
                g.spawn_profile(idx, pos);
            }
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
            let begin = Instant::now();
            let frame = stream.publish(&g, last.is_some());
            let assembled = Instant::now();
            let packet = frame.wire(last, true);
            packing.push(assembled.duration_since(begin).as_secs_f64() * 1e6);
            compression.push(assembled.elapsed().as_secs_f64() * 1e6);
            assert!(!packet.is_empty());
            let raw = frame.select(last);
            formats[match raw[0] {
                5 => 1,
                6 => 2,
                7 => 3,
                10 => 4,
                _ => 0,
            }] += 1;
            let mut offset = 0;
            if raw[0] == 10 {
                let count = u32::from_le_bytes(raw[1..5].try_into().unwrap()) as usize;
                offset = 5 + 24 * count;
            }
            if raw[offset] == 7 {
                let count =
                    u32::from_le_bytes(raw[offset + 1..offset + 5].try_into().unwrap()) as usize;
                offset += 5 + 16 * count;
            }
            if raw[offset] == 9 {
                let count =
                    u32::from_le_bytes(raw[offset + 1..offset + 5].try_into().unwrap()) as usize;
                offset += 5 + 12 * count;
                full_front_frames += 1;
            }
            full_shot_frames += u32::from(raw[offset] == 8);
            uncompressed_bytes += raw.len();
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
        "wire_formats":formats,"binary_front_rows":stream.binary_front_rows,"binary_aftershocks":stream.binary_aftershocks,
        "binary_full_shots":stream.binary_full_shots,"full_shot_frames":full_shot_frames,"binary_moving":stream.binary_moving,
        "binary_full_fronts":stream.binary_full_fronts,"full_front_frames":full_front_frames,
        "uncompressed_bytes_s":uncompressed_bytes/seconds as usize,"bytes_per_second_per_client":bytes/seconds as usize,
        "serialize_us":stats(packing),"compression_us":stats(compression),"step_us":stats(sim),"tick_us":stats(full),"packet_us":stats(encoding)})
}

#[test]
#[ignore = "three 60s repeats of the A-D density matrix"]
fn pressure_matrix() {
    assert!(!cfg!(debug_assertions));
    let mut rows = vec![];
    let cases = [
        (1, 100, 500),
        (4, 300, 2000),
        (8, 500, 5000),
        (8, 1000, 10000),
    ];
    // Select one full-duration cell while investigating a specific bottleneck.
    // The default still runs all 12 one-minute measurements.
    let selected = std::env::var("SESSION_PRESSURE_CASE").ok().map(|value| {
        let parts: Vec<_> = value
            .split('/')
            .map(|s| s.parse::<usize>().unwrap())
            .collect();
        let [n, e, b]: [usize; 3] = parts.try_into().expect("expected players/enemies/bullets");
        let case = (n, e, b);
        assert!(cases.contains(&case), "unknown pressure cell");
        case
    });
    for (n, e, b) in cases
        .into_iter()
        .filter(|case| selected.is_none_or(|pick| pick == *case))
    {
        trial(n, e, b, 2, false, |_, _| {});
        for _ in 0..3 {
            let row = trial(n, e, b, 60, false, |_, _| {});
            println!("{n}/{e}/{b}: p95 {} us", row["tick_us"]["p95"]);
            rows.push(row);
        }
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            let path = std::path::PathBuf::from(dir).join("pressure.json");
            std::fs::write(path,serde_json::to_string_pretty(&json!({"seed":211,"hz":HZ,"warmup_seconds":2,"wave":20,"talents":[],"durable_targets":true,"runs":rows})).unwrap()+"\n").unwrap();
        }
    }
}

/// New density requested by the five-player beta; durable synthetic targets,
/// real update / contact / abilities / transport, not a physical LAN or FPS test.
#[test]
#[ignore = "explicit 2500/3500 enemy release profiling"]
fn beta4_thousands_active() {
    assert!(!cfg!(debug_assertions));
    let mut rows = vec![];
    for enemies in [2500, 3500] {
        let row = trial(8, enemies, 5000, 15, false, |_, _| {});
        println!(
            "{enemies} active: p95 {} us / {} B/s",
            row["tick_us"]["p95"], row["bytes_per_second_per_client"]
        );
        rows.push(row);
    }
    if let Some(path) = std::env::var_os("SESSION_BETA4_PRESSURE_REPORT") {
        std::fs::write(
            path,
            serde_json::to_string_pretty(&json!({"seed":211,"hz":HZ,"runs":rows})).unwrap() + "\n",
        )
        .unwrap();
    }
}

#[test]
#[ignore = "explicit release profiling only"]
fn engine_series() {
    assert!(!cfg!(debug_assertions));
    let mut rows = vec![];
    let selected = std::env::var("SESSION_ENGINE_PLAYERS").ok().map(|count| {
        let n = count.parse::<usize>().unwrap();
        assert!([1, 4, 8].contains(&n), "expected engine profile 1, 4 or 8");
        n
    });
    let cases = [(1, 100, 500), (4, 300, 2000), (8, 500, 5000)];
    let cases = cases
        .into_iter()
        .filter(|(n, _, _)| selected.is_none_or(|pick| *n == pick));
    let expected = 3 * cases.clone().count();
    let output = std::env::var_os("SESSION_ENGINE_REPORT");
    for (n, e, b) in cases {
        run(n, e, b, 2);
        for _ in 0..3 {
            let row = run(n, e, b, 60);
            println!("{n} players, p95 {} us", row["tick_us"]["p95"]);
            rows.push(row);
            if let Some(path) = &output {
                let report = json!({"talents":talents::ACTIVE,"seed":211,"hz":HZ,
                    "snapshot_profiles":[32,20,16],"warmup_seconds_per_profile":2,
                    "expected_runs":expected,"complete":rows.len()==expected,"runs":rows});
                std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n")
                    .unwrap();
            }
        }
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
#[ignore = "release stage timings and event order"]
fn profile_stages() {
    assert!(!cfg!(debug_assertions));
    let mut stages: [Vec<f64>; 8] = Default::default();
    let mut points = vec![];
    let mut front_runs = vec![];
    let mut pusher_stages: [Vec<f64>; 6] = Default::default();
    let seconds = std::env::var("PROFILE_SECONDS").map_or(16, |v| v.parse().unwrap());
    let mut digest = 0u64;
    let mut front_cache = [0u64; 2];
    let report = run_observed(8, 500, 5000, seconds, |g, us| {
        front_cache = g.players[&7].physics.front_cache_counts;
        let mut sum = 0.;
        for (i, t) in stages.iter_mut().enumerate().take(7) {
            let v = g.stage_times[i] as f64 / 1000.;
            t.push(v);
            sum += v;
        }
        stages[7].push((us - sum).max(0.));
        if let Some(times) = g.bench_pusher {
            for (bucket, ns) in pusher_stages.iter_mut().zip(times) {
                bucket.push(ns as f64 / 1000.);
            }
        }
        // Compare every newly recorded event, in order, independently of timing.
        for e in g
            .journal
            .events
            .iter()
            .rev()
            .take_while(|e| e.tick == g.tick)
        {
            for word in [
                e.actor,
                e.target,
                e.amount.to_bits(),
                e.x.to_bits(),
                e.y.to_bits(),
                e.tick,
            ] {
                digest = digest.rotate_left(9).wrapping_mul(65599) ^ word as u64;
            }
        }
        if g.tick % HZ == 0 {
            if g.bench_pusher.is_some() {
                let (mut delayed, mut groups, mut max_group, mut streak) = (0, 0, 0, 0);
                for front in &g.field.fronts {
                    if front.start > g.tick {
                        if streak == 0 {
                            groups += 1;
                        }
                        delayed += 1;
                        streak += 1;
                        max_group = max_group.max(streak);
                    } else {
                        streak = 0;
                    }
                }
                front_runs.push(
                    json!({"tick":g.tick,"records":g.field.fronts.len(),"delayed":delayed,
                                       "delayed_groups":groups,"longest_delayed_group":max_group}),
                );
            }
            points.push(json!({"tick":g.tick,"events":g.journal.seq,"digest":digest,"bullets":g.bullets.len(),"fronts":g.field.front_count(),"hp":g.enemies.iter().map(|e|e.hp).sum::<f32>(),"ammo":g.players[&1].ammo}));
        }
    });
    let names = [
        "spatial",
        "abilities_and_automation",
        "squad",
        "compiler",
        "patcher",
        "pusher",
        "projectiles",
        "other",
    ];
    let times: BTreeMap<_, _> = names.into_iter().zip(stages.map(stats)).collect();
    let names = [
        "setup_and_pull",
        "fronts",
        "aftershocks",
        "impulses",
        "marks",
        "rifts_and_cleanup",
    ];
    let pusher: BTreeMap<_, _> = names
        .into_iter()
        .zip(pusher_stages)
        .filter(|(_, times)| !times.is_empty())
        .map(|(name, times)| (name, stats(times)))
        .collect();
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        let path = std::path::PathBuf::from(dir).join("stages.json");
        std::fs::write(
            path,
            serde_json::to_string_pretty(
                &json!({"seed":211,"report":report,"stages_us":times,"points":points,"pusher_stages_us":pusher,"front_runs":front_runs,"front_cache":front_cache}),
            )
            .unwrap()
                + "\n",
        )
        .unwrap();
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
