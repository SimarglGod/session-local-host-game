use super::*;
use std::f32::consts::{PI, TAU};
#[derive(Serialize)]
pub(super) struct Front {
    id: u32,
    owner: u32,
    origin: [f32; 2],
    angle: f32,
    d: f32,
    width: f32,
    #[serde(skip)]
    hits: Vec<u32>,
    #[serde(skip)]
    refunds: u32,
}
#[derive(Serialize)]
pub(super) struct Pull {
    x: f32,
    y: f32,
    r: f32,
    end: u32,
}

#[derive(Clone, Copy, Serialize)]
struct Disk {
    x: f32,
    y: f32,
    r: f32,
}
impl Disk {
    fn contains(self, x: f32, y: f32, extra: f32) -> bool {
        (self.x - x).hypot(self.y - y) <= self.r + extra
    }
}
// Integrate exposed boundary arcs using Green's theorem. Coordinates are translated
// to the first center to avoid cancellation with large world offsets.
fn area(parts: &[Disk]) -> f32 {
    if parts.is_empty() {
        return 0.;
    }
    if parts.len() == 1 {
        return PI * parts[0].r.powi(2);
    }
    let mut total = 0.;
    'outer: for (i, a) in parts.iter().enumerate() {
        let mut cuts = vec![];
        for (j, b) in parts.iter().enumerate() {
            if i == j {
                continue;
            }
            let d = (a.x - b.x).hypot(a.y - b.y);
            if d + a.r <= b.r && (a.r < b.r || j < i) {
                continue 'outer;
            }
            if d >= a.r + b.r || d + b.r <= a.r || d == 0. {
                continue;
            }
            let theta = (b.y - a.y).atan2(b.x - a.x);
            let half = ((a.r * a.r + d * d - b.r * b.r) / (2. * a.r * d))
                .clamp(-1., 1.)
                .acos();
            let start = (theta - half).rem_euclid(TAU);
            let end = start + 2. * half;
            cuts.push((start, end.min(TAU)));
            if end > TAU {
                cuts.push((0., end - TAU));
            }
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = 0.0_f32;
        for (lo, hi) in cuts.into_iter().chain([(TAU, TAU)]) {
            if lo > from {
                total += a.r
                    * (a.r * (lo - from)
                        + (a.x - parts[0].x) * (lo.sin() - from.sin())
                        + (a.y - parts[0].y) * (from.cos() - lo.cos()))
                    * 0.5;
            }
            from = from.max(hi);
        }
    }
    total.max(0.)
}
#[derive(Serialize)]
pub(super) struct Rift {
    parts: Vec<Disk>,
    size: f32,
    owner: u32,
}
impl Rift {
    fn insert(list: &mut Vec<Self>, disk: Disk, owner: u32) {
        let mut parts = vec![disk];
        list.retain(|other| {
            if other
                .parts
                .iter()
                .any(|b| b.contains(disk.x, disk.y, disk.r))
            {
                parts.extend_from_slice(&other.parts);
                false
            } else {
                true
            }
        });
        // Concentric duplicates have no influence on the union or its lifetime.
        let mut unique: Vec<Disk> = vec![];
        for p in parts {
            if let Some(q) = unique.iter_mut().find(|q| q.x == p.x && q.y == p.y) {
                q.r = q.r.max(p.r);
            } else {
                unique.push(p);
            }
        }
        let size = area(&unique) / (PI * 10000.);
        list.push(Self {
            parts: unique,
            size,
            owner,
        });
    }
    fn contains(&self, x: f32, y: f32, r: f32) -> bool {
        self.parts.iter().any(|d| d.contains(x, y, r))
    }
    fn decay(mut self, next: &mut Vec<Self>) {
        let goal = (1. + self.size) * 2f32.powf(-1. / (2. * HZ as f32)) - 1.;
        if goal < 0.00001 {
            return;
        }
        if self.parts.len() == 1 {
            self.parts[0].r = goal.sqrt() * 100.;
            self.size = goal;
            next.push(self);
            return;
        }
        // Erode component disks equally, solving for target union area. Rebuild
        // connected components afterwards, including splits at thin bridges.
        let mut lo = 0.;
        let mut hi = self.parts.iter().map(|d| d.r).fold(0., f32::max);
        let mut test = self.parts.clone();
        for _ in 0..18 {
            let mid = (lo + hi) * 0.5;
            for (d, src) in test.iter_mut().zip(&self.parts) {
                d.r = (src.r - mid).max(0.);
            }
            if area(&test) > goal * PI * 10000. {
                lo = mid
            } else {
                hi = mid
            }
        }
        for d in test.into_iter().filter(|d| d.r > 0.) {
            Self::insert(next, d, self.owner);
        }
    }
}
impl Game {
    pub(super) fn pusher(&mut self) {
        let now = self.tick;
        if let Some(p) = self
            .players
            .values_mut()
            .find(|p| p.class == Some(6) && p.hp > 0.)
        {
            let max = 4 + p.bonus("pusher.charges") as usize + p.project(13) as usize;
            p.refresh(now, max);
            if p.ready_alt(now, 12) {
                let [x, y] = p.cursor();
                self.field.pull = Some(Pull {
                    x,
                    y,
                    r: 220.,
                    end: now + 5 * HZ,
                });
            }
            if std::mem::take(&mut p.shift) && now >= p.shift_until {
                p.boost_until = now + 3 * HZ;
                p.shift_until = now + p.cd(6, true);
            }
            if (p.fire || p.control.press) && p.kit.stock > 0 && p.due(now, 1.8 * p.rate()) {
                p.spend(now, 3, max);
                self.next += 1;
                self.field.fronts.push(Front {
                    id: self.next,
                    owner: p.id,
                    origin: [p.x, p.y],
                    angle: p.angle,
                    d: 0.,
                    width: 58.,
                    hits: vec![],
                    refunds: 0,
                });
                if p.boost_until > now {
                    p.control.kick[0] -= p.angle.cos() * 7.;
                    p.control.kick[1] -= p.angle.sin() * 7.;
                }
            }
        }
        let f = &mut self.field;
        if f.pull.as_ref().is_some_and(|p| p.end <= now) {
            f.pull = None;
        }
        if let Some(p) = &f.pull {
            for e in self.enemies.iter_mut().filter(|e| e.hp > 0.) {
                let d = (p.x - e.x).hypot(p.y - e.y);
                if d <= p.r + e.r && d > 0. {
                    let t = (180. / HZ as f32 / d).min(1.);
                    let (x, y) = (e.x + (p.x - e.x) * t, e.y + (p.y - e.y) * t);
                    if self.map.free(x, y, e.r) {
                        e.x = x;
                        e.y = y;
                    }
                }
            }
            self.spatial.rebuild(&self.enemies);
        }
        f.resonance.retain(|_, v| v.1 > now);
        f.fronts.retain_mut(|w| {
            let (sin, cos) = w.angle.sin_cos();
            let previous = w.d;
            let p = self.players.get_mut(&w.owner).unwrap();
            let range = 430. * (1. + p.bonus("pusher.range"));
            w.d = (w.d + 540. / HZ as f32).min(range);
            w.width = (58. + w.d * 0.16) * (1. + p.bonus("pusher.width"));
            let x = w.origin[0] + cos * w.d;
            let y = w.origin[1] + sin * w.d;
            if !self.map.free(x, y, 2.) {
                return false;
            }
            for e in self.enemies.iter_mut().filter(|e| e.hp > 0.) {
                let dx = e.x - w.origin[0];
                let dy = e.y - w.origin[1];
                let along = dx * cos + dy * sin;
                let side = (dy * cos - dx * sin).abs();
                if along + e.r < previous
                    || along - e.r > w.d
                    || side > w.width + e.r
                    || w.hits.contains(&e.id)
                {
                    continue;
                }
                w.hits.push(e.id);
                e.impact(
                    now,
                    w.owner,
                    40. * (1.
                        + 0.1
                            * (w.hits.len() - 1).min(10) as f32
                            * p.level("pusher.boss.014") as f32),
                    &mut self.journal,
                );
                let stack = f.resonance.entry(e.id).or_default();
                stack.0 += 1;
                stack.1 = now + 12 * HZ;
                if stack.0 >= p.kit.threshold.unwrap() {
                    f.resonance.remove(&e.id);
                    if w.refunds < 8 && p.level("pusher.boss.001") > 0 {
                        w.refunds += 1;
                        p.shift_until = p.shift_until.saturating_sub(HZ / 4);
                    }
                    Rift::insert(
                        &mut f.rifts,
                        Disk {
                            x: e.x,
                            y: e.y,
                            r: 100.
                                * (1.
                                    + p.bonus("pusher.rift_area")
                                    + 0.2 * p.per_boss("pusher.boss.010"))
                                .sqrt(),
                        },
                        w.owner,
                    );
                    self.journal
                        .record(now, "rift", w.owner, e.id, [e.x, e.y], 100.);
                }
            }
            w.d < range
        });
        if now % HZ == 0
            && self
                .players
                .values()
                .any(|p| p.level("pusher.boss.005") > 0)
        {
            for field in std::mem::take(&mut f.rifts) {
                for mut disk in field.parts {
                    disk.r *= 1.1_f32.sqrt();
                    Rift::insert(&mut f.rifts, disk, field.owner);
                }
            }
        }
        for field in std::mem::take(&mut f.rifts) {
            let damage = (1.
                + self.players[&field.owner].bonus("pusher.rift_damage")
                + 0.2 * self.players[&field.owner].per_boss("pusher.boss.010"))
                * 30.
                * if field.size < 1. {
                    field.size
                } else {
                    1. + (field.size - 1.) * 0.1
                }
                / HZ as f32;
            for e in &mut self.enemies {
                if field.contains(e.x, e.y, e.r) {
                    e.impact(now, field.owner, damage, &mut self.journal);
                }
            }
            if field.size >= 64. {
                for p in self
                    .players
                    .values_mut()
                    .filter(|p| field.contains(p.x, p.y, R))
                {
                    p.hit(now, damage * 0.2);
                }
                for o in self
                    .objectives
                    .iter_mut()
                    .filter(|o| field.contains(o.x, o.y, o.r))
                {
                    o.damage(now, damage * 0.1);
                }
            }
            field.decay(&mut f.rifts);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_union_and_split() {
        let mut list = vec![];
        for x in [0., 0., 100.] {
            Rift::insert(&mut list, Disk { x, y: 0., r: 100. }, 1);
        }
        assert_eq!(list.len(), 1);
        assert!((list[0].size - (4. / 3. + 3f32.sqrt() / (2. * PI))).abs() < 0.0001);
        assert!(!list[0].contains(50., 96., 0.));
        for _ in 0..110 {
            for old in std::mem::take(&mut list) {
                old.decay(&mut list);
            }
        }
        assert_eq!(list.len(), 2);
    }
}
