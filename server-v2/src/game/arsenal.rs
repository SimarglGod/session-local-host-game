use super::*;
use specialists::Line;
use std::f32::consts::TAU;
#[derive(Serialize)]
pub(super) struct Drone {
    x: f32,
    y: f32,
    angle: f32,
}
fn nearest(enemies: &[Enemy], origin: [f32; 2], range: f32, skip: &[usize]) -> Option<usize> {
    enemies
        .iter()
        .enumerate()
        .filter(|(i, e)| e.hp > 0. && !skip.contains(i))
        .filter_map(|(i, e)| {
            let d = (e.x - origin[0]).hypot(e.y - origin[1]);
            (d <= range).then_some((i, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}
impl Game {
    pub(super) fn automation(&mut self) {
        let now = self.tick;
        self.field.drones.clear();
        let Some(p) = self
            .players
            .values_mut()
            .find(|p| p.class == Some(1) && p.hp > 0.)
        else {
            return;
        };
        if p.level("autocomplete.wave.014") + p.level("autocomplete.boss.015") > 0 {
            p.control.automatic += (1. + 0.25 * p.per_boss("autocomplete.boss.015") as f64)
                * (1. + 0.2 * p.level("autocomplete.wave.015") as f64)
                / (1.6 * HZ as f64);
            let launches = p.control.automatic.floor() as u32;
            p.control.automatic -= launches as f64;
            for _ in 0..launches {
                let Some(i) = nearest(&self.enemies, [p.x, p.y], 760., &[]) else {
                    break;
                };
                let e = &self.enemies[i];
                let aim = (e.y - p.y).atan2(e.x - p.x);
                let count = 1 + p.level("autocomplete.wave.017");
                for j in 0..count {
                    let a = aim + (j as f32 - (count - 1) as f32 * 0.5) * 0.14;
                    self.next += 1;
                    self.bullets.push(Bullet {
                        ignore: None,
                        id: self.next,
                        owner: p.id,
                        x: p.x,
                        y: p.y,
                        kind: "auto_missile",
                        r: 7.,
                        expires: now + (2.4 * HZ as f32).ceil() as u32,
                        vx: a.cos() * 430.,
                        vy: a.sin() * 430.,
                    });
                }
            }
        }
        if p.level("autocomplete.wave.019")
            + p.level("autocomplete.boss.002")
            + p.level("autocomplete.boss.003")
            == 0
        {
            return;
        }
        p.control.drone_clock += (1.
            + 0.05
                * (1 + p.level("autocomplete.wave.020")) as f64
                * p.level("autocomplete.boss.002") as f64)
            * 1.5
            * (1. + 0.15 * p.level("autocomplete.wave.022") as f64)
            / HZ as f64;
        let shots = p.control.drone_clock.floor() as u32;
        p.control.drone_clock -= shots as f64;
        let count = 2 + p.level("autocomplete.wave.020");
        for j in 0..count {
            let a = TAU * (j as f32 / count as f32 + now as f32 / (4. * HZ as f32));
            let (x, y) = (p.x + a.cos() * 78., p.y + a.sin() * 78.);
            let target = nearest(&self.enemies, [x, y], 620., &[]);
            let angle = target.map_or(a, |i| (self.enemies[i].y - y).atan2(self.enemies[i].x - x));
            self.field.drones.push(Drone { x, y, angle });
            if target.is_none() {
                continue;
            }
            if now % (HZ * 3 / 2) == 0 && p.level("autocomplete.boss.003") > 0 {
                self.next += 1;
                self.bullets.push(Bullet {
                    ignore: None,
                    id: self.next,
                    owner: p.id,
                    x,
                    y,
                    kind: "missile",
                    r: 7.,
                    expires: now + (2.4 * HZ as f32).ceil() as u32,
                    vx: angle.cos() * 430.,
                    vy: angle.sin() * 430.,
                });
            }
            let extra = p.level("autocomplete.wave.023");
            for _ in 0..shots {
                for k in 0..=extra {
                    let dir = angle + 0.07 * (k as f32 - extra as f32 * 0.5);
                    self.next += 1;
                    self.bullets.push(Bullet {
                        ignore: None,
                        id: self.next,
                        owner: p.id,
                        x,
                        y,
                        kind: "drone",
                        r: 3.,
                        expires: now + HZ,
                        vx: dir.cos() * 620.,
                        vy: dir.sin() * 620.,
                    });
                }
            }
        }
    }
}
impl Bullet {
    pub(super) fn homing(&self) -> bool {
        matches!(self.kind, "missile" | "auto_missile" | "barrage")
    }
    pub(super) fn strength(&self, p: &Player) -> f32 {
        match self.kind {
            "missile" => 120.,
            "barrage" => 120. * (1. + p.bonus("autocomplete.secondary_damage")),
            "auto_missile" => 48. * (1. + 0.25 * p.level("autocomplete.wave.016") as f32),
            "drone" => {
                13. * (1.
                    + 0.1
                        * (1 + p.level("autocomplete.wave.020")) as f32
                        * p.level("autocomplete.boss.002") as f32)
                    * (1. + 0.20 * p.level("autocomplete.wave.021") as f32)
            }
            "shard" => 5.,
            _ => 10.,
        }
    }
}

pub(super) struct Impacts<'a> {
    pub now: u32,
    pub enemies: &'a mut [Enemy],
    pub grid: &'a Spatial,
    pub log: &'a mut Journal,
    pub next: &'a mut u32,
    pub spawned: &'a mut Vec<Bullet>,
    pub lines: &'a mut Vec<Line>,
}
impl Impacts<'_> {
    pub fn hit(&mut self, b: &Bullet, p: &Player, i: usize) {
        let flight = ((2.4 * HZ as f32).ceil() - (b.expires.saturating_sub(self.now)) as f32)
            .max(0.)
            / HZ as f32;
        let damage = b.strength(p)
            * if b.homing() {
                1. + (0.25 * flight).min(1.) * p.level("autocomplete.boss.007") as f32
            } else {
                1.
            };
        let target = &mut self.enemies[i];
        let (x, y) = (target.x, target.y);
        let parent = target.id;
        target.impact(self.now, p.id, damage, self.log);
        // Only a primary bullet can create fragments. They are processed next tick.
        if b.kind == "bullet" {
            let mut count = 2 * p.level("spammer.wave.028");
            if p.level("spammer.wave.027") + p.level("spammer.boss.005") > 0 {
                let power = p.level("spammer.boss.005") as f32;
                let radius = 70. * (1. + power).sqrt();
                self.log
                    .record(self.now, "blast", b.id, target.id, [x, y], radius);
                for index in self.grid.nearby(x, y, radius) {
                    let e = &mut self.enemies[index];
                    if (e.x - x).hypot(e.y - y) <= radius + e.r {
                        e.impact(self.now, p.id, 6. * (1. + 0.25 * power), self.log);
                    }
                }
                count += 4 * p.level("spammer.wave.031");
            }
            for n in 0..count {
                let a = TAU * n as f32 / count as f32;
                *self.next += 1;
                self.spawned.push(Bullet {
                    ignore: Some(parent),
                    id: *self.next,
                    owner: p.id,
                    x,
                    y,
                    kind: "shard",
                    r: 2.,
                    expires: self.now + HZ / 2,
                    vx: a.cos() * 520.,
                    vy: a.sin() * 520.,
                });
            }
        }
        if (b.homing() && p.level("autocomplete.wave.053") > 0)
            || (b.kind == "drone" && p.level("autocomplete.wave.056") > 0)
        {
            let mut from = [x, y];
            let mut visited = vec![i];
            for _ in 0..3 {
                let Some(j) = nearest(self.enemies, from, 190., &visited) else {
                    break;
                };
                visited.push(j);
                let e = &mut self.enemies[j];
                e.impact(self.now, p.id, damage * 0.35, self.log);
                let to = [e.x, e.y];
                self.lines.push(Line {
                    width: 3.,
                    start: from,
                    end: to,
                    kind: "arc",
                    until: self.now + 9,
                });
                from = to;
            }
        }
    }
}
