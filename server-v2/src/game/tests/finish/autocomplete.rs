use super::*;

fn grant(g: &mut Game, id: u32, level: u32) {
    g.command(
        1,
        g.session,
        Level {
            player: 2,
            talent: format!("autocomplete.wave.{id:03}"),
            level,
            prepare: false,
        },
    )
    .unwrap();
}

fn input(g: &mut Game, seq: u32, fire: bool) {
    let c = json!({"op":"input","seq":seq,"dx":0,"dy":0,"angle":0,"fire":fire,"reload":false});
    g.command(2, g.session, serde_json::from_value(c).unwrap())
        .unwrap();
}

fn fixture() -> Game {
    let mut g = room("campus", Mode::Sandbox, 2);
    g.command(1, g.session, case("reptiloid")).unwrap();
    g.map.rects.clear();
    g.players.get_mut(&1).unwrap().spawn([1500., 1750.]);
    g.players.get_mut(&2).unwrap().spawn([1800., 2050.]);
    assert_eq!(g.players[&2].class, Some(1));
    g.scenario.as_mut().unwrap().stationary = true;
    let e = &mut g.enemies[0];
    (e.x, e.y, e.hp, e.max_hp) = (1880., 2050., 1000., 1000.);
    e.motion.armor = Some(0.);
    g
}

#[test]
fn later_hasted_rocket_returns_before_an_older_charge() {
    let mut g = fixture();
    let p = g.players.get_mut(&2).unwrap();
    p.control.press = true;
    p.last_input = 1;
    g.tick = 1;
    g.abilities();
    let old = g.players[&2].charges[0];
    let p = g.players.get_mut(&2).unwrap();
    p.stats.tonic.reload = 1.;
    p.control.cadence = 0.;
    p.last_input = 2;
    g.tick = 2;
    g.abilities();
    let new = 2 + 3 * HZ;
    assert!(new < old);
    assert_eq!(g.players[&2].charges, vec![new, old]);
    assert_eq!(g.players[&2].missiles, 1);
    g.players.get_mut(&2).unwrap().control.press = false;
    for (tick, stock) in [(new - 1, 1), (new, 2), (old, 3)] {
        g.tick = tick;
        g.abilities();
        assert_eq!(g.players[&2].missiles, stock);
    }
}

#[test]
fn manual_volley_counts_paid_charges_and_actual_damage() {
    let mut rows = vec![];
    for (id, level, shots, hp_loss) in [
        (0, 0, 1, 120.),
        (1, 1, 2, 240.),
        (1, 3, 4, 480.),
        (3, 1, 4, 480.),
        (3, 2, 7, 840.),
        (4, 1, 2, 360.),
    ] {
        let mut g = fixture();
        if id > 0 {
            grant(&mut g, id, level);
        }
        let stock = g.players[&2].missiles;
        input(&mut g, 1, true);
        g.step();
        input(&mut g, 2, false);
        assert_eq!(g.bullets.len(), shots);
        assert!(
            g.bullets
                .iter()
                .all(|b| b.owner == 2 && b.kind == "missile")
        );
        assert_eq!(g.players[&2].missiles + 1, stock);
        assert_eq!(g.players[&2].charges, vec![1 + 6 * HZ]);
        let powers: Vec<_> = g.bullets.iter().map(|b| b.flight.power).collect();
        assert_eq!(
            powers.iter().filter(|&&p| p == 2.).count(),
            usize::from(id == 4)
        );
        for _ in 0..28 {
            g.step();
        }
        let loss = 1000. - g.enemies[0].hp;
        assert_eq!(loss, hp_loss, "card {id}");
        rows.push(
            json!({"id":id,"level":level,"rockets":shots,"landed_damage":loss,
                         "powers":powers,"charges_spent":1,"charge_ready_at":385}),
        );
    }
    evidence("autocomplete-manual-count-damage.json", json!(rows));
}

#[test]
fn smart_target_counts_a_heavy_rocket_at_its_real_power() {
    let mut rows = vec![];
    for (smart, expected_turn) in [(false, false), (true, true)] {
        let mut g = fixture();
        grant(&mut g, 4, 1);
        if smart {
            grant(&mut g, 5, 1);
        }
        let profile = campaign::roster()
            .iter()
            .position(|t| t.key == "reptiloid")
            .unwrap();
        g.spawn_profile(profile, [1925., 2140.]);
        g.enemies[1].motion.armor = Some(0.);
        (g.enemies[1].hp, g.enemies[1].max_hp) = (1000., 1000.);
        g.enemies[0].hp = 200.;
        input(&mut g, 1, true);
        g.step();
        input(&mut g, 2, false);
        assert_eq!(g.bullets.len(), 2);
        // Model the tail of one volley passing a later ordinary rocket.
        // Both actual projectiles came from the manual path above.
        g.bullets.swap(0, 1);
        let ordinary = g.bullets[1].id;
        assert_eq!(g.bullets[0].flight.power, 2.);
        g.step();
        let angle = g.bullets.iter().find(|b| b.id == ordinary).unwrap().vy;
        assert_eq!(angle > 10., expected_turn, "smart={smart}, vy={angle}");
        rows.push(
            json!({"smart":smart,"near_target_hp":200,"heavy_damage_before_armor":240,
                         "normal_rocket_vy_at_tick2":angle}),
        );
    }
    evidence("autocomplete-smart-heavy.json", json!(rows));
}

#[test]
fn free_repeats_keep_firing_after_release_without_spending_charges() {
    let mut rows = vec![];
    for (level, expected) in [(0, vec![1]), (1, vec![1, 13]), (3, vec![1, 13, 25, 36])] {
        let mut g = fixture();
        g.enemies.clear();
        if level > 0 {
            grant(&mut g, 2, level);
        }
        let stock = g.players[&2].missiles;
        let mut starts = vec![];
        input(&mut g, 1, true);
        for tick in 1..=48 {
            g.step();
            if tick == 1 {
                input(&mut g, 2, false);
            }
            starts.extend(
                g.bullets
                    .iter()
                    .filter(|b| b.flight.start == tick)
                    .map(|_| tick),
            );
        }
        assert_eq!(starts, expected);
        assert_eq!(g.players[&2].missiles + 1, stock);
        assert_eq!(g.players[&2].charges, vec![1 + 6 * HZ]);
        rows.push(json!({"level":level,"launch_ticks":starts,"charges_spent":1}));
    }
    evidence("autocomplete-free-repeats.json", json!(rows));
}

#[test]
fn automatic_rockets_change_cadence_count_and_actual_damage_without_charge() {
    let mut rows = vec![];
    for (extra, tick, count, damage) in [
        (0, 103, 1, 48.),
        (15, 86, 1, 48.),
        (16, 103, 1, 60.),
        (17, 103, 2, 96.),
    ] {
        let mut g = fixture();
        grant(&mut g, 14, 1);
        if extra != 0 {
            grant(&mut g, extra, 1);
        }
        for _ in 1..tick {
            g.step();
            assert!(g.bullets.is_empty());
        }
        g.step();
        assert_eq!(g.bullets.len(), count, "card {extra}");
        assert!(
            g.bullets
                .iter()
                .all(|b| b.kind == "auto_missile" && b.owner == 2)
        );
        for _ in 0..28 {
            g.step();
        }
        let loss = 1000. - g.enemies[0].hp;
        assert_eq!(loss, damage, "card {extra}");
        assert_eq!(g.players[&2].missiles, 3);
        assert!(g.players[&2].charges.is_empty());
        rows.push(json!({"extra_card":extra,"first_tick":tick,"rockets":count,
                         "landed_damage":loss,"charges_spent":0}));
    }
    for without in [0, 15, 16, 17] {
        let mut g = fixture();
        if without != 0 {
            assert_eq!(
                g.command(
                    1,
                    g.session,
                    Level {
                        player: 2,
                        talent: format!("autocomplete.wave.{without:03}"),
                        level: 1,
                        prepare: false,
                    }
                ),
                Err("ineligible")
            );
        }
        for _ in 0..130 {
            g.step();
            assert!(
                g.bullets.is_empty(),
                "card {without} requires base automation"
            );
        }
        assert_eq!(g.enemies[0].hp, 1000.);
    }
    evidence("autocomplete-automatic-rockets.json", json!(rows));
}

#[test]
fn kill_shortens_recovering_charge_only_on_fatal_hit() {
    let mut rows = vec![];
    for (level, damageable_hp, expected_due) in [(0, 100., 385), (1, 100., 353), (1, 300., 385)] {
        let mut g = fixture();
        if level > 0 {
            grant(&mut g, 7, level);
        }
        let victim = g.enemies[0].id;
        g.enemies[0].hp = damageable_hp;
        input(&mut g, 1, true);
        g.step();
        input(&mut g, 2, false);
        let mut kill_tick = None;
        for _ in 2..=30 {
            g.step();
            if g.enemies.is_empty() && kill_tick.is_none() {
                kill_tick = Some(g.tick);
            }
        }
        assert_eq!(
            g.enemies.iter().any(|e| e.id == victim),
            damageable_hp > 120.
        );
        assert_eq!(g.players[&2].charges, vec![expected_due]);
        while g.tick < expected_due - 1 {
            g.step();
        }
        assert_eq!(g.players[&2].missiles, 2);
        g.step();
        assert_eq!(g.players[&2].missiles, 3);
        rows.push(
            json!({"level":level,"target_hp_before_hit":damageable_hp,"kill_tick":kill_tick,
                         "charge_ready_tick":expected_due}),
        );
    }
    evidence("autocomplete-refund-kill.json", json!(rows));
}

#[test]
fn backup_launch_works_with_empty_stock_and_waits_five_seconds() {
    let mut rows = vec![];
    for level in [0, 1, 3] {
        let mut g = fixture();
        g.enemies.clear();
        if level > 0 {
            grant(&mut g, 9, level);
        }
        g.players.get_mut(&2).unwrap().charges = vec![700, 701, 702];
        input(&mut g, 1, true);
        let mut starts = BTreeMap::<u32, u32>::new();
        for tick in 1..=321 {
            if tick > 1 {
                input(&mut g, tick, true);
            }
            g.step();
            for _ in g.bullets.iter().filter(|b| b.flight.start == tick) {
                *starts.entry(tick).or_default() += 1;
            }
            assert_eq!(g.players[&2].missiles, 0);
        }
        let expected = if level == 0 {
            BTreeMap::new()
        } else {
            BTreeMap::from([(1, level), (321, level)])
        };
        assert_eq!(starts, expected);
        assert_eq!(g.players[&2].charges, vec![700, 701, 702]);
        rows.push(
            json!({"level":level,"rockets_by_tick":starts,"charges_recovering_at":[700,701,702]}),
        );
    }
    evidence("autocomplete-emergency-launch.json", json!(rows));
}

#[test]
fn fifth_manual_launch_restores_exactly_one_charge() {
    let mut rows = vec![];
    for level in [0, 1] {
        let mut g = fixture();
        g.enemies.clear();
        if level > 0 {
            grant(&mut g, 10, level);
        }
        let mut starts = vec![];
        let mut stocks = vec![];
        let mut deadlines = vec![];
        for tick in 1..=424 {
            input(&mut g, tick, true);
            g.step();
            if g.bullets.iter().any(|b| b.flight.start == tick) {
                starts.push(tick);
                stocks.push(g.players[&2].missiles);
                deadlines.push(g.players[&2].charges.clone());
            }
        }
        assert_eq!(starts, vec![1, 33, 65, 385, 417]);
        assert_eq!(stocks, vec![2, 1, 0, 0, level as usize]);
        assert_eq!(
            deadlines[4],
            if level == 0 {
                vec![449, 769, 801]
            } else {
                vec![769, 801]
            }
        );
        rows.push(
            json!({"level":level,"manual_launch_ticks":starts,"stock_after_launches":stocks,
                         "recovering_by_launch":deadlines}),
        );
    }
    evidence("autocomplete-fifth-launch.json", json!(rows));
}

fn enemy_shot(g: &mut Game) {
    g.next += 1;
    g.bullets.push(Bullet {
        flight: Default::default(),
        ignore: None,
        owner: g.enemies[0].id,
        id: g.next,
        kind: "hostile",
        r: 3.,
        x: 1779.,
        y: 2050.,
        vx: 640.,
        vy: 0.,
        expires: g.tick + 5,
    });
}

#[test]
fn retaliation_uses_real_hp_damage_and_a_one_second_cooldown() {
    let mut rows = vec![];
    for level in [0, 1, 3] {
        let mut g = fixture();
        if level > 0 {
            grant(&mut g, 18, level);
        }
        let mut rockets = vec![];
        let mut losses = vec![];
        for hit_at in [1, 2, 64, 65] {
            while g.tick + 1 < hit_at {
                g.step();
            }
            enemy_shot(&mut g);
            let before = g.players[&2].hp;
            g.step();
            let loss = before - g.players[&2].hp;
            assert!(loss > 0., "incoming projectile must hit");
            losses.push(loss);
            rockets.push(
                g.bullets
                    .iter()
                    .filter(|b| b.owner == 2 && b.kind == "missile" && b.flight.start == hit_at)
                    .count(),
            );
        }
        assert_eq!(rockets, vec![2 * level as usize, 0, 0, 2 * level as usize]);
        assert_eq!(g.players[&2].missiles, 3);
        rows.push(
            json!({"level":level,"hits_at":[1,2,64,65],"hp_losses":losses,
                         "retaliation_rockets":rockets,"charges_spent":0}),
        );
    }
    evidence("autocomplete-retaliation.json", json!(rows));
}

#[test]
fn controlled_network_hits_the_hostile_crossing_but_not_its_allied_endpoints() {
    let mut rows = vec![];
    for level in [0, 1] {
        let mut g = fixture();
        grant(&mut g, 43, 1);
        if level > 0 {
            grant(&mut g, 69, level);
        }
        let profile = campaign::roster()
            .iter()
            .position(|t| t.key == "reptiloid")
            .unwrap();
        (g.enemies[0].x, g.enemies[0].y) = (1950., 2040.);
        g.spawn_profile(profile, [1950., 2160.]);
        g.spawn_profile(profile, [1950., 2100.]);
        for e in &mut g.enemies {
            e.hp = 1000.;
            e.max_hp = 1000.;
            e.motion.armor = Some(0.);
        }
        for i in [0, 1] {
            network::control(&mut g.enemies, i, &g.players[&2], 0);
        }
        for _ in 0..15 {
            g.step();
        }
        let before = g.enemies[2].hp;
        assert_eq!(before, 952.);
        g.step();
        let damage = before - g.enemies[2].hp;
        assert_eq!(damage, 9. * level as f32);
        assert!(g.enemies[..2].iter().all(|e| e.hp == 1000.));
        let links = g
            .field
            .lines
            .iter()
            .filter(|l| l.start == [1950., 2040.] && l.end == [1950., 2160.])
            .count();
        assert_eq!(links, level as usize);
        rows.push(json!([level, before, damage, links]));
    }
    evidence("autocomplete-network-crossing.json", json!(rows));
}

#[test]
fn automation_evolution_counts_already_defeated_teachers() {
    let mut rows = vec![];
    for (waves, first) in [(0, 103), (4, 82), (8, 69), (16, 52)] {
        let mut g = fixture();
        g.players.get_mut(&2).unwrap().stats.completed = waves;
        g.lab_level(1, 2, "autocomplete.boss.015", 1, false)
            .unwrap();
        for _ in 1..first {
            g.step();
            assert!(g.bullets.is_empty());
        }
        g.step();
        assert_eq!(g.tick, first);
        assert_eq!(g.bullets.len(), 1);
        assert_eq!(g.bullets[0].kind, "auto_missile");
        for _ in 0..28 {
            g.step();
        }
        let damage = 1000. - g.enemies[0].hp;
        assert_eq!(damage, 48.);
        assert_eq!(g.players[&2].missiles, 3);
        rows.push(json!([waves, first, damage]));
    }
    evidence("autocomplete-evolution.json", json!(rows));
}

#[test]
fn combined_manual_auto_drones_and_electricity_do_not_attack_controlled_ally() {
    let mut g = fixture();
    for card in [14, 19, 41, 53, 56, 64] {
        grant(&mut g, card, 1);
    }
    let ally = g.enemies[0].id;
    (g.enemies[0].x, g.enemies[0].y) = (1855., 2050.);
    for [x, y] in [
        [2020., 2050.],
        [2110., 2050.],
        [2070., 2130.],
        [2110., 1970.],
    ] {
        g.spawn("reptiloid", [x, y]).unwrap();
        let e = g.enemies.last_mut().unwrap();
        e.hp = 10000.;
        e.max_hp = 10000.;
        e.motion.armor = Some(0.);
    }
    network::control(&mut g.enemies, 0, &g.players[&2], 0);
    assert_eq!(g.enemies[0].signal.until, 3 * HZ);
    input(&mut g, 1, true);
    g.step();
    input(&mut g, 2, false);
    for _ in 2..=175 {
        g.step();
        assert_eq!(g.enemies[0].id, ally);
        assert_eq!(g.enemies[0].hp, 1000.);
    }
    let report = g.lab_report(1, g.session).unwrap();
    assert_eq!(report["dropped"], 0);
    let mut impacts = BTreeMap::<String, usize>::new();
    for ev in report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "impact")
    {
        assert_ne!(ev["target"], ally);
        let attack = ev["attack"].as_str().unwrap();
        *impacts.entry(attack.into()).or_default() += 1;
    }
    for source in ["missile", "auto_missile", "drone", "impact", "controlled"] {
        assert!(impacts.contains_key(source), "{source}: {impacts:?}");
    }
    evidence(
        "autocomplete-combined-allied-immunity.json",
        json!({"protected":ally,"hp":g.enemies[0].hp,"impacts":impacts,"tick":g.tick}),
    );
}
