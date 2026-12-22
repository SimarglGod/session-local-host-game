use super::Map;
use std::collections::{HashMap, VecDeque};

const GRID: f32 = 20.;
/// Cache a predecessor per walkable grid point. A field may have multiple goals.
pub(super) struct Flow {
    width: usize,
    parent: Vec<usize>,
    goal: Vec<usize>,
}
impl Flow {
    pub fn new(map: &Map, r: f32, goals: &[[f32; 2]]) -> Self {
        let width = (map.w / GRID) as usize;
        let size = width * (map.h / GRID) as usize;
        let mut field = Self {
            width,
            parent: vec![usize::MAX; size],
            goal: vec![usize::MAX; size],
        };
        let mut seen = vec![false; size];
        let mut queue = VecDeque::new();
        for (i, &point) in goals.iter().enumerate() {
            let index = field.index(point);
            let [x, y] = field.center(index);
            if !map.free(x, y, r) {
                continue;
            }
            field.parent[index] = index;
            field.goal[index] = i;
            seen[index] = true;
            queue.push_back(index);
        }
        while let Some(at) = queue.pop_front() {
            // All three original maps have a solid outer border.
            for next in [at - 1, at + 1, at - width, at + width] {
                if seen[next] {
                    continue;
                }
                seen[next] = true;
                let [x, y] = field.center(next);
                if map.free(x, y, r) {
                    field.parent[next] = at;
                    field.goal[next] = field.goal[at];
                    queue.push_back(next);
                }
            }
        }
        field
    }
    fn center(&self, at: usize) -> [f32; 2] {
        [
            (at % self.width) as f32 * GRID,
            (at / self.width) as f32 * GRID,
        ]
    }
    fn index(&self, [x, y]: [f32; 2]) -> usize {
        (y / GRID).round() as usize * self.width + (x / GRID).round() as usize
    }
    pub fn route(&self, point: [f32; 2]) -> Option<(usize, [f32; 2])> {
        let at = self.index(point);
        let next = *self.parent.get(at)?;
        (next != usize::MAX).then(|| (self.goal[at], self.center(next)))
    }

    /// Knockback can put a free body closer to the wall than the field's
    /// clearance. Steer back to a reachable cell before following its parent.
    pub fn rejoin(&self, [x, y]: [f32; 2]) -> Option<(usize, [f32; 2])> {
        let col = (x / GRID).round() as isize;
        let row = (y / GRID).round() as isize;
        let mut best = None;
        let mut distance = f32::INFINITY;
        for j in (row - 2).max(0)..=(row + 2).min((self.parent.len() / self.width) as isize - 1) {
            for i in (col - 2).max(0)..=(col + 2).min(self.width as isize - 1) {
                let at = j as usize * self.width + i as usize;
                if self.goal[at] == usize::MAX {
                    continue;
                }
                let [a, b] = self.center(at);
                let d = (x - a).powi(2) + (y - b).powi(2);
                if d < distance {
                    distance = d;
                    best = Some((self.goal[at], [a, b]));
                }
            }
        }
        best
    }
}

/// Bucket by enemy center. Query padding is the maximum live radius plus projectile radius.
pub(super) struct Spatial {
    bins: HashMap<(i32, i32), Vec<usize>>,
    dense: Vec<Vec<usize>>,
    used: Vec<usize>,
    radius: f32,
}
impl Default for Spatial {
    fn default() -> Self {
        // Do not change production until the same-executable audit is
        // evaluated. The candidate is selected only in the profiler.
        #[cfg(test)]
        let dense = std::env::var("PROFILE_DENSE_SPATIAL").as_deref() == Ok("1");
        #[cfg(not(test))]
        let dense = false;
        Self::new(dense)
    }
}
impl Spatial {
    const SIDE: usize = 128;

    fn new(dense: bool) -> Self {
        Self {
            bins: HashMap::new(),
            dense: if dense {
                vec![Vec::new(); Self::SIDE * Self::SIDE]
            } else {
                Vec::new()
            },
            used: Vec::new(),
            radius: 0.,
        }
    }

    #[inline]
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (!self.dense.is_empty() && (x as u32) < Self::SIDE as u32 && (y as u32) < Self::SIDE as u32)
            .then(|| y as usize * Self::SIDE + x as usize)
    }

    #[inline]
    fn bucket(&self, x: i32, y: i32) -> Option<&Vec<usize>> {
        if let Some(at) = self.index(x, y) {
            Some(&self.dense[at])
        } else {
            self.bins.get(&(x, y))
        }
    }

    pub fn rebuild(&mut self, enemies: &[super::Enemy]) {
        for v in self.bins.values_mut() {
            v.clear()
        }
        for at in self.used.drain(..) {
            self.dense[at].clear();
        }
        self.radius = 0.;
        for (i, e) in enemies.iter().enumerate().filter(|(_, e)| e.hp > 0.) {
            self.radius = self.radius.max(e.r);
            let (x, y) = ((e.x / 80.) as i32, (e.y / 80.) as i32);
            if let Some(at) = self.index(x, y) {
                if self.dense[at].is_empty() {
                    self.used.push(at);
                }
                self.dense[at].push(i);
            } else {
                self.bins.entry((x, y)).or_default().push(i);
            }
        }
    }
    pub fn nearby(&self, x: f32, y: f32, r: f32) -> impl Iterator<Item = usize> + '_ {
        let pad = r + self.radius;
        let xs = ((x - pad) / 80.) as i32..=((x + pad) / 80.) as i32;
        let ys = ((y - pad) / 80.) as i32..=((y + pad) / 80.) as i32;
        ys.flat_map(move |cy| {
            xs.clone()
                .flat_map(move |cx| self.bucket(cx, cy).into_iter().flatten().copied())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dense_spatial_matches_sparse_order_boundaries_and_rebuilds() {
        let mut g = super::super::tests::room("campus", super::super::Mode::Sandbox, 1);
        g.enemies.clear();
        g.map.rects.clear();
        for i in 0..500 {
            g.spawn("reptiloid", [1800., 2050.]).unwrap();
            let e = g.enemies.last_mut().unwrap();
            e.x = ((i * 197) % 12000) as f32 - 700.;
            e.y = ((i * 283) % 12000) as f32 - 700.;
            e.r = (i % 90 + 1) as f32;
            // Deliberately include coincident enemies in insertion order.
            if i % 11 == 0 {
                e.x = 79.9;
                e.y = 80.;
            }
        }
        let mut sparse = Spatial::new(false);
        let mut dense = Spatial::new(true);
        for round in 0..3 {
            sparse.rebuild(&g.enemies);
            dense.rebuild(&g.enemies);
            for i in 0..2000 {
                let x = ((i * 113) % 12400) as f32 - 900.;
                let y = ((i * 149) % 12400) as f32 - 900.;
                let r = (i % 760) as f32;
                assert_eq!(
                    sparse.nearby(x, y, r).collect::<Vec<_>>(),
                    dense.nearby(x, y, r).collect::<Vec<_>>(),
                    "round {round}: {x}/{y}/{r}"
                );
            }
            assert_eq!(
                sparse.nearby(80., 80., 80.).collect::<Vec<_>>(),
                dense.nearby(80., 80., 80.).collect::<Vec<_>>()
            );
            for (i, e) in g.enemies.iter_mut().enumerate() {
                e.x += 160.;
                e.y -= 80.;
                if i % (round + 2) == 0 {
                    e.hp = 0.;
                }
            }
        }
    }

    #[test]
    fn original_maps_are_connected() {
        for (key, m) in super::super::maps() {
            let goals: Vec<_> = m.devs.iter().map(|(_, x, y)| [*x, *y]).collect();
            for point in &m.spawns {
                assert!(m.free(point[0], point[1], 16.), "{key} spawn");
            }
            for r in [21., 48., 128., 160.] {
                let field = Flow::new(&m, r, &goals[..1]);
                for p in m.esp.iter().chain(&goals[1..]) {
                    assert!(field.route(*p).is_some(), "{key} r={r} {p:?}");
                }
            }
        }
    }
}
