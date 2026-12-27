use super::*;
mod autocomplete;
mod shop;
mod spammer;
fn case(key: &str) -> Command {
    serde_json::from_value(json!({"op":"scenario","case":{"map":"campus","count":1,"wave":1,"difficulty":1,"enemy":key,"trace":true,"seed":211}})).unwrap()
}
fn lab(key: &str) -> Game {
    let mut g = room("campus", Mode::Sandbox, 1);
    g.command(1, g.session, case(key)).unwrap();
    g
}
fn spawn_named(g: &mut Game, key: &str, pos: [f32; 2]) -> u32 {
    let i = campaign::roster()
        .iter()
        .position(|t| t.key == key)
        .unwrap();
    g.spawn_profile(i, pos);
    g.enemies.last().unwrap().id
}

#[test]
fn technical_assignment_attaches_two_to_a_real_objective_then_reworks_without_damage() {
    let mut g = lab("techz");
    g.map.rects.clear();
    for (i, o) in g.objectives.iter_mut().enumerate() {
        o.hp = if i == 0 { 1000. } else { 0. };
        o.max_hp = 1000.;
        o.x = 1800.;
        o.y = 2050.;
        o.r = 40.;
        o.armor = 0.;
        o.reduction = 0.;
        o.protection = Default::default();
    }
    let at = [1856., 2050.];
    g.enemies[0].x = at[0];
    g.enemies[0].y = at[1];
    let ids = [
        g.enemies[0].id,
        spawn_named(&mut g, "techz", at),
        spawn_named(&mut g, "techz", at),
    ];
    g.players.get_mut(&1).unwrap().spawn([2200., 2050.]);
    let dev = g.objectives[0].id;
    let scale = g.intensity();
    let cd = (1.4 * HZ as f32).ceil() as u32;
    let dev_cd = (1.2 * HZ as f32).ceil() as u32;
    let detach = 1 + 4 * cd;
    let mut shots = [0u32; 3];
    for t in 1..=detach {
        g.tick = t;
        g.bullets.clear();
        g.field.lines.clear();
        g.act_mobs();
        let links: Vec<_> = g
            .field
            .lines
            .iter()
            .filter(|l| l.kind == "techz_attached")
            .collect();
        if t < detach {
            assert_eq!(links.len(), 2);
            assert!(links.iter().all(|l| l.end == [1800., 2050.]));
            assert!(g.enemies[..2].iter().all(|e| [e.x, e.y] == at));
        } else {
            assert_eq!(links.len(), 1);
            assert_eq!(links[0].source, Some(ids[2]));
        }
        let expected = 1000. - ((t - 1) / dev_cd).min(4) as f32 * 2. * 14. * scale;
        assert!((g.objectives[0].hp - expected).abs() < 0.002, "tick {t}");
        for b in &g.bullets {
            let i = ids.iter().position(|&id| id == b.owner).unwrap();
            shots[i] += 1;
            assert!((b.flight.power - 9.8).abs() < 0.001);
            assert!((b.vx.hypot(b.vy) - 230.).abs() < 0.001);
            assert_eq!(b.expires, t + (2.6 * HZ as f32).ceil() as u32);
        }
    }
    assert_eq!(shots, [3, 3, 0]);
    g.enemies[2].hp = 0.;
    let hp = g.objectives[0].hp;
    g.tick = detach + 1;
    g.field.lines.clear();
    g.act_mobs();
    assert!((g.enemies[0].x - at[0] - g.enemies[0].speed * 0.7 / HZ as f32).abs() < 0.001);
    for t in [detach + 4 * HZ - 1, detach + 4 * HZ] {
        for e in &mut g.enemies[..2] {
            e.x = at[0];
            e.y = at[1];
        }
        g.tick = t;
        g.field.lines.clear();
        g.act_mobs();
        let links = g
            .field
            .lines
            .iter()
            .filter(|l| l.kind == "techz_attached")
            .count();
        assert_eq!(links, if t == detach + 4 * HZ { 2 } else { 0 });
        assert_eq!(g.objectives.iter().find(|o| o.id == dev).unwrap().hp, hp);
    }
}

#[test]
fn singularity_pulls_actual_movement_then_detonates_and_death_cancels_the_field() {
    fn scene(blocked: bool, evade: bool, killed: bool) {
        let mut g = lab("singularity");
        g.map.rects.clear();
        let center = [1800., 2050.];
        g.enemies[0].x = center[0];
        g.enemies[0].y = center[1];
        g.enemies[0].speed = 0.;
        g.enemies[0].hp = 1000.;
        g.enemies[0].max_hp = 1000.;
        let id = g.enemies[0].id;
        let p = g.players.get_mut(&1).unwrap();
        p.spawn([2000., 2050.]);
        p.hp = 1000.;
        p.max_hp = 1000;
        g.scenario.as_mut().unwrap().attack = Some(1);
        let cast = if blocked { 21 } else { 1 };
        if blocked {
            let c = g.map.cell;
            g.map.rects.push([1890. / c, 1950. / c, 20. / c, 200. / c]);
            while g.tick < cast - 1 {
                g.step();
                assert!(g.field.lines.iter().all(|l| l.kind != "singularity_pull"));
                assert!(g.threats.is_empty());
            }
            assert_eq!(g.players[&1].x, 2000.);
            g.map.rects.clear();
        }
        while g.tick < cast + HZ {
            g.step();
        }
        assert!(
            g.field
                .lines
                .iter()
                .any(|l| l.kind == "singularity_pull" && l.source == Some(id))
        );
        assert!(g.players[&1].x < 1970.);
        assert!(g.players[&1].enemy_drift[0] < 0.);
        assert_eq!([g.enemies[0].x, g.enemies[0].y], center);
        if killed {
            let drift = g.players[&1].enemy_drift[0].abs();
            let hp = g.players[&1].hp;
            g.enemies[0].hp = 0.;
            for _ in 0..2 * HZ {
                g.step();
            }
            assert!(g.players[&1].enemy_drift[0].abs() < drift);
            assert!(g.players[&1].hp >= hp);
            assert!(g.threats.iter().all(|t| t.source != id));
            return;
        }
        let armed = cast + (1.4 * HZ as f32).ceil() as u32;
        let boom = armed + (0.85 * HZ as f32).ceil() as u32;
        while g.tick < armed {
            g.step();
        }
        let t = g.threats.iter().find(|t| t.source == id).unwrap();
        assert_eq!(
            (t.x, t.y, t.r, t.active),
            (center[0], center[1], 150., boom)
        );
        assert!(!t.hits_objectives);
        while g.tick < boom - 1 {
            g.step();
        }
        let p = g.players.get_mut(&1).unwrap();
        p.x = center[0] + if evade { 250. } else { 65. };
        p.y = center[1];
        p.enemy_drift = [0.; 2];
        let before = p.hp;
        let armor = p.armor();
        let hp = g.enemies[0].hp;
        let objective: Vec<_> = g.objectives.iter().map(|o| o.hp).collect();
        let scale = g.intensity();
        g.step();
        let lost = before - g.players[&1].hp;
        let expected = if evade {
            0.
        } else {
            24. * scale * 100. / (100. + armor)
        };
        assert!(
            (lost - expected).abs() < 0.002,
            "lost {lost}, expected {expected}"
        );
        assert!((hp - g.enemies[0].hp - 10.5).abs() < 0.001);
        assert!(g.objectives.iter().map(|o| o.hp).eq(objective));
        assert!(g.field.lines.iter().any(|l| l.kind == "singularity_boom"));
    }
    scene(false, false, false);
    scene(true, true, false);
    scene(false, false, true);
}

#[test]
fn recursion_has_separate_shot_and_child_clocks_shared_cap_and_two_projectile_generations() {
    let mut g = lab("recursion");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.enemies[0].speed = 0.;
    g.players.get_mut(&1).unwrap().spawn([2350., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(1);
    let source = g.enemies[0].id;
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 1);
    assert_eq!(g.bullets.len(), 1);
    assert!((g.bullets[0].flight.power - 7.2).abs() < 0.001);
    let gap = (0.7 * HZ as f32).ceil() as u32;
    for t in 2..=1 + 2 * gap {
        g.tick = t;
        g.projectiles();
        let count = if t < 1 + gap {
            1
        } else if t < 1 + 2 * gap {
            3
        } else {
            7
        };
        assert_eq!(g.bullets.len(), count, "tick {t}");
    }
    for generation in 0..=2 {
        let shots: Vec<_> = g
            .bullets
            .iter()
            .filter(|b| b.flight.generation == generation)
            .collect();
        assert_eq!(shots.len(), 1 << generation);
        for b in shots {
            assert_eq!(b.owner, source);
            assert!((b.vx.hypot(b.vy) - 220. * 0.85_f32.powi(generation as i32)).abs() < 0.001);
            assert!((b.flight.power - 7.2 * 0.62_f32.powi(generation as i32)).abs() < 0.001);
        }
    }
    g.bullets.clear();
    g.scenario.as_mut().unwrap().attack = None;
    let shot_at = 1 + (2.6 * HZ as f32).ceil() as u32;
    g.tick = shot_at - 1;
    g.act_mobs();
    assert!(g.bullets.is_empty());
    g.tick = shot_at;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 1);
    let child_at = 1 + (4.5 * 0.7 * HZ as f32).ceil() as u32;
    g.tick = child_at - 1;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 1);
    g.tick = child_at;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 2);
    let child = &g.enemies[1];
    assert_eq!(child.art, "recursion2");
    assert!((child.r - 10. * 0.68).abs() < 0.001);
    assert!((child.max_hp - g.mob_hp(22.) * 0.55).abs() < 0.001);

    let mut g = lab("recursion");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    for dx in [10., 20., 30., 40.] {
        spawn_named(&mut g, "recursion", [1800. + dx, 2050.]);
    }
    for e in &mut g.enemies {
        e.speed = 0.;
    }
    g.players.get_mut(&1).unwrap().spawn([2350., 2050.]);
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 5);
    g.tick = child_at;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 6);
    assert_eq!(
        g.enemies.iter().filter(|e| e.art == "recursion2").count(),
        1
    );
}

#[test]
fn scheduler_selects_only_two_recipients_changes_real_volley_power_and_releases_on_death() {
    let mut g = lab("scheduler");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.enemies[0].speed = 0.;
    for dx in [10., 20., 30., 40.] {
        spawn_named(&mut g, "nudp", [1800. + dx, 2060.]);
    }
    g.players.get_mut(&1).unwrap().spawn([2250., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(1);
    g.tick = 1;
    g.act_mobs();
    let source = g.enemies[0].id;
    let mut chosen = Vec::new();
    for l in &g.field.lines {
        if l.kind == "scheduler_link" {
            assert_eq!(l.source, Some(source));
            let e = g.enemies.iter().find(|e| [e.x, e.y] == l.end).unwrap();
            chosen.push(e.id);
        }
    }
    assert_eq!(chosen.len(), 2);
    assert_ne!(chosen[0], chosen[1]);
    let before: Vec<_> = g.enemies[1..].iter().map(|e| [e.x, e.y]).collect();
    g.bullets.clear();
    g.scenario.as_mut().unwrap().attack = None;
    g.tick = 2;
    g.act_mobs();
    for (e, pos) in g.enemies[1..].iter().zip(before) {
        let stride = (e.x - pos[0]).hypot(e.y - pos[1]);
        let expected = e.speed * 0.6 * if chosen.contains(&e.id) { 1.25 } else { 1. } / HZ as f32;
        assert!((stride - expected).abs() < 0.001);
    }
    let period = (2.2 * HZ as f32).ceil() as u32;
    g.tick = 1 + period;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 20);
    for b in &g.bullets {
        let expected = 4.5 * if chosen.contains(&b.owner) { 1.35 } else { 1. };
        assert!((b.flight.power - expected).abs() < 0.001);
    }
    g.enemies[0].hp = 0.;
    g.split_mobs();
    assert!(g.field.lines.iter().all(|l| l.kind != "scheduler_link"));
    g.bullets.clear();
    g.tick = 1 + 2 * period;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 20);
    assert!(
        g.bullets
            .iter()
            .all(|b| (b.flight.power - 4.5).abs() < 0.001)
    );
}

#[test]
fn function_follows_a_two_frequency_curve_and_fires_three_real_rounds() {
    let mut g = lab("function");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    let target = [2050., 2050.];
    g.players.get_mut(&1).unwrap().spawn(target);
    g.scenario.as_mut().unwrap().attack = Some(1);
    let source = g.enemies[0].id;
    let speed = g.enemies[0].speed;
    for t in 1..=64 {
        let start = [g.enemies[0].x, g.enemies[0].y];
        let phase = t as f32 / HZ as f32;
        let delta = [
            target[0] + phase.sin() * 230. - start[0],
            target[1] + (phase * 2. + 1.1).sin() * 150. - start[1],
        ];
        let distance = delta[0].hypot(delta[1]);
        g.tick = t;
        g.act_mobs();
        let stride = (speed / HZ as f32).min(distance);
        assert!((g.enemies[0].x - start[0] - stride * delta[0] / distance).abs() < 0.001);
        assert!((g.enemies[0].y - start[1] - stride * delta[1] / distance).abs() < 0.001);
        if t == 1 {
            assert_eq!(g.bullets.len(), 3);
            for b in &g.bullets {
                assert_eq!(b.owner, source);
                assert!((b.flight.power - 6.6).abs() < 0.001);
                assert!((b.vx.hypot(b.vy) - 250.).abs() < 0.001);
                assert_eq!(b.expires, 1 + (2.8 * HZ as f32).ceil() as u32);
            }
        } else {
            assert!(g.bullets.is_empty());
        }
        g.bullets.clear();
    }
}

#[test]
fn distribution_uses_seeded_distinct_zones_and_real_radial_rounds() {
    fn scene(blocked: bool) -> (Vec<[f32; 5]>, Vec<[f32; 3]>) {
        let mut g = lab("distribution");
        g.map.rects.clear();
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.enemies[0].speed = 0.;
        g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
        g.scenario.as_mut().unwrap().attack = Some(1);
        let cell = g.map.cell;
        if blocked {
            g.map
                .rects
                .push([1980. / cell, 1950. / cell, 20. / cell, 200. / cell]);
            g.tick = 1;
            g.act_mobs();
            assert!(g.threats.is_empty());
            assert!(g.bullets.is_empty());
            g.map.rects.clear();
        }
        g.tick = 2;
        g.act_mobs();
        assert_eq!(g.threats.len(), 4);
        assert_eq!(g.bullets.len(), 3);
        let zones: Vec<_> = g
            .threats
            .iter()
            .map(|z| {
                assert!(!z.hits_objectives);
                assert!((55.0..125.0).contains(&z.r));
                assert!((6.5..12.35).contains(&z.damage));
                assert!((55..=122).contains(&(z.active - 2)));
                [z.x, z.y, z.r, (z.active - 2) as f32, z.damage]
            })
            .collect();
        let bullets: Vec<_> = g
            .bullets
            .iter()
            .map(|b| {
                assert!((180.0..300.0).contains(&b.vx.hypot(b.vy)));
                assert!((b.flight.power - 5.85).abs() < 0.001);
                [b.vx, b.vy, b.flight.power]
            })
            .collect();
        assert!(zones.windows(2).all(|a| a[0][2] != a[1][2]));
        assert!(zones.iter().any(|z| z[3] != zones[0][3]));
        assert!(bullets.windows(2).all(|a| a[0] != a[1]));
        let first = g.threats.iter().min_by_key(|z| z.active).unwrap();
        let active = first.active;
        let pos = [first.x, first.y];
        g.bullets.clear();
        g.scenario.as_mut().unwrap().stationary = true;
        let p = g.players.get_mut(&1).unwrap();
        p.spawn(pos);
        p.protection.immune_until = 0;
        let before = p.hp;
        while g.tick < active {
            g.step();
        }
        assert!(g.players[&1].hp < before);
        (zones, bullets)
    }
    assert_eq!(scene(false), scene(true));
}

#[test]
fn memory_leak_grows_and_leaves_six_real_puddles_then_keeps_bounded_growth() {
    let mut g = lab("memleak");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2200., 2050.]);
    let initial = (g.enemies[0].r, g.enemies[0].max_hp, g.enemies[0].speed);
    g.tick = 1;
    g.act_mobs();
    assert!(g.threats.is_empty());
    g.tick = 1 + 3 * HZ / 2 - 1;
    g.act_mobs();
    assert!(g.threats.is_empty());
    for k in 0..15 {
        g.tick = 1 + 3 * HZ / 2 + k * 3 * HZ;
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.act_mobs();
        let e = &g.enemies[0];
        let radius = (initial.0 + 1.5 * (k + 1) as f32).min(34.);
        assert!((e.r - radius).abs() < 0.001);
        assert!(e.max_hp <= initial.1 * 2.5);
        assert!((e.speed - (initial.2 + 3.5 * (k + 1) as f32).min(118.)).abs() < 0.001);
        assert_eq!(g.threats.len(), (k + 1).min(6) as usize);
        if k < 6 {
            let z = g.threats.last().unwrap();
            assert_eq!(z.r, e.r + 24.);
            assert_eq!(z.active, g.tick + (0.95 * HZ as f32).ceil() as u32);
            assert!((z.damage - (12. + 1.4 * (k + 1) as f32) * 0.7).abs() < 0.001);
            assert!(!z.hits_objectives);
        }
    }
    let mut g = lab("memleak");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2200., 2050.]);
    g.tick = 1;
    g.act_mobs();
    g.tick += 3 * HZ / 2;
    g.act_mobs();
    let z = g.threats.first().unwrap();
    let active = z.active;
    let pos = [z.x, z.y];
    g.scenario.as_mut().unwrap().stationary = true;
    let p = g.players.get_mut(&1).unwrap();
    p.spawn(pos);
    p.protection.immune_until = 0;
    let before = p.hp;
    while g.tick < active {
        g.step();
    }
    assert!(g.players[&1].hp < before);
}

#[test]
fn amplifier_changes_actual_stride_volley_power_and_cadence_then_releases() {
    fn scene(buffed: bool) -> (f32, Vec<u32>, f32, f32) {
        let mut g = lab("amplifier");
        g.map.rects.clear();
        g.enemies[0].x = if buffed { 1800. } else { 1100. };
        g.enemies[0].y = 2050.;
        g.enemies[0].speed = 0.;
        let runner = spawn_named(&mut g, "reptiloid", [1950., 2050.]);
        let shooter = spawn_named(&mut g, "nudp", [1950., 2200.]);
        g.enemies[2].speed = 0.;
        g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
        g.scenario.as_mut().unwrap().attack = Some(1);
        g.tick = 1;
        g.act_mobs();
        let pos = [g.enemies[1].x, g.enemies[1].y];
        g.tick = 2;
        g.act_mobs();
        let stride = (g.enemies[1].x - pos[0]).hypot(g.enemies[1].y - pos[1]);
        g.enemies[1].speed = 0.;
        g.scenario.as_mut().unwrap().attack = None;
        let mut times = Vec::new();
        let mut shot = 0.;
        let mut after = 0.;
        for t in 3..=10 * HZ {
            g.bullets.clear();
            g.tick = t;
            g.act_mobs();
            if let Some(power) = g
                .bullets
                .iter()
                .find(|b| b.owner == shooter)
                .map(|b| b.flight.power)
            {
                times.push(t);
                if times.len() == 1 {
                    shot = power;
                }
                if times.len() == 2 {
                    g.enemies[0].hp = 0.;
                    g.split_mobs();
                    assert!(
                        g.field
                            .lines
                            .iter()
                            .all(|l| !matches!(l.kind, "dsp_amplifier" | "dsp_amplifier_link"))
                    );
                }
                if times.len() == 4 {
                    after = power;
                    break;
                }
            }
        }
        assert!(g.enemies.iter().any(|e| e.id == runner));
        (stride, times, shot, after)
    }
    let base = scene(false);
    let amplified = scene(true);
    assert!((amplified.0 / base.0 - 1.15).abs() < 0.001);
    assert!((amplified.2 / base.2 - 1.35).abs() < 0.001);
    assert_eq!(base.1[1] - base.1[0], (2.2 * HZ as f32).ceil() as u32);
    assert_eq!(
        amplified.1[1] - amplified.1[0],
        ((2.2 * HZ as f32).ceil() / 1.3).ceil() as u32
    );
    assert_eq!(amplified.1[3] - amplified.1[2], base.1[1] - base.1[0]);
    assert!((amplified.3 - base.3).abs() < 0.001);
}

#[test]
fn parasite_attaches_drains_a_live_host_and_death_releases_its_damage_penalty() {
    let mut g = lab("parasite");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.enemies[0].hp = 20.;
    g.enemies[0].max_hp = 100.;
    let parasite = g.enemies[0].id;
    let host = spawn_named(&mut g, "nudp", [1950., 2050.]);
    g.enemies[1].speed = 0.;
    g.enemies[1].hp = 1000.;
    g.enemies[1].max_hp = 1000.;
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    for t in 1..=1 + HZ {
        g.bullets.clear();
        g.tick = t;
        g.act_mobs();
        assert!(!g.bullets.iter().any(|b| b.owner == parasite));
        if t < 1 + HZ {
            assert_eq!(g.enemies[1].hp, 1000.);
        }
    }
    assert_eq!(g.enemies[1].hp, 985.);
    assert_eq!(g.enemies[0].hp, 29.);
    assert!(g.enemies[0].x > 1800.);
    assert!(g.field.lines.iter().any(|l| l.kind == "dsp_parasite"));
    let hit = |g: &mut Game, id: u32| {
        let p = &g.players[&1];
        let before = p.hp;
        g.bullets.clear();
        g.bullets.push(Bullet {
            id: 10000,
            owner: id,
            kind: "hostile",
            x: p.x - 20.,
            y: p.y,
            r: 5.,
            vx: 520.,
            vy: 0.,
            expires: g.tick + HZ,
            ignore: None,
            flight: spam::Flight {
                power: 10.,
                ..Default::default()
            },
        });
        g.projectiles();
        before - g.players[&1].hp
    };
    let weak = hit(&mut g, host);
    g.enemies[0].hp = 0.;
    g.split_mobs();
    let normal = hit(&mut g, host);
    assert!(normal > 0.);
    assert!((weak / normal - 0.75).abs() < 0.001);
    assert!(g.field.lines.iter().all(|l| l.kind != "dsp_parasite"));
}

#[test]
fn administrators_share_local_module_cap_and_modules_shield_and_follow() {
    let mut g = lab("admin");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    for dx in [20., 40., 60.] {
        spawn_named(&mut g, "admin", [1800. + dx, 2050.]);
    }
    for e in &mut g.enemies {
        e.speed = 0.;
    }
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(1);
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.enemies.iter().filter(|e| e.art == "dspmodule").count(), 3);
    assert!(!g.enemies.iter().any(|e| e.art == "dspsignal"));
    assert_eq!(g.enemies.len(), 7);
    g.scenario.as_mut().unwrap().attack = None;
    g.tick = 2;
    g.act_mobs();
    assert_eq!(g.enemies[0].protection.shield, 3. * 16. / HZ as f32);
    let start = [g.enemies[4].x, g.enemies[4].y];
    g.enemies[0].x = start[0] + 250.;
    g.enemies[0].y = start[1];
    g.tick = 3;
    g.act_mobs();
    assert!(g.enemies[4].x > start[0]);
    for e in g.enemies.iter_mut().filter(|e| e.art == "admin") {
        e.hp = 0.;
    }
    g.split_mobs();
    let start = [g.enemies[4].x, g.enemies[4].y];
    g.tick = 4;
    g.act_mobs();
    assert_eq!([g.enemies[4].x, g.enemies[4].y], start);
    g.tick = 1 + 14 * HZ;
    g.act_mobs();
    assert!(
        g.enemies
            .iter()
            .filter(|e| e.art == "dspmodule")
            .all(|e| e.hp == 0.)
    );
}

#[test]
fn observer_builds_attention_in_line_of_sight_then_strikes_with_beam_fan_and_prediction() {
    for blocked in [false, true] {
        let mut g = lab("observer");
        g.map.rects.clear();
        let source = g.enemies[0].id;
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.enemies[0].speed = 0.;
        let p = g.players.get_mut(&1).unwrap();
        p.spawn([2160., 2050.]);
        p.walk_velocity = [100., 50.];
        p.max_hp = 1000;
        p.hp = 1000.;
        let cell = g.map.cell;
        if blocked {
            g.map
                .rects
                .push([1980. / cell, 1950. / cell, 20. / cell, 200. / cell]);
        }
        let start = if blocked { HZ } else { 0 };
        let cast = start + 6 * HZ;
        for t in 1..cast {
            if blocked && t == HZ + 1 {
                g.map.rects.clear();
            }
            g.tick = t;
            g.act_mobs();
            assert!(g.bullets.is_empty());
            assert!(g.threats.is_empty());
            assert_eq!(g.players[&1].hp, 1000.);
        }
        g.tick = cast;
        g.act_mobs();
        assert_eq!(g.bullets.len(), 5);
        for b in &g.bullets {
            assert_eq!(b.owner, source);
            assert!((b.vx.hypot(b.vy) - 300.).abs() < 0.001);
            assert_eq!(b.flight.power, 6.5);
        }
        let area = g.threats.first().unwrap();
        assert_eq!(
            (area.x, area.y, area.r, area.active),
            (2200., 2070., 105., cast + HZ)
        );
        assert_eq!(area.source, source);
        assert!(!area.hits_objectives);
        let hit = 1000. - g.players[&1].hp;
        assert!(hit > 0.);
        g.bullets.clear();
        for t in cast + 1..=cast + HZ {
            g.tick = t;
            if blocked {
                g.players.get_mut(&1).unwrap().y = 2250.;
            }
            g.act_mobs();
        }
        let expected = if blocked { hit } else { hit * 4. };
        assert!((1000. - g.players[&1].hp - expected).abs() < 0.002);
        assert!(g.bullets.is_empty());
        assert_eq!(g.threats.len(), 1);
    }
}

#[test]
fn tcp_turns_towards_moved_target_but_udp_stays_ballistic() {
    for (key, count, speed, life, power) in [
        ("ntcp", 2, 250., 4., 11. * 0.65),
        ("nudp", 5, 520., 1.8, 10. * 0.45),
    ] {
        let mut g = lab(key);
        g.map.rects.clear();
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
        g.scenario.as_mut().unwrap().attack = Some(1);
        g.tick = 1;
        g.act_mobs();
        assert_eq!(g.bullets.len(), count, "{key}");
        let v = [g.bullets[0].vx, g.bullets[0].vy];
        for b in &g.bullets {
            assert!((b.vx.hypot(b.vy) - speed).abs() < 0.001);
            assert!((b.flight.power - power).abs() < 0.001);
            assert_eq!(b.expires, 1 + (life * HZ as f32).ceil() as u32);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.x = 2160.;
        p.y = 2350.;
        g.tick = 2;
        g.projectiles();
        let b = &g.bullets[0];
        let angle = b.vy.atan2(b.vx) - v[1].atan2(v[0]);
        if key == "ntcp" {
            assert!((angle - 3.4 / HZ as f32).abs() < 0.001);
            assert_eq!(b.flight.hostile_target, 1);
            assert_eq!(b.flight.changed, 2);
        } else {
            assert_eq!([b.vx, b.vy], v);
            assert_eq!(b.flight.changed, 0);
        }
    }
}

#[test]
fn switch_duplicates_the_same_volley_after_real_delay() {
    let mut g = lab("nswitch");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(1);
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 4);
    let first: Vec<_> = g.bullets.iter().map(|b| [b.vx, b.vy]).collect();
    g.players.get_mut(&1).unwrap().spawn([2160., 2300.]);
    let due = 1 + (0.35 * HZ as f32).ceil() as u32;
    for t in 2..due {
        g.tick = t;
        g.act_mobs();
        assert_eq!(g.bullets.len(), 4);
    }
    g.tick = due;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 8);
    for (b, v) in g.bullets[4..].iter().zip(first.iter().rev()) {
        assert!((b.vx - v[0]).abs() < 0.001);
        assert!((b.vy - v[1]).abs() < 0.001);
        assert_eq!(b.flight.start, due);
        assert_eq!(b.flight.power, 5.5);
    }
    g.enemies[0].hp = 0.;
    g.step();
    assert!(g.enemies.is_empty());
}

#[test]
fn router_redirects_at_most_six_rounds_and_firewall_weakens_real_impacts_once() {
    let mut g = lab("nrouter");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(1);
    for i in 0..8 {
        g.bullets.push(Bullet {
            id: 10000 + i,
            owner: 999,
            kind: "hostile",
            x: if i == 7 { 1500. } else { 1800. },
            y: 2050.,
            r: 5.,
            vx: 0.,
            vy: 100.,
            expires: 3 * HZ,
            ignore: None,
            flight: Default::default(),
        });
    }
    g.tick = 1;
    g.act_mobs();
    for b in &g.bullets[..6] {
        assert!(b.vx > 0. && b.vy < 100.);
        assert!((b.vx.hypot(b.vy) - 100.).abs() < 0.001);
        assert!((b.vy.atan2(b.vx) - (std::f32::consts::FRAC_PI_2 - 0.48)).abs() < 0.001);
    }
    assert!(g.bullets[6..8].iter().all(|b| b.vx == 0. && b.vy == 100.));
    assert!(g.field.lines.iter().any(|l| l.kind == "network_router"));

    for active in [false, true] {
        let mut g = lab("nfirewall");
        g.map.rects.clear();
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.players.get_mut(&1).unwrap().spawn([2120., 2300.]);
        g.scenario.as_mut().unwrap().attack = Some(1);
        if !active {
            g.enemies[0].status.stun = 3 * HZ;
        }
        g.spawn("reptiloid", [2140., 2050.]).unwrap();
        g.enemies[1].hp = 10000.;
        g.bullets.push(Bullet {
            id: 10000,
            owner: 1,
            kind: "bullet",
            x: 1900.,
            y: 2050.,
            r: 5.,
            vx: 760.,
            vy: 0.,
            expires: 3 * HZ,
            ignore: None,
            flight: Default::default(),
        });
        for t in [1, 11] {
            g.tick = t;
            g.act_mobs();
        }
        let b = g.bullets.iter().find(|b| b.id == 10000).unwrap();
        assert_eq!(b.flight.firewall_factor, if active { 0.5 } else { 0. });
        g.bullets.retain(|b| b.id == 10000);
        // Match the production step: rebuild the enemy collision index after
        // the fixture added its stationary recipient.
        g.spatial.rebuild(&g.enemies);
        for t in 12..=40 {
            g.tick = t;
            g.projectiles();
        }
        assert!(g.bullets.is_empty());
        assert_eq!(10000. - g.enemies[1].hp, if active { 5. } else { 10. });
    }
}

#[test]
fn dhcp_buffs_only_nearby_mobs_and_reduces_real_incoming_damage_until_expiry() {
    let mut g = lab("ndhcp");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2300., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(1);
    let idx = campaign::roster()
        .iter()
        .position(|t| t.key == "nudp")
        .unwrap();
    g.spawn_profile(idx, [1950., 2050.]);
    g.spawn("reptiloid", [2400., 2350.]).unwrap();
    g.spawn_profile(0, [1880., 2250.]);
    for e in &mut g.enemies {
        e.hp = 10000.;
        e.max_hp = 10000.;
    }
    g.tick = 1;
    g.act_mobs();
    let near = g.enemies[1].id;
    let end = 1 + 5 * HZ;
    for i in 1..4 {
        let before = g.enemies[i].hp;
        g.enemies[i].impact(2, 1, 100., &mut g.journal);
        let loss = before - g.enemies[i].hp;
        // The boss may have native armor, so compare its own unbuffed repeat.
        let before = g.enemies[i].hp;
        g.enemies[i].impact(end, 1, 100., &mut g.journal);
        let control = before - g.enemies[i].hp;
        assert!((loss - control * if i == 1 { 0.7 } else { 1. }).abs() < 0.002);
    }
    g.bullets.clear();
    g.scenario.as_mut().unwrap().attack = None;
    for t in 2..=2 + 3 * HZ {
        g.tick = t;
        g.act_mobs();
        if g.bullets.iter().any(|b| b.owner == near) {
            break;
        }
    }
    let b = g.bullets.iter().find(|b| b.owner == near).unwrap();
    assert!((b.flight.power - 10. * 0.45 * 1.25).abs() < 0.001);
}

#[test]
fn dhcp_speed_bonus_changes_actual_mob_stride_and_expires() {
    fn stride(buffed: bool, expired: bool) -> f32 {
        let mut g = lab("ndhcp");
        g.map.rects.clear();
        g.enemies[0].x = if buffed { 1800. } else { 1100. };
        g.enemies[0].y = 2050.;
        let idx = campaign::roster()
            .iter()
            .position(|t| t.key == "reptiloid")
            .unwrap();
        g.spawn_profile(idx, [1950., 2050.]);
        g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
        g.scenario.as_mut().unwrap().attack = Some(1);
        g.tick = 1;
        g.act_mobs();
        let pos = [g.enemies[1].x, g.enemies[1].y];
        g.tick = if expired { 1 + 5 * HZ } else { 2 };
        g.act_mobs();
        (g.enemies[1].x - pos[0]).hypot(g.enemies[1].y - pos[1])
    }
    let base = stride(false, false);
    assert!(base > 0.);
    assert!((stride(true, false) / base - 1.3).abs() < 0.001);
    assert!((stride(true, true) / base - 1.).abs() < 0.001);
}

#[test]
fn ping_and_index_mark_distinct_players_and_vulnerability_expires() {
    for (key, mult, mark_seconds, vuln_seconds) in
        [("nping", 1.25, 5.5, 4.5), ("dbindex", 1.30, 6., 5.)]
    {
        let mut g = room("campus", Mode::Sandbox, 2);
        g.command(1, g.session, case(key)).unwrap();
        g.map.rects.clear();
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
        g.players.get_mut(&2).unwrap().spawn([2280., 2050.]);
        g.scenario.as_mut().unwrap().attack = Some(1);
        g.tick = 1;
        g.act_mobs();
        let mark_end = 1 + (mark_seconds * HZ as f32).ceil() as u32;
        let vuln_end = 1 + (vuln_seconds * HZ as f32).ceil() as u32;
        assert_eq!(g.players[&1].stats.marked_until, mark_end);
        assert_eq!(g.players[&1].stats.vulnerable_until, vuln_end);
        assert_eq!(g.players[&2].stats.marked_until, 0);
        let p = g.players.get_mut(&1).unwrap();
        let first = p.hit(2, 10.);
        let second = p.hit(vuln_end, 10.);
        assert!((first - second * mult).abs() < 0.001);
        g.bullets.clear();
        g.scenario.as_mut().unwrap().attack = None;
        for t in 2..mark_end {
            g.tick = t;
            g.act_mobs();
            if g.players[&2].stats.marked_until > 0 {
                break;
            }
        }
        assert!(g.tick < mark_end);
        assert!(g.players[&2].stats.marked_until > g.tick);
        assert_eq!(g.players[&1].stats.marked_until, mark_end);
    }
}

#[test]
fn network_worm_prefers_live_infrastructure_and_bites_only_in_contact() {
    let mut g = room("campus", Mode::Sandbox, 6);
    g.command(1, g.session, case("nworm")).unwrap();
    g.map.rects.clear();
    for p in g.players.values_mut() {
        p.spawn([1600., 1800.]);
    }
    let p = g.players.get_mut(&6).unwrap();
    p.spawn([1800., 2050.]);
    p.angle = 0.;
    p.control.cursor = 100.;
    p.control.press = true;
    g.tick = 1;
    g.squad();
    g.players.get_mut(&6).unwrap().control.press = false;
    assert_eq!(g.field.units.len(), 1);
    let hp = g.field.units[0].hp;
    g.enemies[0].x = 1880.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([1880., 2060.]);
    let player_hp = g.players[&1].hp;
    let due = 1 + (1.2 * HZ as f32).ceil() as u32;
    for t in 1..due {
        g.tick = t;
        g.act_mobs();
        assert_eq!(g.field.units[0].hp, hp);
    }
    g.tick = due;
    g.act_mobs();
    let loss = 12. * 0.8 * g.intensity();
    assert!((hp - g.field.units[0].hp - loss).abs() < 0.001);
    assert_eq!(g.players[&1].hp, player_hp);

    let start = g.enemies[0].x;
    g.field.units[0].x += 200.;
    g.tick += 1;
    g.act_mobs();
    assert!(g.enemies[0].x > start);
    assert!((hp - g.field.units[0].hp - loss).abs() < 0.001);
    // Losing the host returns the worm to its normal siege target.
    g.field.units.clear();
    let x = g.enemies[0].x;
    let y = g.enemies[0].y;
    let o = g.objectives.iter_mut().find(|o| o.critical).unwrap();
    o.x = x + 20.;
    o.y = y;
    let before = o.hp;
    for p in g.players.values_mut() {
        p.spawn([1400., 1600.]);
    }
    let start = g.tick + 1;
    for t in start..start + 2 * HZ {
        g.tick = t;
        g.act_mobs();
    }
    let after = g.objectives.iter().find(|o| o.critical).unwrap().hp;
    assert!(after < before);
}

#[test]
fn impulse_fires_three_separated_rounds_before_its_regular_pause() {
    let mut g = lab("impulse");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    let gap = (0.11 * HZ as f32).ceil() as u32;
    let next = 1 + 3 * gap + (1.5 * HZ as f32).ceil() as u32;
    for t in 1..=next {
        g.tick = t;
        g.act_mobs();
        let wanted = if t < 1 + gap {
            1
        } else if t < 1 + 2 * gap {
            2
        } else if t < next {
            3
        } else {
            4
        };
        assert_eq!(g.bullets.len(), wanted, "at {t}");
    }
    for b in &g.bullets {
        assert!((b.vx.hypot(b.vy) - 330.).abs() < 0.001);
        assert_eq!(b.flight.power, 4.5);
    }
}

#[test]
fn harmonic_rounds_follow_actual_sine_displacement() {
    let mut g = lab("harmonic");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(0);
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 4);
    let b = &g.bullets[0];
    assert!(b.flight.ac);
    assert!((b.flight.power - 5.5).abs() < 0.001);
    let start = [b.x, b.y];
    let (vx, vy) = (b.vx / 250., b.vy / 250.);
    let id = b.id;
    for t in 2..=10 {
        g.tick = t;
        g.projectiles();
        let b = g.bullets.iter().find(|b| b.id == id).unwrap();
        let perpendicular = -(b.x - start[0]) * vy + (b.y - start[1]) * vx;
        let expected = 26. * ((t - 1) as f32 * std::f32::consts::TAU * 0.55 / HZ as f32).sin();
        assert!((perpendicular - expected).abs() < 0.002);
    }
}

#[test]
fn filter_removes_one_round_per_pulse_and_weakens_real_remaining_impact() {
    let mut g = lab("filter");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2150., 2300.]);
    g.scenario.as_mut().unwrap().attack = Some(0);
    g.spawn("reptiloid", [2140., 2050.]).unwrap();
    g.enemies[1].hp = 10000.;
    for i in 0..5 {
        g.bullets.push(Bullet {
            id: 10000 + i,
            owner: 1,
            kind: "bullet",
            x: if i == 4 { 2200. } else { 1900. },
            y: 2050.,
            r: 5.,
            vx: 760.,
            vy: 0.,
            expires: 3 * HZ,
            ignore: None,
            flight: Default::default(),
        });
    }
    for t in [1, 17] {
        g.tick = t;
        g.act_mobs();
    }
    assert_eq!(g.bullets.len(), 3);
    assert_eq!(g.bullets[0].flight.firewall_factor, 0.6);
    assert_eq!(g.bullets[1].flight.firewall_factor, 0.6);
    assert_eq!(g.bullets[2].flight.firewall_factor, 0.);
    assert!(g.field.lines.iter().any(|l| l.kind == "dsp_filter"));
    g.bullets.retain(|b| b.id == 10000);
    g.spatial.rebuild(&g.enemies);
    for t in 18..=44 {
        g.tick = t;
        g.projectiles();
    }
    assert!(g.bullets.is_empty());
    assert_eq!(10000. - g.enemies[1].hp, 6.);
}

#[test]
fn white_noise_has_seeded_random_motion_and_a_real_radial_volley() {
    fn run() -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
        let mut g = lab("whitenoise");
        g.map.rects.clear();
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.players.get_mut(&1).unwrap().spawn([2300., 2050.]);
        g.scenario.as_mut().unwrap().attack = Some(0);
        g.tick = 1;
        g.act_mobs();
        assert_eq!(g.bullets.len(), 6);
        for b in &g.bullets {
            assert!((196. - 0.001..=364. + 0.001).contains(&b.vx.hypot(b.vy)));
            assert!((6. - 0.001..=10.8 + 0.001).contains(&b.flight.power));
        }
        let velocities: Vec<_> = g.bullets.iter().map(|b| [b.vx, b.vy]).collect();
        assert!(velocities.iter().any(|v| v[0] < 0.) && velocities.iter().any(|v| v[0] > 0.));
        let mut positions = vec![[g.enemies[0].x, g.enemies[0].y]];
        for t in 2..=128 {
            g.tick = t;
            g.act_mobs();
            if t % 16 == 0 {
                positions.push([g.enemies[0].x, g.enemies[0].y]);
            }
        }
        assert!(positions.windows(3).any(|p| {
            let a = [p[1][0] - p[0][0], p[1][1] - p[0][1]];
            let b = [p[2][0] - p[1][0], p[2][1] - p[1][1]];
            (a[0] * b[1] - a[1] * b[0]).abs() > 5.
        }));
        (velocities, positions)
    }
    assert_eq!(run(), run());
}

#[test]
fn phantom_crosses_wall_in_phase_resists_damage_then_casts_only_solid() {
    let mut g = lab("phantom");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.enemies[0].hp = 10000.;
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    g.scenario.as_mut().unwrap().attack = Some(0);
    let c = g.map.cell;
    g.map.rects.push([1850. / c, 1800. / c, 20. / c, 500. / c]);
    let period = (2.6 * HZ as f32).ceil() as u32;
    g.tick = 1;
    g.act_mobs();
    assert!(g.enemies[0].spectral);
    g.enemies[0].impact(1, 1, 100., &mut g.journal);
    assert_eq!(10000. - g.enemies[0].hp, 70.);
    for t in 2..=period {
        g.tick = t;
        g.act_mobs();
        assert!(g.enemies[0].spectral);
        assert!(g.bullets.is_empty());
    }
    assert!(g.enemies[0].x > 1870.);
    g.tick = period + 1;
    g.act_mobs();
    assert!(!g.enemies[0].spectral);
    assert!(g.map.free(g.enemies[0].x, g.enemies[0].y, g.enemies[0].r));
    let before = g.enemies[0].hp;
    g.enemies[0].impact(g.tick, 1, 100., &mut g.journal);
    assert_eq!(before - g.enemies[0].hp, 100.);
    assert_eq!(g.bullets.len(), 3);
}

#[test]
fn relay_reissues_two_nearby_hostile_rounds_without_replacing_originals() {
    let mut g = lab("relay");
    g.map.rects.clear();
    g.enemies[0].x = 1800.;
    g.enemies[0].y = 2050.;
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    for i in 0..3 {
        g.bullets.push(Bullet {
            id: 10000 + i,
            owner: 999,
            kind: "hostile",
            x: 1800. + 10. * i as f32,
            y: 2050.,
            r: 5.,
            vx: 200.,
            vy: 0.,
            expires: 100,
            ignore: None,
            flight: spam::Flight {
                power: 10.,
                ..Default::default()
            },
        });
    }
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 5);
    let source = g.enemies[0].id;
    for (i, b) in g.bullets[3..].iter().enumerate() {
        assert_eq!(b.owner, source);
        assert!((b.vx.hypot(b.vy) - 210.).abs() < 0.001);
        assert!((b.vy.atan2(b.vx) - if i == 0 { -0.9 } else { 0.9 }).abs() < 0.001);
        assert_eq!(b.flight.power, 8.);
        assert_eq!(b.expires, 1 + (99. * 0.8) as u32);
    }
    assert_eq!(
        g.bullets[..3]
            .iter()
            .filter(|b| b.owner == 999 && b.vx == 200.)
            .count(),
        3
    );
}

#[test]
fn restored_profiles_webgl_replay_uses_actual_server_casts() {
    fn scene(key: &str) -> Game {
        let mut g = lab(key);
        g.map.rects.clear();
        g.enemies[0].x = 1800.;
        g.enemies[0].y = 2050.;
        g.enemies[0].speed = 0.;
        let player = g.players.get_mut(&1).unwrap();
        player.spawn([2160., 2050.]);
        player.read_gauges(g.tick);
        g.scenario.as_mut().unwrap().attack = Some(0);
        g
    }
    let mut frames = vec![scene("impulse").welcome(1)];
    let mut cases = vec![];
    let mut capture = |g: &Game, key: &str, label: &str, cue: &str| {
        assert!(g.enemies.iter().any(|e| e.art == key));
        match cue {
            "bullet" => assert!(g.bullets.iter().any(|b| b.kind == "hostile")),
            "spectral" => assert!(g.enemies[0].spectral),
            "shield" => assert!(g.enemies.iter().any(|e| e.protection.shield > 0.)),
            "threat" => assert!(g.threats.iter().any(|t| t.active > g.tick)),
            line => assert!(
                g.field
                    .lines
                    .iter()
                    .any(|l| l.kind == line && l.until > g.tick)
            ),
        }
        let mut snap = g.snapshot();
        snap["replay_label"] = json!(label);
        frames.push(snap);
        cases.push(json!({"key":key,"label":label,"cue":cue,"tick":g.tick}));
    };
    for key in ["impulse", "harmonic", "whitenoise", "function"] {
        let mut g = scene(key);
        g.tick = 1;
        g.act_mobs();
        for t in 2..=7 {
            g.tick = t;
            g.projectiles();
        }
        capture(&g, key, key, "bullet");
    }
    let mut g = scene("phantom");
    g.tick = 1;
    g.act_mobs();
    capture(&g, "phantom", "phantom-ghost", "spectral");
    g.tick = 1 + (2.6 * HZ as f32).ceil() as u32;
    g.act_mobs();
    let cast = g.tick;
    for t in cast + 1..=cast + 6 {
        g.tick = t;
        g.projectiles();
    }
    capture(&g, "phantom", "phantom-solid", "bullet");
    for (key, cue) in [
        ("filter", "dsp_filter"),
        ("relay", "dsp_relay"),
        ("amplifier", "dsp_amplifier_link"),
        ("parasite", "dsp_parasite"),
        ("scheduler", "scheduler_link"),
    ] {
        let mut g = scene(key);
        spawn_named(&mut g, "nudp", [1850., 2050.]);
        // The relay needs an actual hostile round from a different owner.
        if key == "relay" {
            g.bullets.push(Bullet {
                id: 10000,
                owner: g.enemies[1].id,
                kind: "hostile",
                x: 1810.,
                y: 2050.,
                r: 5.,
                vx: 200.,
                vy: 0.,
                expires: 100,
                ignore: None,
                flight: spam::Flight {
                    power: 10.,
                    ..Default::default()
                },
            });
        }
        g.tick = 1;
        g.act_mobs();
        capture(&g, key, key, cue);
    }
    let mut g = scene("admin");
    g.tick = 1;
    g.act_mobs();
    g.tick = 2;
    g.act_mobs();
    assert!(g.enemies.iter().any(|e| e.art == "dspmodule"));
    capture(&g, "admin", "admin-module", "shield");
    let mut g = scene("observer");
    for t in 1..=6 * HZ {
        g.tick = t;
        g.field.lines.clear();
        g.act_mobs();
    }
    capture(&g, "observer", "observer-beam", "dsp_observer_ray");
    let mut g = scene("distribution");
    g.tick = 1;
    g.act_mobs();
    capture(&g, "distribution", "distribution", "threat");
    let mut g = scene("recursion");
    g.tick = 1;
    g.act_mobs();
    for t in 2..=1 + (0.7 * HZ as f32).ceil() as u32 {
        g.tick = t;
        g.projectiles();
    }
    assert!(g.bullets.iter().any(|b| b.flight.generation == 1));
    capture(&g, "recursion", "recursion-branch", "bullet");
    let mut g = scene("memleak");
    g.tick = 1;
    g.act_mobs();
    g.tick = 1 + 3 * HZ / 2;
    g.act_mobs();
    capture(&g, "memleak", "memleak-puddle", "threat");
    let mut g = scene("techz");
    let dev = &g.objectives[0];
    g.enemies[0].x = dev.x + dev.r + g.enemies[0].r;
    g.enemies[0].y = dev.y;
    g.tick = 1;
    g.act_mobs();
    capture(&g, "techz", "technical-assignment", "techz_attached");
    let mut g = scene("singularity");
    g.tick = 1;
    g.act_mobs();
    capture(&g, "singularity", "singularity-pull", "singularity_pull");
    g.tick = 1 + (1.4 * HZ as f32).ceil() as u32;
    g.act_mobs();
    capture(&g, "singularity", "singularity-warning", "threat");
    evidence(
        "restored-profiles-replay.json",
        json!({"cases":cases,"replay":frames}),
    );
}

#[test]
fn roster_in_sandbox() {
    let mut g = room("campus", Mode::Sandbox, 2);
    assert_eq!(g.command(2, g.session, case("many")), Err("host_only"));
    assert_eq!(
        g.command(1, g.session, case("missing")),
        Err("unknown_enemy")
    );
    for e in campaign::roster() {
        g.command(1, g.session, case(e.key)).unwrap();
        let count = match e.key {
            "matrix" => 5,
            "dbtwins" => 2,
            _ => 1,
        };
        assert_eq!(g.enemies.len(), count);
        assert_eq!(g.enemies[0].art, e.key);
        assert!(g.field.units.is_empty() && g.bullets.is_empty() && g.threats.is_empty());
        for _ in 0..96 {
            g.step();
        }
        assert!(g.lab_report(2, g.session).is_err());
        let first = g.lab_report(1, g.session).unwrap();
        g.command(1, g.session, case(e.key)).unwrap();
        for _ in 0..96 {
            g.step();
        }
        let second = g.lab_report(1, g.session).unwrap();
        assert_eq!(first["events"], second["events"], "{}", e.key);
    }
    let mut g = room("campus", Mode::Campaign, 1);
    assert_eq!(g.command(1, g.session, case("many")), Err("not_sandbox"));
}
#[test]
fn teacher_formations_and_cleanup() {
    for (i, kind) in [
        "antilev",
        "many",
        "tracemode",
        "recursion",
        "elecnode",
        "dbduplicate",
        "nnet",
        "admin",
    ]
    .iter()
    .enumerate()
    {
        let mut g = lab(campaign::roster()[i].key);
        g.scenario.as_mut().unwrap().attack = Some(2);
        g.step();
        assert!(
            g.enemies.iter().any(|e| e.art == *kind && e.weight == 0),
            "{kind}"
        );
        assert!(g.bullets.is_empty());
        g.enemies[0].hp = 0.;
        g.step();
        assert!(g.enemies.is_empty() && g.threats.is_empty());
    }
    let mut g = lab("demon");
    g.spawn_profile(5, [1650., 1880.]);
    let other = g.enemies[1].id;
    g.enemies[0].hp *= 0.19;
    g.step();
    let nets = g.enemies.iter().filter(|e| e.art == "nnet").count();
    assert_eq!(nets, 10);
    g.step();
    assert_eq!(g.enemies.iter().filter(|e| e.art == "nnet").count(), nets);
    g.enemies[0].hp = 0.;
    g.step();
    assert_eq!(g.enemies.len(), 1);
    assert_eq!(g.enemies[0].id, other);
    assert!(g.threats.iter().any(|a| a.source == other));
}
#[test]
fn teacher_eight_ram_cannot_hit_through_a_wall_or_repeat_on_one_player() {
    fn scene(wall: bool) -> (f32, f32, f32, usize) {
        let mut g = lab("samorodok");
        g.scenario.as_mut().unwrap().attack = Some(0);
        g.wave_start = 0;
        g.map.rects.clear();
        let [x, y] = [1800., 2050.];
        let r = g.enemies[0].r;
        let px = x + r + R + 3.;
        if wall {
            let c = g.map.cell;
            g.map
                .rects
                .push([(x + r + 1.) / c, (y - 100.) / c, 1. / c, 200. / c]);
        }
        assert!(g.map.free(x, y, r) && g.map.free(px, y, R));
        g.enemies[0].x = x;
        g.enemies[0].y = y;
        let p = g.players.get_mut(&1).unwrap();
        p.spawn([px, y]);
        let hp = p.hp;
        g.tick = 1;
        g.campaign_attacks();
        let telegraph = g.field.lines.iter().find(|l| l.kind == "roll").unwrap();
        let warning = telegraph.end[0] - x;
        g.tick = 81;
        g.campaign_attacks();
        let after = g.players[&1].hp;
        let pushed = g.players[&1].x - px;
        g.players.get_mut(&1).unwrap().x = px;
        g.tick += 1;
        g.campaign_attacks();
        assert_eq!(g.players[&1].hp, after, "hit twice in a single ram");
        let hits = g.lab_report(1, g.session).unwrap()["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "player_hit")
            .count();
        (hp - after, pushed, warning, hits)
    }
    let open = scene(false);
    let blocked = scene(true);
    assert!(
        open.0 > 0. && open.1 > 0. && open.2 > 300. && open.3 == 1,
        "{open:?}"
    );
    assert_eq!(blocked, (0., 0., 0., 0));
    evidence(
        "teacher-viii-wall-ram.json",
        json!({"fields":["hp","push","warning","hits"],
        "open":open,"blocked":blocked}),
    );
}

#[test]
fn bezumets_warns_before_turning_the_same_eight_projectiles_once() {
    let mut g = room("campus", Mode::Sandbox, 1);
    let cmd = serde_json::from_value(json!({"op":"scenario","case":{
        "map":"campus","count":1,"wave":4,"difficulty":1,
        "enemy":"bezumets","trace":true,"seed":211,"attack":3
    }}))
    .unwrap();
    g.command(1, g.session, cmd).unwrap();
    g.map.rects.clear();
    let [x, y] = [1600., 1900.];
    g.enemies[0].x = x;
    g.enemies[0].y = y;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    g.players.get_mut(&1).unwrap().spawn([x + 600., y]);
    (g.objectives[0].x, g.objectives[0].y) = (x + 900., y);
    g.step();
    let shots: Vec<_> = g.bullets.iter().filter(|b| b.owner == source).collect();
    assert_eq!(shots.len(), 8);
    let right = shots
        .iter()
        .find(|b| b.vx > 249. && b.vy.abs() < 0.01)
        .unwrap()
        .id;
    let hint = |g: &Game| {
        g.field
            .lines
            .iter()
            .filter(|l| l.kind == "teacher_j_after")
            .count()
    };
    let shot = |g: &Game| {
        g.bullets
            .iter()
            .find(|b| b.id == right)
            .map(|b| ([b.x, b.y], [b.vx, b.vy], b.flight.changed))
            .unwrap()
    };
    let turn = 59;
    let warn = 36;
    while g.tick < turn - 1 {
        g.step();
        assert_eq!(hint(&g), if g.tick >= warn { 8 } else { 0 });
        let (_, v, changed) = shot(&g);
        assert!(v[0] > 249. && v[1].abs() < 0.01 && changed == 0);
    }
    let before = shot(&g);
    g.step();
    let after = shot(&g);
    assert_eq!(g.tick, turn);
    assert_eq!(hint(&g), 0);
    assert_eq!(after.2, turn);
    assert!((after.0[0] - before.0[0]).abs() < 0.01 && after.0[1] > before.0[1]);
    assert!(after.1[0].abs() < 0.01 && after.1[1] > 249.);
    for _ in 0..30 {
        g.step();
        assert_eq!(shot(&g).1, after.1);
        assert_eq!(hint(&g), 0);
    }
    evidence(
        "teacher-v-complex-turn.json",
        json!({
            "launch_tick":1,"warning_tick":warn,"turn_tick":turn,"projectiles":shots_len(&g,source),
            "velocity_before":before.1,"velocity_after":after.1,"changed":after.2,
            "spot":before.0,
        }),
    );
}
fn shots_len(g: &Game, source: u32) -> usize {
    g.bullets.iter().filter(|b| b.owner == source).count()
}

#[test]
fn starets_spreads_warnings_but_a_live_player_can_walk_out_before_impact() {
    fn scene(spread: bool, evade: bool) -> Value {
        let mut g = room("campus", Mode::Sandbox, 2);
        g.command(1, g.session, case("starets")).unwrap();
        g.scenario.as_mut().unwrap().attack = Some(0);
        g.map.rects.clear();
        let source = g.enemies[0].id;
        let [x, y] = [1800., 2050.];
        g.enemies[0].x = x;
        g.enemies[0].y = y;
        g.players.get_mut(&1).unwrap().spawn([x + 140., y]);
        g.players
            .get_mut(&2)
            .unwrap()
            .spawn([x + if spread { 350. } else { 205. }, y]);
        let start = [g.players[&1].hp, g.players[&2].hp];
        g.step();
        let warnings: Vec<_> = g
            .threats
            .iter()
            .filter(|t| t.source == source)
            .map(|t| [t.x, t.y, t.r])
            .collect();
        let mut expected = vec![[x + 140., y, 85.]];
        if spread {
            expected.push([x + 350., y, 85.]);
        }
        assert_eq!(warnings, expected);
        let active = g.threats[0].active;
        assert_eq!(active, 81);
        for seq in 2..active {
            if evade {
                for player in [1, 2] {
                    g.command(
                        player,
                        g.session,
                        serde_json::from_value(json!({
                            "op":"input", "seq":seq, "dx":0, "dy":1,
                            "angle":0,"fire":false,"reload":false
                        }))
                        .unwrap(),
                    )
                    .unwrap();
                }
            }
            g.step();
            assert_eq!([g.players[&1].hp, g.players[&2].hp], start);
        }
        let displacement = [g.players[&1].y - y, g.players[&2].y - y];
        g.step();
        let hp_lost = [start[0] - g.players[&1].hp, start[1] - g.players[&2].hp];
        if evade {
            assert!(
                displacement.iter().all(|d| *d > 85. + R),
                "{displacement:?}"
            );
            assert_eq!(hp_lost, [0., 0.]);
        } else {
            assert!(hp_lost.iter().all(|d| *d > 0.), "{hp_lost:?}");
        }
        // Staying inside one marker causes one hit, not one hit per active tick.
        for _ in 0..15 {
            g.step();
        }
        assert_eq!(
            [start[0] - g.players[&1].hp, start[1] - g.players[&2].hp],
            hp_lost
        );
        let bullets = g.bullets.iter().filter(|b| b.owner == source).count();
        assert_eq!(bullets, 0);
        json!({"warnings":warnings,"active_tick":active,"hp_lost":hp_lost,
            "displacement_before_impact":displacement})
    }
    evidence(
        "starets-dodge.json",
        json!({
            "grouped":scene(false,false),
            "spread":scene(true,false),
            "moving":scene(true,true)
        }),
    );
}

#[test]
fn natural_teacher_cycles_keep_distinct_formations_and_exam_schedule() {
    let mut rows = Vec::new();
    for (profile, key) in [
        ("shizik", "antilev"),
        ("pryanik", "much"),
        ("nadoeda", "tracemode"),
        ("starets", "recursion"),
        ("bezumets", "elecnode"),
        ("svinomatka", "dbduplicate"),
        ("demon", "nnet"),
        ("samorodok", "admin"),
        ("chistoe_zlo", ""),
    ] {
        let mut g = lab(profile);
        let source = g.enemies[0].id;
        let p = g.players.get_mut(&1).unwrap();
        p.spawn([1800., 2050.]);
        p.max_hp = 10_000;
        p.hp = 10_000.;
        for o in &mut g.objectives {
            o.max_hp = 100_000.;
            o.hp = o.max_hp;
        }
        let mut max_shots = 0;
        let mut max_zones = 0;
        let mut formation = false;
        let ticks = if key.is_empty() { 49 * HZ } else { 16 * HZ };
        for _ in 0..ticks {
            g.step();
            max_shots = max_shots.max(g.bullets.iter().filter(|b| b.owner == source).count());
            max_zones = max_zones.max(g.threats.iter().filter(|t| t.source == source).count());
            formation |= g.enemies.iter().any(|e| e.art == key && e.weight == 0);
        }
        assert_eq!(g.tick, ticks);
        assert!(max_shots > 0 && max_zones > 0, "{profile}");
        let report = g.lab_report(1, g.session).unwrap();
        let events = report["events"].as_array().unwrap();
        let tick = |e: &Value| e["tick"].as_u64().unwrap() as u32;
        if profile == "bezumets" {
            let turn_casts: Vec<_> = events
                .iter()
                .filter(|e| e["kind"] == "teacher_j_cast")
                .map(tick)
                .collect();
            assert_eq!(turn_casts, [6 * HZ + 1]);
        }
        let formations: Vec<_> = events
            .iter()
            .filter(|e| e["kind"] == "formation")
            .map(tick)
            .collect();
        let casts: Vec<_> = events
            .iter()
            .filter(|e| e["kind"] == "exam_cast")
            .map(|e| [tick(e), e["target"].as_u64().unwrap() as u32])
            .collect();
        if key.is_empty() {
            assert!(formations.is_empty());
            let mut cursor = 0;
            for (group, size) in [5, 6, 7, 5, 6, 7, 5].into_iter().enumerate() {
                let pattern = &casts[cursor..cursor + size];
                for (offset, cast) in pattern.iter().enumerate() {
                    assert_eq!(cast[0], (group as u32 * 7 + offset as u32) * HZ + 1);
                }
                cursor += size;
            }
            assert_eq!(casts.len(), cursor);
            let kinds: std::collections::BTreeSet<_> = casts.iter().map(|c| c[1]).collect();
            assert_eq!(
                kinds.into_iter().collect::<Vec<_>>(),
                (0..20).collect::<Vec<_>>()
            );
        } else {
            assert_eq!(formations, [3 * HZ + 1, 15 * HZ + 1], "{profile}");
            assert!(formation, "{profile} did not produce {key}");
            assert!(casts.is_empty());
        }
        g.enemies.iter_mut().find(|e| e.id == source).unwrap().hp = 0.;
        g.step();
        assert!(
            g.enemies
                .iter()
                .all(|e| e.id != source && e.motion.brain.teacher != source)
        );
        assert!(g.threats.iter().all(|t| t.source != source));
        assert!(g.bullets.iter().all(|b| b.owner != source));
        rows.push(
            json!({"teacher":profile,"ticks":ticks,"peak_owned_shots":max_shots,
            "peak_owned_zones":max_zones,"formations":formations,"exam_casts":casts}),
        );
    }
    evidence(
        "natural-teacher-cycles.json",
        json!({"hz":HZ,"seed":211,"map":"campus","cycles":rows}),
    );
}

#[test]
fn homework_pulse_tracks_its_source_and_does_not_stack() {
    fn setup(second: bool) -> Game {
        let mut g = lab("homework");
        let p = g.players.get_mut(&1).unwrap();
        p.spawn([1800., 2050.]);
        let roster = |key| {
            campaign::roster()
                .iter()
                .position(|t| t.key == key)
                .unwrap()
        };
        (g.enemies[0].x, g.enemies[0].y) = (1800., 2200.);
        g.spawn_profile(roster("reptiloid"), [1803., 2050.]);
        if second {
            g.spawn_profile(roster("homework"), [1860., 2200.]);
        }
        for e in &mut g.enemies {
            e.speed = 0.;
        }
        g
    }
    fn hit(g: &mut Game, tick: u32) -> f32 {
        g.tick = tick;
        let before = g.players[&1].hp;
        g.act_mobs();
        before - g.players[&1].hp
    }
    let mut both = setup(true);
    let mut one = setup(false);
    let normal = hit(&mut both, 1);
    hit(&mut one, 1);
    assert!(normal > 0.);
    // The first cast must wait two seconds, even when a target is close.
    for g in [&mut one, &mut both] {
        hit(g, 60);
        assert!(
            (hit(g, 120) - normal).abs() < 0.001,
            "buffed before two seconds"
        );
        assert!(!g.field.lines.iter().any(|l| l.kind == "homework_pulse"));
        hit(g, 129);
        assert!(
            g.field.lines.iter().any(|l| {
                l.kind == "homework_pulse" && l.width == 330. && l.until == 129 + HZ / 2
            })
        );
        let ally = &g.enemies[1];
        assert!(g.field.lines.iter().any(|l| {
            l.kind == "homework_link" && l.end == [ally.x, ally.y] && l.until == 129 + HZ / 4
        }));
    }
    let single = hit(&mut one, 175);
    let two = hit(&mut both, 175);
    // Not additive: two living sources have the same effect as one.
    assert!(
        (single / normal - 1.35).abs() < 0.001,
        "normal {normal}, single {single}"
    );
    assert!((two - single).abs() < 0.001);
    let first = both.enemies[0].id;
    let second = both.enemies[2].id;
    both.enemies[0].hp = 0.;
    both.split_mobs();
    assert!(!both.field.lines.iter().any(|l| l.source == Some(first)));
    assert!(both.field.lines.iter().any(|l| l.source == Some(second)));
    let remaining = hit(&mut both, 230);
    assert!((remaining - single).abs() < 0.001);
    both.enemies[2].hp = 0.;
    both.split_mobs();
    let cleared = hit(&mut both, 285);
    assert!((cleared - normal).abs() < 0.001);

    one.enemies[0].y = 2500.;
    hit(&mut one, 257);
    let left_area = hit(&mut one, 320);
    assert!((left_area - normal).abs() < 0.001);
    evidence(
        "homework-pulse.json",
        json!({
            "hz":HZ, "normal":normal, "single":single, "two":two,
            "remaining":remaining, "cleared":cleared, "left_area":left_area
        }),
    );
}

#[test]
fn homework_escorts_a_fighter_and_accelerates_it() {
    fn setup() -> Game {
        let mut g = lab("homework");
        (g.enemies[0].x, g.enemies[0].y) = (1800., 2050.);
        let roster = campaign::roster()
            .iter()
            .position(|t| t.key == "reptiloid")
            .unwrap();
        g.spawn_profile(roster, [2120., 2050.]);
        g.players.get_mut(&1).unwrap().spawn([1500., 2050.]);
        g
    }
    let mut escort = setup();
    escort.tick = 1;
    escort.act_mobs();
    let toward_ally = escort.enemies[0].x - 1800.;
    assert!(toward_ally > 0., "the fighter is east, the player is west");
    escort.enemies[1].x = 1990.;
    escort.tick = 25;
    let x = escort.enemies[0].x;
    escort.act_mobs();
    assert_eq!(escort.enemies[0].x, x, "hold within the escort radius");
    escort.enemies[1].hp = 0.;
    escort.tick = 49;
    escort.act_mobs();
    let alone = x - escort.enemies[0].x;
    assert!((alone / toward_ally - 0.7).abs() < 0.001);

    let moved = |with_source: bool| {
        let mut g = setup();
        g.enemies[0].speed = 0.;
        if !with_source {
            g.enemies[0].hp = 0.;
        }
        for tick in [1, 129] {
            g.tick = tick;
            g.act_mobs();
        }
        g.tick = 130;
        let x = g.enemies[1].x;
        g.act_mobs();
        x - g.enemies[1].x
    };
    let normal = moved(false);
    let buffed = moved(true);
    assert!(normal > 0.);
    assert!((buffed / normal - 1.14).abs() < 0.001);
    evidence(
        "homework-escort.json",
        json!({
            "hz":HZ, "step_toward_ally":toward_ally, "step_alone":alone,
            "fighter_step":normal, "fighter_buffed_step":buffed
        }),
    );
}

#[test]
fn sandbox_replays_every_final_exam_attack_and_phase() {
    let mut g = room("campus", Mode::Sandbox, 2);
    let command = |enemy: &str, phase, attack| {
        serde_json::from_value(json!({
            "op":"scenario","case":{"map":"campus","count":1,"wave":36,
                "difficulty":1,"enemy":enemy,"trace":true,"seed":211,
                "phase":phase,"attack":attack}
        }))
        .unwrap()
    };
    let start = g.session;
    assert_eq!(
        g.command(2, start, command("chistoe_zlo", 7, 0)),
        Err("host_only")
    );
    assert_eq!(
        g.command(1, start, command("chistoe_zlo", 8, 0)),
        Err("invalid_scenario")
    );
    assert_eq!(
        g.command(1, start, command("chistoe_zlo", 0, 20)),
        Err("invalid_scenario")
    );
    assert_eq!(
        g.command(1, start, command("shizik", 3, 0)),
        Err("invalid_scenario")
    );
    assert_eq!(
        g.session, start,
        "rejected requests must not reset the game"
    );
    let mut rows = Vec::new();
    for (phase, attack) in (0..20).map(|k| (k % 8, k)) {
        let mut results = Vec::new();
        for _ in 0..2 {
            g.command(1, g.session, command("chistoe_zlo", phase, attack))
                .unwrap();
            assert!(g.threats.is_empty() && g.bullets.is_empty());
            for _ in 0..8 {
                g.step();
            }
            assert!(
                !g.threats.is_empty() || !g.bullets.is_empty(),
                "attack {attack}"
            );
            let report = g.lab_report(1, g.session).unwrap();
            let events = report["events"].as_array().unwrap();
            let casts: Vec<_> = events.iter().filter(|e| e["kind"] == "exam_cast").collect();
            assert_eq!(casts.len(), 1);
            assert_eq!(casts[0]["tick"], 1);
            assert_eq!(casts[0]["target"], attack);
            assert_eq!(casts[0]["amount"].as_f64(), Some(phase as f64));
            results
                .push(json!({"events":events,"threats":g.threats.len(),"bullets":g.bullets.len()}));
        }
        assert_eq!(results[0], results[1]);
        rows.push(json!({"phase":phase,"attack":attack,"result":results.remove(0)}));
    }
    evidence("exam-isolated.json", json!(rows));
}

#[test]
fn simultaneous_teacher_warnings_keep_their_source_and_snapshot_target() {
    let mut cases = Vec::new();
    for (i, profile) in campaign::roster().iter().take(9).enumerate() {
        let mut g = room("campus", Mode::Sandbox, 2);
        let cmd = json!({
            "op":"scenario","case":{"map":"campus","count":1,"wave":36,
                "difficulty":1,"enemy":profile.key,"trace":true,"seed":211,
                "phase":0,"attack":if i == 8 {9} else {0}}
        });
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        g.map.rects.clear();
        let point = [1800., 2050.];
        let near = [1950., 2050.];
        g.enemies[0].x = point[0];
        g.enemies[0].y = point[1];
        g.spawn_profile(i, point);
        let ids = [g.enemies[0].id, g.enemies[1].id];
        g.players.get_mut(&1).unwrap().spawn(near);
        g.players.get_mut(&2).unwrap().spawn([2750., 2050.]);
        g.step();
        let warnings = |game: &Game, source| {
            game.threats
                .iter()
                .filter(|t| t.source == source)
                .map(|t| (t.id, t.x, t.y, t.active))
                .collect::<Vec<_>>()
        };
        let first = warnings(&g, ids[0]);
        let second = warnings(&g, ids[1]);
        assert!(!first.is_empty() && !second.is_empty(), "{}", profile.key);
        assert!(second.iter().any(|t| [t.1, t.2] == near), "{}", profile.key);
        let far_marked = second.iter().any(|t| [t.1, t.2] == [2750., 2050.]);
        // Starets's secondary personal markers reach the whole arena, as in
        // the original Python if/else ability. Primary aim is still nearby.
        assert_eq!(far_marked, i == 3, "{}", profile.key);
        let far_hp = g.players[&2].hp;
        g.players.get_mut(&1).unwrap().hp = 0.;
        g.enemies.iter_mut().find(|e| e.id == ids[0]).unwrap().hp = 0.;
        g.step();
        assert!(warnings(&g, ids[0]).is_empty(), "{}", profile.key);
        assert_eq!(warnings(&g, ids[1]), second, "{}", profile.key);
        let until = second.iter().map(|t| t.3).max().unwrap();
        while g.tick < until {
            g.step();
        }
        let far_loss = far_hp - g.players[&2].hp;
        if far_marked {
            assert!(far_loss > 0., "{}", profile.key);
        } else {
            assert_eq!(far_loss, 0., "{}", profile.key);
        }
        cases.push(json!({"teacher":profile.key,"cancelled_source":ids[0],
            "remaining_source":ids[1],"cancelled_count":first.len(),
            "remaining_count":second.len(),"active_tick":until,"far_player_distance":950,
            "far_marked":far_marked,"far_player_hp_loss":far_loss}));
    }
    evidence("simultaneous-teacher-warnings.json", json!(cases));
}

#[test]
fn all_teacher_projectile_families_hit_in_open_space_but_stop_on_a_wall() {
    fn scene(profile: &str, final_exam: bool, wall: bool) -> (f32, u32, usize) {
        let mut g = room("campus", Mode::Sandbox, 1);
        let cmd = json!({
            "op":"scenario","case":{"map":"campus","count":1,"wave":36,
                "difficulty":1,"enemy":profile,"trace":true,"seed":211,
                "phase":0,"attack":if final_exam { 0 } else { 1 }}
        });
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        g.map.rects.clear();
        let point = [1800., 2050.];
        [g.enemies[0].x, g.enemies[0].y] = point;
        g.players.get_mut(&1).unwrap().spawn([1950., 2050.]);
        let source = g.enemies[0].id;
        g.tick = 1;
        g.campaign_attacks();
        let family_size = g.bullets.iter().filter(|b| b.owner == source).count();
        let first = g
            .bullets
            .iter()
            .find(|b| b.owner == source && b.kind == "hostile")
            .unwrap();
        let speed = first.vx.hypot(first.vy);
        let heading = [first.vx / speed, first.vy / speed];
        let origin = [first.x, first.y];
        let round = first.id;
        let point_on_ray = |d: f32| [origin[0] + heading[0] * d, origin[1] + heading[1] * d];
        g.players.get_mut(&1).unwrap().spawn(point_on_ray(140.));
        // Keep only this real round so the observation describes the same shot.
        g.bullets.retain(|b| b.id == round);
        if wall {
            let [x, y] = point_on_ray(70.);
            let c = g.map.cell;
            g.map
                .rects
                .push([(x - 16.) / c, (y - 16.) / c, 32. / c, 32. / c]);
        }
        let hp = g.players[&1].hp;
        while g.tick < 120 && !g.bullets.is_empty() {
            g.tick += 1;
            g.projectiles();
        }
        assert!(g.bullets.is_empty(), "{profile}, cover {wall}");
        (hp - g.players[&1].hp, g.tick, family_size)
    }

    let mut rows = Vec::new();
    for (i, profile) in campaign::roster().iter().take(9).enumerate() {
        let clear = scene(profile.key, i == 8, false);
        let covered = scene(profile.key, i == 8, true);
        assert!(clear.0 > 0., "{}", profile.key);
        assert_eq!(covered.0, 0., "{}", profile.key);
        assert!(covered.1 < clear.1, "{}", profile.key);
        assert_eq!(clear.2, covered.2, "{}", profile.key);
        rows.push(json!({
            "teacher":profile.key, "rounds_in_authored_volley":clear.2,
            "clear_hit_tick":clear.1, "clear_hp_loss":clear.0,
            "wall_stopped_tick":covered.1, "wall_hp_loss":covered.0
        }));
    }
    evidence("teacher-projectile-cover.json", json!(rows));
}

#[test]
fn teacher_movement_phases_follow_distinct_paths_and_respect_body_clearance() {
    fn path(key: &str, phase: u32, wall: bool) -> Vec<[f32; 2]> {
        let mut g = lab(key);
        g.map.rects.clear();
        let start = [1800., 2050.];
        [g.enemies[0].x, g.enemies[0].y] = start;
        let r = g.enemies[0].r;
        g.players.get_mut(&1).unwrap().spawn([2110., 2050.]);
        let case = g.scenario.as_mut().unwrap();
        case.attack = Some(0);
        case.phase = phase;
        if wall {
            let c = g.map.cell;
            let x = start[0] + r + 4.;
            g.map.rects.push([x / c, 1700. / c, 24. / c, 700. / c]);
        }
        let mut samples = vec![start];
        for t in 1..=144 {
            g.tick = t;
            g.campaign_attacks();
            let e = &g.enemies[0];
            assert!(g.map.free(e.x, e.y, r), "{key} phase {phase} tick {t}");
            if wall {
                assert!(e.x < start[0] + r + 4., "{key} crossed cover");
            }
            if matches!(t, 24 | 48 | 80 | 104 | 144) {
                samples.push([e.x, e.y]);
            }
        }
        samples
    }

    let mut rows = vec![];
    for profile in campaign::roster().iter().take(7) {
        let a = path(profile.key, 0, false);
        let b = path(profile.key, 1, false);
        let difference = a
            .iter()
            .zip(&b)
            .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
            .fold(0., f32::max);
        assert!(difference > 3., "{} phases repeated the path", profile.key);
        let cover = path(profile.key, 1, true);
        rows.push(json!({"teacher":profile.key,"phase0":a,"phase1":b,
            "phase1_with_wall":cover,"max_phase_difference":difference}));
    }
    evidence("teacher-movement-phases.json", json!(rows));
}

#[test]
fn targeted_teacher_zones_behind_cover_require_movement_instead_of_waiting() {
    fn trial(key: &str, kind: u32, move_sideways: bool) -> (f32, u32, f32) {
        let mut g = lab(key);
        g.map.rects.clear();
        [g.enemies[0].x, g.enemies[0].y] = [1800., 2050.];
        let source = g.enemies[0].id;
        let point = [2120., 2050.];
        g.players.get_mut(&1).unwrap().spawn(point);
        let c = g.map.cell;
        g.map.rects.push([1960. / c, 1700. / c, 32. / c, 700. / c]);
        g.scenario.as_mut().unwrap().attack = Some(kind);
        g.tick = 1;
        g.campaign_attacks();
        g.threats
            .retain(|t| t.source == source && [t.x, t.y] == point);
        assert_eq!(g.threats.len(), 1, "{key}: target behind solid cover");
        let active = g.threats[0].active;
        g.bullets.clear();
        g.scenario.as_mut().unwrap().stationary = true;
        let hp = g.players[&1].hp;
        while g.tick < active {
            if move_sideways {
                let p = g.players.get_mut(&1).unwrap();
                p.last_input = g.tick;
                p.dir = [0., if p.y - point[1] < 130. { 1. } else { 0. }];
            }
            g.step();
        }
        (hp - g.players[&1].hp, active, g.players[&1].y - point[1])
    }

    let mut rows = vec![];
    for (i, profile) in campaign::roster().iter().take(9).enumerate() {
        let kind = if i == 8 { 9 } else { 0 };
        let still = trial(profile.key, kind, false);
        let dodge = trial(profile.key, kind, true);
        assert!(still.0 > 0., "{}", profile.key);
        assert_eq!(dodge.0, 0., "{}", profile.key);
        assert_eq!(still.1, dodge.1, "{}", profile.key);
        assert!(dodge.2 >= 125., "{}", profile.key);
        rows.push(json!({"teacher":profile.key,"active":still.1,
            "idle_hp_loss":still.0,"dodge_hp_loss":dodge.0,"side_distance":dodge.2}));
    }
    evidence("teacher-zone-behind-cover.json", json!(rows));
}

#[test]
fn exam_radial_volley_cannot_hit_a_player_at_its_center_on_the_first_tick() {
    for kind in [0, 1, 4, 7, 10, 11, 14, 16, 18, 19] {
        let mut g = lab("chistoe_zlo");
        g.map.rects.clear();
        let point = [1800., 2050.];
        [g.enemies[0].x, g.enemies[0].y] = point;
        g.players.get_mut(&1).unwrap().spawn(point);
        g.scenario.as_mut().unwrap().attack = Some(kind);
        let hp = g.players[&1].hp;
        g.tick = 1;
        g.campaign_attacks();
        assert!(!g.bullets.is_empty());
        for b in &g.bullets {
            let clear = (b.x - point[0]).hypot(b.y - point[1]);
            assert!(clear > b.r + R, "kind={kind}, separation={clear}");
            assert!(g.map.free(b.x, b.y, b.r));
        }
        g.tick = 2;
        g.projectiles();
        assert_eq!(g.players[&1].hp, hp, "kind={kind}");

        let mut g = lab("chistoe_zlo");
        g.map.rects.clear();
        [g.enemies[0].x, g.enemies[0].y] = point;
        g.players
            .get_mut(&1)
            .unwrap()
            .spawn([point[0] + 200., point[1]]);
        g.scenario.as_mut().unwrap().attack = Some(kind);
        g.tick = 1;
        g.campaign_attacks();
        assert!(!g.bullets.is_empty());
        assert!(g.bullets.iter().all(|b| [b.x, b.y] == point));
    }
}

#[test]
fn natural_exam_radial_cast_warns_for_half_a_second_without_damage_or_delay() {
    fn setup() -> Game {
        let mut g = lab("chistoe_zlo");
        let point = [1800., 2050.];
        assert!(g.map.free(point[0], point[1], g.enemies[0].r));
        [g.enemies[0].x, g.enemies[0].y] = point;
        g.players.get_mut(&1).unwrap().spawn([1820., 2050.]);
        // Isolate the ordinary second scheduled attack (kind 7).
        g.tick = 32;
        g
    }
    let mut g = setup();
    let hp = g.players[&1].hp;
    let base = g.objectives[0].hp;
    g.step();
    assert_eq!(g.tick, 33);
    assert_eq!(g.threats.len(), 1);
    let warning = &g.threats[0];
    let id = warning.id;
    assert_eq!(warning.source, g.enemies[0].id);
    assert_eq!(warning.active, 65);
    assert_eq!(warning.fade, 65);
    assert_eq!(warning.end, 65);
    assert_eq!(warning.damage, 0.);
    assert!(warning.follow_source && !warning.hits_objectives);
    assert!(warning.r > g.enemies[0].r);
    assert!(g.bullets.is_empty());
    let mut welcome = g.welcome(1);
    welcome["card"] = json!({"id":"IX","name":"Чистое зло","effect":"Предупреждение перед залпом",
        "before":0,"after":0.5,"rarity":"BOSS"});
    let mut snap = g.snapshot();
    snap["replay_label"] = json!("warning");
    let mut frames = vec![welcome, snap];
    for seq in 1..=31 {
        g.command(
            1,
            g.session,
            serde_json::from_value(json!({"op":"input","seq":seq,"dx":1,"dy":0,
                "angle":0,"fire":false,"reload":false}))
            .unwrap(),
        )
        .unwrap();
        g.step();
        assert_eq!(g.players[&1].hp, hp);
        assert_eq!(g.objectives[0].hp, base);
        assert!(g.bullets.is_empty());
        assert_eq!(g.threats[0].id, id);
        assert_eq!(
            (g.threats[0].x, g.threats[0].y),
            (g.enemies[0].x, g.enemies[0].y)
        );
    }
    let p = &g.players[&1];
    let e = &g.enemies[0];
    assert!((p.x - e.x).hypot(p.y - e.y) > e.r + R);
    g.step();
    assert_eq!(g.tick, 65);
    assert!(g.threats.iter().all(|t| t.id != id));
    assert_eq!(g.bullets.len(), 9);
    assert!(g.bullets.iter().all(|b| b.kind == "hostile"));
    assert!(
        g.journal
            .events
            .iter()
            .any(|e| e.kind == "exam_cast" && e.tick == 65 && e.target == 7)
    );
    let mut snap = g.snapshot();
    snap["replay_label"] = json!("release");
    frames.push(snap);
    evidence("exam-radial-warning-replay.json", json!(frames));
    let mut canceled = setup();
    canceled.step();
    let id = canceled.threats[0].id;
    canceled.enemies[0].hp = 0.;
    canceled.step();
    assert!(canceled.threats.is_empty());
    assert!(
        canceled
            .journal
            .events
            .iter()
            .any(|e| e.kind == "cancel" && e.actor == id)
    );
}

#[test]
fn exam_cross_allows_each_class_to_escape_along_real_map_walls() {
    fn scene(map: &str, player: u32, evade: bool) -> Value {
        let mut g = room(map, Mode::Sandbox, 8);
        let cmd = json!({
            "op":"scenario","case":{"map":map,"count":1,"wave":36,
                "difficulty":1,"enemy":"chistoe_zlo","trace":true,"seed":211,
                "phase":0,"attack":9}
        });
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        let range = g.enemies[0].r;
        let (point, boss, dx) = (400..g.map.w as u32 - 400)
            .step_by(24)
            .find_map(|x| {
                (400..g.map.h as u32 - 400).step_by(24).find_map(|y| {
                    let (x, y) = (x as f32, y as f32);
                    [-1., 1.].into_iter().find_map(|sign| {
                        let free = |d: f32| g.map.free(x + sign * d, y, R);
                        if free(-40.) || !(0..=140).step_by(4).all(|d| free(d as f32)) {
                            return None;
                        }
                        [-200., 200.]
                            .into_iter()
                            .find(|by| g.map.free(x, y + by, range))
                            .map(|by| ([x, y], [x, y + by], sign))
                    })
                })
            })
            .expect("a room-side escape corridor");
        [g.enemies[0].x, g.enemies[0].y] = boss;
        for p in g.players.values_mut() {
            if p.id == player {
                p.spawn(point);
            } else {
                p.hp = 0.;
                p.online = false;
            }
        }
        let source = g.enemies[0].id;
        let hp = g.players[&player].hp;
        let mut samples = Vec::new();
        g.step();
        let center_warning = g
            .threats
            .iter()
            .find(|t| t.source == source && [t.x, t.y] == point)
            .unwrap();
        let active = center_warning.active;
        let fade = center_warning.fade;
        for tick in 2..fade {
            if evade {
                let x = g.players[&player].x;
                let travel = (x - point[0]).abs();
                let cmd = json!({
                    "op":"input","seq":tick,"dx":if travel < 126. { dx } else { 0. },
                    "dy":0,"angle":0,"fire":false,"reload":false
                });
                g.command(player, g.session, serde_json::from_value(cmd).unwrap())
                    .unwrap();
            }
            g.step();
            let p = &g.players[&player];
            assert!(g.map.free(p.x, p.y, R));
            if [2, 20, 40, active - 1, active, fade - 1].contains(&tick) {
                samples.push([tick as f32, p.x, p.y]);
            }
        }
        let loss = hp - g.players[&player].hp;
        if evade {
            assert_eq!(loss, 0., "{map} {}", CLASSES[player as usize - 1]);
            assert!((g.players[&player].x - point[0]).abs() > 85. + R);
        } else {
            assert!(loss > 0., "{map} {}", CLASSES[player as usize - 1]);
        }
        json!({"point":point,"boss":boss,"direction":dx,"first_damage_tick":active,
            "fade_tick":fade,"loss":loss,"samples":samples})
    }
    let mut cases = Vec::new();
    for map in ["campus", "twin", "complex"] {
        for (i, class) in CLASSES.iter().enumerate() {
            let id = (i + 1) as u32;
            cases.push(json!({"map":map,"class":class,"attack":9,
                "stay":scene(map,id,false),"move":scene(map,id,true)}));
        }
    }
    evidence("exam-cross-wall-routes.json", json!(cases));
}

#[test]
#[ignore = "survey each exam attack near real cover with ordinary movement"]
fn survey_exam_routes_against_individual_attacks_at_real_walls() {
    fn trial(map: &str, attack: u32, route: Option<(f32, f32)>) -> Value {
        let mut g = room(map, Mode::Sandbox, 1);
        let cmd = json!({
            "op":"scenario","case":{"map":map,"count":1,"wave":36,"difficulty":1,
                "enemy":"chistoe_zlo","trace":true,"seed":211,"phase":0,"attack":attack}
        });
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        let point = match map {
            "complex" => [640., 1408.],
            _ => [472., 928.],
        };
        let r = g.enemies[0].r;
        let boss = [-200., 200.]
            .into_iter()
            .map(|dy| [point[0], point[1] + dy])
            .find(|&[x, y]| g.map.free(x, y, r))
            .expect("one open point for IX");
        [g.enemies[0].x, g.enemies[0].y] = boss;
        let p = g.players.get_mut(&1).unwrap();
        p.class = Some(5);
        p.spawn(point);
        g.step();
        let threat_count = g.threats.len();
        let bullet_count = g.bullets.len();
        let end = g
            .threats
            .iter()
            .map(|t| t.fade)
            .chain(g.bullets.iter().map(|b| b.expires))
            .max()
            .unwrap_or(1);
        for tick in 2..=end {
            if let Some((angle, distance)) = route {
                let p = &g.players[&1];
                let walk = (p.x - point[0]).hypot(p.y - point[1]) < distance;
                let [dx, dy] = if walk {
                    [angle.cos(), angle.sin()]
                } else {
                    [0., 0.]
                };
                let cmd = json!({
                    "op":"input","seq":tick,"dx":dx,"dy":dy,"angle":0,"fire":false,"reload":false
                });
                g.command(1, g.session, serde_json::from_value(cmd).unwrap())
                    .unwrap();
            }
            g.step();
            let p = &g.players[&1];
            assert!(g.map.free(p.x, p.y, R));
            if p.hp <= 0. {
                break;
            }
        }
        let p = &g.players[&1];
        let loss: f32 = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "player_hit" && e["target"] == 1)
            .filter_map(|e| e["amount"].as_f64())
            .map(|d| d as f32)
            .sum();
        json!({"point":point,"boss":boss,"route":route,"end":[p.x,p.y],
            "tested_through":g.tick,"bullets":bullet_count,"zones":threat_count,"loss":loss})
    }

    let mut cases = Vec::new();
    for map in ["campus", "twin", "complex"] {
        for attack in 0..20 {
            let still = trial(map, attack, None);
            let safe = [130., 200., 290.]
                .into_iter()
                .flat_map(|d| (0..8).map(move |a| (a as f32 * std::f32::consts::FRAC_PI_4, d)))
                .map(|route| trial(map, attack, Some(route)))
                .find(|row| row["loss"].as_f64() == Some(0.) && row["point"] != row["end"]);
            cases.push(json!({"map":map,"attack":attack,"still":still,"safe_route":safe}));
        }
    }
    assert_eq!(cases.len(), 60);
    evidence("exam-individual-routes.json", json!(cases));
}

#[test]
#[ignore = "survey overlapping exam groups with a normal-input dodge bot"]
fn survey_exam_contiguous_groups_on_real_maps() {
    fn choose_direction(g: &Game, anchor: [f32; 2]) -> [f32; 2] {
        let p = &g.players[&1];
        let class = p.class.unwrap();
        let stride = SPEED[class] / HZ as f32 * p.speed(g.tick) * p.mobility(g.tick);
        let visible: Vec<_> = g
            .bullets
            .iter()
            .filter(|b| b.kind == "hostile" && (b.x - p.x).hypot(b.y - p.y) < 330.)
            .collect();
        let mut best = (f32::INFINITY, [0., 0.]);
        for dir in (0..=16).map(|k| {
            if k == 16 {
                return [0., 0.];
            }
            let a = k as f32 * std::f32::consts::TAU / 16.;
            [a.cos(), a.sin()]
        }) {
            let (mut x, mut y) = (p.x, p.y);
            let mut cost = if dir == [0., 0.] { 0. } else { 1. };
            for dt in 1..=28 {
                let t = g.tick + dt;
                if g.map.free(x + dir[0] * stride, y, R) {
                    x += dir[0] * stride;
                }
                if g.map.free(x, y + dir[1] * stride, R) {
                    y += dir[1] * stride;
                }
                if dt % 2 != 0 {
                    continue;
                }
                for hazard in &g.threats {
                    let until = hazard.active.saturating_sub(t);
                    let release_warning = hazard.fade == hazard.active && g.tick < hazard.active;
                    if (t < hazard.fade || release_warning) && until <= 38 {
                        let space = (x - hazard.x).hypot(y - hazard.y) - hazard.r - R;
                        if space < 24. {
                            cost += (24. - space) * if until == 0 { 14. } else { 0.35 };
                        }
                    }
                }
                for b in &visible {
                    if t < b.expires {
                        let dt = dt as f32 / HZ as f32;
                        let bx = b.x + b.vx * dt;
                        let by = b.y + b.vy * dt;
                        let space = (x - bx).hypot(y - by) - R - b.r;
                        if space < 18. {
                            cost += (18. - space) * (1. + if space < 0. { 6. } else { 0. });
                        }
                    }
                }
            }
            cost += (x - anchor[0]).hypot(y - anchor[1]) * 0.025;
            if cost < best.0 {
                best = (cost, dir);
            }
        }
        best.1
    }

    fn trial(map: &str, class: usize, evade: bool, seconds: u32) -> Value {
        let mut g = room(map, Mode::Sandbox, 1);
        let case = json!({
            "op":"scenario","case":{"map":map,"count":1,"wave":36,"difficulty":1,
                "enemy":"chistoe_zlo","trace":true,"seed":211}
        });
        g.command(1, g.session, serde_json::from_value(case).unwrap())
            .unwrap();
        let anchor = match map {
            "complex" => [640., 1408.],
            _ => [472., 928.],
        };
        let r = g.enemies[0].r;
        let boss = [-200., 200.]
            .into_iter()
            .map(|dy| [anchor[0], anchor[1] + dy])
            .find(|&[x, y]| g.map.free(x, y, r))
            .expect("one open point for IX");
        [g.enemies[0].x, g.enemies[0].y] = boss;
        let p = g.players.get_mut(&1).unwrap();
        p.class = Some(class);
        p.spawn(anchor);
        let mut samples = vec![];
        let mut previous = [0., 0.];
        let end = seconds * HZ;
        for tick in 1..=end {
            if evade && tick % 4 == 2 {
                previous = choose_direction(&g, anchor);
            }
            let cmd = json!({
                "op":"input","seq":tick,"dx":previous[0],"dy":previous[1],
                "angle":0,"fire":false,"reload":false
            });
            g.command(1, g.session, serde_json::from_value(cmd).unwrap())
                .unwrap();
            g.step();
            let p = &g.players[&1];
            assert!(g.map.free(p.x, p.y, R));
            if tick % HZ == 0 || p.hp <= 0. {
                samples.push([g.tick as f32, p.x, p.y, p.hp]);
            }
            if p.hp <= 0. {
                break;
            }
        }
        let trace = g.journal.trace.as_ref().unwrap();
        let hits: Vec<_> = trace
            .iter()
            .filter(|e| e["kind"] == "player_hit" && e["target"] == 1)
            .map(|e| json!([e["tick"], e["amount"]]))
            .collect();
        let casts: Vec<_> = trace
            .iter()
            .filter(|e| e["kind"] == "exam_cast")
            .map(|e| json!([e["tick"], e["target"], e["amount"]]))
            .collect();
        json!({"start":anchor,"boss":boss,"samples":samples,"hits":hits,"casts":casts,
            "survived":g.players[&1].hp>0.,"tested_through":g.tick})
    }

    let seconds =
        std::env::var("EXAM_ROUTE_SECONDS").map_or(22, |value| value.parse::<u32>().unwrap());
    assert!((22..=180).contains(&seconds));
    let mut cases = vec![];
    for map in ["campus", "twin", "complex"] {
        for (i, class) in CLASSES.iter().enumerate() {
            cases.push(json!({"map":map,"class":class,"seconds":seconds,
                "still":trial(map,i,false,seconds),"move":trial(map,i,true,seconds)}));
        }
    }
    assert_eq!(cases.len(), 24);
    evidence("exam-contiguous-groups.json", json!(cases));
}

#[test]
fn imaginary_alternates_wall_phasing_contact_and_resistance() {
    fn scene(physical: bool, wall: bool) -> (f32, f32, f32, f32) {
        let mut g = lab("imaginary");
        g.map.rects.clear();
        let [x, y] = [1800., 2050.];
        if wall {
            let cell = g.map.cell;
            g.map
                .rects
                .push([(x + 20.) / cell, (y - 100.) / cell, 20. / cell, 200. / cell]);
        }
        let starting_age = if physical { 154 } else { 0 };
        g.tick = starting_age;
        if !wall {
            g.scenario.as_mut().unwrap().attack = Some(0);
        }
        let e = &mut g.enemies[0];
        (e.x, e.y, e.hp, e.max_hp) = (x, y, 1000., 1000.);
        let p = g.players.get_mut(&1).unwrap();
        p.spawn([x + if wall { 320. } else { 26. }, y]);
        let player_hp = p.hp;
        for _ in 0..if wall { 40 } else { 1 } {
            g.step();
        }
        assert_eq!(
            g.snapshot()["enemies"][0]["spectral"]
                .as_bool()
                .unwrap_or(false),
            !physical
        );
        let e = &mut g.enemies[0];
        let before = e.hp;
        e.impact(g.tick, 1, 10., &mut g.journal);
        let shot_power = g
            .bullets
            .iter()
            .find(|shot| shot.owner == e.id)
            .map_or(0., |shot| shot.flight.power);
        (
            e.x - x,
            player_hp - g.players[&1].hp,
            before - e.hp,
            shot_power,
        )
    }
    let phased = scene(false, true);
    let solid = scene(true, true);
    assert!(
        phased.0 > 52. && solid.0 <= 8.001,
        "{phased:?} vs {solid:?}"
    );
    let contact_phased = scene(false, false);
    let contact_solid = scene(true, false);
    assert!(contact_solid.1 > 0.);
    assert_eq!(contact_phased.1, 0.);
    assert_eq!((phased.2, solid.2), (5., 10.));
    assert!((contact_phased.3 - 7.2).abs() < 0.001, "{contact_phased:?}");
    assert_eq!(contact_solid.3, 12.);
    evidence(
        "imaginary-phases.json",
        json!({
            "ghost_wall_advance":phased.0,"physical_wall_advance":solid.0,
            "ghost_contact_loss":contact_phased.1,"physical_contact_loss":contact_solid.1,
            "ghost_received_loss":phased.2,"physical_received_loss":solid.2,
            "ghost_shot_power":contact_phased.3,"physical_shot_power":contact_solid.3
        }),
    );
}

#[test]
fn imaginary_materializes_outside_a_wall_and_uses_its_own_spawn_clock() {
    let mut g = lab("imaginary");
    let [x, y] = [1800., 2050.];
    let cell = g.map.cell;
    g.map.rects = vec![[
        (x + 20.) / cell,
        (y - 100.) / cell,
        400. / cell,
        200. / cell,
    ]];
    g.enemies.clear();
    let idx = campaign::roster()
        .iter()
        .position(|e| e.key == "imaginary")
        .unwrap();
    g.spawn_profile(idx, [x, y]);
    g.players.get_mut(&1).unwrap().spawn([x + 540., y]);
    for _ in 0..154 {
        g.step();
    }
    assert!(g.enemies[0].spectral);
    assert!(!g.map.free(g.enemies[0].x, g.enemies[0].y, g.enemies[0].r));
    g.spawn_profile(idx, [x, y + 145.]);
    let first = g.enemies[0].id;
    let second = g.enemies[1].id;
    g.step();
    assert_eq!(g.tick, 155);
    assert_eq!([g.enemies[0].id, g.enemies[1].id], [first, second]);
    assert!(!g.enemies[0].spectral && g.enemies[1].spectral);
    assert!(g.map.free(g.enemies[0].x, g.enemies[0].y, g.enemies[0].r));
    assert!(g.enemies[0].x < x + 20.);
    while g.tick < 309 {
        g.step();
    }
    assert!(g.enemies[0].spectral && !g.enemies[1].spectral);
}

#[test]
fn sandbox_replays_accepted_inputs() {
    let mut g = lab("resistor");
    g.command(
        1,
        g.session,
        Level {
            player: 1,
            talent: "spammer.wave.014".into(),
            level: 1,
            prepare: true,
        },
    )
    .unwrap();
    for seq in 1..=12 {
        let p = &g.players[&1];
        let angle = (g.enemies[0].y - p.y).atan2(g.enemies[0].x - p.x);
        let cmd =
            json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":angle,"fire":true,"reload":seq==6});
        g.command(1, g.session, serde_json::from_value(cmd.clone()).unwrap())
            .unwrap();
        assert_eq!(
            g.command(1, g.session, serde_json::from_value(cmd).unwrap()),
            Err("invalid_input")
        );
        for _ in 0..8 {
            g.step();
        }
    }
    let log = g.lab_report(1, g.session).unwrap();
    assert_eq!(log["inputs"].as_array().unwrap().len(), 13);
    assert!(
        log["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "impact")
    );
    evidence("input-replay.json", log.clone());
    let mut other = lab("resistor");
    for event in log["inputs"].as_array().unwrap() {
        while other.tick < event["tick"].as_u64().unwrap() as u32 {
            other.step();
        }
        other
            .command(
                1,
                other.session,
                serde_json::from_value(event["command"].clone()).unwrap(),
            )
            .unwrap();
    }
    while other.tick < g.tick {
        other.step();
    }
    assert_eq!(other.lab_report(1, other.session).unwrap(), log);
    assert_eq!(g.packet(), other.packet());
}
#[test]
fn contact_and_hypnosis() {
    let mut g = lab("reptiloid");
    let p = &g.players[&1];
    g.enemies[0].x = p.x;
    g.enemies[0].y = p.y;
    for _ in 0..HZ {
        g.step();
    }
    let hits = || {
        g.journal
            .events
            .iter()
            .filter(|e| e.kind == "player_hit")
            .map(|e| e.tick)
            .collect::<Vec<_>>()
    };
    assert_eq!(hits(), [1, 53]);
    let hp = g.players[&1].hp;
    assert!(hp < 100.);
    g.enemies[0].signal.until = 3 * HZ;
    for _ in 0..HZ {
        g.step();
    }
    assert!(g.players[&1].hp >= hp);
}
fn bullet(g: &mut Game, x: f32, y: f32, dx: f32) {
    g.next += 1;
    g.bullets.push(Bullet {
        owner: g.enemies[0].id,
        id: g.next,
        kind: "hostile",
        x,
        y,
        r: 5.,
        vx: dx * HZ as f32,
        vy: 0.,
        ignore: None,
        expires: 1000,
        flight: Default::default(),
    });
    g.projectiles();
}
#[test]
fn first_hostile_contact() {
    for first in [true, false] {
        let mut g = lab("ufo");
        let (x, y) = (g.objectives[0].x, g.objectives[0].y);
        let p = g.players.get_mut(&1).unwrap();
        p.x = if first { x - 85. } else { x + 85. };
        p.y = y;
        bullet(&mut g, x - 130., y, 270.);
        assert!(g.bullets.is_empty());
        assert_eq!(g.players[&1].hp < 100., first);
        assert_eq!(g.objectives[0].hp < DEV_MAX, !first);
    }
    let mut g = lab("ufo");
    let (x, y) = (g.objectives[0].x, g.objectives[0].y);
    let c = g.map.cell;
    g.map
        .rects
        .push([(x - 80.) / c, (y - 25.) / c, 10. / c, 50. / c]);
    bullet(&mut g, x - 120., y, 250.);
    assert_eq!(g.objectives[0].hp, DEV_MAX);
}
#[test]
fn offline_objective_ledger_identifies_projectile_after_its_owner_dies() {
    fn shot(trace: bool) -> (Game, u32, u32, f32) {
        let mut g = lab("ufo");
        let (x, y) = (g.objectives[0].x, g.objectives[0].y);
        g.map.rects.clear();
        g.players.get_mut(&1).unwrap().spawn([x + 300., y]);
        g.objectives[0].armor = 20.;
        g.objectives[0].reduction = 0.1;
        g.objectives[0].protection.shield = 3.;
        let hp = g.objectives[0].hp;
        if trace {
            g.start_offline_objective_trace();
        }
        let owner = g.enemies[0].id;
        g.next += 1;
        let projectile = g.next;
        g.bullets.push(Bullet {
            owner,
            id: projectile,
            kind: "hostile",
            x: x - 130.,
            y,
            r: 5.,
            vx: 270. * HZ as f32,
            vy: 0.,
            ignore: None,
            expires: 1000,
            flight: spam::Flight {
                power: 20.,
                ..Default::default()
            },
        });
        g.enemies.clear();
        g.projectiles();
        assert!(g.bullets.is_empty());
        assert_eq!(g.players[&1].hp, 100.);
        assert_eq!(g.objectives[0].protection.shield, 0.);
        (g, owner, projectile, hp)
    }
    let (control, _, _, _) = shot(false);
    let (mut measured, owner, projectile, hp) = shot(true);
    assert_eq!(control.packet(), measured.packet());
    let rows = measured.drain_offline_objective_trace();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row["source"], "projectile:ufo");
    assert_eq!(row["owner"], owner);
    assert_eq!(row["actor"], projectile);
    assert_eq!(row["target"], measured.objectives[0].id);
    assert_eq!(row["shield_lost"], 3.);
    let lost = hp - measured.objectives[0].hp;
    assert!((row["hp_lost"].as_f64().unwrap() - f64::from(lost)).abs() < 0.001);
    let expected = 20. * measured.intensity() * 0.6 * 0.9 * 100. / 120. - 3.;
    assert!((lost - expected).abs() < 0.001);
    assert!(measured.drain_offline_objective_trace().is_empty());
    assert!(measured.match_debrief().is_none());
    let live = measured.journal.objective_losses[&measured.objectives[0].id]
        .summarize(measured.objectives[0].id);
    assert_eq!(live["sources"][0]["art"], "ufo");
    assert_eq!(live["sources"][0]["attack"], "projectile");
    assert_eq!(live["last"]["owner"], owner);
    assert_eq!(live["total"]["hp"], row["hp_lost"]);
    assert_eq!(live["total"]["shield"], row["shield_lost"]);
    evidence("objective-source-after-death.json", json!(rows));
}
#[test]
fn resistor_has_its_authored_shield_when_deployed_by_normal_campaign_roster() {
    let mut rows = vec![];
    for seed in [211, 419] {
        let mut g = Game::default();
        g.set_offline_campaign_seed(seed).unwrap();
        g.join(1).unwrap();
        g.command(
            1,
            1,
            Configure {
                map: "campus".into(),
                mode: Mode::Campaign,
            },
        )
        .unwrap();
        g.command(1, 1, Difficulty { value: 1 }).unwrap();
        g.command(
            1,
            1,
            Select {
                class: "spammer".into(),
            },
        )
        .unwrap();
        g.command(1, 1, Ready { value: true }).unwrap();
        g.command(1, 1, Start).unwrap();
        // Begin the ordinary stage-V roster through its real planner.
        // No shield, profile, position, or pending ID is injected.
        g.wave = 17;
        g.wave_start = g.tick;
        g.enemies.clear();
        g.plan_wave();
        // The entire natural stage roster contains hundreds of entries,
        // beyond the initial active-enemy budget. Discard only non-target
        // deployments in this isolated witness, never edit the pending IDs.
        while !g.enemies.iter().any(|e| e.art == "resistor") && !g.run.pending.is_empty() {
            g.enemies.clear();
            g.tick += HZ;
            g.campaign_attacks();
        }
        let target = g.enemies.iter().find(|e| e.art == "resistor").unwrap();
        let id = target.id;
        let start = g.tick;
        assert_eq!(target.protection.shield, 13.);
        let at = [target.x, target.y];
        let hp = target.hp;
        // Isolate only after the actual campaign spawn for an exact refill
        // witness, with the original health and protection intact.
        g.enemies.retain(|e| e.id == id);
        for _ in 0..2 * HZ {
            g.tick += 1;
            g.act_mobs();
        }
        let e = &g.enemies[0];
        assert_eq!(e.hp, hp);
        assert_eq!(e.protection.shield, 26.);
        rows.push(json!({"seed":seed,"wave":17,"id":id,"born_at":start,
            "position":at,"hp":hp,"initial":13,"restored":e.protection.shield}));
    }
    evidence("natural-resistor.json", json!(rows));
}

#[test]
fn real_campaign_melee_at_every_base_survives_and_attacks_again() {
    for map in ["campus", "complex", "twin"] {
        let count = if map == "twin" { 2 } else { 1 };
        for goal in 0..count {
            let mut g = room(map, Mode::Campaign, 1);
            g.enemies.clear();
            g.run.pending.clear();
            let at = [g.objectives[goal].x, g.objectives[goal].y];
            let enemy = spawn_named(&mut g, "reptiloid", at);
            let player = g.players.get_mut(&1).unwrap();
            player.spawn(if at[0] > g.map.w / 2. {
                [100., 100.]
            } else {
                [g.map.w - 100., g.map.h - 100.]
            });
            let hp = g.enemies[0].hp;
            let base = g.objectives[goal].hp;
            for _ in 0..2 * HZ {
                g.tick += 1;
                g.act_mobs();
            }
            let hits: Vec<_> = g
                .journal
                .events
                .iter()
                .filter(|e| e.kind == "objective_hit" && e.actor == enemy)
                .collect();
            assert!(hits.len() >= 2, "{map} {goal}");
            assert!(hits.iter().all(|e| e.target == g.objectives[goal].id));
            assert!(g.objectives[goal].hp < base);
            assert_eq!(g.enemies[0].hp, hp);
        }
    }
}

#[test]
fn resistor_absorbs_then_recovers() {
    let mut g = lab("resistor");
    let e = &mut g.enemies[0];
    let hp = e.hp;
    assert_eq!(e.protection.shield, 13.);
    e.impact(0, 1, 16., &mut g.journal);
    assert_eq!(e.hp, hp);
    assert_eq!(e.protection.shield, 3.);
    for tick in 1..=HZ {
        g.step();
        assert_eq!(
            g.enemies[0].protection.shield,
            3. + tick as f32 * 8. / HZ as f32
        );
    }
    let e = &mut g.enemies[0];
    e.impact(HZ, 1, 24., &mut g.journal);
    assert_eq!(e.hp, hp - 4.);
    for _ in 0..4 * HZ {
        g.step();
    }
    assert_eq!(g.enemies[0].protection.shield, 26.);
    g.enemies[0].protection.shield = 50.;
    g.step();
    assert_eq!(g.enemies[0].protection.shield, 50.);
}
#[test]
fn siege_at_each_module() {
    let mut g = room("complex", Mode::Sandbox, 1);
    let mut c = case("techz");
    if let Command::Scenario { case: s } = &mut c {
        s.map = "complex".into();
    }
    g.command(1, g.session, c).unwrap();
    assert_eq!(g.objectives.len(), 5);
    for i in 1..5 {
        let at = [g.objectives[i].x, g.objectives[i].y];
        g.objectives[i].hp = 1.;
        if i > 1 {
            // An attachment that has destroyed a module enters its rework
            // cooldown. Use a fresh actual attacker for each independent module.
            g.enemies.clear();
            spawn_named(&mut g, "techz", at);
        } else {
            (g.enemies[0].x, g.enemies[0].y) = (at[0], at[1]);
        }
        for _ in 0..80 {
            g.step();
        }
        assert_eq!(g.objectives[i].hp, 0.);
        assert_eq!(g.phase, "practice");
    }
    assert_eq!(g.objectives[0].hp, DEV_MAX);
}
#[test]
fn complex_siege_removes_only_the_target_modules_benefit() {
    fn benefits(g: &mut Game) -> (f32, f32, [u32; 5], u32) {
        g.objectives[0].protection.shield = 0.;
        let service = g.objectives.iter().find(|o| o.kind == "service").unwrap();
        let p = g.players.get_mut(&1).unwrap();
        (p.x, p.y) = (service.x, service.y);
        p.hp = 50.;
        g.tick = (g.tick / (2 * HZ) + 1) * (2 * HZ);
        g.auxiliary_effects();
        let p = &g.players[&1];
        let weights = g.offer_weights(p, "wave", 0).unwrap();
        let (shield, heal) = (g.objectives[0].protection.shield, p.hp - 50.);
        g.phase = "vote";
        g.run.left = 1;
        // Military modernization does not change player HP or module benefits.
        g.run.ballot = vec![1];
        g.advance_intermission();
        assert_eq!(g.phase, "countdown");
        (shield, heal, weights, g.run.left)
    }
    let intact = (3., 3., [20, 35, 33, 12, 0], 2 * HZ);
    let mut rows = Vec::new();
    for kind in ["power", "service", "compute", "storage"] {
        let mut g = room("complex", Mode::Campaign, 1);
        g.run.pending.clear();
        g.enemies.clear();
        assert_eq!(benefits(&mut g), intact);
        let pick = g.objectives.iter().position(|o| o.kind == kind).unwrap();
        let o = &mut g.objectives[pick];
        let start = [o.x, o.y];
        o.hp = 1.;
        // The player must not intercept the contact that is intended for the module.
        let main = &g.objectives[0];
        let p = g.players.get_mut(&1).unwrap();
        (p.x, p.y) = (main.x, main.y);
        let roster = campaign::roster()
            .iter()
            .position(|t| t.key == "techz")
            .unwrap();
        g.spawn_profile(roster, start);
        g.phase = "practice";
        let wallet = g.players[&1].wallet;
        let budget = g.run.budget;
        g.act_mobs();
        assert_eq!(g.objectives[pick].hp, 1., "{kind}: before attachment work");
        g.tick += (1.2 * HZ as f32).ceil() as u32;
        g.act_mobs();
        assert_eq!(g.objectives[pick].hp, 0., "{kind}");
        assert!(
            g.objectives
                .iter()
                .enumerate()
                .all(|(i, o)| i == pick || o.hp == o.max_hp)
        );
        let mut expected = intact;
        match kind {
            "power" => expected.0 = 0.,
            "service" => expected.1 = 0.,
            "compute" => expected.2 = [25, 35, 28, 12, 0],
            "storage" => expected.3 = 3 * HZ,
            _ => unreachable!(),
        }
        let after = benefits(&mut g);
        assert_eq!(after, expected, "{kind}");
        assert_eq!(g.players[&1].wallet, wallet);
        assert_eq!(g.run.budget, budget);
        g.run.left = 1;
        g.advance_intermission();
        assert_eq!(g.phase, "practice");
        assert_eq!(g.objectives[pick].hp, 0., "wave transition restored {kind}");
        assert!(g.objectives[0].hp > 0.);
        rows.push(
            json!({"destroyed":kind,"intact":intact,"after":after,"wallet":wallet,"budget":budget}),
        );
    }
    evidence(
        "complex-module-effects.json",
        json!({"hz":HZ,"fields":["shield_hp", "healing_hp", "offer_weights_C_U_R_E_L", "countdown_ticks"],"cases":rows}),
    );
}
#[test]
fn many_divides_on_its_own_clock_and_preserves_a_mass_floor() {
    let hp = |g: &Game| g.enemies[0].hp / g.enemies[0].max_hp;
    let little = |g: &Game| g.enemies.iter().filter(|e| e.art == "many_little").count();
    let mut g = lab("many");
    let base_child = g.mob_hp(15.);
    let start = g.enemies[0].id;
    let clock = |tick, g: &mut Game| {
        g.tick = tick;
        g.act_mobs();
    };
    clock(1, &mut g);
    clock(269, &mut g);
    assert_eq!(little(&g), 0, "premature division");
    for (tick, n, expected_mass) in [(270, 2, 0.9), (539, 4, 0.8), (808, 6, 0.7), (1077, 6, 0.7)] {
        clock(tick, &mut g);
        assert_eq!(little(&g), n);
        assert!((hp(&g) - expected_mass).abs() < 0.00001);
    }
    assert!(
        g.enemies
            .iter()
            .filter(|e| e.art == "many_little")
            .all(|e| (e.max_hp / base_child - 0.55).abs() < 0.001 && e.weight == 0)
    );
    // Free one place and drop the parent's mass near the natural threshold.
    g.enemies.retain(|e| e.id != start + 1);
    g.enemies[0].hp = g.enemies[0].max_hp * 0.50;
    clock(1346, &mut g);
    assert_eq!(little(&g), 6);
    assert!((hp(&g) - 0.45).abs() < 0.00001);
    g.enemies.retain(|e| e.id == start);
    clock(1615, &mut g);
    assert_eq!(little(&g), 0, "division below the floor");
    g.enemies[0].hp = 0.;
    g.split_mobs();
    assert_eq!(little(&g), 4);
    assert!(
        g.enemies
            .iter()
            .filter(|e| e.art == "many_little")
            .all(|e| (e.max_hp / base_child - 0.5).abs() < 0.001
                && (e.r - 4.9).abs() < 0.001
                && e.weight == 0)
    );
}

#[test]
fn integral_charges_before_releasing_a_ring_and_a_following_single_strike() {
    let mut g = room("campus", Mode::Sandbox, 2);
    g.command(1, g.session, case("integral")).unwrap();
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    let mut cues = vec![];
    for tick in 1..=219 {
        g.tick = tick;
        g.field.lines.clear();
        g.act_mobs();
        if g.field.lines.iter().any(|l| l.kind == "integral_charge") {
            cues.push(tick);
        }
        if tick < 219 {
            assert!(
                g.bullets.is_empty() && g.threats.is_empty(),
                "released early at {tick}"
            );
        }
    }
    assert_eq!(cues, [56, 110, 165, 219]);
    assert_eq!(g.bullets.len(), 14);
    for b in &g.bullets {
        assert_eq!(b.owner, source);
        assert!((b.vx.hypot(b.vy) - 270.).abs() < 0.001);
        assert!((b.flight.power - 8.4).abs() < 0.001);
        assert_eq!(b.expires - g.tick, 205);
    }
    assert_eq!(g.threats.len(), 1);
    let z = &g.threats[0];
    assert_eq!((z.source, z.r, z.active, z.fade), (source, 130., 274, 275));
    assert!((z.damage - 10.8).abs() < 0.001);
    let id = z.id;
    g.bullets.clear();
    // The source crosses 200 units between warning and strike (a shove
    // can do this in play). The old center must no longer deal damage.
    g.enemies[0].x = 1800.;
    g.players.get_mut(&1).unwrap().spawn([1840., 1900.]);
    g.players.get_mut(&2).unwrap().spawn([1600., 1900.]);
    let hp = [g.players[&1].hp, g.players[&2].hp];
    g.step();
    assert_eq!((g.threats[0].x, g.threats[0].y), (1800., 1900.));
    assert_eq!(g.players[&1].hp, hp[0]);
    while g.tick < 274 {
        g.step();
    }
    let lost = hp[0] - g.players[&1].hp;
    assert!(
        lost > 0.
            && g.journal
                .events
                .iter()
                .any(|e| e.kind == "player_hit" && e.actor == id && e.target == 1)
    );
    assert_eq!(g.players[&2].hp, hp[1], "the abandoned position is safe");
    g.players.get_mut(&2).unwrap().x = 1840.;
    g.step();
    assert_eq!(
        g.players[&2].hp, hp[1],
        "visual fade must not apply a second late strike"
    );
    g.enemies[0].hp = 0.;
    g.step();
    assert!(g.threats.is_empty());
    assert!(
        g.journal
            .events
            .iter()
            .any(|e| e.kind == "cancel" && e.actor == id)
    );
    let mut next = lab("integral");
    let mut releases = vec![];
    for tick in 1..=437 {
        next.tick = tick;
        next.bullets.clear();
        next.threats.clear();
        next.act_mobs();
        if !next.bullets.is_empty() {
            releases.push(tick);
        }
    }
    assert_eq!(releases, [219, 437]);
    evidence(
        "integral-charge.json",
        json!({"warnings":cues,"release":219,"followed_to":[1800,1900],
        "bullets":14,"zone_radius":130,"active":274,"fade":275,"actual_hp_lost":lost}),
    );
}

#[test]
fn much_dough_pulses_on_player_and_agent_then_survives_its_source() {
    let mut g = allies_with_project(3, 5);
    g.enemies.clear();
    g.threats.clear();
    g.map.rects.clear();
    let index = campaign::roster()
        .iter()
        .position(|t| t.key == "much")
        .unwrap();
    g.spawn_profile(index, [1600., 1900.]);
    g.enemies[0].speed = 0.;
    g.players.get_mut(&1).unwrap().spawn([1710., 1900.]);
    (g.field.units[0].x, g.field.units[0].y) = (1650., 1900.);
    let mut created = None;
    for tick in 1..=140 {
        g.tick = tick;
        g.act_mobs();
        if !g.field.dough.is_empty() {
            created = Some(tick);
            break;
        }
    }
    let created = created.unwrap();
    assert_eq!(created, 136);
    assert_eq!(g.field.dough.len(), 1);
    let hp = g.players[&1].hp;
    let base = g.players[&1].speed(g.tick);
    for tick in created + 1..created + 26 {
        g.tick = tick;
        g.apply_dough();
        assert_eq!(g.field.units[0].dough_until, 0);
    }
    g.players.get_mut(&1).unwrap().x = 1650.;
    g.tick = created + 26;
    g.apply_dough();
    assert!((g.players[&1].speed(g.tick) / base - 0.66).abs() < 0.0001);
    assert_eq!(g.players[&1].hp, hp);
    assert_eq!(g.field.units[0].dough_until, g.tick + 58);
    g.enemies[0].hp = 0.;
    g.split_mobs();
    assert_eq!(g.field.dough.len(), 4);
    g.enemies.clear();
    g.players.get_mut(&1).unwrap().x = 1900.;
    g.field.units[0].x = 1900.;
    for tick in g.tick + 1..=created + 7 * HZ {
        g.tick = tick;
        g.apply_dough();
    }
    assert_eq!(g.field.dough.len(), 3);
    assert!((g.players[&1].speed(g.tick) - base).abs() < 0.0001);
    g.tick = created + 26 + 7 * HZ;
    g.apply_dough();
    assert!(g.field.dough.is_empty());
    evidence(
        "much-dough.json",
        json!({"creation":created,"first_pulse":created+26,"expiry":created+7*HZ,
        "duration":7*HZ,"death_patches":3,"speed_factor":0.66,"agent_slow_ticks":58}),
    );
}

#[test]
fn much_does_not_spend_its_stomp_outside_reach_or_through_a_wall() {
    let mut g = lab("much");
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    g.players.get_mut(&1).unwrap().spawn([1999., 1900.]);
    for tick in 1..=230 {
        g.tick = tick;
        g.act_mobs();
        assert!(
            g.threats.iter().all(|z| z.source != source),
            "outside reach at {tick}"
        );
    }
    g.players.get_mut(&1).unwrap().spawn([1820., 1900.]);
    let c = g.map.cell;
    g.map.rects.push([1700. / c, 1800. / c, 20. / c, 200. / c]);
    for tick in 231..=260 {
        g.tick = tick;
        g.act_mobs();
        assert!(
            g.threats.iter().all(|z| z.source != source),
            "through wall at {tick}"
        );
    }
    g.map.rects.clear();
    g.players.get_mut(&1).unwrap().walk_velocity = [80., 0.];
    g.tick = 261;
    g.act_mobs();
    let z = g
        .threats
        .iter()
        .find(|z| z.source == source)
        .expect("a clear target in reach must allow a stomp");
    assert_eq!((z.x, z.y, z.r, z.active), (1840., 1900., 130., 261 + HZ));
    assert!((z.damage - 28.8).abs() < 0.001);
    let hp = g.players[&1].hp;
    (g.objectives[0].x, g.objectives[0].y) = (1840., 1900.);
    let objective = g.objectives[0].hp;
    for _ in 0..HZ {
        g.step();
    }
    let lost = hp - g.players[&1].hp;
    assert_eq!(
        g.objectives[0].hp, objective,
        "the original stomp targets units, not developers"
    );

    assert!(lost > 0. && g.players[&1].stats.slow_until > g.tick);
    let after = g.players[&1].hp;
    g.step();
    assert_eq!(g.players[&1].hp, after, "a stomp is a single strike");
    evidence(
        "much-stomp.json",
        json!({"not_beyond_reach":true,"not_behind_wall":true,"warn":261,
        "active":261+HZ,"lead_center":[1840,1900],"base_damage":28.8,"actual_hp_lost":lost,"objective_hp_unchanged":true}),
    );
}

#[test]
fn ancient_charges_then_fires_two_distinct_rings_without_sieging_with_its_marker() {
    fn scene(kill: bool) -> Value {
        let mut g = lab("ancient");
        g.scenario.as_mut().unwrap().attack = Some(0);
        g.map.rects.clear();
        let [x, y] = [1600., 1900.];
        let target = [x + 700., y];
        g.enemies[0].x = x;
        g.enemies[0].y = y;
        let source = g.enemies[0].id;
        g.players.get_mut(&1).unwrap().spawn(target);
        (g.objectives[0].x, g.objectives[0].y) = (target[0], target[1]);
        let base = g.objectives[0].hp;
        let hp = g.players[&1].hp;
        g.step();
        let zone = g.threats.iter().find(|t| t.source == source).unwrap();
        let active = zone.active;
        assert_eq!(
            (zone.x, zone.y, zone.r, active),
            (target[0], target[1], 120., 149)
        );
        let mut pulses = 0;
        while g.tick < active - 1 {
            g.step();
            assert_eq!(
                [g.enemies[0].x, g.enemies[0].y],
                [x, y],
                "charge must be stationary"
            );
            assert!(g.bullets.iter().all(|b| b.owner != source));
            assert_eq!(g.players[&1].hp, hp);
            pulses += g
                .field
                .lines
                .iter()
                .filter(|l| l.kind == "ancient_charge" && l.until == g.tick + 16)
                .count();
        }
        if kill {
            g.enemies[0].hp = 0.;
        }
        g.step();
        assert_eq!(
            g.objectives[0].hp, base,
            "a circular warning is not an objective strike"
        );
        let (mut slow, mut fast) = (0, 0);
        for b in g.bullets.iter().filter(|b| b.owner == source) {
            assert!((b.flight.power - 16.).abs() < 0.0001);
            let speed = b.vx.hypot(b.vy);
            if (speed - 205.).abs() < 0.01 {
                slow += 1;
            } else if (speed - 285.).abs() < 0.01 {
                fast += 1;
            } else {
                panic!("unexpected salvo speed {speed}");
            }
        }
        let hp_lost = hp - g.players[&1].hp;
        if kill {
            assert_eq!((slow, fast, hp_lost), (0, 0, 0.));
            assert!(g.threats.iter().all(|t| t.source != source));
        } else {
            assert_eq!((slow, fast), (8, 9));
            assert!((hp_lost - 20. / 1.1).abs() < 0.001);
        }
        assert!(pulses >= 6, "{pulses}");
        json!({"warn_tick":1,"hit_tick":active,"charge_pulses":pulses,
            "projectile_speeds":[205,285],"projectile_counts":[slow,fast],
            "player_hp_lost":hp_lost,"base_hp":base})
    }
    evidence(
        "ancient-salvo.json",
        json!({"intact":scene(false),"cancelled":scene(true)}),
    );
}

#[test]
fn ancient_requires_sight_and_threatens_the_base_with_real_projectiles() {
    let mut g = lab("ancient");
    let [x, y] = [1600., 1900.];
    g.enemies[0].x = x;
    g.enemies[0].y = y;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    g.players.get_mut(&1).unwrap().spawn([x + 900., y]);
    (g.objectives[0].x, g.objectives[0].y) = (x + 135., y);
    let hp = g.objectives[0].hp;
    g.map.rects.clear();
    let cell = g.map.cell;
    g.map
        .rects
        .push([(x + 66.) / cell, (y - 100.) / cell, 10. / cell, 200. / cell]);
    for tick in 1..=330 {
        g.tick = tick;
        g.act_mobs();
        assert!(g.threats.iter().all(|t| t.source != source));
    }
    g.map.rects.clear();
    g.step();
    let z = g.threats.iter().find(|t| t.source == source).unwrap();
    let active = z.active;
    assert_eq!((z.x, z.y, active), (x + 135., y, 331 + 148));
    while g.tick < active {
        g.step();
    }
    assert_eq!(
        g.objectives[0].hp, hp,
        "only travelling bullets are siege-capable"
    );
    while g.tick < active + HZ && g.objectives[0].hp == hp {
        g.step();
    }
    assert!(
        g.objectives[0].hp < hp,
        "the ancient can threaten a base by projectile"
    );
    let lost = hp - g.objectives[0].hp;
    assert!((lost - 9.6).abs() < 0.001, "{lost}");
    evidence(
        "ancient-siege.json",
        json!({
            "wall_prevented_warning":true,"warn":331,"salvo":active,
            "first_projectile_hitting_base":g.tick,"base_hp_lost":lost
        }),
    );
}

#[test]
fn pgadmin_marks_one_grid_then_releases_crossing_packets_from_fixed_intersections() {
    fn scene(kill: bool) -> Value {
        let mut g = lab("dbadmin");
        g.scenario.as_mut().unwrap().attack = Some(0);
        g.map.rects.clear();
        let [x, y] = [1600., 1900.];
        let anchor = [1940., y];
        g.enemies[0].x = x;
        g.enemies[0].y = y;
        g.enemies[0].speed = 0.;
        let source = g.enemies[0].id;
        g.players.get_mut(&1).unwrap().spawn(anchor);
        g.step();
        assert!(
            g.threats.iter().all(|t| t.source != source),
            "the grid has no circular siege strike"
        );
        let preview = g
            .field
            .lines
            .iter()
            .find(|l| l.kind == "pgadmin_grid")
            .unwrap();
        assert_eq!(
            (preview.start, preview.end, preview.width),
            (anchor, [anchor[0] + 4., y], 66.)
        );
        g.players.get_mut(&1).unwrap().spawn([x + 600., y + 360.]);
        let active = 53;
        while g.tick < active - 1 {
            g.step();
            let preview = g
                .field
                .lines
                .iter()
                .find(|l| l.kind == "pgadmin_grid")
                .unwrap();
            assert_eq!(
                preview.start, anchor,
                "moving after the warning does not retarget"
            );
            assert!(g.bullets.iter().all(|b| b.owner != source));
        }
        if kill {
            g.enemies[0].hp = 0.;
        }
        g.step();
        assert!(g.field.lines.iter().all(|l| l.kind != "pgadmin_grid"));
        let mut horizontal = 0;
        let mut vertical = 0;
        let mut samples = vec![];
        for b in g.bullets.iter().filter(|b| b.owner == source) {
            assert_eq!(b.flight.power, 6.);
            assert!((b.vx.hypot(b.vy) - 250.).abs() < 0.001);
            horizontal += usize::from(b.vx.abs() > 1.);
            vertical += usize::from(b.vy.abs() > 1.);
            let px = b.x - anchor[0];
            let py = b.y - anchor[1];
            assert!(
                [-99., -33., 33., 99.].contains(&px) && [-99., -33., 33., 99.].contains(&py),
                "{px}, {py}"
            );
            samples.push([px, py, b.vx, b.vy]);
        }
        assert_eq!((horizontal, vertical), if kill { (0, 0) } else { (8, 8) });
        json!({"warning":1,"release":active,"fixed_target":anchor,
            "horizontal":horizontal,"vertical":vertical,"packets":samples})
    }
    evidence(
        "pgadmin-grid.json",
        json!({"intact":scene(false),"cancelled":scene(true)}),
    );
}

#[test]
fn postgres_elephant_retains_deliberate_siege_with_its_own_damage_scale() {
    let mut g = lab("dbelephant");
    g.scenario.as_mut().unwrap().attack = Some(0);
    g.map.rects.clear();
    let [x, y] = [1600., 1900.];
    let point = [x + 340., y];
    g.enemies[0].x = x;
    g.enemies[0].y = y;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    (g.objectives[0].x, g.objectives[0].y) = (point[0], point[1]);
    g.players.get_mut(&1).unwrap().spawn(point);
    let hp = g.players[&1].hp;
    let base = g.objectives[0].hp;
    g.step();
    let z = g.threats.iter().find(|t| t.source == source).unwrap();
    let active = z.active;
    assert_eq!((z.x, z.y, z.r, active), (point[0], point[1], 135., 69));
    let before = g.snapshot();
    let risk = &before["objective_risks"][0];
    assert_eq!(risk["art"], "dbelephant");
    assert_eq!(risk["at"], active);
    assert_eq!(risk["target"], g.objectives[0].id);
    assert_eq!(risk["threat"], z.id);
    while g.tick < active - 1 {
        g.step();
        assert_eq!((g.players[&1].hp, g.objectives[0].hp), (hp, base));
    }
    g.step();
    let after_hit = g.snapshot();
    assert!(after_hit.get("objective_risks").is_none());
    let player_loss = hp - g.players[&1].hp;
    let base_loss = base - g.objectives[0].hp;
    assert!(
        (base_loss - 26. * 0.55 * 1.4).abs() < 0.001,
        "base loss {base_loss}"
    );
    assert!(
        (player_loss - 26. * 0.55 / 1.1).abs() < 0.001,
        "player loss {player_loss}"
    );
    let hit = (g.players[&1].hp, g.objectives[0].hp);
    g.step();
    assert_eq!((g.players[&1].hp, g.objectives[0].hp), hit);
    evidence(
        "postgres-elephant-stomp.json",
        json!({
            "warn":1, "hit":active, "radius":135, "player_hp_lost":player_loss,
            "base_hp_lost":base_loss
        }),
    );
    evidence(
        "objective-risk-elephant.json",
        json!({"welcome":g.welcome(1),"before":before,"after":after_hit}),
    );
}

#[test]
fn database_lock_approaches_holds_and_retreats_before_its_natural_cast() {
    let mut g = lab("dblock");
    g.map.rects.clear();
    let [x, y] = [1600., 1900.];
    let actor = g.enemies[0].id;
    let sample = |g: &mut Game, tick, distance| {
        g.tick = tick;
        g.enemies[0].x = x;
        g.enemies[0].y = y;
        g.players.get_mut(&1).unwrap().spawn([x + distance, y]);
        g.act_mobs();
        [g.enemies[0].x - x, g.enemies[0].y - y]
    };
    let mut after = |start, end, range| {
        (start..=end)
            .map(|tick| sample(&mut g, tick, range))
            .last()
            .unwrap()
    };
    let pursuit = after(1, 25, 560.);
    let holding = after(26, 50, 340.);
    let retreat = after(51, 75, 180.);
    assert!(pursuit[0] > 0.7 && pursuit[1].abs() < 0.01, "{pursuit:?}");
    assert!(
        holding[0].abs() < 0.08 && holding[1].abs() < 0.01,
        "{holding:?}"
    );
    assert!(retreat[0] < -0.7 && retreat[1].abs() < 0.01, "{retreat:?}");
    assert!(g.threats.iter().all(|z| z.source != actor));
    sample(&mut g, 256, 340.);
    g.players.get_mut(&1).unwrap().walk_velocity = [100., 0.];
    g.tick = 257;
    g.act_mobs();
    let zone = g.threats.iter().find(|z| z.source == actor).unwrap();
    assert_eq!((zone.x, zone.y, zone.active), (x + 375., y, 344));
    evidence(
        "database-root-movement.json",
        json!({
            "approach":pursuit,"hold":holding,"retreat":retreat,
            "forecast":[zone.x,zone.y],"cast":257,"active":zone.active
        }),
    );
}

#[test]
fn database_lock_holds_walking_without_damaging_the_base_or_disabling_fire() {
    let mut g = lab("dblock");
    g.scenario.as_mut().unwrap().attack = Some(0);
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    let [x, y] = [1940., 1900.];
    g.players.get_mut(&1).unwrap().spawn([x, y]);
    (g.objectives[0].x, g.objectives[0].y) = (x, y);
    let hp = g.players[&1].hp;
    let base = g.objectives[0].hp;
    g.step();
    let z = g.threats.iter().find(|t| t.source == source).unwrap();
    let active = z.active;
    assert_eq!((z.x, z.y, z.r, active), (x, y, 108., 88));
    while g.tick < active {
        g.step();
    }
    assert_eq!(g.objectives[0].hp, base);
    let player_loss = hp - g.players[&1].hp;
    assert!(
        (player_loss - 12. * 0.7 / 1.1).abs() < 0.001,
        "player loss {player_loss}"
    );
    let cmd = |seq, fire| {
        serde_json::from_value(json!({
            "op":"input", "seq":seq, "dx":1, "dy":0, "angle":0,
            "fire":fire, "reload":false
        }))
        .unwrap()
    };
    g.command(1, g.session, cmd(1, true)).unwrap();
    g.step();
    assert_eq!(g.players[&1].x, x);
    assert_eq!(g.players[&1].ammo, 39);
    let until = active + 74;
    while g.tick < until - 1 {
        g.step();
        assert_eq!(g.players[&1].x, x);
    }
    g.command(1, g.session, cmd(2, false)).unwrap();
    g.step();
    assert_eq!(g.tick, until);
    assert!(g.players[&1].x > x);
    evidence(
        "database-root.json",
        json!({
            "warning":1,"hit":active,"release":until,"player_hp_lost":player_loss,
            "objective_hp":base,"fire_during_tick":active+1,
            "first_step_after_expiry":g.players[&1].x-x
        }),
    );
}

#[test]
fn syserror_reverses_strafe_on_its_natural_cast_and_keeps_distance() {
    let mut g = lab("syserror");
    g.map.rects.clear();
    let [x, y] = [1600., 1900.];
    let actor = g.enemies[0].id;
    let sample = |g: &mut Game, tick, distance| {
        g.tick = tick;
        g.enemies[0].x = x;
        g.enemies[0].y = y;
        g.players.get_mut(&1).unwrap().spawn([x + distance, y]);
        g.act_mobs();
        [g.enemies[0].x - x, g.enemies[0].y - y]
    };
    let mut settle = |start, end, range| {
        (start..=end)
            .map(|tick| sample(&mut g, tick, range))
            .last()
            .unwrap()
    };
    let first = settle(1, 20, 360.);
    let retreat = settle(21, 40, 200.);
    let pursuit = settle(41, 60, 560.);
    assert!(first[0].abs() < 0.01 && first[1].abs() > 0.01);
    assert!(
        retreat[0] < -first[1].abs() && retreat[1].abs() < 0.01,
        "{retreat:?}, {first:?}"
    );
    assert!(pursuit[0] > first[1].abs() && pursuit[1].abs() < 0.01);
    let at = 1 + 269;
    sample(&mut g, at, 360.);
    let zone = g.threats.iter().find(|z| z.source == actor).unwrap();
    assert_eq!(zone.active, at + 96);
    let reversed = (at + 1..=at + 20)
        .map(|tick| sample(&mut g, tick, 360.))
        .last()
        .unwrap();
    assert!(first[1] * reversed[1] < 0., "{first:?} -> {reversed:?}");
    evidence(
        "syserror-strafe.json",
        json!({
            "first":first,"retreat":retreat,"pursuit":pursuit,
            "cast":at,"next_strafe":reversed
        }),
    );
}

#[test]
fn syserror_circle_is_a_player_debuff_not_an_objective_attack() {
    let mut g = lab("syserror");
    g.scenario.as_mut().unwrap().attack = Some(0);
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    let [x, y] = [1940., 1900.];
    g.players.get_mut(&1).unwrap().spawn([x, y]);
    assert_eq!(g.players[&1].class, Some(0));
    let hp = g.players[&1].hp;
    (g.objectives[0].x, g.objectives[0].y) = (x, y);
    let objective = g.objectives[0].hp;
    g.step();
    let z = g.threats.iter().find(|z| z.source == source).unwrap();
    let active = z.active;
    assert_eq!((z.x, z.y, z.r, active), (x, y, 105., 1 + 96));
    while g.tick < active {
        g.step();
    }
    assert_eq!(
        g.objectives[0].hp, objective,
        "an ability suppression zone cannot damage the developer"
    );
    let lost = hp - g.players[&1].hp;
    assert!((lost - 6. / 1.1).abs() < 0.001, "{lost}");
    let until = active + 205;
    assert_eq!(g.players[&1].stats.suppressed_until, until);
    let send = |g: &mut Game, seq, dx, fire| {
        let c = serde_json::from_value(json!({
            "op":"input", "seq":seq, "dx":dx, "dy":0, "angle":0,
            "fire":fire, "reload":false, "secondary":true, "shift":true
        }))
        .unwrap();
        g.command(1, g.session, c).unwrap();
    };
    send(&mut g, 1, 1, true);
    g.step();
    assert!(g.players[&1].x > x, "walking remains available");
    assert_eq!(g.players[&1].ammo, 39, "primary remains available");
    assert!(g.sweeps.is_empty(), "secondary must be locked");
    assert_eq!(g.players[&1].shift_until, 0, "shift must be locked");
    while g.tick < until - 1 {
        g.step();
    }
    send(&mut g, 2, 0, false);
    g.step();
    assert_eq!(g.tick, until);
    assert!(!g.sweeps.is_empty(), "secondary works on the expiry tick");
    assert!(g.players[&1].shift_until > until, "shift works on expiry");
    evidence(
        "syserror-suppression.json",
        json!({
            "initial_warning":1, "hit_tick":active, "until":until,
            "hp_lost":lost, "objective_hp":objective, "movement_and_primary":true,
            "secondary_and_shift_locked_until_expiry":true
        }),
    );
}

#[test]
fn ramus_only_pairs_with_its_own_type_and_respects_the_local_duplicate_limit() {
    let mut g = lab("ramus");
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let root = g.enemies[0].id;
    g.spawn("reptiloid", [1610., 1870.]).unwrap();
    let mut first = None;
    for tick in 1..=170 {
        g.tick = tick;
        g.field.lines.clear();
        g.act_mobs();
        if let Some(line) = g.field.lines.iter().find(|l| l.kind == "ramus_warning") {
            let pair = g.enemies.iter().find(|e| e.art == "ramus_pair").unwrap();
            assert_ne!(line.end, [1610., 1870.]);
            assert_eq!(line.end, [pair.x, pair.y]);
            assert_eq!(line.width, 15.);
            assert!(((pair.x - 1600.).hypot(pair.y - 1900.) - 110.).abs() < 0.001);
            assert_eq!(
                g.enemies.iter().filter(|e| e.art == "ramus_pair").count(),
                1
            );
            first = Some((tick, pair.id));
            break;
        }
    }
    let (tick, pair) = first.expect("Ramus must set an isolated duplicate and the warning link");
    assert_eq!(tick, 168);
    assert!(g.bullets.iter().all(|b| b.owner != root));
    let copy = g.enemies.iter_mut().find(|e| e.id == pair).unwrap();
    let endpoint = [copy.x, copy.y];
    copy.speed = 0.;
    let other = g.enemies.iter_mut().find(|e| e.art == "reptiloid").unwrap();
    (other.x, other.y) = (2050., 2200.);
    g.players
        .get_mut(&1)
        .unwrap()
        .spawn([(1600. + endpoint[0]) / 2., (1900. + endpoint[1]) / 2.]);
    let hp = g.players[&1].hp;
    for dt in 1..=26 {
        g.step();
        if dt < 26 {
            assert_eq!(g.players[&1].hp, hp);
        }
    }
    let lost = hp - g.players[&1].hp;
    let expected = 700. / (100. + g.players[&1].armor());
    assert!((lost - expected).abs() < 0.001);

    g.enemies.iter_mut().find(|e| e.id == pair).unwrap().hp = 0.;
    g.field.lines.clear();
    g.step();
    assert!(
        g.field
            .lines
            .iter()
            .all(|l| !matches!(l.kind, "ramus_warning" | "ramus_link"))
    );

    let mut cap = lab("ramus");
    cap.map.rects.clear();
    cap.enemies[0].x = 1600.;
    cap.enemies[0].y = 1900.;
    cap.enemies[0].speed = 0.;
    let source = cap.enemies[0].id;
    cap.children(vec![("ramus_pair", source, [1600., 1900.], 3)]);
    let pos = [[1100., 1900.], [1180., 2000.], [2210., 1900.]];
    for (copy, [x, y]) in cap.enemies.iter_mut().skip(1).zip(pos) {
        (copy.x, copy.y, copy.speed) = (x, y, 0.);
    }
    for tick in 1..=170 {
        cap.tick = tick;
        cap.field.lines.clear();
        cap.act_mobs();
    }
    assert_eq!(
        cap.enemies.len(),
        4,
        "three local duplicates block another even outside link range"
    );
    assert!(cap.field.lines.iter().all(|l| l.kind != "ramus_warning"));
    let mut peers = lab("ramus");
    peers.map.rects.clear();
    peers.enemies[0].x = 1600.;
    peers.enemies[0].y = 1900.;
    peers.enemies[0].speed = 0.;
    let index = campaign::roster()
        .iter()
        .position(|t| t.key == "ramus")
        .unwrap();
    peers.spawn_profile(index, [1790., 1900.]);
    peers.enemies[1].speed = 0.;
    peers.enemies[1].status.stun = 400;
    for tick in 1..=168 {
        peers.tick = tick;
        peers.field.lines.clear();
        peers.act_mobs();
    }
    assert_eq!(
        peers.enemies.len(),
        2,
        "link a live Ramus before spawning its duplicate"
    );
    let existing = peers
        .field
        .lines
        .iter()
        .find(|l| l.kind == "ramus_warning")
        .unwrap();
    assert_eq!(existing.end, [1790., 1900.]);
    evidence(
        "ramus-link.json",
        json!({"warning":tick,"hit_tick":tick+26,"endpoint":endpoint,
        "hp_lost":lost,"local_duplicate_limit":3,"only_ramus_endpoint":true,"cancelled_on_death":true,"existing_ramus_endpoint":existing.end}),
    );
}

#[test]
fn foreign_key_connects_two_distinct_non_boss_endpoints_per_cast() {
    let mut g = lab("dbfkey");
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    g.players.get_mut(&1).unwrap().spawn([1300., 2150.]);
    g.spawn("shizik", [1630., 1900.]).unwrap();
    let local = [[1700., 1800.], [1800., 1900.], [1850., 2000.]];
    for pos in local.into_iter().chain([[2121., 1900.]]) {
        g.spawn("reptiloid", pos).unwrap();
    }
    let mut cast = None;
    for tick in 1..=195 {
        g.tick = tick;
        g.field.lines.clear();
        g.act_mobs();
        assert!(g.bullets.iter().all(|b| b.owner != source));
        let links: Vec<_> = g
            .field
            .lines
            .iter()
            .filter(|l| l.kind == "foreign_key_warning")
            .collect();
        if links.is_empty() {
            continue;
        }
        assert!((192..=194).contains(&tick));
        assert_eq!(links.len(), 2);
        assert!(
            links
                .iter()
                .all(|l| l.start == [1600., 1900.] && local.contains(&l.end) && l.width == 12.)
        );
        assert_ne!(links[0].end, links[1].end);
        cast = Some((tick, [links[0].end, links[1].end]));
        break;
    }
    let (first, ends) = cast.expect("foreign key must warn on two non-boss links");
    assert!(ends.contains(&[1800., 1900.]));
    g.players.get_mut(&1).unwrap().spawn([1710., 1900.]);
    let hp = g.players[&1].hp;
    for tick in first + 1..=first + 26 {
        g.tick = tick;
        g.field.lines.clear();
        g.act_mobs();
        if tick < first + 26 {
            assert_eq!(g.players[&1].hp, hp, "warning cannot deal damage");
        }
    }
    let lost = hp - g.players[&1].hp;
    let expected = 500. / (100. + g.players[&1].armor());
    assert!(
        (lost - expected).abs() < 0.001,
        "lost {lost}, expected {expected}"
    );
    g.players.get_mut(&1).unwrap().spawn([1300., 2150.]);
    for tick in first + 27..=first + 192 {
        g.tick = tick;
        g.field.lines.clear();
        g.act_mobs();
    }
    let unlinked = local.into_iter().find(|pos| !ends.contains(pos)).unwrap();
    let warnings: Vec<_> = g
        .field
        .lines
        .iter()
        .filter(|l| l.kind == "foreign_key_warning")
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].end, unlinked, "do not duplicate live pairs");
    assert_eq!(
        g.field
            .lines
            .iter()
            .filter(|l| l.kind == "foreign_key_link")
            .count(),
        2
    );
    evidence(
        "foreign-key.json",
        json!({
            "first_warning":first, "first_endpoints":ends, "hit_tick":first+26,
            "hp_lost":lost, "second_warning":first+192, "second_endpoint":unlinked
        }),
    );
}

#[test]
fn electrical_node_uses_nearest_live_endpoint_and_no_projectiles() {
    let mut g = lab("elecnode");
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    g.spawn("reptiloid", [1920., 1900.]).unwrap();
    g.spawn("reptiloid", [1780., 1900.]).unwrap();
    g.players.get_mut(&1).unwrap().spawn([1690., 1900.]);
    let warn = (1..=200)
        .find(|_| {
            g.step();
            g.field
                .lines
                .iter()
                .any(|l| l.kind == "electric_link_warning")
        })
        .expect("electrical node must warn for its nearest link");
    let l = g
        .field
        .lines
        .iter()
        .find(|l| l.kind == "electric_link_warning")
        .unwrap();
    assert_eq!(
        (l.start, l.end, l.width),
        ([1600., 1900.], [1780., 1900.], 9.)
    );
    let hp = g.players[&1].hp;
    for dt in 1..=23 {
        g.step();
        assert!(g.bullets.iter().all(|b| b.owner != source));
        if dt < 23 {
            assert_eq!(g.players[&1].hp, hp);
        }
    }
    let lost = hp - g.players[&1].hp;
    let expected = 700. / (100. + g.players[&1].armor());
    assert!(
        (lost - expected).abs() < 0.001,
        "lost {lost}, expected {expected}"
    );
    let far = g.enemies.iter().find(|e| e.x == 1920.).unwrap().id;
    g.enemies.iter_mut().find(|e| e.x == 1780.).unwrap().hp = 0.;
    g.step();
    assert!(g.field.lines.iter().all(|l| l.kind != "electric_link"));
    let recast = (0..205)
        .find_map(|_| {
            g.step();
            g.field
                .lines
                .iter()
                .find(|l| l.kind == "electric_link_warning")
                .map(|l| (g.tick, l.end))
        })
        .expect("the next cycle chooses the remaining endpoint");
    assert_eq!(recast.1, [1920., 1900.]);
    assert!(g.enemies.iter().any(|e| e.id == far));
    evidence(
        "electrical-node.json",
        json!({
            "warning":warn, "hit_tick":warn+23, "hp_lost":lost, "first_endpoint":[1780,1900],
            "second_endpoint":recast.1, "second_warning":recast.0
        }),
    );
}

#[test]
fn graph_connects_existing_neighbour_follows_and_releases_a_dangerous_link() {
    let mut g = room("campus", Mode::Sandbox, 2);
    g.command(1, g.session, case("graph")).unwrap();
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let source = g.enemies[0].id;
    g.spawn("reptiloid", [1790., 1900.]).unwrap();
    g.players.get_mut(&1).unwrap().spawn([1695., 1900.]);
    g.players.get_mut(&2).unwrap().spawn([1695., 2000.]);
    let mut warning = None;
    let first = (1..=180).find(|_| {
        g.step();
        if warning.is_none() && g.field.lines.iter().any(|l| l.kind == "graph_warning") {
            warning = Some(g.tick);
        }
        g.field.lines.iter().any(|l| l.kind == "graph_link")
    });
    let linked = first.expect("the first graph cycle must form a visible link");
    let warning = warning.expect("warn before applying any damage");
    assert_eq!(linked - warning, 26);
    let l = g
        .field
        .lines
        .iter()
        .find(|l| l.kind == "graph_link")
        .unwrap();
    assert_eq!(
        (l.start, l.end, l.width),
        ([1600., 1900.], [1790., 1900.], 12.)
    );
    assert_eq!(
        g.enemies.len(),
        2,
        "an existing neighbour needs no extra vertex"
    );
    let hp = [g.players[&1].hp, g.players[&2].hp];
    for _ in 0..78 {
        g.step();
    }
    assert!(g.players[&1].hp < hp[0], "the player on the segment is hit");
    assert_eq!(
        g.players[&2].hp, hp[1],
        "the player away from the segment is safe"
    );
    let hits: Vec<_> = g
        .journal
        .events
        .iter()
        .filter(|e| e.kind == "player_hit" && e.actor == source && e.target == 1)
        .map(|e| [f64::from(e.tick), f64::from(e.amount)])
        .collect();
    assert_eq!(hits.len(), 4);
    assert_eq!(hits[0][0], f64::from(linked));
    assert!(
        hits.windows(2)
            .all(|pair| matches!(pair[1][0] - pair[0][0], 25. | 26.))
    );
    assert!(hits.iter().all(|hit| hit[1] > 0.));
    g.enemies[1].y += 60.;
    g.step();
    assert!(
        g.field
            .lines
            .iter()
            .any(|l| { l.kind == "graph_link" && l.end == [1790., 1960.] })
    );
    g.enemies[1].hp = 0.;
    g.step();
    assert!(g.field.lines.iter().all(|l| l.kind != "graph_link"));
    evidence(
        "graph-link.json",
        json!({
            "warning":warning,"first_active_tick":linked,"player_hits":hits,
            "endpoint_before":[1790,1900],"endpoint_after":[1790,1960],"cancelled_on_death":true
        }),
    );
}

#[test]
fn duplicate_population_uses_the_local_cap_without_paid_or_permanent_copies() {
    let mut g = lab("dbduplicate");
    g.map.rects.clear();
    [g.enemies[0].x, g.enemies[0].y] = [1800., 2050.];
    let index = campaign::roster()
        .iter()
        .position(|e| e.key == "dbduplicate")
        .unwrap();
    g.spawn_profile(index, [1850., 2050.]);
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    let expected_health = g.mob_hp(24.) * 0.55;
    let period = (4.6 * HZ as f32).ceil() as u32;
    let expiry = 1 + period + 14 * HZ;
    let before = g.players[&1].wallet;
    g.run.total = 100;
    g.run.budget = 1000;
    let mut births = Vec::new();
    let mut older = vec![];
    for t in 1..=expiry {
        g.tick = t;
        g.act_mobs();
        let children: Vec<_> = g
            .enemies
            .iter()
            .filter(|e| e.art == "dbdup_copy" && e.hp > 0.)
            .map(|e| {
                assert_eq!(e.weight, 0);
                assert!((e.max_hp - expected_health).abs() < 0.001);
                assert!((e.r - 6.3).abs() < 0.001);
                e.id
            })
            .collect();
        assert!(children.len() <= 3);
        if t < 1 + period {
            assert!(children.is_empty());
        }
        for &id in &children {
            if !older.contains(&id) {
                births.push(t);
                older.push(id);
            }
        }
        if t + 1 == expiry {
            assert_eq!(children.len(), 3);
        } else if t == expiry {
            assert_eq!(children.len(), 1);
            g.credit();
            assert_eq!(g.run.killed, 0);
            assert_eq!(g.players[&1].wallet, before);
        }
        g.enemies.retain(|e| e.hp > 0.);
        for e in &mut g.enemies {
            e.speed = 0.;
        }
    }
    assert_eq!(births, [1 + period, 1 + period, 1 + 2 * period]);
    evidence(
        "db-duplicate.json",
        json!({"births":births,"cap":3,"expiry":expiry,"hp":expected_health,"radius":6.3,
            "killed_credit":g.run.killed,"reward":g.players[&1].wallet-before}),
    );
}

#[test]
fn database_twins_spawn_once_and_shoot_mirrored_five_rounds_on_the_same_tick() {
    let mut g = lab("dbtwins");
    g.map.rects.clear();
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    let root = g.enemies[0].id;
    let partner = g.enemies[1].id;
    assert_eq!(g.enemies[1].art, "dbtwin_pair");
    assert_eq!(g.enemies[1].weight, 0);
    for e in &mut g.enemies {
        e.speed = 0.;
    }
    let period = (2.8 * HZ as f32).ceil() as u32;
    let mut casts = Vec::new();
    for t in 1..=1 + period * 2 {
        g.tick = t;
        g.bullets.clear();
        g.act_mobs();
        if g.bullets.is_empty() {
            continue;
        }
        let mut slopes = [vec![], vec![]];
        for b in &g.bullets {
            let side = usize::from(b.owner == partner);
            assert!(b.owner == root || b.owner == partner);
            assert!((b.vx.hypot(b.vy) - 270.).abs() < 0.001);
            assert!((b.flight.power - 7.2).abs() < 0.001);
            assert_eq!(b.expires - t, (2.4 * HZ as f32).ceil() as u32);
            slopes[side].push(b.vy.atan2(b.vx));
        }
        assert_eq!([slopes[0].len(), slopes[1].len()], [5, 5]);
        for (angles, sign) in slopes.iter().zip([1., -1.]) {
            assert!(
                angles
                    .windows(2)
                    .all(|p| { ((p[1] - p[0]).sin() - (sign * 0.17_f32).sin()).abs() < 0.001 })
            );
        }
        casts.push(t);
    }
    assert_eq!(casts, [1, 1 + period, 1 + 2 * period]);
    g.enemies[1].hp = 0.;
    g.split_mobs();
    g.enemies.retain(|e| e.hp > 0.);
    for t in 2 + period * 2..=1 + 4 * period {
        g.tick = t;
        g.bullets.clear();
        g.act_mobs();
        assert_eq!(g.enemies.len(), 1);
        if t == 1 + 3 * period || t == 1 + 4 * period {
            assert_eq!(g.bullets.len(), 5);
            assert!(g.bullets.iter().all(|b| b.owner == root));
        } else {
            assert!(g.bullets.is_empty());
        }
    }
    evidence(
        "db-twins.json",
        json!({"root":root,"partner":partner,"casts":casts,"shot_period":period,
            "rounds_each":5,"speed":270,"mirror_step":0.17,"replacement":false}),
    );
}

#[test]
fn twin_returning_to_range_waits_for_the_shared_volley() {
    let mut g = lab("dbtwins");
    g.map.rects.clear();
    g.players.get_mut(&1).unwrap().spawn([2160., 2050.]);
    let partner = g.enemies[1].id;
    for (e, x) in g.enemies.iter_mut().zip([1850., 3100.]) {
        [e.x, e.y] = [x, 2050.];
        e.speed = 0.;
    }
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 5);
    assert!(g.bullets.iter().all(|b| b.owner != partner));
    g.enemies[1].x = 1850.;
    g.enemies[1].y += 45.;
    let period = (2.8 * HZ as f32).ceil() as u32;
    for t in 2..=1 + period {
        g.bullets.clear();
        g.tick = t;
        g.act_mobs();
        let wanted = if t == 1 + period { 10 } else { 0 };
        assert_eq!(g.bullets.len(), wanted, "tick {t}");
    }
}

#[test]
fn twin_profiles_keep_their_distance_and_the_partner_outlives_the_parent() {
    for (distance, expected) in [(150., -1), (325., 0), (490., 1)] {
        let mut g = lab("dbtwins");
        g.map.rects.clear();
        g.players
            .get_mut(&1)
            .unwrap()
            .spawn([1800. + distance, 2050.]);
        for (e, y) in g.enemies.iter_mut().zip([2020., 2080.]) {
            [e.x, e.y] = [1800., y];
        }
        let partner = g.enemies[1].id;
        for t in 1..=12 {
            g.tick = t;
            g.act_mobs();
        }
        for e in &g.enemies {
            let dx = e.x - 1800.;
            assert!(
                match expected {
                    -1 => dx < -2.,
                    1 => dx > 2.,
                    _ => dx.abs() < 0.001,
                },
                "distance={distance}, {} moved {dx}",
                e.art
            );
        }
        let hp = g.enemies[0].hp;
        g.enemies[0].impact(g.tick, 1, hp + 100., &mut g.journal);
        g.split_mobs();
        g.enemies.retain(|e| e.hp > 0.);
        g.tick += 31 * HZ;
        g.act_mobs();
        assert_eq!(g.enemies.len(), 1);
        assert_eq!(g.enemies[0].id, partner);
        assert!(g.enemies[0].hp > 0.);
    }
}

#[test]
fn graph_vertex_is_stationary_links_locally_and_does_not_spawn_its_own_vertices() {
    let mut g = lab("graph");
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    let created = (1..=180)
        .find(|_| {
            g.step();
            g.enemies.iter().any(|e| e.art == "graphnode")
        })
        .unwrap();
    let node = g.enemies.iter().find(|e| e.art == "graphnode").unwrap();
    let (id, x, y) = (node.id, node.x, node.y);
    assert_eq!(node.weight, 0);
    assert!(((x - 1600.).hypot(y - 1900.) - 150.).abs() < 0.001);
    g.enemies[0].hp = 0.;
    g.spawn("reptiloid", [x + 250., y]).unwrap();
    let mut active = false;
    for _ in 0..7 * HZ {
        g.step();
        assert_eq!(g.enemies.len(), 2);
        let node = g.enemies.iter().find(|e| e.id == id).unwrap();
        assert_eq!((node.x, node.y), (x, y));
        active |= g.field.lines.iter().any(|l| {
            l.kind == "graph_link" && l.start == [x, y] && l.end == [x + 250., y] && l.width == 10.
        });
    }
    assert!(active && g.tick >= created + 7 * HZ);
}

#[test]
fn matrix_elements_orbit_absorb_damage_and_do_not_respawn() {
    let mut g = lab("matrix");
    let source = g.enemies[0].id;
    let [x, y] = [g.enemies[0].x, g.enemies[0].y];
    assert_eq!(
        g.enemies.len(),
        5,
        "four linked elements are already present at spawn"
    );
    g.map.rects.clear();
    g.enemies[0].motion.armor = Some(0.);
    g.enemies[0].speed = 0.;
    g.players.get_mut(&1).unwrap().spawn([x + 380., y]);
    let hp = g.enemies[0].max_hp;
    let children = &g.enemies[1..];
    assert!(children.iter().all(|e| e.art == "matrixelem"
        && e.weight == 0
        && ((e.x - x).hypot(e.y - y) - 105.).abs() < 0.01));
    let before = [children[0].x, children[0].y];
    for tick in 1..=64 {
        g.tick = tick;
        g.act_mobs();
    }
    let child = &g.enemies[1];
    let radius = (child.x - x).hypot(child.y - y);
    let distance = (child.x - before[0]).hypot(child.y - before[1]);
    assert!(
        (radius - 105.).abs() < 15. && distance > 35.,
        "{radius}, {distance}"
    );
    g.enemies[0].impact(g.tick, 1, 20., &mut g.journal);
    assert!((g.enemies[0].hp - (hp - 10.)).abs() < 0.001);
    g.enemies[0].hp = hp;
    g.enemies[1].impact(g.tick, 1, 1000., &mut g.journal);
    g.split_mobs();
    assert!((g.enemies[0].hp / hp - 0.91).abs() < 0.001);
    g.split_mobs();
    assert!(
        (g.enemies[0].hp / hp - 0.91).abs() < 0.001,
        "must consume each loss once"
    );
    g.enemies.retain(|e| e.hp > 0.);
    for child in &mut g.enemies[1..] {
        child.impact(g.tick, 1, 1000., &mut g.journal);
    }
    g.split_mobs();
    g.enemies.retain(|e| e.hp > 0.);
    assert_eq!(g.enemies.len(), 1);
    let exposed = g.enemies[0].hp;
    assert!((exposed / hp - 0.19).abs() < 0.001);
    g.split_mobs();
    assert_eq!(exposed, g.enemies[0].hp);
    g.enemies[0].impact(g.tick, 1, 10., &mut g.journal);
    assert!((g.enemies[0].hp - (exposed - 10.)).abs() < 0.001);
    let mut volleys = 0;
    for tick in 65..=6 * HZ {
        g.tick = tick;
        g.bullets.clear();
        g.act_mobs();
        if g.bullets.is_empty() {
            continue;
        }
        volleys += 1;
        assert_eq!(g.bullets.len(), 5);
        for (i, b) in g.bullets.iter().enumerate() {
            assert_eq!(b.owner, source);
            assert!((b.vy.atan2(b.vx) - (i as f32 - 2.) * 0.22).abs() < 0.001);
            assert!((b.vx.hypot(b.vy) - 250.).abs() < 0.001);
            assert!((b.flight.power - 6.6).abs() < 0.001);
            assert_eq!(b.expires - tick, 3 * HZ);
        }
    }
    assert_eq!(g.enemies.len(), 1);
    assert!(volleys > 1);
    evidence(
        "matrix-links.json",
        json!({"radius_after_one_second":radius,"travel":distance,
        "protected_hit":10,"protected_raw":20,"open_hit":10,"open_raw":10,"after_one":0.91,"after_all":exposed/hp}),
    );
}

#[test]
fn matrix_feedback_credits_a_single_kill_trigger_to_the_breaker() {
    let mut g = lab("matrix");
    g.lab_level(1, 1, "common.wave.008", 1, true).unwrap();
    let source = g.enemies[0].id;
    let child = g.enemies[1].id;
    g.enemies[0].hp = 5.;
    g.players.get_mut(&1).unwrap().shift_until = 100;
    g.tick = 1;
    g.enemies[1].impact(g.tick, 1, 1000., &mut g.journal);
    g.after_combat();
    assert_eq!(g.players[&1].shift_until, 94);
    g.split_mobs();
    assert_eq!(g.players[&1].shift_until, 88);
    assert!(g.enemies.iter().all(|e| e.hp == 0.));
    g.split_mobs();
    assert_eq!(g.players[&1].shift_until, 88);
    let kills: Vec<_> = g
        .journal
        .events
        .iter()
        .filter(|e| e.kind == "enemy_defeated")
        .map(|e| (e.actor, e.target))
        .collect();
    assert_eq!(kills, [(1, child), (1, source)]);
}

#[test]
fn matrix_sandbox_overrides_only_the_root() {
    let mut g = lab("matrix");
    let cmd = serde_json::from_value(json!({"op":"scenario","case":{
        "map":"campus","count":1,"wave":1,"difficulty":1,"enemy":"matrix","seed":211,
        "hp":123,"armor":23,"shield":42
    }}))
    .unwrap();
    g.command(1, g.session, cmd).unwrap();
    assert_eq!(g.enemies.len(), 5);
    let root = &g.enemies[0];
    assert_eq!(
        (root.hp, root.motion.armor, root.protection.shield),
        (123., Some(23.), 42.)
    );
    assert!(
        g.enemies[1..].iter().all(|e| e.art == "matrixelem"
            && e.max_hp == g.mob_hp(26.)
            && e.protection.shield == 0.)
    );
}

#[test]
fn matrix_root_removes_its_own_elements_from_a_campaign_wave() {
    let mut g = room("campus", Mode::Campaign, 1);
    g.run.pending.clear();
    g.enemies.clear();
    g.run.remaining = 2;
    let i = campaign::roster()
        .iter()
        .position(|t| t.key == "matrix")
        .unwrap();
    g.spawn_profile(i, g.center());
    g.spawn_profile(i, [1980., 2040.]);
    assert_eq!(g.run.remaining, 10);
    g.enemies[0].hp = 0.;
    g.split_mobs();
    g.credit();
    g.enemies.retain(|e| e.hp > 0.);
    assert_eq!(g.run.remaining, 5);
    assert_eq!(g.enemies.iter().filter(|e| e.art == "matrix").count(), 1);
    assert_eq!(
        g.enemies.iter().filter(|e| e.art == "matrixelem").count(),
        4
    );
}

#[test]
fn infinity_regenerates_smoothly_and_fires_two_fans_with_bounded_growth() {
    let mut g = lab("infinity");
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    g.players.get_mut(&1).unwrap().spawn([1930., 1900.]);
    let max = g.enemies[0].max_hp;
    g.enemies[0].hp = max / 2.;
    let mut shots = vec![];
    let mut regen = Vec::new();
    for tick in 1..=64 * HZ {
        g.tick = tick;
        g.bullets.clear();
        g.act_mobs();
        if [1, HZ / 2, HZ, 4 * HZ].contains(&tick) {
            let ratio = g.enemies[0].hp / max;
            let expected = 0.5 + 0.035 * tick as f32 / HZ as f32;
            assert!(
                (ratio - expected).abs() < 0.00005,
                "tick={tick}, hp ratio={ratio}"
            );
            regen.push([tick as f32, ratio]);
        }
        if g.bullets.is_empty() {
            continue;
        }
        assert_eq!(g.bullets.len(), 9);
        let damage = (18. + 0.25 * tick as f32 / HZ as f32).min(18. * 1.7);
        let fronts = &g.bullets[..3];
        let rears = &g.bullets[3..];
        for b in fronts {
            assert!(b.vx > 0. && (b.vx.hypot(b.vy) - 260.).abs() < 0.001);
            assert!((b.flight.power - 0.6 * damage).abs() < 0.001);
            assert_eq!(b.expires - tick, 192);
        }
        for b in rears {
            assert!(b.vx < 0. && (b.vx.hypot(b.vy) - 208.).abs() < 0.001);
            assert!((b.flight.power - 0.4 * damage).abs() < 0.001);
            assert_eq!(b.expires - tick, 218);
        }
        assert!((fronts[0].vy.atan2(fronts[0].vx) + 0.14).abs() < 0.001);
        assert!((rears[0].vy.atan2(rears[0].vx) - (std::f32::consts::PI - 0.5)).abs() < 0.001);
        shots.push([tick as f32, fronts[0].flight.power, rears[0].flight.power]);
    }
    assert!(shots.len() > 25);
    assert!((shots.last().unwrap()[1] - 18. * 1.7 * 0.6).abs() < 0.001);
    assert_eq!(g.enemies[0].hp, max);
    assert!(g.threats.is_empty());
    evidence(
        "infinity-growth.json",
        json!({"regen":regen,"volleys":shots}),
    );
}

#[test]
fn infinity_holds_its_range_and_does_not_cast_through_a_wall() {
    fn init(distance: f32) -> Game {
        let mut g = lab("infinity");
        g.map.rects.clear();
        g.enemies[0].x = 1600.;
        g.enemies[0].y = 1900.;
        g.players
            .get_mut(&1)
            .unwrap()
            .spawn([1600. + distance, 1900.]);
        g
    }
    let offsets = [200., 330., 450.].map(|distance| {
        let mut g = init(distance);
        for tick in 1..=16 {
            g.tick = tick;
            g.act_mobs();
        }
        let e = &g.enemies[0];
        assert!((e.y - 1900.).abs() < 0.001);
        e.x - 1600.
    });
    assert!(offsets[0] < -8. && offsets[1] == 0. && offsets[2] > 8.);
    let mut g = init(330.);
    let c = g.map.cell;
    g.map.rects.push([1740. / c, 1700. / c, 40. / c, 400. / c]);
    g.enemies[0].speed = 0.;
    for tick in 1..=100 {
        g.tick = tick;
        g.act_mobs();
    }
    assert!(g.bullets.is_empty());
    g.map.rects.clear();
    g.tick += 1;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 9);
}

#[test]
fn random_variable_warns_and_cycles_through_four_independent_shot_patterns() {
    let mut g = lab("randomvar");
    g.map.rects.clear();
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    g.players.get_mut(&1).unwrap().spawn([1920., 1900.]);
    let mut warning = Vec::new();
    let mut volleys = Vec::new();
    for tick in 1..=4 * 218 {
        g.tick = tick;
        g.field.lines.retain(|l| l.until > tick);
        let before = g.bullets.len();
        g.act_mobs();
        let rounds = &g.bullets[before..];
        if let Some(first) = rounds.first() {
            let speed = first.vx.hypot(first.vy);
            volleys.push((
                tick,
                rounds.len(),
                speed.round() as u32,
                first.expires - tick,
            ));
        }
        if let Some(line) = g
            .field
            .lines
            .iter()
            .find(|l| l.kind.starts_with("random_") && l.until == tick + 58)
        {
            warning.push((tick, line.kind));
        }
    }
    assert_eq!(
        warning,
        [
            (161, "random_aimed"),
            (379, "random_ring"),
            (597, "random_burst"),
            (815, "random_spread")
        ]
    );
    let pattern = |start, stop| {
        volleys
            .iter()
            .filter(|v| (start..stop).contains(&v.0))
            .copied()
            .collect::<Vec<_>>()
    };
    assert!(
        pattern(1, 161)
            .iter()
            .all(|v| (v.1, v.2, v.3) == (7, 250, 180))
            && !pattern(1, 161).is_empty()
    );
    assert!(
        pattern(161, 379)
            .iter()
            .all(|v| (v.1, v.2, v.3) == (3, 288, 167))
            && !pattern(161, 379).is_empty()
    );
    assert!(
        pattern(379, 597)
            .iter()
            .all(|v| (v.1, v.2, v.3) == (11, 225, 192))
            && !pattern(379, 597).is_empty()
    );
    let burst = pattern(597, 815);
    assert_eq!(
        &burst[..4],
        &[
            (597, 1, 300, 141),
            (606, 1, 300, 141),
            (615, 1, 300, 141),
            (624, 1, 300, 141)
        ]
    );
    assert_eq!(burst[4].0 - burst[3].0, 96);
    assert!(
        pattern(815, 873)
            .iter()
            .any(|v| (v.1, v.2, v.3) == (7, 250, 180))
    );
    assert!(g.threats.is_empty(), "warning is not a damaging area");
    evidence(
        "random-variable-patterns.json",
        json!({"warning":warning,"shots":volleys}),
    );
}

#[test]
fn random_variable_does_not_spend_its_cast_against_a_blocking_wall() {
    let mut g = lab("randomvar");
    g.map.rects.clear();
    let c = g.map.cell;
    g.map.rects.push([1740. / c, 1700. / c, 40. / c, 400. / c]);
    g.enemies[0].x = 1600.;
    g.enemies[0].y = 1900.;
    g.enemies[0].speed = 0.;
    g.players.get_mut(&1).unwrap().spawn([1920., 1900.]);
    for tick in 1..=170 {
        g.tick = tick;
        g.act_mobs();
    }
    assert!(g.field.lines.iter().any(|l| l.kind == "random_aimed"));
    assert!(g.bullets.is_empty());
    g.map.rects.clear();
    g.tick += 1;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 3);
    assert!(
        g.bullets
            .iter()
            .all(|b| (b.flight.power - 9.6).abs() < 0.001)
    );
}

#[test]
fn series_retreats_settles_and_approaches_at_distinct_ranges() {
    fn walk(distance: f32) -> f32 {
        let mut g = lab("series");
        g.map.rects.clear();
        let [x, y] = [1200., 1600.];
        g.enemies[0].x = x;
        g.enemies[0].y = y;
        g.players.get_mut(&1).unwrap().spawn([x + distance, y]);
        for tick in 1..=16 {
            g.tick = tick;
            g.act_mobs();
        }
        let e = &g.enemies[0];
        assert!(
            (e.y - y).abs() < 0.001,
            "range {distance}: expected y={y}, got {}",
            e.y
        );
        e.x - x
    }
    let offsets = [walk(180.), walk(300.), walk(440.)];
    assert!(offsets[0] < -10. && offsets[1].abs() < 0.001 && offsets[2] > 10.);
    evidence(
        "series-motion.json",
        json!({"ticks":16,"distance":[180,300,440],"x":offsets}),
    );
}

#[test]
fn series_checks_first_and_repeated_division_clocks() {
    let mut g = lab("series");
    let id = g.enemies[0].id;
    let first = 1 + HZ / 2 + id.wrapping_mul(13) % (HZ / 2);
    let next = first + (3.4 * HZ as f32).ceil() as u32;
    let count = |g: &Game, art| g.enemies.iter().filter(|e| e.art == art).count();
    let step = |g: &mut Game, tick| {
        g.tick = tick;
        g.act_mobs();
    };
    step(&mut g, 1);
    step(&mut g, first - 1);
    assert_eq!(count(&g, "series2"), 0);
    step(&mut g, first);
    assert_eq!(count(&g, "series2"), 1);
    step(&mut g, next - 1);
    assert_eq!(count(&g, "series2"), 1);
    step(&mut g, next);
    assert_eq!(count(&g, "series2"), 2);
    let mut h = lab("series");
    h.enemies[0].hp = 0.;
    h.split_mobs();
    h.enemies.remove(0);
    h.enemies.truncate(1);
    let leaf_first = 1 + HZ / 2 + h.enemies[0].id.wrapping_mul(13) % (HZ / 2);
    let leaf_next = leaf_first + (4.2 * HZ as f32).ceil() as u32;
    step(&mut h, 1);
    step(&mut h, leaf_first - 1);
    assert_eq!(count(&h, "series3"), 0);
    step(&mut h, leaf_first);
    assert_eq!(count(&h, "series3"), 1);
    step(&mut h, leaf_next - 1);
    assert_eq!(count(&h, "series3"), 1);
    step(&mut h, leaf_next);
    assert_eq!(count(&h, "series3"), 2);
    evidence(
        "series-clocks.json",
        json!({
            "hz":HZ,"root":[first,next],"second":[leaf_first,leaf_next]
        }),
    );
}

#[test]
fn series_generations_share_local_capacity_and_keep_distinct_mass() {
    fn place(g: &mut Game, art: &'static str, at: [f32; 2]) {
        if art == "series" {
            let idx = campaign::roster()
                .iter()
                .position(|t| t.key == art)
                .unwrap();
            g.spawn_profile(idx, at);
        } else {
            g.children(vec![(art, 0, at, 1)]);
            let e = g.enemies.last_mut().unwrap();
            e.x = at[0];
            e.y = at[1];
        }
    }
    let mut g = lab("series");
    let [x, y] = [g.enemies[0].x, g.enemies[0].y];
    place(&mut g, "series", [x + 25., y]);
    place(&mut g, "series", [x, y - 780.]);
    for j in 0..5 {
        place(&mut g, "series3", [x + 45. + 15. * j as f32, y]);
    }
    for e in &mut g.enemies {
        e.speed = 0.;
    }
    g.tick = 1;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 8);
    for e in &mut g.enemies[..2] {
        e.hp *= 0.45;
    }
    g.tick = 65;
    g.act_mobs();
    // Two co-located parents plus five nearby leaves: share the last slot.
    assert_eq!(g.enemies.len(), 10);
    let flashes = g
        .field
        .lines
        .iter()
        .filter(|l| l.kind == "series_division")
        .collect::<Vec<_>>();
    assert_eq!(
        flashes.len(),
        2,
        "one cue per successful division, no cue when at capacity"
    );
    assert!(flashes.iter().all(|l| l.start == l.end
        && l.until == 65 + HZ / 2
        && (l.width - 14. * 2.4).abs() < 0.001));
    assert!(g.threats.is_empty());
    assert!((g.enemies[0].hp / g.enemies[0].max_hp - 0.40).abs() < 0.001);
    assert!((g.enemies[1].hp / g.enemies[1].max_hp - 0.45).abs() < 0.001);
    assert!((g.enemies[2].hp / g.enemies[2].max_hp - 0.88).abs() < 0.001);
    let hp2 = g.mob_hp(26.);
    let hp3 = g.mob_hp(15.);
    let children: Vec<_> = g.enemies[8..].iter().map(|e| e.id).collect();
    assert!(g.enemies[8..].iter().all(|e| e.art == "series2"
        && (e.max_hp / hp2 - 0.60).abs() < 0.001
        && (e.r - 8.5).abs() < 0.001
        && e.weight == 0));
    // With only the second-stage child alive, it emits a terminal 0.55× child.
    g.enemies.retain(|e| e.id == children[0]);
    g.tick = 66;
    g.act_mobs();
    g.tick = 130;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 2);
    let leaf = &g.enemies[1];
    assert_eq!(leaf.art, "series3");
    assert!((leaf.max_hp / hp3 - 0.55).abs() < 0.001);
    assert!((leaf.r - 5.95).abs() < 0.001);
    let leaf_id = leaf.id;
    g.enemies.retain(|e| e.id == leaf_id);
    g.tick = 2100;
    g.act_mobs();
    assert_eq!(g.enemies.len(), 1);
    assert!(
        g.enemies[0].hp > 0.,
        "terminal copy has no arbitrary lifetime"
    );
    assert!(g.bullets.is_empty() && g.threats.is_empty());

    let mut g = lab("series");
    let hp2 = g.mob_hp(26.);
    g.enemies[0].hp = 0.;
    g.split_mobs();
    assert_eq!(g.enemies.len(), 3);
    assert!(g.enemies[1..].iter().all(|e| e.art == "series2"
        && (e.max_hp / hp2 - 0.60).abs() < 0.001
        && (e.r - 7.).abs() < 0.001
        && e.weight == 0));
}

#[test]
fn many_parents_share_nearby_capacity_without_global_throttling() {
    let mut g = lab("many");
    let idx = campaign::roster()
        .iter()
        .position(|t| t.key == "many")
        .unwrap();
    let at = [g.enemies[0].x, g.enemies[0].y];
    g.spawn_profile(idx, [at[0] + 35., at[1]]);
    // Outside the first group's 520-unit count.
    g.spawn_profile(idx, [at[0], at[1] - 720.]);
    let parents: Vec<_> = g.enemies.iter().map(|e| e.id).collect();
    for e in &mut g.enemies {
        e.speed = 0.;
    }
    for tick in [1, 270, 539, 808] {
        g.tick = tick;
        g.act_mobs();
    }
    let report = g.lab_report(1, g.session).unwrap();
    let mut spawned = [0; 3];
    for e in report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "summon")
    {
        let id = e["actor"].as_u64().unwrap() as u32;
        spawned[parents.iter().position(|p| *p == id).unwrap()] += 1;
    }
    assert_eq!(spawned[0] + spawned[1], 6);
    assert_eq!(spawned[2], 6);
    evidence(
        "many-division.json",
        json!({"hz":HZ,"seed":211,"living_ticks":[270,539,808],
        "multi_parent_children":spawned,"portion_health_live":0.55,"portion_health_death":0.5,
        "max_nearby_children":6,"floor":0.45,"death_children":4}),
    );
}

#[test]
fn split_does_not_pay_again() {
    for (art, children) in [("many", 4), ("series", 2)] {
        let mut g = room("campus", Mode::Campaign, 1);
        g.run.pending.clear();
        g.enemies.clear();
        g.run.remaining = 1;
        let i = campaign::roster()
            .iter()
            .position(|t| t.key == art)
            .unwrap();
        g.spawn_profile(i, g.center());
        g.enemies[0].hp = 0.;
        g.step();
        let paid = g.run.credited;
        assert_eq!(g.enemies.len(), children);
        assert_eq!(g.run.remaining, children as u32);
        for e in &mut g.enemies {
            assert_eq!(e.weight, 0);
            e.hp = 0.;
        }
        g.split_mobs();
        g.credit();
        assert_eq!(g.run.credited, paid);
        assert_eq!(g.run.remaining, 0);
    }
}

#[test]
fn two_partial_magazines() {
    let mut g = lab("reptiloid");
    let s = g.session;
    g.command(
        1,
        s,
        Level {
            player: 1,
            talent: "spammer.wave.014".into(),
            level: 1,
            prepare: true,
        },
    )
    .unwrap();
    let input = |g: &mut Game, seq: u32, reload: bool| {
        g.command(1,s,serde_json::from_value(json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":0,"fire":false,"reload":reload})).unwrap()).unwrap();
        g.step();
    };
    g.players.get_mut(&1).unwrap().ammo = 29;
    input(&mut g, 1, true);
    assert_eq!(g.players[&1].ammo, 40);
    g.players.get_mut(&1).unwrap().ammo = 32;
    input(&mut g, 2, true);
    assert_eq!(g.players[&1].ammo, 32);
    input(&mut g, 3, false);
    input(&mut g, 4, true);
    assert_eq!(g.players[&1].gauges.bars, [[1, 97], [4, 100]]);
    while g.tick < 97 {
        g.step();
    }
    assert_eq!(g.players[&1].ammo, 40);
    assert_eq!(g.players[&1].gauges.bars, [[4, 100]]);
    for _ in 0..3 {
        g.step();
    }
    assert!(g.players[&1].gauges.bars.is_empty());
}

#[test]
fn first_three_offers_and_module_bonuses() {
    let mut g = room("complex", Mode::Campaign, 8);
    let mut first = std::collections::BTreeSet::new();
    for seed in 1..=24 {
        g.rng = StdRng::seed_from_u64(seed);
        g.run.introduced.clear();
        for wave in 1..=3 {
            g.wave = wave;
            for i in 1..=8 {
                let seen = g.run.introduced.contains(&i);
                g.draw(i, "wave", 0, "any").unwrap();
                let p = &g.players[&i];
                let c = p.class.unwrap();
                let intro = p.offer.as_ref().unwrap().choices.iter().any(|key| {
                    g.catalog.cards[key].scope == CLASSES[c]
                        && crate::game::progression::opening(c, key)
                });
                if intro && !seen {
                    first.insert(wave);
                }
                assert_eq!(seen || intro, g.run.introduced.contains(&i));
            }
        }
        assert_eq!(g.run.introduced.len(), 8);
    }
    assert_eq!(first.len(), 3);
    g.wave = 5;
    let mut rows = vec![];
    for hp in [100., 0.] {
        g.objectives
            .iter_mut()
            .find(|o| o.kind == "compute")
            .unwrap()
            .hp = hp;
        g.rng = StdRng::seed_from_u64(211);
        let mut total = 0;
        for _ in 0..300 {
            g.draw(1, "wave", 0, "any").unwrap();
            total += g.players[&1]
                .offer
                .as_ref()
                .unwrap()
                .choices
                .iter()
                .filter(|k| g.catalog.cards[*k].rarity == "R")
                .count();
        }
        rows.push(total);
        g.objectives
            .iter_mut()
            .find(|o| o.kind == "storage")
            .unwrap()
            .hp = hp;
        g.phase = "vote";
        g.run.ballot = vec![0, 1, 2];
        g.run.left = 1;
        g.step();
        assert_eq!(g.run.left, if hp > 0. { 2 * HZ } else { 3 * HZ });
    }
    assert!(rows[0] > rows[1], "{rows:?}");
}

#[test]
fn twin_door_repro() {
    let mut g = room("twin", Mode::Campaign, 2);
    g.enemies.clear();
    g.run.pending.clear();
    let i = campaign::roster()
        .iter()
        .position(|t| t.key == "reptiloid")
        .unwrap();
    g.spawn_profile(i, [3783., 1266.]);
    g.players.get_mut(&1).unwrap().x = 714.;
    let p = g.players.get_mut(&2).unwrap();
    p.x = 3758.;
    p.y = 1663.;
    for _ in 0..HZ * 30 {
        g.tick += 1;
        g.act_mobs();
        if g.players[&2].hp < g.players[&2].max_hp as f32 {
            break;
        }
    }
    assert!(
        g.players[&2].hp < g.players[&2].max_hp as f32,
        "stuck at {:?}",
        [g.enemies[0].x, g.enemies[0].y]
    );
}

#[test]
fn additive_fire_rate_with_tonic_and_streak() {
    let mut g = lab("resistor");
    for key in ["spammer.wave.036", "spammer.wave.037", "spammer.boss.004"] {
        g.grant(1, 1, key.into()).unwrap();
    }
    let p = g.players.get_mut(&1).unwrap();
    p.stats.tonic.rate = 2.;
    p.spam.streak = 4 * HZ;
    assert!((p.spam_rate() - (1. + 2. + 0.6 + 1.) * 0.7).abs() < 0.0001);
}
#[test]
fn common_combat_tradeoffs_apply_to_actual_health_and_target_types() {
    // The ratios below come from the talent catalogue, not the live Offense snapshot.
    let cases = [
        (3, 1, [1.15, 1., 1.], 100, 1.),
        (3, 7, [2.05, 1., 1.], 100, 1.),
        (3, 1000, [151., 1., 1.], 100, 1.),
        (4, 1, [1., 1.2, 1.2], 100, 1.),
        (4, 7, [1., 2.4, 2.4], 100, 1.),
        (4, 1000, [1., 201., 201.], 100, 1.),
        (10, 1, [0.95, 0.95, 0.95], 100, 1.),
        (11, 1, [1.75, 1.75, 1.75], 70, 1.),
        (17, 1, [0.75, 1., 2.25], 100, 1.),
        (18, 1, [1.75, 1., 0.75], 100, 1.),
        (21, 1, [3., 3., 3.], 100, 1.5),
    ];
    let mut report = BTreeMap::<String, Vec<Value>>::new();
    for (n, level, factors, expected_max, risk) in cases {
        let key = format!("common.wave.{n:03}");
        let scene = |treatment: u32| {
            let mut g = lab("reptiloid");
            if treatment > 0 {
                g.command(
                    1,
                    g.session,
                    Level {
                        player: 1,
                        talent: key.clone(),
                        level: treatment,
                        prepare: false,
                    },
                )
                .unwrap();
            }
            g.before_combat();
            let e = &mut g.enemies[0];
            e.motion.armor = Some(0.);
            let mut losses = [0.; 3];
            for (i, (elite, boss)) in [(false, false), (true, false), (false, true)]
                .into_iter()
                .enumerate()
            {
                e.elite = elite;
                e.boss = boss;
                e.hp = 10000.;
                e.max_hp = 10000.;
                e.protection = Protection::default();
                e.impact(1, 1, 40., &mut g.journal);
                losses[i] = 10000. - e.hp;
            }
            let p = g.players.get_mut(&1).unwrap();
            let max = p.max_hp;
            let lost = p.hit(1, 22.);
            (losses, max, lost)
        };
        let (control, base_max, base_received) = scene(0);
        let (applied, max, received) = scene(level);
        assert!(control.iter().all(|&x| x == 40.) && base_max == 100);
        for (i, factor) in factors.into_iter().enumerate() {
            assert!(
                (applied[i] - control[i] * factor).abs() < 0.001,
                "{key} at {level}: {applied:?}"
            );
        }
        assert_eq!(max, expected_max, "{key}");
        assert!(
            (received - base_received * risk).abs() < 0.001,
            "{key}: {received} vs {base_received}"
        );
        report.entry(key).or_default().push(json!({
            "level":level,"target_types":["ordinary","elite","boss"],
            "control_damage":control,"applied_damage":applied,"control_hp":base_max,
            "applied_hp":max,"control_received":base_received,"applied_received":received
        }));
    }
    evidence("common-combat-tradeoffs.json", json!(report));
}

#[test]
fn common_body_tradeoffs_apply_during_walk_healing_and_damage() {
    // Movement bonuses use the approved passive asymptote; explicit penalties
    // are separate multipliers (spec 05). Regeneration is measured at its 1s tick.
    let cases = [
        (10, 100, 1. + 2. * 0.25 / 2.25, 0.5, 50.),
        (12, 100, 0.85, 0.5, 5500. / 150.),
        (13, 80, 1., 1., 50.),
        (14, 200, 1., 0.35, 50.),
        (20, 300, 0.75, 0.5, 50.),
    ];
    let sample = |talent: Option<&str>| {
        let mut g = lab("reptiloid");
        g.enemies.clear();
        g.map.rects.clear();
        let [x, y] = [1800., 2050.];
        g.players.get_mut(&1).unwrap().spawn([x, y]);
        if let Some(key) = talent {
            g.command(
                1,
                g.session,
                Level {
                    player: 1,
                    talent: key.into(),
                    level: 1,
                    prepare: false,
                },
            )
            .unwrap();
        }
        let p = g.players.get_mut(&1).unwrap();
        let max = p.max_hp;
        let hurt = p.hit(1, 55.);
        p.hp = 20.;
        let input = |seq, dx| {
            serde_json::from_value(json!({
                "op":"input","seq":seq,"dx":dx,"dy":0,"angle":0,"fire":false,"reload":false
            }))
            .unwrap()
        };
        g.command(1, g.session, input(1, 1)).unwrap();
        g.step();
        let walked = g.players[&1].x - x;
        g.command(1, g.session, input(2, 0)).unwrap();
        while g.tick < HZ - 1 {
            g.step();
        }
        assert_eq!(g.players[&1].hp, 20.);
        g.step();
        let healed = g.players[&1].hp - 20.;
        (max, walked, hurt, healed)
    };
    let (control_max, stride, control_hurt, control_regen) = sample(None);
    assert_eq!((control_max, control_hurt, control_regen), (100, 50., 0.5));
    assert!((stride - 240. / HZ as f32).abs() < 0.001);
    let mut report = BTreeMap::new();
    for (n, max, speed, regen, hurt) in cases {
        let key = format!("common.wave.{n:03}");
        let (actual_max, walked, lost, healed) = sample(Some(&key));
        assert_eq!(actual_max, max, "{key}");
        assert!(
            (walked - stride * speed).abs() < 0.001,
            "{key}: {walked} vs {stride}"
        );
        assert!((lost - hurt).abs() < 0.001, "{key}: {lost} vs {hurt}");
        assert!((healed - regen).abs() < 0.001, "{key}: {healed} vs {regen}");
        report.insert(
            key,
            json!({"max_hp":actual_max,"movement_per_tick":walked,
            "control_movement_per_tick":stride,"damage_received_raw_55":lost,
            "restored_hp_at_first_second":healed}),
        );
    }
    evidence("common-body-tradeoffs.json", json!(report));
}

#[test]
fn common_vampirism_uses_actual_hp_damage_without_overkill() {
    let mut report = Vec::new();
    for (level, enemy_hp, player_hp, expected) in [
        (0, 10., 20., 0.),
        (1, 10., 20., 0.1),
        (10, 10., 20., 1.),
        (10, 100., 99.8, 0.2),
    ] {
        let mut g = lab("reptiloid");
        if level > 0 {
            g.command(
                1,
                g.session,
                Level {
                    player: 1,
                    talent: "common.wave.001".into(),
                    level,
                    prepare: false,
                },
            )
            .unwrap();
        }
        let p = g.players.get_mut(&1).unwrap();
        p.hp = player_hp;
        g.tick = 1;
        g.before_combat();
        let e = &mut g.enemies[0];
        e.hp = enemy_hp;
        e.impact(1, 1, 1000., &mut g.journal);
        assert_eq!(e.hp, 0.);
        g.after_combat();
        let restored = g.players[&1].hp - player_hp;
        assert!(
            (restored - expected).abs() < 0.001,
            "level {level}: {restored} vs {expected}"
        );
        report.push(
            json!({"level":level,"nominal_attack":1000,"actual_loss":enemy_hp,
            "starting_player_hp":player_hp,"restored_hp":restored}),
        );
    }
    evidence("common-vampirism.json", json!(report));
}

#[test]
fn common_combat_windows_respect_exact_expiry_and_independent_stacks() {
    fn grant(g: &mut Game, n: u32, level: u32) {
        g.command(
            1,
            g.session,
            Level {
                player: 1,
                talent: format!("common.wave.{n:03}"),
                level,
                prepare: false,
            },
        )
        .unwrap();
    }
    let mut early = Vec::new();
    for level in [1, 5] {
        let mut g = lab("reptiloid");
        grant(&mut g, 6, level);
        g.wave_start = 100;
        let mut record = Vec::new();
        for elapsed in [1, 15 * HZ, 15 * HZ + 1] {
            g.tick = g.wave_start + elapsed;
            g.before_combat();
            let e = &mut g.enemies[0];
            e.hp = 1000.;
            e.impact(g.tick, 1, 100., &mut g.journal);
            let lost = 1000. - e.hp;
            assert_eq!(
                lost,
                if elapsed <= 15 * HZ {
                    100. + 25. * level as f32
                } else {
                    100.
                }
            );
            record.push([elapsed as f32, lost]);
        }
        early.push(json!({"level":level,"elapsed_ticks_and_damage":record}));
    }

    let mut armor = Vec::new();
    for level in [1, 5] {
        let mut g = lab("reptiloid");
        grant(&mut g, 5, level);
        let limit = 5 * level;
        let start = 100;
        for i in 0..=limit {
            g.tick = start + i;
            g.before_combat();
            let p = g.players.get_mut(&1).unwrap();
            let lost = p.hit(g.tick, 1.);
            assert!((lost - 100. / (110. + 4. * i as f32)).abs() < 0.00001);
            assert_eq!(p.stats.armor_buffs.len(), (i + 1).min(limit) as usize);
        }
        let mut expiry = Vec::new();
        for (elapsed, expected) in [(0, limit), (1, limit - 1), (2, limit - 2), (limit, 0)] {
            g.tick = start + 4 * HZ + elapsed;
            g.before_combat();
            let p = g.players.get_mut(&1).unwrap();
            assert_eq!(p.stats.armor_buffs.len(), expected as usize);
            let armor = p.armor();
            assert_eq!(armor, 10. + 4. * expected as f32);
            expiry.push([g.tick as f32, armor]);
        }
        armor.push(json!({"level":level,"cap":limit,"expiry_tick_and_armor":expiry}));
    }

    let mut g = lab("reptiloid");
    grant(&mut g, 7, 1);
    g.enemies.clear();
    g.map.rects.clear();
    g.players.get_mut(&1).unwrap().x = 1800.;
    g.players.get_mut(&1).unwrap().y = 1900.;
    let mut adrenaline = Vec::new();
    for (tick, hit, fast) in [
        (1, false, false),
        (2, true, true),
        (100, true, true),
        (129, false, true),
        (227, false, true),
        (228, false, false),
    ] {
        g.tick = tick - 1;
        let cmd =
            json!({"op":"input","seq":tick,"dx":1,"dy":0,"angle":0,"fire":false,"reload":false});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        let p = g.players.get_mut(&1).unwrap();
        let x = p.x;
        if hit {
            assert!(p.hit(tick, 10.) > 0.);
        }
        g.step();
        let moved = g.players[&1].x - x;
        let expected = 240. / HZ as f32 * if fast { 1. + 2. * 0.3 / 2.3 } else { 1. };
        assert!(
            (moved - expected).abs() < 0.001,
            "tick {tick}: {moved} vs {expected}"
        );
        adrenaline.push(json!({"tick":tick,"hit":hit,"expected_fast":fast,"walk_distance":moved}));
    }
    evidence(
        "common-combat-windows.json",
        json!({"early":early,"adaptive_armor":armor,"adrenaline":adrenaline}),
    );
}

#[test]
fn common_ability_tradeoffs_change_both_actual_reuse_timers() {
    fn input(g: &mut Game, seq: u32, shift: bool, secondary: bool) {
        let cmd = json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":0,"fire":false,
                        "reload":false,"shift":shift,"secondary":secondary});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
    }
    let mut rows = Vec::new();
    for (n, shift_ticks, secondary_ticks) in [
        (0, 256, 640),
        (15, 342, 320),
        (16, 128, 854),
        (108, 128, 320),
    ] {
        let mut g = lab("reptiloid");
        g.enemies.clear();
        g.map.rects.clear();
        if n > 0 {
            g.command(
                1,
                g.session,
                Level {
                    player: 1,
                    talent: if n == 108 {
                        "common.boss.008".into()
                    } else {
                        format!("common.wave.{n:03}")
                    },
                    level: 1,
                    prepare: false,
                },
            )
            .unwrap();
        }
        input(&mut g, 1, true, true);
        g.step();
        assert_eq!(g.sweeps.len(), 1);
        assert!(g.players[&1].dash_ticks > 0);
        let mut timers = [(1 + shift_ticks, true), (1 + secondary_ticks, false)];
        timers.sort_unstable();
        let mut checked = Vec::new();
        let mut seq = 2;
        for (until, shift) in timers {
            let at = |g: &Game| {
                let p = &g.players[&1];
                if shift {
                    p.shift_until
                } else {
                    p.secondary_until
                }
            };
            assert_eq!(at(&g), until);
            g.tick = until - 2;
            input(&mut g, seq, shift, !shift);
            g.step();
            assert_eq!(at(&g), until);
            input(&mut g, seq + 1, shift, !shift);
            g.step();
            let next = until + if shift { shift_ticks } else { secondary_ticks };
            assert_eq!(at(&g), next);
            checked.push(json!({"shift":shift,"first_ready":until,"second_ready":next}));
            seq += 2;
        }
        rows.push(json!({"id":n,"talent":if n==108 {Some("common.boss.008")} else {None},"initial_shift_ticks":shift_ticks,"initial_secondary_ticks":secondary_ticks,
            "actual_reuse":checked}));
    }
    evidence("common-ability-tradeoffs.json", json!(rows));
}

#[test]
fn common_extra_choice_only_expands_wave_rewards_not_boss_or_shop() {
    let count = |enhanced: bool, wave: u32, shop: bool| {
        let mut g = room("campus", Mode::Campaign, 1);
        if enhanced {
            g.apply_card(1, "common.wave.009".into()).unwrap();
        }
        g.wave = wave;
        if shop {
            g.phase = "shop";
            g.players.get_mut(&1).unwrap().wallet = 500;
            g.command(
                1,
                g.session,
                Buy {
                    wave,
                    tx: 1,
                    price: 150,
                    focus: "any".into(),
                },
            )
            .unwrap();
            assert_eq!(g.players[&1].wallet, 350);
        } else {
            g.rewards();
            assert_eq!(g.phase, "shop");
        }
        let offer = g.players[&1].offer.as_ref().unwrap();
        let distinct = offer
            .choices
            .iter()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(distinct.len(), offer.choices.len());
        distinct.len()
    };
    let samples = [
        [count(false, 1, false), count(true, 1, false)],
        [count(false, 4, false), count(true, 4, false)],
        [count(false, 4, true), count(true, 4, true)],
    ];
    assert_eq!(samples, [[3, 4], [5, 5], [3, 3]]);
    evidence(
        "common-extra-choice.json",
        json!({"wave":samples[0],"boss":samples[1],"shop":samples[2]}),
    );
}

#[test]
fn common_fast_rescue_reduces_actual_cooperative_downed_time() {
    let mut solo = lab("reptiloid");
    assert_eq!(
        solo.lab_level(1, 1, "common.wave.002", 1, false),
        Err("ineligible")
    );
    let mut rows = Vec::new();
    let mut halfway_snapshot = None;
    for (level, expected_ticks) in [(0, 160), (1, 124), (5, 64)] {
        let mut g = room("campus", Mode::Sandbox, 2);
        g.command(1, g.session, case("reptiloid")).unwrap();
        g.enemies.clear();
        g.map.rects.clear();
        g.players.get_mut(&1).unwrap().spawn([1800., 2050.]);
        g.players.get_mut(&2).unwrap().spawn([1840., 2050.]);
        if level > 0 {
            g.lab_level(1, 1, "common.wave.002", level, false).unwrap();
        }
        let p = g.players.get_mut(&2).unwrap();
        assert!(p.hit(0, 10000.) > 0.);
        assert_eq!(p.hp, 0.);
        let mut half = None;
        for seq in 1..=expected_ticks {
            let cmd = json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":0,"fire":false,
                        "reload":false,"interact":true});
            g.command(1, g.session, serde_json::from_value(cmd).unwrap())
                .unwrap();
            g.step();
            if seq == expected_ticks / 2 {
                let snap = g.snapshot();
                let player = snap["players"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|p| p["id"] == 2)
                    .unwrap();
                let fraction = player["rescue_progress"]
                    .as_f64()
                    .expect("server publishes normalized rescue progress");
                let expected = f64::from(seq) * (1. + 0.3 * f64::from(level)) / 160.;
                assert!((fraction - expected).abs() < 0.00001);
                half = Some(fraction);
                if level == 5 && std::env::var_os("FINISH_EVIDENCE").is_some() {
                    halfway_snapshot = Some(snap);
                }
            }
            assert_eq!(
                g.players[&2].hp > 0.,
                seq == expected_ticks,
                "level {level}, tick {seq}"
            );
        }
        let p = &g.players[&2];
        assert!((p.hp - p.max_hp as f32 * 0.4).abs() < 0.001);
        assert!(
            g.journal
                .events
                .iter()
                .any(|e| e.kind == "revived" && e.actor == 1 && e.target == 2)
        );
        if level == 5
            && let Some(snap) = halfway_snapshot.take()
        {
            let mut welcome = g.welcome(1);
            welcome["card"] = json!({"id":"common.wave.002","name":"Быстрая помощь","effect":"Проверка HUD","before":"0%","after":"50%","rarity":"U"});
            evidence(
                "rescue-hud-replay.json",
                json!([welcome, snap, g.snapshot()]),
            );
        }
        rows.push(
            json!({"level":level,"revived_at":g.tick,"returned_hp":p.hp,"halfway_fraction":half}),
        );
    }
    evidence("common-fast-rescue.json", json!(rows));
}

#[test]
fn rescue_progress_clears_when_interrupted_and_restarts_from_zero() {
    let mut g = room("campus", Mode::Sandbox, 2);
    g.command(1, g.session, case("reptiloid")).unwrap();
    g.enemies.clear();
    g.map.rects.clear();
    g.players.get_mut(&1).unwrap().spawn([1800., 2050.]);
    let target = g.players.get_mut(&2).unwrap();
    target.spawn([1840., 2050.]);
    target.hit(0, 10000.);
    g.lab_level(1, 1, "common.wave.002", 5, false).unwrap();
    let mut sample = Vec::new();
    for seq in 1..=22 {
        let cmd = json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":0,"fire":false,
                        "reload":false,"interact":seq!=21});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        g.step();
        if seq >= 20 {
            let p = &g.players[&2];
            let expected = match seq {
                20 => 0.3125,
                21 => 0.,
                _ => 0.015625,
            };
            assert_eq!(p.rescue_progress, expected);
            sample.push(
                json!({"tick":seq,"raw":p.rescue,"fraction":p.rescue_progress,"helper":p.helper}),
            );
        }
    }
    evidence("rescue-hud-interruption.json", json!(sample));
}

#[test]
fn common_protective_shell_triples_an_actual_shift_barrier_and_costs_health() {
    let run = |enhanced: bool| {
        let mut g = room("campus", Mode::Sandbox, 6);
        g.command(1, g.session, case("reptiloid")).unwrap();
        g.enemies.clear();
        g.map.rects.clear();
        assert_eq!(
            g.lab_level(1, 1, "common.wave.019", 1, false),
            Err("ineligible")
        );
        if enhanced {
            g.lab_level(1, 6, "common.wave.019", 1, false).unwrap();
        }
        let cmd = json!({"op":"input","seq":1,"dx":0,"dy":0,"angle":0,"fire":false,"reload":false,"shift":true});
        g.command(6, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        g.step();
        let p = g.players.get_mut(&6).unwrap();
        let (max, barrier, hp) = (p.max_hp, p.protection.shield, p.hp);
        assert!(p.hit(g.tick, 55.) > 0.);
        (max, barrier, hp - p.hp, p.protection.shield)
    };
    let (base, shield, loss, reserve) = run(false);
    let (enhanced, multiplied, saved, remaining) = run(true);
    assert_eq!(shield, 25.);
    assert_eq!(multiplied, 75.);
    assert_eq!(enhanced, (base as f32 * 0.6).round() as u32);
    assert!(loss > 0. && saved == 0. && reserve == 0. && remaining > 0.);
    evidence(
        "common-protective-shell.json",
        json!({
            "base":{"max_hp":base,"barrier":shield,"hp_loss":loss,"remaining_barrier":reserve},
            "enhanced":{"max_hp":enhanced,"barrier":multiplied,"hp_loss":saved,"remaining_barrier":remaining}
        }),
    );
}

fn common_boss_grant(g: &mut Game, n: u32) {
    g.command(
        1,
        g.session,
        Level {
            player: 1,
            talent: format!("common.boss.{n:03}"),
            level: 1,
            prepare: false,
        },
    )
    .unwrap();
}

#[test]
fn common_boss_combat_cards_apply_to_actual_health_repair_and_damage() {
    let mut rows = Vec::new();
    for (n, max, outgoing, received, regen, restore) in [
        (0, 100, 40., 50., 0.5, 2.),
        (3, 200, 40., 50., 0.5, 2.),
        (5, 100, 60., 50., 0.5, 2.),
        (9, 100, 40., 35., 0.5, 2.),
        (10, 100, 40., 50., 1., 4.),
        (11, 100, 40., 5500. / 120., 0.5, 2.),
    ] {
        let mut g = lab("reptiloid");
        g.map.rects.clear();
        let x = g.players[&1].x;
        let y = g.players[&1].y;
        g.enemies[0].x = x + 900.;
        g.enemies[0].y = y;
        if n > 0 {
            common_boss_grant(&mut g, n);
        }
        g.command(
            1,
            g.session,
            Level {
                player: 1,
                talent: "common.wave.001".into(),
                level: 5,
                prepare: false,
            },
        )
        .unwrap();
        let p = g.players.get_mut(&1).unwrap();
        assert_eq!(p.max_hp, max);
        p.hp = 100.;
        let hurt = p.hit(1, 55.);
        assert!((hurt - received).abs() < 0.001);
        let mut damage = Vec::new();
        for (i, (elite, boss)) in [(false, false), (true, false), (false, true)]
            .into_iter()
            .enumerate()
        {
            g.tick = 1 + i as u32;
            g.before_combat();
            let e = &mut g.enemies[0];
            e.elite = elite;
            e.boss = boss;
            e.hp = 1000.;
            e.motion.armor = Some(0.);
            e.impact(g.tick, 1, 40., &mut g.journal);
            let d = 1000. - e.hp;
            assert_eq!(d, outgoing);
            damage.push(d);
        }
        let hp = g.players[&1].hp;
        g.after_combat();
        let gain = g.players[&1].hp - hp;
        // The life-steal source uses actual applied damage, including the 1.5x damage card.
        let expected_heal = if n == 5 { 3. } else { restore };
        assert!((gain - expected_heal).abs() < 0.001);
        g.enemies.clear();
        g.players.get_mut(&1).unwrap().hp = 20.;
        g.tick = HZ - 1;
        g.step();
        let repair = g.players[&1].hp - 20.;
        assert!((repair - regen).abs() < 0.001);
        rows.push(json!({"id":n,"max_hp":max,"damage_ordinary_elite_boss":damage,
            "incoming_hit_55":hurt,"health_restored_by_hit":gain,"health_restored_by_second":repair}));
    }
    evidence("common-boss-combat.json", json!(rows));
}

#[test]
fn common_boss_progress_cards_include_previous_bosses_and_waves() {
    let mut rows = Vec::new();
    for (n, completed, damage, hp, speed_points) in [
        (13, 0, 100., 100, 0.),
        (13, 3, 109., 100, 0.),
        (13, 4, 115., 100, 0.),
        (13, 36, 235., 100, 0.),
        (14, 0, 100., 100, 0.),
        (14, 3, 100., 220, 0.),
        (14, 4, 100., 320, 0.),
        (14, 36, 100., 2080, 0.),
        (15, 0, 100., 100, 0.),
        (15, 3, 100., 100, 0.03),
        (15, 4, 100., 100, 0.05),
        (15, 36, 100., 100, 0.45),
    ] {
        let mut g = lab("reptiloid");
        g.map.rects.clear();
        g.players.get_mut(&1).unwrap().spawn([1800., 2050.]);
        g.players.get_mut(&1).unwrap().stats.completed = completed;
        common_boss_grant(&mut g, n);
        g.before_combat();
        let e = &mut g.enemies[0];
        e.hp = 1000.;
        e.impact(0, 1, 100., &mut g.journal);
        let dealt = 1000. - e.hp;
        assert!((dealt - damage).abs() < 0.001, "{n} at {completed}");
        assert_eq!(g.players[&1].max_hp, hp, "{n} at {completed}");
        g.enemies.clear();
        let cmd = json!({"op":"input","seq":1,"dx":1,"dy":0,"angle":0,"fire":false,"reload":false});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        g.step();
        let stride = g.players[&1].x - 1800.;
        let target = 3.75 * (1. + 2. * speed_points / (2. + speed_points));
        assert!(
            (stride - target).abs() < 0.001,
            "{n} at {completed}: {stride} vs {target}"
        );
        rows.push(json!({"id":n,"completed_waves":completed,"max_hp":hp,"actual_damage":dealt,"stride":stride}));
    }
    evidence("common-boss-progress.json", json!(rows));
}

#[test]
fn common_boss_survival_and_buffer_are_not_permanent_immunity_or_stacks() {
    let mut g = lab("reptiloid");
    common_boss_grant(&mut g, 1);
    let p = g.players.get_mut(&1).unwrap();
    assert_eq!(p.hit(10, 10000.), 100.);
    assert!((p.hp - 30.).abs() < 0.001);
    assert_eq!(p.hit(10 + 2 * HZ - 1, 10000.), 0.);
    assert!((p.hit(10 + 2 * HZ, 10000.) - 30.).abs() < 0.001);
    assert_eq!(p.hp, 0.);
    let p = g.players.get_mut(&1).unwrap();
    p.revive(180, 1.);
    g.tick = 310;
    g.wave = 2;
    g.spawn_wave();
    let p = g.players.get_mut(&1).unwrap();
    assert_eq!(p.hit(311, 10000.), 100.);
    assert!((p.hp - 30.).abs() < 0.001);

    let mut shield = lab("reptiloid");
    common_boss_grant(&mut shield, 3);
    common_boss_grant(&mut shield, 7);
    shield.enemies.clear();
    let mut samples = Vec::new();
    for (tick, expected) in [(511, 0.), (512, 40.), (1023, 17.), (1024, 40.), (1536, 40.)] {
        shield.tick = tick - 1;
        shield.step();
        let p = shield.players.get_mut(&1).unwrap();
        assert!(
            (p.protection.shield - expected).abs() < 0.001,
            "tick {tick}: {}",
            p.protection.shield
        );
        samples.push([tick as f32, p.protection.shield]);
        if tick == 512 {
            let hp = p.hp;
            assert!((p.hit(tick, 25.3) - 23.).abs() < 0.001);
            assert_eq!(p.hp, hp);
        }
    }
    evidence(
        "common-boss-survival.json",
        json!({
            "last_chance":{"first_lethal":10,"immune_until_exclusive":138,"second_lethal_downed":138,
                           "after_new_wave_lethal":311,"after_new_wave_hp":30},
            "buffer_20_percent_of_200":samples
        }),
    );
}

#[test]
fn common_boss_resilience_shortens_real_database_root() {
    let mut rows = Vec::new();
    for (legend, gear, expected, bolt_duration) in [
        (false, false, 74, 128),
        (true, false, 18, 32),
        (false, true, 46, 80),
        (true, true, 11, 20),
    ] {
        let mut g = lab("dblock");
        g.scenario.as_mut().unwrap().attack = Some(0);
        g.map.rects.clear();
        let [x, y] = [1940., 1900.];
        g.enemies[0].x = x - 340.;
        g.enemies[0].y = y;
        g.enemies[0].speed = 0.;
        g.players.get_mut(&1).unwrap().spawn([x, y]);
        if legend {
            common_boss_grant(&mut g, 12);
        }
        if gear {
            g.lab_level(1, 1, "common.shop.044", 1, false).unwrap();
        }
        while g.tick < 88 {
            g.step();
        }
        let until = g.players[&1].stats.rooted_until;
        assert_eq!(until, 88 + expected, "legend {legend} gear {gear}");
        for seq in 89..=until {
            let cmd =
                json!({"op":"input","seq":seq,"dx":1,"dy":0,"angle":0,"fire":false,"reload":false});
            g.command(1, g.session, serde_json::from_value(cmd).unwrap())
                .unwrap();
            g.step();
            assert_eq!(g.players[&1].x > x, seq == until);
        }
        let mut bolt = lab("reptiloid");
        bolt.map.rects.clear();
        bolt.enemies.clear();
        bolt.players.get_mut(&1).unwrap().spawn([x, y]);
        if legend {
            common_boss_grant(&mut bolt, 12);
        }
        if gear {
            bolt.lab_level(1, 1, "common.shop.044", 1, false).unwrap();
        }
        bolt.scenario = None;
        bolt.mode = Mode::Campaign;
        bolt.next += 1;
        bolt.bullets.push(Bullet {
            flight: spam::Flight {
                power: 12.,
                ..Default::default()
            },
            ignore: None,
            owner: 100001,
            kind: "hostile",
            id: bolt.next,
            x,
            y,
            r: 7.,
            vx: 18.,
            vy: 0.,
            expires: HZ,
        });
        bolt.step();
        assert!(bolt.bullets.is_empty());
        assert_eq!(
            bolt.players[&1].stats.slow_until,
            1 + bolt_duration,
            "projectile duration for legend {legend}, gear {gear}"
        );
        rows.push(
            json!({"resilience":legend,"shop_resistance_60_percent":gear,"hit":88,
                         "first_moving_tick":until,"root_duration":expected,"projectile_slow_ticks":bolt_duration}),
        );
    }
    evidence("common-boss-resilience.json", json!(rows));
}

#[test]
fn common_boss_kill_bonus_expires_separately_for_each_kill() {
    let mut g = lab("reptiloid");
    common_boss_grant(&mut g, 2);
    let mut rows = Vec::new();
    for (tick, kill, expected) in [
        (10, true, 100.),
        (11, false, 102.),
        (50, true, 102.),
        (51, false, 104.),
        (393, false, 104.),
        (394, false, 102.),
        (433, false, 102.),
        (434, false, 100.),
    ] {
        g.tick = tick;
        g.before_combat();
        let e = &mut g.enemies[0];
        e.hp = 1000.;
        e.impact(tick, 1, 100., &mut g.journal);
        let dealt = 1000. - e.hp;
        assert!((dealt - expected).abs() < 0.001, "at {tick}: {dealt}");
        if kill {
            e.hp = 10.;
            e.impact(tick, 1, 100., &mut g.journal);
            assert_eq!(e.hp, 0.);
        }
        g.after_combat();
        rows.push(json!({"tick":tick,"kill_after_sample":kill,"damage":dealt,
                        "active_stacks_after_sample":g.players[&1].stats.kills.len()}));
    }
    evidence("common-boss-kill-window.json", json!(rows));
}

#[test]
fn common_boss_crit_rolls_once_for_each_independent_hit() {
    fn trial(enabled: bool) -> (u32, u32, Vec<u32>) {
        let mut g = lab("reptiloid");
        if enabled {
            common_boss_grant(&mut g, 6);
        }
        g.tick = 1;
        g.before_combat();
        let mut critical = Vec::new();
        let (mut regular, mut hits) = (0, 0);
        for shot in 0..1000 {
            let e = &mut g.enemies[0];
            e.hp = 1000.;
            let last = g.journal.events.back().map(|event| event.id);
            e.impact(1, 1, 20., &mut g.journal);
            let d = 1000. - e.hp;
            match d {
                20. => regular += 1,
                60. => critical.push(shot),
                _ => panic!("invalid damage on hit {shot}: {d}"),
            }
            let event = g.journal.events.back().unwrap();
            assert_eq!(event.kind, "enemy_hit");
            if let Some(last) = last {
                assert_eq!(event.id, last + 1);
            }
            hits += 1;
        }
        (hits, regular, critical)
    }
    let control = trial(false);
    assert_eq!(control, (1000, 1000, vec![]));
    let observed = trial(true);
    assert_eq!(trial(true), observed);
    assert!((70..=130).contains(&observed.2.len()));
    assert_eq!(observed.1 as usize + observed.2.len(), 1000);
    evidence(
        "common-boss-critical.json",
        json!({
            "seeded_repeat":true,"hits_per_case":1000,"control_critical":0,
            "normal_hit_damage":20,"critical_hit_damage":60,
            "applied_critical":observed.2.len(),"normal_hits":observed.1,
            "first_critical_hit_indexes":observed.2.into_iter().take(12).collect::<Vec<_>>(),
            "one_damage_event_per_hit":true
        }),
    );
}

#[test]
fn common_boss_resilience_shortens_live_suppression_and_dough() {
    let mut rows = Vec::new();
    for (enabled, suppressed, dough) in [(false, 205, 58), (true, 51, 14)] {
        let run = |kind: &str, x: f32| {
            let mut g = lab(kind);
            g.scenario.as_mut().unwrap().attack = Some(0);
            g.map.rects.clear();
            (g.enemies[0].x, g.enemies[0].y, g.enemies[0].speed) = (1600., 1900., 0.);
            g.players.get_mut(&1).unwrap().spawn([x, 1900.]);
            if enabled {
                common_boss_grant(&mut g, 12);
            }
            g
        };
        let mut error = run("syserror", 1940.);
        while error.tick < 97 {
            error.step();
        }
        assert_eq!(error.players[&1].stats.suppressed_until, 97 + suppressed);
        let mut much = run("much", 1650.);
        while much.tick < 162 {
            much.step();
        }
        assert_eq!(much.players[&1].stats.dough_until, 162 + dough);
        // Keep the remaining debuff, but exit the source before its next pulse.
        much.players.get_mut(&1).unwrap().x = 1900.;
        let mut stride = Vec::new();
        for tick in [163, 162 + dough - 1, 162 + dough] {
            much.tick = tick - 1;
            let x = much.players[&1].x;
            let cmd = json!({"op":"input","seq":tick,"dx":1,"dy":0,"angle":0,"fire":false,"reload":false});
            much.command(1, much.session, serde_json::from_value(cmd).unwrap())
                .unwrap();
            much.step();
            let moved = much.players[&1].x - x;
            let expected = if tick < 162 + dough { 2.475 } else { 3.75 };
            assert!((moved - expected).abs() < 0.001);
            stride.push([tick as f32, moved]);
        }
        rows.push(
            json!({"resilience":enabled,"suppression_hit":97,"suppression_duration":suppressed,
                         "dough_pulse":162,"dough_duration":dough,"walk_outside_source":stride}),
        );
    }
    evidence("common-boss-resilience-zones.json", json!(rows));
}

#[test]
fn common_boss_double_efficiency_applies_once_to_recipient_not_their_units() {
    fn trial(recipient: Option<u32>) -> ([f32; 4], Vec<(u32, f32, f32)>, f32) {
        let mut g = room("campus", Mode::Sandbox, 6);
        g.command(1, g.session, case("reptiloid")).unwrap();
        g.enemies.clear();
        g.map.rects.clear();
        for (id, x) in [
            (1, 1770.),
            (2, 1780.),
            (3, 1800.),
            (4, 1840.),
            (5, 2700.),
            (6, 1860.),
        ] {
            g.players.get_mut(&id).unwrap().spawn([x, 2050.]);
        }
        let grant = |g: &mut Game, player, key: &str, prepare| {
            g.lab_level(1, player, key, 1, prepare).unwrap()
        };
        grant(&mut g, 3, "context.wave.047", false);
        grant(&mut g, 4, "orchestrator.wave.034", false);
        grant(&mut g, 6, "deployer.wave.074", true);
        if let Some(id) = recipient {
            grant(&mut g, id, "common.boss.004", false);
        }
        g.players.get_mut(&6).unwrap().kit.profile = 6;
        for (id, angle) in [(4, 0.), (6, std::f32::consts::PI)] {
            let cmd = json!({"op":"input","seq":1,"dx":0,"dy":0,"angle":angle,"cursor":100,
                           "fire":true,"reload":false});
            g.command(id, g.session, serde_json::from_value(cmd).unwrap())
                .unwrap();
        }
        g.step();
        for id in [4, 6] {
            let cmd = json!({"op":"input","seq":2,"dx":0,"dy":0,"angle":0,"cursor":100,
                           "fire":false,"reload":false});
            g.command(id, g.session, serde_json::from_value(cmd).unwrap())
                .unwrap();
        }
        for _ in 0..3 {
            g.step();
        }
        assert_eq!(g.field.units.len(), 2);
        assert!(g.field.units.iter().any(|u| u.turret && u.profile == 6));
        let units = g
            .field
            .units
            .iter()
            .map(|u| (u.owner, u.aura.damage, u.building_effect()))
            .collect();
        g.spawn("reptiloid", [2400., 1850.]).unwrap();
        g.before_combat();
        let e = &mut g.enemies[0];
        let mut losses = [0.; 4];
        for (index, player) in [1, 2, 4, 6].into_iter().enumerate() {
            e.hp = 1000.;
            e.impact(g.tick, player, 100., &mut g.journal);
            losses[index] = 1000. - e.hp;
        }
        g.players.get_mut(&1).unwrap().x = 2920.;
        for _ in 0..3 {
            g.step();
        }
        g.before_combat();
        let e = &mut g.enemies[0];
        e.hp = 1000.;
        e.impact(g.tick, 1, 100., &mut g.journal);
        (losses, units, 1000. - e.hp)
    }
    let base = trial(None);
    let ally = trial(Some(1));
    let orc = trial(Some(4));
    let dep = trial(Some(6));
    eprintln!(
        "control {:?}; ally {:?}; Orchestrator {:?}; Deployer {:?}",
        base.0, ally.0, orc.0, dep.0
    );
    let close = |measured: f32, target: f32| {
        assert!((measured - target).abs() < 0.001, "{measured} vs {target}")
    };
    for &damage in &base.0 {
        close(damage, 131.5);
    }
    close(base.2, 100.);
    for (run, index) in [(&ally, 0), (&orc, 2), (&dep, 3)] {
        assert_eq!(run.1, base.1);
        close(run.2, 100.);
        for (i, &damage) in run.0.iter().enumerate() {
            close(damage, if i == index { 147.25 } else { 131.5 });
        }
    }
    evidence(
        "common-boss-double-efficiency.json",
        json!({
            "player_ids":[1,2,4,6],"without_card":base.0,"ally_has_card":ally.0,
            "orchestrator_has_card":orc.0,"deployer_has_card":dep.0,"units_owner_aura_building_effect":base.1,
        "player_1_after_leaving_all_auras":ally.2
        }),
    );
}

#[test]
fn common_shop_series() {
    // Values transcribed from the design, independent of the loaded effects map.
    let values = [
        [6., 12., 20., 35.],
        [100., 200., 350., 600.],
        [4., 8., 14., 24.],
        [2., 4., 7., 12.],
        [5., 10., 17., 28.],
        [8., 15., 25., 40.],
        [10., 20., 35., 60.],
        [10., 20., 35., 60.],
        [10., 20., 35., 60.],
        [15., 30., 50., 85.],
        [10., 20., 35., 60.],
    ];
    let mut rows = BTreeMap::new();
    for (group, grades) in values.iter().enumerate() {
        for (rank, &raw) in grades.iter().enumerate() {
            let key = format!("common.shop.{:03}", group * 4 + rank + 1);
            let mut cases = vec![];
            for level in [0, 1, 7, 1000] {
                let mut g = room("campus", Mode::Sandbox, 1);
                if group == 9 {
                    assert_eq!(g.lab_level(1, 1, &key, 1, false), Err("ineligible"));
                    // Deployer is eligible for barrier offers before buying talents.
                    let p = g.players.get_mut(&1).unwrap();
                    p.class = Some(5);
                    p.spawn([1800., 2050.]);
                }
                if level > 0 {
                    g.lab_level(1, 1, &key, level, false)
                        .unwrap_or_else(|e| panic!("{key} {e}"));
                }
                let p = g.players.get_mut(&1).unwrap();
                let total = raw * level as f32;
                let scale = 1. + total / 100.;
                let (actual, expected) = match group {
                    0 => {
                        g.before_combat();
                        let e = &mut g.enemies[0];
                        e.hp = 1e6;
                        e.elite = false;
                        e.boss = false;
                        e.motion.armor = Some(0.);
                        e.impact(1, 1, 100., &mut g.journal);
                        (1e6 - e.hp, 100. + total)
                    }
                    1 => (p.max_hp as f32, 100. + total),
                    2 => (p.hit(1, 55.), 5500. / (110. + total)),
                    3 => (p.recovery(), 0.5 + total),
                    4 => (p.speed(1), 1. + 2. * total / (200. + total)),
                    5 => (p.spam_rate(), scale),
                    6 | 7 => (p.cd(10, group == 7) as f32, (640. / scale).ceil()),
                    8 => {
                        p.hp = 1.;
                        g.apply_card(1, "common.wave.001".into()).unwrap();
                        g.journal.record(1, "enemy_hit", 1, 100, [0., 0.], 1.);
                        g.tick = 1;
                        g.after_combat();
                        (g.players[&1].hp - 1., 0.01 * scale)
                    }
                    9 => {
                        p.convert(Source::Resonance, 10.);
                        (p.protection.shield, 10. * scale)
                    }
                    _ => {
                        g.mode = Mode::Campaign;
                        let (x, y) = (p.x, p.y);
                        bullet(&mut g, x - 39., y, 14.);
                        g.bullets.last_mut().unwrap().r = 7.;
                        g.projectiles();
                        (
                            g.players[&1].stats.slow_until as f32,
                            (128. / scale).floor(),
                        )
                    }
                };
                assert!(
                    (actual - expected).abs() <= 0.00001 * expected.max(1.),
                    "{key} level {level} actual {actual} expected {expected}"
                );
                cases.push(json!({"level":level,"observed":actual,"expected":expected}));
            }
            rows.insert(key, cases);
        }
    }
    evidence("common-shop.json", json!(rows));
}
#[test]
fn compiler_preparation_and_ramp() {
    let mut g = room("campus", Mode::Sandbox, 5);
    g.enemies.clear();
    let p = g.players.get_mut(&5).unwrap();
    p.fire = true;
    for tick in 1..=158 {
        g.tick = tick;
        g.compiler();
        let p = g.players.get_mut(&5).unwrap();
        p.read_gauges(tick);
        assert_eq!(p.gauges.aux, 30);
        assert_eq!(p.gauges.channel, tick);
        assert_eq!(p.kit.power, tick.saturating_sub(30) as f32 / 128.);
    }
    g.players.get_mut(&5).unwrap().fire = false;
    g.compiler();
    assert_eq!(g.players[&5].kit.power, 0.);
}
#[test]
fn cadence_above_tick_rate() {
    for hz in [30, 40, 64] {
        for rate in [8, 65, 123, 320] {
            let mut next = 0.;
            let mut hits = 0;
            for tick in 1..=10 * hz {
                while crate::game::specialists::cadence_due(&mut next, tick, rate as f32, hz) {
                    hits += 1;
                }
            }
            assert_eq!(hits, 10 * rate);
        }
    }
}

#[test]
fn shield_multiplier_stops_at_boundary() {
    for bonus in [0., 0.2, 0.25, 0.5, 1., 2.5] {
        for (shield, expected_hp) in [(0., 20.), (5., 15.), (20., 0.), (100., 0.)] {
            let mut g = lab("resistor");
            let e = &mut g.enemies[0];
            e.protection.shield = shield;
            let hp = e.hp;
            e.armored_hit(1, 1, 32., 0., (bonus, "probe", 77), &mut g.journal);
            assert!((hp - e.hp - expected_hp).abs() < 0.001);
            assert!((e.protection.shield - (shield - 20. * (1. + bonus)).max(0.)).abs() < 0.001);
        }
    }
}

#[test]
fn offer_preview_is_pure_and_matches_purchase() {
    let mut g = room("campus", Mode::Sandbox, 1);
    let key = "spammer.shop.001";
    let p = &g.players[&1];
    let snapshot = serde_json::to_value(p).unwrap();
    assert_eq!(p.preview(&g.catalog, key), [("Магазин", 40., 50.)]);
    assert_eq!(snapshot, serde_json::to_value(p).unwrap());
    for id in 1..=44 {
        let id = format!("common.shop.{id:03}");
        assert!(!p.preview(&g.catalog, &id).is_empty(), "{id}");
    }
    let p = g.players.get_mut(&1).unwrap();
    p.stats.projects.push(13);
    p.stats.tonic.damage = 2.;
    p.recalculate(&g.catalog);
    let expected = p.preview(&g.catalog, key);
    assert_eq!(expected, [("Магазин", 50., 63.)]);
    let damage = p.preview(&g.catalog, "common.shop.001");
    assert_eq!(damage[0], ("Обычные ×", 1., 1.06));
    g.apply_card(1, key.into()).unwrap();
    assert_eq!(g.players[&1].magazine() as f32, expected[0].2);
    g.draw(1, "shop", 150, "attack").unwrap();
    let offer = g.players[&1].offer.as_ref().unwrap();
    assert_eq!(offer.preview.len(), 3);
    for id in &offer.choices {
        assert_eq!(offer.preview[id], g.players[&1].preview(&g.catalog, id));
    }
}

// Run actual weapon handlers. The lab case sets only the target and
// preconditions. For each boundary the last tick starts at the same shield.
fn shield_strike(
    key: &str,
    attack: &str,
    enabled: bool,
    shield: Option<f32>,
    campaign: bool,
) -> Value {
    let mut g = lab("resistor");
    let class = CLASSES.iter().position(|k| key.starts_with(k)).unwrap();
    let p = g.players.get_mut(&1).unwrap();
    p.class = Some(class);
    p.spawn([1800., 2050.]);
    g.lab_level(1, 1, key, 1, true).unwrap();
    let p = g.players.get_mut(&1).unwrap();
    if !enabled {
        p.levels.remove(key);
        p.recalculate(&g.catalog);
    }
    let plasma = attack == "plasma";
    if campaign {
        g.mode = Mode::Campaign;
        g.scenario = None;
        g.enemies.clear();
        let idx = campaign::roster()
            .iter()
            .position(|t| t.key == "resistor")
            .unwrap();
        g.spawn_profile(idx, [1920., 2050.]);
    }
    let e = &mut g.enemies[0];
    e.x = if class == 5 { 2040. } else { 1920. };
    e.y = 2050.;
    let target = e.id;
    if !campaign {
        e.motion.armor = Some(20.);
        e.speed = 0.;
        e.hp = 5000.;
        e.max_hp = e.hp;
    } else {
        assert_eq!(e.protection.shield, 13.);
    }
    for i in 0..4 * HZ {
        let p = g.players.get_mut(&1).unwrap();
        p.last_input = g.tick;
        p.fire = !matches!(class, 3 | 5);
        p.control.cursor = 80.;
        p.control.press = i == 1 && !plasma;
        if plasma {
            g.field.plasma.insert(target, 50);
        }
        if class == 4 {
            g.field.heat.insert(target, 100.);
        }
        if class == 6 {
            g.field.resonance.insert(target, (7, 12 * HZ));
        }
        if let Some(size) = shield {
            g.enemies[0].protection.shield = size;
        }
        g.step();
        for row in g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .rev()
            .take_while(|r| r["tick"] == g.tick)
        {
            if row["kind"] == "impact"
                && row["target"] == target
                // The opening wave lands before the rift in the same tick.
                // Sample its next pulse against the requested starting shield.
                && (class != 6 || g.tick > 13)
                && (attack == "*" || row["attack"] == attack)
            {
                return row.clone();
            }
        }
        if g.enemies.is_empty() {
            break;
        }
    }
    panic!(
        "{key}: missing {attack} {:?}",
        g.journal
            .trace
            .unwrap()
            .iter()
            .filter(|v| v["kind"] == "impact")
            .map(|v| v["attack"].clone())
            .take(6)
            .collect::<Vec<_>>()
    )
}

#[test]
fn shield_cards_in_combat() {
    let mut result = BTreeMap::new();
    for (key, attack, factor, pen) in [
        ("spammer.wave.019", "bullet", 1.2, 0.),
        ("autocomplete.wave.013", "missile", 1.5, 0.),
        ("context.wave.021", "strip", 1.5, 0.),
        ("context.wave.046", "aura", 1.5, 0.),
        ("orchestrator.wave.015", "agent", 1.25, 0.2),
        ("orchestrator.wave.058", "plasma", 1.5, 0.),
        ("compiler.wave.025", "beam", 1.5, 0.),
        ("compiler.boss.004", "beam", 2., 1.),
        ("deployer.wave.036", "building", 1.25, 0.25),
        ("pusher.wave.042", "rift", 1.5, 0.),
        ("patcher.wave.030", "*", 1.25, 0.),
    ] {
        let mut rows = vec![];
        for enabled in [false, true] {
            let trial = shield_strike(key, attack, enabled, Some(500.), false);
            let multiplier = if enabled { factor } else { 1. };
            let penetration = if enabled { pen } else { 0. };
            let check = |row: &Value, name: &str, expected: f64| {
                assert!(
                    (row[name].as_f64().unwrap() - expected).abs() < 0.001,
                    "{key} {name} expected {expected} {row}"
                );
            };
            check(&trial, "shield_bonus", multiplier);
            check(&trial, "penetration", penetration);
            let heat = if key.starts_with("compiler.") {
                0.6
            } else {
                1.
            };
            let armor = 20. * heat * (1. - penetration);
            check(&trial, "armor", armor);
            let damage = trial["modified"].as_f64().unwrap() / (1. + armor / 100.);
            assert!(damage > 0.);
            for size in [0., damage * 0.25, damage, 500.] {
                let hit = shield_strike(key, attack, enabled, Some(size as f32), false);
                let hp = (damage - size).max(0.);
                let absorbed = (damage * multiplier).min(size);
                check(&hit, "shield_before", size);
                check(&hit, "resistance", 0.25);
                check(&hit, "hp", hp);
                check(&hit, "shield", absorbed);
                rows.push(json!({"active":enabled,"initial":size,"expected_hp":hp,"expected_absorbed":absorbed,"hit":hit}));
            }
            let hit = shield_strike(key, attack, enabled, None, true);
            check(&hit, "shield_bonus", multiplier);
            check(&hit, "resistance", 0.25);
            let before = hit["shield_before"].as_f64().unwrap();
            let damage = hit["modified"].as_f64().unwrap() / (1. + armor / 100.);
            check(&hit, "shield", before.min(damage * multiplier));
            check(&hit, "hp", (damage - before).max(0.).min(70.));
            check(&hit, "penetration", penetration);
            rows.push(json!({"active":enabled,"campaign":true,"hit":hit}));
        }
        assert!(
            rows[8]["hit"]["shield"].as_f64() > rows[3]["hit"]["shield"].as_f64(),
            "{key}"
        );
        assert_eq!(rows[4]["hit"]["raw"], rows[9]["hit"]["raw"], "{key}");
        assert_eq!(rows[4]["hit"]["tick"], rows[9]["hit"]["tick"], "{key}");
        result.insert(key, rows);
    }
    evidence("shield-cards.json", json!(result));
}

#[test]
fn discharge_does_not_spend_its_pair_until_there_is_a_line_of_fire() {
    let mut g = lab("discharge");
    let [x, y] = [1800., 2050.];
    let cell = g.map.cell;
    g.map.rects = vec![[(x + 80.) / cell, (y - 100.) / cell, 30. / cell, 200. / cell]];
    (g.enemies[0].x, g.enemies[0].y) = (x, y);
    g.players.get_mut(&1).unwrap().spawn([x + 350., y]);
    let owner = g.enemies[0].id;
    for _ in 0..15 {
        g.step();
    }
    assert!(g.bullets.iter().all(|b| b.owner != owner));
    g.map.rects.clear();
    g.step();
    let shots: Vec<_> = g.bullets.iter().filter(|b| b.owner == owner).collect();
    assert_eq!(
        shots.len(),
        2,
        "first clear tick {}, previously blocked",
        g.tick
    );
    for shot in &shots {
        assert!((shot.vx.hypot(shot.vy) - 320.).abs() < 0.001);
    }
    let first_tick = g.tick;
    let first_power = shots[0].flight.power;
    while g.tick < first_tick + 115 {
        g.step();
        assert!(
            g.bullets
                .iter()
                .all(|b| b.owner != owner || b.flight.start == first_tick)
        );
    }
    g.step();
    assert_eq!(
        g.bullets
            .iter()
            .filter(|b| b.owner == owner && b.flight.start == g.tick)
            .count(),
        2
    );
    evidence(
        "discharge-line-of-fire.json",
        json!({
            "blocked_ticks":15,"first_pair_tick":first_tick,"repeat_pair_tick":g.tick,
            "pair_speed":320,"base_shot_power":first_power
        }),
    );
}

#[test]
fn discharge_steers_with_seeded_inertia() {
    fn trace(seed: u32) -> Vec<[f32; 2]> {
        let mut g = room("campus", Mode::Sandbox, 1);
        let mut scenario: lab::Scenario = serde_json::from_value(json!({
            "map":"campus", "count":1, "wave":1, "difficulty":1,
            "enemy":"discharge", "trace":true, "seed":seed,
        }))
        .unwrap();
        let (_, x, y) = g.map.devs[0];
        scenario.point = Some([x, y - 224.]);
        g.experiment(1, scenario).unwrap();
        let mut positions = Vec::new();
        for _ in 0..=23 {
            let e = &g.enemies[0];
            positions.push([e.x, e.y]);
            g.step();
        }
        positions
    }
    let a = trace(211);
    assert_eq!(a, trace(211), "identical seed must replay identically");
    assert_ne!(a, trace(813), "different seeds must change the trajectory");
    let velocity = |i: usize| [a[i + 1][0] - a[i][0], a[i + 1][1] - a[i][1]];
    let speed = |v: [f32; 2]| v[0].hypot(v[1]);
    let first = velocity(0);
    let second = velocity(1);
    assert!(speed(first) > 0.);
    assert!((speed(second) / speed(first) - 1.55).abs() < 0.002);
    let cruise = velocity(10);
    let turn = velocity(11);
    let corrected = [turn[0] - 0.55 * cruise[0], turn[1] - 0.55 * cruise[1]];
    assert!((speed(corrected) / speed(first) - 1.).abs() < 0.002);
    assert!((turn[0] * cruise[1] - turn[1] * cruise[0]).abs() > 0.01);
    evidence(
        "discharge-trajectories.json",
        json!({"211":a,"813":trace(813)}),
    );
}

#[test]
fn electrical_profiles_have_distinct_trajectories() {
    let mut g = lab("acsource");
    g.step();
    assert_eq!(g.bullets.len(), 5);
    let b = &g.bullets[2];
    let (x, y, vx, vy, id) = (b.x, b.y, b.vx, b.vy, b.id);
    assert_eq!(b.expires, 1 + 3 * HZ);
    assert!((vx.hypot(vy) - 250.).abs() < 0.001);
    for i in 1..=24 {
        g.step();
        let b = g.bullets.iter().find(|b| b.id == id).unwrap();
        let side = ((b.y - y) * vx - (b.x - x) * vy) / 250.;
        let expected = 26. * (std::f32::consts::TAU * 0.55 * i as f32 / HZ as f32).sin();
        assert!((side - expected).abs() < 0.006, "{side} != {expected}");
        assert_eq!(b.flight.changed, g.tick);
    }
    let mut g = lab("discharge");
    g.step();
    assert_eq!(g.bullets.len(), 2);
    assert!(
        g.bullets
            .iter()
            .all(|b| (b.vx.hypot(b.vy) - 320.).abs() < 0.001)
    );
    let mut g = lab("capacitor");
    for _ in 0..(3 * HZ) {
        g.step();
    }
    assert!(g.bullets.is_empty() && g.threats.is_empty());
    g.step();
    let start = (g.enemies[0].x, g.enemies[0].y);
    assert_eq!(g.threats.len(), 1);
    for _ in 0..54 {
        g.step();
        assert_eq!((g.enemies[0].x, g.enemies[0].y), start);
        assert!(g.bullets.is_empty());
    }
    g.step();
    assert_eq!(g.bullets.len(), 18);
    let mut sum = (0., 0.);
    for b in &g.bullets {
        sum.0 += b.vx;
        sum.1 += b.vy;
        assert!((b.vx.hypot(b.vy) - 300.).abs() < 0.001);
    }
    assert!(sum.0.hypot(sum.1) < 0.002);
}
#[test]
fn coil_turns_only_friendly_shots_in_range() {
    let mut g = lab("inductor");
    let e = &g.enemies[0];
    for (dx, kind) in [(25., "bullet"), (400., "bullet"), (25., "hostile")] {
        g.next += 1;
        g.bullets.push(Bullet {
            owner: 1,
            id: g.next,
            kind,
            x: e.x + dx,
            y: e.y,
            r: 4.,
            vx: 150.,
            vy: 0.,
            ignore: None,
            expires: 1000,
            flight: Default::default(),
        });
    }
    g.tick = 13;
    g.act_mobs();
    assert_eq!(g.bullets.len(), 3);
    let b = &g.bullets[0];
    assert!((b.vy.atan2(b.vx) - 0.2).abs() < 0.00001);
    assert!((b.vx.hypot(b.vy) - 150.).abs() < 0.001);
    assert_eq!(b.flight.changed, 13);
    for b in &g.bullets[1..] {
        assert_eq!(b.vy, 0.);
    }
    g.tick = 14;
    g.act_mobs();
    assert_eq!(g.bullets[0].flight.changed, 13);
}

#[test]
#[ignore = "explicit large Context profile"]
fn context_density_sample() {
    let mut g = lab("resistor");
    g.enemies.clear();
    let p = g.players.get_mut(&1).unwrap();
    p.class = Some(2);
    p.spawn([1800., 2050.]);
    let keys: Vec<_> = g
        .catalog
        .cards
        .values()
        .filter(|c| c.scope == "context")
        .map(|c| (c.id.clone(), c.max_level.unwrap_or(1000)))
        .collect();
    for (id, level) in keys {
        if g.players[&1].level(&id) < level {
            g.lab_level(1, 1, &id, level, true).unwrap();
        }
    }
    let mut rows = vec![];
    for _ in 0..64 {
        let start = std::time::Instant::now();
        g.step();
        let step = start.elapsed().as_micros();
        if g.tick % 8 == 1 || g.tick == 64 {
            let time = std::time::Instant::now();
            let bytes = g.packet().len();
            let packet = time.elapsed().as_micros();
            let row = json!({"tick":g.tick,"step":step,"packet":packet,"bytes":bytes,"shapes":g.field.shapes.len(),"rings":g.field.rings.len(),"r":g.players[&1].aura});
            println!("{row}");
            rows.push(row);
        }
    }
    evidence("context-density.json", json!(rows));
}
fn evidence(filename: &str, data: Value) {
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        let path = std::path::PathBuf::from(dir).join(filename);
        std::fs::write(path, serde_json::to_string_pretty(&data).unwrap() + "\n").unwrap();
    }
}
#[test]
fn roster_observations_and_deaths() {
    let mut rows = BTreeMap::new();
    let mut g = room("campus", Mode::Sandbox, 1);
    for t in campaign::roster() {
        g.command(1, g.session, case(t.key)).unwrap();
        let source = g.enemies[0].id;
        let start = [g.enemies[0].x, g.enemies[0].y];
        let (mut shots, mut zones, mut summons, mut distance) = (0, 0, 0, 0f32);
        let p = g.players.get_mut(&1).unwrap();
        p.max_hp = 10000;
        p.hp = 10000.;
        for _ in 0..6 * HZ {
            g.step();
            shots = shots.max(g.bullets.len());
            zones = zones.max(g.threats.len());
            summons = summons.max(g.enemies.iter().filter(|e| e.id != source).count());
            if let Some(e) = g.enemies.iter().find(|e| e.id == source) {
                distance = distance.max((e.x - start[0]).hypot(e.y - start[1]));
            }
        }
        let natural = g.enemies.iter().all(|e| e.id != source);
        if !natural {
            let e = g.enemies.iter_mut().find(|e| e.id == source).unwrap();
            e.impact(g.tick, 1, 1e9, &mut g.journal);
            assert_eq!(e.hp, 0.);
        }
        g.step();
        assert!(g.enemies.iter().all(|e| e.id != source));
        assert!(g.threats.iter().all(|a| a.source != source));
        assert!(g.enemies.iter().all(|e| e.weight == 0));
        let children = g.enemies.len();
        let events = g.lab_report(1, g.session).unwrap();
        let mut hits = BTreeMap::new();
        for event in events["events"].as_array().unwrap() {
            let kind = event["kind"].as_str().unwrap();
            *hits.entry(kind).or_insert(0u32) += 1;
        }
        assert!(
            distance > 0. || shots > 0 || zones > 0 || summons > 0 || !hits.is_empty(),
            "{}",
            t.key
        );
        rows.insert(t.key,json!({"peak_bullets":shots,"peak_zones":zones,"peak_children":summons,"max_distance":distance,
   "before_kill":6*HZ,"events":hits,"self_destruct":natural,"children_after":children,"source_gone":true}));
    }
    assert_eq!(rows.len(), 74);
    evidence("encounters.json", json!(rows));
}
fn allies_with_project(class: usize, key: u8) -> Game {
    let mut g = room("campus", Mode::Campaign, 1);
    g.enemies.clear();
    let p = g.players.get_mut(&1).unwrap();
    p.class = Some(class);
    p.spawn([1800., 2050.]);
    p.control.cursor = 100.;
    p.control.press = true;
    g.install(key);
    g.tick = 1;
    g.specialists();
    assert_eq!(g.field.units.len(), 1);
    g
}
#[test]
fn engineering_and_service_for_both_roles() {
    for class in [3, 5] {
        let mut g = allies_with_project(class, 5);
        let max = if class == 3 { 150. } else { 225. };
        let u = &mut g.field.units[0];
        assert_eq!(u.max_hp, max);
        u.hp = 50.;
        let (x, y) = (u.x, u.y);
        g.spawn("reptiloid", [x + 180., y]).unwrap();
        g.tick = HZ;
        g.specialists();
        assert!((g.field.units[0].hp - (50. + 0.01 * max)).abs() < 0.001);
        if class == 5 {
            assert!((g.field.units[0].building_effect() - 1.2).abs() < 0.001);
        } else {
            assert!((g.field.agent_shots[0].damage() - 14.4).abs() < 0.001);
        }
        let mut g = allies_with_project(class, 7);
        let u = &mut g.field.units[0];
        u.hp = 50.;
        let expected = 50. + 0.25 * u.max_hp;
        g.rewards();
        assert_eq!(g.field.units[0].hp, expected);
    }
}
#[test]
fn mobile_agents_and_duration() {
    let mut g = allies_with_project(3, 3);
    let u = &mut g.field.units[0];
    u.x = 1500.;
    u.y = 2050.;
    g.tick = 2;
    g.specialists();
    assert!((g.field.units[0].x - 1500. - 260. * 1.15 / HZ as f32).abs() < 0.001);
    let p = &g.players[&1];
    let (x, y) = (p.x, p.y);
    g.spawn("reptiloid", [x + 140., y]).unwrap();
    bullet(&mut g, x - 39., y, 14.);
    g.bullets.last_mut().unwrap().r = 7.;
    g.projectiles();
    assert_eq!(g.players[&1].stats.slow_until, g.tick + 106);
}
#[test]
fn projects_in_isolation() {
    let mut rows = vec![];
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.001, "{a} != {b}");
    for key in 0..15 {
        let mut g = room("campus", Mode::Campaign, 2);
        let hp = g.players[&1].max_hp;
        let speed = g.players[&1].speed(0);
        let regen = g.players[&1].recovery();
        g.install(key);
        let p = &g.players[&1];
        assert_eq!(p.project(key), 1.);
        assert_eq!(g.players[&2].project(key), 1.);
        let data = json!({"index":key,"hp":p.max_hp,"armor":p.armor(),"regen":p.recovery(),"ordinary":p.offense(false).ordinary,
    "boss":p.offense(false).boss,"speed":p.speed(0)/speed,"rate":p.rate(),"secondary":p.cd(10,false),"shift":p.cd(4,true),
    "charge":p.charge_ticks(6),"reload":p.reload_ticks(),"barrier":p.shield(),"wallet":p.wallet,"magazine":p.magazine(),"objective":g.objectives[0]});
        rows.push(data);
        match key {
            0 => {
                assert_eq!(p.max_hp, hp + 250);
                near(p.armor(), 22.);
                near(p.recovery(), regen + 5.);
            }
            1 => {
                near(p.offense(false).ordinary, 1.2);
                near(p.offense(false).boss, 1.3);
                near(p.rate(), 1.15);
            }
            2 => {
                assert_eq!(
                    (
                        p.cd(10, false),
                        p.cd(4, true),
                        p.charge_ticks(6),
                        p.reload_ticks()
                    ),
                    (475, 190, 320, 80)
                );
            }
            3 => near(p.speed(0) / speed, 1. + 0.30 / 2.15),
            4 => {
                assert_eq!(p.max_hp, 130);
                near(p.shield(), 1.5);
                near(g.players.get_mut(&1).unwrap().hit(1, 11.), 9.);
            }
            5 => {
                let p = g.players.get_mut(&1).unwrap();
                p.class = Some(5);
                p.spawn([1800., 2050.]);
                p.stats.projects.push(5);
                p.control.cursor = 100.;
                p.control.press = true;
                g.tick = 1;
                g.specialists();
                assert_eq!(g.field.units[0].max_hp, 225.);
            }
            6 => {
                let o = &mut g.objectives[0];
                near(o.max_hp, 700.);
                near(o.armor, 30.);
                near(o.protection.shield, 105.);
                o.protection.shield = 0.;
                g.tick = HZ;
                g.campaign_attacks();
                near(g.objectives[0].protection.shield, 7.);
            }
            7 => {
                g.objectives[0].hp = 100.;
                g.rewards();
                near(g.objectives[0].hp, 175.);
            }
            8 => {
                g.objectives[0].hp = 0.;
                g.emergency();
                near(g.objectives[0].hp, 100.);
                near(g.objectives[0].reduction, 0.2);
                g.objectives[0].hp = 0.;
                g.emergency();
                near(g.objectives[0].hp, 0.);
            }
            9 => {
                let (x, y) = (p.x, p.y);
                g.players.get_mut(&1).unwrap().interact = true;
                let q = g.players.get_mut(&2).unwrap();
                q.x = x;
                q.y = y;
                q.hp = 0.;
                q.downed_until = 1000;
                for t in 1..=92 {
                    g.tick = t;
                    g.rescue_step();
                    if t < 92 {
                        assert_eq!(g.players[&2].hp, 0.);
                    }
                }
                let q = &g.players[&2];
                near(q.hp, 75.);
                assert_eq!(q.protection.immune_until, 92 + 4 * HZ);
            }
            10 => {
                assert!(g.players.values().all(|p| p.wallet == 300));
                g.phase = "shop";
                g.buy(1, 1, 1, 150, "any").unwrap();
                assert_eq!(g.players[&1].wallet, 165);
            }
            11 => {
                near(p.offense(false).ordinary, 1.15);
                for (price, expected) in [
                    (150, [60, 25, 15, 0, 0]),
                    (300, [0, 40, 40, 20, 0]),
                    (500, [0, 0, 30, 70, 0]),
                ] {
                    assert_eq!(g.offer_weights(p, "shop", price).unwrap(), expected);
                }
                assert_eq!(g.offer_weights(p, "boss", 0).unwrap(), [0, 0, 0, 0, 100]);
            }
            12 => {
                near(g.objectives[0].armor, 20.);
                g.install(6);
                g.objectives[0].protection.shield = 0.;
                g.tick = HZ;
                g.campaign_attacks();
                near(g.objectives[0].protection.shield, 10.5);
                g.enemies.clear();
                let [x, y] = g.center();
                for dx in [140., 181.] {
                    g.spawn("reptiloid", [x + dx, y]).unwrap();
                }
                g.tick = 6 * HZ - 1;
                g.campaign_attacks();
                near(g.enemies[0].x, x + 140.);
                g.tick += 1;
                g.campaign_attacks();
                near(g.enemies[0].x, x + 230.);
                near(g.enemies[1].x, x + 181.);
            }
            13 => {
                assert_eq!(p.magazine(), 50);
                assert_eq!(p.charge_ticks(6), 320);
                g.step();
                assert_eq!(g.players[&2].missiles, 4);
                let mut team = room("campus", Mode::Campaign, 8);
                team.install(13);
                team.step();
                assert_eq!(team.players[&8].magazine(), 38);
                for id in [4, 6, 7] {
                    assert_eq!(team.players[&id].kit.stock, if id == 7 { 5 } else { 4 });
                }
            }
            14 => {
                assert_eq!(p.max_hp, 250);
                near(p.offense(false).ordinary, 1.15);
                near(p.speed(0) / speed, 1. + 0.16 / 2.08);
                assert_eq!(p.cd(10, false), 557);
            }
            _ => unreachable!(),
        }
    }
    evidence("project-probes.json", json!(rows));
}

#[test]
fn offline_fixed_exam_health_only_changes_an_untouched_campaign_opening() {
    let mut g = room("campus", Mode::Campaign, 1);
    g.wave = 36;
    g.enemies.clear();
    g.spawn_profile(8, [1800., 2050.]);
    let hp = g.enemies[0].hp;
    assert!(g.offline_exam_fixed_health(4).is_none());
    assert_eq!(g.enemies[0].hp, hp);
    let mut offline = Game::default();
    assert!(!offline.offline_calibration);
    offline.set_offline_campaign_seed(211).unwrap();
    assert!(offline.offline_calibration);
    g.offline_calibration = offline.offline_calibration;
    assert!(g.offline_exam_fixed_health(3).is_none());
    g.tick = g.wave_start + 1;
    assert!(g.offline_exam_fixed_health(4).is_none());
    g.tick = g.wave_start;
    g.enemies[0].hp -= 1.;
    assert!(g.offline_exam_fixed_health(4).is_none());
    g.enemies[0].hp = hp;
    g.wave = 32;
    assert!(g.offline_exam_fixed_health(4).is_none());
    g.wave = 36;
    let data = g.offline_exam_fixed_health(4).unwrap();
    assert_eq!(data["original_hp"].as_f64(), Some(hp as f64));
    assert_eq!(g.enemies[0].hp, hp * 4.);
    assert_eq!(g.enemies[0].max_hp, hp * 4.);
}

#[test]
fn offline_positive_mutation_offense_only_changes_exam_damage_and_cadence() {
    for (mode, wanted) in [
        ("natural", [2., 3., 4.]),
        ("without-prior-damage", [0., 3., 4.]),
        ("without-prior-cadence", [2., 0., 0.]),
        ("without-both", [0., 0., 0.]),
    ] {
        let mut g = room("campus", Mode::Campaign, 1);
        g.wave = 36;
        g.enemies.clear();
        g.spawn_profile(8, [1800., 2050.]);
        let boss_hp = g.enemies[0].hp;
        let p = g.players.get_mut(&1).unwrap();
        p.kit.mutation_damage = 2.;
        p.kit.mutation_rate = 3.;
        p.kit.mutation_haste = 4.;
        p.kit.mutation_hp = 0.2;
        p.kit.armor = 0.3;
        p.kit.regen = 0.4;
        p.kit.speed = 0.5;
        p.kit.mutations = 88;
        assert!(g.offline_exam_positive_mutation_offense(mode).is_none());
        g.offline_calibration = true;
        g.tick = g.wave_start + 1;
        assert!(g.offline_exam_positive_mutation_offense(mode).is_none());
        g.tick = g.wave_start;
        g.enemies[0].hp -= 1.;
        assert!(g.offline_exam_positive_mutation_offense(mode).is_none());
        g.enemies[0].hp = boss_hp;
        g.wave = 35;
        assert!(g.offline_exam_positive_mutation_offense(mode).is_none());
        g.wave = 36;
        assert!(
            g.offline_exam_positive_mutation_offense("invalid")
                .is_none()
        );
        let report = g.offline_exam_positive_mutation_offense(mode).unwrap();
        assert_eq!(report["players"][0]["before"], json!([2., 3., 4.]));
        let p = &g.players[&1];
        assert_eq!(
            [
                p.kit.mutation_damage,
                p.kit.mutation_rate,
                p.kit.mutation_haste
            ],
            wanted
        );
        assert_eq!(
            [p.kit.mutation_hp, p.kit.armor, p.kit.regen, p.kit.speed],
            [0.2, 0.3, 0.4, 0.5]
        );
        assert_eq!(p.kit.mutations, 88);
        assert_eq!(p.offense(false).boss, 1. + wanted[0]);
        assert_eq!(p.rate(), 1. + wanted[1]);
        assert_eq!(g.enemies[0].hp, boss_hp);
    }
}

#[test]
fn mixed_common_stats_and_same_tick_shield_vampirism_use_actual_layers() {
    let cards = [
        ("common.shop.001", 10),
        ("common.shop.003", 1),
        ("common.shop.005", 2),
        ("common.shop.007", 1),
        ("common.wave.011", 1),
        ("common.wave.013", 1),
        ("common.wave.014", 1),
        ("common.wave.020", 1),
        ("common.wave.021", 1),
        ("common.wave.001", 10),
        ("common.boss.003", 1),
        ("common.boss.005", 1),
        ("common.boss.007", 1),
        ("common.boss.009", 1),
    ];
    let mut rows = Vec::new();
    for reverse in [false, true] {
        let mut g = lab("reptiloid");
        for i in 0..cards.len() {
            let (key, level) = cards[if reverse { cards.len() - 1 - i } else { i }];
            g.lab_level(1, 1, key, level, false).unwrap();
        }
        let p = g.players.get_mut(&1).unwrap();
        // (100 + 200 + 350) × (1 + 1 + 2) × .7 × .8 × 2.
        assert_eq!(p.max_hp, 2912);
        p.hp = 100.;
        g.tick = 8 * HZ;
        g.before_combat();
        let p = g.players.get_mut(&1).unwrap();
        let shield = p.protection.shield;
        assert!((shield - 582.4).abs() < 0.001);
        let received = p.hit(g.tick, 55.);
        assert!((received - 52.5).abs() < 0.001);
        assert_eq!(p.hp, 100.);
        let first = &mut g.enemies[0];
        first.hp = 100.;
        first.protection.shield = 50.;
        first.motion.armor = Some(0.);
        first.impact(g.tick, 1, 40., &mut g.journal);
        assert_eq!((first.hp, first.protection.shield), (0., 0.));
        let id = spawn_named(&mut g, "reptiloid", [1900., 2050.]);
        let second = g.enemies.iter_mut().find(|e| e.id == id).unwrap();
        second.hp = 1000.;
        second.motion.armor = Some(0.);
        second.impact(g.tick, 1, 40., &mut g.journal);
        // Add ordinary modifiers, then apply the explicit 1.5 multiplier.
        let loss = 1000. - second.hp;
        assert!((loss - 273.).abs() < 0.001);
        g.after_combat();
        let healed = g.players[&1].hp - 100.;
        assert!((healed - 42.3).abs() < 0.001);
        rows.push(json!({"reverse":reverse,"max_hp":2912,"buffer":shield,
            "absorbed_incoming":received,"overkill_limited_hit":150.,
            "second_hit":loss,"healed_once":healed}));
    }
    evidence("mixed-common-layers.json", json!(rows));
}

#[test]
fn offline_objective_ledger_counts_authoritative_active_teacher_warning() {
    let mut g = lab("shizik");
    g.map.rects.clear();
    let (x, y) = (g.objectives[0].x, g.objectives[0].y);
    g.players.get_mut(&1).unwrap().spawn([x + 410., y]);
    let owner = g.enemies[0].id;
    g.enemies[0].x = x + 750.;
    g.enemies[0].y = y;
    g.objectives[0].armor = 0.;
    g.objectives[0].reduction = 0.;
    g.objectives[0].protection.shield = 3.;
    g.objectives[0].protection.ally_shield = 4.;
    let hp = g.objectives[0].hp;
    g.start_offline_objective_trace();
    g.warn_from(owner, x, y, 85., 1);
    let threat = g.threats.last().unwrap().id;
    g.step();
    assert!(g.objectives[0].hp < hp);
    assert_eq!(g.objectives[0].protection.total_shield(), 0.);
    let hit = g
        .journal
        .events
        .iter()
        .find(|e| e.actor == threat && e.kind == "objective_hit")
        .unwrap();
    let hit_id = hit.id;
    let hit_amount = hit.amount;
    let rows = g.drain_offline_objective_trace();
    let row = rows
        .iter()
        .find(|r| r["actor"] == threat)
        .expect("real active teacher warning must appear in objective ledger");
    assert_eq!(row["source"], "shizik");
    assert_eq!(row["attack"], "telegraph");
    assert_eq!(row["owner"], owner);
    assert_eq!(row["event"], hit_id);
    assert_eq!(row["shield_lost"], 7.);
    assert!((row["hp_lost"].as_f64().unwrap() - f64::from(hp - g.objectives[0].hp)).abs() < 0.001);
    assert!((row["amount"].as_f64().unwrap() - f64::from(hit_amount)).abs() < 0.001);
    evidence("objective-active-warning.json", json!(rows));
}

#[test]
fn battle_debrief_comes_only_from_actual_final_state_and_survives_full_frames() {
    let mut cases = vec![];
    for reason in ["critical", "critical_and_party", "party", "victory"] {
        let mut g = room(
            if reason.starts_with("critical") {
                "twin"
            } else {
                "campus"
            },
            if reason == "victory" {
                Mode::Practice
            } else {
                Mode::Sandbox
            },
            8,
        );
        let mut stream = stream::Stream::default();
        assert!(g.match_debrief().is_none());
        assert!(g.snapshot().get("debrief").is_none());
        let base = stream.encode(&g);
        let amount = if reason.starts_with("critical") {
            let owner = g
                .enemies
                .iter()
                .find(|e| e.boss)
                .map(|e| e.id)
                .unwrap_or_else(|| g.enemies[0].id);
            let goal = &mut g.objectives[0];
            goal.hp = 10.;
            goal.protection.shield = 1.;
            goal.protection.ally_shield = 2.;
            let (x, y) = (goal.x, goal.y);
            g.map.rects.clear();
            g.warn_from(owner, x, y, 85., 1);
            Some((owner, g.threats.last().unwrap().id, g.objectives[0].id))
        } else {
            None
        };
        if reason == "party" || reason == "critical_and_party" {
            for p in g.players.values_mut() {
                p.hit(g.tick, 100000.);
            }
        }
        if reason == "victory" {
            g.enemies.clear();
            g.tick = LIMIT - 1;
        }
        g.step();
        assert_eq!(g.phase, if reason == "victory" { "won" } else { "lost" });
        let result = g.match_debrief().unwrap();
        assert_eq!(result["reason"], reason);
        if let Some((owner, threat, goal)) = amount {
            assert_eq!(result["destroyed"], json!([goal]));
            let a = &result["goals"][0];
            assert_eq!(a["id"], goal);
            assert_eq!(a["total"], json!({"hp":10.,"shield":3.,"hits":1}));
            assert_eq!(a["sources"][0]["attack"], "telegraph");
            assert!(a["sources"][0]["art"].is_string());
            assert_eq!(a["last"]["owner"], owner);
            assert_eq!(a["last"]["actor"], threat);
            assert_eq!(result["goals"][1]["total"]["hp"], 0.);
        } else {
            assert_eq!(result["destroyed"], json!([]));
        }
        let frame = stream.encode(&g);
        let decoded: Value = serde_json::from_slice(&frame.select(Some(base.id))).unwrap();
        assert_eq!(
            decoded["op"], "full",
            "terminal state must not require an old delta base"
        );
        assert_eq!(decoded["debrief"], result);
        let reconnect: Value = serde_json::from_slice(&stream.encode(&g).select(None)).unwrap();
        assert_eq!(reconnect["debrief"], result);
        cases.push(json!({"reason":reason,"welcome":g.welcome(1),"state":g.snapshot()}));
        g.command(1, g.session, Command::Restart { confirm: true })
            .unwrap();
        assert!(g.match_debrief().is_none());
        assert!(g.journal.objective_losses.is_empty());
    }
    evidence("match-debrief-cases.json", json!(cases));
}

#[test]
fn battle_debrief_keeps_totals_but_retires_old_source_ids_at_wave_end() {
    let mut g = room("campus", Mode::Drill, 1);
    let enemy = g.enemies[0].id;
    let art = g.enemies[0].art;
    let goal = g.objectives[0].id;
    // These calls are controlled ledger boundaries, not enemy AI tests:
    // live active telegraphs, projectiles and rifts are checked separately.
    let o = &mut g.objectives[0];
    o.armor = 0.;
    o.protection.shield = 5.;
    o.protection.ally_shield = 3.;
    g.journal
        .damage_objective(1, "contact", enemy, enemy, o, 10.);
    g.journal.damage_objective(2, "rift", 1, 1, o, 4.);
    g.journal.damage_objective(3, "siege", 99999, 99999, o, 2.);
    o.protection.immune_until = 5;
    g.journal
        .damage_objective(4, "projectile", 88888, enemy, o, 100.);
    let before = g.journal.objective_losses[&goal].summarize(goal);
    assert_eq!(before["total"], json!({"hp":8.,"shield":8.,"hits":3}));
    assert_eq!(before["sources"].as_array().unwrap().len(), 3);
    assert_eq!(before["sources"][0]["art"], art);
    assert_eq!(before["sources"][1]["art"], "pusher");
    assert!(before["sources"][2]["art"].is_null());
    assert_eq!(before["last"]["tick"], 3);
    g.finish_wave();
    assert!(!g.journal.objective_sources.contains_key(&enemy));
    assert!(
        g.enemies
            .iter()
            .all(|e| g.journal.objective_sources.get(&e.id) == Some(&e.art))
    );
    assert_eq!(g.journal.objective_losses[&goal].summarize(goal), before);
}

#[test]
fn objective_risk_reports_only_current_overlapping_warning_shapes_and_clears_on_wire() {
    let mut g = room("twin", Mode::Sandbox, 8);
    g.map.rects.clear();
    g.tick = 1;
    let source = g.enemies.iter().find(|e| e.boss).unwrap().id;
    let art = g.enemies.iter().find(|e| e.id == source).unwrap().art;
    let a = [g.objectives[0].x, g.objectives[0].y];
    let b = [g.objectives[1].x, g.objectives[1].y];
    let a_id = g.objectives[0].id;
    let b_id = g.objectives[1].id;
    g.warn_from(source, a[0], a[1], 85., 1);
    let nearest = g.threats.last().unwrap().id;
    g.warn_from(source, a[0], a[1], 85., 5);
    g.warn_from(source, b[0], b[1], 85., 4);
    // These visually overlapping circles cannot damage the developer.
    g.warn_from(source, b[0], b[1], 85., 1);
    g.threats.last_mut().unwrap().hits_objectives = false;
    g.warn_from(source, b[0], b[1], 85., 2);
    g.threats.last_mut().unwrap().objective_multiplier = 0.;
    g.warn_from(source, a[0], a[1] + 600., 85., 1);
    let mut stream = stream::Stream::default();
    let start = stream.publish(&g, true);
    let before: Value = serde_json::from_slice(&start.select(None)).unwrap();
    assert_eq!(before["objective_risks"].as_array().unwrap().len(), 2);
    let r = &before["objective_risks"][0];
    assert_eq!(r["target"], a_id);
    assert_eq!(r["zones"], 2);
    assert_eq!(r["at"], 2);
    assert_eq!(r["threat"], nearest);
    assert_eq!(r["art"], art);
    assert_eq!(before["objective_risks"][1]["target"], b_id);
    assert_eq!(before["objective_risks"][1]["zones"], 1);
    assert_eq!(before["objective_risks"][1]["at"], 5);
    g.step();
    let during = g.snapshot();
    assert_eq!(
        during["objective_risks"][0]["zones"], 1,
        "the actual hit is no longer an upcoming warning"
    );
    assert!(g.journal.events.iter().any(|e| e.kind == "objective_hit"
        && e.actor == nearest
        && e.target == a_id
        && e.amount > 0.));
    let frame = stream.publish(&g, true);
    let delta: Value = serde_json::from_slice(&frame.select(Some(start.id))).unwrap();
    assert_eq!(delta["op"], "delta");
    assert_eq!(delta["objective_risks"], during["objective_risks"]);
    // Kill the actual source and resolve the existing step cancellation.
    g.enemies.iter_mut().find(|e| e.id == source).unwrap().hp = 0.;
    g.step();
    let cleared = g.snapshot();
    assert!(cleared.get("objective_risks").is_none());
    assert!(g.journal.events.iter().any(|e| e.kind == "cancel"));
    let after = stream.publish(&g, true);
    let clear_delta: Value = serde_json::from_slice(&after.select(Some(frame.id))).unwrap();
    assert_eq!(clear_delta["op"], "delta");
    assert!(clear_delta.get("objective_risks").is_none());
    let recovery: Value = serde_json::from_slice(&stream.encode(&g).select(None)).unwrap();
    assert!(recovery.get("objective_risks").is_none());
    evidence(
        "objective-risk-twin.json",
        json!({"welcome":g.welcome(1),"before":before,"during":during,
        "cleared":cleared,"delta":delta,"clear_delta":clear_delta,"recovery":recovery}),
    );
}

#[test]
fn indexed_warning_source_cleanup_preserves_real_cancel_order_and_live_owner() {
    let mut g = room("campus", Mode::Sandbox, 1);
    let live = g.enemies[0].id;
    let dead = g.enemies[1].id;
    let unknown = g.next + 10_000;
    let [x, y] = g.center();
    g.warn_from(dead, x, y, 50., 80);
    let first_cancel = g.threats.last().unwrap().id;
    g.warn_from(live, x, y, 50., 80);
    let surviving = g.threats.last().unwrap().id;
    g.warn_from(unknown, x, y, 50., 80);
    let second_cancel = g.threats.last().unwrap().id;
    g.enemies.iter_mut().find(|e| e.id == dead).unwrap().hp = 0.;
    g.step();
    assert_eq!(
        g.threats
            .iter()
            .filter(|t| t.id <= second_cancel)
            .map(|t| t.id)
            .collect::<Vec<_>>(),
        [surviving]
    );
    assert_eq!(
        g.journal
            .events
            .iter()
            .filter(|e| e.kind == "cancel")
            .map(|e| e.actor)
            .collect::<Vec<_>>(),
        [first_cancel, second_cancel]
    );
    assert!(g.enemies.windows(2).all(|w| w[0].id < w[1].id));
    assert!(g.enemies.iter().any(|e| e.id == live && e.hp > 0.));
}
