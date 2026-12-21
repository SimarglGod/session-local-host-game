use super::*;

fn grant(g: &mut Game, id: u32, level: u32) {
    g.command(
        1,
        g.session,
        Level {
            player: 1,
            talent: format!("spammer.wave.{id:03}"),
            level,
            prepare: false,
        },
    )
    .unwrap();
}

fn input(g: &mut Game, seq: u32, fire: bool, reload: bool) {
    let c = json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":0,
                   "fire":fire,"reload":reload});
    g.command(1, g.session, serde_json::from_value(c).unwrap())
        .unwrap();
}

fn lab_gun(target: bool) -> Game {
    let mut g = lab("reptiloid");
    g.map.rects.clear();
    g.players.get_mut(&1).unwrap().spawn([1800., 2050.]);
    if target {
        g.scenario.as_mut().unwrap().stationary = true;
        let e = &mut g.enemies[0];
        (e.x, e.y, e.hp, e.max_hp) = (1880., 2050., 1000., 1000.);
        e.motion.armor = Some(0.);
    } else {
        g.enemies.clear();
    }
    g
}

#[test]
fn volley_card_changes_real_bullets_spread_and_ammunition() {
    let mut rows = Vec::new();
    for (id, level, shots, cost, spread) in [
        (0, 0, 1, 1, 0.),
        (1, 1, 2, 2, 0.08),
        (1, 4, 5, 5, 0.32),
        (5, 1, 4, 4, 0.72),
        (5, 2, 7, 7, 0.72),
        (7, 1, 2, 1, 0.),
        (40, 1, 6, 6, 1.25),
    ] {
        let mut g = lab_gun(false);
        if id > 0 {
            grant(&mut g, id, level);
        }
        let stock = g.players[&1].ammo;
        input(&mut g, 1, true, false);
        g.step();
        assert_eq!(g.bullets.len(), shots);
        assert!(g.bullets.iter().all(|b| b.owner == 1 && b.kind == "bullet"));
        assert_eq!(stock - g.players[&1].ammo, cost);
        let angles: Vec<_> = g.bullets.iter().map(|b| b.vy.atan2(b.vx)).collect();
        let actual = angles.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - angles.iter().copied().fold(f32::INFINITY, f32::min);
        assert!((actual - spread).abs() < 0.0001);
        if id == 7 {
            assert_eq!(g.bullets[1].y - g.bullets[0].y, 18.);
        }
        rows.push(json!({"id":id,"level":level,"bullets":shots,"spent":cost,
                         "angles_radians":angles,"spread_radians":actual}));
    }
    evidence("spammer-volley-cards.json", json!(rows));
}

#[test]
fn repeat_cards_fire_after_release_and_charge_only_paid_rounds() {
    let mut rows = Vec::new();
    for (cards, ticks, cost) in [
        (vec![], vec![1], 1),
        (vec![(2, 1)], vec![1, 8], 2),
        (vec![(2, 3)], vec![1, 8, 14, 21], 4),
        (vec![(4, 1)], vec![1, 8, 14], 3),
        (vec![(4, 2)], vec![1, 8, 14, 21, 27], 5),
        (vec![(2, 3), (3, 2)], vec![1, 6, 11, 16], 4),
        (vec![(2, 1), (6, 1)], vec![1, 8], 1),
    ] {
        let mut g = lab_gun(false);
        for &(id, level) in &cards {
            grant(&mut g, id, level);
        }
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 33 {
            g.step();
        }
        let actual: Vec<_> = g.bullets.iter().map(|b| b.flight.start).collect();
        assert_eq!(actual, ticks, "{cards:?}");
        assert_eq!(40 - g.players[&1].ammo, cost);
        rows.push(json!({"cards":cards,"shot_ticks":actual,"spent":cost}));
    }
    evidence("spammer-repeat-cards.json", json!(rows));
}

#[test]
fn weapon_tradeoffs_are_visible_in_actual_hits_sizes_and_first_volleys() {
    let mut rows = Vec::new();
    for (id, level, hp_loss, radius, speed, lifetime, first_gap, slots) in [
        (0, 0, 10., 3., 760., 97, 8, 40),
        (36, 1, 8., 3., 760., 97, 5, 40),
        (37, 1, 16., 3.9, 760., 97, 11, 40),
        (39, 1, 10., 3., 1520., 73, 8, 40),
        (41, 1, 25., 5.25, 760., 97, 8, 20),
    ] {
        let mut g = lab_gun(true);
        if id > 0 {
            grant(&mut g, id, level);
        }
        assert_eq!(g.players[&1].ammo, slots);
        input(&mut g, 1, true, false);
        g.step();
        assert_eq!(g.bullets.len(), 1);
        let shot = &g.bullets[0];
        assert!((shot.r - radius).abs() < 0.0001);
        assert_eq!(shot.vx.hypot(shot.vy), speed);
        assert_eq!(shot.expires - shot.flight.start, lifetime);
        while g.tick < 14 {
            g.step();
        }
        let hits: Vec<_> = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "impact")
            .collect();
        let first = hits.first().unwrap()["hp"].as_f64().unwrap() as f32;
        assert!((first - hp_loss).abs() < 0.0001, "{id}");
        let mut cadence = lab_gun(false);
        if id > 0 {
            grant(&mut cadence, id, level);
        }
        input(&mut cadence, 1, true, false);
        while cadence.tick < 16 {
            cadence.step();
        }
        let ticks: Vec<_> = cadence.bullets.iter().map(|b| b.flight.start).collect();
        assert_eq!(ticks[1] - ticks[0], first_gap, "{id}: {ticks:?}");
        rows.push(json!({"id":id,"initial_stock":slots,"first_hit_loss":first,
                         "bullet_radius":radius,"speed":speed,"lifetime_ticks":lifetime,"shot_ticks":ticks}));
    }
    evidence("spammer-weapon-stats.json", json!(rows));
}

#[test]
fn extended_magazine_refills_to_capacity_and_last_round_hits_once() {
    let mut result = Vec::new();
    for (enabled, amount, ticks) in [(false, 40, 96), (true, 70, 128)] {
        let mut g = lab_gun(false);
        if enabled {
            grant(&mut g, 38, 1);
        }
        g.players.get_mut(&1).unwrap().ammo = 17;
        input(&mut g, 1, false, true);
        g.step();
        assert_eq!(g.players[&1].ammo, 0);
        assert_eq!(g.players[&1].reload, ticks);
        input(&mut g, 2, false, false);
        while g.tick < ticks {
            g.step();
            assert_eq!(g.players[&1].ammo, 0);
        }
        g.step();
        assert_eq!(g.players[&1].ammo, amount);
        result.push(json!({"long_magazine":enabled,"refill_size":amount,
                           "start":1,"ready":g.tick,"duration_ticks":ticks}));
    }
    let mut last = Vec::new();
    for (level, damage) in [(0, 10.), (1, 20.), (5, 60.)] {
        let mut g = lab_gun(true);
        if level > 0 {
            grant(&mut g, 9, level);
        }
        g.players.get_mut(&1).unwrap().ammo = 1;
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 12 {
            g.step();
        }
        assert_eq!(1000. - g.enemies[0].hp, damage);
        assert!(g.bullets.is_empty());
        assert_eq!(g.players[&1].ammo, 0);
        last.push(json!({"level":level,"single_hit_damage":damage}));
    }
    evidence(
        "spammer-magazine-and-last-round.json",
        json!({"reload":result,"last_round":last}),
    );
}

#[test]
fn spare_magazines_keep_separate_deadlines_and_fire_when_the_first_returns() {
    let mut rows = Vec::new();
    for level in [1, 3] {
        let mut g = lab_gun(false);
        grant(&mut g, 14, level);
        g.players.get_mut(&1).unwrap().ammo = 17;
        input(&mut g, 1, false, true);
        g.step();
        assert_eq!((g.players[&1].ammo, g.players[&1].reload), (40, 0));
        assert_eq!(g.players[&1].spam.reserve, [97]);
        let mut samples = vec![vec![1, 40, 0, 97]];
        let mut seq = 2;
        for i in 1..=level {
            let when = 1 + i * 10;
            input(&mut g, seq, false, false);
            seq += 1;
            while g.tick < when - 2 {
                g.step();
            }
            input(&mut g, seq, true, false);
            seq += 1;
            g.step();
            assert_eq!(g.players[&1].ammo, 39);
            input(&mut g, seq, false, true);
            seq += 1;
            g.step();
            let p = &g.players[&1];
            let till = if i == level { 97 - when } else { 0 };
            assert_eq!(p.reload, till);
            assert_eq!(p.ammo, if i == level { 0 } else { 40 });
            let expected: Vec<_> = (u32::from(i == level)..=i).map(|k| 97 + k * 10).collect();
            assert_eq!(p.spam.reserve, expected);
            let mut row = vec![when, p.ammo, till];
            row.extend(expected);
            samples.push(row);
        }
        while g.tick < 96 {
            input(&mut g, seq, false, true);
            seq += 1;
            g.step();
            assert_eq!(g.players[&1].ammo, 0);
        }
        input(&mut g, seq, true, false);
        g.step();
        assert_eq!(g.tick, 97);
        assert!(g.bullets.iter().any(|b| b.flight.start == 97));
        assert_eq!((g.players[&1].ammo, g.players[&1].reload), (39, 0));
        assert_eq!(g.players[&1].spam.reserve.len(), level as usize);
        rows.push(
            json!({"level":level,"reload_samples_tick_ammo_remaining_and_other_ready":samples,
                         "first_return_fired_at":g.tick,"ammo_after_returned_round":39}),
        );
    }
    evidence("spammer-independent-reserves.json", json!(rows));
}

#[test]
fn reload_shards_spawn_once_per_manual_or_automatic_reload() {
    let mut rows = Vec::new();
    for level in [0, 1, 5] {
        for automatic in [false, true] {
            let mut g = lab_gun(false);
            if level > 0 {
                grant(&mut g, 13, level);
            }
            g.players.get_mut(&1).unwrap().ammo = if automatic { 1 } else { 17 };
            input(&mut g, 1, automatic, !automatic);
            g.step();
            assert_eq!(
                g.bullets.iter().filter(|b| b.kind == "shard").count(),
                (4 * level) as usize
            );
            for seq in 2..=10 {
                input(&mut g, seq, false, true);
                g.step();
                assert!(
                    g.bullets
                        .iter()
                        .filter(|b| b.kind == "shard")
                        .all(|b| b.flight.start == 1)
                );
            }
            assert_eq!(g.players[&1].reload, 87);
            rows.push(
                json!({"level":level,"automatic":automatic,"first_tick_shards":4*level,
                             "holding_reload_did_not_spawn_again":true}),
            );
        }
    }
    evidence("spammer-reload-shards.json", json!(rows));
}

#[test]
fn shift_ammunition_and_dash_reserves_apply_on_actual_shift_commands() {
    fn shift(g: &mut Game, seq: u32) {
        let cmd = json!({"op":"input","seq":seq,"dx":1,"dy":0,"angle":0,
                        "fire":false,"reload":false,"shift":true});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        g.step();
    }
    let mut ammo = Vec::new();
    for (level, start, end) in [(0, 10, 10), (1, 10, 16), (5, 1, 31), (5, 39, 40)] {
        let mut g = lab_gun(false);
        if level > 0 {
            grant(&mut g, 25, level);
        }
        g.players.get_mut(&1).unwrap().ammo = start;
        shift(&mut g, 1);
        assert!(g.players[&1].dash_ticks > 0);
        assert_eq!(g.players[&1].ammo, end);
        shift(&mut g, 2);
        assert_eq!(g.players[&1].ammo, end);
        ammo.push(
            json!({"level":level,"prior_ammo":start,"after":end,"before_ready_no_ammo_gain":true}),
        );
    }
    let mut reserve = Vec::new();
    for (level, uses) in [(0, 1), (1, 2), (3, 4)] {
        let mut g = lab_gun(false);
        if level > 0 {
            grant(&mut g, 26, level);
        }
        for i in 1..=uses + 1 {
            shift(&mut g, i);
            assert_eq!(g.players[&1].spam.dashes.len() as u32, i.min(uses));
        }
        assert_eq!(g.players[&1].shift_until, 257);
        while g.tick < 256 {
            g.step();
        }
        shift(&mut g, uses + 2);
        assert!(g.players[&1].spam.dashes.contains(&(257 + 256)));
        reserve.push(
            json!({"level":level,"uses_before_recharge":uses,"first_reuse_tick":257,
                            "per_charge_deadline":g.players[&1].spam.dashes}),
        );
    }
    evidence(
        "spammer-shift-stock.json",
        json!({"ammo":ammo,"reserve":reserve}),
    );
}

#[test]
fn kills_refund_actual_ammo_while_nonlethal_hits_do_not() {
    let mut rows = Vec::new();
    for level in [0, 1, 5] {
        let mut g = lab_gun(true);
        if level > 0 {
            grant(&mut g, 10, level);
        }
        g.players.get_mut(&1).unwrap().ammo = 20;
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 8 {
            g.step();
        }
        assert_eq!(g.enemies[0].hp, 990.);
        assert_eq!(g.players[&1].ammo, 19);
        g.enemies[0].hp = 5.;
        input(&mut g, 3, true, false);
        g.step();
        input(&mut g, 4, false, false);
        while g.tick < 16 {
            g.step();
        }
        assert!(g.enemies.is_empty());
        assert_eq!(g.players[&1].ammo, 18 + 2 * level);
        rows.push(json!({"level":level,"nonlethal_ammo":19,"after_kill_ammo":18+2*level,"real_refund":2*level}));
    }
    evidence("spammer-kill-ammunition.json", json!(rows));
}

#[test]
fn reload_and_round_chances_change_executed_actions_not_projectile_count() {
    let mut rows = Vec::new();
    let seeds = 200;
    for (card, level, target) in [
        (11, 0, 0),
        (11, 1, 20),
        (11, 5, 100),
        (12, 0, 0),
        (12, 1, 30),
        (12, 5, 150),
    ] {
        let mut won = 0;
        for seed in 0..seeds {
            let mut g = lab_gun(false);
            if level > 0 {
                grant(&mut g, card, level);
            }
            g.rng = StdRng::seed_from_u64(seed);
            let mut reference = StdRng::seed_from_u64(seed);
            let roll: u32 = rand::Rng::random_range(&mut reference, 0..100);
            let threshold = level * if card == 11 { 10 } else { 15 };
            let success = if card == 11 {
                g.players.get_mut(&1).unwrap().ammo = 17;
                input(&mut g, 1, false, true);
                g.step();
                let p = &g.players[&1];
                match (p.ammo, p.reload) {
                    (40, 0) => true,
                    (0, 96) => false,
                    other => panic!("unexpected reload state: {other:?}"),
                }
            } else {
                input(&mut g, 1, true, false);
                g.step();
                assert_eq!(g.bullets.len(), 1);
                match g.players[&1].ammo {
                    40 => true,
                    39 => false,
                    other => panic!("unexpected stock: {other}"),
                }
            };
            assert_eq!(
                success,
                roll < threshold,
                "card {card} level {level} seed {seed}"
            );
            won += u32::from(success);
        }
        if target == 0 {
            assert_eq!(won, 0);
        } else {
            assert!(
                (won as i32 - target).abs() <= 25,
                "{card} at {level}: {won}"
            );
        }
        rows.push(json!({"id":card,"level":level,"samples":seeds,"actual_successes":won,"nominal_expected":target,"every_roll_matches_threshold":true}));
    }
    evidence("spammer-reload-and-round-chances.json", json!(rows));
}

#[test]
fn extended_shift_moves_the_player_over_the_expected_actual_distance() {
    let mut rows = Vec::new();
    for (level, expected) in [(0, 220.), (1, 275.), (5, 495.)] {
        let mut g = lab_gun(false);
        if level > 0 {
            grant(&mut g, 23, level);
        }
        let x = g.players[&1].x;
        let cmd = json!({"op":"input","seq":1,"dx":0,"dy":0,"angle":0,"fire":false,
                        "reload":false,"shift":true});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        for _ in 0..16 {
            g.step();
        }
        let actual = g.players[&1].x - x;
        assert!((actual - expected).abs() < 0.01);
        rows.push(json!({"level":level,"distance":actual,"samples_end":g.tick}));
    }
    evidence("spammer-long-dash.json", json!(rows));
}
