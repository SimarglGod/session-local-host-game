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
