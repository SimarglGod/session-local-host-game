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
#[derive(Default)]
pub(super) struct Spatial {
    bins: HashMap<(i32, i32), Vec<usize>>,
    radius: f32,
}
impl Spatial {
    pub fn rebuild(&mut self, enemies: &[super::Enemy]) {
        for v in self.bins.values_mut() {
            v.clear()
        }
        self.radius = 0.;
        for (i, e) in enemies.iter().enumerate().filter(|(_, e)| e.hp > 0.) {
            self.radius = self.radius.max(e.r);
            self.bins
                .entry(((e.x / 80.) as i32, (e.y / 80.) as i32))
                .or_default()
                .push(i);
        }
    }
    pub fn nearby(&self, x: f32, y: f32, r: f32) -> impl Iterator<Item = usize> + '_ {
        let pad = r + self.radius;
        self.bounds([x - pad, y - pad], [x + pad, y + pad])
    }
    // A target's radius pads two local axes. The world-axis envelope can
    // therefore grow by up to sqrt(2) times the radius after rotation.
    pub fn front_box(&self, min: [f32; 2], max: [f32; 2]) -> impl Iterator<Item = usize> + '_ {
        let pad = self.radius * 1.5 + 2.;
        self.bounds([min[0] - pad, min[1] - pad], [max[0] + pad, max[1] + pad])
    }
    fn bounds(&self, min: [f32; 2], max: [f32; 2]) -> impl Iterator<Item = usize> + '_ {
        let xs = (min[0] / 80.) as i32..=(max[0] / 80.) as i32;
        let ys = (min[1] / 80.) as i32..=(max[1] / 80.) as i32;
        ys.flat_map(move |cy| {
            xs.clone()
                .flat_map(move |cx| self.bins.get(&(cx, cy)).into_iter().flatten().copied())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
