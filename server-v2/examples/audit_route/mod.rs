//! Offline controller only: walk to real objectives using the advertised map.
use serde_json::Value;
use std::collections::VecDeque;
const GRID: f32 = 20.;
const BODY: f32 = 16.;
const NONE: usize = usize::MAX;

pub struct DefenseRoute {
    width: usize,
    height: usize,
    bounds: [f32; 2],
    walls: Vec<[f32; 4]>,
    next: Vec<usize>,
}
impl DefenseRoute {
    pub fn new(map: &Value, goal: (f32, f32)) -> Self {
        let n = |k: &str| map[k].as_f64().unwrap() as f32;
        let bounds = [n("w"), n("h")];
        let cell = n("cell");
        let width = (bounds[0] / GRID).ceil() as usize + 1;
        let height = (bounds[1] / GRID).ceil() as usize + 1;
        let walls = map["rects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let a = |i: usize| r[i].as_f64().unwrap() as f32 * cell;
                [a(0), a(1), a(0) + a(2), a(1) + a(3)]
            })
            .collect();
        let mut route = Self {
            width,
            height,
            bounds,
            walls,
            next: vec![NONE; width * height],
        };
        let free: Vec<_> = (0..width * height)
            .map(|i| route.free(route.point(i)))
            .collect();
        let root = route.index(goal);
        let root = if free[root] {
            root
        } else {
            // A small enemy may stand closer to a wall than a player can.
            // Route to the nearest walkable point rather than through cover.
            (0..free.len())
                .filter(|&i| free[i])
                .min_by(|&a, &b| {
                    let distance = |i| {
                        let p = route.point(i);
                        (p.0 - goal.0).hypot(p.1 - goal.1)
                    };
                    distance(a).total_cmp(&distance(b))
                })
                .expect("map must contain a walkable grid point")
        };
        route.next[root] = root;
        let mut queue = VecDeque::from([root]);
        while let Some(at) = queue.pop_front() {
            let x = at % width;
            let y = at / width;
            for i in [
                (x > 0).then(|| at - 1),
                (x + 1 < width).then(|| at + 1),
                (y > 0).then(|| at - width),
                (y + 1 < height).then(|| at + width),
            ]
            .into_iter()
            .flatten()
            {
                if free[i] && route.next[i] == NONE && route.clear(route.point(at), route.point(i))
                {
                    route.next[i] = at;
                    queue.push_back(i);
                }
            }
        }
        route
    }
    fn index(&self, (x, y): (f32, f32)) -> usize {
        let x = (x / GRID).round().clamp(0., (self.width - 1) as f32) as usize;
        let y = (y / GRID).round().clamp(0., (self.height - 1) as f32) as usize;
        y * self.width + x
    }
    fn point(&self, i: usize) -> (f32, f32) {
        (
            (i % self.width) as f32 * GRID,
            (i / self.width) as f32 * GRID,
        )
    }
    fn free(&self, (x, y): (f32, f32)) -> bool {
        x >= BODY
            && y >= BODY
            && x <= self.bounds[0] - BODY
            && y <= self.bounds[1] - BODY
            && self.walls.iter().all(|&[a, b, c, d]| {
                (x - x.clamp(a, c)).powi(2) + (y - y.clamp(b, d)).powi(2) >= BODY * BODY
            })
    }
    pub fn clear(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let steps = (dx.hypot(dy) / 5.).ceil().max(1.) as u32;
        (1..=steps).all(|n| {
            let t = n as f32 / steps as f32;
            self.free((a.0 + t * dx, a.1 + t * dy))
        })
    }
    /// Offline controller: choose ordinary movement using only the public
    /// snapshot, declared map geometry and a short visible trajectory forecast.
    pub fn dodge_direction(
        &self,
        state: &Value,
        pos: (f32, f32),
        desired: (f32, f32),
        speed: f32,
    ) -> (f32, f32) {
        let n = |v: &Value, k: &str| v[k].as_f64().unwrap_or_default() as f32;
        let now = state["tick"].as_u64().unwrap() as u32;
        let distance = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        let point = |v: &Value| (n(v, "x"), n(v, "y"));
        let near = |key: &str, radius: f32| -> Vec<&Value> {
            state[key]
                .as_array()
                .unwrap()
                .iter()
                .filter(|v| distance(point(v), pos) <= radius + n(v, "r"))
                .collect()
        };
        let shots = near("bullets", 360.);
        let threats = near("threats", 360.);
        let enemies = near("enemies", 240.);
        let mut best = (f32::INFINITY, (0., 0.));
        for i in 0..=16 {
            let a = i as f32 * std::f32::consts::TAU / 16.;
            let dir = if i == 16 {
                (0., 0.)
            } else {
                (a.cos(), a.sin())
            };
            let mut end = pos;
            let mut cost = 0.;
            for dt in (4..=28).step_by(4) {
                let step = speed * 4. / 64.;
                let x = (end.0 + dir.0 * step, end.1);
                if self.clear(end, x) {
                    end = x;
                }
                let y = (end.0, end.1 + dir.1 * step);
                if self.clear(end, y) {
                    end = y;
                }
                let at = now + dt;
                for t in &threats {
                    let active = t["active"].as_u64().unwrap() as u32;
                    let fade = t["fade"].as_u64().unwrap() as u32;
                    let until = active.saturating_sub(at);
                    if at < fade && until <= 38 {
                        let space = distance(end, point(t)) - BODY - n(t, "r");
                        cost += (24. - space).max(0.) * if until == 0 { 14. } else { 0.35 };
                    }
                }
                for b in &shots {
                    if b["kind"] != "hostile" || at >= b["expires"].as_u64().unwrap() as u32 {
                        continue;
                    }
                    let seconds = dt as f32 / 64.;
                    let at = (
                        n(b, "x") + n(b, "vx") * seconds,
                        n(b, "y") + n(b, "vy") * seconds,
                    );
                    let space = distance(end, at) - BODY - n(b, "r");
                    cost += (18. - space).max(0.) * if space < 0. { 7. } else { 1. };
                }
                for enemy in &enemies {
                    if n(enemy, "hp") > 0. {
                        let space = distance(end, point(enemy)) - BODY - n(enemy, "r");
                        cost += (10. - space).max(0.) * 1.5;
                    }
                }
            }
            cost += distance(end, desired) * 0.25;
            if dir != (0., 0.) {
                cost += 1.;
            }
            if cost < best.0 {
                best = (cost, dir);
            }
        }
        best.1
    }

    pub fn waypoint(&self, pos: (f32, f32)) -> Option<(f32, f32)> {
        let cell = self.index(pos);
        let x = cell % self.width;
        let y = cell / self.width;
        // A body can legally lie just outside grid clearance after movement.
        // Rejoin a nearby reachable grid point along a checked segment.
        let mut best = None;
        for row in y.saturating_sub(2)..=(y + 2).min(self.height - 1) {
            for col in x.saturating_sub(2)..=(x + 2).min(self.width - 1) {
                let at = row * self.width + col;
                if self.next[at] == NONE {
                    continue;
                }
                let p = self.point(at);
                let distance = (p.0 - pos.0).hypot(p.1 - pos.1);
                if best.is_none_or(|(d, _)| distance < d) && self.clear(pos, p) {
                    best = Some((distance, at));
                }
            }
        }
        let (_, mut at) = best?;
        for _ in 0..5 {
            let to = self.next[at];
            if to == at || !self.clear(pos, self.point(to)) {
                break;
            }
            at = to;
        }
        Some(self.point(at))
    }
}

#[test]
fn actual_twin_wall_route_reaches_left_developer_from_stalled_position() {
    let game = session_server::game::Game::default();
    let welcome = game.welcome(1);
    let map = &welcome["maps"]["twin"];
    let goal = (640., 1620.);
    let route = DefenseRoute::new(map, goal);
    let mut pos = (1379., 903.);
    assert!(!route.clear(pos, goal));
    for _ in 0..600 {
        if (pos.0 - goal.0).hypot(pos.1 - goal.1) <= 180. {
            return;
        }
        let next = route.waypoint(pos).unwrap();
        assert!(route.clear(pos, next));
        let d = (next.0 - pos.0).hypot(next.1 - pos.1).max(1.);
        let t = (10. / d).min(1.);
        pos = (pos.0 + (next.0 - pos.0) * t, pos.1 + (next.1 - pos.1) * t);
        assert!(route.free(pos));
    }
    panic!("route did not reach developer: {pos:?}");
}

#[test]
fn actual_twin_cleanup_uses_passage_to_three_surviving_enemies() {
    let game = session_server::game::Game::default();
    let welcome = game.welcome(1);
    let map = &welcome["maps"]["twin"];
    let goal = (767., 1188.);
    let route = DefenseRoute::new(map, goal);
    let mut pos = (728., 1417.);
    assert!(!route.clear(pos, goal));
    for _ in 0..600 {
        if (pos.0 - goal.0).hypot(pos.1 - goal.1) <= 120. && route.clear(pos, goal) {
            return;
        }
        let next = route.waypoint(pos).unwrap();
        assert!(route.clear(pos, next));
        let d = (next.0 - pos.0).hypot(next.1 - pos.1).max(1.);
        let t = (10. / d).min(1.);
        pos = (pos.0 + (next.0 - pos.0) * t, pos.1 + (next.1 - pos.1) * t);
        assert!(route.free(pos));
    }
    panic!("cleanup route did not reach remaining enemies: {pos:?}");
}
