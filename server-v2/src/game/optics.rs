//! Beam geometry and damage share the same clipped segments. Secondary paths
//! carry a finite generation, remaining path length and explicit source.
use super::*;
use rand::Rng;
use specialists::Line;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::f32::consts::{PI, TAU};

#[derive(Default)]
pub(super) struct Optics {
    pub shifts: Vec<u32>,
    pub boosts: Vec<u32>,
    pub repeat: u32,
    pub blocked: u32,
    pub memory: BTreeMap<u32, u32>,
    pub last: Option<[f32; 2]>,
    pub lingering: Vec<Residual>,
    pub reflected: Vec<Segment>,
    pub main: Option<Segment>,
    pub bursts: Vec<([f32; 2], u32)>,
    pub touching: BTreeSet<u32>,
}
impl Optics {
    pub(super) fn pending_charge_deadlines(&self, shift: bool) -> &[u32] {
        if shift { &self.shifts } else { &self.boosts }
    }
    pub(super) fn charge_hud(&self, now: u32, extra: u32, shift: bool) -> Option<([u32; 2], u32)> {
        if extra == 0 {
            return None;
        }
        let deadlines = if shift { &self.shifts } else { &self.boosts };
        let mut pending = 0;
        let mut next = u32::MAX;
        for due in deadlines.iter().copied().filter(|&due| due > now) {
            pending += 1;
            next = next.min(due);
        }
        let cap = extra + 1;
        let stock = cap.saturating_sub(pending);
        Some(([stock, cap], if pending > 0 { next } else { 0 }))
    }
}
#[derive(Clone, Copy)]
pub(super) struct Segment {
    start: [f32; 2],
    end: [f32; 2],
    width: f32,
    power: f32,
}
pub(super) struct Residual {
    line: Segment,
    end: u32,
    heat: bool,
}
#[derive(Clone, Copy)]
struct Ray {
    origin: [f32; 2],
    angle: f32,
    range: f32,
    power: f32,
    depth: u32,
    bounces: u32,
    split: bool,
    ignore: u32,
    secondary: bool,
}
// Keep exact floating point inputs. Different range, penetration origin,
// remaining bounces or secondary status can change subsequent outcomes.
#[derive(PartialEq, Eq, Hash)]
struct RayKey {
    path: [u32; 5],
    depth: u32,
    bounces: u32,
    ignore: u32,
    split: bool,
    secondary: bool,
}
impl From<Ray> for RayKey {
    fn from(ray: Ray) -> Self {
        Self {
            path: [
                ray.origin[0],
                ray.origin[1],
                ray.angle,
                ray.range,
                ray.power,
            ]
            .map(f32::to_bits),
            depth: ray.depth,
            bounces: ray.bounces,
            ignore: ray.ignore,
            split: ray.split,
            secondary: ray.secondary,
        }
    }
}

// One breadth-first level at a time, retaining first encounter order.
// Only merge during steady exposure. Damage and ignition can kill a target
// between two coincident rays and therefore must keep individual attacks.
struct Rays {
    current: VecDeque<(Ray, u64)>,
    next: VecDeque<(Ray, u64)>,
    indices: HashMap<RayKey, usize>,
    merge: bool,
    count: u64,
}
impl Rays {
    fn new(merge: bool) -> Self {
        Self {
            current: VecDeque::new(),
            next: VecDeque::new(),
            indices: HashMap::new(),
            merge,
            count: 1,
        }
    }
    fn push_back(&mut self, ray: Ray) {
        if self.merge && ray.depth > 0 {
            use std::collections::hash_map::Entry;
            match self.indices.entry(ray.into()) {
                Entry::Occupied(i) => {
                    self.next[*i.get()].1 += self.count;
                    return;
                }
                Entry::Vacant(i) => {
                    i.insert(self.next.len());
                }
            }
        }
        self.next.push_back((ray, self.count));
    }
    fn pop_front(&mut self) -> Option<Ray> {
        if self.current.is_empty() {
            std::mem::swap(&mut self.current, &mut self.next);
            self.indices.clear();
        }
        let (ray, count) = self.current.pop_front()?;
        self.count = count;
        Some(ray)
    }
}
impl Map {
    // Match Map::distance's 4-unit samples, including the final partial step.
    // The widened slabs only discard empty stretches. A corner is tested with
    // the same circle/rectangle predicate as Map::free, never a square hitbox.
    pub(super) fn beam_length(&self, origin: [f32; 2], angle: f32, range: f32, r: f32) -> f32 {
        if range <= 4. {
            return self.distance(origin, angle, range, r);
        }
        let [x, y] = origin;
        let (dy, dx) = angle.sin_cos();
        let boundary = |d: f32| {
            let (px, py) = (x + dx * d, y + dy * d);
            px >= r && px <= self.w - r && py >= r && py <= self.h - r
        };
        if !boundary(4.) {
            return 0.;
        }
        let mut length = range;
        if !boundary(range) {
            let mut hi = (range.min(2. * (self.w + self.h)) / 4.).ceil() as u32;
            let mut lo = 1;
            while hi > lo + 1 {
                let mid = (hi + lo) / 2;
                if boundary(mid as f32 * 4.) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            length = lo as f32 * 4.;
        }
        let pad = r + 0.125;
        let ix = dx.recip();
        let iy = dy.recip();
        for &[a, b, w, h] in &self.rects {
            let (x0, y0, x1, y1) = (
                a * self.cell,
                b * self.cell,
                (a + w) * self.cell,
                (b + h) * self.cell,
            );
            let mut enter = 0f32;
            let mut exit = length;
            if dx == 0. {
                if x < x0 - pad || x > x1 + pad {
                    continue;
                }
            } else {
                let (u, v) = ((x0 - pad - x) * ix, (x1 + pad - x) * ix);
                enter = enter.max(u.min(v));
                exit = exit.min(u.max(v));
                if exit < enter {
                    continue;
                }
            }
            if dy == 0. {
                if y < y0 - pad || y > y1 + pad {
                    continue;
                }
            } else {
                let (u, v) = ((y0 - pad - y) * iy, (y1 + pad - y) * iy);
                enter = enter.max(u.min(v));
                exit = exit.min(u.max(v));
                if exit < enter {
                    continue;
                }
            }
            let mut d = ((enter * 0.25).floor() - 1.).max(0.) * 4.;
            while d < length && d <= exit {
                let next = (d + 4.).min(length);
                let (px, py) = (x + dx * next, y + dy * next);
                let (cx, cy) = (px - px.clamp(x0, x1), py - py.clamp(y0, y1));
                if cx * cx + cy * cy < r * r {
                    if d == 0. {
                        return 0.;
                    }
                    length = d;
                    break;
                }
                d = next;
            }
        }
        length
    }
}

impl Player {
    pub(super) fn capacity(&self) -> f32 {
        if self.legend(1) > 0 {
            return f32::INFINITY;
        }
        (1. + 0.25 * self.skill(35) as f32 + 0.01 * (self.optics.blocked / 20) as f32)
            * (1. + 2. * self.skill(65) as f32)
    }
    pub(super) fn compile_controls(&mut self, now: u32) {
        let duration = self.duration(1.5, "compiler.secondary_duration");
        let start = self.ready_alt(now, 12);
        if start || self.optics.repeat == now {
            self.kit.active = now + duration;
            self.shot = now;
            if start {
                self.optics.boosts.retain(|&t| t > now);
                self.optics.boosts.push(now + self.ability_ticks(false));
                self.secondary_until = if self.optics.boosts.len() > self.skill(48) as usize {
                    self.optics.boosts[0]
                } else {
                    now + 1
                };
                if self.skill(49) > 0 {
                    self.optics.repeat = now + duration;
                }
                if self.skill(51) > 0 {
                    let cap = self.capacity();
                    // v2.1 balance decisions (spec 05): with an infinite cap,
                    // refill adds one base unit, never an infinite value.
                    self.kit.power = if cap.is_finite() {
                        cap
                    } else {
                        self.kit.power + 1.
                    };
                }
            }
        }
        if std::mem::take(&mut self.shift) && now >= self.shift_until {
            self.boost_until = now + (4 + self.skill(52)) * HZ;
            self.replenish(Source::Shift, 30. * self.skill(54) as f32 * self.shield());
            self.optics.shifts.retain(|&t| t > now);
            self.optics.shifts.push(now + self.ability_ticks(true));
            self.shift_until = if self.optics.shifts.len() > self.skill(56) as usize {
                self.optics.shifts[0]
            } else {
                now + 1
            };
        }
    }
    pub(super) fn preparation(&self) -> u32 {
        if self.skill(38) > 0 {
            0
        } else {
            (0.45 * HZ as f32 / (1. + 0.30 * self.skill(37) as f32)).ceil() as u32 + 1
        }
    }
    fn energy(&mut self, firing: bool, alt: bool) -> bool {
        let prep = self.preparation();
        let charge = (1.
            + self.bonus("compiler.energy_haste")
            + 0.25 * (self.legend(1) * self.skill(35)) as f32
            + 0.3 * (self.skill(38) * self.skill(37)) as f32)
            * (1. - 0.5 * self.skill(65) as f32)
            / (2 * HZ) as f32;
        if !firing {
            if self.control.channel > 0 && self.legend(5) == 0 {
                self.kit.power *= (0.25 * self.skill(36) as f32).min(1.);
            }
            self.control.channel = 0;
            if self.skill(40) > 0 && self.dir != [0., 0.] {
                self.kit.power = (self.kit.power + charge).min(self.capacity());
            }
            return false;
        }
        if alt {
            return true;
        }
        if self.control.channel == 0 {
            self.kit.power = self.kit.power.max(0.5 * self.skill(39) as f32);
        }
        self.control.channel += 1;
        if self.control.channel > prep {
            self.kit.power = (self.kit.power + charge).min(self.capacity());
        }
        self.control.channel >= prep
    }
}
impl Game {
    pub(super) fn compiler(&mut self) {
        let now = self.tick;
        let Some(p) = self.players.values_mut().find(|p| p.class == Some(4)) else {
            return;
        };
        let f = &mut self.field;
        let alt = now < p.kit.active;
        let firing = p.hp > 0. && p.online && (p.fire || alt);
        let ready = p.energy(firing, alt);
        let on_shift = p.boost_until > now;
        let optical = !alt || p.skill(50) > 0;
        // The original Full Compilation uses a 58 px beam; ordinary
        // rays remain 16 px. The real collision width and wall clipping
        // use the same value as the rendered overdrive.
        let width = (if alt { 58. } else { 16. })
            * (1. + p.bonus("compiler.width"))
            * (1. - 0.3 * p.skill(59) as f32)
            * (1. + p.skill(60) as f32)
            * (1. + 0.5 * p.skill(63) as f32)
            * if alt {
                1. + 0.3 * p.skill(45) as f32
            } else {
                1.
            };
        // The prototype gave Full Compilation its own 1700 px reach.
        // This is NOT pierce: walls and the first body still stop it
        // unless the player's actual piercing talent says otherwise.
        let range = (if alt { 1700. } else { 760. })
            * (1. + p.bonus("compiler.range"))
            * (1. + p.skill(61) as f32);
        let power = if alt {
            50. * (1. + p.bonus("compiler.secondary_damage")) * (1. + 2. * p.skill(67) as f32)
        } else {
            10. * (1. + p.kit.power) * p.rate()
        } * (1. + 0.2 * p.per_boss("compiler.boss.015"))
            * (1. + 0.75 * p.skill(59) as f32)
            * (1. - 0.2 * p.skill(60) as f32)
            * (1. - 0.05 * p.skill(62) as f32)
            * (1. + 1.5 * p.skill(63) as f32)
            * (1. - 0.2 * p.skill(66) as f32)
            * if on_shift {
                1. + 0.3 * p.skill(55) as f32
            } else {
                1.
            }
            * if p.dir == [0., 0.] {
                1. + p.legend(12) as f32
            } else {
                1.
            };
        let root = Ray {
            origin: [p.x, p.y],
            angle: p.angle,
            range,
            power,
            depth: 0,
            bounces: 0,
            split: false,
            ignore: 0,
            secondary: false,
        };
        let tick = now >= p.shot;
        let heat_step =
            20. * (1. + 0.2 * p.skill(22) as f32) * (1. + 2. * p.skill(66) as f32) / HZ as f32;
        let ignition =
            !alt && p.skill(27) > 0 && f.heat.values().any(|&h| h < 100. && h + heat_step >= 100.);
        let mut queue = Rays::new(!tick && !ignition);
        let mut drawn = HashSet::new();
        let mut focus = BTreeSet::new();
        let mut affected = BTreeSet::new();
        let mut contacts = BTreeSet::new();
        let mut splash = vec![];
        // A bullet gets a single roll on entering the beam union. Once seen
        // it cannot trigger again on this tick, even when it survives.
        let mut candidates = vec![];
        let mut intercepted = HashSet::new();
        if p.skill(41) + p.legend(13) > 0 {
            candidates.extend(self.bullets.iter().filter(|b| b.kind == "hostile"));
        }
        let heat_enabled = p.skill(21) + p.legend(3) + p.legend(9) + p.skill(34) > 0;
        let hot_armor = (0.4 * (1. + 0.2 * p.skill(24) as f32)).min(1.);
        if firing {
            queue.push_back(root);
            if ready && alt {
                for j in 0..p.skill(46) {
                    queue.push_back(Ray {
                        angle: p.angle
                            + 0.18 * (1 + j / 2) as f32 * if j % 2 == 0 { 1. } else { -1. },
                        ..root
                    });
                }
            }
            if ready && optical {
                let n = (p.skill(15) + 3 * p.skill(16) + 5 * p.skill(64))
                    * if on_shift { 1 + p.skill(58) } else { 1 };
                for j in 0..n {
                    let offset = 24. * (1 + j / 2) as f32 * if j % 2 == 0 { 1. } else { -1. };
                    let origin = [p.x - offset * p.angle.sin(), p.y + offset * p.angle.cos()];
                    if self.map.free(origin[0], origin[1], 1.) {
                        queue.push_back(Ray {
                            origin,
                            angle: p.angle - offset.atan2(p.control.cursor.max(1.)),
                            power: 0.6
                                * power
                                * (1. + 0.2 * p.skill(17) as f32)
                                * (1. - 0.35 * p.skill(64) as f32),
                            ..root
                        });
                    }
                }
                for (id, count) in [(18, 1), (19, 2), (20, 4)] {
                    if p.skill(id) > 0 {
                        for i in 0..count {
                            queue.push_back(Ray {
                                angle: p.angle + (1 + 2 * i) as f32 * PI / count as f32,
                                ..root
                            });
                        }
                    }
                }
            }
            p.optics.reflected.clear();
        } else {
            if let Some(line) = p.optics.main.take()
                && p.skill(33) > 0
            {
                p.optics.lingering.push(Residual {
                    line,
                    end: now + 2 * HZ,
                    heat: false,
                });
            }
            if p.legend(14) > 0 {
                for line in std::mem::take(&mut p.optics.reflected) {
                    p.optics.lingering.push(Residual {
                        line,
                        end: now + HZ,
                        heat: false,
                    });
                }
            }
            p.optics.last = None;
        }
        p.optics.bursts.retain(|&(_, end)| now < end);
        for &(origin, _) in &p.optics.bursts {
            for j in 0..3 {
                queue.push_back(Ray {
                    origin,
                    angle: TAU * j as f32 / 3.,
                    secondary: true,
                    ..root
                });
            }
        }
        let mut first = true;
        while let Some(ray) = queue.pop_front() {
            let active = ready || ray.secondary;
            let [x, y] = ray.origin;
            let (dy, dx) = ray.angle.sin_cos();
            let length = self
                .map
                .beam_length(ray.origin, ray.angle, ray.range, width / 2.);
            if length <= 0. {
                continue;
            }
            let mut end = [x + length * dx, y + length * dy];
            let prism = optical && p.skill(9) + p.legend(6) > 0 && ray.depth < 1 + 2 * p.legend(6);
            let needs_hits = p.skill(1) == 0 || active && (prism || tick || !alt && heat_enabled);
            let mut hits: Vec<_> = if needs_hits {
                self.enemies
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.hp > 0. && e.id != ray.ignore)
                    .filter_map(|(i, e)| {
                        contact(ray.origin, end, [e.x, e.y], e.r + width / 2.).map(|t| (t, i))
                    })
                    .collect()
            } else {
                vec![]
            };
            hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let stop = p.skill(1) == 0 && !hits.is_empty();
            if stop {
                hits.truncate(1);
                let t = hits[0].0;
                end = [x + length * t * dx, y + length * t * dy];
            }
            let line = Segment {
                start: ray.origin,
                end,
                width,
                power: ray.power,
            };
            let kind = if !active {
                "aim"
            } else if alt {
                "overdrive"
            } else {
                "beam"
            };
            // Geometry is immutable during this step. Emit the first copy
            // only, without skipping any individual damage calculations.
            if ray.depth == 0
                || drawn.insert((kind, ray.origin.map(f32::to_bits), end.map(f32::to_bits)))
            {
                f.lines.push(Line {
                    source: None,
                    wall_partner: None,
                    start: ray.origin,
                    end,
                    width,
                    kind,
                    until: now + 1,
                });
            }
            if !active {
                continue;
            }
            if first && !ray.secondary {
                p.optics.main = Some(line);
                first = false;
                let moved = p
                    .optics
                    .last
                    .is_none_or(|a| (a[0] - x).hypot(a[1] - y) >= 32.);
                if moved {
                    p.optics.last = Some([x, y]);
                    if p.skill(29) > 0 {
                        p.optics.lingering.push(Residual {
                            line: Segment {
                                power: 0.25 * power * (1. + 0.25 * p.skill(30) as f32),
                                width: width * (1. + 0.25 * p.skill(31) as f32),
                                ..line
                            },
                            end: now + (2 + p.skill(32)) * HZ,
                            heat: p.skill(34) > 0,
                        });
                    }
                    if p.legend(10) > 0 && p.dir != [0., 0.] {
                        p.optics.lingering.push(Residual {
                            line: Segment {
                                power: 0.3 * power,
                                ..line
                            },
                            end: now + 2 * HZ,
                            heat: false,
                        });
                    }
                }
            }
            if ray.bounces > 0 && p.legend(14) > 0 {
                p.optics.reflected.push(Segment {
                    power: line.power * queue.count as f32,
                    ..line
                });
            }
            for (index, (_, i)) in hits.into_iter().enumerate() {
                let e = &mut self.enemies[i];
                if prism && (index == 0 || p.skill(14) > 0) {
                    let n = 2 + p.skill(10) + 2 * p.skill(11);
                    for j in 0..n + p.skill(13) {
                        let a = if j == n {
                            PI
                        } else {
                            0.4 * (1 + j / 2) as f32 * if j % 2 == 0 { 1. } else { -1. }
                        };
                        queue.push_back(Ray {
                            origin: [e.x, e.y],
                            ignore: e.id,
                            depth: ray.depth + 1,
                            angle: ray.angle + a,
                            power: ray.power * 0.2 * (1. + 0.2 * p.skill(12) as f32),
                            ..ray
                        });
                    }
                }
                if !alt && heat_enabled && focus.insert(e.id) {
                    let h = f.heat.entry(e.id).or_default();
                    let old = *h;
                    *h += heat_step;
                    if p.legend(3) == 0 {
                        *h = h.min(100.);
                    }
                    if *h >= 100. {
                        e.condition.heat_armor = hot_armor;
                        if p.legend(9) > 0 {
                            p.optics.memory.insert(e.id, now + 5 * HZ);
                        }
                        if p.skill(26) > 0 {
                            splash.push([e.x, e.y]);
                        }
                        if old < 100. && p.skill(27) > 0 {
                            e.impact(now, p.id, 80., &mut self.journal);
                        }
                    }
                }
                if tick {
                    let heat = f.heat.get(&e.id).copied().unwrap_or_default();
                    let hot = heat >= 100.;
                    e.condition.heat_armor = if hot { hot_armor } else { 0. };
                    let pen = p.legend(4) as f32;
                    let mut damage = ray.power
                        * (1. + 0.25 * (heat / 100.).floor())
                        * if hot { 1. + p.skill(28) as f32 } else { 1. };
                    let bonus =
                        p.legend(4) as f32 + if hot { 0.5 * p.skill(25) as f32 } else { 0. };

                    if p.legend(2) > 0 && affected.insert(e.id) {
                        damage += 0.005 * e.max_hp / 8.;
                    }
                    e.armored_hit(
                        now,
                        p.id,
                        damage,
                        pen,
                        (bonus, "beam", p.id),
                        &mut self.journal,
                    );
                    if e.hp == 0. && p.legend(8) > 0 && !ray.secondary {
                        p.optics.bursts.push(([e.x, e.y], now + HZ));
                    }
                }
            }
            if !candidates.is_empty() {
                candidates.retain(|b| {
                    if contact(ray.origin, end, [b.x, b.y], width / 2. + b.r).is_none() {
                        return true;
                    }
                    contacts.insert(b.id);
                    if p.optics.touching.contains(&b.id)
                        || self.rng.random_range(0..100) >= 25 + 10 * p.skill(42)
                    {
                        return false;
                    }
                    intercepted.insert(b.id);
                    if p.legend(13) > 0 {
                        p.optics.blocked += 1;
                    }
                    if p.skill(43) > 0 {
                        p.restore(2.);
                    }
                    p.convert(Source::Beam, 2. * p.skill(44) as f32);
                    false
                });
            }
            let max = (p.skill(2).max(p.legend(7)).max(p.legend(14))) + p.skill(3) + 2 * p.skill(4);
            if optical && !stop && length < ray.range && ray.bounces < max {
                let horizontal = !self.map.free(end[0] + 4. * dx, end[1], width / 2.);
                let angle = if horizontal {
                    PI - ray.angle
                } else {
                    -ray.angle
                };
                let bounce = ray.bounces + 1;
                let scale = if p.legend(7) > 0 {
                    1. + 0.5 * bounce as f32
                } else if p.skill(7) > 0 {
                    1.
                } else {
                    0.8
                };
                let power = if p.legend(7) > 0 {
                    ray.power * scale / (scale - 0.5)
                } else {
                    ray.power * scale
                } * (1. + 0.2 * p.skill(5) as f32);
                let split = p.skill(8) > 0 && !ray.split;
                for j in 0..=u32::from(split) {
                    queue.push_back(Ray {
                        origin: end,
                        angle: angle + 0.3 * j as f32,
                        bounces: bounce,
                        range: ray.range - length + 0.1 * range * p.skill(6) as f32,
                        power,
                        split: ray.split || split,
                        ..ray
                    });
                }
            }
        }
        if !intercepted.is_empty() {
            self.bullets.retain(|b| !intercepted.contains(&b.id));
        }
        p.optics.touching = contacts;
        if tick && (ready || !p.optics.bursts.is_empty()) {
            p.shot = now + HZ / 8;
        }
        for center in splash {
            for e in &mut self.enemies {
                if !focus.contains(&e.id) && (center[0] - e.x).hypot(center[1] - e.y) < 120. {
                    let h = f.heat.entry(e.id).or_default();
                    *h = (*h + 10. / HZ as f32).min(100.);
                    if *h >= 100. {
                        e.condition.heat_armor = hot_armor;
                    }
                    focus.insert(e.id);
                }
            }
        }
        p.optics.lingering.retain(|r| r.end > now);
        let mut residual = BTreeMap::<usize, f32>::new();
        let mut residual_paths = HashSet::new();
        for r in &p.optics.lingering {
            let l = r.line;
            let a = l.start.map(f32::to_bits);
            let b = l.end.map(f32::to_bits);
            // Coincident zones are a single visible field. Their individual
            // powers and lifetimes still contribute to the accumulated hit.
            let key = (a.min(b), a.max(b), l.width.to_bits());
            if p.legend(14) == 0 || residual_paths.insert(key) {
                f.lines.push(Line {
                    source: None,
                    wall_partner: None,
                    start: l.start,
                    end: l.end,
                    width: l.width,
                    kind: "thermal",
                    until: now + 1,
                });
            }
            for (i, e) in self.enemies.iter_mut().enumerate() {
                if contact(l.start, l.end, [e.x, e.y], l.width / 2. + e.r).is_some() {
                    *residual.entry(i).or_default() += l.power;
                    if r.heat && focus.insert(e.id) {
                        let h = f.heat.entry(e.id).or_default();
                        *h = (*h + 20. / HZ as f32).min(100.);
                        if *h >= 100. {
                            e.condition.heat_armor = hot_armor;
                        }
                    }
                }
            }
        }
        if now % (HZ / 8) == 0 {
            for (i, damage) in residual {
                self.enemies[i].impact(now, p.id, damage, &mut self.journal);
            }
        }
        p.optics.memory.retain(|_, t| *t > now);
        f.heat.retain(|&id, h| {
            if !focus.contains(&id) && !p.optics.memory.contains_key(&id) {
                *h -= 25. / HZ as f32 / (1. + 0.25 * p.skill(23) as f32);
            }
            *h > 0.
        });
        for e in &mut self.enemies {
            e.condition.heat_armor = if f.heat.get(&e.id).is_some_and(|&h| h >= 100.) {
                hot_armor
            } else {
                0.
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_sample_windows_match_the_reference_walk() {
        let mut rng = StdRng::seed_from_u64(20261219);
        for (name, m) in maps() {
            for i in 0..12000 {
                let origin = [rng.random_range(0.0..m.w), rng.random_range(0.0..m.h)];
                let angle = match i % 10 {
                    0 => 0.,
                    1 => PI,
                    2 => PI / 2.,
                    3 => -PI / 2.,
                    _ => rng.random_range(-TAU..TAU),
                };
                let length = match i % 6 {
                    0 => 4.,
                    1 => 760.,
                    2 => 1520.,
                    3 => 15000.,
                    _ => rng.random_range(0.1..3200.),
                };
                let radius = rng.random_range(0.1..60.);
                assert_eq!(
                    m.beam_length(origin, angle, length, radius),
                    m.distance(origin, angle, length, radius),
                    "{name} {origin:?} {angle} {length} {radius}"
                );
            }
        }
    }

    fn sample() -> Ray {
        Ray {
            origin: [10., 20.],
            angle: 0.,
            range: 760.,
            power: 10.,
            depth: 1,
            bounces: 1,
            split: false,
            ignore: 42,
            secondary: false,
        }
    }
    #[test]
    fn steady_rays_keep_their_weight_and_first_seen_order() {
        let ray = sample();
        let other = Ray { ignore: 7, ..ray };
        let mut q = Rays::new(true);
        q.push_back(ray);
        q.push_back(other);
        q.push_back(ray);
        assert_eq!(q.pop_front().unwrap().ignore, 42);
        assert_eq!(q.count, 2);
        q.push_back(ray);
        q.push_back(ray);
        assert_eq!(q.pop_front().unwrap().ignore, 7);
        assert_eq!(q.count, 1);
        q.push_back(ray);
        assert_eq!(q.pop_front().unwrap().ignore, 42);
        assert_eq!(q.count, 5);
        assert!(q.pop_front().is_none());
    }
    #[test]
    fn never_merge_damage_or_distinct_paths() {
        let ray = sample();
        let mut q = Rays::new(false);
        q.push_back(ray);
        q.push_back(ray);
        assert!(q.pop_front().is_some() && q.count == 1);
        assert!(q.pop_front().is_some() && q.count == 1);
        let mut q = Rays::new(true);
        for item in [
            ray,
            Ray { range: 759., ..ray },
            Ray {
                angle: 0.00001,
                ..ray
            },
            Ray { power: 5., ..ray },
            Ray { bounces: 2, ..ray },
            Ray { depth: 2, ..ray },
            Ray {
                secondary: true,
                ..ray
            },
            Ray { split: true, ..ray },
            Ray {
                origin: [10., 21.],
                ..ray
            },
        ] {
            q.push_back(item);
        }
        assert_eq!(q.next.len(), 9);
    }
}
