//! Controlled triggers for effects not distinguished in the full-room probe.
use super::*;

fn wall(g: &mut Game, x: f32) {
    let c = g.map.cell;
    g.map.rects.push([x / c, 1800. / c, 20. / c, 500. / c]);
}
fn place(g: &mut Game, profile: u32, cursor: f32) {
    let p = g.players.get_mut(&1).unwrap();
    p.kit.profile = profile;
    p.control.cursor = cursor;
    p.control.press = true;
    g.specialists();
}
#[test]
fn kill_refunds_both_timers_and_round_returns_once() {
    let mut g = fixture(0);
    give(&mut g, "common.wave.008", 3);
    give(&mut g, "spammer.wave.008", 1);
    let p = g.players.get_mut(&1).unwrap();
    p.shift_until = 200;
    p.secondary_until = 400;
    p.fire = true;
    g.abilities();
    g.journal
        .record(g.tick, "enemy_defeated", 1, 100, [1900., 2050.], 0.);
    g.after_combat();
    assert_eq!(
        (g.players[&1].shift_until, g.players[&1].secondary_until),
        (181, 381)
    );
    let b = &mut g.bullets[0];
    b.x = 1940.;
    let speed = b.vx.hypot(b.vy);
    g.tick = b.expires;
    g.projectiles();
    assert_eq!(g.bullets.len(), 1);
    assert!((g.bullets[0].vx + speed).abs() < 0.01);
    g.tick = g.bullets[0].expires;
    g.projectiles();
    assert!(g.bullets.is_empty());
}
#[test]
fn controlled_attack_gets_half_offense_bonus() {
    for learned in [false, true] {
        let mut g = fixture(1);
        give(&mut g, "autocomplete.wave.041", 1);
        if learned {
            give(&mut g, "autocomplete.wave.052", 1);
        }
        g.players.get_mut(&1).unwrap().stats.tonic.damage = 0.5;
        enemy(&mut g, 1900.);
        enemy(&mut g, 2000.);
        g.enemies[0].signal.until = HZ;
        g.before_combat();
        assert!((g.players[&1].offense(false).ordinary - 1.5).abs() < 0.001);
        g.commands();
        assert_eq!(10000. - g.enemies[1].hp, if learned { 30. } else { 24. });
    }
}
#[test]
fn controlled_boss_command_doubles_only_actual_boss_hits() {
    for missile in [false, true] {
        for learned in [false, true] {
            for boss in [false, true] {
                let mut g = fixture(1);
                give(&mut g, "autocomplete.wave.041", 1);
                if learned {
                    give(&mut g, "autocomplete.wave.050", 1);
                }
                if missile {
                    give(&mut g, "autocomplete.boss.008", 1);
                }
                enemy(&mut g, 1900.);
                let kind = if boss { "shizik" } else { "reptiloid" };
                g.spawn(kind, [2000., 2050.]).unwrap();
                let target = &mut g.enemies[1];
                assert_eq!(target.boss, boss);
                target.hp = 10000.;
                target.max_hp = 10000.;
                target.motion.armor = Some(0.);
                target.protection.shield = 0.;
                network::control(&mut g.enemies, 0, &g.players[&1], g.tick);
                g.before_combat();
                g.commands();
                if missile {
                    assert_eq!(g.bullets.len(), 1);
                    for _ in 0..32 {
                        g.tick += 1;
                        g.spatial.rebuild(&g.enemies);
                        g.projectiles();
                    }
                }
                let expected = if learned && boss { 48. } else { 24. };
                assert_eq!(10000. - g.enemies[1].hp, expected);
                assert_eq!(g.enemies[0].hp, 10000.);
            }
        }
    }
}

#[test]
fn controlled_missile_preserves_compatible_effects_without_full_owner_bonus() {
    for (learned, expected) in [(false, 24.), (true, 30.)] {
        let mut g = fixture(1);
        give(&mut g, "autocomplete.boss.008", 1);
        give(&mut g, "autocomplete.wave.012", 1);
        if learned {
            give(&mut g, "autocomplete.wave.052", 1);
        }
        g.players.get_mut(&1).unwrap().stats.tonic.damage = 0.5;
        enemy(&mut g, 1900.);
        enemy(&mut g, 1950.);
        enemy(&mut g, 2000.);
        for e in &mut g.enemies[..2] {
            e.signal.until = HZ;
        }
        g.enemies[1].signal.next = HZ;
        g.before_combat();
        g.commands();
        assert_eq!(
            g.bullets.len(),
            1,
            "the controlled enemy must fire one rocket"
        );
        for _ in 0..32 {
            g.tick += 1;
            g.spatial.rebuild(&g.enemies);
            g.projectiles();
        }
        assert_eq!(g.enemies[0].hp, 10_000.);
        assert_eq!(
            g.enemies[1].hp, 10_000.,
            "another controlled body blocks the route"
        );
        assert_eq!(10_000. - g.enemies[2].hp, expected, "inheritance={learned}");
        assert!(
            g.enemies[2].status.slow_until > g.tick,
            "compatible rocket slow was lost"
        );
    }
}

#[test]
fn flow_refund_matches_all_levels_and_requires_a_kill() {
    for (level, ticks) in [(0, 0), (1, 6), (2, 13), (3, 19)] {
        let mut g = fixture(0);
        give(&mut g, "common.wave.008", level);
        let p = g.players.get_mut(&1).unwrap();
        p.shift_until = 8;
        p.secondary_until = 100;
        enemy(&mut g, 1850.);
        g.enemies[0].impact(1, 1, 1., &mut g.journal);
        g.after_combat();
        assert_eq!(
            (g.players[&1].shift_until, g.players[&1].secondary_until),
            (8, 100)
        );
        g.tick = 2;
        assert!(g.enemies[0].hp > 0.);
        g.enemies[0].impact(2, 1, 10000., &mut g.journal);
        g.after_combat();
        assert_eq!(
            g.players[&1].shift_until,
            8u32.saturating_sub(ticks),
            "level {level}"
        );
        assert_eq!(g.players[&1].secondary_until, 100 - ticks, "level {level}");
    }
}

#[test]
fn moving_pulse_comes_after_one_and_a_half_seconds() {
    for (impulse, learned, moving, expected) in [
        (false, false, false, vec![]),
        (false, true, true, vec![]),
        (true, false, false, vec![192, 384]),
        (true, false, true, vec![192, 384]),
        (true, true, false, vec![192, 384]),
        (true, true, true, vec![96, 192, 288, 384]),
    ] {
        let mut g = fixture(2);
        if impulse {
            give(&mut g, "context.wave.032", 1);
        }
        if learned {
            if impulse {
                give(&mut g, "context.wave.040", 1);
            } else {
                // Force the invalid combination to verify the runtime guard as well.
                g.players
                    .get_mut(&1)
                    .unwrap()
                    .levels
                    .insert("context.wave.040".into(), 1);
            }
        }
        enemy(&mut g, 1850.);
        let p = g.players.get_mut(&1).unwrap();
        if moving {
            p.dir = [1., 0.];
        }
        g.journal.trace = Some(Default::default());
        for t in 1..=6 * HZ {
            p.pulse(
                &g.map,
                t,
                false,
                &mut g.enemies,
                &mut g.field,
                &mut g.journal,
            );
        }
        let enhanced: Vec<_> = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .filter(|e| e["attack"] == "impact" && e["raw"].as_f64() == Some(25.))
            .map(|e| e["tick"].as_u64().unwrap())
            .collect();
        assert_eq!(
            enhanced, expected,
            "impulse={impulse} learned={learned} moving={moving}"
        );
        assert_eq!(
            10000. - g.enemies[0].hp,
            12. * 16. + 25. * enhanced.len() as f32
        );
    }
}
#[test]
fn extra_bounces_and_shift_rays() {
    for (skill, n) in [(0, 2), (3, 3), (4, 4)] {
        let mut g = fixture(4);
        wall(&mut g, 1700.);
        wall(&mut g, 1900.);
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.002", 1);
        if skill > 0 {
            give(&mut g, &format!("compiler.wave.{skill:03}"), 1);
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert_eq!(g.field.lines.len(), n);
    }
    for shifted in [false, true] {
        let mut g = fixture(4);
        for k in [
            "compiler.wave.038",
            "compiler.wave.015",
            "compiler.wave.058",
        ] {
            give(&mut g, k, 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.fire = true;
        p.boost_until = if shifted { HZ } else { 0 };
        g.specialists();
        assert_eq!(g.field.lines.len(), if shifted { 3 } else { 2 });
    }
}
#[test]
fn residual_zone_receives_quarter_bonus() {
    let mut damage = vec![];
    for learned in [false, true] {
        let mut g = fixture(4);
        for k in ["compiler.wave.038", "compiler.wave.029"] {
            give(&mut g, k, 1);
        }
        if learned {
            give(&mut g, "compiler.wave.030", 1);
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        g.players.get_mut(&1).unwrap().fire = false;
        enemy(&mut g, 1950.);
        g.tick = HZ / 8;
        g.specialists();
        damage.push(10000. - g.enemies[0].hp);
    }
    assert!(damage[0] > 0.);
    assert!((damage[1] - 1.25 * damage[0]).abs() < 0.002, "{damage:?}");
}
#[test]
fn agent_overflow_lifetime_and_sacrifice_cooldown() {
    let mut g = fixture(3);
    for k in ["orchestrator.boss.005", "orchestrator.boss.014"] {
        give(&mut g, k, 1);
    }
    give(&mut g, "orchestrator.wave.004", 4);
    for _ in 0..7 {
        place(&mut g, 0, 100.);
    }
    assert_eq!(g.field.units.len(), 6);
    assert_eq!(
        g.field
            .units
            .iter()
            .filter(|u| u.until == 1 + 12 * HZ)
            .count(),
        1
    );
    for (t, saved) in [(2, true), (3, false), (2 + 30 * HZ, true)] {
        g.tick = t;
        let p = g.players.get_mut(&1).unwrap();
        p.hp = 0.;
        p.downed_until = t + HZ;
        p.control.action = Some(Action::Remove);
        let before = g.field.units.len();
        g.army_support();
        let p = &g.players[&1];
        assert_eq!(p.hp, if saved { 0.3 * p.max_hp as f32 } else { 0. });
        assert_eq!(g.field.units.len(), before - usize::from(saved));
    }
}
#[test]
fn agent_crosses_wall_and_swaps_beyond_base_radius() {
    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.wave.012", 1);
            give(&mut g, "orchestrator.wave.072", 1);
        }
        place(&mut g, 0, 100.);
        wall(&mut g, 1980.);
        g.field.units[0].x = 2015.;
        g.specialists();
        assert_eq!(g.field.units[0].x < 2015., learned);
        g.field.units[0].x = 1150.;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        assert_eq!(g.players[&1].x, if learned { 1150. } else { 1800. });
    }
}
#[test]
fn sniper_bonus_and_interception_interval() {
    for learned in [false, true] {
        let mut g = fixture(3);
        for k in ["orchestrator.wave.002", "orchestrator.wave.028"] {
            give(&mut g, k, 1);
        }
        if learned {
            give(&mut g, "orchestrator.wave.029", 1);
            give(&mut g, "orchestrator.wave.045", 1);
        }
        enemy(&mut g, 2100.);
        g.enemies[0].boss = true;
        place(&mut g, 2, 100.);
        assert_eq!(g.enemies[0].hp, 10000.);
        for t in 2..16 {
            g.tick = t;
            g.agent_shots();
        }
        assert_eq!(10000. - g.enemies[0].hp, if learned { 180. } else { 120. });
        for id in 20..22 {
            g.bullets.push(Bullet {
                id,
                owner: 100,
                kind: "hostile",
                x: 1900.,
                y: 2050.,
                r: 4.,
                vx: 0.,
                vy: 0.,
                expires: HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
        g.army_support();
        assert_eq!(g.bullets.len(), 1);
        g.tick += 32;
        g.army_support();
        assert_eq!(g.bullets.is_empty(), learned);
    }
}
#[test]
fn repairs_respect_critical_flag_and_health_threshold() {
    let mut g = fixture(3);
    give(&mut g, "orchestrator.wave.039", 1);
    give(&mut g, "orchestrator.wave.040", 1);
    place(&mut g, 0, 100.);
    g.tick = HZ;
    let o = &mut g.objectives[0];
    o.x = 1900.;
    o.y = 2050.;
    o.max_hp = 1000.;
    for (critical, hp, expected) in [(true, 100., 100.), (false, 100., 140.), (false, 400., 420.)] {
        g.objectives[0].critical = critical;
        g.objectives[0].hp = hp;
        g.army_support();
        assert_eq!(g.objectives[0].hp, expected);
    }
}

#[test]
fn upgrade_increments_and_local_cap() {
    for (skill, initial, expected) in [(0, 4, 4), (15, 4, 5), (18, 0, 2)] {
        let mut g = fixture(5);
        if skill > 0 {
            give(&mut g, &format!("deployer.wave.{skill:03}"), 1);
        }
        place(&mut g, 0, 100.);
        g.field.units[0].level = initial;
        g.players.get_mut(&1).unwrap().interact = true;
        for _ in 0..3 * HZ {
            g.tick += 1;
            g.specialists();
        }
        assert_eq!(g.field.units[0].level, expected);
        assert_eq!(g.players[&1].kit.stock, if skill == 0 { 2 } else { 1 });
    }
}
#[test]
fn regeneration_and_full_repair_damage() {
    let mut g = fixture(5);
    for k in [
        "deployer.wave.003",
        "deployer.wave.057",
        "deployer.wave.085",
        "deployer.wave.086",
    ] {
        give(&mut g, k, 1);
    }
    place(&mut g, 0, 100.);
    g.field.units[0].hp = 100.;
    g.tick = 4 * HZ;
    g.specialists();
    assert_eq!(g.field.units[0].hp, 101.5);
    g.tick += HZ;
    g.specialists();
    assert_eq!(g.field.units[0].hp, 104.5);
    g.field.units[0].hp = 149.9;
    g.players.get_mut(&1).unwrap().interact = true;
    enemy(&mut g, 2100.);
    g.tick += 1;
    g.specialists();
    assert_eq!(g.field.units[0].hp, 150.);
    assert_eq!(g.enemies[0].hp, 9976.);
    g.players.get_mut(&1).unwrap().interact = false;
    for _ in 0..4 * HZ {
        g.tick += 1;
        g.specialists();
    }
    let hp = g.enemies[0].hp;
    for _ in 0..HZ {
        g.tick += 1;
        g.specialists();
        if g.enemies[0].hp < hp {
            break;
        }
    }
    assert_eq!(hp - g.enemies[0].hp, 12.);
}
#[test]
fn node_charge_time_and_distinct_support_types() {
    let mut g = fixture(5);
    give(&mut g, "deployer.wave.006", 1);
    give(&mut g, "deployer.wave.075", 1);
    assert_eq!(g.players[&1].charge_ticks(20), 1280);
    place(&mut g, 6, 100.);
    // The base node amplifies its own aura by 15%.
    assert_eq!(
        g.players[&1].charge_ticks(20),
        (1280_f32 / (1. + 0.15 * 1.15)).ceil() as u32
    );
    let mut g = fixture(5);
    give(&mut g, "deployer.wave.003", 1);
    give(&mut g, "deployer.boss.010", 1);
    place(&mut g, 3, 100.);
    place(&mut g, 3, 350.);
    enemy(&mut g, 2150.);
    place(&mut g, 0, 225.);
    assert_eq!(g.field.units.len(), 3);
    assert_eq!(10000. - g.enemies[0].hp, 18.);
    g.field.units.retain(|u| u.profile == 0);
    for _ in 0..HZ {
        g.tick += 1;
        g.specialists();
    }
    assert_eq!(9982. - g.enemies[0].hp, 12.);
}
#[test]
fn network_contact_once_per_second() {
    let mut g = fixture(5);
    for k in [
        "deployer.wave.003",
        "deployer.wave.022",
        "deployer.wave.027",
    ] {
        give(&mut g, k, 1);
    }
    place(&mut g, 3, 100.);
    place(&mut g, 3, 250.);
    enemy(&mut g, 1975.);
    for t in 2..2 * HZ {
        g.tick = t;
        g.specialists();
    }
    assert_eq!(10000. - g.enemies[0].hp, 12.);
}
#[test]
fn deployer_tradeoffs_change_real_turret_damage_cadence_and_structure_hp() {
    fn sample(skill: u32, boosted: bool) -> (f32, f32, u32, usize) {
        let mut g = fixture(5);
        if skill > 0 {
            give(&mut g, &format!("deployer.wave.{skill:03}"), 1);
        }
        enemy(&mut g, 2100.);
        if boosted {
            g.players.get_mut(&1).unwrap().secondary = true;
        }
        place(&mut g, 0, 100.);
        let first = 10000. - g.enemies[0].hp;
        let mut gap = 0;
        while gap < 80 {
            g.tick += 1;
            gap += 1;
            g.specialists();
            if g.enemies[0].hp < 10000. - first {
                break;
            }
        }
        assert!(gap < 80 && (10000. - 2. * first - g.enemies[0].hp).abs() < 0.003);
        (g.field.units[0].max_hp, first, gap, g.players[&1].kit.slots)
    }
    let rows = [
        ("base", sample(0, false), 150., 12., 42, 8),
        ("heavy_102", sample(102, false), 150., 21., 56, 8),
        ("reinforced_103", sample(103, false), 300., 9.6, 42, 8),
        ("monumental_105", sample(105, false), 375., 30., 42, 4),
        ("active_base", sample(0, true), 150., 24., 28, 8),
        ("contour_107_active", sample(107, true), 112.5, 36., 21, 8),
        ("contour_107_idle", sample(107, false), 112.5, 12., 42, 8),
    ];
    for (name, got, hp, damage, gap, slots) in rows {
        assert!(
            (got.0 - hp).abs() < 0.001
                && (got.1 - damage).abs() < 0.003
                && got.2.abs_diff(gap) <= 1
                && got.3 == slots,
            "{name}: {got:?}"
        );
    }
    let mut monument = fixture(5);
    give(&mut monument, "deployer.wave.105", 1);
    for cursor in [100., 220., 340., 460.] {
        place(&mut monument, 0, cursor);
        monument.tick += 20 * HZ;
    }
    assert_eq!(monument.field.units.len(), 4);
    let oldest = monument.field.units[0].id;
    monument.players.get_mut(&1).unwrap().angle = -std::f32::consts::FRAC_PI_2;
    place(&mut monument, 0, 125.);
    assert_eq!(monument.field.units.len(), 4);
    assert!(monument.field.units.iter().all(|u| u.id != oldest));
    assert!(
        monument
            .field
            .units
            .iter()
            .any(|u| (u.x - 1800.).abs() < 0.01 && (u.y - 1925.).abs() < 0.01)
    );

    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        let rows = rows.map(|(key,(hp,hit,gap,slots),..)|json!({
            "case":key,"building_hp":hp,"actual_hp_lost":hit,"attack_gap_ticks":gap,"slots":slots,
        }));
        let evidence = json!({"rows":rows,"fifth_monument_replaces_oldest":true});
        std::fs::write(
            std::path::PathBuf::from(dir).join("deployer-turret-tradeoffs.json"),
            serde_json::to_string_pretty(&evidence).unwrap() + "\n",
        )
        .unwrap();
    }
}

#[test]
fn deployer_capacity_and_recharge_tradeoffs_change_real_placements_and_resources() {
    fn slots(card: u32, limit: usize, capacity: usize, hp: f32, damage: f32) -> Value {
        let mut g = fixture(5);
        g.map.rects.clear();
        give(&mut g, &format!("deployer.wave.{card:03}"), 1);
        enemy(&mut g, 2250.);
        g.players.get_mut(&1).unwrap().angle = 0.;
        place(&mut g, 0, 300.);
        assert!((10000. - g.enemies[0].hp - damage).abs() < 0.003);
        assert!((g.field.units[0].max_hp - hp).abs() < 0.001);
        assert_eq!(g.players[&1].kit.stock, capacity - 1);
        let oldest = g.field.units[0].id;
        for i in 1..=limit {
            g.tick += 20 * HZ;
            g.players.get_mut(&1).unwrap().angle = i as f32 * std::f32::consts::TAU / 16.;
            place(&mut g, 0, 300.);
            assert_eq!(g.field.units.len(), (i + 1).min(limit));
        }
        assert!(g.field.units.iter().all(|u| u.id != oldest));
        json!({"talent":card,"real_units":g.field.units.len(),"replaced_oldest":true,
            "initial_charges":capacity,"building_hp":hp,"actual_hp_lost":damage})
    }
    let placements = [slots(100, 11, 4, 150., 9.6), slots(104, 14, 3, 105., 8.4)];
    let mut charges = vec![];
    for (card, capacity, ready, structure_hp) in [
        (0, 3, 1281, 150.),
        (101, 6, 1708, 150.),
        (106, 3, 428, 105.),
    ] {
        let mut g = fixture(5);
        if card > 0 {
            give(&mut g, &format!("deployer.wave.{card:03}"), 1);
        }
        place(&mut g, 0, 100.);
        assert!((g.field.units[0].max_hp - structure_hp).abs() < 0.001);
        assert_eq!(g.players[&1].kit.stock, capacity - 1);
        assert_eq!(g.players[&1].charges, [ready]);
        g.tick = ready - 1;
        g.specialists();
        assert_eq!(g.players[&1].kit.stock, capacity - 1);
        g.tick = ready;
        g.specialists();
        assert_eq!(g.players[&1].kit.stock, capacity);
        charges.push(
            json!({"talent":card,"initial_charges":capacity,"first_restored_tick":ready,
            "building_hp":structure_hp}),
        );
    }
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("deployer-capacity-and-recharge.json"),
            serde_json::to_string_pretty(
                &json!({"actual_placements":placements,"recharge":charges}),
            )
            .unwrap()
                + "\n",
        )
        .unwrap();
    }
}

#[test]
fn deployer_service_tradeoff_and_shift_charge_are_independent_of_network_outage() {
    let mut support_rows = vec![];
    for service in [false, true] {
        let mut g = fixture(5);
        give(&mut g, "deployer.wave.003", 1);
        if service {
            give(&mut g, "deployer.wave.108", 1);
        }
        enemy(&mut g, 2210.);
        place(&mut g, 3, 100.);
        g.tick += 1;
        place(&mut g, 0, 225.);
        let damage = 10000. - g.enemies[0].hp;
        g.field.units[1].hp = 100.;
        g.tick = HZ;
        g.specialists();
        let repair = g.field.units[1].hp - 100.;
        assert_eq!((damage, repair), if service { (9., 6.) } else { (12., 3.) });
        support_rows
            .push(json!({"talent":service,"enemy_hp_lost":damage,"turret_hp_repaired":repair}));
    }
    let mut shift_rows = vec![];
    for level in [0, 1, 5] {
        let mut g = fixture(5);
        give(&mut g, "deployer.wave.109", level);
        place(&mut g, 0, 100.);
        g.tick += 1;
        place(&mut g, 0, 225.);
        let before = g.players[&1].charges.clone();
        let p = g.players.get_mut(&1).unwrap();
        p.kit.offline = 2_000;
        p.shift = true;
        g.tick += 1;
        g.specialists();
        let after = g.players[&1].charges.clone();
        assert_eq!(before, [1281, 1282]);
        assert_eq!(after, [1281 - 3 * HZ * level, 1282]);
        assert_eq!(g.players[&1].kit.offline, 2_000);
        while g.tick < after[0] {
            g.tick += 1;
            g.specialists();
        }
        assert_eq!(g.players[&1].kit.stock, 2);
        assert!(g.field.units.iter().all(|u| u.disabled));
        shift_rows.push(json!({"level":level,"charge_ready_at":g.tick,"other_charge_ready_at":after[1],"server_offline_until":2000}));
    }
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("deployer-service-and-shift.json"),
            serde_json::to_string_pretty(&json!({"service":support_rows,"shift":shift_rows}))
                .unwrap()
                + "\n",
        )
        .unwrap();
    }
}

#[test]
fn artillery_clears_obstruction_and_splits_salvo() {
    for through in [false, true] {
        let mut g = fixture(5);
        for k in [
            "deployer.wave.001",
            "deployer.wave.041",
            "deployer.wave.045",
        ] {
            give(&mut g, k, 1);
        }
        if through {
            give(&mut g, "deployer.wave.042", 1);
        }
        wall(&mut g, 2120.);
        enemy(&mut g, 2000.);
        enemy(&mut g, 2250.);
        place(&mut g, 1, 100.);
        for t in 2..=1 + HZ / 2 {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(10000. - g.enemies[0].hp, if through { 80. } else { 160. });
        assert_eq!(10000. - g.enemies[1].hp, if through { 80. } else { 0. });
    }
}
#[test]
fn turret_adds_ten_independently_aimed_barrels_in_either_learning_order() {
    for inverse in [false, true] {
        for independent in [false, true] {
            let mut g = fixture(5);
            let mut counts = [("deployer.wave.034", 5, 1), ("deployer.wave.035", 1, 4)];
            if inverse {
                counts.reverse();
            }
            let mut barrels = 1;
            assert_eq!(g.players[&1].barrels(), barrels);
            for (key, levels, each) in counts {
                for _ in 0..levels {
                    give(&mut g, key, 1);
                    barrels += each;
                    assert_eq!(g.players[&1].barrels(), barrels);
                }
            }
            if independent {
                give(&mut g, "deployer.wave.037", 1);
            }
            for y in [1980., 2050., 2120.] {
                enemy(&mut g, 2100.);
                g.enemies.last_mut().unwrap().y = y;
            }
            place(&mut g, 0, 100.);
            let u = &g.field.units[0];
            assert_eq!(u.barrels, 10);
            assert_eq!(u.barrel_angles.len(), 10);
            assert_eq!(
                g.journal
                    .events
                    .iter()
                    .filter(|e| e.kind == "enemy_hit")
                    .count(),
                10
            );
            assert_eq!(
                g.enemies.iter().map(|e| 10000. - e.hp).collect::<Vec<_>>(),
                if independent {
                    [36., 48., 36.]
                } else {
                    [0., 120., 0.]
                }
            );
            assert_eq!(
                g.field.lines.iter().filter(|l| l.kind == "turret").count(),
                10
            );
            if independent
                && !inverse
                && let Some(dir) = std::env::var_os("FINISH_EVIDENCE")
            {
                let mut snap = g.snapshot();
                snap["replay_label"] = json!("barrels");
                std::fs::write(
                    std::path::PathBuf::from(dir).join("deployer-barrel-replay.json"),
                    serde_json::to_string_pretty(&json!([g.welcome(1), snap])).unwrap() + "\n",
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn turret_does_not_drop_high_frequency_shots_or_bank_them_without_targets() {
    for (tonic, expected) in [(0., 2), (63., 96), (127., 192)] {
        let mut g = fixture(5);
        // The Patcher's dose belongs to the actual recipient, not the
        // owner. A separate owner dose must not affect this firing clock.
        g.players.get_mut(&1).unwrap().stats.tonic.rate = 127.;
        place(&mut g, 0, 100.);
        g.field.units[0].clinic.tonic.rate = tonic;
        g.players.get_mut(&1).unwrap().control.press = false;
        for _ in 0..2 * HZ {
            g.tick += 1;
            g.specialists();
        }
        enemy(&mut g, 2120.);
        for _ in 0..HZ {
            g.tick += 1;
            g.specialists();
        }
        assert_eq!(
            10000. - g.enemies[0].hp,
            12. * expected as f32,
            "tonic={tonic}"
        );
    }
}

#[test]
fn fifty_turret_kills_grant_one_level() {
    let mut g = fixture(5);
    give(&mut g, "deployer.boss.004", 1);
    place(&mut g, 0, 100.);
    for kill in 1..=50 {
        enemy(&mut g, 2100.);
        g.enemies[0].hp = 1.;
        for _ in 0..HZ {
            g.tick += 1;
            g.specialists();
            if g.enemies[0].hp == 0. {
                break;
            }
        }
        assert_eq!(g.enemies[0].hp, 0.);
        g.enemies.clear();
        g.tick += 1;
        g.specialists();
        assert_eq!(g.field.units[0].level, u32::from(kill == 50));
    }
}

#[test]
fn wave_rebounds_twice_and_schedules_echo() {
    for skill in [0, 11, 14] {
        let mut g = fixture(6);
        wall(&mut g, 1700.);
        wall(&mut g, 1900.);
        give(&mut g, "pusher.wave.010", 1);
        if skill == 14 {
            give(&mut g, "pusher.wave.007", 1);
        }
        if skill != 0 {
            give(&mut g, &format!("pusher.wave.{skill:03}"), 1);
        }
        g.players.get_mut(&1).unwrap().control.press = true;
        for t in 1..=35 {
            g.tick = t;
            g.specialists();
            if t == 12 && skill == 14 {
                assert!(g.field.fronts.iter().any(|w| w.start == t + 36));
            }
        }
        if skill != 14 {
            assert_eq!(g.field.fronts.len(), usize::from(skill == 11));
        } else {
            // At tick 35 the primary has stopped at the opposite wall.
            // Introduce a target behind the origin. Both delayed waves pass it.
            enemy(&mut g, 1750.);
            for t in 36..=110 {
                g.tick = t;
                g.specialists();
            }
            assert!((10000. - g.enemies[0].hp - 2. * 40. * 0.7 * 0.35).abs() < 0.002);
            assert_eq!(g.field.resonance[&g.enemies[0].id].0, 1);
            assert!(g.field.fronts.is_empty());
        }
    }
}
#[test]
fn collision_stuns_and_marks_other_victim_once() {
    let mut stuns = 0;
    for seed in 1..=12 {
        let mut g = fixture(6);
        g.rng = StdRng::seed_from_u64(seed);
        give(&mut g, "pusher.wave.030", 1);
        give(&mut g, "pusher.wave.031", 1);
        give(&mut g, "pusher.wave.033", 5);
        give(&mut g, "pusher.wave.037", 1);
        enemy(&mut g, 1820.);
        g.players.get_mut(&1).unwrap().control.press = true;
        for t in 1..=4 {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(g.enemies[0].hp, 9960.);
        // Isolate the existing impulse from any further wave contacts.
        g.field.fronts.clear();
        let x = g.enemies[0].x + 2. * g.enemies[0].r + 0.5;
        enemy(&mut g, x);
        g.tick += 1;
        g.specialists();
        for (i, e) in g.enemies.iter().enumerate() {
            assert_eq!(e.hp, if i == 0 { 9940. } else { 9980. });
            assert_eq!(g.field.resonance[&e.id].0, 1);
            if e.status.stun > 0 {
                assert_eq!(e.status.stun, g.tick + HZ / 3);
                stuns += 1;
            }
        }
    }
    assert!(stuns > 0 && stuns < 24);
}
fn trigger_rift(g: &mut Game, index: usize, source: u32) {
    let target = g.enemies[index].id;
    g.field.resonance.insert(target, (7, 12 * HZ));
    g.players
        .get_mut(&1)
        .unwrap()
        .physics
        .reflected
        .push((target, source));
}
#[test]
fn rift_expands_across_gap_and_future_damage_scales() {
    let mut g = fixture(6);
    give(&mut g, "pusher.wave.018", 1);
    enemy(&mut g, 1900.);
    enemy(&mut g, 2110.);
    for i in 0..2 {
        trigger_rift(&mut g, i, 10 + i as u32);
    }
    g.specialists();
    let radii: Vec<_> = g
        .journal
        .events
        .iter()
        .filter(|e| e.kind == "rift")
        .map(|e| e.amount)
        .collect();
    assert_eq!(radii.len(), 2);
    assert_eq!(radii[0], 100.);
    assert!((radii[1] - 105.).abs() < 0.02);
    let mut samples = vec![];
    for learned in [false, true] {
        let mut g = fixture(6);
        if learned {
            give(&mut g, "pusher.boss.003", 1);
        }
        enemy(&mut g, 1900.);
        g.enemies[0].hp = 100.;
        for i in 1..=2 {
            g.tick = i;
            trigger_rift(&mut g, 0, 10 + i);
            let hp = g.enemies[0].hp;
            g.specialists();
            samples.push(hp - g.enemies[0].hp);
        }
    }
    assert_eq!(samples[0], samples[2]);
    assert!(
        samples[1] > 0. && (samples[3] - 1.1 * samples[1]).abs() < 0.0001,
        "{samples:?}"
    );
}
#[test]
fn instant_reload_can_succeed_or_fail() {
    let mut successes = 0;
    for seed in 1..=16 {
        let mut g = fixture(7);
        g.rng = StdRng::seed_from_u64(seed);
        give(&mut g, "patcher.wave.007", 5);
        let p = g.players.get_mut(&1).unwrap();
        p.ammo = 1;
        p.control.press = true;
        g.specialists();
        let p = &g.players[&1];
        if p.reload == 0 {
            assert_eq!(p.ammo, p.magazine());
            successes += 1;
        } else {
            assert_eq!(p.ammo, 0);
        }
    }
    assert!(successes > 0 && successes < 16);
}
#[test]
fn transfer_cloud_and_wall_have_distinct_triggers() {
    for skill in [0, 63, 64, 66] {
        let mut g = fixture(7);
        give(&mut g, "patcher.wave.053", 1);
        if skill != 0 {
            give(&mut g, &format!("patcher.wave.{skill:03}"), 1);
        }
        enemy(&mut g, 1900.);
        let outbreak =
            infection::Outbreak::launch(&g.players[&1], 1, &mut g.enemies[0], &mut g.journal, 1.);
        g.field.outbreaks.push(outbreak);
        if skill == 64 || skill == 0 {
            wall(&mut g, 1940.);
        } else {
            g.enemies[0].hp = 0.;
        }
        enemy(&mut g, 2000.);
        g.spatial.rebuild(&g.enemies);
        g.tick = 2;
        g.spread();
        assert_eq!(
            g.enemies[1].hp,
            if matches!(skill, 63 | 66) {
                9998.
            } else {
                10000.
            }
        );
        // Only a cloud can infect a new target after all carriers are gone.
        if matches!(skill, 63 | 66) {
            g.enemies[1].hp = 0.;
            enemy(&mut g, 1800.);
            g.spatial.rebuild(&g.enemies);
        }
        g.tick = 12;
        g.spread();
        let hp = g.enemies.last().unwrap().hp;
        assert_eq!(
            hp,
            if matches!(skill, 64 | 66) {
                9998.
            } else {
                10000.
            }
        );
        g.tick = 1 + 4 * HZ;
        g.spread();
        assert!(g.field.outbreaks.is_empty());
    }
}
#[test]
fn reagents_and_mutations_modify_distinct_factors() {
    let mut g = fixture(7);
    for k in ["patcher.wave.026", "patcher.wave.075", "patcher.boss.007"] {
        give(&mut g, k, 1);
    }
    enemy(&mut g, 1900.);
    let e = &mut g.enemies[0];
    e.condition.mutations = 10;
    assert_eq!(e.drug(&g.players[&1], 1, 1.), 1.);
    assert!((e.condition.armor(1) - 0.835).abs() < 0.0001);
    give(&mut g, "patcher.wave.024", 1);
    assert!((g.enemies[0].drug(&g.players[&1], 2, 1.) - 1.6).abs() < 0.0001);
}
#[test]
fn rewind_restores_only_unexpired_historical_tonic() {
    for learned in [false, true] {
        let mut g = fixture(7);
        if learned {
            give(&mut g, "patcher.wave.091", 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.stats.tonic.until = 1 + HZ;
        p.stats.tonic.expires[2] = 1 + HZ;
        p.stats.tonic.armor = 8.;
        g.specialists();
        g.players.get_mut(&1).unwrap().stats.tonic = Default::default();
        for t in 2..=4 * HZ + 1 {
            g.tick = t;
            g.players.get_mut(&1).unwrap().shift = t == 4 * HZ + 1;
            g.specialists();
        }
        let p = &g.players[&1];
        assert_eq!(p.shift_until, g.tick + 8 * HZ);
        assert_eq!(p.stats.tonic.armor, if learned { 8. } else { 0. });
        assert_eq!(p.stats.tonic.until, if learned { g.tick + HZ } else { 0 });
    }
}

#[test]
fn renewable_barriers_stack_by_source_and_recharge_only_missing_points() {
    let mut g = fixture(2);
    give(&mut g, "context.wave.053", 1);
    give(&mut g, "common.boss.007", 1);
    for t in 1..=48 * HZ {
        g.tick = t;
        g.support();
        g.before_combat();
    }
    let p = g.players.get_mut(&1).unwrap();
    assert_eq!(p.protection.shield, 48.);
    let lost = p.hit(g.tick, 11.4);
    assert!((lost - 10.).abs() < 0.001);
    let balances = json!(&p.barriers);
    assert_eq!(balances["buffer"], 28.);
    assert!((balances["aura"].as_f64().unwrap() - 10.).abs() < 0.001);
    p.replenish(Source::Buffer, 28.);
    assert!((p.protection.shield - 38.).abs() < 0.001);
    p.replenish(Source::Aura, 20.);
    assert_eq!(p.protection.shield, 48.);
    p.replenish(Source::Generator, 50000.);
    assert_eq!(p.protection.shield, 50048.);
    p.hit(g.tick, 100000.);
    assert!(p.barriers.empty() && p.protection.shield == 0.);
}

#[test]
fn excess_healing_caps_are_local_and_independent() {
    let mut g = fixture(2);
    give(&mut g, "context.boss.011", 1);
    let p = g.players.get_mut(&1).unwrap();
    p.replenish(Source::Generator, 100.);
    for _ in 0..1000 {
        p.restore(10.);
        p.convert(Source::HealthReserve, 12.);
        p.convert(Source::MedicalSurplus, 15.);
        p.convert(Source::Beam, 2.);
    }
    assert_eq!(p.protection.shield, 100. + 4. * 70.);
    assert_eq!(json!(&p.barriers)["protective_surplus"], 70.);
}

#[test]
fn distant_boss_cannot_inherit_mutations_outside_radius() {
    let mut g = fixture(7);
    give(&mut g, "patcher.boss.013", 1);
    for x in [1880., 2130., 2131.] {
        enemy(&mut g, x);
    }
    g.enemies[0].condition.mutations = 2;
    g.enemies[0].hp = 0.;
    g.enemies[2].boss = true;
    g.transfer_mutations();
    assert_eq!(g.enemies[1].condition.mutations, 2);
    assert_eq!(g.enemies[2].condition.mutations, 0);
}

fn finish_volley(g: &mut Game) {
    for _ in 0..50 {
        if g.field.agent_shots.is_empty() {
            return;
        }
        g.tick += 1;
        g.agent_shots();
    }
    assert!(g.field.agent_shots.is_empty());
}

#[test]
fn agent_round_can_miss_or_be_stopped_by_a_wall() {
    for dodge in [true, false] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.050", 1);
        enemy(&mut g, 2100.);
        place(&mut g, 0, 100.);
        assert_eq!(g.field.agent_shots.len(), 1);
        assert!(g.field.plasma.is_empty());
        if dodge {
            g.enemies[0].y += 100.;
        } else {
            wall(&mut g, 1990.);
        }
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, 10000.);
        assert!(g.field.plasma.is_empty());
    }
}

#[test]
fn piercing_contacts_are_ordered_once_per_target_and_independent_of_the_shooter() {
    let mut g = fixture(3);
    give(&mut g, "orchestrator.wave.014", 1);
    give(&mut g, "orchestrator.wave.050", 1);
    for x in [2200., 2100., 2000.] {
        enemy(&mut g, x);
    }
    place(&mut g, 0, 100.);
    g.field.units.clear();
    finish_volley(&mut g);
    assert_eq!(g.enemies[0].hp, 10000.);
    assert_eq!(g.enemies[1].hp, 9988.);
    assert_eq!(g.enemies[2].hp, 9988.);
    assert_eq!(g.field.plasma.len(), 2);
    assert!(g.field.plasma.values().all(|n| *n == 1));
}

#[test]
fn formation_bonuses_count_only_regular_places_for_health_and_fire() {
    for (talent, multiplier) in [
        ("orchestrator.boss.002", 1.10f32),
        ("orchestrator.boss.006", 2.50f32),
    ] {
        for specials in [false, true] {
            let mut g = fixture(3);
            give(&mut g, talent, 1);
            place(&mut g, 0, 100.);
            g.tick += 1;
            place(&mut g, 0, 125.);
            let standard: Vec<_> = g.field.units.iter().map(|u| u.id).collect();
            assert_eq!(standard.len(), 2);
            if specials {
                give(&mut g, "orchestrator.boss.010", 1);
                give(&mut g, "orchestrator.boss.011", 1);
            }
            enemy(&mut g, 2190.);
            g.players.get_mut(&1).unwrap().control.press = false;
            g.tick += 1;
            g.specialists();
            assert_eq!(g.field.units.len(), if specials { 5 } else { 2 });
            for u in g.field.units.iter().filter(|u| standard.contains(&u.id)) {
                assert!(
                    (u.max_hp - 100. * multiplier).abs() < 0.001,
                    "{talent}, specials={specials}, HP {}",
                    u.max_hp
                );
                let shot = g
                    .field
                    .agent_shots
                    .iter()
                    .find(|s| serde_json::to_value(s).unwrap()["agent"] == u.id)
                    .unwrap();
                assert!(
                    (shot.damage() - 12. * multiplier).abs() < 0.001,
                    "{talent}, specials={specials}, raw damage {}",
                    shot.damage()
                );
            }
        }
    }
}

#[test]
fn compiler_measures_real_stride_and_turn_with_each_stance() {
    fn sample(
        fire: bool,
        secondary: bool,
        shift: bool,
        mobility: u32,
        freedom: bool,
    ) -> (f32, f32) {
        let mut g = fixture(4);
        give(&mut g, "compiler.wave.047", mobility);
        if freedom {
            give(&mut g, "compiler.wave.057", 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.dir = [1., 0.];
        p.control.aim = 1.;
        p.fire = fire;
        p.secondary = secondary;
        p.shift = shift;
        let x = p.x;
        g.abilities();
        let p = &g.players[&1];
        (
            (p.x - x) / (SPEED[4] / HZ as f32),
            p.angle / (std::f32::consts::TAU / HZ as f32),
        )
    }
    let assert_stance = |actual: (f32, f32), expected: (f32, f32)| {
        assert!(
            (actual.0 - expected.0).abs() < 0.0001,
            "stride {actual:?} != {expected:?}"
        );
        assert!(
            (actual.1 - expected.1).abs() < 0.0001,
            "turn {actual:?} != {expected:?}"
        );
    };
    assert_stance(sample(false, false, false, 0, false), (1., 1.));
    assert_stance(sample(true, false, false, 0, false), (0.25, 0.25));
    assert_stance(sample(true, false, true, 0, false), (1., 1.));
    assert_stance(sample(false, true, true, 0, false), (0.1, 0.1));
    assert_stance(sample(false, true, false, 0, true), (0.1, 0.1));
    assert_stance(sample(false, true, true, 0, true), (1., 1.));
    for (level, expected) in [(0, 0.1), (1, 1. / 6.), (2, 0.2), (3, 0.22)] {
        assert_stance(sample(false, true, false, level, false), (expected, 0.1));
    }
}

#[test]
fn compiler_launch_levels_shorten_real_windup_or_accelerate_instant_energy() {
    for (level, delayed_tick) in [(0, 30), (1, 24), (7, 11), (1000, 2)] {
        for instant in [false, true] {
            let mut g = fixture(4);
            enemy(&mut g, 2010.);
            if level > 0 {
                g.lab_level(1, 1, "compiler.wave.037", level, true).unwrap();
            }
            if instant {
                give(&mut g, "compiler.wave.038", 1);
            }
            g.players.get_mut(&1).unwrap().fire = true;
            let expected_tick = if instant { 1 } else { delayed_tick };
            for tick in 1..expected_tick {
                g.tick = tick;
                g.specialists();
                assert_eq!(g.enemies[0].hp, 10000.);
            }
            g.tick = expected_tick;
            g.specialists();
            let energy = if instant {
                ((1. + 0.3 * level as f32) / 128.).min(1.)
            } else {
                0.
            };
            assert!((g.players[&1].kit.power - energy).abs() < 0.00001);
            assert!((10000. - g.enemies[0].hp - 10. * (1. + energy)).abs() < 0.001);
        }
    }
}

#[test]
fn compiler_damage_records_start_ramp_and_secondary_tick_rate() {
    let damage = |secondary: bool, ticks: u32| {
        let mut g = fixture(4);
        enemy(&mut g, 2010.);
        let p = g.players.get_mut(&1).unwrap();
        p.fire = !secondary;
        if secondary {
            p.kit.active = ticks + 1;
        }
        let mut hits = vec![];
        for tick in 1..=ticks {
            g.tick = tick;
            let hp = g.enemies[0].hp;
            g.specialists();
            let lost = hp - g.enemies[0].hp;
            if lost > 0. {
                hits.push((tick, lost));
            }
        }
        hits
    };
    let primary = damage(false, 166);
    assert_eq!(primary.len(), 18);
    for (i, (tick, amount)) in primary.into_iter().enumerate() {
        assert_eq!(tick, 30 + 8 * i as u32);
        assert!(
            (amount - (10. + 0.625 * i as f32).min(20.)).abs() < 0.001,
            "tick {tick}: damage {amount}"
        );
    }
    let alt = damage(true, 64);
    assert_eq!(alt, (0..8).map(|i| (1 + 8 * i, 50.)).collect::<Vec<_>>());
}

#[test]
fn compiler_refill_uses_finite_capacity_or_adds_exactly_one_base_unit() {
    for (unlimited, refill, expected) in [
        (false, false, 0.375),
        (false, true, 1.5),
        (true, false, 0.375),
        (true, true, 1.375),
    ] {
        let mut g = fixture(4);
        enemy(&mut g, 2010.);
        give(&mut g, "compiler.wave.035", 2);
        if unlimited {
            give(&mut g, "compiler.boss.001", 1);
        }
        if refill {
            give(&mut g, "compiler.wave.051", 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.kit.power = 0.375;
        p.secondary = true;
        g.abilities(); // The input stage opens the alternate attack.
        g.specialists();
        assert_eq!(10000. - g.enemies[0].hp, 50., "ПКМ still hits normally");
        assert_eq!(
            g.players[&1].kit.power, expected,
            "unlimited={unlimited}, refill={refill}"
        );
    }
}

#[test]
fn compiler_unlimited_energy_builds_linearly_and_retention_requires_a_source() {
    for (unlimited, retain, expected) in [(false, false, 1.), (true, false, 2.), (true, true, 2.)] {
        let mut g = fixture(4);
        enemy(&mut g, 2010.);
        give(&mut g, "compiler.wave.038", 1);
        if unlimited {
            give(&mut g, "compiler.boss.001", 1);
        }
        if retain {
            give(&mut g, "compiler.boss.005", 1);
        }
        g.players.get_mut(&1).unwrap().fire = true;
        for tick in 1..=4 * HZ {
            g.tick = tick;
            let prior = g.enemies[0].hp;
            g.specialists();
            if [1, 129, 249].contains(&tick) {
                let ramp = tick as f32 / (2 * HZ) as f32;
                let power = if unlimited { ramp } else { ramp.min(1.) };
                assert!((prior - g.enemies[0].hp - 10. * (1. + power)).abs() < 0.001);
            }
        }
        assert_eq!(g.players[&1].kit.power, expected);
        let point = g.enemies[0].hp;
        g.players.get_mut(&1).unwrap().fire = false;
        for tick in 4 * HZ + 1..=6 * HZ {
            g.tick = tick;
            g.specialists();
        }
        assert_eq!(g.enemies[0].hp, point);
        assert_eq!(g.players[&1].kit.power, if retain { expected } else { 0. });
        g.players.get_mut(&1).unwrap().fire = true;
        g.tick += 1;
        g.specialists();
        let recovered = if retain { expected } else { 0. };
        assert!((point - g.enemies[0].hp - 10. * (1. + recovered + 1. / 128.)).abs() < 0.001);
    }
}

#[test]
fn compiler_frequency_focus_and_heavy_build_have_independent_outputs() {
    for (rate, focus, heavy, expected_damage, expected_width) in [
        (0, false, false, 10.078125, 16.),
        (26, false, false, 31.040625, 16.),
        (0, true, false, 17.636719, 11.2),
        (0, false, true, 25.195313, 24.),
        (26, true, true, 135.80273, 16.8),
    ] {
        let mut g = fixture(4);
        enemy(&mut g, 2010.);
        give(&mut g, "compiler.wave.038", 1);
        for (on, key) in [(focus, "compiler.wave.059"), (heavy, "compiler.wave.063")] {
            if on {
                give(&mut g, key, 1);
            }
        }
        if rate > 0 {
            g.lab_level(1, 1, "common.shop.021", rate, false).unwrap();
        }
        g.players.get_mut(&1).unwrap().fire = true;
        let mut hits = vec![];
        for tick in 1..=9 {
            g.tick = tick;
            let prior = g.enemies[0].hp;
            g.specialists();
            let lost = prior - g.enemies[0].hp;
            if lost > 0. {
                hits.push((tick, lost));
            }
        }
        assert_eq!(
            hits.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(),
            [1, 9]
        );
        assert!((hits[0].1 - expected_damage).abs() < 0.002, "{hits:?}");
        let line = g
            .field
            .lines
            .iter()
            .find(|line| line.kind == "beam" && line.until == 10)
            .unwrap();
        assert!((line.width - expected_width).abs() < 0.001);
        let x = g.players[&1].x;
        g.players.get_mut(&1).unwrap().dir = [1., 0.];
        g.abilities();
        let stride = (g.players[&1].x - x) / (SPEED[4] / HZ as f32);
        assert!((stride - if heavy { 0.125 } else { 0.25 }).abs() < 0.0001);
    }
}

#[test]
fn agent_cadence_keeps_multiple_volleys_per_tick_without_banking() {
    for (tonic, expected) in [(0., 2), (63., 96), (127., 192)] {
        let mut g = fixture(3);
        // The Patcher's dose belongs to the actual recipient, not the
        // owner. A separate owner dose must not affect this firing clock.
        g.players.get_mut(&1).unwrap().stats.tonic.rate = 127.;
        place(&mut g, 0, 100.);
        g.field.units[0].clinic.tonic.rate = tonic;
        g.players.get_mut(&1).unwrap().control.press = false;
        // A missing target must not bank the time of multiple seconds.
        for _ in 0..2 * HZ {
            g.tick += 1;
            g.specialists();
        }
        enemy(&mut g, 2120.);
        let first = g.next;
        for _ in 0..HZ {
            g.tick += 1;
            g.specialists();
        }
        assert_eq!(g.next - first, expected, "tonic={tonic}");
    }
}

#[test]
fn plasma_transfer_obeys_the_recipient_cap_without_copying() {
    for (transfer, saturation, unlimited, expected) in [
        (false, 0, 0, 45),
        (true, 0, 0, 50),
        (true, 1, 0, 100),
        (true, 1, 1, 125),
    ] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.050", 1);
        if transfer {
            give(&mut g, "orchestrator.wave.060", 1);
        }
        if saturation > 0 {
            give(&mut g, "orchestrator.wave.051", saturation);
        }
        if unlimited > 0 {
            give(&mut g, "orchestrator.wave.053", unlimited);
        }
        for x in [1990., 2010., 2050., 2250.] {
            enemy(&mut g, x);
        }
        let targets: Vec<_> = g.enemies.iter().map(|e| e.id).collect();
        for (i, stacks) in [40, 40, 45].into_iter().enumerate() {
            g.field.plasma.insert(targets[i], stacks);
        }
        for donor in &mut g.enemies[..2] {
            donor.hp = 0.;
        }
        g.tick = 1;
        g.plasma();
        assert_eq!(
            g.field.plasma,
            [(targets[2], expected)].into_iter().collect(),
            "saturation={saturation}, unlimited={unlimited}"
        );
        g.tick = 2;
        g.plasma();
        assert_eq!(
            g.field.plasma,
            [(targets[2], expected)].into_iter().collect()
        );
        g.enemies[2].hp = 0.;
        g.tick = 3;
        g.plasma();
        let expected = if transfer {
            [(targets[3], expected)].into_iter().collect()
        } else {
            BTreeMap::new()
        };
        assert_eq!(g.field.plasma, expected);
    }
}

#[test]
fn fifth_shot_has_its_own_plasma_and_direct_damage() {
    let mut g = fixture(3);
    give(&mut g, "orchestrator.wave.013", 4);
    for k in [
        "orchestrator.wave.049",
        "orchestrator.wave.050",
        "orchestrator.wave.061",
    ] {
        give(&mut g, k, 1);
    }
    enemy(&mut g, 2100.);
    place(&mut g, 0, 100.);
    let view = g.snapshot();
    let shots = view["field"]["agent_shots"].as_array().unwrap();
    assert_eq!(shots.len(), 5);
    assert_eq!(shots[0]["layers"], 1);
    assert_eq!(shots[4]["layers"], 2);
    assert_eq!(shots[4]["r"], 4.5);
    finish_volley(&mut g);
    assert_eq!(g.enemies[0].hp, 10000. - (4. + 3.) * 12.);
    assert_eq!(g.field.plasma[&g.enemies[0].id], 6);
}

#[test]
fn saboteur_applies_area_effect_only_at_impact() {
    let mut g = fixture(3);
    for k in ["orchestrator.wave.003", "orchestrator.wave.048"] {
        give(&mut g, k, 1);
    }
    for x in [2100., 2170., 2300.] {
        enemy(&mut g, x);
    }
    place(&mut g, 3, 100.);
    assert_eq!(g.field.units[0].max_hp, 90.);
    assert_eq!(g.enemies[0].condition.output(g.tick), 1.);
    finish_volley(&mut g);
    assert_eq!(g.enemies[0].hp, 9985.);
    for e in &g.enemies[..2] {
        assert_eq!(e.condition.output(g.tick), 0.9);
        assert_eq!(e.condition.interval(g.tick, 90), 100);
        assert_eq!(e.condition.output(g.tick + 3 * HZ), 1.);
    }
    assert_eq!(g.enemies[2].condition.output(g.tick), 1.);
}

#[test]
fn heavy_strike_is_immediate_and_new_wave_clears_projectiles() {
    let mut g = fixture(3);
    give(&mut g, "orchestrator.wave.001", 1);
    enemy(&mut g, 1950.);
    place(&mut g, 1, 100.);
    assert_eq!(g.enemies[0].hp, 9955.);
    assert!(g.field.agent_shots.is_empty());
    place(&mut g, 0, 100.);
    assert_eq!(g.field.agent_shots.len(), 1);
    g.field.new_wave();
    assert!(g.field.agent_shots.is_empty());
}

#[test]
fn army_experience_grows_real_damage_and_health_only_at_each_thirtieth_kill() {
    fn hit(g: &mut Game, hp: f32) -> f32 {
        g.enemies.clear();
        enemy(g, 1960.);
        g.enemies[0].hp = hp;
        for _ in 0..2 * HZ {
            g.tick += 1;
            g.specialists();
            if g.enemies[0].hp < hp {
                return hp - g.enemies[0].hp;
            }
        }
        panic!("no actual agent hit");
    }

    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.boss.007", 1);
        }
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.len(), 1);
        for kills in 0..=60 {
            assert_eq!(g.players[&1].army.kills, kills);
            if [0, 29, 30, 59, 60].contains(&kills) {
                let damage = hit(&mut g, 100.);
                assert_eq!(g.players[&1].army.kills, kills);
                let scale = 1.
                    + if learned {
                        0.05 * (kills / 30) as f32
                    } else {
                        0.
                    };
                assert!((damage - 12. * scale).abs() < 0.001);
                assert!((g.field.units[0].max_hp - 100. * scale).abs() < 0.001);
            }
            if kills < 60 {
                assert_eq!(hit(&mut g, 1.), 1.);
                assert_eq!(g.players[&1].army.kills, kills + 1);
            }
        }
    }
}

#[test]
fn agent_echo_probability_counts_only_real_bolts_without_recursive_echoes() {
    for learned in [false, true] {
        let mut echoes = 0;
        for seed in 22000..22512 {
            let mut g = fixture(3);
            if learned {
                give(&mut g, "orchestrator.wave.021", 1);
            }
            g.rng = StdRng::seed_from_u64(seed);
            enemy(&mut g, 1960.);
            g.enemies[0].hp = 100.;
            place(&mut g, 0, 100.);
            for t in 2..16 {
                g.tick = t;
                g.specialists();
            }
            match 100. - g.enemies[0].hp {
                12. => {}
                24. => echoes += 1,
                n => panic!("unexpected number of effective bolts: {n} damage"),
            }
        }
        if learned {
            assert!((57..=97).contains(&echoes), "echoes={echoes}");
        } else {
            assert_eq!(echoes, 0);
        }
        println!("ORCHESTRATOR_ECHO learned={learned} trials=512 extra={echoes}");
    }
}

#[test]
fn wounds_only_accelerate_agent_fire_below_thirty_percent() {
    for (learned, hp, gap_min, gap_max) in [
        (false, 29., 42, 43),
        (true, 30., 42, 43),
        (true, 29., 21, 22),
    ] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.wave.016", 1);
        }
        place(&mut g, 0, 100.);
        g.field.units[0].hp = hp;
        enemy(&mut g, 1960.);
        let mut ticks = vec![];
        for t in 2..161 {
            g.tick = t;
            let before = g.enemies[0].hp;
            g.specialists();
            if g.enemies[0].hp < before {
                assert_eq!(before - g.enemies[0].hp, 12.);
                ticks.push(t);
            }
        }
        assert!(ticks.len() >= 3);
        let stable = ticks
            .windows(2)
            .all(|p| (gap_min..=gap_max).contains(&(p[1] - p[0])));
        assert!(stable, "learned={learned} hp={hp} hits={ticks:?}");
        println!("ORCHESTRATOR_WOUNDS learned={learned} hp={hp} hits={ticks:?}");
    }
}

#[test]
fn autonomous_agent_repair_and_fatal_hit_heal_have_separate_triggers() {
    for level in [0, 1, 3, 5] {
        let mut g = fixture(3);
        if level > 0 {
            give(&mut g, "orchestrator.wave.017", level);
        }
        place(&mut g, 0, 100.);
        g.field.units[0].hp = 50.;
        g.tick = HZ - 1;
        g.specialists();
        assert_eq!(g.field.units[0].hp, 50.);
        g.tick = HZ;
        g.specialists();
        assert!((g.field.units[0].hp - (50. + 2. * level as f32)).abs() < 0.001);
        g.tick = 2 * HZ;
        g.specialists();
        assert!((g.field.units[0].hp - (50. + 4. * level as f32)).abs() < 0.001);
    }
    for level in [0, 1, 2, 3] {
        for fatal in [false, true] {
            let mut g = fixture(3);
            if level > 0 {
                give(&mut g, "orchestrator.wave.018", level);
            }
            place(&mut g, 0, 100.);
            g.field.units[0].hp = 30.;
            enemy(&mut g, 1960.);
            g.enemies[0].hp = if fatal { 1. } else { 100. };
            for t in 2..16 {
                g.tick = t;
                g.specialists();
            }
            assert_eq!(g.enemies[0].hp, if fatal { 0. } else { 88. });
            let expected = 30. + if fatal { 20. * level as f32 } else { 0. };
            assert!((g.field.units[0].hp - expected).abs() < 0.001);
        }
    }
}

#[test]
fn medical_agents_apply_real_health_thresholds_and_shared_care() {
    for (medic, level, improved, hp, expected) in [
        (false, 0, false, 60., 60.),
        (true, 0, false, 60., 64.),
        (true, 3, false, 60., 70.),
        (true, 0, true, 35., 43.),
        (true, 0, true, 36., 40.),
        (true, 0, false, 35., 39.),
    ] {
        let mut g = fixture(3);
        if medic {
            give(&mut g, "orchestrator.wave.022", 1);
            give(&mut g, "orchestrator.wave.023", level);
        }
        if improved {
            give(&mut g, "orchestrator.wave.025", 1);
        }
        place(&mut g, 0, 100.);
        g.players.get_mut(&1).unwrap().hp = hp;
        g.tick = HZ - 1;
        g.army_support();
        assert_eq!(g.players[&1].hp, hp);
        g.tick = HZ;
        g.army_support();
        assert_eq!(g.players[&1].hp, expected);
        g.scoreboard();
        assert_eq!(g.players[&1].stats.score.healed, f64::from(expected - hp));
    }
    for shared in [false, true] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.022", 1);
        give(&mut g, "orchestrator.wave.023", 3);
        if shared {
            give(&mut g, "orchestrator.wave.024", 1);
        }
        place(&mut g, 0, 100.);
        place(&mut g, 0, 150.);
        assert_eq!(g.field.units.len(), 2);
        g.field.units[0].hp = 50.;
        g.tick = HZ;
        g.army_support();
        assert_eq!(g.field.units[0].hp, if shared { 60. } else { 50. });
        assert_eq!(g.field.units[1].hp, 100.);
    }
}

#[test]
fn medical_agents_revive_a_downed_player_and_bank_only_surplus_healing() {
    for learned in [false, true] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.022", 1);
        if learned {
            give(&mut g, "orchestrator.wave.026", 1);
            give(&mut g, "orchestrator.wave.027", 1);
        }
        place(&mut g, 0, 100.);
        g.players.get_mut(&1).unwrap().hp = 88.;
        g.tick = HZ;
        g.army_support();
        assert_eq!(g.players[&1].hp, 90.);
        assert_eq!(
            g.players[&1].protection.shield,
            if learned { 2. } else { 0. }
        );
        g.players.get_mut(&1).unwrap().hit(g.tick, 1000.);
        assert_eq!(g.players[&1].hp, 0.);
        assert!(g.players[&1].downed_until > g.tick);
        for t in HZ + 1..4 * HZ {
            g.tick = t;
            g.army_support();
        }
        assert_eq!(g.players[&1].hp, 0.);
        g.tick = 4 * HZ;
        g.army_support();
        assert!((g.players[&1].hp - if learned { 27. } else { 0. }).abs() < 0.001);
        assert_eq!(g.players[&1].downed_until == 0, learned);
    }
}

#[test]
fn army_interception_removes_only_real_nearby_hostile_rounds_on_cadence() {
    for (enabled, haste, channels, first, second) in [
        (false, 0, 0, 0, 0),
        (true, 0, 0, 1, 38),
        (true, 1, 0, 1, 32),
        (true, 3, 0, 1, 24),
        (true, 0, 2, 3, 38),
        (true, 0, 5, 6, 38),
    ] {
        let mut g = fixture(3);
        if enabled {
            give(&mut g, "orchestrator.wave.028", 1);
            give(&mut g, "orchestrator.wave.029", haste);
            give(&mut g, "orchestrator.wave.030", channels);
        }
        place(&mut g, 0, 100.);
        let (x, y) = (g.field.units[0].x, g.field.units[0].y);
        g.tick = 10;
        for id in 100..114 {
            g.bullets.push(Bullet {
                id,
                owner: 25,
                kind: if id == 112 { "bullet" } else { "hostile" },
                x: x + if id == 113 { 101. } else { 75. },
                y,
                r: 4.,
                vx: -250.,
                vy: 0.,
                expires: HZ * 10,
                flight: Default::default(),
                ignore: None,
            });
        }
        g.army_support();
        assert_eq!(g.bullets.len(), 14 - first);
        if enabled {
            g.tick += second - 1;
            g.army_support();
            assert_eq!(g.bullets.len(), 14 - first);
            g.tick += 1;
            g.army_support();
            assert_eq!(g.bullets.len(), 14 - 2 * first);
        }
        assert!(g.bullets.iter().any(|b| b.id == 112));
        assert!(g.bullets.iter().any(|b| b.id == 113));
    }
}

#[test]
fn army_barriers_absorb_actual_hits_and_refresh_without_stacking() {
    for (level, boosted, shield) in [
        (0, false, 0_f32),
        (1, false, 20.),
        (3, false, 60.),
        (5, false, 100.),
        (1, true, 30.),
    ] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.031", level);
        if boosted {
            give(&mut g, "orchestrator.wave.038", 1);
        }
        place(&mut g, 0, 100.);
        g.tick = 3 * HZ - 1;
        g.army_support();
        assert_eq!(g.players[&1].protection.shield, 0.);
        g.tick = 3 * HZ;
        g.army_support();
        assert_eq!(g.players[&1].protection.shield, shield);
        let player = g.players.get_mut(&1).unwrap();
        let hp = player.hp;
        player.hit(g.tick, 10.6);
        assert!((player.protection.shield - (shield - 10.).max(0.)).abs() < 0.001);
        assert!((player.hp - if level == 0 { hp - 10. } else { hp }).abs() < 0.001);
        assert!(g.players[&1].hp > 0.);
        for t in [6 * HZ, 9 * HZ] {
            g.tick = t;
            g.army_support();
            assert_eq!(g.players[&1].protection.shield, shield);
        }
    }
}

#[test]
fn army_escort_armour_and_bodyguard_change_actual_damage() {
    for (level, bodyguard, escorted) in [
        (0, false, true),
        (1, false, true),
        (3, false, true),
        (5, false, true),
        (0, true, true),
        (3, true, true),
        (3, true, false),
    ] {
        let mut g = room("campus", Mode::Sandbox, 2);
        let owner = g.players.get_mut(&1).unwrap();
        owner.class = Some(3);
        owner.spawn([1800., 2050.]);
        let ally = g.players.get_mut(&2).unwrap();
        ally.class = Some(0);
        ally.spawn([1925., 2050.]);
        g.enemies.clear();
        g.tick = 1;
        give(&mut g, "orchestrator.wave.032", level);
        if bodyguard {
            give(&mut g, "orchestrator.wave.033", 1);
        }
        place(&mut g, 0, 100.);
        for t in 2..=if escorted { 3 } else { 2 } {
            g.tick = t;
            g.players.get_mut(&1).unwrap().control.action = Some(Action::Cycle);
            g.specialists();
        }
        assert_eq!(g.players[&1].kit.order, if escorted { 2 } else { 1 });
        g.army_support();
        let ally = g.players.get_mut(&2).unwrap();
        let hp = ally.hp;
        let guard = bodyguard && escorted;
        let armor = 10. + if escorted { 8. * level as f32 } else { 0. };
        let expected = 4000. * if guard { 0.75 } else { 1. } / (100. + armor);
        ally.hit(g.tick, 40.);
        assert!((hp - ally.hp - expected).abs() < 0.001);
        g.unit_deaths();
        assert_eq!(g.field.units[0].hp, if guard { 90. } else { 100. });
    }
}

fn army_module_fixture(key: &str, level: u32) -> Game {
    let mut g = room("campus", Mode::Sandbox, 2);
    let owner = g.players.get_mut(&1).unwrap();
    owner.class = Some(3);
    owner.spawn([1800., 2050.]);
    let ally = g.players.get_mut(&2).unwrap();
    ally.class = Some(0);
    ally.spawn([1925., 2050.]);
    g.enemies.clear();
    g.tick = 1;
    give(&mut g, key, level);
    place(&mut g, 0, 100.);
    assert_eq!(g.field.units.len(), 1);
    g
}

#[test]
fn army_damage_module_changes_an_allied_projectile() {
    let mut damages = vec![];
    for level in [0, 1, 3, 5] {
        let mut g = army_module_fixture("orchestrator.wave.034", level);
        enemy(&mut g, 2015.);
        g.spatial.rebuild(&g.enemies);
        g.players.get_mut(&2).unwrap().fire = true;
        g.tick = 2;
        g.army_support();
        g.before_combat();
        g.abilities();
        assert_eq!(g.bullets.iter().filter(|b| b.owner == 2).count(), 1);
        g.players.get_mut(&2).unwrap().fire = false;
        for t in 2..18 {
            g.tick = t;
            g.projectiles();
        }
        let damage = 10000. - g.enemies[0].hp;
        assert!(damage > 0.);
        damages.push(damage);
    }
    for (level, damage) in [0, 1, 3, 5].into_iter().zip(&damages) {
        let expected = damages[0] * (1. + 0.1 * level as f32);
        assert!(
            (damage - expected).abs() < 0.005,
            "rank {level}: {damage} HP, expected {expected}"
        );
    }
}

#[test]
fn army_cadence_module_changes_held_allied_fire_at_each_rank() {
    let mut counts = vec![];
    for level in [0, 1, 3, 5] {
        let mut g = army_module_fixture("orchestrator.wave.035", level);
        g.players.get_mut(&2).unwrap().fire = true;
        for t in 2..2 + HZ {
            g.tick = t;
            // Keep the command alive as a real client would while holding fire.
            g.players.get_mut(&2).unwrap().last_input = t;
            g.army_support();
            g.abilities();
        }
        counts.push(g.bullets.iter().filter(|b| b.owner == 2).count());
    }
    assert_eq!(counts, [8, 9, 11, 12]);
}

#[test]
fn army_mobility_and_ability_haste_affect_allied_stride_and_real_cast() {
    for level in [0, 1, 3, 5] {
        let mut g = army_module_fixture("orchestrator.wave.036", level);
        let x = g.players[&2].x;
        g.players.get_mut(&2).unwrap().dir = [1., 0.];
        g.tick = 2;
        g.army_support();
        g.abilities();
        let bonus = 0.08 * level as f32;
        let expected = SPEED[0] / HZ as f32 * (1. + 2. * bonus / (2. + bonus));
        assert!((g.players[&2].x - x - expected).abs() < 0.001);
    }
    let mut base = 0;
    for level in [0, 1, 3, 5] {
        let mut g = army_module_fixture("orchestrator.wave.037", level);
        g.tick = 2;
        g.army_support();
        g.players.get_mut(&2).unwrap().secondary = true;
        g.abilities();
        assert_eq!(g.sweeps.len(), 1);
        let duration = g.players[&2].secondary_until - g.tick;
        if level == 0 {
            assert!(duration > HZ);
            base = duration;
        }
        let expected = (base as f32 / (1. + 0.15 * level as f32)).ceil() as u32;
        assert_eq!(duration, expected);
    }
}

#[test]
fn engineering_agents_restore_real_structures_and_only_below_limit_double() {
    for (enabled, emergency, critical, start, gain) in [
        (false, false, false, 300., 0.),
        (false, true, false, 300., 0.),
        (true, false, false, 300., 20.),
        (true, true, false, 300., 40.),
        (true, true, false, 400., 20.),
        (true, true, true, 300., 0.),
    ] {
        let mut g = army_module_fixture("orchestrator.wave.039", u32::from(enabled));
        if emergency && enabled {
            give(&mut g, "orchestrator.wave.040", 1);
        } else if emergency {
            assert_eq!(
                g.command(
                    1,
                    g.session,
                    Grant {
                        player: 1,
                        talent: "orchestrator.wave.040".into(),
                    },
                ),
                Err("ineligible")
            );
        }
        let helper = g.players.get_mut(&2).unwrap();
        helper.class = Some(5);
        helper.spawn([1800., 2120.]);
        helper.control.cursor = 100.;
        helper.control.press = true;
        g.tick = 2;
        g.specialists();
        let turret = g.field.units.iter_mut().find(|u| u.turret).unwrap();
        let max_hp = turret.max_hp;
        let hp = max_hp * (start / 1000.);
        turret.hp = hp;
        let o = &mut g.objectives[0];
        [o.x, o.y] = [1900., 2200.];
        o.max_hp = 1000.;
        o.hp = start;
        o.critical = critical;
        g.tick = HZ - 1;
        g.army_support();
        assert_eq!(g.objectives[0].hp, start);
        assert_eq!(g.field.units.iter().find(|u| u.turret).unwrap().hp, hp);
        g.tick = HZ;
        g.army_support();
        assert_eq!(g.objectives[0].hp, start + gain);
        let unit_gain = if !enabled {
            0.
        } else if emergency && start < 400. {
            0.04 * max_hp
        } else {
            0.02 * max_hp
        };
        let turret = g.field.units.iter_mut().find(|u| u.turret).unwrap();
        assert!((turret.hp - hp - unit_gain).abs() < 0.001);
        let old_hp = turret.hp;
        turret.x += 620.;
        let old_objective_hp = g.objectives[0].hp;
        g.objectives[0].x += 620.;
        g.tick = 2 * HZ;
        g.army_support();
        assert_eq!(g.objectives[0].hp, old_objective_hp);
        assert_eq!(g.field.units.iter().find(|u| u.turret).unwrap().hp, old_hp);
    }
}

#[test]
fn super_support_amplifies_actual_ally_healing_barrier_and_all_numeric_modules() {
    for learned in [false, true] {
        let mut g = army_module_fixture("orchestrator.wave.031", 1);
        for key in [
            "orchestrator.wave.022",
            "orchestrator.wave.034",
            "orchestrator.wave.035",
            "orchestrator.wave.036",
            "orchestrator.wave.037",
        ] {
            give(&mut g, key, 1);
        }
        if learned {
            give(&mut g, "orchestrator.wave.038", 1);
        }
        let amp = if learned { 1.5 } else { 1. };
        g.tick = 3 * HZ;
        g.players.get_mut(&2).unwrap().hp = 60.;
        g.army_support();
        let ally = &g.players[&2];
        assert_eq!(ally.hp, 60. + 4. * amp);
        assert_eq!(ally.protection.shield, 20. * amp);
        assert!((ally.offense(false).ordinary - (1. + 0.1 * amp)).abs() < 0.001);
        assert!((ally.rate() - (1. + 0.1 * amp)).abs() < 0.001);
        let x = ally.x;
        let move_bonus = 0.08 * amp;
        let step = SPEED[0] / HZ as f32 * (1. + 2. * move_bonus / (2. + move_bonus));
        let p = g.players.get_mut(&2).unwrap();
        p.dir = [1., 0.];
        p.secondary = true;
        p.last_input = g.tick;
        g.abilities();
        assert_eq!(g.sweeps.len(), 1);
        assert!((g.players[&2].x - x - step).abs() < 0.001);
        let want = (640. / (1. + 0.15 * amp)).ceil() as u32;
        assert_eq!(g.players[&2].secondary_until - g.tick, want);
    }
}

#[test]
fn assault_frenzy_requires_a_real_kill_and_returns_to_baseline() {
    for (learned, lethal) in [(false, true), (true, false), (true, true)] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.wave.042", 1);
        }
        enemy(&mut g, 1960.);
        if lethal {
            g.enemies[0].hp = 1.;
        }
        place(&mut g, 0, 100.);
        finish_volley(&mut g);
        assert_eq!(g.players[&1].army.kills, u32::from(lethal));
        if lethal {
            g.enemies.clear();
            enemy(&mut g, 1960.);
        }
        let impact = g.tick;
        let mut hits = vec![];
        for t in impact + 1..=impact + 420 {
            g.tick = t;
            let before = g.enemies[0].hp;
            g.specialists();
            if g.enemies[0].hp < before {
                assert_eq!(before - g.enemies[0].hp, 12.);
                hits.push(t);
            }
        }
        let early_fast = hits
            .windows(2)
            .any(|p| p[1] < impact + 3 * HZ && (21..=22).contains(&(p[1] - p[0])));
        assert_eq!(early_fast, learned && lethal, "{hits:?}");
        let later: Vec<_> = hits
            .windows(2)
            .filter(|p| p[0] > impact + 3 * HZ)
            .map(|p| p[1] - p[0])
            .collect();
        assert!(later.len() >= 3);
        assert!(later.iter().all(|d| (42..=43).contains(d)), "{hits:?}");
    }
}

#[test]
fn heavy_agents_displace_and_hit_the_authored_area_only_with_the_right_cards() {
    for (level, area) in [(0, false), (1, false), (3, false), (5, false), (0, true)] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.001", 1);
        give(&mut g, "orchestrator.wave.043", level);
        if area {
            give(&mut g, "orchestrator.wave.044", 1);
        }
        enemy(&mut g, 1950.);
        enemy(&mut g, 1955.);
        g.enemies[1].y += 65.;
        enemy(&mut g, 1955.);
        g.enemies[2].y += 140.;
        place(&mut g, 1, 100.);
        assert_eq!(g.enemies[0].hp, 9955.);
        let push = 14. * (1. + 0.3 * level as f32);
        assert!((g.enemies[0].x - 1950. - push).abs() < 0.001);
        assert_eq!(g.enemies[1].hp, if area { 9955. } else { 10000. });
        assert_eq!(g.enemies[2].hp, 10000.);
    }
}

#[test]
fn sniper_boss_bonus_and_full_penetration_apply_to_real_targets() {
    for (boss, level, pierce) in [
        (false, 0, false),
        (false, 3, false),
        (true, 0, false),
        (true, 1, false),
        (true, 3, false),
        (true, 3, true),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.002", 1);
        give(&mut g, "orchestrator.wave.045", level);
        if pierce {
            give(&mut g, "orchestrator.wave.046", 1);
        }
        for x in [1960., 2020., 2080.] {
            enemy(&mut g, x);
        }
        g.enemies[0].boss = boss;
        place(&mut g, 2, 100.);
        finish_volley(&mut g);
        let primary = 120. * if boss { 1. + 0.5 * level as f32 } else { 1. };
        assert_eq!(g.enemies[0].hp, 10000. - primary);
        for enemy in &g.enemies[1..] {
            assert_eq!(enemy.hp, if pierce { 9880. } else { 10000. });
        }
    }
}

#[test]
fn saboteur_strength_and_area_change_real_enemy_contact_only_until_expiry() {
    for (level, area, chosen, expired, factor) in [
        (0, false, 0, false, 0.9),
        (1, false, 0, false, 0.875),
        (3, false, 0, false, 0.825),
        (5, false, 0, false, 0.775),
        (5, false, 1, false, 1.),
        (5, true, 1, false, 0.775),
        (5, true, 2, false, 1.),
        (5, true, 1, true, 1.),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.003", 1);
        give(&mut g, "orchestrator.wave.047", level);
        if area {
            give(&mut g, "orchestrator.wave.048", 1);
        }
        for x in [2060., 2170., 2171.] {
            enemy(&mut g, x);
        }
        place(&mut g, 3, 100.);
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, 9985.);
        let target = g.enemies[chosen].id;
        g.enemies.retain(|e| e.id == target);
        g.field.units.clear();
        let attacker = &mut g.enemies[0];
        attacker.x = 1806.;
        attacker.y = 2050.;
        attacker.speed = 0.;
        if expired {
            g.tick += 3 * HZ;
        }
        let hp = g.players[&1].hp;
        let armor = g.players[&1].armor();
        let expected = 8. * g.intensity() * factor * 100. / (100. + armor);
        g.act_mobs();
        let lost = hp - g.players[&1].hp;
        assert!(
            (lost - expected).abs() < 0.001,
            "rank {level}, area {area}, chosen {chosen}, expired {expired}: {lost} vs {expected}"
        );
    }
}

#[test]
fn agent_plasma_opens_and_stacks_only_when_real_projectiles_hit() {
    for (fifth, all, expected) in [
        (false, false, 0),
        (true, false, 1),
        (false, true, 5),
        (true, true, 6),
    ] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.013", 4);
        if fifth {
            give(&mut g, "orchestrator.wave.049", 1);
        }
        if all {
            give(&mut g, "orchestrator.wave.050", 1);
        }
        enemy(&mut g, 2010.);
        place(&mut g, 0, 100.);
        assert!(g.field.plasma.is_empty());
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, 9940.);
        let count = g.field.plasma.get(&g.enemies[0].id).copied().unwrap_or(0);
        assert_eq!(count, expected);
    }
}

#[test]
fn plasma_caps_layer_bonus_and_real_damage_per_second() {
    for (capacity, density, unlimited, heat, expected) in [
        (0, 0, false, 0, 50),
        (1, 0, false, 0, 100),
        (0, 1, false, 0, 50),
        (0, 0, true, 0, 121),
        (0, 1, true, 0, 242),
        (0, 2, true, 0, 363),
        (0, 9, true, 0, 1210),
        (0, 0, true, 1, 121),
        (0, 0, true, 5, 121),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.013", 120);
        if !unlimited {
            give(&mut g, "orchestrator.wave.050", 1);
        }
        give(&mut g, "orchestrator.wave.051", capacity);
        if unlimited {
            give(&mut g, "orchestrator.wave.053", 1);
        }
        give(&mut g, "orchestrator.wave.052", density);
        give(&mut g, "orchestrator.wave.054", heat);
        enemy(&mut g, 1960.);
        place(&mut g, 0, 100.);
        finish_volley(&mut g);
        assert_eq!(g.field.plasma[&g.enemies[0].id], expected);
        assert_eq!(g.field.plasma.len(), 1);
        let hp = g.enemies[0].hp;
        g.tick = HZ - 1;
        g.plasma();
        assert_eq!(g.enemies[0].hp, hp);
        g.tick = HZ;
        g.plasma();
        let loss = 0.2 * expected as f32 * (1. + 0.2 * heat as f32);
        assert!((hp - g.enemies[0].hp - loss).abs() < 0.005);
    }
}

#[test]
fn one_teacher_retains_plasma_across_cap_unlocks_and_actual_cycle_change() {
    let mut g = fixture(3);
    g.map.rects.clear();
    g.wave = 4;
    g.wave_start = 0;
    g.spawn_profile(0, [1960., 2050.]);
    let id = g.enemies[0].id;
    g.enemies[0].hp = 10000.;
    g.enemies[0].max_hp = 10000.;
    g.enemies[0].motion.armor = Some(0.);
    give(&mut g, "orchestrator.wave.013", 120);
    give(&mut g, "orchestrator.wave.050", 1);
    place(&mut g, 0, 100.);
    finish_volley(&mut g);
    assert_eq!(g.field.plasma[&id], 50);
    let pulse = |g: &mut Game, tick, expected: f32| {
        assert_eq!(g.enemies[0].id, id);
        assert!(g.tick <= tick);
        g.tick = tick;
        let hp = g.enemies[0].hp;
        g.plasma();
        assert!((hp - g.enemies[0].hp - expected).abs() < 0.005);
    };
    pulse(&mut g, HZ, 10.);
    give(&mut g, "orchestrator.wave.051", 1);
    assert_eq!(g.field.plasma[&id], 50);
    for _ in 0..55 {
        g.tick += 1;
        g.specialists();
        if g.field.plasma[&id] >= 100 {
            break;
        }
    }
    finish_volley(&mut g);
    assert_eq!(g.field.plasma[&id], 100);
    pulse(&mut g, 2 * HZ, 20.);
    give(&mut g, "orchestrator.wave.053", 1);
    assert_eq!(g.field.plasma[&id], 100);
    for _ in 0..55 {
        g.tick += 1;
        g.specialists();
        if g.field.plasma[&id] >= 221 {
            break;
        }
    }
    finish_volley(&mut g);
    assert_eq!(g.field.plasma[&id], 221);
    pulse(&mut g, 3 * HZ, 48.62);
    g.campaign_attacks();
    g.tick += 1;
    g.campaign_attacks();
    assert!(
        g.journal
            .events
            .iter()
            .any(|e| e.kind == "formation" && e.amount == 1.)
    );
    assert_eq!(g.enemies[0].id, id);
    assert_eq!(g.field.plasma[&id], 221);
    pulse(&mut g, 4 * HZ, 48.62);
    assert_eq!(g.field.plasma[&id], 221);
    assert!(g.enemies[0].hp > 0.);
}

#[test]
fn plasma_blade_and_sabotage_coat_only_their_own_agent_profiles() {
    for (profile, unlock, card, layers) in [
        (1, "orchestrator.wave.001", "orchestrator.wave.055", 1),
        (3, "orchestrator.wave.003", "orchestrator.wave.056", 2),
    ] {
        for (learned, selected) in [(false, profile), (true, profile), (true, 0)] {
            let mut g = fixture(3);
            give(&mut g, unlock, 1);
            if learned {
                give(&mut g, card, 1);
            }
            enemy(&mut g, 1950.);
            place(&mut g, selected, 100.);
            finish_volley(&mut g);
            let want = if learned && selected == profile {
                layers
            } else {
                0
            };
            let count = g.field.plasma.get(&g.enemies[0].id).copied().unwrap_or(0);
            assert_eq!(count, want);
            let damage = match selected {
                1 => 45.,
                3 => 15.,
                _ => 12.,
            };
            assert_eq!(g.enemies[0].hp, 10000. - damage);
        }
    }
}

#[test]
fn plasma_armor_erosion_and_shield_bonus_change_actual_damage_separately() {
    for rank in [0, 1, 3, 5] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.013", 49);
        give(&mut g, "orchestrator.wave.050", 1);
        give(&mut g, "orchestrator.wave.057", rank);
        enemy(&mut g, 1960.);
        g.enemies[0].motion.armor = Some(20.);
        place(&mut g, 0, 100.);
        finish_volley(&mut g);
        assert_eq!(g.field.plasma[&g.enemies[0].id], 50);
        g.tick = HZ - 1;
        g.plasma();
        let hp = g.enemies[0].hp;
        g.enemies[0].impact(g.tick, 1, 40., &mut g.journal);
        let armor = (20. - 5. * rank as f32).max(0.);
        let expected = 4000. / (100. + armor);
        assert!((hp - g.enemies[0].hp - expected).abs() < 0.005);
    }
    for (rank, initial_shield) in [(0, 100.), (1, 100.), (3, 100.), (5, 100.), (5, 0.)] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.013", 9);
        give(&mut g, "orchestrator.wave.050", 1);
        give(&mut g, "orchestrator.wave.058", rank);
        enemy(&mut g, 1960.);
        place(&mut g, 0, 100.);
        finish_volley(&mut g);
        assert_eq!(g.field.plasma[&g.enemies[0].id], 10);
        let hp = g.enemies[0].hp;
        g.enemies[0].protection.shield = initial_shield;
        g.tick = HZ;
        g.plasma();
        if initial_shield == 0. {
            assert_eq!(hp - g.enemies[0].hp, 2.);
        } else {
            assert_eq!(g.enemies[0].hp, hp);
            assert_eq!(
                initial_shield - g.enemies[0].protection.shield,
                2. * (1. + 0.5 * rank as f32)
            );
        }
    }
}

#[test]
fn plasma_penetrates_only_when_learned_and_real_death_transfers_once() {
    for learned in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.050", 1);
        if learned {
            give(&mut g, "orchestrator.wave.059", 1);
        }
        for x in [1960., 2020., 2080.] {
            enemy(&mut g, x);
        }
        place(&mut g, 0, 100.);
        finish_volley(&mut g);
        for (i, e) in g.enemies.iter().enumerate() {
            let hit = i == 0 || learned;
            assert_eq!(e.hp, if hit { 9988. } else { 10000. });
            assert_eq!(g.field.plasma.get(&e.id).copied(), hit.then_some(1));
        }
    }
    for learned in [false, true] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.013", 4);
        give(&mut g, "orchestrator.wave.050", 1);
        if learned {
            give(&mut g, "orchestrator.wave.060", 1);
        }
        for x in [1960., 2020., 2130.] {
            enemy(&mut g, x);
        }
        place(&mut g, 0, 100.);
        finish_volley(&mut g);
        let ids: Vec<_> = g.enemies.iter().map(|e| e.id).collect();
        assert_eq!(g.field.plasma[&ids[0]], 5);
        g.enemies[0].hp = 0.5;
        g.tick = HZ;
        g.plasma();
        assert_eq!(g.enemies[0].hp, 0.);
        let wanted = if learned {
            [(ids[1], 5)].into_iter().collect()
        } else {
            BTreeMap::new()
        };
        assert_eq!(g.field.plasma, wanted);
        g.tick += 1;
        g.plasma();
        assert_eq!(g.field.plasma, wanted);
        assert_eq!(g.enemies[2].hp, 10000.);
    }
}

#[test]
fn plasma_gun_and_self_saturation_change_real_hits_without_early_layers() {
    for (gun, saturated, damage, layers) in [
        (false, false, 60., 5),
        (true, false, 84., 5),
        (false, true, 60., 9),
        (true, true, 84., 9),
    ] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.013", 4);
        give(&mut g, "orchestrator.wave.050", 1);
        if gun {
            give(&mut g, "orchestrator.wave.061", 1);
        }
        if saturated {
            give(&mut g, "orchestrator.wave.062", 1);
        }
        enemy(&mut g, 1960.);
        place(&mut g, 0, 100.);
        assert!(g.field.plasma.is_empty());
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, 10000. - damage);
        assert_eq!(g.field.plasma[&g.enemies[0].id], layers);
    }
    let mut g = fixture(3);
    give(&mut g, "orchestrator.wave.013", 4);
    give(&mut g, "orchestrator.wave.061", 1);
    enemy(&mut g, 1960.);
    place(&mut g, 0, 100.);
    let view = g.snapshot();
    let shots = view["field"]["agent_shots"].as_array().unwrap();
    assert_eq!(shots[0]["r"], 3.);
    assert_eq!(shots[4]["r"], 4.5);
    finish_volley(&mut g);
    assert_eq!(g.enemies[0].hp, 9916.);
    assert_eq!(g.field.plasma[&g.enemies[0].id], 1);
}

#[test]
fn plasma_contact_has_a_separate_second_per_target_and_only_coated_kills_heal() {
    let mut g = fixture(3);
    give(&mut g, "orchestrator.wave.063", 1);
    place(&mut g, 0, 100.);
    for x in [1903., 1911., 2040.] {
        enemy(&mut g, x);
    }
    let ids: Vec<_> = g.enemies.iter().map(|e| e.id).collect();
    for (t, want) in [(2, 1), (12, 1), (2 + HZ - 1, 1), (2 + HZ, 2)] {
        g.tick = t;
        g.army_support();
        assert_eq!(g.field.plasma[&ids[0]], want);
        assert_eq!(g.field.plasma[&ids[1]], want);
        assert!(!g.field.plasma.contains_key(&ids[2]));
    }
    for (learned, plasma, fatal, expected) in [
        (false, true, true, 50.),
        (true, false, true, 50.),
        (true, true, false, 50.),
        (true, true, true, 60.),
    ] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.049", 1);
        if plasma {
            give(&mut g, "orchestrator.wave.050", 1);
        }
        if learned {
            give(&mut g, "orchestrator.wave.064", 1);
        }
        place(&mut g, 0, 100.);
        g.field.units[0].hp = 50.;
        enemy(&mut g, 1960.);
        g.enemies[0].hp = if fatal { 1. } else { 100. };
        g.tick = 2;
        g.specialists();
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, if fatal { 0. } else { 88. });
        assert_eq!(g.field.units[0].hp, expected);
    }
}

#[test]
fn army_secondary_coats_only_during_its_real_window() {
    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.wave.065", 1);
        }
        place(&mut g, 0, 100.);
        enemy(&mut g, 1960.);
        g.tick = 2;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        assert_eq!(g.field.units.len(), 2);
        // An escort first steps out of the protected player's collision circle.
        // Advance the actual unit step, not just already airborne shots.
        for t in 3..=39 {
            g.tick = t;
            g.specialists();
        }
        let id = g.enemies[0].id;
        assert_eq!(g.enemies[0].hp, 9976.);
        assert_eq!(g.field.plasma.get(&id).copied(), learned.then_some(2));
        g.field.plasma.clear();
        let expiry = g.players[&1].kit.active;
        for t in expiry..expiry + HZ {
            g.tick = t;
            g.specialists();
            assert_eq!(g.field.units.len(), 1);
            if g.enemies[0].hp < 9976. {
                break;
            }
        }
        assert_eq!(g.enemies[0].hp, 9964.);
        assert!(g.field.plasma.is_empty());
    }
}

#[test]
fn army_secondary_gives_each_player_its_reserve_and_does_not_copy_copies() {
    for (rank, strength, copy) in [(0, 0, false), (1, 1, false), (3, 3, true)] {
        let mut g = army_module_fixture("orchestrator.wave.066", rank);
        give(&mut g, "orchestrator.wave.067", strength);
        if copy {
            give(&mut g, "orchestrator.wave.068", 1);
        }
        g.map.rects.clear();
        enemy(&mut g, 2050.);
        let first = g.field.units[0].id;
        g.tick = 2;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        let temporary = 2 * (1 + rank) as usize + usize::from(copy);
        let factor = 1. + 0.3 * strength as f32;
        assert_eq!(g.field.units.len(), 1 + temporary);
        for u in &g.field.units {
            let hp = if u.id == first { 100. } else { 100. * factor };
            assert!((u.hp - hp).abs() < 0.001);
        }
        for t in 3..=39 {
            g.tick = t;
            g.specialists();
        }
        let expected = 12. * (1. + temporary as f32 * factor);
        assert!((10000. - g.enemies[0].hp - expected).abs() < 0.025);
        g.tick = g.players[&1].secondary_until;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        assert_eq!(g.field.units.len(), 1 + temporary);
        assert_eq!(g.field.units.iter().filter(|u| u.until == 0).count(), 1);
    }
}

#[test]
fn army_secondary_and_swap_have_one_separate_reserve_per_rank() {
    for rank in [0, 1, 2, 3] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.070", rank);
        for t in 2..=6 {
            g.tick = t;
            let previous = g.players[&1].kit.active;
            g.players.get_mut(&1).unwrap().secondary = true;
            g.specialists();
            assert_eq!(g.players[&1].kit.active > previous, t <= 2 + rank);
            let player = g.players.get_mut(&1).unwrap();
            player.read_gauges(t);
            let expected = (rank > 0).then_some([(2 + rank).saturating_sub(t), 1 + rank]);
            assert_eq!(player.gauges.alt_stock, expected);
            assert_eq!(player.gauges.alt[1], 2 + player.ability_ticks(false));
            if rank > 0 {
                let bars = &player.gauges.alt_bars;
                assert_eq!(bars.len(), (t - 1).min(rank + 1) as usize);
                for (i, bar) in bars.iter().enumerate() {
                    let start = 2 + i as u32;
                    assert_eq!(*bar, [start, start + player.ability_ticks(false)]);
                }
            }
        }
        let primary = g.players[&1].secondary_until;
        let active = g.players[&1].kit.active;
        g.tick = primary - 1;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        assert_eq!(g.players[&1].kit.active, active);
        g.tick = primary;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        assert!(g.players[&1].kit.active > active);
        // Only the first spent reserve has recovered one tick after the base.
        g.tick += 1;
        let active = g.players[&1].kit.active;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        assert_eq!(g.players[&1].kit.active > active, rank > 0);

        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.075", rank);
        place(&mut g, 0, 100.);
        for t in 2..=6 {
            g.tick = t;
            let previous = g.players[&1].x;
            g.players.get_mut(&1).unwrap().shift = true;
            g.specialists();
            assert_eq!((g.players[&1].x - previous).abs() > 80., t <= 2 + rank);
            let player = g.players.get_mut(&1).unwrap();
            player.read_gauges(t);
            let expected = (rank > 0).then_some([(2 + rank).saturating_sub(t), 1 + rank]);
            assert_eq!(player.gauges.shift_stock, expected);
            assert_eq!(player.gauges.shift[1], 2 + player.ability_ticks(true));
            if rank > 0 {
                let bars = &player.gauges.shift_bars;
                assert_eq!(bars.len(), (t - 1).min(rank + 1) as usize);
                for (i, bar) in bars.iter().enumerate() {
                    let start = 2 + i as u32;
                    assert_eq!(*bar, [start, start + player.ability_ticks(true)]);
                }
            }
        }
        let primary = g.players[&1].shift_until;
        let previous = g.players[&1].x;
        g.tick = primary - 1;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        assert_eq!(g.players[&1].x, previous);
        g.tick = primary;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        assert!((g.players[&1].x - previous).abs() > 80.);
        g.tick += 1;
        let previous = g.players[&1].x;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        assert_eq!((g.players[&1].x - previous).abs() > 80., rank > 0);
    }
}

#[test]
fn army_secondary_restores_spent_deployments_and_only_active_fire_accelerates() {
    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.wave.069", 1);
            give(&mut g, "orchestrator.wave.071", 1);
        }
        place(&mut g, 0, 100.);
        place(&mut g, 0, 120.);
        assert_eq!(g.players[&1].kit.stock, 1);
        g.tick = 2;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        assert_eq!(g.players[&1].kit.stock, if learned { 3 } else { 1 });
        assert_eq!(g.players[&1].charges.len(), if learned { 0 } else { 2 });
        // Isolate one ordinary assault agent while keeping the real cast window.
        g.field.units.retain(|u| u.until == 0);
        g.field.units.truncate(1);
        enemy(&mut g, 1960.);
        let mut hits = vec![];
        for t in 3..200 {
            g.tick = t;
            let hp = g.enemies[0].hp;
            g.specialists();
            if g.enemies[0].hp < hp {
                assert_eq!(hp - g.enemies[0].hp, 12.);
                hits.push(t);
            }
        }
        assert!(hits.len() >= 4);
        let allowed = if learned { 28..=29 } else { 42..=43 };
        let steady = hits
            .windows(2)
            .all(|pair| allowed.contains(&(pair[1] - pair[0])));
        assert!(steady, "{hits:?}");
    }
}

#[test]
fn army_swap_distance_and_barrier_and_healing_use_actual_shift() {
    for (rank, distance, works) in [
        (0, 560., true),
        (0, 561., false),
        (1, 700., true),
        (1, 701., false),
        (3, 980., true),
        (3, 981., false),
        (5, 1260., true),
        (5, 1261., false),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.072", rank);
        place(&mut g, 0, 100.);
        let old = g.players[&1].x;
        g.field.units[0].x = old + distance;
        g.tick = 2;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        assert_eq!(g.players[&1].x, if works { old + distance } else { old });
        assert_eq!(g.players[&1].shift_until > g.tick, works);
    }
    for (shield, heal) in [(0, 0), (1, 1), (3, 2), (5, 3)] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.073", shield);
        give(&mut g, "orchestrator.wave.074", heal);
        place(&mut g, 0, 100.);
        g.players.get_mut(&1).unwrap().hp = 30.;
        g.field.units[0].hp = 20.;
        g.tick = 2;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        let p = &g.players[&1];
        assert_eq!(p.protection.shield, 40. * shield as f32);
        assert_eq!(p.hp, (30. + 22.5 * heal as f32).min(90.));
        assert_eq!(g.field.units[0].hp, 20. + 25. * heal as f32);
    }
}

#[test]
fn swap_copy_expires_and_empty_army_escape_stops_at_solid_cover() {
    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.wave.076", 1);
        }
        place(&mut g, 0, 100.);
        let old = g.players[&1].x;
        g.tick = 2;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        assert_eq!(g.field.units.len(), if learned { 2 } else { 1 });
        if learned {
            let copy = g.field.units.iter().find(|u| u.until > 0).unwrap();
            assert!((copy.x - old).abs() <= 5.);
            assert_eq!(copy.until, 2 + 6 * HZ);
        }
        g.tick = 2 + 6 * HZ;
        g.specialists();
        assert_eq!(g.field.units.len(), 1);
    }
    for (learned, blocked) in [(false, false), (true, false), (true, true)] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if learned {
            give(&mut g, "orchestrator.wave.077", 1);
        }
        if blocked {
            wall(&mut g, 1940.);
        }
        let old = g.players[&1].x;
        let wanted = if learned {
            g.map.distance([old, 2050.], 0., 200., R)
        } else {
            0.
        };
        g.tick = 2;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        assert_eq!(g.players[&1].x - old, wanted);
        assert_eq!(g.players[&1].shift_until > g.tick, learned);
        if learned {
            assert_eq!(wanted, if blocked { 124. } else { 200. });
            let p = g.players.get_mut(&1).unwrap();
            assert_eq!(p.hit(2 + HZ / 4 - 1, 10.), 0.);
            assert!(p.hit(2 + HZ / 4, 10.) > 0.);
        }
    }
}

#[test]
fn army_size_tradeoffs_apply_to_actual_agents_and_fifo_capacity() {
    for (card, slots, hp, damage) in [
        (0, 5, 100., 12.),
        (78, 8, 80., 12.),
        (81, 5, 200., 9.6),
        (82, 11, 70., 8.4),
        (83, 2, 250., 30.),
        (84, 5, 75., 12.),
        (85, 5, 100., 8.4),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if card == 85 {
            give(&mut g, "orchestrator.wave.022", 1);
        }
        if card != 0 {
            give(&mut g, &format!("orchestrator.wave.{card:03}"), 1);
        }
        enemy(&mut g, 1960.);
        place(&mut g, 0, 100.);
        assert_eq!(g.players[&1].kit.slots, slots);
        assert!((g.field.units[0].hp - hp).abs() < 0.001);
        assert!((g.field.units[0].max_hp - hp).abs() < 0.001);
        finish_volley(&mut g);
        assert!((10000. - g.enemies[0].hp - damage).abs() < 0.002);
        g.enemies.clear();
        let first = g.field.units[0].id;
        for _ in 0..slots {
            g.tick += 30 * HZ;
            place(&mut g, 0, 100.);
        }
        assert_eq!(g.field.units.len(), slots);
        assert!(!g.field.units.iter().any(|u| u.id == first));
        assert!(g.field.units.iter().all(|u| (u.max_hp - hp).abs() < 0.001));
    }
}

#[test]
fn army_creation_tradeoffs_change_spendable_stock_and_recovery() {
    for (card, stock, cooldown) in [
        (0, 3, 20 * HZ),
        (79, 6, (20 * HZ * 4).div_ceil(3)),
        (84, 3, (20 * HZ).div_ceil(3)),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if card != 0 {
            give(&mut g, &format!("orchestrator.wave.{card:03}"), 1);
        }
        for i in 0..stock {
            g.tick = 1 + i as u32;
            place(&mut g, 0, 100.);
            assert_eq!(g.players[&1].kit.stock, stock - i - 1);
        }
        let last = g.field.units.last().unwrap().id;
        g.tick += 1;
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.last().unwrap().id, last);
        assert_eq!(g.players[&1].kit.next_charge, 1 + cooldown);
        g.tick = cooldown;
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.last().unwrap().id, last);
        g.tick += 1;
        place(&mut g, 0, 100.);
        assert_ne!(g.field.units.last().unwrap().id, last);
        assert_eq!(g.players[&1].kit.stock, 0);
    }
}

#[test]
fn army_damage_and_plasma_tradeoffs_change_real_hits_and_cadence() {
    for (card, coated, damage, radius, layers, rate) in [
        (0, false, 12., 3., 0, 1.),
        (0, true, 12., 3., 1, 1.),
        (80, false, 21., 3., 0, 0.75),
        (86, true, 10.2, 3., 1, 1.),
        (87, true, 30., 5.25, 1, 0.6),
        (88, true, 8.4, 3., 4, 1.),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if coated {
            give(&mut g, "orchestrator.wave.050", 1);
        }
        if card != 0 {
            give(&mut g, &format!("orchestrator.wave.{card:03}"), 1);
        }
        enemy(&mut g, 2100.);
        place(&mut g, 0, 100.);
        assert_eq!(g.field.agent_shots.len(), 1);
        let shot = serde_json::to_value(&g.field.agent_shots[0]).unwrap();
        assert_eq!(shot["r"].as_f64().unwrap(), radius);
        let id = g.enemies[0].id;
        let mut hits = vec![];
        for t in 2..400 {
            g.tick = t;
            let hp = g.enemies[0].hp;
            g.specialists();
            if g.enemies[0].hp < hp {
                assert!((hp - g.enemies[0].hp - damage).abs() < 0.002);
                hits.push(t);
                if hits.len() == 4 {
                    break;
                }
            }
        }
        assert_eq!(hits.len(), 4);
        let period = HZ as f32 / (1.5 * rate);
        let steady = hits
            .windows(2)
            .all(|p| ((p[1] - p[0]) as f32 - period).abs() <= 1.);
        assert!(steady, "{hits:?}");
        assert_eq!(g.field.plasma.get(&id).copied().unwrap_or(0), 4 * layers);
        let hp = g.enemies[0].hp;
        g.tick = 10 * HZ;
        g.plasma();
        let loss = 0.2 * (4 * layers) as f32 * if card == 86 { 2. } else { 1. };
        assert!((hp - g.enemies[0].hp - loss).abs() < 0.002);
    }
}

#[test]
fn army_support_tradeoff_doubles_actual_ally_healing() {
    for learned in [false, true] {
        let mut g = army_module_fixture("orchestrator.wave.022", 1);
        if learned {
            give(&mut g, "orchestrator.wave.085", 1);
        }
        g.players.get_mut(&2).unwrap().hp = 30.;
        g.tick = HZ;
        g.army_support();
        assert_eq!(g.players[&2].hp, if learned { 38. } else { 34. });
    }
}

#[test]
fn army_boss_history_expands_actual_slots_and_plasma_damage() {
    for completed in [0, 3, 4, 12, 32] {
        for learned in [false, true] {
            let mut g = fixture(3);
            g.map.rects.clear();
            g.players.get_mut(&1).unwrap().stats.completed = completed;
            if learned {
                give(&mut g, "orchestrator.boss.003", 1);
                give(&mut g, "orchestrator.boss.004", 1);
            } else {
                give(&mut g, "orchestrator.wave.050", 1);
            }
            enemy(&mut g, 1960.);
            place(&mut g, 0, 100.);
            finish_volley(&mut g);
            let want = if learned { 5 + 2 * (completed / 4) } else { 5 };
            assert_eq!(g.players[&1].kit.slots, want as usize);
            let first = g.field.units[0].id;
            let hp = g.enemies[0].hp;
            assert_eq!(g.field.plasma[&g.enemies[0].id], 1);
            g.tick = HZ;
            g.plasma();
            let factor = if learned {
                1. + 0.3 * (completed / 4) as f32
            } else {
                1.
            };
            assert!((hp - g.enemies[0].hp - 0.2 * factor).abs() < 0.002);
            g.enemies.clear();
            for _ in 0..want {
                g.tick += 30 * HZ;
                place(&mut g, 0, 100.);
            }
            assert_eq!(g.field.units.len(), want as usize);
            assert!(!g.field.units.iter().any(|u| u.id == first));
        }
    }
}

#[test]
fn army_plasma_singularity_ticks_twice_with_no_free_layers() {
    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.boss.008", 1);
        } else {
            give(&mut g, "orchestrator.wave.050", 1);
        }
        enemy(&mut g, 1960.);
        place(&mut g, 0, 100.);
        finish_volley(&mut g);
        assert_eq!(g.field.plasma[&g.enemies[0].id], 1);
        let hp = g.enemies[0].hp;
        for t in 2..=2 * HZ {
            g.tick = t;
            let before = g.enemies[0].hp;
            g.plasma();
            let period = if learned { HZ / 2 } else { HZ };
            let due = t % period == 0;
            let want = if due { 0.2 } else { 0. };
            assert!((before - g.enemies[0].hp - want).abs() < 0.001);
        }
        let want = if learned { 0.8 } else { 0.4 };
        assert!((hp - g.enemies[0].hp - want).abs() < 0.003);
    }
}

#[test]
fn army_free_slots_bonus_caps_at_four_and_counts_only_regular_agents() {
    for (slots, learned, hp, damage) in [
        (5, false, 100., 12.),
        (5, true, 300., 36.),
        (11, true, 300., 36.),
    ] {
        let mut g = fixture(3);
        g.map.rects.clear();
        // +6 ordinary places is only a way to test more than four vacant
        // places; use the boss-history card to avoid unrelated HP tradeoffs.
        if slots == 11 {
            g.players.get_mut(&1).unwrap().stats.completed = 12;
            give(&mut g, "orchestrator.boss.003", 1);
        }
        if learned {
            give(&mut g, "orchestrator.boss.006", 1);
        }
        enemy(&mut g, 1960.);
        place(&mut g, 0, 100.);
        assert_eq!(g.players[&1].kit.slots, slots);
        assert_eq!(g.field.units[0].max_hp, hp);
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, 10000. - damage);
    }
}

#[test]
fn army_overflow_expires_and_cannot_create_again_before_one_second() {
    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.boss.005", 1);
        }
        give(&mut g, "orchestrator.wave.004", 5);
        for _ in 0..5 {
            place(&mut g, 0, 100.);
        }
        let oldest = g.field.units[0].id;
        assert_eq!(g.field.units.len(), 5);
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.len(), 5 + usize::from(learned));
        assert_eq!(g.field.units.iter().any(|u| u.id == oldest), learned);
        let overflow = g.field.units.last().unwrap().id;
        g.tick = HZ;
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.len(), 5 + usize::from(learned));
        assert!(!g.field.units.iter().any(|u| u.id == oldest));
        g.tick += 1;
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.len(), 5 + 2 * usize::from(learned));
        g.tick = 1 + 12 * HZ;
        g.specialists();
        assert_eq!(g.field.units.len(), 5 + usize::from(learned));
        if learned {
            assert!(!g.field.units.iter().any(|u| u.id == overflow));
        }
        g.tick = 1 + 13 * HZ;
        g.specialists();
        assert_eq!(g.field.units.len(), 5);
    }
}

#[test]
fn army_superagent_respawns_and_personal_helpers_are_outside_the_cap() {
    for learned in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if learned {
            give(&mut g, "orchestrator.boss.010", 1);
        }
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.len(), 1 + usize::from(learned));
        if learned {
            let super_id = g.field.units.iter().find(|u| u.max_hp == 300.).unwrap().id;
            let u = g.field.units.iter_mut().find(|u| u.id == super_id).unwrap();
            u.hp = 0.;
            g.tick = 2;
            g.unit_deaths();
            g.specialists();
            assert_eq!(g.field.units.len(), 1);
            g.tick = 2 + 5 * HZ - 1;
            g.specialists();
            assert_eq!(g.field.units.len(), 1);
            g.tick += 1;
            g.specialists();
            assert_eq!(g.field.units.len(), 2);
            let new = g.field.units.iter().find(|u| u.max_hp == 300.).unwrap();
            assert_ne!(new.id, super_id);
            assert_eq!(new.hp, 300.);
        }
        give(&mut g, "orchestrator.wave.004", 3);
        for _ in 0..5 {
            place(&mut g, 0, 100.);
        }
        assert_eq!(g.field.units.len(), 5 + usize::from(learned));

        let mut g = room("campus", Mode::Sandbox, 2);
        g.players.get_mut(&1).unwrap().class = Some(3);
        g.players.get_mut(&1).unwrap().spawn([1800., 2050.]);
        g.players.get_mut(&2).unwrap().spawn([1925., 2050.]);
        g.enemies.clear();
        g.tick = 1;
        if learned {
            give(&mut g, "orchestrator.boss.011", 1);
        }
        place(&mut g, 0, 100.);
        assert_eq!(g.field.units.len(), 1 + 2 * usize::from(learned));
        if learned {
            assert_eq!(g.field.units[1].max_hp, 100.);
            assert_eq!(g.field.units[2].max_hp, 100.);
            assert_eq!(g.field.units[1].until, 0);
            assert_eq!(g.field.units[2].until, 0);
        }
        g.tick += 1;
        g.specialists();
        assert_eq!(g.field.units.len(), 1 + 2 * usize::from(learned));

        let mut solo = fixture(3);
        if learned {
            give(&mut solo, "orchestrator.boss.011", 1);
        }
        place(&mut solo, 0, 100.);
        assert_eq!(solo.field.units.len(), 1 + 2 * usize::from(learned));
        assert_eq!(solo.players[&1].kit.slots, 5);
    }
}

#[test]
fn scaling_agents_are_identified_by_rmb_origin_not_health_or_profile() {
    for clone in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if clone {
            give(&mut g, "orchestrator.wave.068", 1);
        }
        place(&mut g, 0, 100.);
        g.tick += 1;
        let p = g.players.get_mut(&1).unwrap();
        p.control.press = false;
        p.secondary = true;
        g.specialists();
        let snap = g.snapshot();
        let units = snap["field"]["units"].as_array().unwrap();
        assert_eq!(units.len(), if clone { 3 } else { 2 });
        assert_eq!(
            units
                .iter()
                .filter(|u| u["agent_kind"].as_u64() == Some(5))
                .count(),
            if clone { 2 } else { 1 }
        );
        let regular = units
            .iter()
            .find(|u| u.get("agent_kind").is_none())
            .unwrap();
        assert_eq!(regular["until"].as_u64(), Some(0));
        for scaled in units.iter().filter(|u| u["agent_kind"].as_u64() == Some(5)) {
            assert!(scaled["until"].as_u64().unwrap() > u64::from(g.tick));
            assert_eq!(scaled["max_hp"], regular["max_hp"]);
            assert_eq!(scaled["profile"], regular["profile"]);
        }
    }
}

#[test]
fn army_manual_rescue_requires_a_fallen_player_and_spends_one_regular_agent() {
    for learned in [false, true] {
        let mut g = fixture(3);
        if learned {
            give(&mut g, "orchestrator.boss.014", 1);
        }
        give(&mut g, "orchestrator.boss.010", 1);
        for _ in 0..3 {
            place(&mut g, 0, 100.);
        }
        let special = g.field.units.iter().find(|u| u.max_hp == 300.).unwrap().id;
        assert_eq!(g.field.units.len(), 4);
        for (t, down, ordered, success) in [
            (2, false, true, false),
            (3, true, false, false),
            (4, true, true, learned),
            (4 + 30 * HZ - 1, true, true, false),
            (4 + 30 * HZ, true, true, learned),
        ] {
            g.tick = t;
            let p = g.players.get_mut(&1).unwrap();
            p.hp = if down { 0. } else { 30. };
            p.downed_until = if down { t + HZ } else { 0 };
            p.control.action = ordered.then_some(Action::Remove);
            let count = g.field.units.len();
            g.army_support();
            let p = &g.players[&1];
            let hp = if success {
                0.3 * p.max_hp as f32
            } else if down {
                0.
            } else {
                30.
            };
            assert_eq!(p.hp, hp);
            assert_eq!(g.field.units.len(), count - usize::from(success));
            assert!(g.field.units.iter().any(|u| u.id == special));
        }
    }
}

#[test]
fn army_fusion_triples_real_hit_and_does_not_merge_a_third_agent() {
    for learned in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if learned {
            give(&mut g, "orchestrator.boss.009", 1);
        }
        for _ in 0..3 {
            place(&mut g, 0, 100.);
        }
        assert_eq!(g.field.units.len(), if learned { 2 } else { 3 });
        assert_eq!(g.field.units[0].max_hp, if learned { 300. } else { 100. });
        enemy(&mut g, 1960.);
        g.tick += 1;
        g.specialists();
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, if learned { 9952. } else { 9964. });
    }
}

#[test]
fn army_recursive_kill_birth_has_own_deadline_and_no_grandchildren() {
    fn kill(g: &mut Game) {
        g.enemies.clear();
        let x = g.field.units[0].x + 80.;
        enemy(g, x);
        g.enemies[0].y = g.field.units[0].y;
        g.enemies[0].hp = 1.;
        for _ in 0..2 * HZ {
            g.tick += 1;
            g.specialists();
            if g.enemies[0].hp == 0. {
                return;
            }
        }
        panic!("no actual agent kill");
    }

    for learned in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if learned {
            give(&mut g, "orchestrator.boss.001", 1);
        }
        place(&mut g, 0, 100.);
        kill(&mut g);
        assert_eq!(g.field.units.len(), 1 + usize::from(learned));
        let first = g.tick;
        if learned {
            let child = &g.field.units[1];
            assert_eq!(child.hp, 50.);
            assert_eq!(child.until, first + 10 * HZ);
        }
        g.field.units.truncate(1);
        kill(&mut g);
        assert!(g.tick < first + 5 * HZ);
        assert_eq!(g.field.units.len(), 1);
        g.tick = first + 5 * HZ;
        kill(&mut g);
        assert_eq!(g.field.units.len(), 1 + usize::from(learned));
        if learned {
            g.field.units.remove(0);
            let expires = g.field.units[0].until;
            g.enemies.clear();
            let x = g.field.units[0].x + 80.;
            enemy(&mut g, x);
            g.enemies[0].y = g.field.units[0].y;
            let hp = g.enemies[0].hp;
            for _ in 0..HZ {
                g.tick += 1;
                g.specialists();
                if g.enemies[0].hp < hp {
                    break;
                }
            }
            assert_eq!(hp - g.enemies[0].hp, 6.);
            kill(&mut g);
            assert_eq!(g.field.units.len(), 1);
            assert_eq!(g.field.units[0].until, expires);
            g.tick = expires;
            g.specialists();
            assert!(g.field.units.is_empty());
        }
    }
}

#[test]
fn army_escort_bonus_does_not_stack_and_both_sides_deal_real_damage() {
    fn escort(learned: bool, agents: usize) -> Game {
        let mut g = army_module_fixture("orchestrator.boss.012", u32::from(learned));
        g.map.rects.clear();
        for _ in 1..agents {
            place(&mut g, 0, 100.);
        }
        for _ in 0..2 {
            g.players.get_mut(&1).unwrap().control.action = Some(Action::Cycle);
            g.specialists();
        }
        enemy(&mut g, 2020.);
        g
    }

    let mut outcomes = vec![];
    for (learned, agents) in [(false, 1), (true, 1), (true, 2)] {
        let mut g = escort(learned, agents);
        g.spatial.rebuild(&g.enemies);
        g.players.get_mut(&2).unwrap().fire = true;
        g.tick = 2;
        g.army_support();
        g.before_combat();
        g.abilities();
        assert_eq!(g.bullets.iter().filter(|b| b.owner == 2).count(), 1);
        for t in 2..18 {
            g.tick = t;
            g.projectiles();
        }
        outcomes.push(10000. - g.enemies[0].hp);
        g = escort(learned, agents);
        for t in 2..39 {
            g.tick = t;
            g.specialists();
        }
        let expected = 12. * agents as f32 * if learned { 1.3 } else { 1. };
        assert!((10000. - g.enemies[0].hp - expected).abs() < 0.003);
    }
    assert!(outcomes[0] > 0.);
    assert!((outcomes[1] - outcomes[0] * 1.3).abs() < 0.003);
    assert_eq!(outcomes[1], outcomes[2]);
}

#[test]
fn army_mass_swap_preserves_orders_and_real_five_second_damage_window() {
    for learned in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if learned {
            give(&mut g, "orchestrator.boss.013", 1);
        }
        place(&mut g, 0, 100.);
        place(&mut g, 0, 300.);
        let first = g.field.units[0].id;
        let second = g.field.units[1].id;
        let old_second = g.field.units[1].x;
        let order = g.players[&1].kit.order;
        g.players.get_mut(&1).unwrap().control.cursor = 100.;
        g.tick = 2;
        g.players.get_mut(&1).unwrap().shift = true;
        g.specialists();
        let pos = g.players[&1].x;
        assert_eq!(g.players[&1].kit.order, order);
        assert!((pos - 1900.).abs() < 5.);
        let u = g.field.units.iter().find(|u| u.id == second).unwrap();
        assert!((u.x - if learned { pos } else { old_second }).abs() < 5.);
        assert_eq!(g.field.units.len(), 2);
        g.field.units.retain(|u| u.id == first);
        g.field.units[0].x = pos + 65.;
        let target = pos + 125.;
        enemy(&mut g, target);
        g.tick = 3;
        g.specialists();
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, if learned { 9976. } else { 9988. });
        let hp = g.enemies[0].hp;
        g.tick = 2 + 5 * HZ;
        for _ in 0..HZ {
            g.specialists();
            if g.enemies[0].hp < hp {
                break;
            }
            g.tick += 1;
        }
        assert_eq!(hp - g.enemies[0].hp, 12.);
    }
}

#[test]
fn army_absolute_control_doubles_support_and_attacks_only_while_active() {
    for learned in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        give(&mut g, "orchestrator.wave.022", 1);
        if learned {
            give(&mut g, "orchestrator.boss.015", 1);
        }
        place(&mut g, 0, 100.);
        g.tick = 2;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.specialists();
        // Keep one regular agent to measure its cadence, without counting the
        // actual temporary escorts of the ordinary secondary.
        g.field.units.retain(|u| u.until == 0);
        assert_eq!(g.field.units.len(), 1);
        enemy(&mut g, 1960.);
        g.tick = HZ;
        g.players.get_mut(&1).unwrap().hp = 30.;
        g.army_support();
        assert_eq!(g.players[&1].hp, if learned { 38. } else { 34. });
        g.specialists();
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, if learned { 9976. } else { 9988. });
        let hp = g.enemies[0].hp;
        g.tick = g.players[&1].kit.active;
        g.players.get_mut(&1).unwrap().hp = 30.;
        // The next whole-second support pulse is outside the active window.
        g.tick = g.tick.div_ceil(HZ) * HZ;
        g.army_support();
        assert_eq!(g.players[&1].hp, 34.);
        for _ in 0..HZ {
            g.specialists();
            if g.enemies[0].hp < hp {
                break;
            }
            g.tick += 1;
        }
        assert_eq!(hp - g.enemies[0].hp, 12.);
    }
}

#[test]
fn army_superagent_deals_threefold_damage_and_each_personal_helper_tracks_its_player() {
    for learned in [false, true] {
        let mut g = fixture(3);
        g.map.rects.clear();
        if learned {
            give(&mut g, "orchestrator.boss.010", 1);
        }
        place(&mut g, 0, 100.);
        // All bodies get the same unobstructed shot at the same target.
        for u in &mut g.field.units {
            [u.x, u.y] = [1900., 2050.];
        }
        enemy(&mut g, 1960.);
        g.tick += 1;
        g.specialists();
        finish_volley(&mut g);
        assert_eq!(g.enemies[0].hp, if learned { 9952. } else { 9988. });

        let mut g = army_module_fixture("orchestrator.wave.022", 0);
        if learned {
            give(&mut g, "orchestrator.boss.011", 1);
        }
        g.tick += 1;
        g.specialists();
        let mut escorts: Vec<_> = g
            .field
            .units
            .iter()
            .filter_map(|u| serde_json::to_value(u).unwrap()["escort"].as_u64())
            .collect();
        escorts.sort_unstable();
        assert_eq!(escorts, if learned { vec![1, 2] } else { vec![] });
    }
}

#[test]
fn army_shop_places_and_vitality_and_armor_change_real_units_at_each_rarity() {
    for rank in [0, 1, 3] {
        for rarity in 0..4 {
            let places = [1, 2, 3, 4][rarity] * rank as usize;
            let health = [0.15, 0.30, 0.50, 0.85][rarity] * rank as f32;
            let armor = [4., 8., 14., 24.][rarity] * rank as f32;
            let mut g = fixture(3);
            g.map.rects.clear();
            for offset in [1, 5, 9] {
                let key = format!("orchestrator.shop.{:03}", rarity + offset);
                give(&mut g, &key, rank);
            }
            place(&mut g, 0, 100.);
            let max = 100. * (1. + health);
            assert_eq!(g.players[&1].kit.slots, 5 + places);
            assert!((g.field.units[0].max_hp - max).abs() < 0.001);
            let first = g.field.units[0].id;
            g.field.units[0].hit(50., g.tick, 999, &mut g.journal);
            let lost = 5000. / (100. + armor);
            assert!((max - g.field.units[0].hp - lost).abs() < 0.002);
            for _ in 0..5 + places {
                g.tick += 21 * HZ;
                place(&mut g, 0, 100.);
            }
            assert_eq!(g.field.units.len(), 5 + places);
            assert!(!g.field.units.iter().any(|u| u.id == first));
            assert!(g.field.units.iter().all(|u| (u.max_hp - max).abs() < 0.001));
        }
    }
}

#[test]
fn army_shop_movement_charge_and_secondary_duration_change_real_actions() {
    for rank in [0, 1, 3] {
        for rarity in 0..4 {
            let haste = [0.1, 0.2, 0.35, 0.6][rarity] * rank as f32;
            let duration = [1, 2, 3, 5][rarity] * rank;
            let mut g = fixture(3);
            g.map.rects.clear();
            for offset in [13, 17, 21] {
                let key = format!("orchestrator.shop.{:03}", rarity + offset);
                give(&mut g, &key, rank);
            }
            for _ in 0..3 {
                place(&mut g, 0, 100.);
            }
            assert_eq!(g.players[&1].kit.stock, 0);
            let cooldown = (20. * HZ as f32 / (1. + haste)).ceil() as u32;
            assert_eq!(g.players[&1].kit.next_charge, 1 + cooldown);
            let p = &g.players[&1];
            let old = p.x + 300.;
            g.field.units[0].x = old;
            g.tick = 2;
            g.specialists();
            let step = (1. + haste) * 260. / HZ as f32;
            assert!((old - g.field.units[0].x - step).abs() < 0.002);
            let last = g.field.units.last().unwrap().id;
            g.tick = cooldown;
            place(&mut g, 0, 100.);
            assert_eq!(g.field.units.last().unwrap().id, last);
            g.tick += 1;
            place(&mut g, 0, 100.);
            assert_ne!(g.field.units.last().unwrap().id, last);
            let base = g.field.units.len();
            g.tick += 1;
            g.players.get_mut(&1).unwrap().secondary = true;
            g.specialists();
            let deadline = g.tick + (14 + duration) * HZ;
            assert_eq!(g.players[&1].kit.active, deadline);
            assert_eq!(g.field.units.len(), base + 1);
            assert_eq!(g.field.units.last().unwrap().until, deadline);
            g.tick = deadline - 1;
            g.specialists();
            assert_eq!(g.field.units.len(), base + 1);
            g.tick += 1;
            g.specialists();
            assert_eq!(g.field.units.len(), base);
        }
    }
}

#[test]
fn combined_reflection_prism_diagonals_and_emitter_keep_real_hits_and_one_decomposition() {
    let mut baseline = None;
    for decomposition in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        wall(&mut g, 2100.);
        for card in [1, 2, 9, 15, 19, 20, 38] {
            give(&mut g, &format!("compiler.wave.{card:03}"), 1);
        }
        if decomposition {
            give(&mut g, "compiler.boss.002", 1);
        }
        for (x, y, hp) in [
            (1950., 2050., 10000.),
            (1700., 2050., 20000.),
            (1900., 2150., 10000.),
            (
                1950. + 100. * 0.4f32.cos(),
                2050. + 100. * 0.4f32.sin(),
                20000.,
            ),
        ] {
            enemy(&mut g, x);
            let e = g.enemies.last_mut().unwrap();
            e.y = y;
            e.hp = hp;
            e.max_hp = hp;
            e.motion.armor = Some(0.);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.control.cursor = 150.;
        p.angle = 0.;
        p.fire = true;
        g.journal.trace = Some(Default::default());
        g.specialists();
        let trace = g.journal.trace.as_ref().unwrap();
        let hits: Vec<_> = trace
            .iter()
            .filter(|r| r["kind"] == "impact" && r["attack"] == "beam")
            .map(|r| {
                (
                    r["target"].as_u64().unwrap() as u32,
                    r["raw"].as_f64().unwrap(),
                )
            })
            .collect();
        assert!(g.field.lines.len() > 8 && g.field.lines.len() <= 64);
        for line in &g.field.lines {
            let dx = line.end[0] - line.start[0];
            let dy = line.end[1] - line.start[1];
            let distance = dx.hypot(dy);
            assert!(distance <= 760.01);
            let steps = (distance / 4.).ceil().max(1.) as u32;
            for i in 0..=steps {
                let f = i as f32 / steps as f32;
                assert!(g.map.free(
                    line.start[0] + f * dx,
                    line.start[1] + f * dy,
                    line.width / 2. - 0.02
                ));
            }
        }
        let geometry = serde_json::to_value(&g.field.lines).unwrap();
        let losses: Vec<_> = g.enemies.iter().map(|e| e.max_hp - e.hp).collect();
        if !decomposition {
            let contains = |i: usize, factor: f64| {
                hits.iter().any(|&(id, raw)| {
                    id == g.enemies[i].id && (raw - 10.078125 * factor).abs() < 0.0001
                })
            };
            assert!(contains(0, 1.) && contains(0, 0.6));
            assert!(contains(1, 0.8));
            assert!(contains(2, 1.));
            assert!(contains(3, 0.2));
            baseline = Some((geometry, hits, losses));
        } else {
            let (before_paths, before_hits, before_losses) = baseline.as_ref().unwrap();
            assert_eq!(&geometry, before_paths);
            assert_eq!(hits.len(), before_hits.len());
            let mut seen = std::collections::BTreeSet::new();
            for ((id, raw), (old_id, old_raw)) in hits.iter().zip(before_hits) {
                assert_eq!(id, old_id);
                let hp = g.enemies.iter().find(|e| e.id == *id).unwrap().max_hp as f64;
                let expected = if seen.insert(*id) {
                    hp * 0.005 / 8.
                } else {
                    0.
                };
                assert!((raw - old_raw - expected).abs() < 0.0001);
            }
            for (i, lost) in losses.iter().enumerate() {
                assert!((lost - before_losses[i] - g.enemies[i].max_hp * 0.005 / 8.).abs() < 0.01);
            }
        }
    }
}

#[test]
fn compiler_decomposition_is_one_max_health_component_per_target_not_per_ray() {
    for max in [10000., 20000.] {
        for extra in [0, 2] {
            for learned in [false, true] {
                let mut g = fixture(4);
                g.map.rects.clear();
                give(&mut g, "compiler.wave.046", extra);
                if learned {
                    give(&mut g, "compiler.boss.002", 1);
                }
                enemy(&mut g, 1850.);
                g.enemies[0].max_hp = max;
                g.enemies[0].hp = max;
                g.players.get_mut(&1).unwrap().kit.active = HZ + 1;
                let bonus = if learned { max * 0.005 / 8. } else { 0. };
                for tick in 1..=HZ {
                    g.tick = tick;
                    let hp = g.enemies[0].hp;
                    g.specialists();
                    let expected = if (tick - 1) % (HZ / 8) == 0 {
                        50. * (1 + extra) as f32 + bonus
                    } else {
                        0.
                    };
                    assert!((hp - g.enemies[0].hp - expected).abs() < 0.002);
                }
                let base = 8. * 50. * (1 + extra) as f32;
                assert!((max - g.enemies[0].hp - base - 8. * bonus).abs() < 0.005);
            }
        }
    }
}

#[test]
fn compiler_pierce_and_reflection_damage_follow_the_actual_paths() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.wave.001", 1);
        }
        enemy(&mut g, 1950.);
        enemy(&mut g, 2050.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert!((10000. - g.enemies[0].hp - 10.078125).abs() < 0.001);
        assert_eq!(g.enemies[1].hp < 10000., learned);
        if learned {
            assert_eq!(g.enemies[0].hp, g.enemies[1].hp);
        }
    }
    for (open, power, perfect) in [
        (false, 0, false),
        (true, 0, false),
        (true, 1, false),
        (true, 3, false),
        (true, 0, true),
    ] {
        let mut g = fixture(4);
        g.map.rects.clear();
        wall(&mut g, 1900.);
        give(&mut g, "compiler.wave.038", 1);
        if open {
            give(&mut g, "compiler.wave.002", 1);
        }
        give(&mut g, "compiler.wave.005", power);
        if perfect {
            give(&mut g, "compiler.wave.007", 1);
        }
        enemy(&mut g, 1650.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        let factor = if open {
            (if perfect { 1. } else { 0.8 }) * (1. + 0.2 * power as f32)
        } else {
            0.
        };
        assert!((10000. - g.enemies[0].hp - 10.078125 * factor).abs() < 0.002);
        assert_eq!(g.field.lines.len(), 1 + usize::from(open));
    }
}

#[test]
fn compiler_reflection_counts_and_split_depth_are_finite_and_damage_real_targets() {
    for (extra, multiple, split, segments) in [
        (0, 0, false, 2),
        (1, 0, false, 3),
        (3, 0, false, 5),
        (0, 1, false, 4),
        (0, 2, false, 6),
        (0, 0, true, 3),
        (1, 0, true, 5),
    ] {
        let mut g = fixture(4);
        g.map.rects.clear();
        wall(&mut g, 1740.);
        wall(&mut g, 1860.);
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.001", 1);
        give(&mut g, "compiler.wave.002", 1);
        give(&mut g, "compiler.wave.003", extra);
        give(&mut g, "compiler.wave.004", multiple);
        if split {
            give(&mut g, "compiler.wave.008", 1);
        }
        enemy(&mut g, 1815.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert_eq!(g.field.lines.len(), segments);
        let damage = 10000. - g.enemies[0].hp;
        let mut expected = 0.;
        let mut power = 10.078125;
        for generation in 0..=1 + extra + 2 * multiple {
            expected += power * if split && generation > 0 { 2. } else { 1. };
            power *= 0.8;
        }
        if !split {
            assert!((damage - expected).abs() < 0.005);
        } else {
            assert!(damage > 10.078125 * 1.8);
            assert!(damage <= expected + 0.005);
        }
    }
}

#[test]
fn compiler_reflection_range_extension_reaches_an_enemy_beyond_the_original_path() {
    for rank in [0, 1, 3] {
        let mut g = fixture(4);
        g.map.rects.clear();
        wall(&mut g, 1900.);
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.001", 1);
        give(&mut g, "compiler.wave.002", 1);
        give(&mut g, "compiler.wave.006", rank);
        enemy(&mut g, 1135.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        let travel: f32 = g
            .field
            .lines
            .iter()
            .map(|l| (l.end[0] - l.start[0]).hypot(l.end[1] - l.start[1]))
            .sum();
        assert!((travel - (760. + 76. * rank as f32)).abs() < 0.01);
        assert_eq!(g.enemies[0].hp < 10000., rank > 0);
    }
}

#[test]
fn compiler_prism_hits_one_enemy_per_branch_and_scales_only_refracted_power() {
    for (prism, extra, multiple, power) in [
        (false, 0, 0, 0),
        (true, 0, 0, 0),
        (true, 1, 0, 0),
        (true, 3, 0, 0),
        (true, 0, 1, 0),
        (true, 0, 2, 0),
        (true, 0, 0, 1),
        (true, 0, 0, 3),
    ] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if prism {
            give(&mut g, "compiler.wave.009", 1);
        }
        give(&mut g, "compiler.wave.010", extra);
        give(&mut g, "compiler.wave.011", multiple);
        give(&mut g, "compiler.wave.012", power);
        enemy(&mut g, 2000.);
        let branches = if prism { 2 + extra + 2 * multiple } else { 0 };
        for j in 0..6 {
            let a = 0.4 * (1 + j / 2) as f32 * if j % 2 == 0 { 1. } else { -1. };
            enemy(&mut g, 2000. + 140. * a.cos());
            g.enemies.last_mut().unwrap().y = 2050. + 140. * a.sin();
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert_eq!(g.field.lines.len(), 1 + branches as usize);
        assert!((10000. - g.enemies[0].hp - 10.078125).abs() < 0.001);
        for (i, e) in g.enemies.iter().skip(1).enumerate() {
            let expected = if i < branches as usize {
                10.078125 * 0.2 * (1. + 0.2 * power as f32)
            } else {
                0.
            };
            assert!((10000. - e.hp - expected).abs() < 0.002, "branch {i}");
        }
    }
}

#[test]
fn compiler_reverse_prism_and_piercing_prism_reach_separate_targets() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        for key in [
            "compiler.wave.038",
            "compiler.wave.001",
            "compiler.wave.009",
        ] {
            give(&mut g, key, 1);
        }
        if learned {
            give(&mut g, "compiler.wave.013", 1);
        }
        enemy(&mut g, 2000.);
        enemy(&mut g, 1700.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert_eq!(g.enemies[1].hp < 10000., learned);

        let mut g = fixture(4);
        g.map.rects.clear();
        for key in [
            "compiler.wave.038",
            "compiler.wave.001",
            "compiler.wave.009",
        ] {
            give(&mut g, key, 1);
        }
        if learned {
            give(&mut g, "compiler.wave.014", 1);
        }
        for x in [2000., 2300.] {
            enemy(&mut g, x);
            enemy(&mut g, x + 120. * 0.4_f32.cos());
            g.enemies.last_mut().unwrap().y = 2050. + 120. * 0.4_f32.sin();
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert!(g.enemies[0].hp < 10000.);
        assert!(g.enemies[1].hp < 10000.);
        assert!(g.enemies[2].hp < 10000.);
        assert_eq!(g.enemies[3].hp < 10000., learned);
    }
}

#[test]
fn compiler_emitters_converge_and_all_direction_cards_hit_their_own_targets() {
    for (extra, battery, power) in [
        (0, 0, 0),
        (1, 0, 0),
        (3, 0, 0),
        (0, 1, 0),
        (0, 2, 0),
        (1, 0, 3),
    ] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.015", extra);
        give(&mut g, "compiler.wave.016", battery);
        give(&mut g, "compiler.wave.017", power);
        let p = g.players.get_mut(&1).unwrap();
        p.control.cursor = 200.;
        p.fire = true;
        enemy(&mut g, 2000.);
        g.specialists();
        let n = extra + 3 * battery;
        assert_eq!(g.field.lines.len(), 1 + n as usize);
        let expected = 10.078125 * (1. + n as f32 * 0.6 * (1. + 0.2 * power as f32));
        assert!((10000. - g.enemies[0].hp - expected).abs() < 0.006);
    }
    for card in [0, 18, 19, 20] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if card == 20 {
            give(&mut g, "compiler.wave.019", 1);
        }
        if card != 0 {
            give(&mut g, &format!("compiler.wave.{card:03}"), 1);
        }
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            enemy(&mut g, 1800. + 200. * a.cos());
            g.enemies.last_mut().unwrap().y = 2050. + 200. * a.sin();
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        for (i, e) in g.enemies.iter().enumerate() {
            let hit = i == 0
                || card == 18 && i == 4
                || (card == 19 || card == 20) && i % 4 == 2
                || card == 20 && i % 2 == 1;
            let expected = if hit { 10.078125 } else { 0. };
            assert!(
                (10000. - e.hp - expected).abs() < 0.002,
                "card {card}, target {i}"
            );
        }
    }
}

#[test]
fn compiler_heat_reaches_real_threshold_then_ally_damage_uses_lower_armor() {
    for (learned, melting, cooling) in [
        (false, 0, 0),
        (true, 0, 0),
        (true, 1, 1),
        (true, 3, 3),
        (true, 5, 5),
    ] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.wave.021", 1);
        }
        give(&mut g, "compiler.wave.024", melting);
        give(&mut g, "compiler.wave.023", cooling);
        enemy(&mut g, 2010.);
        g.enemies[0].motion.armor = Some(100.);
        let id = g.enemies[0].id;
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..=5 * HZ {
            g.tick = t;
            g.specialists();
        }
        let heat = g.field.heat.get(&id).copied().unwrap_or_default();
        assert_eq!(heat, if learned { 100. } else { 0. });
        let remaining_armor = if learned {
            100. * (1. - 0.4 * (1. + 0.2 * melting as f32))
        } else {
            100.
        };
        let hp = g.enemies[0].hp;
        g.enemies[0].impact(g.tick, 2, 100., &mut g.journal);
        assert!((hp - g.enemies[0].hp - 10000. / (100. + remaining_armor)).abs() < 0.002);
        let hp = g.enemies[0].hp;
        g.tick += 1;
        g.specialists();
        let raw = if learned { 25. } else { 20. };
        assert!((hp - g.enemies[0].hp - raw * 100. / (100. + remaining_armor)).abs() < 0.002);
        g.players.get_mut(&1).unwrap().fire = false;
        for _ in 0..HZ {
            g.tick += 1;
            g.specialists();
        }
        let heat = g.field.heat.get(&id).copied().unwrap_or_default();
        if learned {
            let expected = 100. - 25. / (1. + 0.25 * cooling as f32);
            assert!((heat - expected).abs() < 0.005);
        } else {
            assert_eq!(heat, 0.);
        }
        let hp = g.enemies[0].hp;
        g.enemies[0].impact(g.tick, 2, 100., &mut g.journal);
        assert_eq!(hp - g.enemies[0].hp, 50.);
    }
}

#[test]
fn compiler_heating_speed_and_hot_shield_and_hot_damage_are_independent() {
    for rank in [0, 1, 3, 5] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.021", 1);
        give(&mut g, "compiler.wave.022", rank);
        enemy(&mut g, 2010.);
        let id = g.enemies[0].id;
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..=HZ {
            g.tick = t;
            g.specialists();
        }
        let expected = 20. * (1. + 0.2 * rank as f32);
        assert!((g.field.heat[&id] - expected).abs() < 0.002);
    }
    for (shield, double) in [(0, false), (1, false), (3, false), (5, false), (0, true)] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.021", 1);
        give(&mut g, "compiler.wave.025", shield);
        if double {
            give(&mut g, "compiler.wave.028", 1);
        }
        enemy(&mut g, 2010.);
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..=5 * HZ {
            g.tick = t;
            g.specialists();
        }
        g.enemies[0].protection.shield = 1000.;
        let hp = g.enemies[0].hp;
        g.tick += 1;
        g.specialists();
        let raw = if double { 50. } else { 25. };
        let loss = raw * (1. + 0.5 * shield as f32);
        assert_eq!(1000. - g.enemies[0].protection.shield, loss);
        assert_eq!(g.enemies[0].hp, hp);
        g.enemies[0].protection.shield = 0.;
        g.tick += HZ / 8;
        g.specialists();
        assert_eq!(hp - g.enemies[0].hp, raw);
    }
}

#[test]
fn compiler_maximum_heat_spreads_only_nearby_and_shock_triggers_once_per_crossing() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.021", 1);
        if learned {
            give(&mut g, "compiler.wave.026", 1);
            give(&mut g, "compiler.wave.027", 1);
        }
        for y in [2050., 2140., 2200.] {
            enemy(&mut g, 2010.);
            g.enemies.last_mut().unwrap().y = y;
        }
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..5 * HZ {
            g.tick = t;
            g.specialists();
        }
        let hp = g.enemies[0].hp;
        g.tick = 5 * HZ;
        g.specialists();
        assert_eq!(hp - g.enemies[0].hp, if learned { 80. } else { 0. });
        let id = g.enemies[1].id;
        for t in 5 * HZ + 1..=6 * HZ {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(
            g.field.heat.get(&id).copied().unwrap_or_default(),
            if learned { 10.15625 } else { 0. }
        );
        assert!(!g.field.heat.contains_key(&g.enemies[2].id));
        let loss = hp - g.enemies[0].hp;
        assert_eq!(loss, 8. * 25. + if learned { 80. } else { 0. });
        // A genuine second crossing, after cooling by one tick, may shock again.
        g.players.get_mut(&1).unwrap().fire = false;
        g.tick += 1;
        g.specialists();
        g.players.get_mut(&1).unwrap().fire = true;
        let hp = g.enemies[0].hp;
        for _ in 0..2 {
            g.tick += 1;
            g.specialists();
        }
        let expected = 10.078125 + if learned { 80. } else { 0. };
        assert!((hp - g.enemies[0].hp - expected).abs() < 0.002);
    }
}

#[test]
fn compiler_thermal_zone_width_duration_damage_and_heat_match_actual_effects() {
    for rank in [0, 1, 3, 5] {
        for warmed in [false, true] {
            let mut g = fixture(4);
            g.map.rects.clear();
            give(&mut g, "compiler.wave.038", 1);
            give(&mut g, "compiler.wave.029", 1);
            give(&mut g, "compiler.wave.030", rank);
            give(&mut g, "compiler.wave.031", rank);
            give(&mut g, "compiler.wave.032", rank);
            if warmed {
                give(&mut g, "compiler.wave.034", 1);
            }
            g.players.get_mut(&1).unwrap().fire = true;
            g.specialists();
            g.players.get_mut(&1).unwrap().fire = false;
            enemy(&mut g, 1950.);
            let id = g.enemies[0].id;
            for t in 2..=HZ {
                g.tick = t;
                g.specialists();
            }
            let width = 16. * (1. + 0.25 * rank as f32);
            assert!(
                g.field
                    .lines
                    .iter()
                    .any(|l| l.kind == "thermal" && l.width == width)
            );
            let hit = 0.25 * 10.078125 * (1. + 0.25 * rank as f32);
            assert!((10000. - g.enemies[0].hp - 8. * hit).abs() < 0.008);
            let expected_heat = if warmed { 63. * 20. / HZ as f32 } else { 0. };
            assert_eq!(
                g.field.heat.get(&id).copied().unwrap_or_default(),
                expected_heat
            );
            let expires = 1 + (2 + rank) * HZ;
            g.tick = expires - 1;
            g.specialists();
            assert!(g.field.lines.iter().any(|l| l.kind == "thermal"));
            g.tick = expires;
            g.specialists();
            assert!(!g.field.lines.iter().any(|l| l.kind == "thermal"));
        }
    }
}

#[test]
fn compiler_residual_beam_uses_full_prior_power_for_two_seconds_after_release() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.wave.033", 1);
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        g.players.get_mut(&1).unwrap().fire = false;
        enemy(&mut g, 1950.);
        for t in 2..2 + 2 * HZ {
            g.tick = t;
            g.specialists();
        }
        let wanted = if learned { 16. * 10.078125 } else { 0. };
        assert!((10000. - g.enemies[0].hp - wanted).abs() < 0.01);
        g.tick += 1;
        g.specialists();
        assert!(g.field.lines.is_empty());
    }
}

#[test]
fn compiler_energy_capacity_retention_precharge_and_movement_are_real() {
    for rank in [0, 1, 3, 7] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.035", rank);
        g.players.get_mut(&1).unwrap().fire = true;
        let max = 1. + 0.25 * rank as f32;
        for t in 1..=4 * HZ * 2 {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(g.players[&1].kit.power, max);
        enemy(&mut g, 1950.);
        g.tick += HZ / 8;
        g.specialists();
        assert_eq!(10000. - g.enemies[0].hp, 10. * (1. + max));
    }
    for rank in [0, 1, 2, 3] {
        let mut g = fixture(4);
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.036", rank);
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..=2 * HZ {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(g.players[&1].kit.power, 1.);
        g.tick += 1;
        g.players.get_mut(&1).unwrap().fire = false;
        g.specialists();
        assert_eq!(g.players[&1].kit.power, 0.25 * rank as f32);
        g.tick += 1;
        g.specialists();
        assert_eq!(g.players[&1].kit.power, 0.25 * rank as f32);
    }
    for learned in [false, true] {
        let mut g = fixture(4);
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.wave.039", 1);
        }
        enemy(&mut g, 1950.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        let wanted = 10.078125 + if learned { 5. } else { 0. };
        assert!((10000. - g.enemies[0].hp - wanted).abs() < 0.001);

        let mut g = fixture(4);
        g.map.rects.clear();
        if learned {
            give(&mut g, "compiler.wave.040", 1);
        }
        let start = g.players[&1].x;
        for t in 1..=HZ {
            g.tick = t;
            let p = g.players.get_mut(&1).unwrap();
            p.last_input = t;
            p.dir = [1., 0.];
            g.abilities();
            g.specialists();
        }
        assert!(g.players[&1].x > start);
        assert_eq!(g.players[&1].kit.power, if learned { 0.5 } else { 0. });
        g.players.get_mut(&1).unwrap().dir = [0., 0.];
        g.tick += 1;
        g.specialists();
        assert_eq!(g.players[&1].kit.power, if learned { 0.5 } else { 0. });
    }
}

#[test]
fn compiler_beam_interception_uses_real_contact_probability_and_removes_each_shot_once() {
    for (enabled, rank, heal, barrier) in [
        (false, 0, false, false),
        (true, 0, false, false),
        (true, 1, false, false),
        (true, 3, true, false),
        (true, 5, false, true),
        (true, 5, true, true),
    ] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if enabled {
            give(&mut g, "compiler.wave.041", 1);
        }
        give(&mut g, "compiler.wave.042", rank);
        if heal {
            give(&mut g, "compiler.wave.043", 1);
        }
        if barrier {
            give(&mut g, "compiler.wave.044", 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.max_hp = 10000;
        p.hp = 10.;
        p.fire = true;
        for i in 0..1000 {
            g.bullets.push(Bullet {
                id: 10000 + i,
                owner: 999,
                kind: "hostile",
                x: 2000.,
                y: 2050.,
                r: 4.,
                vx: 0.,
                vy: 0.,
                expires: HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
        for (id, kind, y) in [(20000, "hostile", 2200.), (20001, "bullet", 2050.)] {
            g.bullets.push(Bullet {
                id,
                owner: 999,
                kind,
                x: 2000.,
                y,
                r: 4.,
                vx: 0.,
                vy: 0.,
                expires: HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
        g.specialists();
        let removed = 1002 - g.bullets.len();
        if enabled {
            let expected = 0.25 + 0.1 * rank as f32;
            assert!((removed as f32 / 1000. - expected).abs() < 0.05);
        } else {
            assert_eq!(removed, 0);
        }
        assert!(g.bullets.iter().any(|b| b.id == 20000));
        assert!(g.bullets.iter().any(|b| b.id == 20001));
        let p = &g.players[&1];
        assert_eq!(p.hp, 10. + if heal { 2. * removed as f32 } else { 0. });
        assert_eq!(
            p.protection.shield,
            if barrier { 2. * removed as f32 } else { 0. }
        );
        let left = g.bullets.len();
        g.tick += 1;
        g.specialists();
        assert_eq!(g.bullets.len(), left);
    }
}

#[test]
fn compiler_secondary_width_count_and_optical_inheritance_hit_actual_targets() {
    for rank in [0, 1, 3, 7] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.045", rank);
        enemy(&mut g, 1950.);
        let e = &mut g.enemies[0];
        // The target misses the base 58 px ultimate but is reached by
        // the additional width granted by the talent.
        e.y += e.r + 31.;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.abilities();
        g.specialists();
        let width = 58. * (1. + 0.3 * rank as f32);
        assert!((g.field.lines[0].width - width).abs() < 0.001);
        assert_eq!(g.enemies[0].hp, if rank == 0 { 10000. } else { 9950. });

        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.046", rank);
        enemy(&mut g, 1820.);
        g.players.get_mut(&1).unwrap().secondary = true;
        g.abilities();
        g.specialists();
        assert_eq!(g.field.lines.len(), 1 + rank as usize);
        assert_eq!(10000. - g.enemies[0].hp, 50. * (1 + rank) as f32);
    }
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.018", 1);
        if learned {
            give(&mut g, "compiler.wave.050", 1);
        }
        enemy(&mut g, 1950.);
        enemy(&mut g, 1650.);
        g.players.get_mut(&1).unwrap().secondary = true;
        g.abilities();
        g.specialists();
        assert_eq!(g.enemies[0].hp, 9950.);
        assert_eq!(g.enemies[1].hp, if learned { 9950. } else { 10000. });
    }
}

#[test]
fn compiler_full_compilation_restores_prototype_reach_without_free_piercing() {
    for pierce in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        // Both targets lie beyond the unmodified primary range.
        enemy(&mut g, 2800.);
        enemy(&mut g, 3200.);
        if pierce {
            give(&mut g, "compiler.wave.001", 1);
        }
        give(&mut g, "compiler.wave.038", 1);
        let p = g.players.get_mut(&1).unwrap();
        p.fire = true;
        g.specialists();
        assert_eq!(g.field.lines[0].width, 16.);
        assert_eq!(g.field.lines[0].end[0] - g.field.lines[0].start[0], 760.);
        assert!(g.enemies.iter().all(|e| e.hp == 10000.));
        g.tick += HZ / 8;
        g.players.get_mut(&1).unwrap().secondary = true;
        g.abilities();
        g.specialists();
        let line = g
            .field
            .lines
            .iter()
            .find(|l| l.kind == "overdrive")
            .unwrap();
        assert_eq!(line.width, 58.);
        let travel = line.end[0] - line.start[0];
        if pierce {
            assert_eq!(travel, 1700.);
        } else {
            assert!(travel > 760. && travel < 1000.);
        }
        assert_eq!(g.enemies[0].hp, 9950.);
        assert_eq!(g.enemies[1].hp, if pierce { 9950. } else { 10000. });
    }
    let mut g = fixture(4);
    g.map.rects.clear();
    wall(&mut g, 2500.);
    enemy(&mut g, 2800.);
    give(&mut g, "compiler.wave.001", 1);
    g.players.get_mut(&1).unwrap().secondary = true;
    g.abilities();
    g.specialists();
    let line = g
        .field
        .lines
        .iter()
        .find(|l| l.kind == "overdrive")
        .unwrap();
    assert!(line.end[0] < 2500.);
    assert_eq!(g.enemies[0].hp, 10000.);
}

#[test]
fn compiler_secondary_and_shift_spend_separate_reserves_and_hud_tracks_them() {
    for rank in [0, 1, 2, 3] {
        let mut g = fixture(4);
        give(&mut g, "compiler.wave.048", rank);
        give(&mut g, "compiler.wave.056", rank);
        for t in 2..=6 {
            g.tick = t;
            let p = g.players.get_mut(&1).unwrap();
            let previous = (p.kit.active, p.boost_until);
            p.secondary = true;
            p.shift = true;
            g.abilities();
            let p = g.players.get_mut(&1).unwrap();
            assert_eq!(p.kit.active > previous.0, t <= 2 + rank);
            assert_eq!(p.boost_until > previous.1, t <= 2 + rank);
            p.read_gauges(t);
            let stock = (rank > 0).then_some([(2 + rank).saturating_sub(t), 1 + rank]);
            assert_eq!(p.gauges.alt_stock, stock);
            assert_eq!(p.gauges.shift_stock, stock);
            assert_eq!(p.gauges.alt[1], 2 + p.ability_ticks(false));
            assert_eq!(p.gauges.shift[1], 2 + p.ability_ticks(true));
            if rank > 0 {
                for (shift, bars) in [(false, &p.gauges.alt_bars), (true, &p.gauges.shift_bars)] {
                    assert_eq!(bars.len(), (t - 1).min(rank + 1) as usize);
                    for (i, bar) in bars.iter().enumerate() {
                        let start = 2 + i as u32;
                        assert_eq!(*bar, [start, start + p.ability_ticks(shift)]);
                    }
                }
            }
        }
        let alt_due = g.players[&1].secondary_until;
        let shift_due = g.players[&1].shift_until;
        for (is_shift, due) in [(true, shift_due), (false, alt_due)] {
            let until = |g: &Game| {
                let p = &g.players[&1];
                if is_shift {
                    p.boost_until
                } else {
                    p.kit.active
                }
            };
            for t in [due - 1, due, due + 1] {
                g.tick = t;
                let old = until(&g);
                let p = g.players.get_mut(&1).unwrap();
                p.last_input = t;
                if is_shift {
                    p.shift = true;
                } else {
                    p.secondary = true;
                }
                g.abilities();
                assert_eq!(until(&g) > old, t == due || t == due + 1 && rank > 0);
            }
        }
    }
}

#[test]
fn compiler_secondary_repeats_once_without_spending_another_charge() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        if learned {
            give(&mut g, "compiler.wave.049", 1);
        }
        enemy(&mut g, 1950.);
        g.players.get_mut(&1).unwrap().secondary = true;
        g.abilities();
        g.specialists();
        let end = g.players[&1].kit.active;
        let due = g.players[&1].secondary_until;
        for t in 2..=end + 2 * HZ {
            g.tick = t;
            g.abilities();
            g.specialists();
        }
        assert_eq!(g.players[&1].secondary_until, due);
        assert_eq!(g.players[&1].kit.active, end + if learned { 96 } else { 0 });
        assert_eq!(10000. - g.enemies[0].hp, if learned { 1200. } else { 600. });
    }
}

#[test]
fn compiler_shift_duration_stride_barrier_and_beam_power_are_applied() {
    for rank in [0, 1, 3, 5] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        for id in 52..=55 {
            give(&mut g, &format!("compiler.wave.{id:03}"), rank);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.dir = [1., 0.];
        p.fire = true;
        p.shift = true;
        let x = p.x;
        g.abilities();
        let p = &g.players[&1];
        let stride = (p.x - x) / (SPEED[4] / HZ as f32);
        assert!((stride - (1. + 0.2 * rank as f32)).abs() < 0.0001);
        assert_eq!(p.boost_until, 1 + (4 + rank) * HZ);
        assert_eq!(p.protection.shield, 30. * rank as f32);
        enemy(&mut g, 2000.);
        g.specialists();
        let loss = 10.078125 * (1. + 0.3 * rank as f32);
        assert!((10000. - g.enemies[0].hp - loss).abs() < 0.001);
        g.tick = g.players[&1].boost_until;
        let p = g.players.get_mut(&1).unwrap();
        p.last_input = g.tick;
        let x = p.x;
        g.abilities();
        let stride = (g.players[&1].x - x) / (SPEED[4] / HZ as f32);
        assert!((stride - 0.25).abs() < 0.0001);
        let hp = g.enemies[0].hp;
        g.specialists();
        assert!((hp - g.enemies[0].hp - 10.15625).abs() < 0.001);
    }
}

#[test]
fn compiler_parallel_shift_and_optical_battery_affect_actual_emitter_hits() {
    for (shift, learned, battery) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (false, true, false),
        (false, false, true),
        (true, true, true),
    ] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.015", 1);
        if learned {
            give(&mut g, "compiler.wave.058", 1);
        }
        if battery {
            give(&mut g, "compiler.wave.064", 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.control.cursor = 200.;
        p.fire = true;
        p.shift = shift;
        g.abilities();
        enemy(&mut g, 2000.);
        g.specialists();
        let n = (1 + if battery { 5 } else { 0 }) * if shift && learned { 2 } else { 1 };
        assert_eq!(g.field.lines.len(), 1 + n);
        let power = 0.6 * if battery { 0.65 } else { 1. };
        let loss = 10.078125 * (1. + n as f32 * power);
        assert!((10000. - g.enemies[0].hp - loss).abs() < 0.01);
    }
}

#[test]
fn compiler_wide_long_and_light_builds_have_real_tradeoffs() {
    for card in [0, 60, 61, 62] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if card != 0 {
            give(&mut g, &format!("compiler.wave.{card:03}"), 1);
        }
        enemy(&mut g, 2000.);
        let p = g.players.get_mut(&1).unwrap();
        p.fire = true;
        g.specialists();
        let width = if card == 60 { 32. } else { 16. };
        assert_eq!(g.field.lines[0].width, width);
        let power = match card {
            60 => 0.8,
            62 => 0.95,
            _ => 1.,
        };
        assert!((10000. - g.enemies[0].hp - 10.078125 * power).abs() < 0.001);
        let p = g.players.get_mut(&1).unwrap();
        p.dir = [1., 0.];
        p.control.aim = 1.;
        let x = p.x;
        g.abilities();
        let p = &g.players[&1];
        let stride = (p.x - x) / (SPEED[4] / HZ as f32);
        let want = if card == 62 {
            0.25 + 0.25 * 0.3 / 0.55
        } else {
            0.25
        };
        assert!((stride - want).abs() < 0.0001);
        let turn = p.angle / (std::f32::consts::TAU / HZ as f32);
        assert!((turn - if card == 61 { 0.2 } else { 0.25 }).abs() < 0.0001);

        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if card != 0 {
            give(&mut g, &format!("compiler.wave.{card:03}"), 1);
        }
        enemy(&mut g, 2900.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert_eq!(g.enemies[0].hp < 10000., card == 61);
    }
}

#[test]
fn compiler_large_capacity_hot_build_and_powerful_secondary_have_real_costs() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.wave.065", 1);
        }
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..=12 * HZ {
            g.tick = t;
            g.specialists();
            if t == HZ {
                assert_eq!(g.players[&1].kit.power, if learned { 0.25 } else { 0.5 });
            }
        }
        assert_eq!(g.players[&1].kit.power, if learned { 3. } else { 1. });

        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.021", 1);
        if learned {
            give(&mut g, "compiler.wave.066", 1);
        }
        enemy(&mut g, 2000.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        let loss = 10.078125 * if learned { 0.8 } else { 1. };
        assert!((10000. - g.enemies[0].hp - loss).abs() < 0.001);
        for t in 2..=HZ {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(
            g.field.heat[&g.enemies[0].id],
            if learned { 60. } else { 20. }
        );

        let mut g = fixture(4);
        g.map.rects.clear();
        if learned {
            give(&mut g, "compiler.wave.067", 1);
        }
        enemy(&mut g, 2000.);
        g.players.get_mut(&1).unwrap().secondary = true;
        g.abilities();
        g.specialists();
        assert_eq!(10000. - g.enemies[0].hp, if learned { 150. } else { 50. });
        let due = 1 + if learned { 24 * HZ } else { 12 * HZ };
        assert_eq!(g.players[&1].secondary_until, due);
        for t in [due - 1, due] {
            g.tick = t;
            let p = g.players.get_mut(&1).unwrap();
            p.last_input = t;
            p.secondary = true;
            let prior = p.kit.active;
            g.abilities();
            assert_eq!(g.players[&1].kit.active > prior, t == due);
        }
    }
}

#[test]
fn compiler_shop_series_modify_real_beams_energy_controls_and_secondary() {
    let series = [
        [0.15, 0.30, 0.50, 0.85],
        [0.15, 0.25, 0.40, 0.65],
        [0.15, 0.30, 0.50, 0.85],
        [0.15, 0.30, 0.50, 0.85],
        [0.05, 0.10, 0.20, 0.35],
        [0.10, 0.20, 0.35, 0.60],
        [0.20, 0.40, 0.70, 1.00],
    ];
    for (group, values) in series.iter().enumerate() {
        for (rarity, amount) in values.iter().enumerate() {
            for rank in [0, 1, 7] {
                let mut g = fixture(4);
                g.map.rects.clear();
                g.map.w = 10000.;
                give(&mut g, "compiler.wave.038", 1);
                let id = group * 4 + rarity + 1;
                if rank > 0 {
                    let key = format!("compiler.shop.{id:03}");
                    g.lab_level(1, 1, &key, rank, false).unwrap();
                }
                let bonus = *amount * rank as f32;
                match group {
                    0 | 1 | 2 => {
                        g.players.get_mut(&1).unwrap().fire = true;
                        g.specialists();
                        let line = &g.field.lines[0];
                        let width = 16. * if group == 0 { 1. + bonus } else { 1. };
                        let distance = 760. * if group == 1 { 1. + bonus } else { 1. };
                        assert!((line.width - width).abs() < 0.001);
                        assert!((line.end[0] - line.start[0] - distance).abs() < 0.002);
                        if group == 2 {
                            let expected = (1. + bonus) / (2 * HZ) as f32;
                            assert!((g.players[&1].kit.power - expected).abs() < 0.00001);
                        }
                        if group == 0 || group == 1 {
                            let x = if group == 1 {
                                1800. + 760. + 80.
                            } else {
                                2000.
                            };
                            enemy(&mut g, x);
                            if group == 0 {
                                let target = &mut g.enemies[0];
                                target.y += target.r + 8. + 0.5;
                            }
                            g.tick += HZ / 8;
                            g.specialists();
                            assert_eq!(g.enemies[0].hp < 10000., rank > 0);
                        }
                    }
                    3 | 4 => {
                        let p = g.players.get_mut(&1).unwrap();
                        p.fire = true;
                        p.dir = [1., 0.];
                        p.control.aim = 1.;
                        let before = p.x;
                        g.abilities();
                        let p = &g.players[&1];
                        let stride = (p.x - before) / (SPEED[4] / HZ as f32);
                        let turn = p.angle / (std::f32::consts::TAU / HZ as f32);
                        let b = if group == 3 { 0.25 * bonus } else { bonus };
                        let expected = 0.25 + 0.25 * b / (0.25 + b);
                        let expected_stride = if group == 4 { expected } else { 0.25 };
                        let expected_turn = if group == 3 { expected } else { 0.25 };
                        assert!((stride - expected_stride).abs() < 0.0001);
                        assert!((turn - expected_turn).abs() < 0.0001);
                    }
                    _ => {
                        enemy(&mut g, 2000.);
                        g.players.get_mut(&1).unwrap().secondary = true;
                        g.abilities();
                        g.specialists();
                        let loss = 50. * if group == 5 { 1. + bonus } else { 1. };
                        assert!((10000. - g.enemies[0].hp - loss).abs() < 0.001);
                        let seconds = 1.5 + if group == 6 { bonus } else { 0. };
                        let due = 1 + (seconds * HZ as f32).round() as u32;
                        assert_eq!(g.players[&1].kit.active, due);
                        g.tick = due;
                        g.specialists();
                        assert!(g.field.lines.is_empty());
                    }
                }
            }
        }
    }
}

#[test]
fn compiler_legend_overheat_and_thermal_memory_change_actual_damage_and_cooling() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.021", 1);
        if learned {
            give(&mut g, "compiler.boss.003", 1);
        }
        enemy(&mut g, 2000.);
        let id = g.enemies[0].id;
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..=10 * HZ {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(g.field.heat[&id], if learned { 200. } else { 100. });
        let hp = g.enemies[0].hp;
        g.tick += 1;
        g.specialists();
        assert_eq!(hp - g.enemies[0].hp, if learned { 30. } else { 25. });

        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.021", 1);
        if learned {
            give(&mut g, "compiler.boss.009", 1);
        }
        enemy(&mut g, 2000.);
        let id = g.enemies[0].id;
        g.players.get_mut(&1).unwrap().fire = true;
        for t in 1..=5 * HZ {
            g.tick = t;
            g.specialists();
        }
        g.players.get_mut(&1).unwrap().fire = false;
        for t in 5 * HZ + 1..10 * HZ {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(
            g.field.heat.get(&id).copied().unwrap_or_default(),
            if learned { 100. } else { 0. }
        );
        g.tick = 10 * HZ;
        g.specialists();
        if learned {
            assert_eq!(g.field.heat[&id], 100. - 25. / HZ as f32);
        }
    }
}

#[test]
fn compiler_legend_armor_shields_movement_static_and_prior_bosses_are_real() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.boss.004", 1);
        }
        enemy(&mut g, 2000.);
        g.enemies[0].motion.armor = Some(100.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        let wanted = 10.078125 * if learned { 1. } else { 0.5 };
        assert!((10000. - g.enemies[0].hp - wanted).abs() < 0.001);
        g.enemies[0].motion.armor = Some(0.);
        g.enemies[0].protection.shield = 1000.;
        let hp = g.enemies[0].hp;
        g.tick += HZ / 8;
        g.specialists();
        let wanted = 10.15625 * if learned { 2. } else { 1. };
        assert!((1000. - g.enemies[0].protection.shield - wanted).abs() < 0.001);
        assert_eq!(g.enemies[0].hp, hp);

        for (alt, shift) in [(false, false), (true, false), (true, true)] {
            let mut g = fixture(4);
            g.map.rects.clear();
            if learned {
                give(&mut g, "compiler.boss.011", 1);
            }
            let p = g.players.get_mut(&1).unwrap();
            p.dir = [1., 0.];
            p.control.aim = 1.;
            p.fire = !alt;
            p.secondary = alt;
            p.shift = shift;
            let x = p.x;
            g.abilities();
            let p = &g.players[&1];
            let base = if alt { 0.1 } else { 0.25 };
            let stride = (p.x - x) / (SPEED[4] / HZ as f32);
            let want = if learned {
                1. + if shift { 0.4 } else { 0. }
            } else {
                base
            };
            assert!((stride - want).abs() < 0.0001);
            let turn = p.angle / (std::f32::consts::TAU / HZ as f32);
            assert!((turn - if learned { 1. } else { base }).abs() < 0.0001);
        }

        for (moving, completed) in [(false, 0), (true, 0), (false, 11), (true, 32)] {
            let mut g = fixture(4);
            g.map.rects.clear();
            give(&mut g, "compiler.wave.038", 1);
            if learned {
                give(&mut g, "compiler.boss.012", 1);
                give(&mut g, "compiler.boss.015", 1);
            }
            enemy(&mut g, 2000.);
            let p = g.players.get_mut(&1).unwrap();
            p.fire = true;
            p.dir = if moving { [1., 0.] } else { [0., 0.] };
            p.stats.completed = completed;
            g.specialists();
            let expected = 10.078125
                * if learned && !moving { 2. } else { 1. }
                * if learned {
                    1. + 0.2 * (completed / 4) as f32
                } else {
                    1.
                };
            assert!((10000. - g.enemies[0].hp - expected).abs() < 0.002);
        }
    }
}

#[test]
fn compiler_legend_recursive_prism_reaches_three_finite_generations() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.009", 1);
        if learned {
            give(&mut g, "compiler.boss.006", 1);
        }
        let mut x = 2000.;
        let mut y = 2050.;
        enemy(&mut g, x);
        for depth in 1..=4 {
            let angle = 0.4 * depth as f32;
            x += 160. * angle.cos();
            y += 160. * angle.sin();
            enemy(&mut g, x);
            g.enemies.last_mut().unwrap().y = y;
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        for (i, e) in g.enemies.iter().enumerate() {
            let expected = if i <= if learned { 3 } else { 1 } {
                10.078125 * 0.2_f32.powi(i as i32)
            } else {
                0.
            };
            assert!((10000. - e.hp - expected).abs() < 0.002, "generation {i}");
        }
    }
}

#[test]
fn compiler_legend_reflections_increase_power_and_leave_real_residual_paths() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        wall(&mut g, 1740.);
        wall(&mut g, 1860.);
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.001", 1);
        give(&mut g, "compiler.wave.002", 1);
        give(&mut g, "compiler.wave.003", 2);
        if learned {
            give(&mut g, "compiler.boss.007", 1);
        }
        enemy(&mut g, 1815.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        let factor = if learned {
            1. + 1.5 + 2. + 2.5
        } else {
            1. + 0.8 + 0.64 + 0.512
        };
        assert!((10000. - g.enemies[0].hp - 10.078125 * factor).abs() < 0.005);

        let mut g = fixture(4);
        g.map.rects.clear();
        wall(&mut g, 1900.);
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.002", 1);
        if learned {
            give(&mut g, "compiler.boss.014", 1);
        }
        enemy(&mut g, 1650.);
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        let hp = g.enemies[0].hp;
        g.players.get_mut(&1).unwrap().fire = false;
        for t in 2..2 + HZ {
            g.tick = t;
            g.specialists();
        }
        let wanted = if learned { 8. * 10.078125 * 0.8 } else { 0. };
        assert!((hp - g.enemies[0].hp - wanted).abs() < 0.005);
        g.tick += 1;
        g.specialists();
        assert!(g.field.lines.is_empty());
    }
}

#[test]
fn compiler_legend_cascade_hits_three_targets_without_a_second_generation() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.boss.008", 1);
        }
        enemy(&mut g, 2000.);
        g.enemies[0].hp = 1.;
        for j in 0..3 {
            let a = std::f32::consts::TAU * j as f32 / 3.;
            enemy(&mut g, 2000. + 160. * a.cos());
            let e = g.enemies.last_mut().unwrap();
            e.y = 2050. + 160. * a.sin();
            e.hp = 5.;
        }
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert_eq!(g.enemies[0].hp, 0.);
        g.players.get_mut(&1).unwrap().fire = false;
        for t in 2..=HZ {
            g.tick = t;
            g.specialists();
            assert_eq!(g.field.lines.len(), if learned { 3 } else { 0 });
        }
        for e in &g.enemies[1..] {
            assert_eq!(e.hp, if learned { 0. } else { 5. });
        }
        g.tick += 1;
        g.specialists();
        assert!(g.field.lines.is_empty());
    }
}

#[test]
fn compiler_legend_motion_traces_and_interception_capacity_apply_to_gameplay() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        if learned {
            give(&mut g, "compiler.boss.010", 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.dir = [1., 0.];
        p.fire = true;
        g.specialists();
        assert_eq!(g.field.lines.len(), if learned { 2 } else { 1 });
        g.tick += 1;
        g.players.get_mut(&1).unwrap().x += 16.;
        g.specialists();
        assert_eq!(g.field.lines.len(), if learned { 2 } else { 1 });
        g.tick += 1;
        g.players.get_mut(&1).unwrap().x += 16.;
        g.specialists();
        assert_eq!(g.field.lines.len(), if learned { 3 } else { 1 });
        g.players.get_mut(&1).unwrap().fire = false;
        enemy(&mut g, 2000.);
        for t in 4..=2 * HZ + 3 {
            g.tick = t;
            g.specialists();
        }
        let expected = if learned {
            16. * 0.3 * (10.078125 + 10.234375)
        } else {
            0.
        };
        assert!((10000. - g.enemies[0].hp - expected).abs() < 0.012);
        assert!(g.field.lines.is_empty());

        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.041", 1);
        give(&mut g, "compiler.wave.042", 5);
        if learned {
            give(&mut g, "compiler.boss.013", 1);
        }
        g.players.get_mut(&1).unwrap().fire = true;
        for i in 0..1000 {
            g.bullets.push(Bullet {
                id: 10000 + i,
                owner: 999,
                kind: "hostile",
                x: 2000.,
                y: 2050.,
                r: 4.,
                vx: 0.,
                vy: 0.,
                expires: HZ,
                flight: Default::default(),
                ignore: None,
            });
        }
        g.specialists();
        let intercepted = 1000 - g.bullets.len();
        assert!((700..800).contains(&intercepted));
        g.bullets.clear();
        for t in 2..=4 * HZ {
            g.tick = t;
            g.specialists();
        }
        let cap = if learned {
            1. + 0.01 * (intercepted / 20) as f32
        } else {
            1.
        };
        assert!((g.players[&1].kit.power - cap).abs() < 0.00001);
    }
}

#[test]
fn compiler_cascade_inherits_piercing_optics_in_actual_secondary_rays() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.boss.008", 1);
        if learned {
            give(&mut g, "compiler.wave.001", 1);
        }
        enemy(&mut g, 2000.);
        g.enemies[0].hp = 1.;
        g.players.get_mut(&1).unwrap().fire = true;
        g.specialists();
        assert_eq!(g.enemies[0].hp, 0.);
        g.players.get_mut(&1).unwrap().fire = false;
        enemy(&mut g, 2160.);
        enemy(&mut g, 2320.);
        for t in 2..=9 {
            g.tick = t;
            g.specialists();
        }
        assert_eq!(g.enemies[1].hp, 9990.);
        assert_eq!(g.enemies[2].hp, if learned { 9990. } else { 10000. });
    }
}

#[test]
fn compiler_continuity_draws_coincident_residuals_once_without_losing_power() {
    for learned in [false, true] {
        let mut g = fixture(4);
        g.map.rects.clear();
        give(&mut g, "compiler.wave.038", 1);
        give(&mut g, "compiler.wave.029", 1);
        give(&mut g, "compiler.boss.010", 1);
        if learned {
            give(&mut g, "compiler.boss.014", 1);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.dir = [1., 0.];
        p.fire = true;
        g.specialists();
        let n = g.field.lines.iter().filter(|l| l.kind == "thermal").count();
        assert_eq!(n, if learned { 1 } else { 2 });
        g.players.get_mut(&1).unwrap().fire = false;
        enemy(&mut g, 2000.);
        for t in 2..=2 * HZ {
            g.tick = t;
            g.specialists();
            let n = g.field.lines.iter().filter(|l| l.kind == "thermal").count();
            assert_eq!(n, if learned { 1 } else { 2 });
        }
        let loss = 16. * 10.078125 * (0.25 + 0.30);
        assert!((10000. - g.enemies[0].hp - loss).abs() < 0.012);
        g.tick += 1;
        g.specialists();
        assert!(g.field.lines.is_empty());
    }
}

#[test]
fn fallen_solo_orchestrator_can_use_reserve_life_through_real_step_and_input() {
    let mut g = fixture(3);
    give(&mut g, "orchestrator.boss.014", 1);
    place(&mut g, 0, 100.);
    place(&mut g, 0, 100.);
    assert_eq!(g.field.units.len(), 2);
    let now = g.tick;
    assert!(g.players.get_mut(&1).unwrap().hit(now, 10000.) > 0.);
    assert_eq!(g.players[&1].hp, 0.);
    g.step();
    assert_eq!(
        g.phase, "practice",
        "a usable reserve life must not lose the room"
    );
    let before = g.snapshot();
    assert_eq!(before["players"][0]["agent_rescue"]["manual_at"], 0);
    let cmd = Command::Input {
        seq: 1,
        dx: 0.,
        dy: 0.,
        angle: 0.,
        cursor: 100.,
        action: Some(Action::Remove),
        fire: false,
        reload: false,
        interact: false,
        shift: false,
        secondary: false,
    };
    g.command(1, g.session, cmd).unwrap();
    g.step();
    assert_eq!(g.phase, "practice");
    let p = &g.players[&1];
    assert_eq!(p.hp, p.max_hp as f32 * 0.3);
    assert_eq!(p.downed_until, 0);
    assert_eq!(p.protection.immune_until, g.tick + 2 * HZ);
    assert_eq!(p.rescue, 0);
    assert_eq!(p.rescue_progress, 0.);
    assert_eq!(p.helper, None);
    assert_eq!(
        g.field.units.len(),
        1,
        "the X press must not also dismiss another agent"
    );
    assert_eq!(
        g.journal
            .events
            .iter()
            .filter(|e| e.kind == "revived" && e.target == 1)
            .count(),
        1
    );
    if let Some(dir) = std::env::var_os("SESSION_RESCUE_WITNESS") {
        let witness = json!({"welcome":g.welcome(1),"before":before,"after":g.snapshot()});
        std::fs::write(
            std::path::PathBuf::from(dir).join("rescue-manual.json"),
            serde_json::to_vec_pretty(&witness).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn fallen_solo_orchestrator_waits_only_for_a_real_medical_agent_rescue() {
    for learned in [false, true] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.022", 1);
        if learned {
            give(&mut g, "orchestrator.wave.026", 1);
        }
        place(&mut g, 0, 100.);
        let now = g.tick;
        g.players.get_mut(&1).unwrap().hit(now, 10000.);
        g.step();
        if !learned {
            assert_eq!(g.phase, "lost");
            continue;
        }
        assert_eq!(g.phase, "practice");
        assert_eq!(g.players[&1].hp, 0.);
        for _ in 1..(3 * HZ / 2) {
            g.step();
        }
        let before = g.snapshot();
        assert_eq!(
            before["players"][0]["agent_rescue"]["medical_ticks"],
            3 * HZ / 2
        );
        for _ in 3 * HZ / 2..3 * HZ {
            g.step();
        }
        assert_eq!(g.phase, "practice");
        assert_eq!(g.players[&1].hp, g.players[&1].max_hp as f32 * 0.3);
        assert_eq!(g.players[&1].protection.immune_until, g.tick + 2 * HZ);
        assert!(g.players[&1].agent_rescue.is_none());
        if let Some(dir) = std::env::var_os("SESSION_RESCUE_WITNESS") {
            let witness = json!({"welcome":g.welcome(1),"before":before,"after":g.snapshot()});
            std::fs::write(
                std::path::PathBuf::from(dir).join("rescue-medical.json"),
                serde_json::to_vec_pretty(&witness).unwrap(),
            )
            .unwrap();
        }
    }
}

#[test]
fn fallen_solo_orchestrator_cannot_delay_loss_without_a_viable_rescue() {
    for case in [
        "no_agent",
        "objective_destroyed",
        "expired",
        "too_far",
        "short_lived",
    ] {
        let mut g = fixture(3);
        give(&mut g, "orchestrator.wave.022", 1);
        give(&mut g, "orchestrator.wave.026", 1);
        if case == "no_agent" || case == "objective_destroyed" {
            give(&mut g, "orchestrator.boss.014", 1);
        }
        if case != "no_agent" {
            place(&mut g, 0, 100.);
        }
        let now = g.tick;
        g.players.get_mut(&1).unwrap().hit(now, 10000.);
        match case {
            "objective_destroyed" => g.objectives.iter_mut().find(|o| o.critical).unwrap().hp = 0.,
            "expired" => g.players.get_mut(&1).unwrap().downed_until = g.tick + 2,
            "too_far" => g.field.units[0].x += 999.,
            "short_lived" => g.field.units[0].until = g.tick + HZ,
            _ => {}
        }
        g.step();
        assert_eq!(g.phase, "lost", "{case}");
    }
    let mut g = fixture(3);
    give(&mut g, "orchestrator.wave.022", 1);
    give(&mut g, "orchestrator.wave.026", 1);
    place(&mut g, 0, 100.);
    let now = g.tick;
    g.players.get_mut(&1).unwrap().hit(now, 10000.);
    g.step();
    assert_eq!(g.phase, "practice");
    g.field.units[0].hp = 0.;
    g.step();
    assert_eq!(g.phase, "lost");
    assert!(g.players[&1].agent_rescue.is_none());
}
