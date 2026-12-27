use super::*;
mod finish;
use Command::*;

pub(super) fn room(map: &str, mode: Mode, n: usize) -> Game {
    let mut g = Game::default();
    g.join(1).unwrap();
    g.command(
        1,
        1,
        Configure {
            map: map.into(),
            mode,
        },
    )
    .unwrap();
    for (i, key) in CLASSES.iter().take(n).enumerate() {
        let id = i as u32 + 1;
        if id != 1 {
            g.join(id).unwrap()
        }
        g.command(
            id,
            1,
            Select {
                class: key.to_string(),
            },
        )
        .unwrap();
        g.command(id, 1, Ready { value: true }).unwrap();
    }
    g.command(1, 1, Start).unwrap();
    g
}

#[test]
fn offline_transfer_does_not_consume_money_or_transaction() {
    let mut g = room("campus", Mode::Campaign, 2);
    g.phase = "shop";
    g.players.get_mut(&1).unwrap().wallet = 150;
    g.players.get_mut(&2).unwrap().wallet = 20;
    let transfer = || Transfer {
        wave: 1,
        tx: 1,
        to: 2,
        amount: 80,
    };
    g.disconnect(2);
    assert_eq!(
        g.command(1, g.session, transfer()),
        Err("recipient_offline")
    );
    assert_eq!((g.players[&1].wallet, g.players[&2].wallet), (150, 20));
    assert_eq!(g.players[&1].last_tx, 0);
    g.players.get_mut(&2).unwrap().online = true;
    g.command(1, g.session, transfer()).unwrap();
    assert_eq!(g.command(1, g.session, transfer()), Err("invalid_tx"));
    assert_eq!((g.players[&1].wallet, g.players[&2].wallet), (70, 100));
}

#[test]
fn three_waves_and_repeatable_start() {
    for map in ["campus", "twin", "complex"] {
        let mut g = room(map, Mode::Drill, 8);
        let first = g.packet();
        for wave in 1..=3 {
            assert_eq!(g.wave, wave);
            assert_eq!(g.enemies.len(), 5 + 3 * wave as usize);
            g.step();
            assert!(g.enemies.iter().all(|e| g.map.free(e.x, e.y, e.r)));
            g.enemies.clear();
            g.step();
        }
        assert_eq!(g.phase, "won");
        g.command(1, 2, Restart { confirm: true }).unwrap();
        assert_eq!(g.session, 3);
        let mut expected: Value = serde_json::from_slice(&first).unwrap();
        expected["session"] = json!(3);
        assert_eq!(g.snapshot(), expected);
    }
}

#[test]
fn twin_enemies_reach_both_targets_and_stay() {
    let mut g = room("twin", Mode::Practice, 1);
    for tick in 1..=30 * HZ {
        g.tick = tick;
        g.advance_mobs();
    }
    assert!(g.objectives.iter().all(|o| o.hp < DEV_MAX));
    let hp = g.objectives[0].hp;
    for _ in 0..HZ {
        g.tick += 1;
        g.advance_mobs();
    }
    assert!(g.objectives[0].hp < hp);
    g.objectives[1].hp = 0.;
    g.step();
    assert_eq!(g.phase, "lost");
}

#[test]
fn complex_critical_only() {
    let mut g = room("complex", Mode::Practice, 1);
    assert_eq!(g.objectives.len(), 5);
    for o in g.objectives.iter_mut().filter(|o| !o.critical) {
        o.hp = 0.;
    }
    g.step();
    assert_eq!(g.phase, "practice");
    g.objectives[0].hp = 0.;
    g.step();
    assert_eq!(g.phase, "lost");
}

#[test]
fn interrupted_rescue_immunity_death_respawn() {
    let mut g = room("campus", Mode::Drill, 2);
    let p = &g.players[&1];
    let (x, y) = (p.x, p.y);
    let target = g.players.get_mut(&2).unwrap();
    target.x = x + 71.;
    target.y = y;
    target.hit(0, 1000.);
    g.players.get_mut(&1).unwrap().interact = true;
    g.rescue_step();
    assert_eq!(g.players[&2].rescue, 0);
    g.players.get_mut(&2).unwrap().x = x + 30.;
    for _ in 0..50 {
        g.tick += 1;
        g.rescue_step();
    }
    assert_eq!(g.players[&2].rescue, 50);
    g.players.get_mut(&1).unwrap().interact = false;
    g.rescue_step();
    assert_eq!(g.players[&2].rescue, 0);
    g.players.get_mut(&1).unwrap().interact = true;
    for _ in 1..combat::REVIVE {
        g.tick += 1;
        g.rescue_step();
    }
    assert_eq!(g.players[&2].hp, 0.);
    g.tick += 1;
    g.rescue_step();
    let target = g.players.get_mut(&2).unwrap();
    assert_eq!(target.hp, 40.);
    assert_eq!(target.hit(g.tick + 2 * HZ - 1, 1000.), 0.);
    g.tick += 2 * HZ;
    assert_eq!(target.hit(g.tick, 1000.), 40.);
    g.tick += 30 * HZ;
    g.rescue_step();
    assert!(g.players[&2].dead);
    g.finish_wave();
    assert_eq!(g.players[&2].hp, 100.);
    assert!(!g.players[&2].dead);
}

#[test]
fn pause_rejects_pending_input() {
    let mut g = room("campus", Mode::Practice, 1);
    g.players.get_mut(&1).unwrap().secondary = true;
    g.command(1, 2, Pause { value: true }).unwrap();
    let input = Input {
        seq: 1,
        dx: 1.,
        dy: 0.,
        angle: 0.,
        cursor: 0.,
        action: None,
        fire: true,
        reload: false,
        interact: false,
        shift: true,
        secondary: false,
    };
    assert_eq!(g.command(1, 2, input), Err("paused"));
    g.step();
    assert_eq!(g.tick, 0);
    g.command(1, 2, Pause { value: false }).unwrap();
    g.step();
    assert!(g.sweeps.is_empty() && g.bullets.is_empty());
    assert_eq!(g.tick, 1);
}

#[test]
fn sandbox_host_only_and_fresh_reset() {
    let mut g = room("campus", Mode::Sandbox, 2);
    let spawn = || Sandbox {
        action: "spawn".into(),
    };
    assert_eq!(g.command(2, 2, spawn()), Err("host_only"));
    g.command(1, 2, spawn()).unwrap();
    assert_eq!(g.enemies.len(), 6);
    g.enemies.clear();
    g.step();
    assert_eq!(g.phase, "practice");
    g.command(
        1,
        2,
        Sandbox {
            action: "reset".into(),
        },
    )
    .unwrap();
    assert_eq!(g.enemies.len(), 5);
    assert_eq!(g.session, 3);
    assert!(g.journal.events.is_empty());
}

#[test]
fn independent_charges_and_aura() {
    let mut g = room("campus", Mode::Sandbox, 3);
    for t in 1..=97 {
        g.tick = t;
        let p = g.players.get_mut(&2).unwrap();
        p.last_input = t;
        p.fire = true;
        g.abilities();
    }
    assert_eq!(g.players[&2].missiles, 0);
    assert_eq!(g.bullets.len(), 3);
    g.players.get_mut(&2).unwrap().fire = false;
    g.tick = 1 + 6 * HZ;
    g.abilities();
    assert_eq!(g.players[&2].missiles, 1);
    let p = g.players.get_mut(&3).unwrap();
    p.secondary = true;
    p.last_input = g.tick;
    g.abilities();
    assert_eq!(g.players[&3].aura, 540.);
    g.tick += 3 * HZ;
    g.abilities();
    assert_eq!(g.players[&3].aura, 180.);
    assert_eq!(g.players[&2].missiles, 3);
}

#[test]
fn sweep_removes_only_hostile_projectiles_in_front() {
    let mut g = room("campus", Mode::Sandbox, 1);
    g.tick = 1;
    let p = g.players.get_mut(&1).unwrap();
    p.secondary = true;
    for (id, kind, dx) in [
        (1, "hostile", 100.),
        (2, "hostile", -50.),
        (3, "bullet", 100.),
    ] {
        g.bullets.push(Bullet {
            flight: Default::default(),
            ignore: None,
            id,
            kind,
            x: p.x + dx,
            y: p.y,
            vx: 0.,
            vy: 0.,
            r: 3.,
            owner: 1,
            expires: 5,
        });
    }
    g.abilities();
    assert_eq!(g.bullets.iter().map(|b| b.id).collect::<Vec<_>>(), [2, 3]);
}

mod load;
mod specialists;

#[test]
fn module_power_service_and_permanent_loss() {
    let mut g = room("complex", Mode::Drill, 1);
    let service = g.objectives.iter().find(|o| o.kind == "service").unwrap();
    let p = g.players.get_mut(&1).unwrap();
    (p.x, p.y, p.hp) = (service.x, service.y, 50.);
    g.tick = 2 * HZ;
    g.auxiliary_effects();
    assert_eq!(g.players[&1].hp, 53.);
    assert_eq!(g.objectives[0].protection.shield, 3.);
    for _ in 0..30 {
        g.auxiliary_effects();
    }
    assert_eq!(g.objectives[0].protection.shield, 75.);
    for o in g.objectives.iter_mut().filter(|o| !o.critical) {
        o.damage(g.tick, 500.);
    }
    g.players.get_mut(&1).unwrap().hp = 50.;
    g.objectives[0].damage(g.tick, 75.);
    g.finish_wave();
    g.tick += 2 * HZ;
    g.auxiliary_effects();
    assert_eq!(g.players[&1].hp, 50.);
    assert_eq!(g.objectives[0].protection.shield, 0.);
    assert_eq!(g.phase, "practice");
}

#[test]
fn live_routes_from_all_gates() {
    for key in ["campus", "twin", "complex"] {
        let mut g = room(key, Mode::Sandbox, 1);
        g.enemies.clear();
        for gate in g.map.esp.clone() {
            g.spawn("ufo", gate).unwrap();
        }
        for _ in 0..180 * HZ {
            g.tick += 1;
            g.advance_mobs();
        }
        for e in &g.enemies {
            assert!(
                g.objectives
                    .iter()
                    .any(|o| o.critical && (o.x - e.x).hypot(o.y - e.y) <= o.r + e.r),
                "{key} gate {} stalled at {} {}",
                e.id,
                e.x,
                e.y
            );
        }
    }
}

#[test]
fn slow_reader_and_rollover_get_full_state() {
    let mut stream = stream::Stream::default();
    let mut g = room("campus", Mode::Practice, 1);
    let initial = stream.encode(&g);
    for _ in 0..2 {
        g.step();
    }
    let second = stream.encode(&g);
    for _ in 0..2 {
        g.step();
    }
    let third = stream.encode(&g);
    let packet =
        |f: &stream::Frame, last| serde_json::from_slice::<Value>(&f.select(last)).unwrap();
    assert_eq!(packet(&third, Some(second.id))["op"], "delta");
    assert_eq!(packet(&third, Some(initial.id))["op"], "full");
    assert_eq!(packet(&third, None)["op"], "full");
    g.command(1, 2, Restart { confirm: true }).unwrap();
    assert_eq!(packet(&stream.encode(&g), Some(third.id))["op"], "full");
}

mod progression;

mod paired;
mod playthrough;

#[test]
fn tactical_pings_are_bounded_authoritative_and_separate_from_chat() {
    let mut g = room("campus", Mode::Sandbox, 8);
    g.enemies.clear();
    let session = g.session;
    let [x, y] = g.map.esp[0];
    let mut stream = stream::Stream::default();
    g.step();
    let first = stream.encode(&g);
    let before = g.players[&1].hp;
    g.command(
        1,
        session,
        Talk {
            body: "держим вход".into(),
            help: false,
        },
    )
    .unwrap();
    for id in 1..=8 {
        g.command(
            id,
            session,
            Ping {
                point: [x + id as f32, y],
            },
        )
        .unwrap();
    }
    assert_eq!(g.pings.len(), 8);
    assert_eq!(g.messages.len(), 1);
    assert_eq!(g.players[&1].hp, before);
    assert_eq!(
        g.command(1, session, Ping { point: [x, y] }),
        Err("ping_cooldown")
    );
    assert_eq!(
        g.command(1, session, Ping { point: [-1., 0.] }),
        Err("invalid_ping")
    );
    assert_eq!(
        g.command(
            1,
            session,
            Ping {
                point: [f32::NAN, 0.]
            }
        ),
        Err("invalid_ping")
    );
    assert_eq!(
        g.command(1, session - 1, Ping { point: [x, y] }),
        Err("stale_session")
    );
    g.step();
    let frame = stream.encode(&g);
    let wire: Value = serde_json::from_slice(&frame.select(Some(first.id))).unwrap();
    assert_eq!(wire["pings"].as_object().unwrap().len(), 8);
    assert_eq!(wire["pings"]["3"]["point"], json!([x + 3., y]));
    let again = stream.encode(&g);
    let snapshot: Value = serde_json::from_slice(&again.select(None)).unwrap();
    assert_eq!(snapshot["pings"].as_object().unwrap().len(), 8);
    for _ in 0..HZ {
        g.step();
    }
    let replaced_at = g.tick;
    g.command(
        1,
        session,
        Ping {
            point: [x + 40., y + 30.],
        },
    )
    .unwrap();
    assert_eq!(g.pings.len(), 8);
    assert_eq!(g.pings[&1].until, replaced_at + 6 * HZ);
    for _ in 0..5 * HZ {
        g.step();
    }
    assert_eq!(g.pings.len(), 1);
    assert_eq!(g.pings[&1].point, [x + 40., y + 30.]);
    for _ in 0..HZ {
        g.step();
    }
    assert!(g.pings.is_empty());
    let wire = g.snapshot();
    assert_eq!(wire["pings"], json!({}));
    assert_eq!(g.messages[0]["body"], "держим вход");
    g.command(2, session, Ping { point: [x, y] }).unwrap();
    g.command(1, session, Lobby { confirm: true }).unwrap();
    assert!(g.pings.is_empty());
    assert_eq!(
        g.command(1, g.session, Ping { point: [x, y] }),
        Err("ping_unavailable")
    );
}

#[test]
fn tactical_ping_works_during_live_campaign_break_without_stopping_combat() {
    let mut g = room("campus", Mode::Campaign, 2);
    g.phase = "shop";
    g.run.left = 5 * HZ;
    g.enemies.clear();
    let [x, y] = g.map.esp[0];
    let session = g.session;
    let tick = g.tick;
    let wallets: Vec<_> = g.players.values().map(|p| p.wallet).collect();
    g.command(2, session, Ping { point: [x, y] }).unwrap();
    g.step();
    assert!(g.tick > tick);
    assert_eq!(g.pings[&2].point, [x, y]);
    assert_eq!(
        wallets,
        g.players.values().map(|p| p.wallet).collect::<Vec<_>>()
    );
    assert_eq!(g.phase, "shop");
}

#[test]
fn wave_briefing_matches_authored_live_roster_and_not_hidden_order() {
    let mut g = room("campus", Mode::Campaign, 5);
    let before = g.run.plan.clone().unwrap();
    assert_eq!(before.wave, 1);
    assert_eq!(before.planned, g.run.remaining);
    assert_eq!(before.roles.iter().sum::<u32>(), before.planned);
    assert!(!before.new_profiles.is_empty());
    assert!(before.bosses.is_empty());
    let mut seen = g
        .run
        .pending
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    for e in &g.enemies {
        if let Some(i) = campaign::roster().iter().position(|t| t.key == e.art) {
            seen.insert(i);
        }
    }
    assert!(before.new_profiles.iter().all(|i| seen.contains(i)));
    let full = g.snapshot();
    assert_eq!(full["wave_plan"]["planned"], before.planned);
    assert_eq!(full["reinforcements"], g.run.pending.len());
    assert!(full["wave_plan"].get("pending").is_none());
    let mut stream = stream::Stream::default();
    g.step();
    let first = stream.encode(&g);
    g.step();
    let next = stream.encode(&g);
    let _ = serde_json::from_slice::<Value>(&next.select(Some(first.id))).unwrap();
    assert_eq!(g.run.plan.as_ref(), Some(&before));
    g.wave = 4;
    g.enemies.clear();
    g.plan_wave();
    let boss = g.run.plan.as_ref().unwrap();
    assert_eq!(boss.bosses, vec![0]);
    assert_eq!(boss.planned, 1);
    assert_eq!(boss.roles, [0; 6]);
    assert!(boss.new_profiles.is_empty());
}
