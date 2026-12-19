//! Emit full, newline separated server snapshots to stdout for comparing
//! two releases. Uses ordinary sandbox commands, without a wall clock.
use serde_json::json;
use session_server::game::{Command, Game, HZ};
use std::io::{BufWriter, Write};

fn main() {
    let mut out = BufWriter::new(std::io::stdout().lock());
    for map in ["campus", "complex", "twin"] {
        let mut g = Game::default();
        g.join(1).unwrap();
        let config =
            serde_json::from_value(json!({"op":"configure","map":map,"mode":"sandbox"})).unwrap();
        g.command(1, 1, config).unwrap();
        g.command(
            1,
            1,
            Command::Select {
                class: "pusher".into(),
            },
        )
        .unwrap();
        g.command(1, 1, Command::Ready { value: true }).unwrap();
        g.command(1, 1, Command::Start).unwrap();
        let grant = |g: &mut Game, source: &str, index: u32| {
            let talent = format!("pusher.{source}.{index:03}");
            g.command(1, g.session, Command::Grant { player: 1, talent })
                .unwrap();
        };
        for index in [
            1, 3, 4, 5, 6, 7, 8, 8, 8, 8, 8, 9, 10, 11, 12, 13, 14, 15, 26, 30, 31, 37,
        ] {
            grant(&mut g, "wave", index);
        }
        for index in [2, 4, 12] {
            grant(&mut g, "boss", index);
        }
        for t in 0..16 * HZ {
            assert_eq!(g.phase, "practice");
            if t % 32 == 0 {
                for action in ["spawn", "spawn", "heal"] {
                    g.command(
                        1,
                        g.session,
                        Command::Sandbox {
                            action: action.into(),
                        },
                    )
                    .unwrap();
                }
            }
            if t % 4 == 0 {
                let a = t as f32 * 0.023;
                g.command(
                    1,
                    g.session,
                    Command::Input {
                        seq: t + 1,
                        dx: a.cos(),
                        dy: a.sin(),
                        angle: (a * 0.7).sin() * 3.1,
                        cursor: 160.,
                        action: None,
                        fire: t < 8 * HZ,
                        reload: false,
                        interact: false,
                        shift: t == 0,
                        secondary: t == 0,
                    },
                )
                .unwrap();
            }
            g.step();
            out.write_all(&g.packet()).unwrap();
            out.write_all(b"\n").unwrap();
        }
    }
    out.flush().unwrap();
}
