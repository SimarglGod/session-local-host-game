//! Paired with bench/v2_kernels.py. Both consume identical positions and cached Campus paths.
use serde::Deserialize;
use session_server::game::contact;
use std::time::Instant;

#[derive(Deserialize)]
struct Scene {
    players: usize,
    hz: usize,
    ticks: usize,
    warm: usize,
    next: Vec<usize>,
    enemies: Vec<usize>,
    shots: Vec<[usize; 2]>,
}

fn main() {
    let mut scene: Scene = serde_json::from_reader(std::io::stdin()).unwrap();
    let mut grid = vec![Vec::<(usize, usize, usize)>::new(); 58 * 41];
    let mut events = vec![];
    let mut times = vec![];
    let mut digest = 0u64;
    let mut hits = 0;
    for step in 0..(scene.ticks + scene.warm) {
        let now = Instant::now();
        for cell in &mut grid {
            cell.clear();
        }
        for (i, c) in scene.enemies.iter_mut().enumerate() {
            if (step + i) % (scene.hz / 2) == 0 {
                *c = scene.next[*c];
            }
            let x = *c % 92 * 40 + 20;
            let y = *c / 92 * 40 + 20;
            grid[y / 64 * 58 + x / 64].push((i, x, y));
        }
        let dx = 760 * (step + 1) / scene.hz - 760 * step / scene.hz;
        events.clear();
        for (id, [x, y]) in scene.shots.iter_mut().enumerate() {
            if *x + dx >= 3630 {
                *x = 40;
            }
            let end = *x + dx;
            for cy in (*y - 19) / 64..=(*y + 19) / 64 {
                for cx in (*x - 19) / 64..=(end + 19) / 64 {
                    for &(target, a, b) in &grid[cy * 58 + cx] {
                        if contact(
                            [*x as f32, *y as f32],
                            [end as f32, *y as f32],
                            [a as f32, b as f32],
                            19.,
                        )
                        .is_some()
                        {
                            events.push((id % scene.players, id, target));
                        }
                    }
                }
            }
            *x = end;
        }
        let mut batch = 0u64;
        for &(owner, shot, target) in &events {
            batch = batch
                .wrapping_mul(31)
                .wrapping_add((owner * 100000000 + shot * 10000 + target) as u64);
        }
        std::hint::black_box(batch);
        if step >= scene.warm {
            digest = digest.wrapping_add(batch);
            hits += events.len();
            times.push(now.elapsed().as_nanos() as u64);
        }
    }
    println!(
        "{}",
        serde_json::json!({"times_ns":times,"hits":hits,"digest":digest})
    );
}
