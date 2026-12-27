use super::*;
fn complete(g: &mut Game) {
    // Kill every scheduled pack through the same accounting path, without simulating DPS.
    loop {
        g.tick = g.wave_start + ((g.tick - g.wave_start) / HZ + 1) * HZ - 1;
        for e in &mut g.enemies {
            // Synthetic lethal event to test progression independent of
            // actual DPS. Separate tests exercise real damage/kill credit.
            if e.hp > 0. {
                e.hp = 0.;
                g.journal
                    .record(g.tick, "enemy_defeated", 1, e.id, [e.x, e.y], 0.);
            }
        }
        g.step();
        if g.phase != "practice" {
            break;
        }
    }
    assert_eq!(
        g.phase,
        if g.mode == Mode::Campaign && g.wave == 36 || !g.beta_campaign_rules() {
            "reward"
        } else {
            "shop"
        }
    );
    assert_eq!(g.run.remaining, 0);
    assert_eq!(g.run.credited, g.run.budget);
}
fn pick(g: &mut Game, id: u32) {
    let o = g.players[&id].offer.as_ref().unwrap();
    let key = o.choices[0].clone();
    let offer = o.id;
    g.command(
        id,
        g.session,
        Choose {
            offer,
            talent: key.clone(),
        },
    )
    .unwrap();
    assert!(
        g.command(id, g.session, Choose { offer, talent: key })
            .is_err()
    );
}
#[test]
fn full_route_and_budget() {
    let mut g = room("campus", Mode::Campaign, 2);
    let mut expected_wallet = 0;
    for wave in 1..=36 {
        assert_eq!(g.wave, wave);
        expected_wallet += g.run.budget;
        if wave % 4 == 0 {
            assert_eq!(
                g.enemies[0].art,
                campaign::roster()[(wave / 4 - 1) as usize].key
            );
        }
        complete(&mut g);
        for id in 1..=2 {
            let p = &g.players[&id];
            let o = p.offer.as_ref().unwrap();
            assert_eq!(
                o.choices.len(),
                if wave % 4 == 0 {
                    5
                } else if p.w(9) > 0. {
                    4
                } else {
                    3
                },
                "{wave}"
            );
            assert_eq!(
                o.choices
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                o.choices.len()
            );
            if wave % 4 == 0 {
                let class = o
                    .choices
                    .iter()
                    .filter(|k| g.catalog.cards[*k].scope != "common")
                    .count();
                assert!((3..=4).contains(&class));
                assert!(o.choices.iter().all(|k| p.level(k) == 0));
            }
            for k in &o.choices {
                assert_eq!(
                    g.catalog.cards[k].source,
                    if wave % 4 == 0 { "boss" } else { "wave" }
                )
            }
            pick(&mut g, id);
        }
        if wave == 36 {
            g.step();
            break;
        }
        assert_eq!(g.phase, "shop");
        if wave % 4 == 3 {
            assert_eq!(g.run.vote_wave, wave);
            let project = *g.run.ballot.iter().find(|&&i| i != 10).unwrap();
            for id in [1, 2] {
                g.command(id, 2, Vote { wave, project }).unwrap();
                assert!(g.command(id, 2, Vote { wave, project }).is_err());
            }
            g.step();
            assert_eq!(g.run.projects.last(), Some(&project));
            assert_eq!(g.phase, "shop");
        }
        for id in [1, 2] {
            g.command(id, 2, Continue { wave }).unwrap()
        }
        g.step();
        assert_eq!(g.phase, "countdown");
        let tick = g.tick;
        for _ in 0..HZ * 3 {
            g.step()
        }
        assert!(g.tick > tick);
    }
    assert_eq!(g.phase, "won");
    assert_eq!(g.run.projects.len(), 9);
    for p in g.players.values() {
        assert_eq!(p.wallet, expected_wallet);
        assert_eq!(p.stats.projects, g.run.projects);
    }
    g.command(1, 2, Restart { confirm: true }).unwrap();
    assert!(
        g.run.projects.is_empty() && g.players[&1].levels.is_empty() && g.players[&1].wallet == 0
    );
}
#[test]
fn live_reward_and_vote_survive_break_and_never_stop_active_battle() {
    let mut g = room("twin", Mode::Campaign, 2);
    // End the third wave, but leave one reward and both votes unclaimed.
    g.wave = 3;
    g.enemies.clear();
    g.run.pending.clear();
    g.rewards();
    let offer = g.players[&1].offer.as_ref().unwrap().id;
    let ballot = g.run.ballot.clone();
    assert_eq!(g.phase, "shop");
    assert_eq!(g.run.vote_wave, 3);
    for id in [1, 2] {
        g.command(id, g.session, Continue { wave: 3 }).unwrap();
    }
    g.step();
    assert_eq!(g.phase, "countdown");
    g.run.left = 1;
    g.step();
    assert_eq!(g.phase, "practice");
    assert_eq!(g.wave, 4);
    assert_eq!(g.run.vote_left, 20 * HZ - 2);
    assert_eq!(g.players[&1].offer.as_ref().unwrap().id, offer);
    assert!(
        g.command(
            1,
            g.session,
            Vote {
                wave: 4,
                project: ballot[0]
            }
        )
        .is_err()
    );
    g.command(
        1,
        g.session,
        Vote {
            wave: 3,
            project: ballot[0],
        },
    )
    .unwrap();
    g.disconnect(2);
    g.players.get_mut(&2).unwrap().online = true;
    g.command(
        2,
        g.session,
        Vote {
            wave: 3,
            project: ballot[0],
        },
    )
    .unwrap();
    let before = g.tick;
    g.step();
    assert_eq!(g.tick, before + 1);
    assert_eq!(g.phase, "practice");
    assert_eq!(g.run.projects.last(), Some(&ballot[0]));
    assert!(g.run.ballot.is_empty());

    // A quick boss kill queues its legendary choice behind the free card.
    g.enemies.clear();
    g.run.pending.clear();
    g.rewards();
    let first = g.players[&1].offer.as_ref().unwrap();
    assert_eq!(first.id, offer);
    assert_eq!(first.queued, 1);
    for id in [1, 2] {
        g.command(id, g.session, Continue { wave: 4 }).unwrap();
    }
    g.step();
    g.run.left = 1;
    g.step();
    assert_eq!((g.phase, g.wave), ("practice", 5));
    pick(&mut g, 1);
    let legendary = g.players[&1].offer.as_ref().unwrap();
    assert_eq!(legendary.source, Some("boss"));
    assert_eq!(legendary.wave, Some(4));
    assert_eq!(legendary.choices.len(), 5);
    assert_ne!(legendary.id, offer);
    let before = g.tick;
    g.step();
    assert_eq!(g.tick, before + 1);
    assert_eq!(g.phase, "practice");
    let deadline = g.players[&1].offer.as_ref().unwrap().expires_at.unwrap();
    g.tick = deadline - 1;
    g.step();
    assert!(g.players[&1].offer.is_none());
    assert_eq!(g.players[&1].levels.values().sum::<u32>(), 2);
    assert_eq!(g.phase, "practice");
}

#[test]
fn transactions_resume_and_deadlines() {
    let mut g = room("complex", Mode::Campaign, 2);
    complete(&mut g);
    assert_eq!(g.phase, "shop");
    pick(&mut g, 1);
    pick(&mut g, 2);
    assert_eq!(g.players[&1].levels.len(), 1);
    for p in g.players.values_mut() {
        p.wallet = 150;
    }
    for (price, focus) in [(500, "any"), (0, "any"), (150, "invalid")] {
        assert!(
            g.command(
                1,
                2,
                Buy {
                    wave: 1,
                    tx: 1,
                    price,
                    focus: focus.into()
                }
            )
            .is_err()
        );
        assert_eq!(g.players[&1].wallet, 150);
    }
    let buy = || Buy {
        wave: 1,
        tx: 1,
        price: 150,
        focus: "attack".into(),
    };
    g.command(1, 2, buy()).unwrap();
    let saved = g.snapshot()["players"][0]["offer"].clone();
    assert!(g.command(1, 2, buy()).is_err());
    let choices = &g.players[&1].offer.as_ref().unwrap().choices;
    assert_eq!(
        choices
            .iter()
            .map(|k| &g.catalog.shop[k].stat)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    g.disconnect(1);
    g.step();
    g.players.get_mut(&1).unwrap().online = true;
    assert_eq!(g.snapshot()["players"][0]["offer"], saved);
    pick(&mut g, 1);
    let transfer = || Transfer {
        wave: 1,
        tx: 1,
        to: 1,
        amount: 80,
    };
    g.command(2, 2, transfer()).unwrap();
    assert!(g.command(2, 2, transfer()).is_err());
    assert_eq!((g.players[&1].wallet, g.players[&2].wallet), (80, 70));
    g.install(10);
    g.command(
        1,
        2,
        Buy {
            wave: 1,
            tx: 2,
            price: 300,
            focus: "defense".into(),
        },
    )
    .unwrap();
    assert_eq!(g.players[&1].wallet, 110);
    let saved = g.snapshot()["players"][0]["offer"].clone();
    // A paid package does not block readiness and is not auto-selected when
    // the shop closes. It remains an exact, debited offer in live combat.
    g.command(1, 2, Continue { wave: 1 }).unwrap();
    g.run.left = 1;
    g.step();
    assert_eq!(g.phase, "countdown");
    assert_eq!(g.snapshot()["players"][0]["offer"], saved);
    g.run.left = 1;
    g.step();
    assert_eq!(g.phase, "practice");
    assert_eq!(g.snapshot()["players"][0]["offer"], saved);
    assert_eq!(g.players[&1].wallet, 110);
    assert_eq!(g.players[&1].levels.values().sum::<u32>(), 2);
    // No expiry is attached to purchased packages, even after 45 seconds.
    g.tick += 46 * HZ;
    g.decision_tick();
    assert_eq!(g.snapshot()["players"][0]["offer"], saved);
    assert!(
        g.command(
            1,
            2,
            Buy {
                wave: g.wave,
                tx: 3,
                price: 150,
                focus: "any".into()
            }
        )
        .is_err()
    );
    pick(&mut g, 1);
    assert_eq!(g.players[&1].wallet, 110);
    assert_eq!(g.players[&1].levels.values().sum::<u32>(), 3);
}
#[test]
fn protection_twin_and_endless() {
    let mut g = room("twin", Mode::Endless, 1);
    g.install(6);
    g.install(8);
    g.install(12);
    for o in &g.objectives {
        assert_eq!((o.armor, o.max_hp), (50., 700.));
    }
    g.objectives[0].hp = 0.;
    g.step();
    assert_eq!(g.objectives[0].hp, 140.);
    g.objectives[1].hp = 0.;
    g.step();
    assert_eq!(g.phase, "lost");
    g.reset(true);
    g.wave = 40;
    g.enemies.clear();
    g.spawn_wave();
    assert_eq!(g.enemies.len(), 2);
    complete(&mut g);
    pick(&mut g, 1);
    g.step();
    assert_eq!(g.phase, "shop");
}
#[test]
fn twin_mobs_knocked_against_wall_walk_around_it() {
    let mut g = room("twin", Mode::Campaign, 7);
    g.enemies.clear();
    for (x, y, r) in [
        (1097.6561, 1253.0349, 26.),
        (1100.9417, 1259.9648, 20.),
        (1080.0984, 1257.8091, 22.),
        (1100., 1250., 30.),
        (1100., 1271., 9.),
    ] {
        assert!(g.map.free(x, y, r));
        assert!(g.flow.route([x, y]).is_none());
        g.spawn("reptiloid", [1100., 1200.]).unwrap();
        let e = g.enemies.last_mut().unwrap();
        (e.x, e.y, e.r, e.speed) = (x, y, r, 66. * 0.72);
    }
    let o = &g.objectives[0];
    let (x, y, r) = (o.x, o.y, o.r);
    for tick in 1..=60 * HZ {
        g.tick = tick;
        g.advance_mobs();
        assert!(g.enemies.iter().all(|e| g.map.free(e.x, e.y, e.r)));
    }
    assert_eq!(g.enemies.len(), 5);
    for e in &g.enemies {
        assert!(
            (e.x - x).hypot(e.y - y) <= e.r + r,
            "{} {} {}",
            e.x,
            e.y,
            e.r
        );
    }
    assert!(g.objectives[0].hp < DEV_MAX);
}

#[test]
fn teacher_health_by_party_and_difficulty() {
    let eighth = [
        350_000., 700_000., 1_137_500., 1_750_000., 2_275_000., 2_975_000., 3_675_000., 4_550_000.,
    ];
    for (i, expected) in eighth.into_iter().enumerate() {
        let mut g = room("campus", Mode::Campaign, i + 1);
        for (difficulty, scale) in [0.42, 1., 1.3, 1.6].into_iter().enumerate() {
            g.run.difficulty = difficulty as u8;
            let mut hp = vec![];
            for teacher in 1..=9 {
                g.wave = teacher * 4;
                g.enemies.clear();
                g.spawn_wave();
                assert_eq!(g.enemies.len(), 1);
                let e = &g.enemies[0];
                assert!(e.boss && e.hp == e.max_hp && e.hp > 0.);
                hp.push(e.hp);
            }
            assert!(hp[..8].windows(2).all(|pair| pair[0] < pair[1]));
            assert_eq!(hp[7], expected * scale);
            assert!((1.5..=2.).contains(&(hp[7] / hp[8])));
        }
    }
}

#[test]
fn teacher_health_ignores_build_and_keeps_endless_multiplier() {
    let mut g = room("complex", Mode::Endless, 8);
    g.run.difficulty = 1;
    for (wave, expected) in [(32, 4_550_000.), (32, 4_550_000.), (68, 9_100_000.)] {
        g.wave = wave;
        g.enemies.clear();
        g.spawn_wave();
        let boss = g
            .enemies
            .iter()
            .find(|e| e.art == campaign::roster()[7].key)
            .unwrap();
        assert_eq!(boss.max_hp, expected);
        assert_eq!(g.enemies.len(), if wave == 68 { 2 } else { 1 });
        if g.players[&1].levels.is_empty() {
            g.apply_card(1, "common.wave.001".into()).unwrap();
            assert!(!g.players[&1].levels.is_empty());
        }
    }
}

#[test]
fn teachers_travel_from_every_marked_room_through_real_doors() {
    for map in ["campus", "complex", "twin"] {
        let mut g = room(map, Mode::Campaign, 1);
        let points = g.map.esp.clone();
        let goals: Vec<_> = g
            .objectives
            .iter()
            .filter(|o| o.critical)
            .map(|o| [o.x, o.y])
            .collect();
        // All nine body sizes can physically route from all authored rooms.
        for (i, t) in campaign::roster().iter().take(9).enumerate() {
            let r = t.radius();
            let flow = Flow::new(&g.map, r + 4., &goals);
            assert!(
                points.iter().all(|&p| flow.route(p).is_some()),
                "{map}/{}",
                t.key
            );
            for &point in &points {
                g.enemies.clear();
                g.bullets.clear();
                g.threats.clear();
                g.tick = 0;
                g.wave_start = 0;
                g.wave = 4 * (i as u32 + 1);
                g.run.pending.clear();
                // Do not chase an artificial target outside the playable map.
                // With no visible living players the teacher approaches a
                // real developer, while retaining its normal attack schedule.
                for p in g.players.values_mut() {
                    p.online = false;
                }
                g.spawn_profile(i, point);
                let id = g.enemies[0].id;
                let start = goals
                    .iter()
                    .map(|[x, y]| (x - point[0]).hypot(y - point[1]))
                    .fold(f32::INFINITY, f32::min);
                let mut closest = start;
                for tick in 1..=90 * HZ {
                    g.tick = tick;
                    g.campaign_attacks();
                    let e = g.enemies.iter().find(|e| e.id == id).unwrap();
                    assert!(g.map.free(e.x, e.y, e.r));
                    closest = closest.min(
                        goals
                            .iter()
                            .map(|[x, y]| (x - e.x).hypot(y - e.y))
                            .fold(f32::INFINITY, f32::min),
                    );
                    // Clear attacks here; the separate live interaction tests
                    // already verify each projectile, contact and warning.
                    g.bullets.clear();
                    g.threats.clear();
                    g.enemies.retain(|e| e.id == id);
                    if closest < 400. {
                        break;
                    }
                }
                assert!(
                    closest < 400.,
                    "{map}/{} from {point:?}: start {start} closest {closest}",
                    t.key
                );
            }
        }
    }
}

#[test]
fn roster_and_placement() {
    for map in ["campus", "complex", "twin"] {
        let mut g = room(map, Mode::Campaign, 8);
        g.run.difficulty = 1;
        for wave in 1..=36 {
            g.reset(true);
            g.wave = wave;
            g.enemies.clear();
            g.spawn_wave();
            if wave == 1 {
                assert_eq!(g.run.remaining, 98)
            }
            for e in &g.enemies {
                assert!(g.map.free(e.x, e.y, e.r), "{map} {wave} {}", e.art);
                if e.role == "child" {
                    // These are the already-authored orbit/companion bodies
                    // attached to a planned gate deployment, not extra
                    // entries teleported into a protected room. A matrix
                    // orbit of radius 105 can extend beyond a 125px gate
                    // offset; validate its own origin and geometry exactly.
                    let parent = g
                        .enemies
                        .iter()
                        .find(|p| p.id == e.motion.brain.parent_id())
                        .unwrap();
                    let limit = match e.art {
                        "matrixelem" => 105.1,
                        "dbtwin_pair" => 48.1,
                        _ => panic!("unexpected initial child {}", e.art),
                    };
                    assert!((e.x - parent.x).hypot(e.y - parent.y) <= limit);
                    assert!(
                        g.objectives
                            .iter()
                            .all(|o| (o.x - e.x).hypot(o.y - e.y) >= o.r + e.r + 150.)
                    );
                    continue;
                }
                assert!(
                    g.map
                        .esp
                        .iter()
                        .any(|[x, y]| (x - e.x).hypot(y - e.y) <= if e.boss { 0.01 } else { 125. }),
                    "{map} {wave} {}",
                    e.art
                );
                assert!(
                    g.objectives
                        .iter()
                        .all(|o| (o.x - e.x).hypot(o.y - e.y) >= o.r + e.r + 260.)
                );
                assert!(g.flow.route([e.x, e.y]).is_some());
            }
            if wave % 4 == 0 {
                for _ in 0..3 * HZ {
                    g.step();
                }
                assert!(
                    g.bullets.iter().any(|b| b.kind == "hostile"),
                    "{map} {wave} {} {} {}",
                    g.phase,
                    g.tick,
                    g.enemies.len()
                );
                g.wave_start = g.tick;
                g.bullets.clear();
            }
        }
    }
}
#[test]
fn all_supported_shop_modifiers_and_common() {
    let mut g = room("campus", Mode::Sandbox, 8);
    g.apply_card(8, "patcher.wave.009".into()).unwrap();
    g.apply_card(8, "patcher.wave.025".into()).unwrap();
    let mut count = 0;
    for key in g.catalog.shop.keys().cloned().collect::<Vec<_>>() {
        if !g.supported(&key) {
            continue;
        }
        let c = &g.catalog.cards[&key];
        let class = if c.scope == "common" {
            5
        } else {
            CLASSES.iter().position(|&s| s == c.scope).unwrap()
        };
        let id = class as u32 + 1;
        let before = g.players[&id].stats.bonuses.clone();
        g.apply_card(id, key.clone())
            .unwrap_or_else(|e| panic!("{key} {e}"));
        assert_ne!(before, g.players[&id].stats.bonuses);
        count += 1;
    }
    assert_eq!(count, 228);
    g.apply_card(1, "common.wave.009".into()).unwrap();
    g.apply_card(1, "common.boss.001".into()).unwrap();
    let p = g.players.get_mut(&1).unwrap();
    p.hit(10, 100000.);
    assert_eq!(p.hp, (p.max_hp as f32) * 0.3);
    p.hit(10 + 2 * HZ, 100000.);
    assert_eq!(p.hp, 0.);
    assert_eq!(g.playable().len(), 1044);
}

#[test]
fn campaign_eligibility_all_classes_and_votes_without_quorum() {
    let mut g = room("campus", Mode::Campaign, 8);
    assert!(g.command(2, 2, Difficulty { value: 3 }).is_err());
    assert!(g.command(1, 2, Difficulty { value: 4 }).is_err());
    complete(&mut g);
    for p in g.players.values() {
        let o = p.offer.as_ref().unwrap();
        assert_eq!(o.choices.len(), 3);
        assert_eq!(
            g.catalog.cards[&o.choices[0]].scope,
            CLASSES[p.class.unwrap()]
        );
    }
    for id in 1..=8 {
        pick(&mut g, id);
    }
    g.wave = 3;
    g.phase = "practice";
    g.rewards();
    assert_eq!(g.phase, "shop");
    assert_eq!(g.run.vote_wave, 3);
    let options = g.run.ballot.clone();
    for id in 1..=8 {
        pick(&mut g, id);
        g.command(id, g.session, Continue { wave: 3 }).unwrap();
    }
    g.step();
    assert_eq!(g.phase, "countdown");
    g.run.left = 1;
    g.step();
    assert_eq!(g.phase, "practice");
    assert!(g.run.projects.is_empty());
    g.run.vote_left = 1;
    let tick = g.tick;
    g.step();
    assert_eq!(g.tick, tick + 1);
    assert_eq!(g.phase, "practice");
    assert!(options.contains(&g.run.projects[0]));
    complete(&mut g);
    for p in g.players.values() {
        let choices = &p.offer.as_ref().unwrap().choices;
        let classes = choices
            .iter()
            .filter(|k| g.catalog.cards[*k].scope == CLASSES[p.class.unwrap()])
            .count();
        assert!(matches!(classes, 3 | 4));
        assert_eq!(choices.len(), 5);
    }
}

#[test]
fn roster_all_team_sizes() {
    for map in ["campus", "complex", "twin"] {
        for n in 1..=8 {
            let mut g = room(map, Mode::Campaign, n);
            for wave in 1..=36 {
                g.wave = wave;
                g.enemies.clear();
                g.spawn_wave();
                assert!(!g.enemies.is_empty(), "{map}/{n}/{wave}");
                assert_eq!(g.enemies[0].boss, wave % 4 == 0);
                for e in &g.enemies {
                    assert!(
                        g.map.free(e.x, e.y, e.r) && e.hp.is_finite() && e.hp > 0.,
                        "{map}/{n}/{wave} {}",
                        e.art
                    );
                }
                g.step();
                assert_eq!(g.phase, "practice");
            }
        }
    }
}

// Isolate the wave draw from shopping and projects. Compare two paths
// through the same seeded rewards without giving the player arbitrary cards.
#[test]
fn reward_pools_after_milestones() {
    use std::collections::BTreeSet;
    let output = std::env::var_os("SESSION_POOL_REPORT");
    let samples = if output.is_some() { 256 } else { 4 };
    let mut rows = vec![];
    for (class, name) in CLASSES.iter().enumerate() {
        for prefer in [false, true] {
            let mut g = room("campus", Mode::Campaign, 1);
            let player = g.players.get_mut(&1).unwrap();
            player.class = Some(class);
            player.spawn(g.map.spawns[0]);
            let mut opened = BTreeSet::new();
            for wave in 1..=33 {
                g.wave = wave;
                if [1, 6, 13, 21, 33].contains(&wave) {
                    let p = &g.players[&1];
                    let build = g.catalog.build(
                        name,
                        1,
                        p.levels.iter().map(|(k, &v)| (k.as_str(), v)).collect(),
                    );
                    let pool: BTreeSet<_> = g
                        .catalog
                        .cards
                        .keys()
                        .filter(|k| g.catalog.eligible(k, "wave", &build) && g.supported(k))
                        .cloned()
                        .collect();
                    let slots = if p.w(9) > 0. { 4 } else { 3 };
                    let mut rarities = BTreeMap::new();
                    let mut seen = BTreeSet::new();
                    let mut first = BTreeSet::new();
                    let saved = g.rng.clone();
                    let next = g.next;
                    for _ in 0..samples {
                        g.rewards();
                        let offer = g.players[&1].offer.as_ref().unwrap();
                        let keys = &offer.choices;
                        assert_eq!(keys.len(), slots);
                        assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), slots);
                        first.insert(keys[0].clone());
                        for k in keys {
                            assert!(pool.contains(k), "{name} {wave} {k}");
                            let c = &g.catalog.cards[k];
                            assert!(matches!(c.rarity.as_str(), "C" | "U" | "R" | "E"));
                            *rarities.entry(c.rarity.clone()).or_insert(0u32) += 1;
                            seen.insert(k.clone());
                        }
                    }
                    g.rng = saved;
                    g.next = next;
                    rows.push(
                        json!({"class":name,"completed":wave-1,"prefer_opening":prefer,
                        "taken_openings":opened,"eligible":pool.len(),"observed":seen.len(),
                        "unseen":pool.difference(&seen).collect::<Vec<_>>(),
                        "first_slot_unique":first.len(),"slots":slots,"rarities":rarities}),
                    );
                }
                if wave == 33 {
                    break;
                }
                g.rewards();
                let p = &g.players[&1];
                let offer = p.offer.as_ref().unwrap();
                let intro = |k: &String| {
                    wave % 4 != 0
                        && g.catalog.cards[k].scope == *name
                        && super::super::progression::opening(class, k)
                        && p.level(k) == 0
                };
                let id = offer
                    .choices
                    .iter()
                    .find(|k| intro(k) == prefer)
                    .unwrap_or(&offer.choices[0])
                    .clone();
                if intro(&id) {
                    opened.insert(id.clone());
                }
                g.choose(1, offer.id, id).unwrap();
            }
        }
    }
    assert_eq!(rows.len(), 80);
    if let Some(path) = output {
        let data = json!({"seed":211,"players":1,"offers_per_row":samples,"rows":rows});
        std::fs::write(path, serde_json::to_string_pretty(&data).unwrap() + "\n").unwrap();
    }
}

#[test]
fn legendary_choice_reserves_build_and_new_directions_without_duplicates() {
    use crate::game::progression::legend_fit;
    let mut g = room("twin", Mode::Endless, 8);
    let mut report = vec![];
    for seed in 1..=16 {
        // A distinct campaign for every seed; leaving the previous seed's
        // legendary unchosen is intentional, but it must not contaminate the
        // next trial now that live offers persist until chosen or timed out.
        g.reset(true);
        g.rng = StdRng::seed_from_u64(seed);
        // Acquire real offers, rather than inventing a build for the test.
        g.run.introduced.clear();
        for wave in 1..=3 {
            g.wave = wave;
            g.rewards();
            for id in 1..=8 {
                pick(&mut g, id);
            }
        }
        g.wave = 4;
        g.rewards();
        for id in 1..=8 {
            let p = &g.players[&id];
            let build = g.catalog.build(
                CLASSES[p.class.unwrap()],
                8,
                p.levels
                    .iter()
                    .map(|(key, &value)| (key.as_str(), value))
                    .collect(),
            );
            let mut available = (0, 0);
            for key in g.catalog.cards.keys().filter(|key| {
                g.catalog.cards[*key].scope == build.class
                    && g.catalog.eligible(key, "boss", &build)
                    && g.supported(key)
            }) {
                let (known, new) = legend_fit(&g.catalog, &build, key);
                available.0 += usize::from(known);
                available.1 += usize::from(new);
            }
            let offer = p.offer.as_ref().unwrap();
            assert_eq!(
                (offer.source, offer.wave, offer.queued),
                (Some("boss"), Some(4), 0)
            );
            let choices = &offer.choices;
            assert_eq!(choices.len(), 5);
            let mut chosen = (0, 0);
            for key in choices
                .iter()
                .filter(|key| g.catalog.cards[*key].scope == build.class)
            {
                let (known, new) = legend_fit(&g.catalog, &build, key);
                chosen.0 += usize::from(known);
                chosen.1 += usize::from(new);
            }
            assert!(chosen.0 >= available.0.min(2), "{seed}/{id}");
            if available.1 > 0 {
                assert!(chosen.1 > 0, "{seed}/{id}");
            }
            assert_eq!(
                choices
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                5
            );
            report.push(json!({"seed":seed,"class":build.class,"available":available,"chosen":chosen,"cards":choices}));
        }
    }
    // Exhaust both legendary scopes: return an ordinary reward, never a
    // learned unique card or a paid legendary.
    let p = g.players.get_mut(&1).unwrap();
    p.offer = None;
    for c in g
        .catalog
        .cards
        .values()
        .filter(|c| c.source == "boss" && (c.scope == CLASSES[0] || c.scope == "common"))
    {
        p.levels.insert(c.id.clone(), 1);
    }
    g.rewards();
    let offer = &g.players[&1].offer.as_ref().unwrap().choices;
    assert!(!offer.is_empty());
    assert!(
        offer
            .iter()
            .all(|key| g.catalog.cards[key].source == "wave")
    );
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::Path::new(&dir).join("legendary-fit.json"),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn campaign_income_is_kill_only_shared_and_nonduplicating() {
    let mut g = room("campus", Mode::Campaign, 5);
    g.run.difficulty = 1;
    g.enemies.clear();
    let roster = |art| {
        campaign::roster()
            .iter()
            .position(|t| t.key == art)
            .unwrap()
    };
    let kinds = ["reptiloid", "ufo", "badlaunch", "spacejunk"];
    g.run.pending = kinds.iter().map(|&art| roster(art)).collect();
    g.run.total = g.run.pending.iter().copied().map(campaign::weight).sum();
    g.run.remaining = kinds.len() as u32;
    g.run.credited = 0;
    g.run.income_carry = 0;
    g.prepare_kill_economy();
    assert_eq!(g.run.budget, 4); // seven base coins × 0.66, maximum floor
    let at = g.center();
    for art in kinds {
        g.spawn_profile(roster(art), at);
    }
    g.run.pending.clear();
    // Downed players and players without the final blow still share the kill.
    g.players.get_mut(&2).unwrap().hp = 0.;
    let id = g.enemies[0].id;
    g.enemies[0].impact(g.tick, 1, 1e8, &mut g.journal);
    assert!(
        g.journal
            .events
            .iter()
            .any(|ev| ev.kind == "enemy_defeated" && ev.target == id)
    );
    g.credit();
    assert_eq!(g.run.income_carry, 6600);
    assert_eq!(g.run.remaining, 3);
    assert_eq!(g.run.credited, 0);
    g.enemies[1].impact(g.tick, 3, 1e8, &mut g.journal);
    g.credit();
    assert_eq!(g.run.income_carry, 9800);
    assert_eq!(g.run.credited, 1);
    assert_eq!(g.run.remaining, 2);
    assert!(g.players.values().all(|p| p.wallet == 1));
    // A fused enemy expiring on its own, or an ally defeat, is not a kill.
    g.enemies[2].hp = 0.;
    g.enemies[3].hp = 0.;
    let e = &g.enemies[3];
    g.journal
        .record(g.tick, "ally_defeated", 1, e.id, [e.x, e.y], 0.);
    // Duplicated/summoned children have no currency weight even if killed.
    g.children(vec![("debris", id, at, 1)]);
    let child = g.enemies.last_mut().unwrap();
    assert_eq!(child.weight, 0);
    child.impact(g.tick, 1, 1e8, &mut g.journal);
    g.credit();
    g.credit();
    assert_eq!(g.run.remaining, 0);
    assert_eq!(g.run.credited, 1);
    assert_eq!(g.run.income_carry, 9800);
    assert!(g.players.values().all(|p| p.wallet == 1));
    // Completing the wave is not itself a source of currency.
    g.enemies.clear();
    g.rewards();
    assert_eq!(g.phase, "shop");
    assert_eq!(g.run.credited, 1);
    assert!(g.players.values().all(|p| p.wallet == 1));
}

#[test]
fn live_campaign_projected_kill_income_rises_without_static_topups() {
    let mut rows = vec![];
    let mut balance_violations = vec![];
    for difficulty in 0..=3 {
        for party in 1..=8 {
            let mut g = room("campus", Mode::Campaign, party);
            g.run.difficulty = difficulty;
            let mut early = 0;
            let mut late = 0;
            for wave in [1, 2, 3, 4, 20, 35, 36] {
                g.wave = wave;
                g.enemies.clear();
                g.plan_wave();
                let budget = g.run.budget;
                assert_eq!(g.run.credited, 0);
                assert!(g.players.values().all(|p| p.wallet == 0));
                if wave <= 3 {
                    early += budget;
                } else if wave % 4 == 0 {
                    assert_eq!(budget, 0);
                } else if wave == 35 {
                    late = budget;
                }
            }
            assert!(
                early > 100 && late > early / 2,
                "{difficulty}/{party}: early={early} late={late}"
            );
            if difficulty == 1 {
                // One medium packet only with most scheduled targets actually
                // defeated; the late roster can fund a premium packet.
                if !(300..=360).contains(&early) || !(500..=1000).contains(&late) {
                    balance_violations
                        .push(format!("normal/{party}: opening {early}, final {late}"));
                }
            }
            rows.push(json!({"difficulty":difficulty,"party":party,"opening_max":early,"last_ordinary_max":late}));
        }
    }
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::Path::new(&dir).join("campaign-income-beta4.json"),
            serde_json::to_string_pretty(&rows).unwrap(),
        )
        .unwrap();
    }
    assert!(balance_violations.is_empty(), "{balance_violations:?}");
}

#[test]
fn input_and_cooldowns_are_live_during_shop_and_countdown() {
    let mut g = room("campus", Mode::Campaign, 2);
    g.enemies.clear();
    g.run.pending.clear();
    g.run.remaining = 0;
    g.tick = HZ;
    g.rewards();
    assert_eq!(g.phase, "shop");
    assert!(g.simulation_active());
    let me = &g.players[&1];
    let (x, y, ammo, start) = (me.x, me.y, me.ammo, g.tick);
    let [dx, dy] = [[1., 0.], [-1., 0.], [0., 1.], [0., -1.]]
        .into_iter()
        .find(|[dx, dy]| g.map.free(x + 100. * dx, y + 100. * dy, R))
        .unwrap();
    let input = |seq, fire, secondary, reload| Input {
        seq,
        dx,
        dy,
        angle: 0.,
        cursor: 0.,
        action: None,
        fire,
        reload,
        interact: false,
        shift: false,
        secondary,
    };
    g.command(1, g.session, input(1, true, true, false))
        .unwrap();
    for _ in 0..8 {
        g.step();
    }
    assert_eq!(g.tick, start + 8);
    assert_eq!(g.phase, "shop");
    let p = &g.players[&1];
    assert!((p.x - x).hypot(p.y - y) > 5.);
    assert!(p.ammo < ammo);
    assert!(p.secondary_until > start);
    assert!(g.enemies.is_empty());
    assert_eq!(g.run.remaining, 0);
    g.command(
        1,
        g.session,
        Talk {
            body: "".into(),
            help: true,
        },
    )
    .unwrap();
    g.command(1, g.session, input(2, false, false, true))
        .unwrap();
    g.run.left = 1;
    g.step();
    assert_eq!(g.phase, "countdown");
    let before = g.tick;
    let pos = [g.players[&1].x, g.players[&1].y];
    g.command(1, g.session, input(3, false, false, false))
        .unwrap();
    for _ in 0..10 {
        g.step();
    }
    assert_eq!(g.tick, before + 10);
    assert_eq!(g.phase, "countdown");
    assert_ne!([g.players[&1].x, g.players[&1].y], pos);
    assert!(g.enemies.is_empty());
    // The only wave deployment is at the transition, after the last tick.
    g.run.left = 1;
    g.step();
    assert_eq!((g.wave, g.phase), (2, "practice"));
    assert_eq!(g.wave_start, g.tick);
    assert!(g.run.remaining > 0);
    assert_eq!(
        g.run.remaining as usize,
        g.run.pending.len() + g.enemies.len()
    );
}

#[test]
fn agent_cast_in_the_break_survives_into_the_next_battle() {
    let mut g = room("campus", Mode::Campaign, 4);
    g.enemies.clear();
    g.run.pending.clear();
    g.run.remaining = 0;
    g.tick = HZ;
    g.rewards();
    let owner = 4;
    g.command(
        owner,
        g.session,
        Input {
            seq: 1,
            dx: 0.,
            dy: 0.,
            angle: 0.,
            cursor: 120.,
            action: None,
            fire: false,
            reload: false,
            interact: false,
            shift: false,
            secondary: true,
        },
    )
    .unwrap();
    g.step();
    let agent = g
        .field
        .units
        .iter()
        .find(|u| u.owner == owner && serde_json::to_value(u).unwrap()["agent_kind"] == 5)
        .unwrap();
    let (id, expiry) = (agent.id, agent.until);
    assert!(expiry > g.tick + HZ);
    g.run.left = 1;
    g.step();
    g.run.left = 1;
    g.step();
    assert_eq!((g.wave, g.phase), (2, "practice"));
    assert!(
        g.field
            .units
            .iter()
            .any(|u| u.id == id && u.until == expiry)
    );
}

#[test]
fn a_bought_offer_stays_ahead_of_rewards_from_later_waves() {
    let mut g = room("campus", Mode::Campaign, 1);
    g.enemies.clear();
    g.run.pending.clear();
    g.run.remaining = 0;
    g.rewards();
    pick(&mut g, 1);
    g.players.get_mut(&1).unwrap().wallet = 300;
    g.buy(1, g.wave, 1, 300, "any").unwrap();
    let bought = g.players[&1].offer.as_ref().unwrap().id;
    g.proceed(1, g.wave).unwrap();
    g.step();
    g.run.left = 1;
    g.step();
    assert_eq!((g.wave, g.phase), (2, "practice"));
    g.enemies.clear();
    g.run.pending.clear();
    g.run.remaining = 0;
    g.rewards();
    let offer = g.players[&1].offer.as_ref().unwrap();
    assert_eq!(offer.id, bought);
    assert_eq!(offer.source, Some("shop"));
    assert_eq!(offer.queued, 1);
    assert_eq!(offer.expires_at, None);
    pick(&mut g, 1);
    let reward = g.players[&1].offer.as_ref().unwrap();
    assert_ne!(reward.id, bought);
    assert_eq!(reward.source, Some("wave"));
    assert_eq!(reward.wave, Some(2));
    assert_eq!(g.players[&1].wallet, 0);
}

#[test]
fn offline_opening_period_preserves_roster_budget_and_live_defaults() {
    fn start(period: Option<u32>, size: u32, difficulty: u8) -> Game {
        let mut g = Game::default();
        assert_eq!(
            g.set_offline_opening_spawn_period(HZ * 2),
            Err("not_offline_lobby")
        );
        if let Some(period) = period {
            g.set_offline_campaign_seed(211).unwrap();
            assert!(g.set_offline_opening_spawn_period(1).is_err());
            g.set_offline_opening_spawn_period(period).unwrap();
            if size <= 4 && matches!(difficulty, 1 | 2) {
                g.set_offline_opening_party_count(true).unwrap();
                g.set_offline_party_count_all(true).unwrap();
            }
        }
        for id in 1..=size {
            g.join(id).unwrap();
        }
        g.command(
            1,
            g.session,
            Configure {
                map: "campus".into(),
                mode: Mode::Campaign,
            },
        )
        .unwrap();
        g.command(1, g.session, Difficulty { value: difficulty })
            .unwrap();
        for id in 1..=size {
            g.command(
                id,
                g.session,
                Select {
                    class: CLASSES[id as usize - 1].into(),
                },
            )
            .unwrap();
            g.command(id, g.session, Ready { value: true }).unwrap();
        }
        g.command(1, g.session, Start).unwrap();
        assert!(g.set_offline_opening_spawn_period(HZ * 2).is_err());
        g
    }
    // Historical controls must still reproduce their exact old rosters and
    // budget at either experimental period. Live B4 deliberately differs.
    for (size, difficulty, extra) in [(1, 0, 3), (1, 1, 1), (8, 0, 0), (8, 1, 0)] {
        let mut fast = start(Some(HZ), size, difficulty);
        let mut slow = start(Some(HZ * 2), size, difficulty);
        assert_eq!(fast.run.pending, slow.run.pending);
        assert_eq!(fast.run.total, slow.run.total);
        assert_eq!(fast.run.budget, slow.run.budget);
        assert_eq!(fast.enemies[0].hp, slow.enemies[0].hp);
        for _ in 0..HZ {
            fast.step();
            slow.step();
        }
        assert_eq!(fast.run.pending.len() + extra, slow.run.pending.len());
        assert_eq!(fast.run.budget, slow.run.budget);
        assert_eq!(fast.run.total, slow.run.total);
    }
    let mut live = start(None, 5, 1);
    let mut historical = start(Some(HZ), 5, 1);
    let live_pending = live.run.pending.len();
    let historical_pending = historical.run.pending.len();
    // The historical five-person control deliberately used the full
    // eight-person roster. Compare actual delivery speed, not raw total.
    assert_eq!(live.run.remaining, 75);
    assert_eq!(historical.run.remaining, 78);
    for _ in 0..HZ {
        live.step();
        historical.step();
    }
    assert!(
        live_pending - live.run.pending.len() > historical_pending - historical.run.pending.len()
    );
}

#[test]
fn offline_twin_solo_lane_preserves_wave_roster_and_requires_offline_access() {
    fn start(variant: u8) -> Game {
        let mut g = Game::default();
        assert_eq!(
            g.set_offline_twin_solo_lane(variant),
            Err("not_offline_lobby")
        );
        g.set_offline_campaign_seed(211).unwrap();
        assert!(g.set_offline_twin_solo_lane(4).is_err());
        g.set_offline_twin_solo_lane(variant).unwrap();
        g.set_offline_opening_spawn_period(2 * HZ).unwrap();
        g.set_offline_opening_party_count(true).unwrap();
        g.set_offline_party_count_all(true).unwrap();
        g.join(1).unwrap();
        g.command(
            1,
            g.session,
            Configure {
                map: "twin".into(),
                mode: Mode::Campaign,
            },
        )
        .unwrap();
        g.command(1, g.session, Difficulty { value: 1 }).unwrap();
        g.command(
            1,
            g.session,
            Select {
                class: "context".into(),
            },
        )
        .unwrap();
        g.command(1, g.session, Ready { value: true }).unwrap();
        g.command(1, g.session, Start).unwrap();
        assert!(g.set_offline_twin_solo_lane(0).is_err());
        g
    }
    let base = start(0);
    let lane = start(1);
    let mut lead = start(2);
    assert_eq!(base.run.remaining, 21);
    assert_eq!(base.run.remaining, lane.run.remaining);
    assert_eq!(base.run.remaining, lead.run.remaining);
    assert_eq!(base.run.total, lane.run.total);
    assert_eq!(base.run.total, lead.run.total);
    assert_eq!(base.run.budget, lane.run.budget);
    assert_eq!(base.run.budget, lead.run.budget);
    assert_eq!(base.enemies[0].art, lane.enemies[0].art);
    assert_eq!(base.enemies[0].hp, lane.enemies[0].hp);
    assert_eq!(base.run.pending, lane.run.pending);
    assert_eq!(lead.run.pending.len(), base.run.pending.len() + 1);
    assert!(lead.enemies.is_empty());
    assert!(lane.enemies[0].x > 2240.);
    lead.tick = 8 * HZ - 1;
    lead.campaign_attacks();
    assert!(lead.enemies.is_empty());
    lead.tick += 1;
    lead.campaign_attacks();
    assert_eq!(lead.enemies.len(), 1);
    assert_eq!(lead.run.pending, base.run.pending);
    assert_eq!(lead.enemies[0].art, base.enemies[0].art);
    assert_eq!(lead.enemies[0].hp, base.enemies[0].hp);
    assert!(lead.enemies[0].x > 2240.);
}

#[test]
fn live_twin_solo_announces_marked_gates_and_preserves_both_critical_bases() {
    fn start(size: u32, difficulty: u8, map: &str, mode: Mode, offline: bool) -> Game {
        let mut g = Game::default();
        if offline {
            g.set_offline_campaign_seed(211).unwrap();
            g.set_offline_opening_spawn_period(2 * HZ).unwrap();
            g.set_offline_opening_party_count(true).unwrap();
            g.set_offline_party_count_all(true).unwrap();
            g.set_offline_beta_rules(true).unwrap();
        }
        for id in 1..=size {
            g.join(id).unwrap();
        }
        g.command(
            1,
            1,
            Configure {
                map: map.into(),
                mode,
            },
        )
        .unwrap();
        g.command(1, 1, Difficulty { value: difficulty }).unwrap();
        for id in 1..=size {
            g.command(
                id,
                1,
                Select {
                    class: CLASSES[id as usize - 1].into(),
                },
            )
            .unwrap();
            g.command(id, 1, Ready { value: true }).unwrap();
        }
        g.command(1, 1, Start).unwrap();
        g
    }
    for difficulty in [1, 2] {
        let mut live = start(1, difficulty, "twin", Mode::Campaign, false);
        let mut control = start(1, difficulty, "twin", Mode::Campaign, true);
        assert_eq!(live.packet(), control.packet());
        assert_eq!(live.run.remaining, if difficulty == 1 { 26 } else { 32 });
        assert_eq!(live.objectives.iter().filter(|o| o.critical).count(), 2);
        let cue = live.run.solo_lane.unwrap();
        assert_eq!((cue.side, cue.opens_at), (0, 8 * HZ));
        assert_eq!(cue.point, Some(live.map.esp[0]));
        live.tick = cue.opens_at - 1;
        control.tick = live.tick;
        live.campaign_attacks();
        control.campaign_attacks();
        assert!(live.enemies.is_empty());
        assert_eq!(live.packet(), control.packet());
        live.tick += 1;
        control.tick += 1;
        live.campaign_attacks();
        control.campaign_attacks();
        assert_eq!(live.packet(), control.packet());
        assert_eq!(live.enemies.len(), 1);
        assert!((live.enemies[0].x - 2240.).hypot(live.enemies[0].y - 520.) <= 125.);
        for (wave, side) in [(2, 1), (3, 2), (4, 0), (5, 0), (6, 1), (7, 2)] {
            live.wave = wave;
            live.wave_start = live.tick;
            live.enemies.clear();
            live.plan_wave();
            if wave == 4 {
                assert!(live.run.solo_lane.is_none());
                assert!(live.enemies[0].boss);
            } else {
                let cue = live.run.solo_lane.unwrap();
                assert_eq!(cue.side, side);
                assert_eq!(cue.opens_at, live.tick + 16 * HZ);
                assert!(live.enemies.is_empty());
                live.tick = cue.opens_at;
                live.campaign_attacks();
                assert!(!live.enemies.is_empty());
                let [x, y] = live.map.esp[side];
                assert_eq!(cue.point, Some([x, y]));
                assert!(
                    live.enemies
                        .iter()
                        .all(|e| (e.x - x).hypot(e.y - y) <= 125.)
                );
            }
        }
        assert_eq!(live.objectives.iter().filter(|o| o.critical).count(), 2);
    }
    for (size, difficulty, map, mode) in [
        (2, 1, "twin", Mode::Campaign),
        (1, 0, "twin", Mode::Campaign),
        (1, 3, "twin", Mode::Campaign),
        (1, 1, "campus", Mode::Campaign),
        (1, 1, "twin", Mode::Endless),
    ] {
        let g = start(size, difficulty, map, mode, false);
        assert!(g.run.solo_lane.is_none());
        assert!(!g.enemies.is_empty());
    }
}

#[test]
fn offline_opening_party_count_is_fixed_by_party_and_preserves_live_budget() {
    fn start(size: u32, scaled: bool) -> Game {
        let mut g = Game::default();
        assert_eq!(
            g.set_offline_opening_party_count(true),
            Err("not_offline_lobby")
        );
        g.set_offline_campaign_seed(211).unwrap();
        g.set_offline_opening_party_count(scaled).unwrap();
        for id in 1..=size {
            g.join(id).unwrap();
        }
        g.command(
            1,
            g.session,
            Configure {
                map: "twin".into(),
                mode: Mode::Campaign,
            },
        )
        .unwrap();
        g.command(1, g.session, Difficulty { value: 1 }).unwrap();
        for id in 1..=size {
            g.command(
                id,
                g.session,
                Select {
                    class: CLASSES[id as usize - 1].into(),
                },
            )
            .unwrap();
            g.command(id, g.session, Ready { value: true }).unwrap();
        }
        g.command(1, g.session, Start).unwrap();
        assert!(g.set_offline_opening_party_count(false).is_err());
        g
    }
    for (size, count) in [(1, 21), (2, 34), (4, 53), (8, 78)] {
        let live = start(size, false);
        let scaled = start(size, true);
        assert_eq!(live.run.remaining, 78);
        assert_eq!(scaled.run.remaining, count);
        assert_eq!(live.run.budget, 150);
        assert_eq!(scaled.run.budget, 150);
        if size == 8 {
            assert_eq!(live.packet(), scaled.packet());
        }
    }
}

#[test]
fn live_roster_hp_damage_and_ordinary_wave_count_grow_with_party_and_wave() {
    // All four difficulties, every party size, all ordinary waves;
    // Independent boss roster and stronger B4 scaling.
    for difficulty in 0..=3 {
        let mut previous = vec![0; 27];
        for size in 1..=8 {
            let mut g = room("campus", Mode::Campaign, size);
            g.run.difficulty = difficulty;
            let (mut h, mut damage, mut count) = (0., 0., 0);
            let mut ordinal = 0;
            for wave in 1..=36 {
                g.wave = wave;
                g.enemies.clear();
                g.plan_wave();
                let next_h = g.mob_hp(100.);
                let next_damage = g.intensity();
                assert!(
                    next_h > h && next_damage > damage,
                    "{size}/{difficulty}/{wave}"
                );
                h = next_h;
                damage = next_damage;
                if wave % 4 == 0 {
                    assert_eq!(g.run.remaining, 1);
                    assert!(g.enemies[0].boss);
                } else {
                    // A database twin or matrix can immediately summon zero-
                    // budget children. They count in the real remaining-enemy
                    // HUD, but not in the authored population curve.
                    let n = (g.run.pending.len()
                        + g.enemies.iter().filter(|e| e.role != "child").count())
                        as u32;
                    assert_eq!(
                        g.run.remaining as usize,
                        g.run.pending.len() + g.enemies.len()
                    );
                    assert!(
                        n > count && n > previous[ordinal],
                        "{size}/{difficulty}/{wave}: {n} <= {count}/{}",
                        previous[ordinal]
                    );
                    previous[ordinal] = n;
                    count = n;
                    ordinal += 1;
                    assert!(g.run.budget > 0);
                }
            }
        }
        let eight = room("campus", Mode::Campaign, 8);
        let one = room("campus", Mode::Campaign, 1);
        assert!(eight.mob_hp(100.) > one.mob_hp(100.));
        assert!(eight.intensity() > one.intensity());
    }
}

#[test]
fn twin_central_gates_distribute_ordinary_spawns_to_both_critical_routes() {
    let mut g = room("twin", Mode::Campaign, 8);
    g.run.difficulty = 1;
    g.wave = 1;
    g.enemies.clear();
    g.plan_wave();
    for second in 6..=17 {
        g.tick = second * HZ;
        g.campaign_attacks();
    }
    let mut sides = [0, 0];
    for e in &g.enemies {
        assert!(
            g.map
                .esp
                .iter()
                .any(|[x, y]| (e.x - x).hypot(e.y - y) <= 125.)
        );
        let (goal, _) = g.flow.route([e.x, e.y]).unwrap();
        sides[goal] += 1;
    }
    assert!(sides.iter().all(|&n| n > 0));
    assert!(usize::abs_diff(sides[0], sides[1]) <= 1, "{sides:?}");
}

#[test]
fn marked_gate_camping_never_spawns_in_developer_rooms_or_loses_pending() {
    for map in ["campus", "complex", "twin"] {
        let mut g = room(map, Mode::Campaign, 8);
        g.run.difficulty = 1;
        let points = g.map.esp.clone();
        for (i, p) in g.players.values_mut().enumerate() {
            [p.x, p.y] = points[i % points.len()];
        }
        for wave in [1, 4, 8, 12, 16, 20, 24, 28, 32, 36] {
            g.wave = wave;
            g.enemies.clear();
            g.plan_wave();
            let delivered = g.enemies.len() + g.run.pending.len();
            assert_eq!(delivered, g.run.remaining as usize);
            assert!(!g.enemies.is_empty(), "{map}/{wave}");
            for e in &g.enemies {
                assert!(
                    points
                        .iter()
                        .any(|[x, y]| (e.x - x).hypot(e.y - y) <= if e.boss { 0.01 } else { 125. })
                );
                assert!(
                    g.objectives
                        .iter()
                        .all(|o| (e.x - o.x).hypot(e.y - o.y) >= o.r + e.r + 260.)
                );
                assert!(g.map.free(e.x, e.y, e.r));
            }
        }
    }
}

#[test]
fn offline_party_count_continuity_keeps_boss_rosters_and_rewards() {
    for size in [1, 2, 3, 4, 8] {
        let run = |all| {
            let mut g = Game::default();
            g.set_offline_campaign_seed(419).unwrap();
            g.set_offline_opening_party_count(true).unwrap();
            g.set_offline_party_count_all(all).unwrap();
            for id in 1..=size {
                g.join(id).unwrap();
            }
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
            for id in 1..=size {
                g.command(
                    id,
                    1,
                    Select {
                        class: CLASSES[id as usize - 1].into(),
                    },
                )
                .unwrap();
                g.command(id, 1, Ready { value: true }).unwrap();
            }
            g.command(1, 1, Start).unwrap();
            assert!(g.set_offline_party_count_all(false).is_err());
            g.wave = 5;
            g.enemies.clear();
            g.plan_wave();
            let count = g.run.remaining;
            assert_eq!(g.run.budget, 150);
            g.wave = 8;
            g.enemies.clear();
            g.plan_wave();
            assert_eq!(g.run.remaining, 1);
            assert_eq!(g.run.budget, 0);
            assert!(g.enemies[0].boss);
            (count, g.enemies[0].max_hp)
        };
        let (old, hp) = run(false);
        let (candidate, revised_hp) = run(true);
        assert_eq!(old, 140);
        assert_eq!(hp, revised_hp);
        assert_eq!(candidate < old, size < 8);
    }
}

#[test]
fn actual_spawned_reptiloid_hp_and_melee_damage_grow_across_live_campaign() {
    // Execute the real profile spawn and its contact attack, not only the
    // scaling helpers. Repeated same-profile observations isolate party/wave
    // scaling from the changing enemy composition.
    let index = campaign::roster()
        .iter()
        .position(|t| t.key == "reptiloid")
        .unwrap();
    let mut measurements = vec![];
    for difficulty in 0..=3 {
        let mut previous_party = vec![(0., 0.); 36];
        for size in 1..=8 {
            let mut g = room("campus", Mode::Campaign, size);
            g.run.difficulty = difficulty;
            let mut previous_wave = (0., 0.);
            for wave in 1..=36 {
                g.wave = wave;
                g.tick = 1;
                g.enemies.clear();
                let point = [1800., 2050.];
                assert!(g.map.free(point[0], point[1], 40.));
                for p in g.players.values_mut() {
                    p.spawn([2600., 1800.]);
                }
                g.players.get_mut(&1).unwrap().spawn(point);
                g.spawn_profile(index, point);
                let hp = g.enemies[0].hp;
                let before = g.players[&1].hp;
                g.act_mobs();
                let damage = before - g.players[&1].hp;
                assert!(damage > 0., "{difficulty}/{size}/{wave}");
                let old_party = previous_party[(wave - 1) as usize];
                assert!(
                    hp > previous_wave.0 && damage > previous_wave.1,
                    "wave {difficulty}/{size}/{wave}: {hp}/{damage} <= {:?}",
                    previous_wave
                );
                assert!(
                    hp > old_party.0 && damage > old_party.1,
                    "party {difficulty}/{size}/{wave}: {hp}/{damage} <= {:?}",
                    old_party
                );
                previous_wave = (hp, damage);
                previous_party[(wave - 1) as usize] = previous_wave;
                measurements.push(json!({"difficulty":difficulty,"players":size,"wave":wave,"spawned_hp":hp,"actual_melee_damage":damage}));
            }
        }
    }
    assert_eq!(measurements.len(), 1152);
    if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
        std::fs::write(
            std::path::Path::new(&dir).join("beta3-actual-scaling.json"),
            serde_json::to_string_pretty(&measurements).unwrap() + "\n",
        )
        .unwrap();
    }
}

#[test]
fn disconnect_does_not_elect_a_ballot_or_advance_a_shop_without_a_player() {
    let mut g = room("campus", Mode::Campaign, 1);
    g.wave = 3;
    g.enemies.clear();
    g.run.pending.clear();
    g.rewards();
    assert_eq!(g.phase, "shop");
    let ballot = g.run.ballot.clone();
    let offer = g.players[&1].offer.as_ref().unwrap().id;
    let (tick, left, vote_left) = (g.tick, g.run.left, g.run.vote_left);
    g.disconnect(1);
    for _ in 0..300 {
        g.step();
    }
    // The actual room simulation freezes when no player is online.
    assert_eq!(
        (g.tick, g.run.left, g.run.vote_left),
        (tick, left, vote_left)
    );
    assert_eq!(g.run.ballot, ballot);
    assert!(g.run.projects.is_empty());
    assert_eq!(g.players[&1].offer.as_ref().unwrap().id, offer);
    // Even a direct decision/transition call cannot treat zero players as
    // unanimous votes, confirmed shop, or fully selected rewards.
    g.decision_tick();
    g.advance_intermission();
    assert_eq!(g.phase, "shop");
    assert_eq!(g.run.ballot, ballot);
    assert!(g.run.projects.is_empty());
    g.players.get_mut(&1).unwrap().online = true;
    g.command(
        1,
        g.session,
        Vote {
            wave: 3,
            project: ballot[0],
        },
    )
    .unwrap();
    g.step();
    assert_eq!(g.run.projects.last(), Some(&ballot[0]));
    assert!(g.run.ballot.is_empty());
    assert_eq!(g.phase, "shop");
    g.command(1, g.session, Continue { wave: 3 }).unwrap();
    g.step();
    assert_eq!(g.phase, "countdown");
    assert_eq!(g.players[&1].offer.as_ref().unwrap().id, offer);
}
