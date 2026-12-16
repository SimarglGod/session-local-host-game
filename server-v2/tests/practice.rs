use session_server::{
    CLASSES,
    game::{Command::*, Game, HZ, contact},
};
fn team(n: usize) -> Game {
    let mut g = Game::default();
    for (i, class) in CLASSES.iter().take(n).enumerate() {
        let id = i as u32 + 1;
        g.join(id).unwrap();
        g.command(
            id,
            1,
            Select {
                class: class.to_string(),
            },
        )
        .unwrap();
        g.command(id, 1, Ready { value: true }).unwrap();
    }
    g
}
#[test]
fn roster() {
    let mut g = team(8);
    assert_eq!(g.join(9), Err("full"));
    assert_eq!(
        g.command(
            2,
            1,
            Select {
                class: "spammer".into()
            }
        ),
        Err("occupied")
    );
    assert_eq!(g.command(2, 1, Start), Err("host_only"));
    g.command(1, 1, Release).unwrap();
    assert!(g.command(1, 1, Ready { value: true }).is_err());
    assert!(g.command(1, 1, Start).is_err());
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
    assert!(g.command(1, 2, Restart { confirm: false }).is_err());
    assert!(g.command(2, 2, Lobby { confirm: true }).is_err());
    g.command(1, 2, Restart { confirm: true }).unwrap();
    assert_eq!(
        g.command(1, 2, Lobby { confirm: true }),
        Err("stale_session")
    );
    g.command(1, 3, Lobby { confirm: true }).unwrap();
    assert_eq!(g.phase, "lobby");
    assert!(g.players.values().all(|p| !p.ready));
}

fn input(seq: u32, dx: f32, dy: f32, fire: bool) -> session_server::game::Command {
    Input {
        seq,
        dx,
        dy,
        angle: 0.,
        cursor: 0.,
        action: None,
        fire,
        reload: false,
        interact: false,
        shift: false,
        secondary: false,
    }
}
#[test]
fn wall_and_sequence() {
    let mut g = team(1);
    g.command(1, 1, Start).unwrap();
    assert!(g.command(1, 2, input(1, 2., 0., false)).is_err());
    let p = &g.players[&1];
    let (x, y) = (p.x, p.y);
    g.command(1, 2, input(1, 1., 1., false)).unwrap();
    assert!(g.command(1, 2, input(1, 0., 0., false)).is_err());
    g.step();
    let p = &g.players[&1];
    assert!(((p.x - x).hypot(p.y - y) - 240. / HZ as f32).abs() < 0.001);
    for seq in 2..200 {
        g.command(1, 2, input(seq, 0., 1., false)).unwrap();
        g.step();
    }
    assert!(g.players[&1].y <= 62. * 40. - 16.);
    assert!(g.players[&1].y > 2460.);
}
#[test]
fn hazard_hits_only_once_and_only_while_active() {
    let mut g = team(1);
    g.command(1, 1, Start).unwrap();
    for _ in 0..80 {
        g.step()
    }
    assert_eq!(g.players[&1].hp, 100.);
    g.step();
    let hp = g.players[&1].hp;
    let impact = g.snapshot();
    assert_eq!(impact["events"][0]["kind"], "telegraph");
    assert_eq!(impact["events"][1]["kind"], "player_hit");
    assert_eq!(impact["events"][1]["actor"], impact["threats"][0]["id"]);
    assert_eq!(impact["events"][1]["target"], 1);
    assert!((hp - (100. - 2400. / 110.)).abs() < 0.001);
    for _ in 0..40 {
        g.step()
    }
    assert_eq!(hp, g.players[&1].hp);
    assert_eq!(g.snapshot()["threats"].as_array().unwrap().len(), 0);
    for _ in 0..900 {
        g.step()
    }
    assert_eq!(g.phase, "lost");
}
#[test]
fn shots_reload_and_reset() {
    let mut g = team(1);
    g.command(1, 1, Start).unwrap();
    for seq in 1..=313 {
        g.command(1, 2, input(seq, 0., 0., true)).unwrap();
        g.step()
    }
    assert_eq!(g.snapshot()["players"][0]["ammo"], 0);
    assert_eq!(g.snapshot()["players"][0]["reload"], 96);
    g.command(1, 2, input(314, 0., 0., false)).unwrap();
    for _ in 0..96 {
        g.step()
    }
    assert_eq!(g.snapshot()["players"][0]["ammo"], 40);
    g.command(1, 2, Restart { confirm: true }).unwrap();
    assert_eq!(g.tick, 0);
    assert_eq!(g.snapshot()["bullets"].as_array().unwrap().len(), 0);
}
#[test]
fn swept_contact() {
    assert_eq!(contact([0., 0.], [100., 0.], [50., 0.], 5.), Some(0.45));
    assert_eq!(contact([0., 0.], [0., 0.], [0., 0.], 1.), Some(0.));
    assert_eq!(contact([0., 0.], [100., 0.], [50., 6.], 5.), None);
}
#[test]
fn fixture_matches_live_game() {
    let mut g = team(1);
    let mut frames = vec![g.welcome(1)];
    g.command(1, 1, Start).unwrap();
    for _ in 1..=121 {
        g.step();
        if matches!(g.tick, 40 | 81 | 97 | 121) {
            frames.push(g.snapshot());
        }
    }
    let path = std::path::Path::new("../public/v2/replay.json");
    let content = serde_json::to_string_pretty(&frames).unwrap() + "\n";
    if std::env::var_os("WRITE_FIXTURE").is_some() {
        std::fs::write(path, &content).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(path).unwrap().replace("\r\n", "\n"),
        content
    );
}
