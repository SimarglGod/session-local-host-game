use super::super::specialists::Action;
use super::*;
fn fixture(index: usize) -> Game {
    let mut g = room("campus", Mode::Sandbox, 1);
    let p = g.players.get_mut(&1).unwrap();
    p.class = Some(index);
    p.spawn([1800., 2050.]);
    p.control.cursor = 100.;
    g.enemies.clear();
    g.tick = 1;
    g
}
fn give(g: &mut Game, key: &str, count: u32) {
    for _ in 0..count {
        g.command(
            1,
            2,
            Grant {
                player: 1,
                talent: key.into(),
            },
        )
        .unwrap();
    }
}
fn enemy(g: &mut Game, x: f32) {
    g.spawn("reptiloid", [x, 2050.]).unwrap();
    let e = g.enemies.last_mut().unwrap();
    e.hp = 10000.;
    e.max_hp = e.hp;
}
#[test]
fn allowlist_enforces_class_mode_host_limits_and_reset() {
    let mut g = room("campus", Mode::Sandbox, 8);
    let grant = |player, key: &str| Grant {
        player,
        talent: key.to_string(),
    };
    assert_eq!(
        g.command(2, 2, grant(1, "spammer.wave.001")),
        Err("host_only")
    );
    assert_eq!(
        g.command(1, 2, grant(2, "spammer.wave.001")),
        Err("ineligible")
    );
    assert_eq!(
        g.command(1, 2, grant(1, "spammer.wave.999")),
        Err("unavailable")
    );
    for &key in talents::ACTIVE {
        let c = &g.catalog.cards[key];
        let id = CLASSES.iter().position(|k| *k == c.scope).unwrap() as u32 + 1;
        let cap = c.max_level;
        for i in 1..=cap.unwrap_or(2) {
            g.command(1, 2, grant(id, key)).unwrap();
            assert_eq!(g.players[&id].level(key), i);
        }
        if cap.is_some() {
            assert_eq!(g.command(1, 2, grant(id, key)), Err("ineligible"));
        }
    }
    g.command(1, 2, Restart { confirm: true }).unwrap();
    assert!(g.players.values().all(|p| p.levels.is_empty()));
    assert_eq!(
        g.command(1, 2, grant(1, "spammer.wave.001")),
        Err("stale_session")
    );
    let mut normal = room("campus", Mode::Drill, 1);
    assert_eq!(
        normal.command(1, 2, grant(1, "spammer.wave.001")),
        Err("not_sandbox")
    );
}
#[test]
fn physical_barrels_and_shared_rocket_charge() {
    let mut g = fixture(0);
    for (key, n, count) in [
        ("spammer.wave.001", 2, 3),
        ("spammer.wave.005", 1, 6),
        ("spammer.wave.040", 1, 11),
    ] {
        give(&mut g, key, n);
        assert_eq!(g.players[&1].shots(), count);
    }
    let p = g.players.get_mut(&1).unwrap();
    p.ammo = 5;
    p.fire = true;
    g.abilities();
    assert_eq!(g.bullets.len(), 5);
    assert_eq!(g.players[&1].ammo, 0);
    assert_eq!(g.players[&1].reload, 96);
    let mut g = fixture(1);
    give(&mut g, "autocomplete.wave.001", 2);
    assert_eq!(g.players[&1].rockets(), 3);
    give(&mut g, "autocomplete.wave.003", 1);
    g.players.get_mut(&1).unwrap().fire = true;
    g.abilities();
    assert_eq!(g.bullets.len(), 6);
    assert_eq!(g.players[&1].missiles, 2);
}
#[test]
fn core_only_boosts_inner_targets() {
    let mut g = fixture(2);
    enemy(&mut g, 1850.);
    enemy(&mut g, 1950.);
    give(&mut g, "context.wave.001", 2);
    g.tick = HZ / 2;
    g.spatial.rebuild(&g.enemies);
    g.abilities();
    assert_eq!(g.enemies[0].hp, 9968.);
    assert_eq!(g.enemies[1].hp, 9984.);
}
#[test]
fn agent_profiles_fifo_swap_and_expiration() {
    let mut g = fixture(3);
    for key in ["orchestrator.wave.001", "orchestrator.wave.002"] {
        give(&mut g, key, 1);
    }
    give(&mut g, "orchestrator.wave.004", 3);
    give(&mut g, "orchestrator.wave.017", 2);
    for i in 0..5 {
        let p = g.players.get_mut(&1).unwrap();
        p.control.press = true;
        if i < 2 {
            p.control.action = Some(Action::Profile);
        }
        g.specialists();
    }
    assert_eq!(g.field.units[0].hp, 300.);
    assert_eq!(g.field.units[1].hp, 60.);
    g.field.units[1].hp = 30.;
    let first = g.field.units[0].id;
    let p = g.players.get_mut(&1).unwrap();
    p.control.cursor = 9999.;
    p.control.press = true;
    g.specialists();
    assert_eq!(g.players[&1].kit.stock, 1);
    assert_eq!(g.field.units[0].id, first);
    let p = g.players.get_mut(&1).unwrap();
    p.control.cursor = 120.;
    p.control.press = true;
    p.secondary = true;
    g.tick = HZ;
    g.specialists();
    assert_eq!(g.field.units.len(), 6);
    assert_ne!(g.field.units[0].id, first);
    assert!((g.field.units[0].hp - 32.4).abs() < 0.001);
    assert!(g.journal.events.iter().all(|e| e.kind != "unit_lost"));
    g.players.get_mut(&1).unwrap().shift = true;
    g.specialists();
    assert!(g.players[&1].x > 1850.);
    g.tick += 14 * HZ;
    g.specialists();
    assert_eq!(g.field.units.len(), 5);
}
#[test]
fn compiler_warmup_piercing_heat_and_cooling() {
    let mut g = fixture(4);
    enemy(&mut g, 1950.);
    enemy(&mut g, 2050.);
    g.players.get_mut(&1).unwrap().fire = true;
    for tick in 1..30 {
        g.tick = tick;
        g.specialists();
    }
    assert_eq!(g.enemies[0].hp, 10000.);
    g.tick = 30;
    g.specialists();
    assert_eq!(g.enemies[0].hp, 9990.);
    assert_eq!(g.enemies[1].hp, 10000.);
    give(&mut g, "compiler.wave.001", 1);
    give(&mut g, "compiler.wave.021", 1);
    for tick in 31..=350 {
        g.tick = tick;
        g.specialists();
    }
    assert_eq!(g.players[&1].kit.power, 1.);
    assert!(g.enemies[1].hp < 10000.);
    assert!(g.field.heat.values().all(|v| *v == 100.));
    g.players.get_mut(&1).unwrap().fire = false;
    for _ in 0..4 * HZ {
        g.tick += 1;
        g.specialists();
    }
    assert!(g.field.heat.is_empty());
    assert_eq!(g.players[&1].kit.power, 0.);
}
#[test]
fn turret_ten_hits_repair_and_local_level() {
    let mut g = fixture(5);
    enemy(&mut g, 2050.);
    give(&mut g, "deployer.wave.008", 2);
    give(&mut g, "deployer.wave.034", 5);
    assert_eq!(g.players[&1].barrels(), 6);
    give(&mut g, "deployer.wave.035", 1);
    g.players.get_mut(&1).unwrap().control.press = true;
    g.specialists();
    assert_eq!(g.field.units[0].barrels, 10);
    assert_eq!(g.field.units[0].barrel_angles.len(), 10);
    assert_eq!(g.field.lines.len(), 10);
    assert_eq!(g.enemies[0].hp, 9880.);
    assert_eq!(g.players[&1].kit.stock, 4);
    let p = g.players.get_mut(&1).unwrap();
    p.control.press = true;
    p.interact = true;
    g.field.units[0].hp = 112.5;
    for _ in 0..4 * HZ {
        g.tick += 1;
        g.specialists();
    }
    assert_eq!(g.field.units.len(), 1);
    assert_eq!(g.field.units[0].level, 1);
    assert_eq!(g.field.units[0].hp, 180.);
    assert_eq!(g.players[&1].kit.stock, 3);
    g.players.get_mut(&1).unwrap().control.action = Some(Action::Remove);
    g.specialists();
    assert!(g.field.units.is_empty());
}
#[test]
fn resonance_counts_independent_attacks_and_expires() {
    for level in [0, 5] {
        let mut g = fixture(6);
        enemy(&mut g, 1900.);
        give(&mut g, "pusher.wave.015", level);
        let id = g.enemies[0].id;
        for attack in 1..=8 - level {
            let p = g.players.get_mut(&1).unwrap();
            p.control.press = true;
            for _ in 0..HZ {
                g.tick += 1;
                g.specialists();
            }
            if attack < 8 - level {
                assert_eq!(g.field.resonance[&id].0, attack);
            }
        }
        assert!(!g.field.resonance.contains_key(&id));
        assert_eq!(g.field.rifts.len(), 1);
        for _ in 0..3 * HZ {
            g.tick += 1;
            g.specialists();
        }
        assert!(g.field.rifts.is_empty());
        g.players.get_mut(&1).unwrap().control.press = true;
        for _ in 0..13 * HZ {
            g.tick += 1;
            g.specialists();
        }
        assert!(g.field.resonance.is_empty());
    }
}
#[test]
fn dose_twelve_heals_once_damage_and_mutations_stay_single() {
    let mut g = fixture(7);
    give(&mut g, "patcher.wave.049", 1);
    assert_eq!(g.players[&1].dosage(19), 2);
    assert_eq!(g.players[&1].dosage(20), 1);
    give(&mut g, "patcher.wave.049", 4);
    give(&mut g, "patcher.wave.050", 1);
    assert_eq!(g.players[&1].dosage(99), 4);
    give(&mut g, "patcher.boss.003", 1);
    assert_eq!(g.players[&1].dosage(99), 12);
    let mut ally = Player {
        id: 2,
        class: Some(0),
        online: true,
        ..Default::default()
    };
    ally.spawn([1860., 2050.]);
    ally.hp = 15.;
    g.players.insert(2, ally);
    enemy(&mut g, 1980.);
    let p = g.players.get_mut(&1).unwrap();
    p.secondary = true;
    p.control.press = true;
    for _ in 0..20 {
        g.tick += 1;
        g.specialists();
    }
    assert_eq!(g.players[&2].hp, 63.);
    assert_eq!(g.players[&2].kit.mutations, 1);
    assert_eq!(g.enemies[0].hp, 9991.);
    assert_eq!(g.players[&1].ammo, 30);
    assert_eq!(g.players[&1].experiment_hud(g.tick), [29, 30]);
    assert_eq!(g.players[&1].kit.hits, 1);
}
#[test]
fn patcher_dose_cards_only_scale_the_single_shot_treatment() {
    let extra = "patcher.wave.049";
    let concentrate = "patcher.wave.050";
    let perfect = "patcher.boss.003";
    let cases: [(&[(&str, u32)], u32); 5] = [
        (&[], 1),
        (&[(extra, 5)], 2),
        (&[(concentrate, 1)], 2),
        (&[(perfect, 1)], 3),
        (&[(extra, 5), (concentrate, 1), (perfect, 1)], 12),
    ];
    let run = |levels: &[(&str, u32)], seed| {
        let mut g = fixture(7);
        g.rng = StdRng::seed_from_u64(seed);
        for &(id, level) in levels {
            give(&mut g, id, level);
        }
        let mut ally = Player {
            id: 2,
            class: Some(0),
            online: true,
            ..Default::default()
        };
        ally.spawn([1860., 2050.]);
        ally.hp = 15.;
        g.players.insert(2, ally);
        enemy(&mut g, 1980.);
        let p = g.players.get_mut(&1).unwrap();
        p.secondary = true;
        p.control.press = true;
        for _ in 0..20 {
            g.tick += 1;
            g.specialists();
        }
        let p = &g.players[&1];
        assert_eq!(
            (p.ammo, p.kit.hits, g.players[&2].kit.mutations),
            (30, 1, 1)
        );
        assert_eq!(p.experiment_hud(g.tick), [29, 30]);
        assert_eq!(10_000. - g.enemies[0].hp, 9.);
        g.players[&2].hp - 15.
    };
    let mut rows = vec![];
    for (levels, dose) in cases {
        let heal = run(levels, 211);
        assert_eq!(heal, 4. * dose as f32);
        rows.push(json!({"levels":levels,"dose":dose,"healed_once":heal,"damage":9,"ammo_spent":1,"mutations":1}));
    }
    let draws: Vec<_> = (1..=16).map(|seed| run(&[(extra, 1)], seed)).collect();
    assert!(draws.iter().all(|h| matches!(*h, 4. | 8.)));
    assert!(draws.contains(&4.) && draws.contains(&8.));
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::PathBuf::from(dir).join("patcher-dose-cards.json"),
            serde_json::to_string_pretty(&json!({"paired":rows,"level_one_seeds_1_to_16":draws}))
                .unwrap()
                + "\n",
        )
        .unwrap();
    }
}

#[test]
fn patcher_spare_magazine_releases_each_independent_reload_deadline() {
    let mut g = fixture(7);
    give(&mut g, "patcher.wave.003", 15);
    give(&mut g, "patcher.wave.008", 1);
    let reload = g.players[&1].reload_ticks();
    let mut first = None;
    let mut second = None;
    for tick in 1..50 {
        g.tick = tick;
        g.players.get_mut(&1).unwrap().fire = true;
        g.patcher();
        let p = &g.players[&1];
        if p.control.syringes >= 30 && first.is_none() {
            first = Some(tick);
            assert_eq!(p.ammo, 30, "the fresh spare swaps in immediately");
            assert_eq!(p.reload, 0);
        }
        if p.control.syringes == 60 {
            second = Some(tick);
            assert_eq!(p.ammo, 0);
            break;
        }
    }
    let (a, b) = (first.unwrap(), second.unwrap());
    let first_ready = a + reload;
    let second_ready = b + reload;
    assert!(a < b && b < first_ready);
    let deadlines = |g: &mut Game| {
        let p = g.players.get_mut(&1).unwrap();
        p.read_gauges(g.tick);
        p.gauges.bars.iter().map(|bar| bar[1]).collect::<Vec<_>>()
    };
    assert_eq!(
        g.players[&1].reload,
        first_ready - b,
        "the first magazine must not wait for the second's reload"
    );
    assert_eq!(deadlines(&mut g), [first_ready, second_ready]);
    g.players.get_mut(&1).unwrap().fire = false;
    for tick in b + 1..=second_ready {
        g.tick = tick;
        g.patcher();
        let p = &g.players[&1];
        assert_eq!(p.ammo, if tick < first_ready { 0 } else { 30 });
        assert_eq!(
            p.control.syringes, 60,
            "a reload must not emit a shot or consume a syringe"
        );
        if tick == first_ready {
            assert_eq!(deadlines(&mut g), [second_ready]);
        }
    }
    assert!(deadlines(&mut g).is_empty());
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        let p = std::path::PathBuf::from(dir).join("patcher-independent-magazines.json");
        std::fs::write(p,serde_json::to_string_pretty(&json!({"first_empty":a,"second_empty":b,
            "first_ready":first_ready,"second_ready":second_ready,"shots":60,"empty_gap":first_ready-b})).unwrap()+"\n").unwrap();
    }
}

#[test]
fn rewind_requires_history_and_preserves_resources() {
    let mut g = fixture(7);
    g.players.get_mut(&1).unwrap().shift = true;
    g.specialists();
    assert_eq!(g.players[&1].shift_until, 0);
    let p = g.players.get_mut(&1).unwrap();
    p.x = 2000.;
    p.hp = 68.;
    p.ammo = 19;
    p.kit.mutations = 3;
    for _ in 1..4 * HZ {
        g.tick += 1;
        g.specialists();
    }
    g.players.get_mut(&1).unwrap().shift = true;
    g.tick += 1;
    g.specialists();
    let p = &g.players[&1];
    assert_eq!((p.x, p.hp, p.ammo, p.kit.mutations), (1800., 98., 19, 3));
    assert_eq!(p.shift_until, g.tick + 8 * HZ);
}

#[test]
fn shrapnel_does_not_trigger_a_second_explosion() {
    let mut g = fixture(0);
    for id in ["spammer.wave.027", "spammer.wave.028", "spammer.wave.031"] {
        give(&mut g, id, 1);
    }
    enemy(&mut g, 1820.);
    enemy(&mut g, 1880.);
    g.players.get_mut(&1).unwrap().control.press = true;
    g.step();
    assert_eq!(g.bullets.len(), 6);
    assert_eq!(g.enemies[0].hp, 9984.);
    assert_eq!(g.enemies[1].hp, 9994.);
    for _ in 0..40 {
        g.step();
    }
    assert!(g.bullets.is_empty());
    assert_eq!(
        g.journal
            .events
            .iter()
            .filter(|e| e.kind == "blast")
            .count(),
        1
    );
    assert_eq!(g.enemies[0].hp, 9984.);
    assert_eq!(g.enemies[1].hp, 9989.);
}
#[test]
fn dash_and_sweep_scale_independently() {
    let mut g = fixture(0);
    give(&mut g, "spammer.wave.023", 1);
    give(&mut g, "spammer.wave.033", 1);
    enemy(&mut g, 2120.);
    let p = g.players.get_mut(&1).unwrap();
    p.secondary = true;
    g.abilities();
    assert_eq!(g.enemies[0].hp, 9960.);
    g.players.get_mut(&1).unwrap().shift = true;
    for _ in 0..12 {
        g.tick += 1;
        g.abilities();
    }
    assert!((g.players[&1].x - 2075.).abs() < 0.01);
}
#[test]
fn independent_auto_launch_and_barrage_refill() {
    let mut g = fixture(1);
    for n in [14, 15, 16, 17, 31, 34] {
        give(&mut g, &format!("autocomplete.wave.{n:03}"), 1);
    }
    enemy(&mut g, 1950.);
    for _ in 0..85 {
        g.automation();
        g.tick += 1;
    }
    assert!(g.bullets.is_empty());
    g.automation();
    assert_eq!(g.bullets.len(), 2);
    assert_eq!(g.bullets[0].strength(&g.players[&1]), 60.);
    assert!(g.players[&1].charges.is_empty());
    let p = g.players.get_mut(&1).unwrap();
    p.last_input = g.tick;
    p.secondary = true;
    p.charges = vec![200, 250, 300];
    g.abilities();
    assert_eq!(g.players[&1].missiles, 3);
    assert_eq!(g.bullets.len(), 15);
}
#[test]
fn orbital_drones_and_three_distinct_chain_targets() {
    let mut g = fixture(1);
    for n in [19, 20, 21, 22, 23, 53, 56] {
        give(&mut g, &format!("autocomplete.wave.{n:03}"), 1);
    }
    for i in 0..5 {
        enemy(&mut g, 1820. + i as f32 * 60.);
    }
    for _ in 0..37 {
        g.automation();
        g.tick += 1;
    }
    assert_eq!(g.field.drones.len(), 3);
    assert!(g.bullets.is_empty());
    g.automation();
    assert_eq!(g.bullets.len(), 6);
    let mut b = g.bullets.pop().unwrap();
    assert!((b.strength(&g.players[&1]) - 15.6).abs() < 0.001);
    b.x = 1820.;
    b.y = 2050.;
    g.bullets = vec![b];
    g.spatial.rebuild(&g.enemies);
    g.projectiles();
    assert_eq!(g.field.lines.len(), 3);
    assert_eq!(g.enemies[4].hp, 10000.);
    assert_eq!(g.enemies[1].hp, g.enemies[3].hp);
    g.field.lines.clear();
    let p = g.players.get_mut(&1).unwrap();
    p.control.press = true;
    p.last_input = g.tick;
    g.abilities();
    g.projectiles();
    assert_eq!(g.field.lines.len(), 3);
    assert!((g.enemies[1].hp - 9952.54).abs() < 0.01);
}

#[test]
fn independent_outbreaks_copy_once_and_expire() {
    let mut g = fixture(7);
    give(&mut g, "patcher.boss.012", 1);
    give(&mut g, "patcher.wave.065", 1);
    for i in 0..6 {
        enemy(&mut g, 1880. + i as f32 * 20.);
    }
    g.players.get_mut(&1).unwrap().control.press = true;
    for _ in 0..8 {
        g.step();
    }
    let first = g.enemies[0].id;
    assert_eq!(g.field.infections[&first], 3);
    assert_eq!(g.field.outbreaks.len(), 3);
    for _ in 0..48 {
        g.step();
    }
    assert_eq!(g.field.outbreaks.len(), 6);
    for e in &g.enemies {
        assert_eq!(g.field.infections[&e.id], 6);
        assert_eq!(e.hp, 10000. - 12. - if e.id == first { 9. } else { 0. });
    }
    for _ in 0..5 * HZ {
        g.step();
    }
    assert!(g.field.infections.is_empty() && g.field.outbreaks.is_empty());
    assert_eq!(g.enemies[0].hp, 9979.);
}
#[test]
fn drugs_refresh_and_multiplier_applies_once() {
    let mut g = fixture(7);
    let mut ally = Player {
        id: 2,
        class: Some(0),
        online: true,
        ..Default::default()
    };
    ally.spawn([1860., 2050.]);
    g.players.insert(2, ally);
    g.apply_card(2, "common.boss.004".into()).unwrap();
    give(&mut g, "patcher.wave.009", 1);
    give(&mut g, "patcher.wave.010", 1);
    give(&mut g, "patcher.wave.017", 1);
    give(&mut g, "patcher.wave.012", 1);
    give(&mut g, "patcher.shop.013", 1);
    g.players.get_mut(&2).unwrap().stats.slow_until = 999;
    let mut until = 0;
    for _ in 0..2 {
        g.players.get_mut(&1).unwrap().control.press = true;
        for _ in 0..20 {
            g.step()
        }
        let p = &g.players[&2];
        assert_eq!(p.stats.slow_until, 0);
        assert!(p.stats.tonic.until > until);
        until = p.stats.tonic.until;
        assert!((p.armor() - 19.9).abs() < 0.001);
        assert!((p.recovery() - 3.8).abs() < 0.001);
        assert!((p.offense(false).ordinary - 1.165).abs() < 0.001);
    }
    while g.tick < until {
        g.step();
    }
    assert_eq!(g.players[&2].armor(), 10.);
}
#[test]
fn four_sweeps_and_retained_power() {
    let mut g = fixture(0);
    give(&mut g, "spammer.boss.008", 1);
    g.players.get_mut(&1).unwrap().secondary = true;
    g.step();
    assert_eq!(g.sweeps.len(), 4);
    let mut g = fixture(4);
    give(&mut g, "compiler.boss.005", 1);
    for _ in 0..100 {
        let p = g.players.get_mut(&1).unwrap();
        p.fire = true;
        p.last_input = g.tick;
        g.step();
    }
    let power = g.players[&1].kit.power;
    assert!(power > 0.);
    g.players.get_mut(&1).unwrap().fire = false;
    for _ in 0..20 {
        g.step();
    }
    assert_eq!(g.players[&1].kit.power, power);
}

#[test]
fn context_contact_and_single_support() {
    let mut g = fixture(2);
    let mut ally = Player {
        id: 2,
        class: Some(0),
        online: true,
        ..Default::default()
    };
    ally.spawn([1860., 2050.]);
    g.players.insert(2, ally);
    for key in ["context.wave.047", "context.wave.049", "context.wave.053"] {
        give(&mut g, key, 1);
    }
    g.tick = 3 * HZ;
    g.support();
    assert_eq!(g.players[&2].armor(), 15.);
    assert_eq!(g.players[&2].protection.shield, 20.);
    assert_eq!(g.players[&2].offense(false).ordinary, 1.1);
    g.players.get_mut(&2).unwrap().x = 2120.;
    g.tick += 1;
    g.support();
    assert_eq!(g.players[&2].armor(), 10.);
    g.players.get_mut(&1).unwrap().aura = 180.;
    give(&mut g, "context.wave.004", 1);
    give(&mut g, "context.wave.015", 1);
    g.geometry();
    let [x, y] = g.field.shapes[0].a;
    for (id, x, y) in [(300, x, y), (301, 1700., 2050.)] {
        g.bullets.push(Bullet {
            flight: Default::default(),
            id,
            owner: 123,
            kind: "hostile",
            r: 5.,
            x,
            y,
            vx: 0.,
            vy: 0.,
            expires: 999,
            ignore: None,
        });
    }
    g.geometry();
    assert_eq!(g.bullets.len(), 2);
    give(&mut g, "context.wave.011", 1);
    g.geometry();
    assert_eq!(g.bullets.len(), 1);
    assert_eq!(g.bullets[0].id, 301);
    give(&mut g, "context.wave.022", 1);
    g.tick = 2 * HZ;
    g.geometry();
    assert!(g.bullets.is_empty());
}

#[test]
fn repeat_and_reserve_magazines() {
    let mut g = fixture(0);
    give(&mut g, "spammer.wave.002", 1);
    give(&mut g, "spammer.wave.007", 1);
    g.players.get_mut(&1).unwrap().control.press = true;
    for _ in 0..8 {
        g.abilities();
        g.tick += 1;
    }
    assert_eq!(g.bullets.len(), 4);
    assert_eq!(g.players[&1].ammo, 38);
    give(&mut g, "spammer.wave.006", 1);
    give(&mut g, "spammer.wave.014", 1);
    let p = g.players.get_mut(&1).unwrap();
    p.ammo = 1;
    p.control.press = true;
    for _ in 0..8 {
        g.abilities();
        g.tick += 1;
    }
    assert_eq!(g.players[&1].ammo, 40);
    assert_eq!(g.players[&1].spam.reserve.len(), 1);
    assert_eq!(g.bullets.len(), 8);
}
#[test]
fn finite_domino_and_no_shard_recursion() {
    let mut g = fixture(0);
    for key in [
        "spammer.boss.001",
        "spammer.boss.003",
        "spammer.wave.027",
        "spammer.wave.032",
    ] {
        give(&mut g, key, 1);
    }
    enemy(&mut g, 1820.);
    g.players.get_mut(&1).unwrap().control.press = true;
    g.step();
    g.step();
    assert_eq!(g.bullets.iter().filter(|b| b.kind == "shard").count(), 2);
    assert_eq!(
        g.bullets
            .iter()
            .filter(|b| b.flight.generation == 1)
            .count(),
        3
    );
    assert_eq!(g.field.flames.len(), 1);
    for generation in 1..=2 {
        let mut b = g.bullets.swap_remove(
            g.bullets
                .iter()
                .position(|b| b.flight.generation == generation)
                .unwrap(),
        );
        b.ignore = None;
        b.x = 1820.;
        b.y = 2050.;
        g.bullets = vec![b];
        g.step();
        assert_eq!(
            g.bullets.iter().filter(|b| b.kind == "bullet").count(),
            if generation == 1 { 3 } else { 0 }
        );
    }
    let mut shard = g.bullets.pop().unwrap();
    shard.ignore = None;
    shard.x = 1820.;
    shard.y = 2050.;
    g.bullets = vec![shard];
    g.step();
    assert!(g.bullets.is_empty());
}
#[test]
fn interception_control_and_expiry() {
    let mut g = fixture(1);
    give(&mut g, "autocomplete.boss.004", 1);
    give(&mut g, "autocomplete.boss.013", 1);
    for i in 0..4 {
        enemy(&mut g, 1850. + i as f32 * 40.);
    }
    g.enemies[3].boss = true;
    let p = &g.players[&1];
    network::control(&mut g.enemies, 0, p, g.tick);
    assert_eq!(
        g.enemies.iter().filter(|e| e.signal.until > g.tick).count(),
        3
    );
    g.bullets.push(Bullet {
        flight: Default::default(),
        ignore: None,
        id: 200,
        owner: 123,
        kind: "hostile",
        r: 5.,
        x: p.x,
        y: p.y,
        vx: 0.,
        vy: 0.,
        expires: 500,
    });
    g.commands();
    assert_eq!(g.bullets[0].kind, "missile");
    assert!(g.enemies[3].hp < 10000.);
    let x = g.enemies[0].x;
    g.advance_mobs();
    assert_eq!(g.enemies[0].x, x);
    g.tick += 3 * HZ;
    g.commands();
    assert!(g.field.controlled.is_empty());
}
#[test]
fn missiles_free_repeat_and_drone_merging() {
    let mut g = fixture(1);
    for key in [
        "autocomplete.wave.002",
        "autocomplete.wave.004",
        "autocomplete.wave.019",
        "autocomplete.wave.024",
    ] {
        give(&mut g, key, 1);
    }
    let p = g.players.get_mut(&1).unwrap();
    p.control.press = true;
    for _ in 0..13 {
        g.abilities();
        g.tick += 1;
    }
    assert_eq!(g.bullets.len(), 4);
    assert_eq!(g.players[&1].missiles, 2);
    assert_eq!(g.bullets.iter().filter(|b| b.flight.power == 2.).count(), 2);
    enemy(&mut g, 1960.);
    g.bullets.clear();
    g.players.get_mut(&1).unwrap().control.drone_clock = 1.;
    g.automation();
    assert_eq!(g.field.drones.len(), 1);
    assert_eq!(g.bullets[0].flight.power, 5.);
}
#[test]
fn ring_hits_only_once_per_leg_and_rescue_resets() {
    let mut g = fixture(2);
    for key in ["context.wave.061", "context.wave.038", "context.boss.013"] {
        give(&mut g, key, 1);
    }
    enemy(&mut g, 1890.);
    g.players.get_mut(&1).unwrap().control.press = true;
    g.tick = 1;
    g.step();
    assert_eq!(g.field.rings.len(), 1);
    for _ in 0..90 {
        g.tick += 1;
        g.geometry();
    }
    assert_eq!(g.enemies[0].hp, 9950.);
    assert!(g.field.rings.is_empty());
    let p = g.players.get_mut(&1).unwrap();
    p.hit(100, 9999.);
    assert_eq!(p.hp, 42.);
    p.hit(300, 9999.);
    assert_eq!(p.hp, 0.);
    g.spawn_wave();
    assert!(!g.players[&1].aura_state.rescued);
}

#[test]
fn rewind_lethal_and_spent_ammo() {
    let mut g = fixture(7);
    for key in ["patcher.boss.005", "patcher.boss.010"] {
        give(&mut g, key, 1);
    }
    for t in 1..=4 * HZ + 1 {
        g.tick = t;
        g.specialists();
    }
    let p = g.players.get_mut(&1).unwrap();
    p.ammo = 1;
    p.x += 100.;
    p.hit(g.tick, 10000.);
    assert_eq!((p.hp, p.ammo, p.x), (118., 30, 1800.));
    assert!(p.kit.active > g.tick);
    p.hit(g.tick, 10000.);
    assert_eq!(p.hp, 0.);
}
#[test]
fn multiple_fronts_share_one_resonance() {
    let mut g = fixture(6);
    enemy(&mut g, 1900.);
    for key in ["pusher.wave.001", "pusher.wave.007", "pusher.boss.004"] {
        give(&mut g, key, 1);
    }
    g.players.get_mut(&1).unwrap().control.press = true;
    for t in 1..=4 * HZ {
        g.tick = t;
        g.specialists();
    }
    assert_eq!(g.field.resonance[&g.enemies[0].id].0, 1);
    assert!(g.field.fronts.is_empty());
}
#[test]
fn echo_damage_keeps_distinct_hits_when_paths_overlap() {
    let mut g = fixture(6);
    enemy(&mut g, 1900.);
    for key in ["pusher.wave.007", "pusher.wave.008", "pusher.boss.004"] {
        give(&mut g, key, 1);
    }
    g.players.get_mut(&1).unwrap().control.press = true;
    for t in 1..=310 {
        g.tick = t;
        g.specialists();
        if t == 1 {
            assert_eq!(g.field.front_count(), 11);
            assert_eq!(g.field.fronts.len(), 3);
            assert_eq!(g.field.pending_echoes, 8);
        }
        if t == 75 {
            // At 37 and 73 ticks the first two echo generations are live.
            // Two different powers coincide in the second generation.
            let view = g.snapshot();
            assert_eq!(view["field"]["fronts"].as_array().unwrap().len(), 2);
        }
    }
    assert_eq!(g.field.front_count(), 0);
    let spent = 10000. - g.enemies[0].hp;
    // The primary attack plus two series of five echoes at 100/80/60/40/20%.
    assert!((spent - (40. + 2. * 14. * 3.)).abs() < 0.01, "{spent}");
    assert_eq!(g.field.resonance[&g.enemies[0].id].0, 1);
}
#[test]
fn instant_beam_pierces_on_first_tick() {
    let mut g = fixture(4);
    enemy(&mut g, 1950.);
    enemy(&mut g, 2050.);
    for key in [
        "compiler.wave.001",
        "compiler.wave.038",
        "compiler.boss.001",
    ] {
        give(&mut g, key, 1);
    }
    g.players.get_mut(&1).unwrap().fire = true;
    g.specialists();
    assert!(g.enemies.iter().all(|e| e.hp < 10000.));
}
#[test]
fn mutation_transfer_prefers_boss() {
    let mut g = fixture(7);
    give(&mut g, "patcher.boss.013", 1);
    for x in [1880., 1970., 2050.] {
        enemy(&mut g, x);
    }
    g.enemies[0].condition.mutations = 2;
    g.enemies[0].condition.penalty = 0.1;
    g.enemies[0].hp = 0.;
    g.enemies[2].boss = true;
    g.transfer_mutations();
    assert_eq!(g.enemies[1].condition.mutations, 0);
    assert_eq!(g.enemies[2].condition.mutations, 2);
}

#[test]
fn server_offline_survives_reconstruction_and_shift() {
    let mut g = fixture(5);
    for key in ["deployer.boss.014", "deployer.boss.005"] {
        give(&mut g, key, 1);
    }
    let p = g.players.get_mut(&1).unwrap();
    p.control.action = Some(Action::Profile);
    p.control.press = true;
    g.specialists();
    assert_eq!(g.field.units[0].profile, 8);
    g.field.units[0].level = 3;
    g.field.units[0].hit(5000., g.tick, 1, &mut g.journal);
    g.building_deaths();
    g.field.units.retain(|u| u.hp > 0.);
    let p = g.players.get_mut(&1).unwrap();
    p.control.press = true;
    p.shift = true;
    p.kit.profile = 0;
    g.tick += 1;
    g.specialists();
    let b = &g.field.units[0];
    assert_eq!((b.profile, b.level, b.disabled), (8, 3, true));
    let mut disabled = g.snapshot();
    disabled["replay_label"] = json!("server-disabled");
    g.tick = 30 * HZ;
    g.specialists();
    assert!(g.field.units[0].disabled);
    g.tick += 1;
    g.specialists();
    assert!(!g.field.units[0].disabled);
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        let mut online = g.snapshot();
        online["replay_label"] = json!("server-online");
        std::fs::write(
            std::path::PathBuf::from(dir).join("deployer-server-replay.json"),
            serde_json::to_string_pretty(&json!([g.welcome(1), disabled, online])).unwrap() + "\n",
        )
        .unwrap();
    }
}
#[test]
fn component_break_and_manual_upgrade_do_not_recurse() {
    let mut g = fixture(5);
    for key in [
        "deployer.wave.001",
        "deployer.boss.003",
        "deployer.wave.008",
    ] {
        give(&mut g, key, 1);
    }
    for (idx, x) in [100., 250., 400.].into_iter().enumerate() {
        let p = g.players.get_mut(&1).unwrap();
        p.control.cursor = x;
        p.kit.profile = if idx == 1 { 1 } else { 0 };
        p.control.press = true;
        g.specialists();
    }
    assert_eq!(g.field.units.len(), 3);
    assert_eq!(g.field.units[0].component, g.field.units[2].component);
    let p = g.players.get_mut(&1).unwrap();
    p.control.cursor = 100.;
    p.interact = true;
    for _ in 0..3 * HZ {
        g.tick += 1;
        g.specialists();
    }
    assert_eq!(
        g.field.units.iter().map(|u| u.level).collect::<Vec<_>>(),
        [1, 1, 0]
    );
    let p = g.players.get_mut(&1).unwrap();
    p.interact = false;
    p.control.cursor = 250.;
    p.control.action = Some(Action::Remove);
    g.specialists();
    assert_eq!(g.field.units.len(), 2);
    assert_ne!(g.field.units[0].component, g.field.units[1].component);
    assert_eq!(g.field.units[0].max_hp, 180.);
}
#[test]
fn agent_fusion_keeps_one_body_and_plasma_survives_ticks() {
    let mut g = fixture(3);
    give(&mut g, "orchestrator.boss.009", 1);
    give(&mut g, "orchestrator.wave.050", 1);
    enemy(&mut g, 2010.);
    for _ in 0..2 {
        g.players.get_mut(&1).unwrap().control.press = true;
        g.specialists();
    }
    assert_eq!(g.field.units.len(), 1);
    assert_eq!(g.field.units[0].max_hp, 300.);
    let id = g.enemies[0].id;
    assert!(g.field.plasma.is_empty());
    assert_eq!(g.field.agent_shots.len(), 1);
    for t in 2..16 {
        g.tick = t;
        g.agent_shots();
    }
    assert!(g.field.agent_shots.is_empty());
    assert_eq!(g.field.plasma[&id], 1);
    let hp = g.enemies[0].hp;
    g.tick = HZ;
    g.plasma();
    assert!((hp - g.enemies[0].hp - 0.2).abs() < 0.001);
    assert_eq!(g.field.plasma[&id], 1);
}
#[test]
fn failed_multibuild_is_atomic() {
    let mut g = fixture(5);
    give(&mut g, "deployer.wave.012", 1);
    let p = g.players.get_mut(&1).unwrap();
    p.control.cursor = 460.;
    p.control.press = true;
    g.specialists();
    assert!(g.field.units.is_empty());
    assert_eq!(g.players[&1].kit.stock, 3);
    let p = g.players.get_mut(&1).unwrap();
    p.control.cursor = 120.;
    p.control.press = true;
    g.specialists();
    assert_eq!(g.field.units.len(), 2);
    assert_eq!(g.players[&1].kit.stock, 2);
}

#[test]
fn profiles_preserve_full_rate_simulation_and_keyframes() {
    let mut g = fixture(3);
    for (n, hz) in [(0, 32), (700, 20), (2000, 16)] {
        while g.enemies.len() < n {
            enemy(&mut g, 2010.);
        }
        let mut frames = 0;
        let mut last = 0;
        for t in 1..=HZ {
            g.tick = t;
            if g.snapshot_due() {
                assert!(t - last <= 4);
                last = t;
                frames += 1;
            }
        }
        assert_eq!(frames, hz);
        assert_eq!(last, HZ);
    }
}
#[test]
fn friendly_fire_is_opt_in_and_alt_is_safe() {
    let mut g = fixture(7);
    give(&mut g, "patcher.wave.103", 1);
    let mut ally = Player {
        id: 2,
        class: Some(0),
        online: true,
        ..Default::default()
    };
    ally.spawn([1860., 2050.]);
    ally.hp = 60.;
    g.players.insert(2, ally);
    for test in 0..2 {
        let p = g.players.get_mut(&1).unwrap();
        p.control.press = true;
        p.secondary = test == 1;
        let hp = g.players[&2].hp;
        for _ in 0..20 {
            g.tick += 1;
            g.specialists();
        }
        if test == 0 {
            assert!(g.players[&2].hp < hp);
        } else {
            assert!(g.players[&2].hp > hp);
            assert_eq!(g.players[&2].kit.mutations, 1);
        }
    }
}

// Run every class card through its real input path. This catches stale loadouts,
// mismatched class indices, non-finite geometry and state leaking between sessions.
// Individual balance and proc assertions live in the focused tests above.
#[test]
fn every_class_card_survives_combat_and_reset() {
    let mut g = room("campus", Mode::Sandbox, 8);
    let mut seen = std::collections::BTreeSet::new();
    for (index, &key) in talents::ACTIVE.iter().enumerate() {
        assert!(seen.insert(key));
        let card = &g.catalog.cards[key];
        let class = CLASSES.iter().position(|k| *k == card.scope).unwrap();
        let id = class as u32 + 1;
        let levels = card.max_level.unwrap_or(1);
        let boss = card.source == "boss";
        let n = key.rsplit_once('.').unwrap().1.parse::<usize>().unwrap();
        g.reset(true);
        g.enemies.clear();
        assert!(g.players[&id].levels.is_empty());
        if g.grant(1, id, key.to_string()).is_err() {
            // Dependencies precede their consumers in the class registry.
            for &base in &talents::ACTIVE[..index] {
                if g.catalog.cards[base].scope != CLASSES[class] {
                    continue;
                }
                g.grant(1, id, base.to_string()).unwrap();
                if g.grant(1, id, key.to_string()).is_ok() {
                    break;
                }
            }
        }
        for _ in 1..levels {
            g.grant(1, id, key.to_string()).unwrap();
        }
        let p = g.players.get_mut(&id).unwrap();
        assert_eq!(if boss { p.legend(n) } else { p.skill(n) }, levels, "{key}");
        p.x = 1800.;
        p.y = 2050.;
        p.control.cursor = 100.;
        p.control.press = true;
        if class == 5 && n <= 7 && !boss {
            p.kit.profile = n as u32;
        }
        if class == 3 && n <= 3 && !boss {
            p.kit.profile = n as u32;
        }
        for x in [1950., 1975., 2070.] {
            enemy(&mut g, x);
        }
        for t in 0..HZ {
            let p = g.players.get_mut(&id).unwrap();
            p.fire = true;
            p.last_input = t;
            p.secondary = t == 10;
            p.shift = t == 36;
            g.step();
            let p = &g.players[&id];
            assert!(
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.hp.is_finite()
                    && p.protection.shield.is_finite(),
                "{key} at {t}"
            );
            assert!(
                g.enemies
                    .iter()
                    .all(|e| e.hp.is_finite() && e.x.is_finite() && e.y.is_finite()),
                "{key} at {t}"
            );
            assert!(
                g.bullets
                    .iter()
                    .all(|b| b.vx.is_finite() && b.vy.is_finite()),
                "{key} at {t}"
            );
        }
        assert_eq!(g.phase, "practice", "{key}");
        assert!(
            g.field
                .units
                .iter()
                .all(|u| u.hp > 0. && u.hp <= u.max_hp && u.max_hp.is_finite()),
            "{key}"
        );
    }
    assert_eq!(seen.len(), 780);
}

#[test]
fn shared_generator_spends_once_across_players() {
    let mut g = fixture(5);
    give(&mut g, "deployer.wave.004", 1);
    give(&mut g, "deployer.wave.063", 1);
    let mut ally = Player {
        id: 2,
        class: Some(0),
        online: true,
        ..Default::default()
    };
    ally.spawn([1850., 2050.]);
    g.players.insert(2, ally);
    let p = g.players.get_mut(&1).unwrap();
    p.kit.profile = 4;
    p.control.press = true;
    g.specialists();
    for p in g.players.values_mut() {
        p.protection.shield = 0.;
        p.barriers = Default::default();
    }
    assert_eq!(g.players.get_mut(&1).unwrap().hit(g.tick, 18.), 0.);
    assert!(g.players.get_mut(&2).unwrap().hit(g.tick, 5.) > 0.);
    g.tick += 1;
    g.specialists();
    assert!(g.players.get_mut(&1).unwrap().hit(g.tick, 1.) > 0.);
    g.tick = 3 * HZ + 1;
    g.specialists();
    g.players.get_mut(&2).unwrap().protection.shield = 0.;
    g.players.get_mut(&2).unwrap().barriers = Default::default();
    assert_eq!(g.players.get_mut(&2).unwrap().hit(g.tick, 20.), 0.);
}
#[test]
fn solo_station_rescues_before_loss_once_per_wave() {
    let mut g = fixture(5);
    give(&mut g, "deployer.wave.003", 1);
    give(&mut g, "deployer.wave.056", 1);
    let p = g.players.get_mut(&1).unwrap();
    p.kit.profile = 3;
    p.control.press = true;
    g.step();
    g.players.get_mut(&1).unwrap().hit(g.tick, 10000.);
    g.station_rescue();
    assert!(g.players[&1].hp > 0.);
    assert!(g.field.units[0].disabled);
    g.tick += 3 * HZ;
    g.players.get_mut(&1).unwrap().hit(g.tick, 10000.);
    g.station_rescue();
    assert_eq!(g.players[&1].hp, 0.);
    g.mode = Mode::Drill;
    g.finish_wave();
    g.specialists();
    assert_eq!(g.wave, 2);
    assert!(!g.field.units[0].disabled);
}

#[test]
fn team_score_uses_actual_hits_once_and_clears_on_reset() {
    let mut g = fixture(4);
    enemy(&mut g, 1950.);
    g.enemies[0].hp = 4.;
    g.enemies[0].protection.shield = 3.;
    give(&mut g, "compiler.wave.038", 1);
    g.players.get_mut(&1).unwrap().fire = true;
    g.step();
    g.step();
    let s = &g.players[&1].stats.score;
    assert_eq!(s.dealt, 7.);
    assert_eq!(s.defeated, 1);
    g.reset(true);
    assert_eq!(g.players[&1].stats.score.dealt, 0.);
}
#[test]
fn patcher_details_match_the_actual_shot() {
    let mut g = fixture(7);
    give(&mut g, "patcher.wave.096", 1);
    let p = g.players.get_mut(&1).unwrap();
    assert_eq!(p.needle_values(), [2., 18.]);
    p.control.press = true;
    enemy(&mut g, 1850.);
    for _ in 0..10 {
        g.step();
    }
    assert_eq!(g.enemies[0].hp, 9982.);
    let sheet = g.snapshot()["players"][0]["stats"]["sheet"].clone();
    assert_eq!(sheet["needle"], json!([2., 18.]));
}

mod triggers;

#[test]
fn late_control_plasma_and_infection_hits_receive_common_effects_once() {
    // All three producers run after the first post-combat pass in Game::step.
    // A kill must refund both abilities and drain actual HP/shield only once.
    for class in [1, 3, 7] {
        let mut g = fixture(class);
        g.map.rects.clear();
        give(&mut g, "common.wave.001", 10);
        give(&mut g, "common.wave.008", 1);
        enemy(&mut g, 1940.);
        enemy(&mut g, 2010.);
        let target = g.enemies[1].id;
        g.enemies[1].hp = 1.;
        g.enemies[1].protection.shield = 1.;
        g.enemies[1].motion.armor = Some(0.);
        match class {
            1 => {
                g.enemies[0].signal.until = HZ;
            }
            3 => {
                give(&mut g, "orchestrator.wave.050", 1);
                g.field.plasma.insert(target, 50);
                g.tick = HZ - 1;
            }
            7 => {
                give(&mut g, "patcher.wave.054", 1);
                let outbreak = infection::Outbreak::launch(
                    &g.players[&1],
                    g.tick,
                    &mut g.enemies[0],
                    &mut g.journal,
                    2.,
                );
                // The initial injection is a previous-tick event, not part
                // of the actual spread hit whose effects we are measuring.
                g.field.outbreaks.push(outbreak);
                g.tick = 10;
            }
            _ => unreachable!(),
        }
        let p = g.players.get_mut(&1).unwrap();
        p.hp = 20.;
        p.shift_until = 1000;
        p.secondary_until = 2000;
        let old_tick = g.tick;
        let regen = if (old_tick + 1) % HZ == 0 {
            p.recovery()
        } else {
            0.
        };
        g.step();
        assert_eq!(g.tick, old_tick + 1);
        let hits: Vec<_> = g
            .journal
            .events
            .iter()
            .filter(|e| e.tick == g.tick && e.kind == "enemy_hit" && e.actor == 1)
            .collect();
        let dealt: f32 = hits.iter().map(|e| e.amount).sum();
        assert_eq!(dealt, 2., "class {class}");
        assert_eq!(
            g.journal
                .events
                .iter()
                .filter(|e| e.tick == g.tick && e.kind == "enemy_defeated" && e.target == target)
                .count(),
            1,
            "class {class}"
        );
        let p = &g.players[&1];
        assert!((p.hp - 20. - regen - 0.2).abs() < 0.001, "class {class}");
        assert_eq!((p.shift_until, p.secondary_until), (994, 1994));
        g.step();
        assert_eq!(
            (g.players[&1].shift_until, g.players[&1].secondary_until),
            (994, 1994)
        );
    }
}

#[test]
fn autocomplete_early_and_late_kills_refund_and_launch_echoes_once() {
    let mut g = fixture(1);
    g.map.rects.clear();
    for key in [
        "autocomplete.wave.007",
        "autocomplete.wave.041",
        "autocomplete.boss.001",
    ] {
        give(&mut g, key, 1);
    }
    enemy(&mut g, 1940.);
    enemy(&mut g, 2010.);
    enemy(&mut g, 1800.);
    g.enemies[0].signal.until = HZ;
    let late = g.enemies[1].id;
    let early = g.enemies[2].id;
    g.enemies[1].hp = 1.;
    g.enemies[2].hp = 1.;
    g.players.get_mut(&1).unwrap().charges = vec![1000];
    network::missile(
        &mut g.next,
        &mut g.bullets,
        &g.players[&1],
        g.tick,
        [1800., 2050.],
        0.,
        "missile",
        1.,
    );
    g.step();
    assert_eq!(g.players[&1].charges, vec![936]);
    let kills: Vec<_> = g
        .journal
        .events
        .iter()
        .filter(|e| e.tick == g.tick && e.kind == "enemy_defeated" && e.actor == 1)
        .map(|e| e.target)
        .collect();
    assert_eq!(kills, vec![early, late]);
    let echoes: Vec<_> = g
        .bullets
        .iter()
        .filter(|b| b.kind == "echo_missile")
        .map(|b| b.id)
        .collect();
    assert_eq!(echoes.len(), 4);
    g.step();
    assert_eq!(g.players[&1].charges, vec![936]);
    assert_eq!(
        g.bullets
            .iter()
            .filter(|b| b.kind == "echo_missile")
            .map(|b| b.id)
            .collect::<Vec<_>>(),
        echoes
    );
}

#[test]
fn lethal_rewind_last_chance_and_context_cover_spend_only_one_success_per_hit() {
    for valid in [false, true] {
        let mut g = room("campus", Mode::Sandbox, 8);
        g.enemies.clear();
        g.map.rects.clear();
        g.lab_level(1, 3, "context.boss.013", 1, false).unwrap();
        g.lab_level(1, 8, "common.boss.001", 1, false).unwrap();
        g.lab_level(1, 8, "patcher.boss.005", 1, false).unwrap();
        let c = g.players.get_mut(&3).unwrap();
        (c.x, c.y) = (1850., 2050.);
        for t in 1..=4 * HZ + 1 {
            g.tick = t;
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp) = if t == 1 {
                (1850., 2050., 80.)
            } else {
                (1900., 2050., 20.)
            };
            g.patcher();
        }
        let start = g.tick;
        g.support(); // Real Context, not a manually set covered flag.
        let p = g.players.get_mut(&8).unwrap();
        assert!(p.aura_state.covered);
        if !valid {
            p.kit.anchor = None;
        }
        p.protection.immune_until = 0;
        p.hit(start, 100000.);
        let first = if valid {
            assert_eq!(p.hp, 48.);
            assert_eq!(p.shift_until, start + 8 * HZ);
            assert!(!p.stats.last_chance && !p.aura_state.rescued);
            assert_eq!(p.downed_until, 0);
            start + 1
        } else {
            assert_eq!(p.shift_until, 0);
            start
        };
        if valid {
            p.hit(first, 100000.);
        }
        let saved_hp = 0.3 * p.max_hp as f32;
        assert_eq!(p.hp, saved_hp);
        assert!(p.stats.last_chance && !p.aura_state.rescued);
        assert_eq!(p.hit(first + 2 * HZ - 1, 100000.), 0.);
        assert_eq!(p.hp, saved_hp);
        p.hit(first + 2 * HZ, 100000.);
        assert_eq!(p.hp, saved_hp);
        assert!(p.stats.last_chance && p.aura_state.rescued);
        assert_eq!(p.downed_until, 0);
        p.hit(first + 4 * HZ, 100000.);
        assert_eq!(p.hp, 0.);
        assert!(p.downed_until > first + 4 * HZ);
    }
}
