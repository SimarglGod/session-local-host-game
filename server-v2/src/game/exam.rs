//! Final exam. Each group uses a different order of telegraphed zones and volleys.
//! Aim is sampled once per cast. No projectile tracks the player after launch.
use super::*;
use std::f32::consts::{PI, TAU};
pub(super) fn radial(kind: u32) -> bool {
    matches!(kind, 0 | 1 | 4 | 7 | 10 | 11 | 14 | 16 | 18 | 19)
}

pub(super) fn schedule(age: u32) -> Option<(u32, u32)> {
    let group = (age - 1) / (7 * HZ);
    let phase = (age - 1) % (7 * HZ);
    let count = 5 + group % 3;
    if phase % HZ != 0 || phase / HZ >= count {
        return None;
    }
    let slot = phase / HZ;
    Some(((group * 3 + slot * 7) % 20, group))
}
pub(super) fn motion(age: u32, dist: f32, speed: f32, aim: f32) -> [f32; 2] {
    let m = (age - 1) / (3 * HZ) % 8;
    let phase = ((age - 1) % (3 * HZ)) as f32 / (3 * HZ) as f32;
    let follow = ((dist - 210.) / 100.).clamp(-0.75, 1.);
    let (forward, side) = match m {
        0 => (follow, 0.),
        1 => (follow, 1.),
        2 => (
            if phase < 0.25 {
                -0.6
            } else if phase < 0.55 {
                2.8
            } else {
                0.
            },
            0.,
        ),
        3 => (follow * 0.5, 1.6 * (phase * TAU).sin()),
        4 => (-0.8, if phase < 0.5 { -0.8 } else { 0.8 }),
        5 => (0.6, -1.7 * phase),
        6 => (
            if phase < 0.6 { 0. } else { 1.4 },
            if phase < 0.35 { 1.6 } else { 0. },
        ),
        _ => ((phase * TAU).cos(), (phase * TAU * 2.).sin()),
    };
    let (s, c) = aim.sin_cos();
    [
        speed * (c * forward - s * side),
        speed * (s * forward + c * side),
    ]
}
pub(super) fn cast(
    kind: u32,
    group: u32,
    e: &Enemy,
    map: &Map,
    aim: f32,
    [x, y]: [f32; 2],
    warnings: &mut Vec<(f32, f32)>,
    bullets: &mut Vec<Bullet>,
    next: &mut u32,
    tick: u32,
) {
    let theta = group as f32 * 0.73;
    let (s, c) = aim.sin_cos();
    let mut shot = |a: f32, v: f32, offset: f32| {
        // When the target is inside the visible body, give a radial
        // volley a distinct origin per direction rather than overlapping
        // the player with every bullet at birth. Preserve the authored
        // range and timing for normal-distance and offset formations.
        let inside = (x - e.x).hypot(y - e.y) < e.r;
        let (x, y) = if inside && radial(kind) {
            let muzzle = map.distance([e.x, e.y], a, (e.r - 6.).clamp(0., 32.), 6.);
            (e.x + a.cos() * muzzle, e.y + a.sin() * muzzle)
        } else {
            (e.x - offset * s, e.y + offset * c)
        };
        *next += 1;
        bullets.push(Bullet {
            flight: Default::default(),
            ignore: None,
            id: *next,
            owner: e.id,
            kind: "hostile",
            r: 6.,
            x,
            y,
            vx: a.cos() * v,
            vy: a.sin() * v,
            expires: tick + 6 * HZ,
        });
    };
    match kind {
        0 => {
            for k in -4..=4 {
                shot(aim + k as f32 * 0.18, 235., 0.);
            }
        }
        1 => {
            for j in 0..12 {
                if j != group % 12 {
                    shot(theta + j as f32 * TAU / 12., 185., 0.);
                }
            }
        }
        2 => {
            for j in 1..=4 {
                let q = j as f32 / 4.;
                warnings.push((e.x + (x - e.x) * q, e.y + (y - e.y) * q));
            }
        }
        3 => {
            for j in -2..=2 {
                if j != 0 {
                    warnings.push((x - 155. * j as f32 * s, y + 155. * j as f32 * c));
                }
            }
        }
        4 => {
            for j in 0..8 {
                let a = j as f32 * PI / 4.;
                shot(a, 160., 0.);
                shot(a + PI / 8., 280., 0.);
            }
        }
        5 => {
            for j in -3..=3 {
                shot(aim, 240., j as f32 * 48.);
            }
        }
        6 => {
            for j in 0..6 {
                if j != group % 6 {
                    let a = theta + j as f32 * PI / 3.;
                    warnings.push((x + 180. * a.cos(), y + 180. * a.sin()));
                }
            }
        }
        7 => {
            for j in 0..9 {
                shot(theta + 0.48 * j as f32, 135. + j as f32 * 20., 0.);
            }
        }
        8 => {
            for k in [-1., 1.] {
                for j in 1..=5 {
                    shot(aim + k * 0.08 * j as f32, 255., -k * 60.);
                }
            }
        }
        9 => {
            for (a, b) in [(0., 0.), (1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
                warnings.push((x + a * 163., y + b * 163.));
            }
        }
        10 => {
            for j in 0..4 {
                for k in -1..=1 {
                    shot(aim + j as f32 * PI / 2. + 0.08 * k as f32, 220., 0.);
                }
            }
        }
        11 => {
            for j in -3..=3 {
                shot(aim + PI + j as f32 * 0.26, 210., 0.);
                shot(aim, 150. + j as f32 * 22., 0.);
            }
        }
        12 => {
            for k in 0..5 {
                let a = theta + k as f32 * TAU / 5.;
                let r = if k % 2 == 0 { 270. } else { 118. };
                warnings.push((x + r * a.cos(), y + r * a.sin()));
            }
        }
        13 => {
            for j in -2..=2 {
                let u = j as f32 * 133.;
                warnings.push((x + u, y + u * u / 330.));
            }
        }
        14 => {
            for j in 0..3 {
                for k in 0..6 {
                    shot(
                        theta + j as f32 * TAU / 3. + k as f32 * 0.09,
                        120. + k as f32 * 32.,
                        0.,
                    );
                }
            }
        }
        15 => {
            for j in -2..=2 {
                if j != 0 {
                    let r = 130. * j as f32;
                    warnings.push((x + r, y));
                    warnings.push((x, y + r));
                }
            }
        }
        16 => {
            for j in 0..10 {
                let a = aim + j as f32 * TAU / 10.;
                shot(a, if j % 2 == 0 { 300. } else { 110. }, 0.);
            }
        }
        17 => {
            for j in -2..=2 {
                let u = j as f32 * 152.;
                warnings.push((x + u, y + if j % 2 == 0 { 110. } else { -110. }));
            }
        }
        18 => {
            warnings.push((x, y));
            for j in [-1., 1.] {
                for k in 0..4 {
                    shot(aim + j * PI / 2., 110. + 45. * k as f32, 0.);
                }
            }
        }
        _ => {
            for j in 0..4 {
                let a = theta + j as f32 * PI / 2.;
                warnings.push((x + 210. * a.cos(), y + 210. * a.sin()));
                shot(a + PI / 4., 235., 0.);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coverage_and_spacing() {
        let mut kinds = std::collections::BTreeSet::new();
        for group in 0..20 {
            let mut count = 0;
            for age in 1..=7 * HZ {
                if let Some((id, g)) = schedule(group * 7 * HZ + age) {
                    assert_eq!(group, g);
                    kinds.insert(id);
                    count += 1;
                }
            }
            assert_eq!(count, 5 + group % 3);
        }
        assert_eq!(kinds.len(), 20);
        let mut moves = std::collections::BTreeSet::new();
        for group in 0..8 {
            moves.insert(
                [4, 80, 155]
                    .map(|dt| motion(group * 3 * HZ + dt, 350., 120., 0.7).map(f32::to_bits)),
            );
        }
        assert_eq!(moves.len(), 8);
    }
}
