//! Independent numeric expectations for Context orbits in a controlled room.
//! Each rank starts a fresh game. The level command validates dependencies
//! and caps, geometry supplies real contacts, damage, and transmitted cues.
use super::*;

fn arena() -> Game {
    let mut g = super::super::tests::room("campus", Mode::Sandbox, 1);
    g.enemies.clear();
    let p = g.players.get_mut(&1).unwrap();
    p.class = Some(2);
    p.spawn([1800., 2050.]);
    p.aura = 180.;
    p.hp = 75.;
    g.tick = 1;
    g
}
fn give(g: &mut Game, id: u32, n: u32) {
    let key = format!("context.wave.{id:03}");
    g.lab_level(1, 1, &key, n, false)
        .unwrap_or_else(|e| panic!("{key}/{n}: {e}"));
}
fn bullet(g: &mut Game, pos: [f32; 2]) {
    g.next += 1;
    g.bullets.push(Bullet {
        flight: Default::default(),
        ignore: None,
        id: g.next,
        owner: 100,
        kind: "hostile",
        expires: 300,
        r: 3.,
        x: pos[0],
        y: pos[1],
        vx: 0.,
        vy: 0.,
    });
}
fn aura(id: u32, n: u32) -> (&'static str, f32, f32) {
    let mut g = arena();
    if matches!(id, 2 | 3 | 31) {
        give(&mut g, 1, 1);
    }
    if matches!(id, 35..=38) {
        give(&mut g, 34, 1);
    }
    if n > 0 {
        give(&mut g, id, n);
    }
    let v = n as f32;
    if matches!(id, 1..=3 | 31 | 32 | 35 | 38) {
        g.spawn("reptiloid", [1860., 2050.]).unwrap();
        g.enemies[0].hp = 8192.;
    }
    if id == 2 {
        let edge = 90. * (1. + 0.25 * v).sqrt() + 19.;
        for dx in [-0.5, 0.5] {
            g.spawn("reptiloid", [1800. + edge + dx, 2050.]).unwrap();
            g.enemies.last_mut().unwrap().hp = 8192.;
        }
    }
    let p = g.players.get_mut(&1).unwrap();
    let mut first = 0;
    for tick in 1..=256 {
        if id == 33 && tick == 24 {
            p.dir = [1., 0.];
        }
        p.pulse(
            &g.map,
            tick,
            false,
            &mut g.enemies,
            &mut g.field,
            &mut g.journal,
        );
        if id == 33 && tick == 23 {
            assert!(g.field.echoes.is_empty());
        }
        if id == 33 && tick == 24 {
            return ("moving_echoes", g.field.echoes.len() as f32, v);
        }
        if tick == 32 && matches!(id, 1..=3 | 31) {
            let damage = 8192. - g.enemies[0].hp;
            let want = match id {
                1 => 16. + 8. * v,
                2 => {
                    let inside = 24. + 1.6 * v;
                    assert!((8192. - g.enemies[1].hp - inside).abs() < 0.01);
                    assert_eq!(8192. - g.enemies[2].hp, 16.);
                    inside
                }
                3 => 24. + 16. * v,
                31 => 24. * (1. + v),
                _ => unreachable!(),
            };
            return ("core_damage", damage, want);
        }
        if id == 32 {
            if tick == 191 {
                assert_eq!(8192. - g.enemies[0].hp, 5. * 16.);
            }
            if tick == 192 {
                return ("pulse_bonus", 8192. - g.enemies[0].hp - 6. * 16., 25. * v);
            }
        }
        if first == 0 && !g.field.rings.is_empty() {
            first = tick;
        }
    }
    match id {
        34 => ("first_ring_tick", first as f32, 256. * v),
        36 => (
            "first_ring_tick",
            first as f32,
            (256. / (1. + 0.2 * v)).ceil(),
        ),
        37 => {
            for tick in 256..=264 {
                p.orbits(tick, &mut g.field, &mut g.enemies, &mut g.journal);
            }
            let train = &g.field.rings[0];
            assert_eq!(train.active.len(), if n == 0 { 1 } else { 2 });
            (
                "ring_count",
                (train.active.len() + train.pending as usize) as f32,
                1. + v,
            )
        }
        35 | 38 => {
            let hp = g.enemies[0].hp;
            for tick in 256..=340 {
                p.orbits(tick, &mut g.field, &mut g.enemies, &mut g.journal);
            }
            assert!(g.field.rings.is_empty());
            (
                "ring_damage",
                hp - g.enemies[0].hp,
                if id == 35 {
                    25. + 5. * v
                } else {
                    25. * (1. + v)
                },
            )
        }
        _ => unreachable!(),
    }
}
fn measure(id: u32, n: u32) -> (&'static str, f32, f32) {
    let mut g = arena();
    let v = n as f32;
    if id < 4 || id > 30 {
        return aura(id, n);
    }
    if matches!(id, 5..=14 | 27..=30) {
        give(&mut g, 4, 1);
    }
    if matches!(id, 16..=27 | 29) {
        give(&mut g, 15, 1);
    }
    if id == 14 {
        give(&mut g, 5, 2);
    }
    if id == 13 || id == 30 {
        give(&mut g, 5, 1);
    }
    if n != 0 {
        give(&mut g, id, n);
    }
    let p = g.players.get_mut(&1).unwrap();
    p.aura = 180.;
    if id == 25 {
        p.overload_until = 2;
    }
    if id == 29 {
        p.boost_until = 2;
    }
    if id == 28 {
        p.aura_state.pressed = 1;
    }
    if id == 10 {
        g.tick = 192;
    }
    if id == 13 || id == 30 {
        g.tick = 32;
    }
    // A real target at the overlap of strip and orb. Additional targets
    // verify the contact boundary through actual damage and enemy bullets.
    let a = TAU * g.tick as f32 / 256.;
    let pt = |d: f32| [1800. + d * a.cos(), 2050. + d * a.sin()];
    let pos = pt(140.4);
    if matches!(id, 7 | 8 | 14 | 16 | 17 | 21 | 24 | 26 | 29) {
        g.spawn("reptiloid", pos).unwrap();
        g.enemies[0].hp = if id == 26 { 1. } else { 8192. };
    }
    if id == 21 {
        g.enemies[0].protection.shield = 500.;
    }
    if matches!(id, 11 | 22) {
        bullet(&mut g, pos);
        bullet(&mut g, pt(-100.));
    }
    g.geometry();
    let shapes = &g.field.shapes;
    let balls = shapes.iter().filter(|s| s.orb).count();
    let bars = shapes.len() - balls;
    let damage = || 8192. - g.enemies[0].hp;
    let check_radius = |r: f32, orb: bool| {
        let s = &shapes[0];
        let anchor = if orb { s.a } else { pt(90.) };
        for offset in [-0.1, 0.1] {
            let d = r + offset;
            assert_eq!(
                s.contains(anchor[0] - d * a.sin(), anchor[1] + d * a.cos(), 0.),
                offset < 0.
            );
        }
        s.r
    };
    let counts = |want: usize| ("shapes", shapes.len() as f32, want as f32);
    let hp = |want: f32| ("damage", damage(), want);
    let count = match id {
        4 | 15 => counts(n as usize),
        5 | 18 => counts(1 + n as usize),
        6 | 19 => counts(1 + 2 * n as usize),
        7 => hp(20. + 4. * v),
        8 => {
            let r = 18. + 3.6 * v;
            assert!((damage() - (20. + 3. * v)).abs() < 0.01);
            ("orb_radius", check_radius(r, true), r)
        }
        9 | 20 => {
            let rate = 1. + if id == 9 { 0.25 * v } else { 0.3 * v };
            let angle = TAU * rate / 256.;
            let range = if id == 9 { 140.4 } else { 180. };
            assert!((shapes[0].b[0] - 1800. - range * angle.cos()).abs() < 0.001);
            assert!((shapes[0].b[1] - 2050. - range * angle.sin()).abs() < 0.001);
            (
                "hit_period_ticks",
                shapes[0].period as f32,
                (32. / rate).ceil(),
            )
        }
        10 | 27 | 28 => ("trains", g.field.rings.len() as f32, v),
        11 | 22 => {
            assert_eq!(g.bullets.last().unwrap().x, pt(-100.)[0]);
            ("surviving_bullets", g.bullets.len() as f32, 2. - v)
        }
        12 | 23 => {
            if n > 0 {
                let mirror = if id == 12 { 93.6 } else { 180. };
                assert!((shapes[1].b[0] - 1800. - mirror * a.cos()).abs() < 0.001);
                assert!((shapes[1].b[1] - 2050. + mirror * a.sin()).abs() < 0.001);
            }
            counts(1 + n as usize)
        }
        13 => ("arcs", g.field.lines.len() as f32, v),
        14 => {
            assert_eq!(balls, if n == 0 { 3 } else { 1 });
            hp(if n == 0 { 20. } else { 160. })
        }
        16 => hp(35. + 7. * v),
        17 => {
            let r = 12. + 3. * v;
            ("strip_half_width", check_radius(r, false), r)
        }
        21 => {
            assert_eq!(damage(), 0.);
            (
                "shield_damage",
                500. - g.enemies[0].protection.shield,
                35. + 17.5 * v,
            )
        }
        24 => hp(35. * (1. + v)),
        25 => counts(1 + n as usize),
        26 => ("healed", g.players[&1].hp - 75., 5. * v),
        29 => hp(55. * (1. + v)),
        30 => {
            assert_eq!(bars, n as usize);
            ("arcs", g.field.lines.len() as f32, 3. * v)
        }
        _ => unreachable!(),
    };
    let packet = serde_json::to_value(g.field.view(0, g.tick)).unwrap();
    assert_eq!(packet["shapes"].as_array().unwrap().len(), shapes.len());
    assert_eq!(
        packet["lines"].as_array().unwrap().len(),
        g.field.lines.len()
    );
    assert_eq!(
        packet["rings"].as_array().unwrap().len(),
        g.field.rings.len()
    );
    count
}
#[test]
fn orbit_card_measurements() {
    let mut report = BTreeMap::new();
    for id in 1..=38 {
        let key = format!("context.wave.{id:03}");
        let mut g = arena();
        let capped = g.catalog.cards[&key].max_level;
        let dependency = !matches!(id, 1 | 4 | 15 | 29 | 32..=34);
        if dependency {
            assert!(g.lab_level(1, 1, &key, 1, false).is_err(), "{key}");
        }
        let levels: &[u32] = if let Some(limit) = capped {
            g.lab_level(1, 1, &key, limit, true).unwrap();
            assert!(g.lab_level(1, 1, &key, limit + 1, true).is_err());
            assert_eq!(g.players[&1].level(&key), limit);
            match limit {
                1 => &[0, 1],
                5 => &[0, 1, 3, 5],
                _ => unreachable!(),
            }
        } else {
            &[0, 1, 7, 1000]
        };
        let mut results = vec![];
        for &n in levels {
            let (metric, actual, expected) = measure(id, n);
            assert!(
                (actual - expected).abs() < 0.01,
                "{key}/{n}: {actual} expected {expected}"
            );
            results.push(json!({"level":n,"metric":metric,"actual":actual,"expected":expected}));
        }
        report.insert(key,json!({"measurements":results,"dependency_rejected":dependency,"above_limit_rejected":capped.is_some()}));
    }
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("orbit-probes.json"),
            serde_json::to_string_pretty(&report).unwrap() + "\n",
        )
        .unwrap();
    }
}

// Negative triggers with the talent equipped. A missed condition must not
// pay out the benefit merely because the card is present in the loadout.
#[test]
fn orbit_conditions_and_pulse_scaling() {
    let mut g = arena();
    for id in [4, 10, 15, 25, 26, 28, 29] {
        give(&mut g, id, 1);
    }
    g.spawn("reptiloid", [1940., 2050.]).unwrap();
    g.enemies[0].hp = 1000.;
    let hp = g.players[&1].hp;
    g.geometry();
    assert_eq!(g.field.shapes.len(), 2);
    assert_eq!(g.enemies[0].hp, 945.);
    assert_eq!(g.players[&1].hp, hp);
    assert!(g.field.rings.is_empty());
    g.tick = 191;
    g.geometry();
    assert!(g.field.rings.is_empty());
    g.tick = 192;
    g.geometry();
    assert_eq!(g.field.rings.len(), 1);
    for level in [0, 1, 7, 1000] {
        let mut g = arena();
        give(&mut g, 32, 1);
        if level > 0 {
            give(&mut g, 35, level);
        }
        g.spawn("reptiloid", [1860., 2050.]).unwrap();
        g.enemies[0].hp = 8192.;
        let p = g.players.get_mut(&1).unwrap();
        for tick in 1..=192 {
            p.pulse(
                &g.map,
                tick,
                false,
                &mut g.enemies,
                &mut g.field,
                &mut g.journal,
            );
        }
        let bonus = 8192. - g.enemies[0].hp - 96.;
        assert!((bonus - 25. - 5. * level as f32).abs() < 0.01);
    }
    let mut g = arena();
    give(&mut g, 33, 1);
    g.spawn("reptiloid", [1800., 2050.]).unwrap();
    let p = g.players.get_mut(&1).unwrap();
    p.dir = [0., 1.];
    p.pulse(
        &g.map,
        12,
        false,
        &mut g.enemies,
        &mut g.field,
        &mut g.journal,
    );
    p.orbits(31, &mut g.field, &mut g.enemies, &mut g.journal);
    assert_eq!(g.enemies[0].hp, 60.);
    p.orbits(32, &mut g.field, &mut g.enemies, &mut g.journal);
    assert_eq!(g.enemies[0].hp, 52.);
}
