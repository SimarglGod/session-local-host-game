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
