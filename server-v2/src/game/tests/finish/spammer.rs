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
fn empty_swept_segment_cache_invalidates_when_real_knockback_creates_contact() {
    for movement_only in [false, true] {
        let mut g = lab_gun(true);
        grant(&mut g, 18, 1);
        let e = &g.enemies[0];
        let (x, y, r) = (e.x, e.y, e.r);
        let lane = x + r + 6.;
        let mut round = |x, y, vx, vy| {
            g.next += 1;
            Bullet {
                flight: Default::default(),
                ignore: None,
                id: g.next,
                owner: 1,
                kind: "bullet",
                expires: g.tick + HZ,
                r: 2.,
                x,
                y,
                vx,
                vy,
            }
        };
        let miss = round(lane, y - 10., 0., 1280.);
        let first = round(x - r - 8., y, 1280., 0.);
        let second = round(lane, y - 10., 0., 1280.);
        let miss_id = miss.id;
        g.bullets = vec![miss, first, second];
        g.spatial.rebuild(&g.enemies);
        g.projectiles_with_miss_cache(movement_only);
        assert!(g.enemies[0].x > x + 14.);
        assert!(g.enemies[0].y > y + 14.);
        assert!((g.enemies[0].hp - 980.).abs() < 0.001);
        assert_eq!(g.bullets.len(), 1);
        assert_eq!(g.bullets[0].id, miss_id);
        let hits: Vec<_> = g
            .journal
            .events
            .iter()
            .filter(|e| e.kind == "enemy_hit")
            .map(|e| (e.actor, e.target, e.amount))
            .collect();
        assert_eq!(hits, vec![(1, g.enemies[0].id, 10.); 2]);
    }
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
fn full_magazine_multi_barrels_repeats_and_both_reload_events() {
    let mut report = vec![];
    for free in [false, true] {
        let mut g = lab_gun(false);
        for (card, rank) in [(1, 2), (2, 2), (7, 1), (9, 1), (13, 1)] {
            grant(&mut g, card, rank);
        }
        if free {
            grant(&mut g, 6, 1);
        }
        assert_eq!(g.players[&1].ammo, 40);
        let mut paid = 0;
        let mut rounds = 0;
        let mut shards = 0;
        let mut automatic = None;
        let mut last = None;
        let mut target = None;
        for t in 1..=400 {
            let press = automatic.is_none() && t % 24 == 1;
            let previous = g.players[&1].ammo;
            input(&mut g, t, press, false);
            g.step();
            let p = &g.players[&1];
            paid += previous - p.ammo;
            let spawned: Vec<_> = g.bullets.iter().filter(|b| b.flight.start == t).collect();
            rounds += spawned.iter().filter(|b| b.kind == "bullet").count();
            shards += spawned.iter().filter(|b| b.kind == "shard").count();
            for b in spawned
                .iter()
                .filter(|b| b.kind == "bullet" && b.flight.power == 2.)
            {
                assert!(last.is_none(), "multiple last paid rounds");
                last = Some(b.id);
                target = Some([
                    b.x + 30. * b.vx / b.vx.hypot(b.vy),
                    b.y + 30. * b.vy / b.vx.hypot(b.vy),
                ]);
            }
            if p.reload > 0 && automatic.is_none() {
                assert_eq!(p.ammo, 0);
                assert_eq!(p.reload, 96);
                automatic = Some(t);
                let point = target.expect("last paid bullet");
                g.spawn("reptiloid", point).unwrap();
                g.scenario.as_mut().unwrap().stationary = true;
                let e = &mut g.enemies[0];
                e.hp = 10000.;
                e.max_hp = 10000.;
                e.motion.armor = Some(0.);
            }
            if automatic.is_some_and(|at| t >= at + 16) {
                break;
            }
        }
        let auto = automatic.unwrap();
        assert_eq!(paid, 40);
        assert_eq!(rounds, if free { 166 } else { 54 });
        assert_eq!(shards, 4);
        let last = last.unwrap();
        let hits: Vec<_> = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .filter(|r| r["kind"] == "impact" && r["executor"] == last)
            .collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["hp"], 20.);
        g.enemies.clear();
        while g.tick < auto + 96 {
            let t = g.tick + 1;
            // Repeated manual reload inputs during the automatic reload
            // cannot generate a second reload volley.
            input(&mut g, t, false, true);
            g.step();
            assert!(
                !g.bullets
                    .iter()
                    .any(|b| b.kind == "shard" && b.flight.start == t)
            );
        }
        assert_eq!(g.players[&1].ammo, 40);
        let fire = g.tick + 1;
        input(&mut g, fire, true, false);
        g.step();
        for t in fire + 1..=fire + 16 {
            input(&mut g, t, false, false);
            g.step();
        }
        assert_eq!(g.players[&1].ammo, if free { 37 } else { 31 });
        let manual = g.tick + 1;
        input(&mut g, manual, false, true);
        g.step();
        assert_eq!(g.players[&1].reload, 96);
        assert_eq!(
            g.bullets
                .iter()
                .filter(|b| b.kind == "shard" && b.flight.start == manual)
                .count(),
            4
        );
        while g.tick < manual + 96 {
            let t = g.tick + 1;
            input(&mut g, t, false, true);
            g.step();
            assert!(
                !g.bullets
                    .iter()
                    .any(|b| b.kind == "shard" && b.flight.start == t)
            );
        }
        assert_eq!(g.players[&1].ammo, 40);
        report.push(json!({
            "free_repeats":free,"paid_rounds":paid,"total_rounds":rounds,
            "last_bullet_damage":20,"automatic_reload":auto,"manual_reload":manual,
            "shards_per_reload":4,"magazine_final":40
        }));
    }
    evidence("spammer-full-magazine-synergy.json", json!(report));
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

#[test]
fn blast_and_hit_fragments_use_real_impact_and_one_offense_multiplier() {
    fn scene(cards: &[(u32, u32)], attack_bonus: bool) -> Value {
        let mut g = lab_gun(true);
        for &(id, level) in cards {
            grant(&mut g, id, level);
        }
        if attack_bonus {
            g.lab_level(1, 1, "common.wave.021", 1, false).unwrap();
        }
        for y in [2103., 2220.] {
            g.spawn("reptiloid", [1880., y]).unwrap();
        }
        for e in &mut g.enemies {
            e.hp = 1000.;
            e.max_hp = 1000.;
            e.motion.armor = Some(0.);
        }
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.enemies[0].hp == 1000. {
            g.step();
            assert!(g.tick < 18);
        }
        let hp = g.enemies.iter().map(|e| 1000. - e.hp).collect::<Vec<_>>();
        let count = g.bullets.iter().filter(|b| b.kind == "shard").count();
        assert!(
            g.bullets
                .iter()
                .filter(|b| b.kind == "shard")
                .all(|b| b.ignore == Some(g.enemies[0].id) && b.flight.start == g.tick)
        );
        let blast = g
            .journal
            .events
            .iter()
            .filter(|e| e.kind == "blast")
            .count();
        json!({"hit_tick":g.tick,"primary_near_and_far_hp_lost":hp,"shards":count,"blasts":blast})
    }
    let control = scene(&[], false);
    assert_eq!(
        control["primary_near_and_far_hp_lost"],
        json!([10., 0., 0.])
    );
    let blast = scene(&[(27, 1)], false);
    assert_eq!(blast["primary_near_and_far_hp_lost"], json!([16., 6., 0.]));
    assert_eq!(blast["blasts"], 1);
    let amplified = scene(&[(27, 1)], true);
    assert_eq!(
        amplified["primary_near_and_far_hp_lost"],
        json!([48., 18., 0.])
    );
    let chip = scene(&[(28, 1)], false);
    let chips = scene(&[(28, 3)], false);
    assert_eq!(chip["shards"], 2);
    assert_eq!(chips["shards"], 6);
    assert_eq!(chips["blasts"], 0);
    let explosive = scene(&[(27, 1), (31, 1)], false);
    assert_eq!(explosive["shards"], 4);
    let combined = scene(&[(27, 1), (28, 1), (31, 1)], false);
    assert_eq!(combined["shards"], 6);
    evidence(
        "spammer-blast-and-shards.json",
        json!({
            "control":control,"blast":blast,"amplified_by_3":amplified,"impact_shard_level_1":chip,
            "impact_shard_level_3":chips,"explosive_shards":explosive,"combined":combined
        }),
    );
}

#[test]
fn terminal_fragments_happen_once_after_the_actual_path_including_a_return() {
    let mut cases = Vec::new();
    for (level, returning, terminal) in [
        (0, false, 98),
        (1, false, 98),
        (3, false, 98),
        (1, true, 195),
    ] {
        let mut g = lab_gun(false);
        if level > 0 {
            grant(&mut g, 29, level);
        }
        if returning {
            grant(&mut g, 8, 1);
        }
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        let id = g.bullets[0].id;
        while g.tick < terminal {
            g.step();
            if returning && g.tick == 98 {
                let b = &g.bullets[0];
                assert_eq!(b.id, id);
                assert!(b.vx < -750. && b.flight.returned);
                assert_eq!(b.expires, terminal);
            }
            if g.tick < terminal {
                assert_eq!(g.bullets.len(), 1);
            }
        }
        assert_eq!(g.bullets.len() as u32, 2 * level);
        assert!(
            g.bullets
                .iter()
                .all(|b| b.kind == "shard" && b.flight.start == terminal)
        );
        while g.tick < terminal + 33 {
            g.step();
        }
        assert!(g.bullets.is_empty());
        cases.push(json!({"level":level,"returns_once":returning,"end_tick":terminal,"actual_shards":2*level}));
    }
    evidence("spammer-end-path-and-return.json", json!(cases));
}

#[test]
fn incendiary_and_napalm_pulse_without_chaining_or_double_amplification() {
    let mut rows = Vec::new();
    for (napalm, boosted, expected) in [
        (false, false, [25., 0.]),
        (false, true, [75., 0.]),
        (true, false, [31., 21.]),
        (true, true, [93., 63.]),
    ] {
        let mut g = lab_gun(true);
        if napalm {
            grant(&mut g, 27, 1);
            grant(&mut g, 32, 1);
        } else {
            grant(&mut g, 30, 1);
        }
        if boosted {
            g.lab_level(1, 1, "common.wave.021", 1, false).unwrap();
        }
        g.spawn("reptiloid", [1880., 2103.]).unwrap();
        g.enemies[1].hp = 1000.;
        g.enemies[1].max_hp = 1000.;
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        let mut flames_peak = 0;
        while g.tick < 220 {
            g.step();
            flames_peak = flames_peak.max(g.field.flames.len());
        }
        let actual = [1000. - g.enemies[0].hp, 1000. - g.enemies[1].hp];
        assert_eq!(actual, expected, "napalm {napalm}, bonus {boosted}");
        assert_eq!(flames_peak, usize::from(napalm));
        assert!(g.field.flames.is_empty());
        rows.push(json!({"napalm":napalm,"damage_triple":boosted,
                         "primary_and_near_hp_lost":actual,"max_flames":flames_peak}));
    }
    evidence("spammer-incendiary-and-napalm.json", json!(rows));
}

#[test]
fn actual_shard_hit_applies_the_owner_bonus_only_once() {
    let mut cases = Vec::new();
    for enhanced in [false, true] {
        let mut g = lab_gun(true);
        grant(&mut g, 28, 1);
        if enhanced {
            g.lab_level(1, 1, "common.wave.021", 1, false).unwrap();
        }
        g.spawn("reptiloid", [1950., 2050.]).unwrap();
        g.enemies[1].hp = 1000.;
        g.enemies[1].max_hp = 1000.;
        let id = g.enemies[1].id;
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 33 {
            g.step();
        }
        let actual = [1000. - g.enemies[0].hp, 1000. - g.enemies[1].hp];
        assert_eq!(actual, if enhanced { [30., 15.] } else { [10., 5.] });
        let hit: Vec<_> = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "impact" && e["target"] == id)
            .collect();
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0]["attack"], "shard");
        cases.push(
            json!({"damage_triple":enhanced,"parent_and_secondary_loss":actual,"shard":hit[0]}),
        );
    }
    evidence("spammer-shard-damage.json", json!(cases));
}

#[test]
fn real_dash_leaves_one_overlapping_flame_damage_tick_not_one_per_patch() {
    let mut rows = Vec::new();
    for (level, expected) in [(0, 0.), (1, 1.5625), (5, 2.8125)] {
        let mut g = lab_gun(true);
        if level > 0 {
            grant(&mut g, 24, level);
        }
        let cmd = json!({"op":"input","seq":1,"dx":0,"dy":0,"angle":0,"fire":false,
                        "reload":false,"shift":true});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        while g.tick < 15 {
            g.step();
        }
        assert_eq!(g.enemies[0].hp, 1000.);
        let count = g.field.flames.iter().filter(|f| f.owner == 1).count();
        assert_eq!(count > 1, level > 0);
        let x = g.players[&1].x;
        assert!(x > 2000.);
        g.step();
        let loss = 1000. - g.enemies[0].hp;
        assert!((loss - expected).abs() < 0.001);
        rows.push(
            json!({"level":level,"dash_final_x":x,"patches":count,"first_damage_tick":16,
                         "actual_first_flame_damage":loss}),
        );
    }
    evidence("spammer-dash-trail.json", json!(rows));
}

fn sweep(g: &mut Game, seq: u32) {
    let cmd = json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":0,"fire":false,
                  "reload":false,"secondary":true});
    g.command(1, g.session, serde_json::from_value(cmd).unwrap())
        .unwrap();
    g.step();
}

fn boss_perk(g: &mut Game, id: u32) {
    g.lab_level(1, 1, &format!("spammer.boss.{id:03}"), 1, false)
        .unwrap();
}

fn hostile_at(g: &mut Game, x: f32, y: f32, vx: f32) -> u32 {
    g.next += 1;
    g.bullets.push(Bullet {
        flight: Default::default(),
        ignore: None,
        owner: 9001,
        id: g.next,
        kind: "hostile",
        r: 3.,
        x,
        y,
        vx,
        vy: 0.,
        expires: 200,
    });
    g.next
}

#[test]
fn cross_sweep_processes_every_target_and_projectile_at_most_once_per_cast() {
    let mut cases = Vec::new();
    for convert in [false, true] {
        let mut g = lab_gun(true);
        boss_perk(&mut g, 8);
        if convert {
            boss_perk(&mut g, 9);
        }
        grant(&mut g, 34, 2);
        g.players.get_mut(&1).unwrap().ammo = 10;
        // The sectors intersect at their common origin through the actual radius.
        (g.enemies[0].x, g.enemies[0].y) = (1787., 2063.);
        g.spawn("reptiloid", [1960., 2050.]).unwrap();
        g.enemies[1].hp = 1000.;
        let id = hostile_at(&mut g, 1804., 2054., -64.);
        sweep(&mut g, 1);
        assert_eq!(g.sweeps.len(), 4);
        assert_eq!(g.players[&1].ammo, 12);
        let loss = [1000. - g.enemies[0].hp, 1000. - g.enemies[1].hp];
        assert_eq!(
            loss,
            [40., 40.],
            "overlapping sectors must not repeat damage"
        );
        let shot = g.bullets.iter().find(|b| b.id == id);
        if convert {
            let b = shot.unwrap();
            assert_eq!(
                (b.owner, b.kind, b.vx, b.flight.changed),
                (1, "bullet", 64., 1)
            );
        } else {
            assert!(shot.is_none());
        }
        cases.push(
            json!({"converted":convert,"four_directions":4,"overlap_and_single_loss":loss,
                          "ammo_refunded_once":2,"same_projectile_id":convert}),
        );
    }
    evidence("spammer-cross-sweep.json", json!(cases));
}

#[test]
fn wide_and_repeat_sweeps_catch_new_targets_at_the_shown_times() {
    let mut widths = Vec::new();
    for level in [0, 1, 2] {
        let mut g = lab_gun(false);
        if level > 0 {
            grant(&mut g, 33, level);
        }
        let ids = [
            hostile_at(&mut g, 1900., 2050., 0.),
            hostile_at(&mut g, 2110., 2050., 0.),
            hostile_at(&mut g, 2080., 2150., 0.),
            hostile_at(&mut g, 2170., 2050., 0.),
        ];
        sweep(&mut g, 1);
        let alive = ids.map(|id| g.bullets.iter().any(|b| b.id == id));
        assert_eq!(
            alive,
            match level {
                0 => [false, true, true, true],
                1 => [false, false, false, true],
                _ => [false, false, false, false],
            }
        );
        let s = &g.snapshot()["sweeps"][0];
        let f = 1. + 0.25 * level as f32;
        assert_eq!(s["length"], json!(250. * f));
        assert_eq!(s["half_width"], json!(100. * f));
        widths.push(json!({"level":level,"length":s["length"],"half_width":s["half_width"],"projectile_alive":alive}));
    }
    let mut repeat = Vec::new();
    for enabled in [false, true] {
        let mut g = lab_gun(true);
        if enabled {
            grant(&mut g, 35, 1);
        }
        sweep(&mut g, 1);
        assert_eq!(g.enemies[0].hp, 960.);
        let id = hostile_at(&mut g, 1900., 2070., 0.);
        while g.tick < 17 {
            g.step();
            if g.tick < 17 {
                assert!(g.bullets.iter().any(|b| b.id == id));
                assert_eq!(g.enemies[0].hp, 960.);
            }
        }
        assert_eq!(g.bullets.iter().any(|b| b.id == id), !enabled);
        let loss = 1000. - g.enemies[0].hp;
        assert_eq!(loss, if enabled { 80. } else { 40. });
        repeat.push(
            json!({"enabled":enabled,"first_tick":1,"second_if_enabled":17,
                           "new_projectile_caught":enabled,"total_damage":loss}),
        );
    }
    evidence(
        "spammer-wide-and-repeat-sweep.json",
        json!({"width":widths,"repeat":repeat}),
    );
}

#[test]
fn beta_ability_geometry_uses_real_casts_and_special_agent_snapshot() {
    let mut g = lab_gun(true);
    let mut welcome = g.welcome(1);
    welcome["card"] = json!({"id":"beta-visual-abilities","name":"Проверка геометрии",
        "effect":"Сектор, широкая компиляция и отдельный суперагент",
        "before":"до","after":"после","rarity":"U"});
    let mut frames = vec![welcome];
    // The enemy and projectile in the old rectangular corner must survive;
    // a point in the true wedge and a point on the curved rim must not.
    let inside = g.enemies[0].id;
    let outside = spawn_named(&mut g, "reptiloid", [1870., 2140.]);
    let e = g.enemies.iter_mut().find(|e| e.id == outside).unwrap();
    e.hp = 1000.;
    e.max_hp = 1000.;
    e.motion.armor = Some(0.);
    let ids = [
        hostile_at(&mut g, 1950., 2110., 0.),
        hostile_at(&mut g, 2050., 2050., 0.),
        hostile_at(&mut g, 1820., 2100., 0.),
        hostile_at(&mut g, 2040., 2140., 0.),
        hostile_at(&mut g, 1750., 2050., 0.),
    ];
    sweep(&mut g, 1);
    assert_eq!(
        ids.map(|id| g.bullets.iter().any(|b| b.id == id)),
        [false, false, true, true, true]
    );
    let hp = |id| g.enemies.iter().find(|e| e.id == id).unwrap().hp;
    assert_eq!((hp(inside), hp(outside)), (960., 1000.));
    let mut snap = g.snapshot();
    snap["replay_label"] = json!("sweep-sector");
    frames.push(snap);

    let mut g = lab_gun(false);
    let p = g.players.get_mut(&1).unwrap();
    p.class = Some(4);
    p.spawn([1800., 2050.]);
    g.lab_level(1, 1, "compiler.wave.038", 1, false).unwrap();
    let target = spawn_named(&mut g, "reptiloid", [1950., 2080.]);
    let e = g.enemies.iter_mut().find(|e| e.id == target).unwrap();
    e.hp = 1000.;
    e.max_hp = 1000.;
    e.motion.armor = Some(0.);
    assert!(e.r < 22.);
    let p = g.players.get_mut(&1).unwrap();
    p.fire = true;
    g.tick = 1;
    g.specialists();
    assert!(
        g.field
            .lines
            .iter()
            .any(|l| l.kind == "beam" && l.width == 16.)
    );
    assert_eq!(g.enemies[0].hp, 1000.);
    let mut snap = g.snapshot();
    snap["replay_label"] = json!("compiler-primary");
    frames.push(snap);
    g.field.lines.clear();
    g.players.get_mut(&1).unwrap().secondary = true;
    // Wait until the next actual damage tick rather than permitting an
    // extra hit on the same primary cooldown.
    g.tick = g.players[&1].shot;
    g.abilities();
    g.specialists();
    assert!(
        g.field
            .lines
            .iter()
            .any(|l| l.kind == "overdrive" && l.width == 58.)
    );
    assert_eq!(g.enemies[0].hp, 950.);
    let mut snap = g.snapshot();
    snap["replay_label"] = json!("compiler-overdrive");
    frames.push(snap);

    let mut g = lab_gun(false);
    let p = g.players.get_mut(&1).unwrap();
    p.class = Some(3);
    p.spawn([1800., 2050.]);
    g.lab_level(1, 1, "orchestrator.boss.010", 1, false)
        .unwrap();
    let p = g.players.get_mut(&1).unwrap();
    p.control.cursor = 100.;
    p.control.press = true;
    g.tick = 1;
    g.specialists();
    let mut snap = g.snapshot();
    let units = snap["field"]["units"].as_array().unwrap();
    assert_eq!(units.len(), 2);
    assert!(
        units
            .iter()
            .any(|u| { u["agent_kind"].as_u64() == Some(1) && u["max_hp"].as_f64() == Some(300.) })
    );
    assert!(
        units
            .iter()
            .any(|u| { u.get("agent_kind").is_none() && u["max_hp"].as_f64() == Some(100.) })
    );
    snap["replay_label"] = json!("orchestrator-special-agent");
    frames.push(snap);
    evidence("beta-visual-abilities-replay.json", json!(frames));
}

#[test]
fn fading_sweep_stays_visible_but_never_turns_into_a_continuous_attack() {
    let mut g = lab_gun(true);
    sweep(&mut g, 1);
    let visual = &g.snapshot()["sweeps"][0];
    assert_eq!(
        (visual["start"].as_u64(), visual["end"].as_u64()),
        (Some(1), Some(28))
    );
    assert_eq!(g.enemies[0].hp, 960.);
    let projectile = hostile_at(&mut g, 1950., 2050., 0.);
    // The target and shot remain in range throughout the visible fade.
    for t in 2..28 {
        g.tick = t;
        g.abilities();
        assert_eq!(g.sweeps.len(), 1);
        assert_eq!(g.enemies[0].hp, 960.);
        assert!(g.bullets.iter().any(|b| b.id == projectile));
    }
    g.tick = 28;
    g.abilities();
    assert!(g.sweeps.is_empty());
    assert_eq!(g.enemies[0].hp, 960.);
    assert!(g.bullets.iter().any(|b| b.id == projectile));
}

#[test]
fn converted_hostile_projectile_applies_compatible_penetration_and_fragments() {
    let mut cases = Vec::new();
    for modified in [false, true] {
        let mut g = lab_gun(true);
        boss_perk(&mut g, 9);
        if modified {
            grant(&mut g, 20, 5);
            grant(&mut g, 28, 1);
        }
        let target = g.enemies[0].id;
        g.enemies[0].x = 1970.;
        g.enemies[0].motion.armor = Some(100.);
        let bolt = hostile_at(&mut g, 1910., 2050., -320.);
        sweep(&mut g, 1);
        assert_eq!(1000. - g.enemies[0].hp, 20.);
        let projectile = g.bullets.iter().find(|p| p.id == bolt).unwrap();
        assert_eq!(
            (
                projectile.owner,
                projectile.kind,
                projectile.vx,
                projectile.r
            ),
            (1, "bullet", 320., 3.)
        );
        while g.tick < 16 && 1000. - g.enemies[0].hp == 20. {
            g.step();
        }
        let expected = if modified { 26.25 } else { 25. };
        assert_eq!(1000. - g.enemies[0].hp, expected);
        let hit = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .find(|e| e["executor"] == bolt && e["target"] == target && e["attack"] == "bullet")
            .unwrap();
        let armor = hit["armor"].as_f64().unwrap();
        assert!((armor - if modified { 60. } else { 100. }).abs() < 0.0001);
        let shards = g.bullets.iter().filter(|p| p.kind == "shard").count();
        assert_eq!(shards, if modified { 2 } else { 0 });
        cases.push(json!({"compatible_cards":modified,"same_id":bolt,"hit":hit,"shards":shards}));
    }
    evidence("spammer-reversed-bullet.json", json!(cases));
}

#[test]
fn actual_piercing_and_redirected_bullets_hit_distinct_targets() {
    fn scene(pierce: u32, redirect: bool) -> Value {
        let mut g = lab_gun(true);
        if pierce > 0 {
            grant(&mut g, 15, pierce);
        }
        if redirect {
            grant(&mut g, 17, 1);
        }
        let near = if redirect {
            [1940., 2110.]
        } else {
            [1950., 2050.]
        };
        g.spawn("reptiloid", near).unwrap();
        g.spawn("reptiloid", [2020., 2050.]).unwrap();
        for e in &mut g.enemies {
            e.hp = 1000.;
            e.motion.armor = Some(0.);
        }
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 35 {
            g.step();
        }
        let losses = g.enemies.iter().map(|e| 1000. - e.hp).collect::<Vec<_>>();
        let target_ids: Vec<_> = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "impact" && e["attack"] == "bullet")
            .map(|e| e["target"].clone())
            .collect();
        assert_eq!(
            target_ids
                .iter()
                .map(Value::to_string)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            target_ids.len()
        );
        json!({"lost":losses,"target_ids":target_ids})
    }
    let control = scene(0, false);
    let first = scene(1, false);
    let second = scene(2, false);
    let redirect = scene(0, true);
    assert_eq!(control["lost"], json!([10., 0., 0.]));
    assert_eq!(first["lost"], json!([10., 10., 0.]));
    assert_eq!(second["lost"], json!([10., 10., 10.]));
    assert_eq!(redirect["lost"], json!([10., 10., 0.]));
    evidence(
        "spammer-pierce-and-redirect.json",
        json!({
            "control":control,"pierce1":first,"pierce2":second,"lateral_redirect1":redirect
        }),
    );
}

#[test]
fn real_ricochets_obey_each_wall_and_stop_at_the_owned_limit() {
    let mut cases = Vec::new();
    for level in [0, 1, 2] {
        let mut g = lab_gun(false);
        if level > 0 {
            grant(&mut g, 16, level);
        }
        let c = g.map.cell;
        for x in [1740., 1860.] {
            g.map.rects.push([x / c, 1980. / c, 16. / c, 140. / c]);
        }
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        let id = g.bullets[0].id;
        let mut bounces = Vec::new();
        while g.tick < 40 && !g.bullets.is_empty() {
            g.step();
            if let Some(b) = g.bullets.first() {
                assert_eq!(b.id, id);
                if b.flight.bounce as usize > bounces.len() {
                    let i = b.flight.bounce;
                    let want = if i % 2 == 1 { -760. } else { 760. };
                    assert_eq!(b.vx, want);
                    bounces.push([g.tick as f32, b.x, b.vx]);
                }
            }
        }
        assert!(g.bullets.is_empty());
        assert_eq!(bounces.len(), level as usize);
        cases.push(json!({"level":level,"bounce_tick_x_vx":bounces,"closed_at":g.tick}));
    }
    evidence("spammer-ricochets.json", json!(cases));
}

#[test]
fn real_round_impact_uses_the_shield_and_armour_cards_on_their_own_layers() {
    let mut cases = Vec::new();
    for (card, level, armor, shield, expected_hp, expected_shield) in [
        (18, 1, 0., 0., 10., 0.),
        (18, 5, 0., 0., 10., 0.),
        (19, 0, 0., 100., 0., 10.),
        (19, 1, 0., 100., 0., 12.),
        (19, 5, 0., 100., 0., 20.),
        (19, 5, 0., 0., 10., 0.),
        (20, 0, 100., 0., 5., 0.),
        (20, 1, 100., 0., 5.208333, 0.),
        (20, 5, 100., 0., 6.25, 0.),
    ] {
        let mut g = lab_gun(true);
        if level > 0 {
            grant(&mut g, card, level);
        }
        g.enemies[0].motion.armor = Some(armor);
        g.enemies[0].protection.shield = shield;
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 20 {
            g.step();
        }
        let e = &g.enemies[0];
        let (lost, blocked, distance) = (1000. - e.hp, shield - e.protection.shield, e.x - 1880.);
        assert!((lost - expected_hp).abs() < 0.001);
        assert!((blocked - expected_shield).abs() < 0.001);
        let expected = if card == 18 {
            12. * (1. + 0.2 * level as f32)
        } else {
            0.
        };
        assert!((distance - expected).abs() < 0.001);
        cases.push(
            json!({"id":card,"level":level,"body_loss":lost,"shield_loss":blocked,
                          "target_displacement":distance}),
        );
    }
    evidence("spammer-layered-rounds.json", json!(cases));
}

#[test]
fn actual_hits_apply_stun_chance_and_slow_for_the_right_lifetime() {
    fn first_hit(g: &mut Game) {
        input(g, 1, true, false);
        g.step();
        input(g, 2, false, false);
        while g.enemies[0].hp == 1000. {
            g.step();
            assert!(g.tick < 18);
        }
    }
    let mut stuns = Vec::new();
    for level in [0, 1, 5] {
        let mut stunned = 0;
        let mut restoration = None;
        for seed in 0..48 {
            let mut g = lab_gun(true);
            if level > 0 {
                grant(&mut g, 21, level);
            }
            g.rng = StdRng::seed_from_u64(seed);
            let mut rng = StdRng::seed_from_u64(seed);
            let expected = rand::Rng::random_range(&mut rng, 0..100) < level * 10;
            first_hit(&mut g);
            let until = g.enemies[0].status.stun;
            assert_eq!(until > g.tick, expected);
            if expected {
                stunned += 1;
                assert_eq!(until - g.tick, HZ / 3);
                if restoration.is_none() {
                    g.scenario.as_mut().unwrap().stationary = false;
                    let x = g.enemies[0].x;
                    g.tick = until - 2;
                    g.step();
                    assert_eq!(g.enemies[0].x, x);
                    g.step();
                    assert!(g.enemies[0].x < x);
                    restoration = Some(
                        json!({"seed":seed,"resumed_tick":g.tick,"first_stride":x-g.enemies[0].x}),
                    );
                }
            }
        }
        assert_eq!(restoration.is_some(), level > 0);
        stuns.push(json!({"level":level,"trials":48,"actual_stuns":stunned,
                          "duration_when_stunned":HZ/3,"resumption":restoration}));
    }
    let mut slows = Vec::new();
    for level in [0, 1, 5] {
        let mut g = lab_gun(true);
        if level > 0 {
            grant(&mut g, 22, level);
        }
        first_hit(&mut g);
        let hit = g.tick;
        let until = g.enemies[0].status.slow_until;
        assert_eq!(until, if level == 0 { 0 } else { hit + 2 * HZ });
        let speed = g.enemies[0].speed / HZ as f32;
        g.scenario.as_mut().unwrap().stationary = false;
        let x = g.enemies[0].x;
        g.step();
        let stride = x - g.enemies[0].x;
        assert!((stride - speed * (1. - 0.08 * level as f32)).abs() < 0.001);
        let last = g.enemies[0].x;
        g.tick = hit + 2 * HZ - 1;
        g.step();
        let normal = last - g.enemies[0].x;
        assert!((normal - speed).abs() < 0.001);
        slows.push(json!({"level":level,"hit_tick":hit,"active_until":until,
                          "active_stride":stride,"restored_stride":normal}));
    }
    evidence(
        "spammer-stun-and-slow.json",
        json!({"stun":stuns,"slow":slows}),
    );
}

#[test]
fn legendary_explosion_and_penetration_scale_the_real_follow_up_hits() {
    fn mega(enabled: bool) -> [f32; 2] {
        let mut g = lab_gun(true);
        if enabled {
            boss_perk(&mut g, 5);
        } else {
            grant(&mut g, 27, 1);
        }
        g.spawn("reptiloid", [1880., 2147.]).unwrap();
        g.enemies[1].hp = 1000.;
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 16 {
            g.step();
        }
        [1000. - g.enemies[0].hp, 1000. - g.enemies[1].hp]
    }
    let small = mega(false);
    let large = mega(true);
    assert_eq!(small, [16., 0.]);
    assert_eq!(large, [17.5, 7.5]);
    let mut pierce = Vec::new();
    for enhanced in [false, true] {
        let mut g = lab_gun(true);
        if enhanced {
            boss_perk(&mut g, 6);
        }
        grant(&mut g, 15, 2);
        for x in [1950., 2020.] {
            g.spawn("reptiloid", [x, 2050.]).unwrap();
        }
        for e in &mut g.enemies {
            e.hp = 1000.;
        }
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 30 {
            g.step();
        }
        let losses = g.enemies.iter().map(|e| 1000. - e.hp).collect::<Vec<_>>();
        assert_eq!(
            losses,
            if enhanced {
                vec![10., 12.5, 15.]
            } else {
                vec![10., 10., 10.]
            }
        );
        pierce.push(json!({"legendary":enhanced,"three_body_losses":losses}));
    }
    evidence(
        "spammer-legendary-blast-pierce.json",
        json!({
            "ordinary_blast":small,"legendary_blast":large,"piercing":pierce
        }),
    );
}

#[test]
fn legendary_ricochet_increases_speed_and_damage_after_a_real_wall_contact() {
    let mut cases = Vec::new();
    for legendary in [false, true] {
        let mut g = lab_gun(true);
        if legendary {
            boss_perk(&mut g, 7);
        } else {
            grant(&mut g, 16, 1);
        }
        let c = g.map.cell;
        g.map.rects.push([1860. / c, 1980. / c, 16. / c, 140. / c]);
        g.enemies[0].x = 1710.;
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 5 {
            g.step();
        }
        let shot = &g.bullets[0];
        assert_eq!(shot.flight.bounce, 1);
        let speed = shot.vx.abs();
        assert!((speed - if legendary { 874. } else { 760. }).abs() < 0.001);
        while g.tick < 27 {
            g.step();
        }
        let damage = 1000. - g.enemies[0].hp;
        assert!((damage - if legendary { 11.5 } else { 10. }).abs() < 0.001);
        cases.push(json!({"legendary":legendary,"bounce":5,"post_bounce_speed":speed,"damage_on_contact":damage}));
    }
    evidence("spammer-legendary-ricochet.json", json!(cases));
}

#[test]
fn legendary_damage_tracks_prior_teachers_and_the_remaining_magazine() {
    let mut previous = Vec::new();
    for (waves, bosses, expected_damage, expected_next) in
        [(0, 0, 10., 9), (4, 1, 11., 8), (36, 9, 19., 5)]
    {
        let mut g = lab_gun(true);
        g.players.get_mut(&1).unwrap().stats.completed = waves;
        boss_perk(&mut g, 14);
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 15 {
            g.step();
        }
        let loss = 1000. - g.enemies[0].hp;
        assert!((loss - expected_damage).abs() < 0.001);
        let mut path = lab_gun(false);
        path.players.get_mut(&1).unwrap().stats.completed = waves;
        boss_perk(&mut path, 14);
        let cmd = json!({"op":"input","seq":1,"dx":1,"dy":0,"angle":0,"fire":true,"reload":false});
        path.command(1, path.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        path.step();
        let stride = path.players[&1].x - 1800.;
        let nominal = 0.03 * bosses as f32;
        let want = 3.75 * (1. + 2. * nominal / (2. + nominal));
        assert!((stride - want).abs() < 0.001);
        while path.tick < 13 {
            path.step();
        }
        assert_eq!(path.bullets[1].flight.start, expected_next);
        previous.push(json!({"waves":waves,"exams":bosses,"damage":loss,"next_shot_tick":expected_next,"walked":stride}));
    }
    let mut dwindling = Vec::new();
    for (stock, expected) in [(40, 10.25), (20, 15.25), (1, 20.)] {
        let mut g = lab_gun(true);
        g.players.get_mut(&1).unwrap().ammo = stock;
        boss_perk(&mut g, 15);
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 16 {
            g.step();
        }
        let loss = 1000. - g.enemies[0].hp;
        assert!((loss - expected).abs() < 0.001);
        dwindling.push(json!({"stock_before":stock,"real_body_loss":loss}));
    }
    evidence(
        "spammer-experience-and-dwindling-stock.json",
        json!({"past_teachers":previous,"last_queue":dwindling}),
    );
}

#[test]
fn legendary_domino_has_two_nonzero_generations_and_no_third() {
    let mut g = lab_gun(true);
    boss_perk(&mut g, 3);
    for x in [1950., 2020.] {
        g.spawn("reptiloid", [x, 2050.]).unwrap();
    }
    for e in &mut g.enemies {
        e.hp = 1000.;
    }
    input(&mut g, 1, true, false);
    g.step();
    input(&mut g, 2, false, false);
    let mut generated = std::collections::BTreeMap::new();
    while g.tick < 215 {
        g.step();
        for b in &g.bullets {
            if b.flight.generation > 0 {
                generated
                    .entry(b.id)
                    .or_insert((b.flight.generation, b.flight.power));
            }
        }
    }
    let losses = g.enemies.iter().map(|e| 1000. - e.hp).collect::<Vec<_>>();
    assert_eq!(losses, [10., 6., 2.]);
    assert_eq!(generated.len(), 6);
    for generation in [1, 2] {
        let shots: Vec<_> = generated
            .values()
            .filter(|(g, _)| *g == generation)
            .collect();
        assert_eq!(shots.len(), 3);
        assert!(
            shots
                .into_iter()
                .all(|(_, p)| (*p - (1. - 0.4 * generation as f32)).abs() < 0.0001)
        );
    }
    assert!(g.bullets.is_empty());
    evidence(
        "spammer-domino.json",
        json!({"actual_body_losses":losses,"generated_ranges":generated,
                                         "all_expired_without_third_generation":true}),
    );
}

#[test]
fn combined_domino_inheritance_explosion_and_fragments_remain_finite() {
    let mut g = lab_gun(true);
    boss_perk(&mut g, 1);
    boss_perk(&mut g, 3);
    grant(&mut g, 20, 5);
    grant(&mut g, 27, 1);
    for x in [1950., 2020.] {
        g.spawn("reptiloid", [x, 2050.]).unwrap();
    }
    for e in &mut g.enemies {
        e.hp = 1000.;
        e.max_hp = 1000.;
        e.motion.armor = Some(100.);
    }
    input(&mut g, 1, true, false);
    g.step();
    input(&mut g, 2, false, false);
    let mut bullets = std::collections::BTreeMap::new();
    let mut shards = std::collections::BTreeSet::new();
    let mut blasts = std::collections::BTreeSet::new();
    while g.tick < 215 {
        blasts.extend(
            g.journal
                .events
                .iter()
                .filter(|e| e.kind == "blast")
                .map(|e| e.id),
        );
        for b in &g.bullets {
            match b.kind {
                "bullet" => {
                    bullets.insert(b.id, b.flight.generation);
                }
                "shard" => {
                    shards.insert(b.id);
                }
                _ => panic!("unexpected projectile kind: {}", b.kind),
            }
        }
        g.step();
    }
    assert!(g.bullets.is_empty());
    assert_eq!(g.players[&1].ammo, 39);
    assert_eq!(bullets.len(), 7);
    assert_eq!(bullets.values().filter(|&&n| n == 1).count(), 3);
    assert_eq!(bullets.values().filter(|&&n| n == 2).count(), 3);
    assert_eq!(shards.len(), 6);
    let trace = g.journal.trace.as_ref().unwrap();
    let contacts: Vec<_> = trace
        .iter()
        .filter(|r| r["kind"] == "impact" && r["attack"] == "bullet")
        .collect();
    assert_eq!(contacts.len(), 3);
    for impact in contacts {
        let executor = impact["executor"].as_u64().unwrap() as u32;
        let want = [6.25, 3.75, 1.25][bullets[&executor] as usize];
        assert!((impact["hp"].as_f64().unwrap() - want).abs() < 0.001);
    }
    let fragments: Vec<_> = trace
        .iter()
        .filter(|r| r["kind"] == "impact" && r["attack"] == "shard")
        .collect();
    assert_eq!(fragments.len(), 4);
    for impact in fragments {
        assert!(shards.contains(&(impact["executor"].as_u64().unwrap() as u32)));
        assert!((impact["armor"].as_f64().unwrap() - 60.).abs() < 0.001);
        assert!((impact["hp"].as_f64().unwrap() - 3.125).abs() < 0.001);
    }
    assert_eq!(blasts.len(), 7);
    assert!(g.enemies.iter().all(|e| e.hp < 1000.));
}

#[test]
fn legendary_shards_inherit_bullet_penetration_without_spawning_more_shards() {
    let mut cases = Vec::new();
    for inherited in [false, true] {
        let mut g = lab_gun(true);
        if inherited {
            boss_perk(&mut g, 1);
        } else {
            grant(&mut g, 28, 1);
        }
        grant(&mut g, 20, 5);
        g.spawn("reptiloid", [1950., 2050.]).unwrap();
        g.enemies[1].hp = 1000.;
        g.enemies[1].motion.armor = Some(100.);
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        let mut created = std::collections::BTreeSet::new();
        while g.tick < 55 {
            g.step();
            for b in &g.bullets {
                if b.kind == "shard" {
                    created.insert(b.id);
                }
            }
        }
        let hurt = 1000. - g.enemies[1].hp;
        let expected = if inherited { 3.125 } else { 2.5 };
        assert!((hurt - expected).abs() < 0.001);
        assert_eq!(created.len(), 2);
        assert!(g.bullets.is_empty());
        cases.push(json!({"legendary":inherited,"body_loss":hurt,"total_shards":created.len()}));
    }
    evidence("spammer-legendary-inherited-shards.json", json!(cases));
}

#[test]
fn legendary_hits_refund_one_round_for_each_three_actual_contacts() {
    let mut cases = Vec::new();
    for enabled in [false, true] {
        let mut g = lab_gun(true);
        if enabled {
            boss_perk(&mut g, 2);
        }
        g.players.get_mut(&1).unwrap().ammo = 10;
        input(&mut g, 1, true, false);
        let mut seq = 2;
        let mut shot_count = 0;
        let mut samples = Vec::new();
        let mut hit_count = 0;
        let mut hp = 1000.;
        for _ in 0..48 {
            if g.tick == 41 {
                input(&mut g, seq, false, false);
                seq += 1;
            } else if g.tick > 0 && g.tick < 41 && g.tick % 10 == 0 {
                input(&mut g, seq, true, false);
                seq += 1;
            }
            g.step();
            shot_count += g
                .bullets
                .iter()
                .filter(|b| b.flight.start == g.tick)
                .count() as u32;
            let current = g.enemies[0].hp;
            if current < hp {
                hp = current;
                hit_count += 1;
                let refund = if enabled { hit_count / 3 } else { 0 };
                assert_eq!(g.players[&1].ammo, 10 - shot_count + refund);
                samples.push(json!({"hit":hit_count,"tick":g.tick,"ammo":g.players[&1].ammo,"refund_total":refund}));
            }
        }
        assert_eq!((shot_count, hit_count), (6, 6));
        assert_eq!(g.players[&1].ammo, if enabled { 6 } else { 4 });
        cases.push(json!({"legendary":enabled,"hits":samples}));
    }
    evidence("spammer-legendary-hit-ammo.json", json!(cases));
}

#[test]
fn legendary_sustained_fire_enters_its_cap_and_decays_without_firing() {
    let mut g = lab_gun(false);
    boss_perk(&mut g, 4);
    g.lab_level(1, 1, "spammer.shop.001", 30, false).unwrap();
    let max = g.players[&1].magazine();
    g.players.get_mut(&1).unwrap().ammo = max;
    let mut per_second = [0; 11];
    let mut seq = 1;
    for t in 1..=11 * HZ {
        if t % 12 == 1 {
            input(&mut g, seq, true, false);
            seq += 1;
        }
        g.step();
        per_second[((t - 1) / HZ) as usize] +=
            g.bullets.iter().filter(|b| b.flight.start == t).count() as u32;
    }
    assert_eq!(per_second[0], 8);
    assert_eq!(per_second[10], 28);
    assert!(per_second[8] > per_second[2]);
    assert_eq!(g.players[&1].spam.streak, 10 * HZ);
    let ammo = g.players[&1].ammo;
    input(&mut g, seq, false, false);
    for _ in 0..HZ {
        g.step();
    }
    assert_eq!(g.players[&1].ammo, ammo);
    assert_eq!(g.players[&1].spam.streak, 8 * HZ);
    seq += 1;
    let mut after = 0;
    for i in 0..HZ {
        if i % 12 == 0 {
            input(&mut g, seq, true, false);
            seq += 1;
        }
        g.step();
        after += g
            .bullets
            .iter()
            .filter(|b| b.flight.start == g.tick)
            .count();
    }
    assert!((23..=27).contains(&after), "{after} moving; {per_second:?}");
    evidence(
        "spammer-legendary-sustained.json",
        json!({
            "shots_by_second":per_second,"streak_ticks_after_one_second_idle":8*HZ,
            "rounds_after_resuming":after
        }),
    );
}

#[test]
fn legendary_burning_spreads_only_on_death_to_the_local_neighbour() {
    let mut rows = Vec::new();
    for enabled in [false, true] {
        let mut g = lab_gun(true);
        if enabled {
            boss_perk(&mut g, 10);
        } else {
            grant(&mut g, 30, 1);
        }
        g.enemies[0].hp = 5.;
        for y in [2150., 2250.] {
            g.spawn("reptiloid", [1880., y]).unwrap();
        }
        for e in g.enemies.iter_mut().skip(1) {
            e.hp = 1000.;
        }
        input(&mut g, 1, true, false);
        g.step();
        input(&mut g, 2, false, false);
        while g.tick < 215 {
            g.step();
        }
        assert_eq!(g.enemies.len(), 2);
        let losses = [1000. - g.enemies[0].hp, 1000. - g.enemies[1].hp];
        assert_eq!(losses, if enabled { [15., 0.] } else { [0., 0.] });
        rows.push(json!({"legendary":enabled,"near_and_far_losses":losses}));
    }
    evidence("spammer-legendary-fire-spread.json", json!(rows));
}

#[test]
fn legendary_free_repeat_fires_while_the_spent_magazine_reloads() {
    let mut success = 0;
    for seed in 0..48 {
        let mut g = lab_gun(false);
        boss_perk(&mut g, 11);
        g.players.get_mut(&1).unwrap().ammo = 1;
        g.rng = StdRng::seed_from_u64(seed);
        let mut rng = StdRng::seed_from_u64(seed);
        let bonus = rand::Rng::random_ratio(&mut rng, 1, 4);
        input(&mut g, 1, true, false);
        g.step();
        assert_eq!(g.players[&1].ammo, 0);
        input(&mut g, 2, false, false);
        while g.tick < 12 {
            g.step();
        }
        let shots = g.bullets.iter().map(|b| b.flight.start).collect::<Vec<_>>();
        assert_eq!(shots, if bonus { vec![1, 8] } else { vec![1] });
        assert_eq!(g.players[&1].ammo, 0);
        assert!(g.players[&1].reload > 0);
        success += u32::from(bonus);
    }
    assert!((3..=24).contains(&success));
    evidence(
        "spammer-legendary-free-queue.json",
        json!({"trials":48,"free_rounds":success,"free_due":8,
              "shot_count_by_rng_threshold_matches":true,"magazine_reload_stayed_active":true}),
    );
}

#[test]
fn legendary_empty_magazine_creates_exactly_one_circle_of_normal_bullets() {
    let mut rows = Vec::new();
    for enabled in [false, true] {
        let mut g = lab_gun(false);
        if enabled {
            boss_perk(&mut g, 12);
        }
        grant(&mut g, 9, 1);
        g.players.get_mut(&1).unwrap().ammo = 1;
        input(&mut g, 1, true, false);
        g.step();
        assert_eq!(g.bullets[0].flight.power, 2.);
        let expected = if enabled { 13 } else { 1 };
        assert_eq!(g.bullets.len(), expected);
        if enabled {
            for (i, b) in g.bullets.iter().skip(1).enumerate() {
                let angle = std::f32::consts::TAU * i as f32 / 12.;
                let length = b.vx.hypot(b.vy);
                assert!((b.vx / length - angle.cos()).abs() < 0.0001);
                assert!((b.vy / length - angle.sin()).abs() < 0.0001);
                assert_eq!((b.kind, b.flight.power), ("bullet", 1.));
            }
        }
        input(&mut g, 2, false, false);
        while g.tick < 40 {
            g.step();
        }
        assert_eq!(g.bullets.len(), expected);
        assert!(g.bullets.iter().all(|b| b.flight.start == 1));
        assert_eq!(g.players[&1].ammo, 0);
        rows.push(
            json!({"legendary":enabled,"paid_shots":1,"extra_normal_bullets":expected-1,
                         "all_created_at_tick":1,"same_bullet_count_after_40_ticks":true}),
        );
    }
    evidence("spammer-legendary-empty-mag.json", json!(rows));
}

#[test]
fn legendary_fire_convergence_crosses_the_cursor_then_continues() {
    let mut rows = Vec::new();
    for enabled in [false, true] {
        let mut g = lab_gun(false);
        if enabled {
            boss_perk(&mut g, 13);
        }
        grant(&mut g, 1, 2);
        let cmd = json!({"op":"input","seq":1,"dx":0,"dy":0,"angle":0,"cursor":200,
                       "fire":true,"reload":false});
        g.command(1, g.session, serde_json::from_value(cmd).unwrap())
            .unwrap();
        g.step();
        assert_eq!(g.bullets.len(), 3);
        let ys = g
            .bullets
            .iter()
            .map(|b| b.y + (2000. - b.x) * b.vy / b.vx)
            .collect::<Vec<_>>();
        if enabled {
            assert!(ys.iter().all(|y| (*y - 2050.).abs() < 0.001));
        } else {
            assert!(ys[0] < 2040. && ys[2] > 2060.);
        }
        let ids = g.bullets.iter().map(|b| b.id).collect::<Vec<_>>();
        input(&mut g, 2, false, false);
        while g.tick < 20 {
            g.step();
        }
        assert!(g.bullets.iter().all(|b| b.x > 2000.));
        assert_eq!(g.bullets.iter().map(|b| b.id).collect::<Vec<_>>(), ids);
        rows.push(json!({"legendary":enabled,"crossing_y_at_cursor_x":ys,
                           "same_three_ids_past_cursor":true}));
    }
    evidence("spammer-legendary-convergence.json", json!(rows));
}

#[test]
fn every_spammer_shop_card_changes_its_real_weapon_event() {
    // Independent values from the catalogue tables, grouped by the six effects.
    let values = [
        [10., 10., 30., 50.],
        [20., 35., 55., 85.],
        [15., 25., 40., 65.],
        [10., 20., 35., 55.],
        [8., 15., 25., 40.],
        [10., 20., 35., 60.],
    ];
    let mut report = std::collections::BTreeMap::new();
    for (group, grades) in values.iter().enumerate() {
        for (i, &grade) in grades.iter().enumerate() {
            let key = format!("spammer.shop.{:03}", group * 4 + i + 1);
            let mut rows = Vec::new();
            for level in [0, 1, 7, 1000] {
                let mut g = lab_gun(group == 5);
                if level > 0 {
                    g.lab_level(1, 1, &key, level, false).unwrap();
                }
                let bonus = grade * f64::from(level) / 100.;
                let (actual, expected) = match group {
                    0 => {
                        let levels = f64::from(level);
                        let want = match i {
                            0 => 40. + 10. * levels,
                            1 => (40. + 10. * levels) * (1. + 0.10 * levels),
                            _ => 40. * (1. + bonus),
                        };
                        g.players.get_mut(&1).unwrap().ammo = 10;
                        input(&mut g, 1, false, true);
                        g.step();
                        input(&mut g, 2, false, false);
                        assert_eq!(g.players[&1].reload, 96);
                        while g.tick < 97 {
                            g.step();
                        }
                        (f64::from(g.players[&1].ammo), want.round())
                    }
                    1 => {
                        let ticks = (96. / (1. + bonus)).ceil() as u32;
                        g.players.get_mut(&1).unwrap().ammo = 10;
                        input(&mut g, 1, false, true);
                        g.step();
                        let timer = g.players[&1].reload;
                        assert_eq!(timer, ticks, "{key} level {level}");
                        input(&mut g, 2, false, false);
                        while g.tick < 1 + ticks {
                            assert_eq!(g.players[&1].ammo, 0);
                            g.step();
                        }
                        assert_eq!(g.players[&1].ammo, 40);
                        (f64::from(timer), f64::from(ticks))
                    }
                    2..=4 => {
                        input(&mut g, 1, true, false);
                        // The shot exists at the weapon stage before a fast projectile
                        // can reach the map boundary in its first simulated tick.
                        g.tick = 1;
                        g.abilities();
                        let b = &g.bullets[0];
                        assert_eq!(b.flight.start, 1);
                        let life = b.expires - b.flight.start;
                        if group == 2 {
                            assert_eq!(
                                life,
                                (96. / (1. + bonus)).ceil() as u32 + 1,
                                "{key} level {level}"
                            );
                            (f64::from(b.vx), 760. * (1. + bonus))
                        } else if group == 3 {
                            assert_eq!(b.vx, 760.);
                            (f64::from(life), (96. * (1. + bonus) - 1e-8).ceil() + 1.)
                        } else {
                            assert_eq!(life, 97);
                            (f64::from(b.r), 3. * (1. + bonus))
                        }
                    }
                    _ => {
                        g.enemies[0].hp = 100_000.;
                        sweep(&mut g, 1);
                        (100_000. - f64::from(g.enemies[0].hp), 40. * (1. + bonus))
                    }
                };
                assert!(
                    (actual - expected).abs() < 0.05,
                    "{key} level {level}: {actual} vs {expected}"
                );
                rows.push(json!({"level":level,"observed":actual,"expected":expected}));
            }
            report.insert(key, rows);
        }
    }
    evidence("spammer-real-shop-effects.json", json!(report));
}
