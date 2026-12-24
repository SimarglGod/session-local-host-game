//! Exercise only public commands, including movement, shop debits and voting.
use super::*;

fn run(map: &str, difficulty: u8, defensive: bool, historical: bool) -> Game {
    let mut g = Game::default();
    if historical {
        g.set_offline_campaign_seed(211).unwrap();
    }
    g.join(1).unwrap();
    g.command(
        1,
        1,
        Configure {
            map: map.into(),
            mode: Mode::Campaign,
        },
    )
    .unwrap();
    g.command(
        1,
        1,
        Select {
            class: "context".into(),
        },
    )
    .unwrap();
    g.command(1, 1, Difficulty { value: difficulty }).unwrap();
    g.command(1, 1, Ready { value: true }).unwrap();
    g.command(1, 1, Start).unwrap();
    let mut seq = 0;
    let mut previous = 0;
    for _ in 0..(HZ * 3600) {
        let wave = g.wave;
        let p = &g.players[&1];
        if wave != previous {
            println!(
                "wave {wave}, hp {:.0}/{}, developer {:.0}, wallet {}",
                p.hp, p.max_hp, g.objectives[0].hp, p.wallet
            );
            previous = wave;
        }
        let hp_target = if defensive {
            (450 + wave * 75).min(3200)
        } else {
            400
        };
        if let Some(o) = &p.offer {
            let score = |key: &str| match key {
                "common.wave.021" => 100,
                "common.boss.005" => 98,
                "common.boss.013" => 97,
                "common.boss.014" => 96,
                "context.boss.015" | "context.boss.008" => 95,
                "common.wave.001" if p.w(1) < 2. => 93,
                "context.wave.015" | "context.wave.004" | "context.wave.019"
                | "context.wave.023" => 91,
                "common.wave.020" if p.max_hp < hp_target => 90,
                k if k.starts_with("common.shop.") => match g.catalog.shop[k].stat.as_str() {
                    "common.hp" if p.max_hp < hp_target.max(500) => 99,
                    "common.primary_rate" => 93,
                    "common.damage" => 92,
                    "common.secondary_haste" => 87,
                    _ => 50,
                },
                "context.wave.001" | "context.wave.043" | "context.wave.047"
                | "context.wave.051" => 85,
                "common.wave.017" | "common.wave.018" | "common.wave.010" | "common.wave.011"
                | "common.wave.013" => 0,
                k if k.starts_with("context.") => 80,
                _ => 60,
            };
            let talent = o.choices.iter().max_by_key(|k| score(k)).unwrap().clone();
            g.command(
                1,
                g.session,
                Choose {
                    offer: o.id,
                    talent,
                },
            )
            .unwrap();
        } else {
            let cmd = match g.phase {
                _ if g.run.vote_wave != 0 && p.vote.is_none() => Some(Vote {
                    wave: g.run.vote_wave,
                    project: *g
                        .run
                        .ballot
                        .iter()
                        .max_by_key(|&&i| {
                            [50, 90, 75, 20, 45, 0, 80, 85, 40, 0, 70, 65, 52, 60, 55][i as usize]
                        })
                        .unwrap(),
                }),
                "practice" if g.tick % 4 == 0 => {
                    let o = g
                        .objectives
                        .iter()
                        .filter(|o| o.critical)
                        .min_by(|a, b| a.hp.total_cmp(&b.hp))
                        .unwrap();
                    let target = g.enemies.iter().min_by(|a, b| {
                        (a.x - p.x)
                            .hypot(a.y - p.y)
                            .total_cmp(&(b.x - p.x).hypot(b.y - p.y))
                    });
                    let (x, y) = match target {
                        Some(e) if e.boss || g.run.remaining < 3 => (e.x, e.y),
                        _ => (o.x, o.y),
                    };
                    let a = g.tick as f32 * 0.038;
                    let r = if wave % 4 == 0 { 105. } else { 82. };
                    let (x, y) = (x + a.cos() * r, y + a.sin() * r);
                    let distance = (x - p.x).hypot(y - p.y);
                    let travel = if distance > 7. { 1. / distance } else { 0. };
                    seq += 1;
                    Some(Input {
                        seq,
                        dx: (x - p.x) * travel,
                        dy: (y - p.y) * travel,
                        angle: 0.,
                        cursor: 0.,
                        action: None,
                        fire: true,
                        reload: false,
                        interact: false,
                        shift: false,
                        secondary: p.secondary_until <= g.tick
                            || p.class == Some(7)
                                && (p.experiment_hud(g.tick)[0] > 0
                                    || p.gauges.alt_stock.is_some_and(|stock| stock[0] > 0)),
                    })
                }
                "shop" if !p.confirmed && p.wallet >= 150 => Some(Buy {
                    wave,
                    tx: p.last_tx + 1,
                    price: 150,
                    focus: if p.max_hp < hp_target {
                        "defense"
                    } else {
                        "attack"
                    }
                    .into(),
                }),
                "shop" if !p.confirmed => Some(Continue { wave }),
                "vote" if p.vote.is_none() => Some(Vote {
                    wave,
                    project: *g
                        .run
                        .ballot
                        .iter()
                        .max_by_key(|&&i| {
                            [50, 90, 75, 20, 45, 0, 80, 85, 40, 0, 70, 65, 52, 60, 55][i as usize]
                        })
                        .unwrap(),
                }),
                "won" | "lost" => break,
                _ => None,
            };
            if let Some(cmd) = cmd {
                g.command(1, g.session, cmd).unwrap();
            }
        }
        g.step();
    }
    println!(
        "{} tick {}, wave {}, remaining {}, hp {}, developer {}",
        g.phase, g.tick, g.wave, g.run.remaining, g.players[&1].hp, g.objectives[0].hp
    );
    g
}
#[test]
fn original_solo_tactics_are_recorded() {
    // This is the original 9440a0b bot and balance reference, not a
    // claim that its unchanged tactics defeat the stronger beta teachers.
    let g = run("campus", 0, false, true);
    assert_eq!(g.phase, "won");
    assert_eq!(g.wave, 36);
    assert_eq!(g.run.projects.len(), 9);
}
#[test]
fn historical_solo_campaign_commands() {
    let g = run("campus", 0, true, true);
    assert_eq!(g.phase, "won");
    assert_eq!(g.wave, 36);
    assert_eq!(g.run.projects.len(), 9);
}

#[test]
#[ignore = "explicit bot balance survey, no claim of human success"]
fn campaign_matrix() {
    let mut rows = vec![];
    for map in ["campus", "complex", "twin"] {
        for difficulty in 0..=3 {
            let g = run(map, difficulty, false, false);
            let p = &g.players[&1];
            rows.push(json!({"map":map,"difficulty":difficulty,"wave":g.wave,"phase":g.phase,"ticks":g.tick,"hp":p.hp,
 "goals":g.objectives.iter().filter(|o|o.critical).map(|o|o.hp).collect::<Vec<_>>(),
 "wallet":p.wallet,"completed":p.stats.completed,"projects":g.run.projects,"levels":p.levels}));
        }
    }
    if let Ok(path) = std::env::var("SESSION_CAMPAIGN_REPORT") {
        std::fs::write(
            path,
            serde_json::to_string_pretty(
                &json!({"class":"context","hz":HZ,"seed":211,"players":1,"runs":rows}),
            )
            .unwrap()
                + "\n",
        )
        .unwrap();
    }
}

#[test]
fn offline_campaign_seed_replays_opening_without_touching_live_rules() {
    fn opening(seed: Option<u64>, live_rules: bool) -> Value {
        let mut g = Game::default();
        if let Some(seed) = seed {
            g.set_offline_campaign_seed(seed).unwrap();
            if live_rules {
                g.set_offline_beta_rules(true).unwrap();
            }
        }
        g.join(1).unwrap();
        g.command(
            1,
            g.session,
            Configure {
                map: "campus".into(),
                mode: Mode::Campaign,
            },
        )
        .unwrap();
        g.command(
            1,
            g.session,
            Select {
                class: "context".into(),
            },
        )
        .unwrap();
        g.command(1, g.session, Difficulty { value: 1 }).unwrap();
        g.command(1, g.session, Ready { value: true }).unwrap();
        g.command(1, g.session, Start).unwrap();
        assert_eq!(g.set_offline_campaign_seed(919), Err("in_progress"));
        json!({"deployed":g.snapshot()["enemies"],"pending":g.run.pending})
    }
    let live = opening(None, true);
    assert!(!live["deployed"].as_array().unwrap().is_empty());
    assert_eq!(live, opening(Some(211), true));
    let alternate = opening(Some(307), true);
    assert_ne!(alternate, live);
    assert_eq!(alternate, opening(Some(307), true));
    // The historical offline setting remains reproducible independently.
    let historical = opening(Some(211), false);
    assert_eq!(historical, opening(Some(211), false));
    assert_ne!(historical, live);
}
