use super::*;
use std::f32::consts::{PI, TAU};
#[derive(Serialize, Default, Clone)]
pub(super) struct Front {
    pub start: u32,
    circle: bool,
    #[serde(skip)]
    power: f32,
    #[serde(skip)]
    boost: bool,
    #[serde(skip)]
    returned: bool,
    #[serde(skip)]
    split: bool,
    #[serde(skip)]
    bounces: u32,
    #[serde(skip)]
    echo: bool,
    #[serde(skip)]
    scheduled: bool,
    #[serde(skip)]
    generations: u8,
    #[serde(skip)]
    // Echoes from the same parent with equal launch delay follow the
    // same geometry. Draw it once, while every copy still hits separately.
    pub(super) coincident: bool,
    #[serde(skip)]
    clear_range: f32,
    #[serde(skip)]
    // Split branches keep a virtual arc centre for continuity, but actual
    // wall occlusion starts where the directional split took place.
    ray_origin: Option<[f32; 2]>,
    #[serde(skip)]
    contacts: Option<Box<Contacts>>,
    id: u32,
    owner: u32,
    origin: [f32; 2],
    angle: f32,
    d: f32,
    width: f32,
}
// Only used by clients that negotiated front tables. Every row still
// identifies exactly one visible front, in original drawing order.
#[derive(Serialize, Default)]
pub(super) struct FrontTable {
    paths: Vec<(u32, u32, bool, [f32; 2], f32)>,
    sizes: Vec<(f32, f32)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) rows: Vec<(u32, u32, u32)>,
}
impl FrontTable {
    pub fn encode(fronts: &[&Front]) -> Self {
        // A collision only adds a duplicate table entry. The cache is
        // bounded independently of the number of paths in a snapshot.
        let mut table = Self::default();
        table.rows.reserve(fronts.len());
        let mut paths = vec![usize::MAX; fronts.len().clamp(64, 16384).next_power_of_two()];
        let mut sizes = [usize::MAX; 512];
        for w in fronts {
            let hash = w.id
                ^ w.origin[0].to_bits().rotate_left(7)
                ^ w.origin[1].to_bits().rotate_left(17)
                ^ w.angle.to_bits();
            let slot = (hash.wrapping_mul(0x9e3779b9) as usize >> 12) & (paths.len() - 1);
            let path = (w.id, w.owner, w.circle, w.origin, w.angle);
            if table.paths.get(paths[slot]) != Some(&path) {
                paths[slot] = table.paths.len();
                table.paths.push(path);
            }
            let size = (w.d, w.width);
            let tag = w.d.to_bits() ^ w.width.to_bits().rotate_left(9);
            let index = (tag.wrapping_mul(0x9e3779b9) >> 23) as usize;
            if table.sizes.get(sizes[index]) != Some(&size) {
                sizes[index] = table.sizes.len();
                table.sizes.push(size);
            }
            table
                .rows
                .push((paths[slot] as u32, sizes[index] as u32, w.start));
        }
        table
    }
}
// Experimental pass-local geometry cache. Eviction only repeats the exact
// intersection calculation. Contacts remain separate for every physical front.
#[cfg(test)]
#[derive(Clone, Default)]
struct ContactSlot {
    key: Option<[u32; 7]>,
    indices: Vec<usize>,
    reuses: u64,
    rebuilds: u64,
}
#[cfg(test)]
fn cached_front_contacts<'a>(
    cache: &'a mut [ContactSlot],
    front: &Front,
    last: f32,
    direction: (f32, f32),
    alive: &[usize],
    enemies: &[Enemy],
) -> &'a [usize] {
    let key = [
        front.origin[0].to_bits(),
        front.origin[1].to_bits(),
        if front.circle {
            0
        } else {
            front.angle.to_bits()
        },
        last.to_bits(),
        front.d.to_bits(),
        if front.circle {
            0
        } else {
            front.width.to_bits()
        },
        u32::from(front.circle),
    ];
    let hash = key.iter().fold(0x811c9dc5u32, |h, k| {
        (h ^ *k).wrapping_mul(0x01000193).rotate_left(5)
    });
    let index = (hash as usize) & (cache.len() - 1);
    let slot = &mut cache[index];
    if slot.key != Some(key) {
        slot.rebuilds += 1;
        slot.key = Some(key);
        slot.indices.clear();
        slot.indices.extend(alive.iter().copied().filter(|&i| {
            let e = &enemies[i];
            front.intersects(e.x, e.y, e.r, last, direction)
        }));
    } else {
        slot.reuses += 1;
    }
    &slot.indices
}

#[derive(Clone, Default)]
struct Contacts {
    hits: Vec<u32>,
    bullets: BTreeSet<u32>,
}
#[derive(Serialize)]
pub(super) struct Pull {
    source: u32,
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
        let (dx, dy, limit) = (self.x - x, self.y - y, self.r + extra);
        dx.abs() <= limit && dy.abs() <= limit && dx.hypot(dy) <= limit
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
    // Absolute authoritative tick at which a critical zone may hurt allies.
    // The warning survives geometry rebuilds; geometry and hostile DPS do not
    // depend on this deadline.
    #[serde(skip_serializing_if = "Option::is_none")]
    danger_at: Option<u32>,
}
impl Rift {
    fn insert(list: &mut Vec<Self>, disk: Disk, owner: u32) {
        Self::insert_with_danger(list, disk, owner, None);
    }
    fn insert_with_danger(
        list: &mut Vec<Self>,
        disk: Disk,
        owner: u32,
        mut danger_at: Option<u32>,
    ) {
        let mut parts = vec![disk];
        list.retain(|other| {
            if other
                .parts
                .iter()
                .any(|b| b.contains(disk.x, disk.y, disk.r))
            {
                parts.extend_from_slice(&other.parts);
                if let Some(at) = other.danger_at {
                    danger_at = Some(danger_at.map_or(at, |old| old.min(at)));
                }
                false
            } else {
                true
            }
        });
        // Concentric duplicates have no influence on the union or its lifetime.
        let mut unique: Vec<Disk> = vec![];
        for p in parts {
            if unique
                .iter()
                .any(|q| q.r >= p.r && (q.x - p.x).hypot(q.y - p.y) <= q.r - p.r)
            {
                continue;
            }
            unique.retain(|q| q.r > p.r || (q.x - p.x).hypot(q.y - p.y) > p.r - q.r);
            unique.push(p);
        }
        let size = area(&unique) / (PI * 10000.);
        list.push(Self {
            parts: unique,
            size,
            owner,
            danger_at,
        });
    }
    fn update_danger(&mut self, now: u32, critical_area: f32) -> bool {
        if self.size < critical_area {
            self.danger_at = None;
            false
        } else {
            // A sudden jump over the warning threshold must still be visible
            // for half a second before it becomes harmful to the team.
            now >= *self.danger_at.get_or_insert(now.saturating_add(HZ / 2))
        }
    }
    fn contains(&self, x: f32, y: f32, r: f32) -> bool {
        self.parts.iter().any(|d| d.contains(x, y, r))
    }
    fn decay(mut self, next: &mut Vec<Self>, seconds: f32) {
        let goal = (1. + self.size) * 2f32.powf(-1. / (seconds * HZ as f32)) - 1.;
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
        test.retain(|d| d.r > 0.);
        while let Some(d) = test.pop() {
            let mut parts = vec![d];
            let mut k = 0;
            while k < parts.len() && !test.is_empty() {
                let q = parts[k];
                test.retain(|v| {
                    if q.contains(v.x, v.y, v.r) {
                        parts.push(*v);
                        false
                    } else {
                        true
                    }
                });
                k += 1;
            }
            let size = area(&parts) / (PI * 10000.);
            next.push(Self {
                parts,
                size,
                owner: self.owner,
                danger_at: self.danger_at,
            });
        }
    }
}
use rand::Rng;
use std::collections::{BTreeSet, VecDeque};

#[derive(Default)]
pub(super) struct Physics {
    #[cfg(test)]
    pub(super) front_cache_counts: [u64; 2],
    // Keep the allocation across ticks, preserving insertion and collision order.
    scratch: Vec<Front>,
    pub reflected: Vec<(u32, u32)>,
    collisions: BTreeSet<u32>,
    shifts: Vec<u32>,
    alts: Vec<u32>,
    reserve: bool,
    pub kills: u32,
    seen: BTreeMap<u32, BTreeSet<u32>>,
    refunds: BTreeMap<u32, u32>,
    blocks: BTreeMap<u32, u32>,
    forces: BTreeMap<u32, Impulse>,
    hits: BTreeMap<u32, u32>,
}
#[derive(Clone, Copy)]
struct Impulse {
    vx: f32,
    vy: f32,
    source: u32,
    end: u32,
    previous: u32,
}
#[derive(Serialize)]
pub(super) struct Aftershock {
    pos: [f32; 2],
    source: u32,
    end: u32,
}
const AFTER_LIFE: u32 = 3 * HZ;
pub(super) struct ActiveFields<'a>(std::collections::vec_deque::Iter<'a, Aftershock>);
impl Serialize for ActiveFields<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.clone())
    }
}
impl ActiveFields<'_> {
    /// Lossless transport of four columns. Keep simulation storage and
    /// ordering intact; only consume this borrowed serialization cursor.
    pub(super) fn binary_prefix(&mut self, data: &mut Vec<u8>) {
        let n = self.0.len();
        if n < 12 {
            return;
        }
        data.push(7);
        data.extend_from_slice(&(n as u32).to_le_bytes());
        let start = data.len();
        let stride = 4 * n;
        data.resize(start + 4 * stride, 0);
        let (xs, rest) = data[start..].split_at_mut(stride);
        let (ys, rest) = rest.split_at_mut(stride);
        let (sources, ends) = rest.split_at_mut(stride);
        // All four columns are filled in one traversal of the live queue.
        // Consume only the borrowed cursor, preserving the underlying fields.
        for (i, a) in self.0.by_ref().enumerate() {
            let at = i * 4;
            xs[at..at + 4].copy_from_slice(&a.pos[0].to_le_bytes());
            ys[at..at + 4].copy_from_slice(&a.pos[1].to_le_bytes());
            sources[at..at + 4].copy_from_slice(&a.source.to_le_bytes());
            ends[at..at + 4].copy_from_slice(&a.end.to_le_bytes());
        }
    }
}
impl Aftershock {
    // Chronological ring buffer. Expiration advances the head without
    // shifting all surviving fields or making a contiguous snapshot copy.
    pub(super) fn since(fields: &VecDeque<Self>, tick: u32) -> ActiveFields<'_> {
        let start = if tick == 0 {
            0
        } else {
            fields.partition_point(|a| a.end <= tick + AFTER_LIFE)
        };
        ActiveFields(fields.range(start..))
    }
}
impl Front {
    fn new(source: u32, owner: u32, origin: [f32; 2], angle: f32, start: u32, power: f32) -> Self {
        Self {
            id: source,
            owner,
            origin,
            angle,
            start,
            power,
            ..Default::default()
        }
    }
    // A primary front can already have emitted its ordinary echoes and
    // still trigger reflected echoes. Copies never start another series.
    fn schedule_echoes(&self, p: &Player, now: u32, fronts: &mut Vec<Front>) -> usize {
        let series = 1 + p.skill(8);
        let depth = if p.legend(4) > 0 { 5 } else { 1 };
        let power = self.power * 0.35 * (1. + 0.25 * p.skill(9) as f32);
        for j in 0..series {
            // Reserve exactly one position per series. Children are expanded
            // in place, in the same order as the original nested loops.
            fronts.push(Front {
                d: 0.,
                echo: true,
                contacts: None,
                start: now + 36 * (1 + j),
                coincident: j > 0 && depth > 1,
                generations: if depth > 1 { depth } else { 0 },
                power,
                ..self.clone()
            });
        }
        series as usize * (depth as usize - 1)
    }

    fn activate(&mut self, pending: &mut usize) -> Option<Front> {
        let remaining = std::mem::take(&mut self.generations);
        let tail = if remaining > 1 {
            *pending -= 1;
            Some(Front {
                start: self.start + 36,
                generations: remaining - 1,
                // The last generation is never covered by an earlier series.
                coincident: self.coincident && remaining > 2,
                ..self.clone()
            })
        } else {
            None
        };
        self.power *= 1. - 0.2 * (5 - remaining) as f32;
        tail
    }

    // Conservative swept bounds. Ambiguous segments still use Map::free
    // every tick. Direction and origin changes invalidate this cache.
    fn open_path(&self, map: &Map, range: f32, sin: f32, cos: f32) -> bool {
        let [x, y] = self.origin;
        let x2 = x + cos * range;
        let y2 = y + sin * range;
        let (l, r, t, b) = (
            x.min(x2) - 2.,
            x.max(x2) + 2.,
            y.min(y2) - 2.,
            y.max(y2) + 2.,
        );
        l >= 0.
            && r <= map.w
            && t >= 0.
            && b <= map.h
            && map.rects.iter().all(|[a, v, w, h]| {
                r < a * map.cell
                    || b < v * map.cell
                    || l > (a + w) * map.cell
                    || t > (v + h) * map.cell
            })
    }
    fn intersects(&self, x: f32, y: f32, r: f32, last: f32, (s, c): (f32, f32)) -> bool {
        let (x, y) = (x - self.origin[0], y - self.origin[1]);
        if self.circle {
            let d = x.hypot(y);
            return d + r >= last && d - r <= self.d;
        }
        let along = x * c + y * s;
        let across = (y * c - x * s).abs();
        // Width is the projected half-chord, not an angle. Retain all
        // width/range talents; bow the front backwards towards its edges.
        // Match the exact arc rendered by scene.js. At birth, the arc's
        // edges cannot extend behind the launch point.
        // A deeper bow remains recognizable even beside the concurrent ring.
        let sag = (self.width * 0.65).min(self.d);
        if along + r < last - sag || along - r > self.d || across > self.width + r {
            return false;
        }
        if sag <= 0. {
            return (along - along.clamp(last, self.d)).hypot((across - self.width).max(0.)) <= r;
        }
        let radius = (self.width * self.width + sag * sag) / (2. * sag);
        let inner = (radius - (self.d - last)).max(0.);
        let q = along + radius - self.d;
        let edge = radius - sag;
        // Distance from the body to the swept annular sector, including
        // the rounded contact with either endpoint, not a strip/AABB.
        if q >= 0. && across * edge <= q * self.width {
            let d2 = q * q + across * across;
            return d2 >= (inner - r).max(0.).powi(2) && d2 <= (radius + r).powi(2);
        }
        let (u, v) = (edge / radius, self.width / radius);
        let t = (q * u + across * v).clamp(inner, radius);
        (q - t * u).powi(2) + (across - t * v).powi(2) <= r * r
    }

    // Every ray from the launch point stops at solid map geometry. A
    // ring may still expand on its other sides; it must not hit through
    // the opposite side of one wall or a blocked doorway. Use exact slab
    // intersection rather than sampling near a small wall corner.
    fn clear_hit(&self, map: &Map, x: f32, y: f32) -> bool {
        let [a, b] = self.ray_origin.unwrap_or(self.origin);
        let dx = x - a;
        let dy = y - b;
        for &[rx, ry, rw, rh] in &map.rects {
            let (left, top, right, bottom) = (
                rx * map.cell,
                ry * map.cell,
                (rx + rw) * map.cell,
                (ry + rh) * map.cell,
            );
            if a.max(x) <= left || a.min(x) >= right || b.max(y) <= top || b.min(y) >= bottom {
                continue;
            }
            let mut enter = 0.0_f32;
            let mut exit = 1.0_f32;
            for (p, d, lo, hi) in [(a, dx, left, right), (b, dy, top, bottom)] {
                if d == 0. {
                    continue;
                }
                let t0 = (lo - p) / d;
                let t1 = (hi - p) / d;
                enter = enter.max(t0.min(t1));
                exit = exit.min(t0.max(t1));
            }
            if enter < exit {
                return false;
            }
        }
        true
    }
}
impl Player {
    fn wave_power(&self, now: u32) -> f32 {
        let scale = if now < self.boost_until && self.skill(65) > 0 {
            1. + (self.control.kick[0].hypot(self.control.kick[1]) / 11.).min(1.)
        } else {
            1.
        };
        40. * scale
            * (1. + self.skill(70) as f32)
            * (1. - 0.2 * self.skill(71) as f32)
            * (1. + 0.75 * self.skill(72) as f32)
            * (1. - 0.25 * self.skill(74) as f32)
            * (1. - 0.4 * self.skill(75) as f32)
            * (1. - 0.4 * self.skill(76) as f32)
            * (1. - 0.3 * self.skill(81) as f32)
    }
    fn rift_power(&self, size: f32) -> f32 {
        let growth = (0.1 + 0.05 * self.skill(19) as f32) * (1. + 2. * self.legend(7) as f32);
        let scale = if size < 1. {
            size
        } else {
            1. + (size - 1.) * growth
        };
        30. * scale
            * (1. + 2. * self.legend(8) as f32 * ((4. - size) / 3.).clamp(0., 1.))
            * (1. + self.bonus("pusher.rift_damage") + 0.2 * self.per_boss("pusher.boss.010"))
            * (1. + self.skill(74) as f32)
            * (1. - 0.2 * self.skill(78) as f32)
            * (1. + self.skill(79) as f32)
    }
    pub(super) fn refund_pusher_ability(&mut self, now: u32, shift: bool, amount: u32) {
        let extra = if shift {
            self.skill(62)
        } else {
            self.skill(54)
        };
        let (deadlines, cooldown) = if shift {
            (&mut self.physics.shifts, &mut self.shift_until)
        } else {
            (&mut self.physics.alts, &mut self.secondary_until)
        };
        deadlines.retain(|&t| t > now);
        if let Some(first) = deadlines.first_mut() {
            *first = first.saturating_sub(amount);
            deadlines.retain(|&t| t > now);
            *cooldown = if deadlines.len() > extra as usize {
                deadlines[0]
            } else {
                (*cooldown).min(now + 1)
            };
        } else {
            *cooldown = cooldown.saturating_sub(amount);
        }
    }

    fn wave_input(
        &mut self,
        now: u32,
        f: &mut specialists::Field,
        next: &mut u32,
        rng: &mut StdRng,
    ) {
        let base = 4
            + self.bonus("pusher.charges") as usize
            + self.project(13) as usize
            + 3 * self.skill(73) as usize;
        let recovering = !self.charges.is_empty();
        self.refresh(now, base);
        if recovering && self.charges.is_empty() && self.skill(48) > 0 {
            self.physics.reserve = true;
        }
        self.kit.stock += usize::from(self.physics.reserve);
        if self.ready_alt(now, 12) {
            *next += 1;
            self.physics.alts.retain(|&t| t > now);
            self.physics.alts.push(now + self.ability_ticks(false));
            self.secondary_until = if self.physics.alts.len() > self.skill(54) as usize {
                self.physics.alts[0]
            } else {
                now + 1
            };
            let [x, y] = self.cursor();
            f.pull = Some(Pull {
                x,
                y,
                r: 220.,
                end: now + (5 + self.skill(51)) * HZ,
                source: *next,
            });
        }
        if std::mem::take(&mut self.shift) && now >= self.shift_until {
            self.physics.shifts.retain(|&t| t > now);
            self.physics.shifts.push(now + self.ability_ticks(true));
            self.shift_until = if self.physics.shifts.len() > self.skill(62) as usize {
                self.physics.shifts[0]
            } else {
                now + 1
            };
            self.boost_until = now + (3 + self.skill(59)) * HZ;
            self.replenish(Source::Shift, 30. * self.skill(60) as f32 * self.shield());
        }
        while (self.fire || self.control.press)
            && self.kit.stock > 0
            && self.due(now, 1.8 * self.rate() * (1. - 0.25 * self.skill(72) as f32))
        {
            if self.skill(44) == 0 || rng.random_range(0..100) >= 10 * self.skill(44) {
                if self.physics.reserve {
                    self.physics.reserve = false;
                    self.kit.stock -= 1;
                } else {
                    self.spend(now, 3, base);
                }
            }
            *next += 1;
            let n = 1
                + self.skill(1)
                + 2 * self.skill(2)
                + 3 * self.skill(3)
                + 5 * self.skill(76)
                + if self.kit.stock == 0 {
                    3 * self.skill(47)
                } else {
                    0
                };
            let power = self.wave_power(now);
            let front = Front::new(*next, self.id, [self.x, self.y], self.angle, now, power);
            for j in 0..n {
                f.fronts.push(Front {
                    start: now + 8 * j,
                    ..front.clone()
                });
            }
            if self.skill(4) > 0 {
                for sign in [-1., 1.] {
                    f.fronts.push(Front {
                        angle: self.angle + sign * PI / 6.,
                        ..front.clone()
                    });
                }
            }
            if self.skill(5) > 0 {
                f.fronts.push(Front {
                    angle: self.angle + PI,
                    ..front.clone()
                });
            }
            if self.skill(6) > 0 {
                f.fronts.push(Front {
                    circle: true,
                    power: power * (crate::catalog::PUSHER_RING_PERCENT as f32 / 100.),
                    ..front
                });
            }
            if self.boost_until > now {
                let k = 7.
                    * (1. + 0.25 * self.skill(58) as f32)
                    * (1. + self.skill(63) as f32 * (n - 1) as f32);
                self.control.kick[0] -= self.angle.cos() * k;
                self.control.kick[1] -= self.angle.sin() * k;
            }
        }
    }
}
fn pusher_hostile(e: &Enemy, now: u32) -> bool {
    e.hp > 0. && (e.boss || e.signal.until <= now)
}

impl Game {
    pub(super) fn pusher(&mut self) {
        #[cfg(test)]
        let mut phase = self.bench_pusher.is_some().then(std::time::Instant::now);
        #[cfg(test)]
        macro_rules! checkpoint {
            ($index:expr) => {
                if let (Some(at), Some(times)) = (phase.as_mut(), self.bench_pusher.as_mut()) {
                    let end = std::time::Instant::now();
                    times[$index] = end.duration_since(*at).as_nanos() as u64;
                    *at = end;
                }
            };
        }
        let now = self.tick;
        let f = &mut self.field;
        let Some(p) = self.players.values_mut().find(|p| p.class == Some(6)) else {
            return;
        };
        if p.hp > 0. {
            p.wave_input(now, f, &mut self.next, &mut self.rng);
        }
        f.resonance.retain(|_, v| v.1 > now);
        let mut marks = VecDeque::new();
        if let Some(q) = &mut f.pull {
            let base =
                220. * ((1. + 0.3 * p.skill(49) as f32) * (1. + 2. * p.skill(77) as f32)).sqrt();
            let n = self
                .enemies
                .iter()
                .filter(|e| pusher_hostile(e, now) && (e.x - q.x).hypot(e.y - q.y) <= q.r + e.r)
                .count();
            q.r = base * (1. + 0.05 * p.skill(56) as f32 * n as f32).sqrt();
            for e in self.enemies.iter_mut().filter(|e| pusher_hostile(e, now)) {
                let d = (q.x - e.x).hypot(q.y - e.y);
                if d > q.r + e.r {
                    continue;
                }
                if p.skill(53) > 0 {
                    marks.push_back((e.id, q.source));
                }
                let force = 180.
                    * (1. + 0.3 * p.skill(50) as f32)
                    * (1. + p.skill(57) as f32 * (1. - d / q.r).max(0.));
                let t = (force / HZ as f32 / d.max(1.)).min(1.);
                let (x, y) = (e.x + (q.x - e.x) * t, e.y + (q.y - e.y) * t);
                if self.map.free(x, y, e.r) {
                    e.x = x;
                    e.y = y;
                }
                if now >= q.end && p.skill(55) > 0 {
                    e.impact(now, p.id, 120., &mut self.journal);
                } else if now % 16 == 0 && p.skill(52) > 0 {
                    e.impact(now, p.id, 2.5 * p.skill(52) as f32, &mut self.journal);
                }
            }
            if now >= q.end {
                f.pull = None;
            }
        }
        let mut fronts = std::mem::take(&mut p.physics.scratch);
        fronts.reserve(f.fronts.len());
        let range = 430. * (1. + p.bonus("pusher.range"));
        let width_factor = 1. + p.bonus("pusher.width");
        let reflect = p.boost_until > now && (p.skill(61) + p.legend(13) > 0);
        let intercept = reflect || p.skill(66) + p.legend(15) > 0;
        let alive: Vec<usize> = self
            .enemies
            .iter()
            .enumerate()
            .filter_map(|(i, e)| pusher_hostile(e, now).then_some(i))
            .collect();
        // Enemy positions/radii are immutable in this front pass: the pull
        // above is complete, and newly generated impulses execute afterwards.
        // Never reuse across ticks. HP and each front's own history are tested
        // at the actual contact; RNG and event order remain untouched.
        #[cfg(test)]
        let mut contact_cache = (alive.len() >= 8
            && f.fronts.len() >= 512
            && std::env::var("PROFILE_FRONT_CONTACTS").as_deref() == Ok("1"))
        .then(|| vec![ContactSlot::default(); 2048]);
        let mut hostile: Vec<_> = self
            .bullets
            .iter()
            .enumerate()
            .filter(|(_, b)| b.kind == "hostile")
            .map(|(i, _)| i)
            .collect();
        let mut canceled = false;
        let mut recoil = false;
        // Echoes share launch angles, including reflections. Validate all
        // bits before reusing a pair so close angles never become identical.
        let mut angles = [(u32::MAX, (0., 0.)); 512];
        let mask = (f.fronts.len() >= 512).then(|| abilities::WallMask::new(&self.map));
        let free = |x, y| {
            mask.as_ref()
                .map_or_else(|| self.map.free(x, y, 2.), |m| m.free(&self.map, x, y, 2.))
        };
        #[cfg(test)]
        checkpoint!(0);
        for mut w in f.fronts.drain(..) {
            if w.start > now {
                fronts.push(w);
                continue;
            }
            let tail = if w.generations != 0 {
                w.activate(&mut f.pending_echoes)
            } else {
                None
            };
            let key = w.angle.to_bits();
            let slot = &mut angles[(key.wrapping_mul(0x9e3779b9) >> 23) as usize];
            if slot.0 != key {
                *slot = (key, w.angle.sin_cos());
            }
            let (sin, cos) = slot.1;
            let last = w.d;
            w.d = (w.d + 540. / HZ as f32).min(range);
            let [x, y] = [w.origin[0] + cos * w.d, w.origin[1] + sin * w.d];
            let rift = !w.boost && f.rifts.iter().any(|r| r.contains(x, y, 0.));
            if !w.boost
                && (rift
                    || f.pull
                        .as_ref()
                        .is_some_and(|q| (q.x - x).hypot(q.y - y) <= q.r))
            {
                if p.legend(9) > 0 && p.boost_until > now && rift {
                    if !recoil {
                        p.control.kick = p.control.kick.map(|v| (v * 2.).clamp(-1000., 1000.));
                        recoil = true;
                    }
                }
                w.boost = true;
                w.power *= 1. + p.legend(11) as f32;
            }
            w.width = (58. + w.d * 0.16)
                * width_factor
                * (1. - 0.4 * p.skill(70) as f32)
                * (1. + p.skill(71) as f32)
                * (1. + if w.boost { p.legend(11) as f32 } else { 0. });
            if !w.circle && (last == 0. || w.clear_range > 0. && range > w.clear_range) {
                w.clear_range = if w.open_path(&self.map, range, sin, cos) {
                    range
                } else {
                    0.
                };
            }
            if !w.echo && !w.scheduled && p.skill(7) + p.legend(4) > 0 {
                w.scheduled = true;
                f.pending_echoes += w.schedule_echoes(p, now, &mut fronts);
            }
            if !w.circle && w.clear_range < range && !free(x, y) {
                if w.bounces < p.skill(10) + p.skill(11) {
                    let prev = [w.origin[0] + cos * last, w.origin[1] + sin * last];
                    w.angle = if free(x, prev[1]) {
                        -w.angle
                    } else {
                        PI - w.angle
                    };
                    w.origin = prev;
                    w.ray_origin = None;
                    w.d = 0.;
                    w.power *= 0.7;
                    w.bounces += 1;
                    if p.skill(14) > 0 && !w.echo {
                        // Each echo has its own contacts. Avoid copying the
                        // primary's hit lists into every delayed front.
                        let contacts = w.contacts.take();
                        f.pending_echoes += w.schedule_echoes(p, now, &mut fronts);
                        w.contacts = contacts;
                    }
                    fronts.push(w);
                }
                if let Some(tail) = tail {
                    fronts.push(tail);
                }
                continue;
            }
            // Splitting is directional: rotating a full ring changes no
            // heading, instead the old implementation created three
            // overlapping circular fields with displaced centres.
            if p.legend(2) > 0 && !w.circle && !w.split && last < range / 2. && w.d >= range / 2. {
                w.split = true;
                w.power *= 0.5;
                for sign in [-1., 1.] {
                    let angle = w.angle + sign * 0.35;
                    let (sy, sx) = angle.sin_cos();
                    fronts.push(Front {
                        angle,
                        origin: [x - sx * w.d, y - sy * w.d],
                        ray_origin: Some([x, y]),
                        clear_range: 0.,
                        ..w.clone()
                    });
                }
            }
            #[cfg(test)]
            let (candidates, check_geometry) = match &mut contact_cache {
                Some(cache) => (
                    cached_front_contacts(cache, &w, last, (sin, cos), &alive, &self.enemies),
                    false,
                ),
                None => (alive.as_slice(), true),
            };
            #[cfg(not(test))]
            let (candidates, check_geometry) = (alive.as_slice(), true);
            for &i in candidates {
                let e = &mut self.enemies[i];
                if e.hp <= 0.
                    || check_geometry && !w.intersects(e.x, e.y, e.r, last, (sin, cos))
                    || w.contacts.as_ref().is_some_and(|c| c.hits.contains(&e.id))
                    || !w.clear_hit(&self.map, e.x, e.y)
                {
                    continue;
                }
                let hits = &mut w.contacts.get_or_insert_with(Default::default).hits;
                let damage = w.power * (1. + 0.1 * hits.len().min(10) as f32 * p.legend(14) as f32);
                hits.push(e.id);
                e.impact(now, w.owner, damage, &mut self.journal);
                marks.push_back((e.id, w.id));
                if p.skill(39) > 0 {
                    e.status.slow_until = now + 2 * HZ;
                    e.status.slow = 0.1 * p.skill(39) as f32;
                }
                if p.skill(40) > 0 {
                    e.status.interval = p.skill(40);
                }
                let hit = p.skill(26) + p.skill(30) + p.skill(31) + p.skill(75) + p.legend(12) > 0;
                if hit || p.skill(28) > 0 {
                    let push = if hit {
                        190. * (1. + 0.2 * p.skill(27) as f32)
                            * (1. + 0.75 * p.skill(72) as f32)
                            * (1. + 2. * p.skill(75) as f32)
                    } else {
                        0.
                    };
                    let pull = 210. * p.skill(28) as f32 * (1. + 0.2 * p.skill(29) as f32);
                    let (sy, sx) = if w.circle {
                        (e.y - w.origin[1]).atan2(e.x - w.origin[0]).sin_cos()
                    } else {
                        (sin, cos)
                    };
                    let dir = if w.circle {
                        (w.origin[1] + sy * w.d - e.y).atan2(w.origin[0] + sx * w.d - e.x)
                    } else {
                        (y - e.y).atan2(x - e.x)
                    };
                    p.physics.forces.insert(
                        e.id,
                        Impulse {
                            vx: sx * push + pull * dir.cos(),
                            vy: sy * push + pull * dir.sin(),
                            source: w.id,
                            end: now + HZ / 2,
                            previous: e.id,
                        },
                    );
                }
            }
            if intercept && !hostile.is_empty() {
                hostile.retain(|&i| {
                    let b = &mut self.bullets[i];
                    if b.kind != "hostile"
                        || !w.intersects(b.x, b.y, b.r, last, (sin, cos))
                        || !w.clear_hit(&self.map, b.x, b.y)
                        || !w
                            .contacts
                            .get_or_insert_with(Default::default)
                            .bullets
                            .insert(b.id)
                    {
                        return true;
                    }
                    if !reflect && self.rng.random_range(0..100) >= 25 + 10 * p.skill(67) {
                        return true;
                    }
                    if p.skill(69) > 0 {
                        p.restore(2.);
                    }
                    if p.legend(15) > 0 {
                        let n = p.physics.blocks.entry(w.id).or_default();
                        if *n < 25 {
                            *n += 1;
                            p.bank(Source::Resonance, 2. * p.shield(), f32::MAX);
                        }
                    }
                    if reflect || p.skill(68) > 0 {
                        b.kind = "reflected";
                        b.owner = p.id;
                        b.vx *= -1.;
                        b.vy *= -1.;
                        b.flight.changed = now;
                        b.flight.power = 4. * (1. + 2. * p.legend(13) as f32);
                        b.flight.origin = w.id;
                        false
                    } else {
                        b.expires = 0;
                        canceled = true;
                        false
                    }
                });
            }
            if w.d < range {
                fronts.push(w);
            } else if p.skill(12) > 0 && !w.returned && !w.circle {
                w.returned = true;
                w.origin = [x, y];
                w.ray_origin = None;
                w.angle = (p.y - y).atan2(p.x - x);
                w.d = 0.;
                if let Some(c) = &mut w.contacts {
                    c.hits.clear();
                }
                fronts.push(w);
            } else if p.skill(13) > 0 {
                f.aftershocks.push_back(Aftershock {
                    source: w.id,
                    pos: [x, y],
                    end: now + AFTER_LIFE,
                });
            }
            if let Some(tail) = tail {
                fronts.push(tail);
            }
        }
        #[cfg(test)]
        if let Some(cache) = &contact_cache {
            for slot in cache {
                p.physics.front_cache_counts[0] += slot.reuses;
                p.physics.front_cache_counts[1] += slot.rebuilds;
            }
        }
        #[cfg(test)]
        checkpoint!(1);
        if canceled {
            self.bullets.retain(|b| b.expires != 0);
        }
        let expired = f.aftershocks.partition_point(|a| a.end <= now);
        f.aftershocks.drain(..expired);
        if now % 16 == 0 && !alive.is_empty() {
            let mut active = alive;
            for field in &f.aftershocks {
                if active.is_empty() {
                    break;
                }
                active.retain(|&i| {
                    let e = &mut self.enemies[i];
                    if e.hp > 0. && (e.x - field.pos[0]).hypot(e.y - field.pos[1]) <= 80. + e.r {
                        e.impact(now, p.id, 5., &mut self.journal);
                        marks.push_back((e.id, field.source));
                    }
                    e.hp > 0.
                });
            }
        }
        #[cfg(test)]
        checkpoint!(2);
        for (id, mut force) in std::mem::take(&mut p.physics.forces) {
            if force.end <= now {
                continue;
            }
            let Some(i) = self
                .enemies
                .iter()
                .position(|e| e.id == id && pusher_hostile(e, now))
            else {
                continue;
            };
            let e = &self.enemies[i];
            let (nx, ny) = (e.x + force.vx / HZ as f32, e.y + force.vy / HZ as f32);
            let wall = !self.map.free(nx, ny, e.r);
            let large = e.r >= 24.;
            let other = self.enemies.iter().position(|v| {
                v.id != e.id
                    && v.id != force.previous
                    && pusher_hostile(v, now)
                    && (v.x - nx).hypot(v.y - ny) < e.r + v.r
            });
            let collision = if wall {
                p.skill(30) + p.skill(75) + p.legend(12) > 0
            } else {
                other.is_some() && p.skill(31) + p.skill(75) + p.legend(12) > 0
            };
            if p.skill(38) > 0 {
                for v in self.enemies.iter_mut().filter(|v| {
                    v.id != id && pusher_hostile(v, now) && (v.x - nx).hypot(v.y - ny) < 160.
                }) {
                    let (x, y) = (v.x + (nx - v.x) * 0.02, v.y + (ny - v.y) * 0.02);
                    if self.map.free(x, y, v.r) {
                        v.x = x;
                        v.y = y;
                    }
                }
            }
            if !wall {
                self.enemies[i].x = nx;
                self.enemies[i].y = ny;
            }
            if collision {
                let power = 20.
                    * (1. + 0.25 * p.skill(32) as f32)
                    * (1. + 2. * p.skill(75) as f32)
                    * if large && !wall {
                        1. + 2. * p.skill(36) as f32
                    } else {
                        1.
                    };
                for j in [Some(i), other.filter(|_| !wall)].into_iter().flatten() {
                    let e = &mut self.enemies[j];
                    e.impact(now, p.id, power, &mut self.journal);
                    if p.skill(33) > 0 && self.rng.random_range(0..100) < p.skill(33) * 10 {
                        e.status.stun = now + HZ / 3;
                    }
                    if p.skill(37) > 0 {
                        marks.push_back((e.id, force.source));
                    }
                }
                if p.legend(12) > 0 && p.physics.collisions.insert(force.source) {
                    fronts.push(Front {
                        circle: true,
                        echo: true,
                        ..Front::new(
                            force.source,
                            p.id,
                            [nx, ny],
                            0.,
                            now + 1,
                            1.5 * p.wave_power(now),
                        )
                    });
                }
                if wall && p.skill(35) > 0 {
                    force.vx *= -0.7;
                    force.vy *= -0.7;
                    p.physics.forces.insert(id, force);
                }
                if !wall
                    && p.skill(34) > 0
                    && let Some(j) = other
                {
                    force.previous = id;
                    p.physics.forces.insert(self.enemies[j].id, force);
                }
            } else if !wall {
                force.vx *= 0.96;
                force.vy *= 0.96;
                p.physics.forces.insert(id, force);
            }
        }
        #[cfg(test)]
        checkpoint!(3);
        p.physics.scratch = std::mem::replace(&mut f.fronts, fronts);
        marks.extend(std::mem::take(&mut p.physics.reflected));
        while let Some((id, source)) = marks.pop_front() {
            let seen = p.physics.seen.entry(source).or_default();
            if !seen.insert(id) {
                continue;
            }
            let Some(e) = self.enemies.iter().find(|e| e.id == id) else {
                continue;
            };
            if !e.boss && e.signal.until > now {
                seen.remove(&id);
                continue;
            }
            let stack = f.resonance.entry(id).or_default();
            stack.0 += 1;
            stack.1 = now + (12 + 5 * p.skill(16)) * HZ;
            if stack.0 < p.kit.threshold.unwrap() {
                continue;
            }
            f.resonance.remove(&id);
            let refunds = p.physics.refunds.entry(source).or_default();
            if *refunds < 8 {
                *refunds += 1;
                if p.legend(1) > 0 {
                    p.refund_pusher_ability(now, true, HZ / 4);
                }
            }
            if let Some(t) = p.charges.iter_mut().min() {
                *t = t.saturating_sub((6.4 * p.loadout.wave[45] as f32).round() as u32);
            }
            *p.physics.hits.entry(id).or_default() += 1;
            let r = 100.
                * ((1. + p.bonus("pusher.rift_area") + 0.2 * p.per_boss("pusher.boss.010"))
                    * (1. + p.skill(21) as f32)
                    * (1. + p.skill(78) as f32)
                    * (1. - 0.3 * p.skill(79) as f32)
                    * (1. + 2. * p.skill(80) as f32))
                    .sqrt();
            let mut disk = Disk { x: e.x, y: e.y, r };
            for other in &mut f.rifts {
                for d in &mut other.parts {
                    let gap = (e.x - d.x).hypot(e.y - d.y) - d.r - r;
                    if gap > 0. && gap <= 16. * p.skill(18) as f32 {
                        d.r += gap / 2.;
                        disk.r = disk.r.max(r + gap / 2. + 0.01);
                    }
                }
            }
            Rift::insert(&mut f.rifts, disk, p.id);
            self.journal
                .record(now, "rift", p.id, e.id, [e.x, e.y], disk.r);
            if p.skill(20) + p.legend(6) > 0 {
                for v in self.enemies.iter().filter(|v| pusher_hostile(v, now)) {
                    let d = (e.x - v.x).hypot(e.y - v.y);
                    if (p.skill(20) > 0 && d <= r + 65. || p.legend(6) > 0 && d > r && d <= 2. * r)
                        && !p.physics.seen[&source].contains(&v.id)
                    {
                        marks.push_back((v.id, source));
                    }
                }
            }
        }
        #[cfg(test)]
        checkpoint!(4);
        if now % HZ == 0 && p.legend(5) > 0 {
            for old in std::mem::take(&mut f.rifts) {
                for mut disk in old.parts {
                    disk.r *= 1.1_f32.sqrt();
                    Rift::insert_with_danger(&mut f.rifts, disk, old.owner, old.danger_at);
                }
            }
        }
        f.critical = 64. * (1. + 0.25 * p.skill(25) as f32) * (1. - 0.25 * p.skill(80) as f32);
        let mut danger = vec![];
        for mut field in std::mem::take(&mut f.rifts) {
            let damage = p.rift_power(field.size) / HZ as f32;
            let critical = field.update_danger(now, f.critical);
            for e in &mut self.enemies {
                if !pusher_hostile(e, now) {
                    if e.hp > 0. && critical && field.contains(e.x, e.y, e.r) {
                        e.impact(now, p.id, damage * 0.2, &mut self.journal);
                    }
                    continue;
                }
                if p.skill(23) > 0
                    && let Some(d) = field
                        .parts
                        .iter()
                        .find(|d| d.contains(e.x, e.y, e.r + 100.))
                {
                    let (x, y) = (e.x + (d.x - e.x) * 0.008, e.y + (d.y - e.y) * 0.008);
                    if self.map.free(x, y, e.r) {
                        e.x = x;
                        e.y = y;
                    }
                }
                if field.contains(e.x, e.y, e.r) {
                    let mult = 1.
                        + 0.1
                            * p.physics
                                .hits
                                .get(&e.id)
                                .copied()
                                .unwrap_or_default()
                                .saturating_sub(1) as f32
                            * p.legend(3) as f32;
                    e.armored_hit(
                        now,
                        p.id,
                        damage * mult,
                        p.skill(24) as f32,
                        (0.5 * p.skill(42) as f32, "rift", p.id),
                        &mut self.journal,
                    );
                    if p.skill(43) > 0 {
                        if e.boss {
                            e.status.disorient_until = now + HZ / 4;
                        } else {
                            e.status.stun = now + HZ / 4;
                        }
                    }
                }
            }
            if critical {
                for u in &mut f.units {
                    if field.contains(u.x, u.y, 16.) {
                        u.hit(damage * 0.2, now, p.id, &mut self.journal);
                    }
                }
                for o in &mut self.objectives {
                    if o.critical && field.contains(o.x, o.y, o.r) {
                        self.journal
                            .damage_objective(now, "rift", p.id, p.id, o, damage * 0.1);
                    }
                }
                danger.push((field.owner, field.parts.clone(), damage * 0.2));
            }
            field.decay(
                &mut f.rifts,
                (2. + 0.5 * p.skill(17) as f32)
                    * (1. + p.skill(22) as f32)
                    * (1. + 2. * p.skill(81) as f32),
            );
        }
        // A split or erosion below the threshold invalidates an old warning.
        // Do not start a new deadline here; the next real damage pass does it.
        for rift in &mut f.rifts {
            if rift.size < f.critical {
                rift.danger_at = None;
            }
        }
        for e in &mut self.enemies {
            e.status.resonance = if pusher_hostile(e, now) && f.resonance.contains_key(&e.id) {
                0.1 * p.skill(41) as f32
            } else {
                0.
            };
        }
        for (owner, parts, damage) in danger {
            for player in self
                .players
                .values_mut()
                .filter(|v| parts.iter().any(|d| d.contains(v.x, v.y, R)))
            {
                let was_alive = player.hp > 0.;
                let amount = player.hit(now, damage);
                if amount > 0. {
                    self.journal.record(
                        now,
                        "friendly_player_hit",
                        owner,
                        player.id,
                        [player.x, player.y],
                        amount,
                    );
                    if was_alive && player.hp <= 0. {
                        self.journal.record(
                            now,
                            "down",
                            owner,
                            player.id,
                            [player.x, player.y],
                            0.,
                        );
                    }
                }
            }
        }
        self.spatial.rebuild(&self.enemies);
        #[cfg(test)]
        checkpoint!(5);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_handles_cache_eviction_and_restores_draw_order() {
        let fronts: Vec<_> = (0..10000)
            .map(|i| Front {
                id: i % 7,
                owner: 1,
                circle: i % 2 == 0,
                start: i,
                d: (i % 1024) as f32 * 0.125,
                width: i as f32 * 0.01,
                origin: [(i % 31) as f32, (i % 127) as f32],
                angle: (i % 103) as f32 * 0.01,
                ..Default::default()
            })
            .collect();
        let table = FrontTable::encode(&fronts.iter().collect::<Vec<_>>());
        assert_eq!(table.rows.len(), fronts.len());
        for (f, (a, b, start)) in fronts.iter().zip(table.rows) {
            assert_eq!(
                table.paths[a as usize],
                (f.id, f.owner, f.circle, f.origin, f.angle)
            );
            assert_eq!(table.sizes[b as usize], (f.d, f.width));
            assert_eq!(start, f.start);
        }
    }

    #[test]
    fn full_front_columns_keep_actual_visible_rows_and_order() {
        let mut g = Game::default();
        g.tick = 100;
        g.field.fronts = (0..64)
            .map(|i| Front {
                id: i % 7,
                owner: 1,
                circle: i % 2 == 0,
                start: if i == 33 { 101 } else { i },
                coincident: i == 17,
                d: (i % 5) as f32 * 0.125,
                width: i as f32 * 0.01,
                origin: [(i % 31) as f32, (i % 19) as f32],
                angle: (i % 3) as f32 * 0.01,
                ..Default::default()
            })
            .collect();
        let data = g.full_packet_wire(1, false, false, true, false, false, false);
        let reference: Value = serde_json::from_slice(&g.full_packet(1)).unwrap();
        assert_eq!(data[0], 9);
        let count = u32::from_le_bytes(data[1..5].try_into().unwrap()) as usize;
        assert_eq!(count, 62);
        let mut message: Value = serde_json::from_slice(&data[5 + 12 * count..]).unwrap();
        let table = &message["field"]["front_table"];
        let mut fronts = Vec::new();
        for i in 0..count {
            let read = |j| {
                let at = 5 + 4 * (j * count + i);
                u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
            };
            let path = &table["paths"][read(0) as usize];
            let size = &table["sizes"][read(1) as usize];
            fronts.push(
                json!({"start":read(2),"id":path[0],"owner":path[1],"circle":path[2],
                "origin":path[3],"angle":path[4],"d":size[0],"width":size[1]}),
            );
        }
        let field = message["field"].as_object_mut().unwrap();
        field.remove("front_table");
        field.insert("fronts".into(), json!(fronts));
        assert_eq!(message, reference);
    }

    #[test]
    fn aftershock_delta_spans_wrapped_queue() {
        let mut fields = VecDeque::with_capacity(8);
        let capacity = fields.capacity() as u32;
        let field = |born| Aftershock {
            source: born,
            end: born + AFTER_LIFE,
            pos: [0., 0.],
        };
        fields.extend((1..=capacity).map(field));
        fields.drain(..3);
        fields.extend((capacity + 1..=capacity + 3).map(field));
        assert!(!fields.as_slices().1.is_empty());
        for tick in [0, 5, capacity, capacity + 3] {
            let encoded = json!(Aftershock::since(&fields, tick));
            let ids: Vec<u32> = encoded
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["source"].as_u64().unwrap() as u32)
                .collect();
            assert_eq!(ids, (4.max(tick + 1)..=capacity + 3).collect::<Vec<_>>());
        }
    }

    #[test]
    fn binary_aftershock_columns_preserve_wrapped_queue_bits_and_order() {
        let field = |born| Aftershock {
            source: born ^ 0x80000000,
            end: born + AFTER_LIFE,
            pos: [born as f32 * -0.123, born as f32 * 0.456],
        };
        let mut fields = VecDeque::with_capacity(32);
        fields.extend((1..=32).map(field));
        fields.drain(..10);
        fields.extend((33..=42).map(field));
        assert!(!fields.as_slices().1.is_empty());
        for tick in [0, 15, 42] {
            let mut active = Aftershock::since(&fields, tick);
            let expected: Vec<_> = active
                .0
                .clone()
                .map(|a| [a.pos[0].to_bits(), a.pos[1].to_bits(), a.source, a.end])
                .collect();
            let mut bytes = vec![];
            active.binary_prefix(&mut bytes);
            if expected.len() < 12 {
                assert!(bytes.is_empty());
                assert_eq!(active.0.len(), expected.len());
                continue;
            }
            assert_eq!(active.0.len(), 0);
            assert_eq!(bytes[0], 7);
            let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!(word(1) as usize, expected.len());
            for (i, row) in expected.iter().enumerate() {
                for (col, value) in row.iter().enumerate() {
                    assert_eq!(word(5 + (col * expected.len() + i) * 4), *value);
                }
            }
        }
        assert_eq!(fields.len(), 32);
    }

    #[test]
    fn pusher_shop_width_range_and_recharge_have_actual_combat_effects() {
        let series = [
            [0.15, 0.30, 0.50, 0.85],
            [0.15, 0.25, 0.40, 0.65],
            [0.10, 0.20, 0.35, 0.60],
            [1., 2., 3., 4.],
        ];
        for (group, values) in series.iter().enumerate() {
            for (rarity, amount) in values.iter().enumerate() {
                for rank in [0, 1, 7] {
                    let owner = 7;
                    let mut g = crate::game::tests::room("campus", Mode::Sandbox, owner as usize);
                    g.enemies.clear();
                    g.map.rects.clear();
                    g.map.w = 10000.;
                    let id = group * 4 + rarity + 1;
                    if rank > 0 {
                        let key = format!("pusher.shop.{id:03}");
                        g.lab_level(1, owner, &key, rank, false).unwrap();
                    }
                    let b = *amount * rank as f32;
                    let p = g.players.get_mut(&owner).unwrap();
                    p.x = 1800.;
                    p.y = 2050.;
                    p.angle = 0.;
                    p.control.press = true;
                    if group <= 1 {
                        g.spawn("reptiloid", [2000., 2050.]).unwrap();
                        let e = &mut g.enemies[0];
                        e.hp = 10000.;
                        e.max_hp = 10000.;
                        if group == 0 {
                            // The deeper bow reaches farther sideways later in
                            // its travel. This body is in the +15% band only.
                            e.y += e.r + 109.;
                        } else {
                            e.x = 1800. + 430. + e.r + 30.;
                        }
                    }
                    g.tick = 1;
                    g.pusher();
                    let p = g.players.get_mut(&owner).unwrap();
                    p.control.press = false;
                    let cap = 4 + if group == 3 { b as usize } else { 0 };
                    assert_eq!(p.kit.stock, cap - 1);
                    let haste = 1. + if group == 2 { b } else { 0. };
                    let due = 1 + ((3 * HZ) as f32 / haste).ceil() as u32;
                    assert_eq!(p.charges, vec![due]);
                    if group <= 1 {
                        let front = &g.field.fronts[0];
                        let factor = if group == 0 { 1. + b } else { 1. };
                        let width = (58. + front.d * 0.16) * factor;
                        assert!((front.width - width).abs() < 0.001);
                        for tick in 2..=400 {
                            g.tick = tick;
                            g.pusher();
                        }
                        let hp = if rank > 0 { 9960. } else { 10000. };
                        assert_eq!(g.enemies[0].hp, hp);
                    } else {
                        for tick in [due - 1, due] {
                            g.tick = tick;
                            g.pusher();
                            let p = &g.players[&owner];
                            assert_eq!(p.kit.stock, cap - usize::from(tick < due));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn pusher_shop_rift_damage_and_area_use_actual_resonance_rupture() {
        for group in [0, 1] {
            for (rarity, amount) in [0.15, 0.30, 0.50, 0.85].iter().enumerate() {
                for rank in [0, 1, 7] {
                    let owner = 7;
                    let mut g = crate::game::tests::room("campus", Mode::Sandbox, owner as usize);
                    g.enemies.clear();
                    g.map.rects.clear();
                    let id = 17 + group * 4 + rarity;
                    if rank > 0 {
                        let key = format!("pusher.shop.{id:03}");
                        g.lab_level(1, owner, &key, rank, false).unwrap();
                    }
                    let p = g.players.get_mut(&owner).unwrap();
                    p.x = 1800.;
                    p.y = 2050.;
                    p.angle = 0.;
                    p.control.press = true;
                    g.spawn("reptiloid", [2000., 2050.]).unwrap();
                    let e = &mut g.enemies[0];
                    e.hp = 10000.;
                    e.max_hp = 10000.;
                    let id = e.id;
                    g.field.resonance.insert(id, (7, 12 * HZ));
                    let b = *amount * rank as f32;
                    for tick in 1..=64 {
                        g.tick = tick;
                        g.pusher();
                        g.players.get_mut(&owner).unwrap().control.press = false;
                        if g.field.rifts.is_empty() {
                            continue;
                        }
                        let size = 1. + if group == 1 { b } else { 0. };
                        let radius = 100. * size.sqrt();
                        let event = g.journal.events.iter().find(|e| e.kind == "rift").unwrap();
                        assert!((event.amount - radius).abs() < 0.002);
                        let factor = if group == 0 { 1. + b } else { 1. };
                        let raw = 30. * (1. + 0.1 * (size - 1.)) * factor;
                        assert!((10000. - g.enemies[0].hp - 40. - raw / HZ as f32).abs() < 0.001);
                        break;
                    }
                    assert!(!g.field.rifts.is_empty());
                }
            }
        }
    }

    #[test]
    fn pusher_reflection_and_reflected_echo_use_real_fronts_and_hits() {
        for (reflect, extra, echo, reflected_echo) in [
            (false, 0, false, false),
            (true, 0, false, false),
            (true, 2, false, false),
            (true, 0, true, false),
            (true, 0, true, true),
        ] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            let c = g.map.cell;
            for x in [1660., 1900.] {
                g.map.rects.push([x / c, 1800. / c, 20. / c, 500. / c]);
            }
            if reflect {
                g.lab_level(1, 7, "pusher.wave.010", 1, false).unwrap();
            }
            if extra > 0 {
                g.lab_level(1, 7, "pusher.wave.011", extra, false).unwrap();
            }
            if echo {
                g.lab_level(1, 7, "pusher.wave.007", 1, false).unwrap();
            }
            if reflected_echo {
                g.lab_level(1, 7, "pusher.wave.014", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.press = true;
            g.spawn("reptiloid", [1720., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].max_hp = 10000.;
            let mut max_bounces = 0;
            let mut reflected_copies = BTreeSet::new();
            for tick in 1..=240 {
                g.tick = tick;
                g.pusher();
                g.players.get_mut(&7).unwrap().control.press = false;
                for w in &g.field.fronts {
                    if !w.echo {
                        max_bounces = max_bounces.max(w.bounces);
                        let expected = 40. * 0.7_f32.powi(w.bounces as i32);
                        assert!((w.power - expected).abs() < 0.001);
                    } else if w.start > tick && w.bounces > 0 {
                        reflected_copies.insert(w.start);
                    }
                }
            }
            assert_eq!(max_bounces, u32::from(reflect) + extra);
            assert_eq!(reflected_copies.len(), usize::from(reflected_echo));
            let loss = if !reflect {
                0.
            } else if !echo {
                28.
            } else if reflected_echo {
                28. + 9.8 + 9.8
            } else {
                28. + 9.8
            };
            assert!((10000. - g.enemies[0].hp - loss).abs() < 0.004);
        }
    }

    #[test]
    fn pusher_resonance_threshold_duration_and_rupture_area_are_real() {
        let cases = [(0, 0, false), (1, 1, false), (3, 2, true), (5, 3, true)];
        for (threshold, duration, double) in cases {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            for (id, rank) in [(15, threshold), (16, duration), (21, u32::from(double))] {
                if rank > 0 {
                    let key = format!("pusher.wave.{id:03}");
                    g.lab_level(1, 7, &key, rank, false).unwrap();
                }
            }
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].max_hp = 10000.;
            let id = g.enemies[0].id;
            for n in 1..=8 - threshold {
                g.tick = n;
                let front = Front::new(10000 + n, 7, [2000., 2050.], 0., n, 40.);
                g.field.fronts.push(front);
                g.pusher();
                if n < 8 - threshold {
                    assert_eq!(g.field.resonance[&id], (n, n + (12 + 5 * duration) * HZ));
                    assert!(g.field.rifts.is_empty());
                } else {
                    assert!(!g.field.resonance.contains_key(&id));
                    let event = g.journal.events.iter().find(|e| e.kind == "rift").unwrap();
                    let radius = if double { 100. * 2_f32.sqrt() } else { 100. };
                    assert!((event.amount - radius).abs() < 0.001);
                    assert_eq!(g.field.rifts.len(), 1);
                }
            }
        }
        for rank in [0, 1, 3] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.016", rank, false).unwrap();
            }
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            let id = g.enemies[0].id;
            g.tick = 1;
            let front = Front::new(10000, 7, [2000., 2050.], 0., 1, 40.);
            g.field.fronts.push(front);
            g.pusher();
            g.field.fronts.clear();
            let due = 1 + (12 + 5 * rank) * HZ;
            g.tick = due - 1;
            g.pusher();
            assert!(g.field.resonance.contains_key(&id));
            g.tick = due;
            g.pusher();
            assert!(!g.field.resonance.contains_key(&id));
        }
    }

    #[test]
    fn pusher_rift_lifetime_growth_armor_and_attraction_are_actual() {
        for (duration, double) in [(0, false), (1, false), (5, false), (0, true), (3, true)] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if duration > 0 {
                g.lab_level(1, 7, "pusher.wave.017", duration, false)
                    .unwrap();
            }
            if double {
                g.lab_level(1, 7, "pusher.wave.022", 1, false).unwrap();
            }
            let disk = Disk {
                x: 2000.,
                y: 2050.,
                r: 100.,
            };
            Rift::insert(&mut g.field.rifts, disk, 7);
            let seconds = (2. + 0.5 * duration as f32) * if double { 2. } else { 1. };
            let mut ticks = 0;
            while !g.field.rifts.is_empty() && ticks < 20 * HZ {
                ticks += 1;
                g.tick = ticks;
                g.pusher();
            }
            assert!(ticks.abs_diff((seconds * HZ as f32) as u32) <= 1);
        }

        for (growth, pierce, pull) in [(0, false, false), (1, false, false), (5, true, true)] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if growth > 0 {
                g.lab_level(1, 7, "pusher.wave.019", growth, false).unwrap();
            }
            if pierce {
                g.lab_level(1, 7, "pusher.wave.024", 1, false).unwrap();
            }
            if pull {
                g.lab_level(1, 7, "pusher.wave.023", 1, false).unwrap();
            }
            let disk = Disk {
                x: 2000.,
                y: 2050.,
                r: 200.,
            };
            Rift::insert(&mut g.field.rifts, disk, 7);
            g.spawn("reptiloid", [2100., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].max_hp = 10000.;
            g.enemies[0].motion.armor = Some(100.);
            g.spawn("reptiloid", [2280., 2050.]).unwrap();
            g.tick = 1;
            g.pusher();
            let raw = 30. * (1. + 3. * (0.1 + 0.05 * growth as f32));
            let wanted = raw / HZ as f32 * if pierce { 1. } else { 0.5 };
            assert!((10000. - g.enemies[0].hp - wanted).abs() < 0.001);
            assert_eq!(g.enemies[1].x < 2280., pull);
        }
    }

    #[test]
    fn pusher_rift_merger_spread_and_critical_threshold_apply_in_combat() {
        for rank in [0, 1, 3, 5] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.018", rank, false).unwrap();
            }
            let disk = Disk {
                x: 1800.,
                y: 2050.,
                r: 100.,
            };
            Rift::insert(&mut g.field.rifts, disk, 7);
            let gap = if rank > 0 {
                16. * rank as f32 - 4.
            } else {
                12.
            };
            let x = 2000. + gap;
            g.spawn("reptiloid", [x, 2050.]).unwrap();
            let id = g.enemies[0].id;
            g.enemies[0].hp = 10000.;
            g.field.resonance.insert(id, (7, 12 * HZ));
            g.tick = 1;
            let w = Front::new(10000, 7, [x, 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            let event = g.journal.events.iter().find(|e| e.kind == "rift").unwrap();
            let expected = 100. + if rank > 0 { gap / 2. + 0.01 } else { 0. };
            assert!((event.amount - expected).abs() < 0.001);
        }

        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.020", 1, false).unwrap();
            }
            for y in [2050., 2190., 2300.] {
                g.spawn("reptiloid", [2000., y]).unwrap();
            }
            let id = g.enemies[0].id;
            g.enemies[0].hp = 10000.;
            g.field.resonance.insert(id, (7, 12 * HZ));
            g.tick = 1;
            for _ in 0..2 {
                let w = Front::new(10000, 7, [2000., 2050.], 0., 1, 40.);
                g.field.fronts.push(w);
            }
            g.pusher();
            let near = g.enemies[1].id;
            let far = g.enemies[2].id;
            let near_level = g.field.resonance.get(&near).map(|v| v.0);
            assert_eq!(near_level, learned.then_some(1));
            assert!(!g.field.resonance.contains_key(&far));
        }

        for (learned, size) in [(false, 90.), (true, 70.), (true, 100.)] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.025", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 2000.;
            p.y = 2050.;
            let hp = p.hp;
            let disk = Disk {
                x: p.x,
                y: p.y,
                r: 100. * f32::sqrt(size),
            };
            Rift::insert(&mut g.field.rifts, disk, 7);
            g.tick = 1;
            g.pusher();
            assert_eq!(g.field.critical, if learned { 80. } else { 64. });
            assert_eq!(g.players[&7].hp, hp);
            assert_eq!(
                g.field.rifts[0].danger_at,
                (!learned || size >= 80.).then_some(1 + HZ / 2)
            );
            for t in 2..=1 + HZ / 2 {
                g.tick = t;
                g.pusher();
                assert_eq!(
                    g.players[&7].hp < hp,
                    t == 1 + HZ / 2 && (!learned || size >= 80.)
                );
            }
        }
    }

    #[test]
    fn pusher_push_and_pull_ranks_move_real_targets_and_wall_collision_bounces() {
        let cases = [
            (false, false, 0),
            (true, false, 0),
            (true, false, 3),
            (false, true, 0),
            (false, true, 3),
        ];
        for (push, pull, rank) in cases {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if push {
                g.lab_level(1, 7, "pusher.wave.026", 1, false).unwrap();
                if rank > 0 {
                    g.lab_level(1, 7, "pusher.wave.027", rank, false).unwrap();
                }
            }
            if pull {
                g.lab_level(1, 7, "pusher.wave.028", 1, false).unwrap();
                if rank > 0 {
                    g.lab_level(1, 7, "pusher.wave.029", rank, false).unwrap();
                }
            }
            g.spawn("reptiloid", [2010., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            let w = Front::new(10000, 7, [2000., 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            let dx = if push {
                190. * (1. + 0.2 * rank as f32) / HZ as f32
            } else if pull {
                -210. * (1. + 0.2 * rank as f32) / HZ as f32
            } else {
                0.
            };
            assert!((g.enemies[0].x - 2010. - dx).abs() < 0.001);
            assert_eq!(g.enemies[0].hp, 9960.);
        }
        for (impact, bounce) in [(false, false), (true, false), (true, true)] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            let c = g.map.cell;
            g.map.rects.push([2100. / c, 1800. / c, 20. / c, 500. / c]);
            g.lab_level(1, 7, "pusher.wave.026", 1, false).unwrap();
            if impact {
                g.lab_level(1, 7, "pusher.wave.030", 1, false).unwrap();
            }
            if bounce {
                g.lab_level(1, 7, "pusher.wave.035", 1, false).unwrap();
            }
            g.spawn("reptiloid", [2050., 2050.]).unwrap();
            let x = 2100. - g.enemies[0].r - 1.;
            g.enemies[0].x = x;
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            let w = Front::new(10000, 7, [x - 10., 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            assert_eq!(g.enemies[0].x, x);
            assert_eq!(g.enemies[0].hp, if impact { 9940. } else { 9960. });
            g.tick = 2;
            g.pusher();
            assert_eq!(g.enemies[0].x < x, bounce);
        }
    }

    #[test]
    fn real_campaign_routes_recover_from_a_push_at_every_gate() {
        for map in ["campus", "complex", "twin"] {
            let gates = maps().remove(map).unwrap().esp;
            for gate in gates {
                let mut g = crate::game::tests::room(map, Mode::Sandbox, 7);
                g.enemies.clear();
                g.lab_level(1, 7, "pusher.wave.026", 1, false).unwrap();
                g.mode = Mode::Campaign;
                g.run.difficulty = 1;
                g.objectives.clear();
                g.setup_objectives();
                let index = campaign::roster()
                    .iter()
                    .position(|t| t.key == "reptiloid")
                    .unwrap();
                g.spawn_profile(index, gate);
                let radius = g.enemies[0].r;
                let angle = (0..16)
                    .map(|j| j as f32 * std::f32::consts::TAU / 16.)
                    .find(|&a| {
                        g.map
                            .free(gate[0] - 10. * a.cos(), gate[1] - 10. * a.sin(), 1.)
                            && g.map
                                .free(gate[0] + 4. * a.cos(), gate[1] + 4. * a.sin(), radius)
                    })
                    .unwrap_or_else(|| {
                        panic!("{map}: gate {gate:?} has no legal impulse direction")
                    });
                g.tick = 1;
                let origin = [gate[0] - 10. * angle.cos(), gate[1] - 10. * angle.sin()];
                g.field
                    .fronts
                    .push(Front::new(10000, 7, origin, angle, 1, 40.));
                g.pusher();
                let e = &g.enemies[0];
                assert!((e.x - gate[0]).hypot(e.y - gate[1]) > 0.1, "{map} {gate:?}");
                assert!(g.map.free(e.x, e.y, e.r));
                let id = e.id;
                g.field.fronts.clear();
                // Isolate map navigation after the real impulse; no player
                // is available to distract an enemy from its objective.
                for p in g.players.values_mut() {
                    p.hp = 0.;
                }
                let mut hit = false;
                for t in 2..180 * HZ {
                    g.tick = t;
                    g.act_mobs();
                    let e = &g.enemies[0];
                    assert!(g.map.free(e.x, e.y, e.r), "{map} {gate:?}");
                    if g.journal
                        .events
                        .back()
                        .is_some_and(|e| e.kind == "objective_hit" && e.actor == id)
                    {
                        hit = true;
                        break;
                    }
                }
                assert!(
                    hit,
                    "{map} gate {gate:?} stalled at {:?}",
                    [g.enemies[0].x, g.enemies[0].y]
                );
            }
        }
    }

    #[test]
    fn pusher_collision_damage_bowling_and_resonance_have_real_targets() {
        for (impact, rank, bowling, large, mark) in [
            (false, 0, false, false, false),
            (true, 0, false, false, false),
            (true, 3, false, false, false),
            (true, 0, true, false, true),
            (true, 1, false, true, true),
        ] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            g.lab_level(1, 7, "pusher.wave.026", 1, false).unwrap();
            for (id, level) in [
                (31, u32::from(impact)),
                (32, rank),
                (34, u32::from(bowling)),
                (36, u32::from(large)),
                (37, u32::from(mark)),
            ] {
                if level > 0 {
                    let key = format!("pusher.wave.{id:03}");
                    g.lab_level(1, 7, &key, level, false).unwrap();
                }
            }
            g.spawn("reptiloid", [2010., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].r = if large { 25. } else { 20. };
            g.spawn("reptiloid", [2051., 2050.]).unwrap();
            g.enemies[1].hp = 10000.;
            let second = 2011. + g.enemies[0].r + g.enemies[1].r;
            g.enemies[1].x = second;
            g.tick = 1;
            let w = Front::new(10000, 7, [2000., 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            let damage = if impact {
                20. * (1. + 0.25 * rank as f32) * if large { 3. } else { 1. }
            } else {
                0.
            };
            assert_eq!(g.enemies[0].hp, 9960. - damage);
            assert_eq!(g.enemies[1].hp, 10000. - damage);
            let a = g.enemies[0].id;
            let b = g.enemies[1].id;
            assert_eq!(g.field.resonance[&a].0, 1);
            assert_eq!(g.field.resonance.get(&b).map(|v| v.0), mark.then_some(1));
            g.field.fronts.clear();
            g.tick = 2;
            g.pusher();
            assert_eq!(g.enemies[1].x > second, bowling);
        }
    }

    #[test]
    fn pusher_singularity_area_force_duration_and_damage_use_real_targets() {
        for rank in [0, 1, 3, 5] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            for id in [49, 50, 51, 52] {
                if rank > 0 {
                    let key = format!("pusher.wave.{id:03}");
                    g.lab_level(1, 7, &key, rank, false).unwrap();
                }
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.cursor = 200.;
            p.secondary = true;
            g.spawn("reptiloid", [2100., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].max_hp = 10000.;
            g.tick = 1;
            g.pusher();
            let q = g.field.pull.as_ref().unwrap();
            assert!((q.r - 220. * (1. + 0.3 * rank as f32).sqrt()).abs() < 0.001);
            assert_eq!(q.end, 1 + (5 + rank) * HZ);
            let due = q.end;
            let expected = 180. * (1. + 0.3 * rank as f32) / HZ as f32;
            assert!((2100. - g.enemies[0].x - expected).abs() < 0.001);
            for t in 2..=HZ {
                g.tick = t;
                g.pusher();
            }
            assert_eq!(g.enemies[0].hp, 10000. - 10. * rank as f32);
            g.tick = due - 1;
            g.pusher();
            assert!(g.field.pull.is_some());
            g.tick = due;
            g.pusher();
            assert!(g.field.pull.is_none());
        }
    }

    #[test]
    fn pusher_singularity_marks_collapses_and_changes_area_for_live_targets() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                for id in [53, 55, 56, 57] {
                    let key = format!("pusher.wave.{id:03}");
                    g.lab_level(1, 7, &key, 1, false).unwrap();
                }
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.cursor = 200.;
            p.secondary = true;
            for x in [2060., 2120., 2400.] {
                g.spawn("reptiloid", [x, 2050.]).unwrap();
            }
            for e in &mut g.enemies {
                e.hp = 10000.;
                e.max_hp = 10000.;
            }
            g.tick = 1;
            g.pusher();
            let radius = 220. * if learned { 1.1_f32.sqrt() } else { 1. };
            assert!((g.field.pull.as_ref().unwrap().r - radius).abs() < 0.001);
            let force = 180. * if learned { 2. - 60. / radius } else { 1. };
            assert!((2060. - g.enemies[0].x - force / HZ as f32).abs() < 0.001);
            let id = g.enemies[0].id;
            g.enemies[1].hp = 0.;
            for t in 2..=HZ {
                g.tick = t;
                g.pusher();
            }
            let radius = 220. * if learned { 1.05_f32.sqrt() } else { 1. };
            assert!((g.field.pull.as_ref().unwrap().r - radius).abs() < 0.001);
            let level = g.field.resonance.get(&id).map(|v| v.0);
            assert_eq!(level, learned.then_some(1));
            assert_eq!(g.enemies[2].x, 2400.);
            let end = g.field.pull.as_ref().unwrap().end;
            g.tick = end;
            g.pusher();
            assert!(g.field.pull.is_none());
            assert_eq!(g.enemies[0].hp, if learned { 9880. } else { 10000. });
            assert_eq!(g.enemies[2].hp, 10000.);
            let level = g.field.resonance.get(&id).map(|v| v.0);
            assert_eq!(level, learned.then_some(1));
        }
    }

    #[test]
    fn pusher_secondary_shift_reserves_are_independent_and_report_actual_stock() {
        for rank in [0, 1, 2, 3] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.054", rank, false).unwrap();
                g.lab_level(1, 7, "pusher.wave.062", rank, false).unwrap();
            }
            for tick in 1..=5 {
                g.tick = tick;
                let p = g.players.get_mut(&7).unwrap();
                p.secondary = true;
                p.shift = true;
                let prior = p.boost_until;
                g.pusher();
                let p = g.players.get_mut(&7).unwrap();
                assert_eq!(p.boost_until > prior, tick <= 1 + rank);
                let stock = (rank > 0).then_some([(1 + rank).saturating_sub(tick), 1 + rank]);
                p.read_gauges(tick);
                assert_eq!(p.gauges.alt_stock, stock);
                assert_eq!(p.gauges.shift_stock, stock);
                assert_eq!(p.gauges.alt[1], 1 + p.ability_ticks(false));
                assert_eq!(p.gauges.shift[1], 1 + p.ability_ticks(true));
                if rank > 0 {
                    let spent = tick.min(rank + 1);
                    for (shift, bars) in [(false, &p.gauges.alt_bars), (true, &p.gauges.shift_bars)]
                    {
                        assert_eq!(bars.len(), spent as usize);
                        for (i, bar) in bars.iter().enumerate() {
                            let start = 1 + i as u32;
                            assert_eq!(*bar, [start, start + p.ability_ticks(shift)]);
                        }
                    }
                }
            }
            let alt_due = g.players[&7].secondary_until;
            let shift_due = g.players[&7].shift_until;
            for (shift, due) in [(true, shift_due), (false, alt_due)] {
                for t in [due - 1, due, due + 1] {
                    g.tick = t;
                    let p = g.players.get_mut(&7).unwrap();
                    let previous = if shift {
                        p.boost_until
                    } else {
                        g.field.pull.as_ref().map_or(0, |q| q.end)
                    };
                    if shift {
                        p.shift = true;
                    } else {
                        p.secondary = true;
                    }
                    g.pusher();
                    let current = if shift {
                        g.players[&7].boost_until
                    } else {
                        g.field.pull.as_ref().map_or(0, |q| q.end)
                    };
                    assert_eq!(current > previous, t == due || t == due + 1 && rank > 0);
                }
            }
        }
    }

    #[test]
    fn pusher_collision_stun_probability_and_neighbor_attraction_use_real_impulses() {
        for rank in [0, 1, 3, 5] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            g.lab_level(1, 7, "pusher.wave.031", 1, false).unwrap();
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.033", rank, false).unwrap();
            }
            let mut stunned = 0;
            for t in 1..=500 {
                g.enemies.clear();
                g.spawn("reptiloid", [2000., 2050.]).unwrap();
                g.spawn("reptiloid", [2040., 2050.]).unwrap();
                let a = g.enemies[0].r;
                let b = g.enemies[1].r;
                g.enemies[1].x = 2001. + a + b;
                for e in &mut g.enemies {
                    e.hp = 10000.;
                }
                let id = g.enemies[0].id;
                let force = Impulse {
                    vx: 190.,
                    vy: 0.,
                    source: 10000 + t,
                    end: t + HZ / 2,
                    previous: id,
                };
                let p = g.players.get_mut(&7).unwrap();
                p.physics.forces.insert(id, force);
                g.tick = t;
                g.pusher();
                for e in &g.enemies {
                    assert_eq!(e.hp, 9980.);
                    if e.status.stun > t {
                        stunned += 1;
                        assert_eq!(e.status.stun, t + HZ / 3);
                    }
                }
            }
            assert!((stunned as f32 / 1000. - 0.1 * rank as f32).abs() < 0.05);
        }
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            g.lab_level(1, 7, "pusher.wave.026", 1, false).unwrap();
            if learned {
                g.lab_level(1, 7, "pusher.wave.038", 1, false).unwrap();
            }
            for x in [2010., 2140., 2400.] {
                g.spawn("reptiloid", [x, 2050.]).unwrap();
                g.enemies.last_mut().unwrap().hp = 10000.;
            }
            g.tick = 1;
            let w = Front::new(10000, 7, [2000., 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            assert_eq!(g.enemies[1].x < 2140., learned);
            assert_eq!(g.enemies[2].x, 2400.);
        }
    }

    #[test]
    fn pusher_slow_and_resonance_damage_apply_to_movement_and_allied_hits() {
        for rank in [0, 1, 3, 5] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            for id in [39, 41] {
                if rank > 0 {
                    let key = format!("pusher.wave.{id:03}");
                    g.lab_level(1, 7, &key, rank, false).unwrap();
                }
            }
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            let w = Front::new(10000, 7, [2000., 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            let e = &g.enemies[0];
            let expiry = if rank > 0 { 1 + 2 * HZ } else { 0 };
            assert_eq!(e.status.slow_until, expiry);
            let expected = 1. - 0.1 * rank as f32;
            assert!((e.status.speed(2) - expected).abs() < 0.001);
            assert_eq!(e.status.speed(1 + 2 * HZ), 1.);
            let hp = e.hp;
            g.enemies[0].impact(1, 2, 100., &mut g.journal);
            assert!((hp - g.enemies[0].hp - 100. * (1. + 0.1 * rank as f32)).abs() < 0.001);
            g.field.fronts.clear();
            g.tick = 1 + 12 * HZ;
            g.pusher();
            let hp = g.enemies[0].hp;
            g.enemies[0].impact(g.tick, 2, 100., &mut g.journal);
            assert_eq!(hp - g.enemies[0].hp, 100.);
        }
    }

    #[test]
    fn pusher_rift_shield_rank_and_recharge_are_measured_at_real_hits() {
        for rank in [0, 1, 3, 5] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            for id in [42, 45] {
                if rank > 0 {
                    let key = format!("pusher.wave.{id:03}");
                    g.lab_level(1, 7, &key, rank, false).unwrap();
                }
            }
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].max_hp = 10000.;
            let id = g.enemies[0].id;
            g.field.resonance.insert(id, (7, 12 * HZ));
            g.players.get_mut(&7).unwrap().charges = vec![193, 205];
            g.tick = 1;
            let w = Front::new(10000, 7, [2000., 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            let due = 193 - (6.4 * rank as f32).round() as u32;
            assert_eq!(g.players[&7].charges, vec![due, 205]);
            g.field.fronts.clear();
            g.field.rifts.clear();
            let disk = Disk {
                x: 2000.,
                y: 2050.,
                r: 100.,
            };
            Rift::insert(&mut g.field.rifts, disk, 7);
            g.enemies[0].protection.shield = 100.;
            let hp = g.enemies[0].hp;
            g.tick = 2;
            g.pusher();
            assert_eq!(g.enemies[0].hp, hp);
            let expected = 30. / HZ as f32 * (1. + 0.5 * rank as f32);
            assert!((100. - g.enemies[0].protection.shield - expected).abs() < 0.001);
            assert_eq!(g.players[&7].charges, vec![due, 205]);
        }
    }

    #[test]
    fn pusher_charge_saving_and_kill_refunds_process_actual_attacks() {
        for rank in [0, 1, 3, 5] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.044", rank, false).unwrap();
            }
            let mut saved = 0;
            for t in 1..=1000 {
                let p = g.players.get_mut(&7).unwrap();
                p.control.press = true;
                p.control.cadence = 0.;
                p.charges.clear();
                g.tick = t;
                g.field.fronts.clear();
                g.pusher();
                assert_eq!(g.field.fronts.len(), 1);
                saved += usize::from(g.players[&7].charges.is_empty());
            }
            assert!((saved as f32 / 1000. - 0.1 * rank as f32).abs() < 0.05);
        }
        for rank in [0, 1, 2, 3] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.046", rank, false).unwrap();
            }
            g.players.get_mut(&7).unwrap().charges = vec![193, 194, 195, 196];
            for t in 1..=10 {
                g.enemies.clear();
                g.spawn("reptiloid", [2000., 2050.]).unwrap();
                g.enemies[0].hp = 1.;
                g.field.fronts.clear();
                let w = Front::new(10000 + t, 7, [2000., 2050.], 0., t, 40.);
                g.field.fronts.push(w);
                g.tick = t;
                g.pusher();
                assert_eq!(g.enemies[0].hp, 0.);
                g.after_combat();
                let expected = if t < 10 { 4 } else { 4 - rank as usize };
                assert_eq!(g.players[&7].charges.len(), expected);
            }
        }
    }

    #[test]
    fn pusher_last_charge_and_extra_reserve_do_not_recur() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.047", 1, false).unwrap();
                g.lab_level(1, 7, "pusher.wave.048", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.charges = vec![193, 194, 195];
            p.control.press = true;
            g.tick = 1;
            g.pusher();
            assert_eq!(g.field.fronts.len(), if learned { 4 } else { 1 });
            let p = g.players.get_mut(&7).unwrap();
            p.control.press = false;
            p.charges.sort_unstable();
            g.field.fronts.clear();
            g.tick = 195;
            g.pusher();
            let p = g.players.get_mut(&7).unwrap();
            assert_eq!(p.kit.stock, if learned { 5 } else { 4 });
            p.control.press = true;
            g.tick += 1;
            g.pusher();
            let p = g.players.get_mut(&7).unwrap();
            assert_eq!(p.charges.len(), usize::from(!learned));
            p.control.press = false;
            g.tick += 1;
            g.pusher();
            assert_eq!(g.players[&7].kit.stock, if learned { 4 } else { 3 });
        }
    }

    #[test]
    fn pusher_shift_kick_duration_barrier_and_persistence_drive_real_movement() {
        let cases = [
            (0, false, false),
            (1, false, false),
            (3, true, false),
            (5, true, true),
        ];
        for (rank, extra, persist) in cases {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            for id in [58, 59, 60] {
                if rank > 0 {
                    let key = format!("pusher.wave.{id:03}");
                    g.lab_level(1, 7, &key, rank, false).unwrap();
                }
            }
            if extra {
                g.lab_level(1, 7, "pusher.wave.001", 2, false).unwrap();
                g.lab_level(1, 7, "pusher.wave.063", 1, false).unwrap();
            }
            if persist {
                g.lab_level(1, 7, "pusher.wave.064", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.shift = true;
            p.control.press = true;
            g.tick = 1;
            g.pusher();
            let p = g.players.get_mut(&7).unwrap();
            p.control.press = false;
            let kick = 7. * (1. + 0.25 * rank as f32) * if extra { 3. } else { 1. };
            assert_eq!(p.control.kick, [-kick, 0.]);
            assert_eq!(p.boost_until, 1 + (3 + rank) * HZ);
            let due = p.boost_until;
            assert_eq!(p.protection.shield, 30. * rank as f32);
            g.tick = 2;
            g.abilities();
            let p = &g.players[&7];
            let wanted = kick.min(3. * SPEED[6] / HZ as f32);
            assert!((1800. - p.x - wanted).abs() < 0.001);
            let remaining = kick * if persist { 1. } else { 0.96 };
            assert!((p.control.kick[0] + remaining).abs() < 0.001);
            g.tick = due;
            g.abilities();
            assert_eq!(g.players[&7].control.kick, [0., 0.]);
        }
    }

    #[test]
    fn pusher_motion_power_scales_actual_hits_and_interception_reflects_or_heals() {
        for (learned, kick) in [(false, 0.), (true, 0.), (true, 5.5), (true, 12.)] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.065", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.kick = [-kick, 0.];
            p.boost_until = HZ;
            p.control.press = true;
            g.spawn("reptiloid", [1810., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            g.pusher();
            let expected = 40.
                * if learned {
                    1. + (kick / 11.).min(1.)
                } else {
                    1.
                };
            assert_eq!(10000. - g.enemies[0].hp, expected);
        }

        for (rank, open, reflect, heal, shift) in [
            (0, false, false, false, false),
            (0, true, false, false, false),
            (1, true, false, false, false),
            (3, true, true, false, false),
            (5, true, false, true, false),
            (0, false, false, false, true),
        ] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if open {
                g.lab_level(1, 7, "pusher.wave.066", 1, false).unwrap();
            }
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.067", rank, false).unwrap();
            }
            if reflect {
                g.lab_level(1, 7, "pusher.wave.068", 1, false).unwrap();
            }
            if heal {
                g.lab_level(1, 7, "pusher.wave.069", 1, false).unwrap();
            }
            if shift {
                g.lab_level(1, 7, "pusher.wave.061", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.max_hp = 10000;
            p.hp = 10.;
            p.boost_until = if shift { HZ } else { 0 };
            for i in 0..1000 {
                g.bullets.push(Bullet {
                    id: 10000 + i,
                    owner: 999,
                    kind: "hostile",
                    x: 2005.,
                    y: 2050.,
                    r: 4.,
                    vx: -100.,
                    vy: 0.,
                    expires: HZ,
                    flight: Default::default(),
                    ignore: None,
                });
            }
            g.tick = 1;
            let w = Front::new(9999, 7, [2000., 2050.], 0., 1, 40.);
            g.field.fronts.push(w);
            g.pusher();
            let remaining = g.bullets.iter().filter(|b| b.kind == "hostile").count();
            let removed = 1000 - remaining;
            if shift {
                assert_eq!(removed, 1000);
            } else if open {
                let chance = 0.25 + 0.1 * rank as f32;
                assert!((removed as f32 / 1000. - chance).abs() < 0.05);
            } else {
                assert_eq!(removed, 0);
            }
            let reflected = g.bullets.iter().filter(|b| b.kind == "reflected").count();
            assert_eq!(reflected, if reflect || shift { removed } else { 0 });
            assert!(
                g.bullets
                    .iter()
                    .filter(|b| b.kind == "reflected")
                    .all(|b| { b.owner == 7 && b.vx == 100. && b.flight.power == 4. })
            );
            let expected_hp = 10. + if heal { 2. * removed as f32 } else { 0. };
            assert_eq!(g.players[&7].hp, expected_hp);
            g.tick = 2;
            g.pusher();
            let survivors = g.bullets.iter().filter(|b| b.kind == "hostile").count();
            assert_eq!(survivors, remaining);
        }
    }

    #[test]
    fn all_teachers_resume_their_own_movement_after_real_pusher_wall_compression() {
        let mut rows = vec![];
        for (i, profile) in campaign::roster().iter().take(9).enumerate() {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            let cell = g.map.cell;
            // A vertical, solid obstacle with clear room on its right.
            g.map
                .rects
                .push([1700. / cell, 1700. / cell, 40. / cell, 700. / cell]);
            for p in g.players.values_mut() {
                p.x = 3000.;
                p.y = 2450.;
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 2150.;
            p.y = 2050.;
            p.angle = PI;
            p.control.cursor = 394.;
            p.secondary = true;
            g.wave = 4 * (i as u32 + 1);
            let start = [1740. + profile.radius() + 40., 2050.];
            g.spawn_profile(i, start);
            g.enemies[0].hp = 100000.;
            g.enemies[0].max_hp = 100000.;
            let id = g.enemies[0].id;
            let radius = g.enemies[0].r;
            for t in 1..=64 {
                g.tick = t;
                g.pusher();
                let e = &g.enemies[0];
                assert!(g.map.free(e.x, e.y, radius));
            }
            let pin = [g.enemies[0].x, g.enemies[0].y];
            assert!(start[0] - pin[0] >= 25., "{} did not compress", profile.key);
            assert!(pin[0] >= 1740. + radius && pin[0] <= 1744. + radius);
            let deadline = g.field.pull.as_ref().unwrap().end;
            assert_eq!(deadline, 1 + 5 * HZ);
            let mut during = 0.;
            let mut after = 0.;
            let mut farthest = 0.0_f32;
            for t in 65..=deadline + 6 * HZ {
                g.tick = t;
                let old = [g.enemies[0].x, g.enemies[0].y];
                g.campaign_attacks();
                let e = &g.enemies[0];
                let own = (e.x - old[0]).hypot(e.y - old[1]);
                if t < deadline {
                    during += own;
                } else if t > deadline {
                    after += own;
                    farthest = farthest.max((e.x - pin[0]).hypot(e.y - pin[1]));
                }
                g.pusher();
                let e = &g.enemies[0];
                assert_eq!(e.id, id);
                assert!(e.hp > 0. && g.map.free(e.x, e.y, radius));
            }
            assert!(g.field.pull.is_none());
            assert!(during > 0., "{} immobilized during pull", profile.key);
            assert!(
                after > 25. && farthest > 25.,
                "{} did not resume",
                profile.key
            );
            rows.push(json!({"teacher":profile.key,"start":start,"compressed":pin,
                "pull_until":deadline,"own_motion_during":during,"own_motion_after":after,
                "max_escape_distance":farthest}));
        }
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("teacher-pusher-compression.json"),
                serde_json::to_string_pretty(&rows).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn pusher_disorientation_stuns_mobs_and_weakens_boss_hits_without_stopping_ai() {
        let mut stride = vec![];
        let mut losses = vec![];
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.043", 1, false).unwrap();
            }
            for p in g.players.values_mut() {
                p.x = 1450.;
                p.y = 1800.;
            }
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.max_hp = 10000;
            p.hp = 10000.;
            g.wave = 4;
            let idx = campaign::roster()
                .iter()
                .position(|t| t.key == "shizik")
                .unwrap();
            g.spawn_profile(idx, [2200., 2050.]);
            g.spawn("reptiloid", [2200., 2110.]).unwrap();
            for e in &mut g.enemies {
                e.hp = 10000.;
                e.max_hp = 10000.;
            }
            let disk = Disk {
                x: 2200.,
                y: 2050.,
                r: 100.,
            };
            Rift::insert(&mut g.field.rifts, disk, 7);
            g.tick = 1;
            g.pusher();
            let id = g.enemies[0].id;
            let end = 1 + HZ / 4;
            assert_eq!(g.enemies[0].signal.until, 0);
            assert_eq!(g.enemies[0].status.stun, 0);
            let expected = if learned { end } else { 0 };
            assert_eq!(g.enemies[0].status.disorient_until, expected);
            assert_eq!(g.enemies[1].status.stun, if learned { end } else { 0 });
            g.field.rifts.clear();
            let before = [g.enemies[0].x, g.enemies[0].y];
            g.tick = 2;
            g.campaign_attacks();
            stride.push((before[0] - g.enemies[0].x).hypot(before[1] - g.enemies[0].y));
            g.bullets.clear();
            for t in [2, end] {
                g.tick = t;
                let p = g.players.get_mut(&1).unwrap();
                p.hp = 10000.;
                p.protection.immune_until = 0;
                let p = &g.players[&1];
                g.bullets.push(Bullet {
                    id: 10000 + t,
                    owner: id,
                    kind: "hostile",
                    x: p.x + 5.,
                    y: p.y,
                    r: 4.,
                    vx: -128.,
                    vy: 0.,
                    expires: t + HZ,
                    flight: Default::default(),
                    ignore: None,
                });
                g.projectiles();
                losses.push(10000. - g.players[&1].hp);
            }
        }
        assert!(stride[0] > 0.);
        assert_eq!(stride[0], stride[1]);
        assert!(losses[0] > 0.);
        assert!((losses[2] - 0.7 * losses[0]).abs() < 0.002);
        assert_eq!(losses[0], losses[1]);
        assert_eq!(losses[1], losses[3]);
    }

    #[test]
    fn pusher_tradeoff_fronts_change_actual_damage_width_force_and_cadence() {
        for (card, damage, width, count) in [
            (0, 40., 1., 1),
            (70, 80., 0.6, 1),
            (71, 32., 2., 1),
            (72, 70., 1., 1),
            (74, 30., 1., 1),
            (75, 24., 1., 1),
            (76, 24., 1., 6),
            (81, 28., 1., 1),
        ] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if card > 0 {
                let key = format!("pusher.wave.{card:03}");
                g.lab_level(1, 7, &key, 1, false).unwrap();
            }
            if card == 0 || card == 72 {
                g.lab_level(1, 7, "pusher.wave.026", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.press = true;
            g.spawn("reptiloid", [1810., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            g.pusher();
            let p = g.players.get_mut(&7).unwrap();
            p.control.press = false;
            assert_eq!(p.charges.len(), 1);
            assert_eq!(g.field.fronts.len(), count);
            let f = &g.field.fronts[0];
            assert!((f.width - (58. + f.d * 0.16) * width).abs() < 0.001);
            assert_eq!(10000. - g.enemies[0].hp, damage);
            let force = match card {
                0 => 190.,
                72 => 190. * 1.75,
                75 => 190. * 3.,
                _ => 0.,
            };
            assert!((g.enemies[0].x - 1810. - force / HZ as f32).abs() < 0.001);
            if card == 0 || card == 72 {
                let rate = if card == 72 { 1.8 * 0.75 } else { 1.8 };
                let expected = (HZ as f64 / rate).ceil() as u32;
                g.enemies.clear();
                g.players.get_mut(&7).unwrap().control.press = true;
                for t in 2..expected {
                    g.tick = t;
                    g.pusher();
                    assert_eq!(g.players[&7].charges.len(), 1);
                }
                g.tick = expected;
                g.pusher();
                assert_eq!(g.players[&7].charges.len(), 2);
            }
            if card == 76 {
                for t in 2..=49 {
                    g.tick = t;
                    g.pusher();
                }
                assert_eq!(10000. - g.enemies[0].hp, 6. * damage);
            }
        }
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            g.lab_level(1, 7, "pusher.wave.026", 1, false).unwrap();
            g.lab_level(1, 7, "pusher.wave.030", 1, false).unwrap();
            if learned {
                g.lab_level(1, 7, "pusher.wave.075", 1, false).unwrap();
            }
            let c = g.map.cell;
            g.map.rects.push([2100. / c, 1800. / c, 20. / c, 500. / c]);
            g.spawn("reptiloid", [2050., 2050.]).unwrap();
            let x = 2100. - g.enemies[0].r - 1.;
            g.enemies[0].x = x;
            g.enemies[0].hp = 10000.;
            let p = g.players.get_mut(&7).unwrap();
            p.x = x - 10.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.press = true;
            g.tick = 1;
            g.pusher();
            assert_eq!(g.enemies[0].x, x);
            assert_eq!(10000. - g.enemies[0].hp, if learned { 84. } else { 60. });
        }
    }

    #[test]
    fn pusher_tradeoff_reserves_and_pull_use_actual_deadlines() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.073", 1, false).unwrap();
                g.lab_level(1, 7, "pusher.wave.077", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.cursor = 200.;
            p.secondary = true;
            p.control.press = true;
            g.spawn("reptiloid", [2320., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            g.pusher();
            let p = g.players.get_mut(&7).unwrap();
            p.control.press = false;
            let cap = if learned { 7 } else { 4 };
            let due = 1 + if learned { 4 * HZ } else { 3 * HZ };
            assert_eq!(p.kit.stock, cap - 1);
            assert_eq!(p.charges, vec![due]);
            assert_eq!(
                p.secondary_until,
                1 + if learned { 18 * HZ } else { 12 * HZ }
            );
            let expected = 220. * if learned { 3_f32.sqrt() } else { 1. };
            assert!((g.field.pull.as_ref().unwrap().r - expected).abs() < 0.001);
            assert_eq!(g.enemies[0].x < 2320., learned);
            g.tick = due - 1;
            g.pusher();
            assert_eq!(g.players[&7].kit.stock, cap - 1);
            g.tick = due;
            g.pusher();
            assert_eq!(g.players[&7].kit.stock, cap);
        }
    }

    #[test]
    fn pusher_tradeoff_rifts_change_actual_area_damage_lifetime_and_friendly_fire() {
        for (card, area, multiplier) in [
            (0, 1., 1.),
            (74, 1., 2.),
            (78, 2., 0.8),
            (79, 0.7, 2.),
            (80, 3., 1.),
        ] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if card > 0 {
                let key = format!("pusher.wave.{card:03}");
                g.lab_level(1, 7, &key, 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.press = true;
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            let e = &mut g.enemies[0];
            e.hp = 10000.;
            e.max_hp = 10000.;
            g.field.resonance.insert(e.id, (7, 12 * HZ));
            for t in 1..=64 {
                g.tick = t;
                g.pusher();
                g.players.get_mut(&7).unwrap().control.press = false;
                if !g.field.rifts.is_empty() {
                    break;
                }
            }
            assert!(!g.field.rifts.is_empty());
            let event = g.journal.events.iter().find(|e| e.kind == "rift").unwrap();
            assert!((event.amount - 100. * f32::sqrt(area)).abs() < 0.001);
            let scale = if area < 1. {
                area
            } else {
                1. + 0.1 * (area - 1.)
            };
            let direct = if card == 74 { 30. } else { 40. };
            let raw = 30. * scale * multiplier / HZ as f32;
            assert!((10000. - g.enemies[0].hp - direct - raw).abs() < 0.001);
        }
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.080", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 2000.;
            p.y = 2050.;
            let hp = p.hp;
            Rift::insert(
                &mut g.field.rifts,
                Disk {
                    x: p.x,
                    y: p.y,
                    r: 100. * 60_f32.sqrt(),
                },
                7,
            );
            g.tick = 1;
            g.pusher();
            assert_eq!(g.field.critical, if learned { 48. } else { 64. });
            assert_eq!(g.players[&7].hp, hp);
            assert_eq!(g.field.rifts[0].danger_at, learned.then_some(1 + HZ / 2));
            for t in 2..=1 + HZ / 2 {
                g.tick = t;
                g.pusher();
                assert_eq!(g.players[&7].hp < hp, learned && t == 1 + HZ / 2);
            }
        }
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.wave.081", 1, false).unwrap();
            }
            Rift::insert(
                &mut g.field.rifts,
                Disk {
                    x: 2000.,
                    y: 2050.,
                    r: 100.,
                },
                7,
            );
            let mut ticks = 0;
            while !g.field.rifts.is_empty() && ticks < 7 * HZ {
                ticks += 1;
                g.tick = ticks;
                g.pusher();
            }
            assert!(ticks.abs_diff(if learned { 6 * HZ } else { 2 * HZ }) <= 1);
        }
    }

    #[test]
    fn pusher_legend_refunds_real_shift_reserve_and_caps_each_source() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            g.lab_level(1, 7, "pusher.wave.062", 1, false).unwrap();
            if learned {
                g.lab_level(1, 7, "pusher.boss.001", 1, false).unwrap();
            }
            for t in 1..=2 {
                g.tick = t;
                g.players.get_mut(&7).unwrap().shift = true;
                g.pusher();
            }
            let old = g.players[&7].shift_until;
            for i in 0..10 {
                g.spawn("reptiloid", [2010., 2050. + i as f32]).unwrap();
                let e = g.enemies.last_mut().unwrap();
                e.hp = 10000.;
                e.max_hp = 10000.;
                g.field.resonance.insert(e.id, (7, 12 * HZ));
            }
            g.tick = 3;
            g.field
                .fronts
                .push(Front::new(10000, 7, [2000., 2050.], 0., 3, 40.));
            g.pusher();
            assert_eq!(
                g.journal.events.iter().filter(|e| e.kind == "rift").count(),
                10
            );
            let due = old - if learned { 2 * HZ } else { 0 };
            let p = &g.players[&7];
            assert_eq!(p.shift_until, due);
            assert_eq!(p.physics.shifts, vec![due, old + 1]);
            assert_eq!(p.physics.charge_hud(3, 1, true), Some(([0, 2], due)));
            g.enemies.clear();
            g.field.fronts.clear();
            g.field.rifts.clear();
            g.tick = due - 1;
            g.players.get_mut(&7).unwrap().shift = true;
            g.pusher();
            assert_eq!(g.players[&7].physics.shifts.len(), 2);
            let old_boost = g.players[&7].boost_until;
            g.tick = due;
            g.players.get_mut(&7).unwrap().shift = true;
            g.pusher();
            assert!(g.players[&7].boost_until > old_boost);
            let p = &g.players[&7];
            assert_eq!(p.physics.shifts, vec![old + 1, due + 6 * HZ]);
        }
    }

    #[test]
    fn pusher_legend_split_and_echoes_have_actual_damage_and_shared_resonance() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.boss.002", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.press = true;
            g.spawn("reptiloid", [1850., 2050.]).unwrap();
            g.spawn("reptiloid", [2190., 2050.]).unwrap();
            for e in &mut g.enemies {
                e.hp = 10000.;
                e.max_hp = 10000.;
            }
            for t in 1..=64 {
                g.tick = t;
                g.pusher();
                g.players.get_mut(&7).unwrap().control.press = false;
                if t == 26 {
                    let fronts = &g.field.fronts;
                    assert_eq!(fronts.len(), if learned { 3 } else { 1 });
                    if learned {
                        let x = fronts[0].d + 1800.;
                        assert!(fronts.iter().all(|w| {
                            let (sy, sx) = w.angle.sin_cos();
                            (w.origin[0] + sx * w.d - x).abs() < 0.001
                                && (w.origin[1] + sy * w.d - 2050.).abs() < 0.001
                                && w.power == 20.
                                && w.split
                        }));
                    }
                }
            }
            assert_eq!(10000. - g.enemies[0].hp, 40.);
            assert_eq!(10000. - g.enemies[1].hp, if learned { 60. } else { 40. });
            assert_eq!(g.field.resonance[&g.enemies[1].id].0, 1);
        }

        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.boss.004", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.press = true;
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            for t in 1..=260 {
                g.tick = t;
                g.pusher();
                g.players.get_mut(&7).unwrap().control.press = false;
            }
            let hits: Vec<_> = g
                .journal
                .events
                .iter()
                .filter(|e| e.kind == "enemy_hit" && e.target == g.enemies[0].id)
                .map(|e| (e.tick, e.amount))
                .collect();
            let expected = if learned {
                vec![40., 14., 11.2, 8.4, 5.6, 2.8]
            } else {
                vec![40.]
            };
            assert_eq!(hits.len(), expected.len());
            assert!(
                hits.iter()
                    .zip(expected)
                    .all(|(h, n)| (h.1 - n).abs() < 0.002)
            );
            assert!(hits.windows(2).all(|w| w[1].0 - w[0].0 == 36));
            assert_eq!(g.field.resonance[&g.enemies[0].id].0, 1);
            assert!(g.field.fronts.is_empty());
        }
    }

    #[test]
    fn equal_overlapping_rift_geometry_has_equal_damage_and_expiry_despite_age() {
        let room = || {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            g
        };
        let mut old = room();
        let mut fresh = room();
        Rift::insert(
            &mut old.field.rifts,
            Disk {
                x: 2000.,
                y: 2050.,
                r: 160.,
            },
            7,
        );
        for t in 1..=HZ {
            old.tick = t;
            old.pusher();
        }
        assert_eq!(old.field.rifts.len(), 1);
        let aged = old.field.rifts[0].parts[0];
        assert!(aged.r < 160.);
        fresh.tick = old.tick;
        Rift::insert(&mut fresh.field.rifts, aged, 7);
        let joining = Disk {
            x: 2070.,
            y: 2050.,
            r: 100.,
        };
        for g in [&mut old, &mut fresh] {
            Rift::insert(&mut g.field.rifts, joining, 7);
            assert_eq!(g.field.rifts.len(), 1);
            assert_eq!(g.field.rifts[0].parts.len(), 2);
            let union = g.field.rifts[0].size;
            assert!(union < 1. + aged.r.powi(2) / 10000.);
            assert!(union > (aged.r.powi(2) / 10000.).max(1.));
            g.spawn("reptiloid", [2035., 2050.]).unwrap();
            let e = &mut g.enemies[0];
            e.hp = 10000.;
            e.max_hp = 10000.;
            e.motion.armor = Some(0.);
        }
        let start = old.field.rifts[0].size;
        assert_eq!(start, fresh.field.rifts[0].size);
        let mut elapsed = 0;
        for t in HZ + 1..=10 * HZ {
            for g in [&mut old, &mut fresh] {
                g.tick = t;
                g.pusher();
            }
            elapsed += 1;
            assert_eq!(old.enemies[0].hp, fresh.enemies[0].hp);
            assert_eq!(
                serde_json::to_value(&old.field.rifts).unwrap(),
                serde_json::to_value(&fresh.field.rifts).unwrap()
            );
            if old.field.rifts.is_empty() {
                break;
            }
        }
        assert!(old.field.rifts.is_empty());
        assert!(fresh.field.rifts.is_empty());
        assert!(elapsed > HZ);
        assert!(old.enemies[0].hp < 10000.);
    }

    #[test]
    fn pusher_legend_rupture_growth_and_damage_follow_geometric_area() {
        for (card, size, rank) in [
            (0, 1., 0),
            (7, 4., 0),
            (7, 4., 2),
            (8, 1., 0),
            (8, 2., 0),
            (8, 4., 0),
        ] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if card > 0 {
                let key = format!("pusher.boss.{card:03}");
                g.lab_level(1, 7, &key, 1, false).unwrap();
            }
            if rank > 0 {
                g.lab_level(1, 7, "pusher.wave.019", rank, false).unwrap();
            }
            Rift::insert(
                &mut g.field.rifts,
                Disk {
                    x: 2000.,
                    y: 2050.,
                    r: 100. * f32::sqrt(size),
                },
                7,
            );
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            g.pusher();
            let k = (0.1 + 0.05 * rank as f32) * if card == 7 { 3. } else { 1. };
            let mult = if card == 8 {
                1. + 2. * ((4. - size) / 3.).clamp(0., 1.)
            } else {
                1.
            };
            let raw = 30. * (1. + k * (size - 1.)) * mult / HZ as f32;
            assert!((10000. - g.enemies[0].hp - raw).abs() < 0.001);
        }

        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.boss.005", 1, false).unwrap();
            }
            for x in [1800., 2005.] {
                Rift::insert(
                    &mut g.field.rifts,
                    Disk {
                        x,
                        y: 2050.,
                        r: 100.,
                    },
                    7,
                );
            }
            assert_eq!(g.field.rifts.len(), 2);
            g.tick = HZ;
            g.pusher();
            assert_eq!(g.field.rifts.len(), if learned { 1 } else { 2 });
        }
    }

    #[test]
    fn pusher_legend_chain_damage_and_boss_count_are_measured_at_rupture() {
        for (card, completed) in [(0, 0), (3, 0), (6, 0), (10, 4), (10, 12), (10, 32)] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if card > 0 {
                let key = format!("pusher.boss.{card:03}");
                g.lab_level(1, 7, &key, 1, false).unwrap();
            }
            g.players.get_mut(&7).unwrap().stats.completed = completed;
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.spawn("reptiloid", [2000., 2190.]).unwrap();
            let id = g.enemies[0].id;
            let nearby = g.enemies[1].id;
            for e in &mut g.enemies {
                e.hp = 10000.;
                e.max_hp = 10000.;
            }
            let count = if card == 3 { 3 } else { 1 };
            for i in 0..count {
                let t = i + 1;
                g.tick = t;
                g.field.rifts.clear();
                g.field.fronts.clear();
                g.field.resonance.insert(id, (7, 12 * HZ));
                g.enemies[0].hp = 10000.;
                g.field
                    .fronts
                    .push(Front::new(10000 + i, 7, [2000., 2050.], 0., t, 40.));
                g.pusher();
                let event = g
                    .journal
                    .events
                    .iter()
                    .rev()
                    .find(|e| e.kind == "rift")
                    .unwrap();
                let factor = if card == 10 {
                    1. + 0.2 * (completed / 4) as f32
                } else {
                    1.
                };
                assert!((event.amount - 100. * factor.sqrt()).abs() < 0.002);
                let growth = 1. + 0.1 * (factor - 1.);
                let raw = 30. * factor * growth * (1. + 0.1 * i as f32) / HZ as f32;
                assert!((10000. - g.enemies[0].hp - 40. - raw).abs() < 0.001);
                assert_eq!(
                    g.field.resonance.get(&nearby).map(|v| v.0),
                    (card == 6).then_some(1)
                );
            }
        }
    }

    #[test]
    fn pusher_legend_crossing_region_buffs_wave_and_doubles_real_recoil_once() {
        for (card, pull) in [(0, false), (9, false), (11, false), (11, true)] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if card > 0 {
                let key = format!("pusher.boss.{card:03}");
                g.lab_level(1, 7, &key, 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.boost_until = HZ;
            p.control.kick = [-3., 0.];
            if pull {
                g.field.pull = Some(Pull {
                    x: 1800.,
                    y: 2050.,
                    r: 220.,
                    end: 5 * HZ,
                    source: 9000,
                });
            } else {
                Rift::insert(
                    &mut g.field.rifts,
                    Disk {
                        x: 1850.,
                        y: 2050.,
                        r: 100.,
                    },
                    7,
                );
            }
            g.spawn("reptiloid", [2140., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.field
                .fronts
                .push(Front::new(10000, 7, [1800., 2050.], 0., 1, 40.));
            g.tick = 1;
            g.pusher();
            let f = &g.field.fronts[0];
            assert!(f.boost);
            let mult = if card == 11 { 2. } else { 1. };
            assert!((f.width - (58. + f.d * 0.16) * mult).abs() < 0.001);
            for t in 2..=64 {
                g.tick = t;
                g.pusher();
            }
            assert_eq!(10000. - g.enemies[0].hp, 40. * mult);
            let kick = if card == 9 { 6. } else { 3. };
            assert_eq!(g.players[&7].control.kick, [-kick, 0.]);
        }
    }

    #[test]
    fn pusher_legend_collision_and_pressure_modify_actual_enemy_hits() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.boss.012", 1, false).unwrap();
            }
            let c = g.map.cell;
            g.map.rects.push([2100. / c, 1800. / c, 20. / c, 500. / c]);
            g.spawn("reptiloid", [2050., 2050.]).unwrap();
            let x = 2100. - g.enemies[0].r - 1.;
            g.enemies[0].x = x;
            g.enemies[0].hp = 10000.;
            g.tick = 1;
            g.field
                .fronts
                .push(Front::new(10000, 7, [x - 10., 2050.], 0., 1, 40.));
            g.pusher();
            assert_eq!(10000. - g.enemies[0].hp, if learned { 60. } else { 40. });
            assert_eq!(
                g.field.fronts.iter().filter(|w| w.circle).count(),
                usize::from(learned)
            );
            if learned {
                let circle = g.field.fronts.iter().find(|w| w.circle).unwrap();
                assert_eq!(circle.power, 60.);
                assert_eq!(circle.start, 2);
            }
            for t in 2..=8 {
                g.tick = t;
                g.pusher();
            }
            assert_eq!(
                g.field.fronts.iter().filter(|w| w.circle).count(),
                usize::from(learned)
            );
            assert_eq!(g.players[&7].physics.collisions.len(), usize::from(learned));
            if learned {
                assert!(g.enemies[0].hp <= 9880.);
            }
        }

        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 7, "pusher.boss.014", 1, false).unwrap();
            }
            for i in 0..12 {
                g.spawn("reptiloid", [1810. + 25. * i as f32, 2050.])
                    .unwrap();
                g.enemies.last_mut().unwrap().hp = 10000.;
            }
            g.field
                .fronts
                .push(Front::new(10000, 7, [1800., 2050.], 0., 1, 40.));
            for t in 1..=64 {
                g.tick = t;
                g.pusher();
            }
            for (i, e) in g.enemies.iter().enumerate() {
                let expected = 40.
                    * if learned {
                        1. + 0.1 * i.min(10) as f32
                    } else {
                        1.
                    };
                assert!((10000. - e.hp - expected).abs() < 0.001);
            }
        }
    }

    #[test]
    fn pusher_legend_reflected_impacts_inherit_status_and_barrier_has_source_cap() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            g.lab_level(1, 7, "pusher.wave.061", 1, false).unwrap();
            g.lab_level(1, 7, "pusher.wave.039", 2, false).unwrap();
            g.lab_level(1, 7, "pusher.wave.040", 1, false).unwrap();
            if learned {
                g.lab_level(1, 7, "pusher.boss.013", 1, false).unwrap();
                g.lab_level(1, 7, "pusher.boss.015", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.boost_until = HZ;
            for i in 0..30 {
                g.bullets.push(Bullet {
                    id: 10000 + i,
                    owner: 999,
                    kind: "hostile",
                    x: 2005.,
                    y: 2050.,
                    r: 4.,
                    vx: 128.,
                    vy: 0.,
                    expires: HZ,
                    flight: Default::default(),
                    ignore: None,
                });
            }
            g.spawn("reptiloid", [1970., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].max_hp = 10000.;
            g.field
                .fronts
                .push(Front::new(20000, 7, [2000., 2050.], 0., 1, 40.));
            g.tick = 1;
            g.pusher();
            assert_eq!(
                g.players[&7].protection.shield,
                if learned { 50. } else { 0. }
            );
            assert!(
                g.bullets
                    .iter()
                    .all(|b| b.kind == "reflected" && b.vx == -128.)
            );
            for t in 2..=20 {
                g.tick = t;
                g.projectiles();
                g.pusher();
            }
            assert!(g.bullets.is_empty());
            assert_eq!(
                10000. - g.enemies[0].hp,
                if learned { 3600. } else { 1200. }
            );
            assert_eq!(g.enemies[0].status.slow, if learned { 0.2 } else { 0. });
            assert_eq!(g.enemies[0].status.interval, u32::from(learned));
            assert_eq!(
                g.field.resonance.get(&g.enemies[0].id).map(|v| v.0),
                learned.then_some(1)
            );
            for i in 0..30 {
                g.bullets.push(Bullet {
                    id: 30000 + i,
                    owner: 999,
                    kind: "hostile",
                    x: 2005.,
                    y: 2050.,
                    r: 4.,
                    vx: 128.,
                    vy: 0.,
                    expires: 2 * HZ,
                    flight: Default::default(),
                    ignore: None,
                });
            }
            g.field
                .fronts
                .push(Front::new(30001, 7, [2000., 2050.], 0., 21, 40.));
            g.tick = 21;
            g.pusher();
            assert_eq!(
                g.players[&7].protection.shield,
                if learned { 100. } else { 0. }
            );
        }
    }

    #[test]
    fn pusher_wave_cards_schedule_each_extra_front_for_one_charge() {
        let cases = [
            ("pusher.wave.001", 1),
            ("pusher.wave.002", 2),
            ("pusher.wave.003", 3),
        ];
        let owner = 7;
        let mut rows = vec![];
        for (card, extra) in cases {
            for level in [0, 1, 7, 1000] {
                let mut g = crate::game::tests::room("campus", Mode::Sandbox, owner as usize);
                g.enemies.clear();
                g.map.rects.clear();
                if level > 0 {
                    g.lab_level(1, owner, card, level, true).unwrap();
                }
                let p = g.players.get_mut(&owner).unwrap();
                p.control.press = true;
                p.angle = 0.41;
                p.wave_input(1, &mut g.field, &mut g.next, &mut g.rng);
                assert_eq!(p.charges.len(), 1);
                assert_eq!(p.kit.stock, 3);
                let n = 1 + extra * level;
                let fronts = &g.field.fronts;
                assert_eq!(fronts.len(), n as usize, "{card} at {level}");
                assert!(fronts.iter().all(|w| !w.circle
                    && w.angle == 0.41
                    && w.power == 40.
                    && w.id == fronts[0].id));
                assert!(
                    fronts
                        .iter()
                        .enumerate()
                        .all(|(i, w)| w.start == 1 + 8 * i as u32)
                );
                let last = fronts.last().unwrap().start;
                p.control.press = false;
                let [x, y] = [p.x + 190., p.y + 82.];
                let battle = if level <= 7 {
                    g.spawn("reptiloid", [x, y]).unwrap();
                    g.enemies[0].hp = 100_000.;
                    g.enemies[0].max_hp = 100_000.;
                    for tick in 1..=last + 54 {
                        g.tick = tick;
                        g.pusher();
                    }
                    let lost = 100_000. - g.enemies[0].hp;
                    let units = g.field.resonance.get(&g.enemies[0].id).unwrap().0;
                    assert_eq!(lost, n as f32 * 40.);
                    assert_eq!(
                        units, 1,
                        "all waves from one charge share one resonance mark"
                    );
                    Some(json!({"actual_hp_lost":lost,"resonance":units}))
                } else {
                    None
                };
                rows.push(json!({"id":card,"level":level,"charge_spent":1,"fronts":n,"last_start":last,"battle":battle}));
            }
        }
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("pusher-sequential-cards.json"),
                serde_json::to_string_pretty(&rows).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn pusher_front_uses_swept_circular_arc_not_rectangular_strip() {
        let w = Front {
            origin: [1000., 1000.],
            angle: 0.,
            d: 200.,
            width: 100.,
            ..Default::default()
        };
        let hit = |along: f32, across: f32, r: f32| {
            w.intersects(1000. + along, 1000. + across, r, 190., (0., 1.))
        };
        assert!(hit(200., 0., 0.1));
        assert!(hit(135., 100., 0.1)); // arc tip
        assert!(hit(135., -100., 0.1));
        assert!(hit(134., 101., 2.)); // body touches rounded endpoint
        assert!(!hit(200., 100., 2.)); // old rectangle would hit
        assert!(!hit(180., 0., 2.)); // not yet in swept band
        assert!(!hit(211., 0., 2.));
        assert!(!hit(135., 106., 2.));
        assert!(w.intersects(900., 1135., 0.1, 190., (1., 0.)));
    }

    #[test]
    fn pusher_circle_ring_hits_once_at_twenty_percent_and_does_not_duplicate_or_cross_walls() {
        for split in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            let c = g.map.cell;
            // A north-side wall blocks only the north ray of the ring.
            g.map.rects.push([1680. / c, 1920. / c, 240. / c, 40. / c]);
            g.lab_level(1, 7, "pusher.wave.006", 1, true).unwrap();
            if split {
                g.lab_level(1, 7, "pusher.boss.002", 1, false).unwrap();
            }
            let p = g.players.get_mut(&7).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            p.control.press = true;
            for position in [[1450., 2050.], [1800., 1850.], [1800., 2400.]] {
                g.spawn("reptiloid", position).unwrap();
                let e = g.enemies.last_mut().unwrap();
                e.hp = 10000.;
                e.max_hp = 10000.;
            }
            for t in 1..=64 {
                g.tick = t;
                g.pusher();
                g.players.get_mut(&7).unwrap().control.press = false;
                assert!(g.field.fronts.iter().filter(|w| w.circle).count() <= 1);
            }
            let lost: Vec<_> = g.enemies.iter().map(|e| 10000. - e.hp).collect();
            assert_eq!(lost, vec![8., 0., 8.]);
            for (e, damage) in g.enemies.iter().zip(lost) {
                assert_eq!(
                    g.field.resonance.get(&e.id).map_or(0, |v| v.0),
                    u32::from(damage > 0.)
                );
            }
        }
    }

    #[test]
    fn pusher_ring_impulse_points_radially_away_from_launch() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        g.enemies.clear();
        g.map.rects.clear();
        for card in ["pusher.wave.006", "pusher.wave.026"] {
            g.lab_level(1, 7, card, 1, true).unwrap();
        }
        let p = g.players.get_mut(&7).unwrap();
        p.x = 1800.;
        p.y = 2050.;
        p.angle = 0.;
        p.control.press = true;
        g.spawn("reptiloid", [1700., 2050.]).unwrap();
        g.spawn("reptiloid", [1800., 2170.]).unwrap();
        for e in &mut g.enemies {
            e.hp = 10000.;
            e.max_hp = 10000.;
        }
        for t in 1..=30 {
            g.tick = t;
            g.pusher();
            g.players.get_mut(&7).unwrap().control.press = false;
        }
        assert!(g.enemies[0].x < 1700. && (g.enemies[0].y - 2050.).abs() < 0.01);
        assert!(g.enemies[1].y > 2170. && (g.enemies[1].x - 1800.).abs() < 0.01);
    }

    #[test]
    fn pusher_arc_and_circle_exports_real_cast_for_browser() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        g.enemies.clear();
        g.map.rects.clear();
        g.players.get_mut(&7).unwrap().spawn([1800., 2050.]);
        g.lab_level(1, 7, "pusher.wave.006", 1, true).unwrap();
        let p = g.players.get_mut(&7).unwrap();
        p.angle = 0.25;
        p.fire = true;
        let mut frames = vec![g.welcome(7)];
        frames[0]["card"] = json!({"id":"pusher.wave.006","name":"Круговой фронт",
            "effect":"Дуга и независимое кольцо","before":"до","after":"после","rarity":"E"});
        for t in 1..=24 {
            g.tick = t;
            g.pusher();
            g.players.get_mut(&7).unwrap().fire = false;
        }
        let fronts = &g.field.fronts;
        assert_eq!(fronts.len(), 2);
        assert!(
            fronts
                .iter()
                .all(|w| w.d == 202.5 && w.origin == [1800., 2050.])
        );
        assert!(fronts.iter().any(|w| w.circle && w.power == 8.));
        assert!(
            fronts
                .iter()
                .any(|w| !w.circle && w.power == 40. && w.width > 58.)
        );
        let mut snap = g.snapshot();
        snap["replay_label"] = json!("pusher-arc-ring");
        frames.push(snap);
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("pusher-arc-replay.json"),
                serde_json::to_string_pretty(&frames).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn pusher_wave_shape_talents_hit_only_their_actual_directions() {
        let cases = [
            (None, 1, [40., 0., 0., 0., 0.]),
            (Some("pusher.wave.004"), 3, [40., 40., 40., 0., 0.]),
            (Some("pusher.wave.005"), 2, [40., 0., 0., 40., 0.]),
            (Some("pusher.wave.006"), 2, [48., 8., 8., 8., 8.]),
        ];
        let owner = 7;
        let mut rows = vec![];
        for (card, count, expected) in cases {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, owner as usize);
            g.enemies.clear();
            g.map.rects.clear();
            if let Some(key) = card {
                g.lab_level(1, owner, key, 1, true).unwrap();
            }
            let p = g.players.get_mut(&owner).unwrap();
            p.control.press = true;
            p.angle = 0.;
            let origin = [p.x, p.y];
            p.wave_input(1, &mut g.field, &mut g.next, &mut g.rng);
            p.control.press = false;
            assert_eq!(p.charges.len(), 1);
            assert_eq!(p.kit.stock, 3);
            assert_eq!(g.field.fronts.len(), count);
            let shapes: Vec<_> = g
                .field
                .fronts
                .iter()
                .map(|w| json!({"angle":w.angle,"power":w.power,"circle":w.circle}))
                .collect();
            for a in [0., -PI / 6., PI / 6., PI, PI / 2.] {
                g.spawn(
                    "reptiloid",
                    [origin[0] + 350. * a.cos(), origin[1] + 350. * a.sin()],
                )
                .unwrap();
                let e = g.enemies.last_mut().unwrap();
                e.hp = 100_000.;
                e.max_hp = 100_000.;
            }
            for tick in 1..=64 {
                g.tick = tick;
                g.pusher();
            }
            let damage: Vec<_> = g.enemies.iter().map(|e| 100_000. - e.hp).collect();
            assert_eq!(damage, expected, "{card:?}");
            let resonance: Vec<_> = g
                .enemies
                .iter()
                .map(|e| g.field.resonance.get(&e.id).map_or(0, |v| v.0))
                .collect();
            assert!(
                resonance
                    .iter()
                    .zip(&damage)
                    .all(|(&m, &h)| m == u32::from(h > 0.))
            );
            rows.push(json!({"id":card,"damage":damage,"resonance":resonance,"shapes":shapes,"charge_spent":1}));
        }
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("pusher-shape-cards.json"),
                serde_json::to_string_pretty(&rows).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn twelve_wave_charge_and_echoes_spread_two_rifts_only_once_per_target() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        g.enemies.clear();
        g.map.rects.clear();
        g.players.get_mut(&7).unwrap().spawn([1800., 2050.]);
        g.lab_level(1, 7, "pusher.wave.015", 5, false).unwrap();
        g.lab_level(1, 7, "pusher.wave.020", 1, false).unwrap();
        for pos in [[1900., 2050.], [2110., 2050.], [2005., 2176.]] {
            g.spawn("reptiloid", pos).unwrap();
        }
        for e in &mut g.enemies {
            e.hp = 10000.;
            e.max_hp = 10000.;
            e.motion.armor = Some(0.);
        }
        let ids: Vec<_> = g.enemies.iter().map(|e| e.id).collect();
        // Two separate real charges prepare two targets; the third target
        // is outside the wave geometry and will only receive propagation.
        for t in 1..145 {
            g.tick = t;
            let p = g.players.get_mut(&7).unwrap();
            p.angle = 0.;
            p.control.press = matches!(t, 1 | 65);
            g.pusher();
        }
        assert_eq!(g.field.resonance[&ids[0]].0, 2);
        assert_eq!(g.field.resonance[&ids[1]].0, 2);
        assert!(!g.field.resonance.contains_key(&ids[2]));
        assert!(g.field.fronts.is_empty());
        assert!(g.field.rifts.is_empty());
        g.lab_level(1, 7, "pusher.wave.001", 11, false).unwrap();
        g.lab_level(1, 7, "pusher.wave.007", 1, false).unwrap();
        let mut peak = 0;
        for t in 145..=400 {
            g.tick = t;
            g.players.get_mut(&7).unwrap().control.press = t == 145;
            g.pusher();
            if t == 145 {
                assert_eq!(g.players[&7].charges.len(), 3);
                assert_eq!(g.field.fronts.iter().filter(|w| !w.echo).count(), 12);
            }
            peak = peak.max(g.field.rifts.len());
        }
        assert_eq!(peak, 2);
        let rifts: Vec<_> = g
            .journal
            .events
            .iter()
            .filter(|e| e.kind == "rift")
            .map(|e| e.target)
            .collect();
        assert_eq!(rifts, ids[..2]);
        for id in &ids[..2] {
            for (damage, count) in [(40., 12), (14., 12)] {
                let hits = g
                    .journal
                    .events
                    .iter()
                    .filter(|e| {
                        e.tick >= 145
                            && e.kind == "enemy_hit"
                            && e.target == *id
                            && (e.amount - damage).abs() < 0.001
                    })
                    .count();
                assert_eq!(hits, count);
            }
            assert!(!g.field.resonance.contains_key(id));
        }
        assert_eq!(g.field.resonance[&ids[2]].0, 1);
        assert_eq!(g.field.front_count(), 0);
        assert!(g.field.rifts.is_empty());
    }

    #[test]
    fn pusher_echo_cards_keep_damage_cadence_and_source_resonance() {
        let cases = [
            (false, 0, 0),
            (true, 0, 0),
            (true, 1, 0),
            (true, 5, 0),
            (true, 0, 1),
            (true, 0, 7),
            (true, 0, 1000),
            (true, 5, 7),
        ];
        let owner = 7;
        let mut rows = vec![];
        for (echo, extras, power) in cases {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, owner as usize);
            g.enemies.clear();
            g.map.rects.clear();
            for card in ["pusher.wave.008", "pusher.wave.009"] {
                assert!(g.lab_level(1, owner, card, 1, false).is_err());
            }
            if echo {
                g.lab_level(1, owner, "pusher.wave.007", 1, false).unwrap();
            }
            if extras > 0 {
                g.lab_level(1, owner, "pusher.wave.008", extras, false)
                    .unwrap();
            }
            if power > 0 {
                g.lab_level(1, owner, "pusher.wave.009", power, false)
                    .unwrap();
            }
            let p = g.players.get_mut(&owner).unwrap();
            p.control.press = true;
            p.angle = 0.;
            let target = [p.x + 200., p.y];
            g.spawn("reptiloid", target).unwrap();
            let e = &mut g.enemies[0];
            e.hp = 100_000.;
            e.max_hp = 100_000.;
            let target_id = e.id;
            let echoes = if echo { 1 + extras } else { 0 };
            let mut count = 0;
            for tick in 1..=64 + 36 * echoes {
                g.tick = tick;
                g.pusher();
                let p = g.players.get_mut(&owner).unwrap();
                p.control.press = false;
                assert_eq!(p.charges.len(), usize::from(tick < 193));
                count = count.max(g.field.fronts.iter().filter(|w| w.echo).count());
            }
            assert_eq!(count, echoes as usize);
            let hits: Vec<_> = g
                .journal
                .events
                .iter()
                .filter(|e| e.kind == "enemy_hit" && e.target == target_id)
                .map(|e| (e.tick, e.amount))
                .collect();
            assert_eq!(hits.len(), 1 + echoes as usize);
            assert_eq!(hits[0].1, 40.);
            let expected = 14. * (1. + 0.25 * power as f32);
            assert!(hits.iter().skip(1).all(|x| (x.1 - expected).abs() < 0.001));
            assert!(hits.windows(2).all(|part| part[1].0 - part[0].0 == 36));
            assert_eq!(g.field.resonance[&target_id].0, 1);
            rows.push(json!({"echo":echo,"extras":extras,"power_level":power,
                "num_echoes":echoes,"hits":hits,"resonance":1,"charge_spent":1}));
        }
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("pusher-echo-cards.json"),
                serde_json::to_string_pretty(&rows).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn returning_front_and_standing_wave_preserve_source_and_expiry() {
        let cases = [
            (None, 40.),
            (Some("pusher.wave.012"), 80.),
            (Some("pusher.wave.013"), 100.),
        ];
        let owner = 7;
        let mut rows = vec![];
        for (card, expected) in cases {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, owner as usize);
            g.enemies.clear();
            g.map.rects.clear();
            if let Some(key) = card {
                g.lab_level(1, owner, key, 1, false).unwrap();
            }
            let p = g.players.get_mut(&owner).unwrap();
            p.control.press = true;
            p.angle = 0.;
            let distance = if card == Some("pusher.wave.013") {
                410.
            } else {
                200.
            };
            let (x, y) = (p.x + distance, p.y);
            g.spawn("reptiloid", [x, y]).unwrap();
            let e = &mut g.enemies[0];
            e.hp = 100_000.;
            e.max_hp = 100_000.;
            let target = e.id;
            let mut aftershock = None;
            let mut returned = None;
            for tick in 1..=270 {
                g.tick = tick;
                g.pusher();
                let p = g.players.get_mut(&owner).unwrap();
                p.control.press = false;
                if let Some(w) = g.field.fronts.first().filter(|w| w.returned) {
                    returned.get_or_insert(tick);
                    assert!(w.angle.cos() < -0.999);
                }
                if let Some(field) = g.field.aftershocks.front() {
                    let start = *aftershock.get_or_insert(tick);
                    assert_eq!(field.end - start, AFTER_LIFE);
                    assert!((field.pos[0] - (x - distance + 430.)).abs() < 0.001);
                    assert!(tick < field.end);
                }
            }
            assert!(g.field.fronts.is_empty() && g.field.aftershocks.is_empty());
            assert_eq!(100_000. - g.enemies[0].hp, expected);
            assert_eq!(g.field.resonance[&target].0, 1);
            let hits: Vec<_> = g
                .journal
                .events
                .iter()
                .filter(|e| e.kind == "enemy_hit" && e.target == target)
                .map(|e| (e.tick, e.amount))
                .collect();
            assert_eq!(returned.is_some(), card == Some("pusher.wave.012"));
            assert_eq!(aftershock.is_some(), card == Some("pusher.wave.013"));
            rows.push(json!({"id":card,"damage":expected,"hits":hits,"returned":returned,
                             "field_started":aftershock,"field_duration":aftershock.map(|_|AFTER_LIFE),"resonance":1}));
        }
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("pusher-return-standing.json"),
                serde_json::to_string_pretty(&rows).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn rift_thresholds_spare_allies_until_critical_and_only_hit_critical_objectives() {
        for radius in [599., 600., 799., 800., 801., 900., 1000.] {
            let mut g = crate::game::tests::room("complex", Mode::Sandbox, 7);
            let owner = 7;
            let [x, y] = g.center();
            for id in [owner, 1] {
                let p = g.players.get_mut(&id).unwrap();
                (p.x, p.y) = (x, y);
            }
            g.objectives[1].x = x + 180.;
            g.objectives[1].y = y;
            let ordinary = g.objectives[1].hp;
            let base = g.objectives[0].hp;
            g.enemies.clear();
            let index = campaign::roster()
                .iter()
                .position(|t| t.key == "reptiloid")
                .unwrap();
            for offset in [-105., 105.] {
                g.spawn_profile(index, [x + offset, y]);
            }
            for e in &mut g.enemies {
                e.hp = 10000.;
                e.max_hp = 10000.;
            }
            g.enemies[0].signal.until = HZ;
            let ally_hp = g.enemies[0].hp;
            let hostile_hp = g.enemies[1].hp;
            let before_team = [g.players[&owner].hp, g.players[&1].hp];
            g.tick = 1;
            Rift::insert(&mut g.field.rifts, Disk { x, y, r: radius }, owner);
            let area = g.field.rifts[0].size;
            assert_eq!(area >= 36., radius >= 600.);
            assert_eq!(area >= 64., radius >= 800.);
            let damage = g.players[&owner].rift_power(area) / HZ as f32;
            g.start_offline_objective_trace();
            g.pusher();
            let near = |actual: f32, expected: f32| {
                assert!(
                    (actual - expected).abs() < 0.001,
                    "R{radius}: actual {actual}, expected {expected}"
                )
            };
            // Hostiles take the same immediate damage; all allies are safe.
            near(hostile_hp - g.enemies[1].hp, damage);
            for t in 2..=HZ / 2 {
                g.tick = t;
                g.pusher();
                near(ally_hp - g.enemies[0].hp, 0.);
                near(base - g.objectives[0].hp, 0.);
                for (i, id) in [owner, 1].into_iter().enumerate() {
                    near(before_team[i] - g.players[&id].hp, 0.);
                }
            }
            assert!(g.drain_offline_objective_trace().is_empty());
            let area = g.field.rifts[0].size;
            let damage = g.players[&owner].rift_power(area) / HZ as f32;
            let danger = if area >= 64. { 1. } else { 0. };
            assert_eq!(danger > 0., radius >= 900.);
            let pending_witness = (radius == 900.).then(|| g.snapshot());
            let expected_recipients = g
                .players
                .values()
                .filter(|p| danger > 0. && g.field.rifts[0].contains(p.x, p.y, R))
                .map(|p| p.id)
                .collect::<Vec<_>>();
            g.tick = 1 + HZ / 2;
            g.pusher();
            near(ally_hp - g.enemies[0].hp, damage * 0.2 * danger);
            near(base - g.objectives[0].hp, damage * 0.1 * danger);
            let rows = g.drain_offline_objective_trace();
            assert_eq!(rows.len(), usize::from(danger > 0.));
            if let Some(row) = rows.first() {
                assert_eq!(row["source"], "pusher");
                assert_eq!(row["owner"], owner);
                assert_eq!(row["attack"], "rift");
                near(row["hp_lost"].as_f64().unwrap() as f32, damage * 0.1);
                let event = g
                    .journal
                    .events
                    .iter()
                    .find(|e| Some(e.id) == row["event"].as_u64())
                    .unwrap();
                assert_eq!(event.kind, "objective_friendly_hit");
                assert_eq!(event.actor, owner);
                assert_eq!(event.target, g.objectives[0].id);
                near(event.amount, damage * 0.1);
                let live =
                    g.journal.objective_losses[&g.objectives[0].id].summarize(g.objectives[0].id);
                assert_eq!(live["sources"][0]["art"], "pusher");
                assert_eq!(live["sources"][0]["attack"], "rift");
                assert_eq!(live["last"]["owner"], owner);
                assert_eq!(live["total"]["hp"], row["hp_lost"]);
            }
            assert_eq!(ordinary, g.objectives[1].hp);
            let friendly_events: Vec<_> = g
                .journal
                .events
                .iter()
                .filter(|e| e.tick == g.tick && e.kind == "friendly_player_hit")
                .collect();
            assert_eq!(
                friendly_events.iter().map(|e| e.target).collect::<Vec<_>>(),
                expected_recipients
            );
            for event in &friendly_events {
                assert_eq!(event.actor, owner);
                let p = &g.players[&event.target];
                near(event.amount, damage * 0.2 * 100. / (100. + p.armor()));
            }
            g.scoreboard();
            for (i, id) in [owner, 1].into_iter().enumerate() {
                let p = &g.players[&id];
                near(
                    before_team[i] - p.hp,
                    damage * 0.2 * danger * 100. / (100. + p.armor()),
                );
                near(
                    p.stats.score.received as f32,
                    damage * 0.2 * danger * 100. / (100. + p.armor()),
                );
            }
            if let Some(before) = pending_witness
                && let Some(dir) = std::env::var_os("FINISH_EVIDENCE")
            {
                let frames = json!([g.welcome(owner), before, g.snapshot()]);
                std::fs::write(
                    std::path::PathBuf::from(dir).join("beta5-rift-feedback.json"),
                    serde_json::to_string_pretty(&frames).unwrap() + "\n",
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn critical_rift_records_actual_down_once_and_incoming_damage() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        let owner = 7;
        let [x, y] = g.center();
        let victim = g.players.get_mut(&1).unwrap();
        (victim.x, victim.y) = (x, y);
        victim.hp = 0.01;
        g.enemies.clear();
        g.tick = HZ;
        Rift::insert_with_danger(
            &mut g.field.rifts,
            Disk { x, y, r: 1000. },
            owner,
            Some(g.tick),
        );
        g.pusher();
        assert_eq!(g.players[&1].hp, 0.);
        assert!(g.players[&1].downed_until > g.tick);
        let hit = g
            .journal
            .events
            .iter()
            .find(|e| e.kind == "friendly_player_hit" && e.target == 1)
            .unwrap();
        assert_eq!(hit.actor, owner);
        assert!((hit.amount - 0.01).abs() < 1e-5);
        g.scoreboard();
        assert!((g.players[&1].stats.score.received - 0.01).abs() < 1e-5);
        g.tick += 1;
        g.pusher();
        assert_eq!(
            g.journal
                .events
                .iter()
                .filter(|e| e.kind == "friendly_player_hit" && e.target == 1)
                .count(),
            1
        );
        assert_eq!(
            g.journal
                .events
                .iter()
                .filter(|e| e.kind == "down" && e.target == 1)
                .count(),
            1
        );
    }

    #[test]
    fn rift_warning_deadline_survives_merge_growth_and_split() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        g.enemies.clear();
        g.map.rects.clear();
        g.lab_level(1, 7, "pusher.boss.005", 1, false).unwrap();
        let disk = Disk {
            x: 1800.,
            y: 2050.,
            r: 1000.,
        };
        Rift::insert(&mut g.field.rifts, disk, 7);
        g.tick = HZ - 1;
        g.pusher();
        let deadline = HZ - 1 + HZ / 2;
        assert_eq!(g.field.rifts[0].danger_at, Some(deadline));
        g.tick = HZ;
        g.pusher(); // the legendary growth rebuilds the geometry here
        assert_eq!(g.field.rifts[0].danger_at, Some(deadline));
        Rift::insert(&mut g.field.rifts, Disk { x: 1900., ..disk }, 7);
        assert_eq!(g.field.rifts[0].danger_at, Some(deadline));
        let p = g.players.get_mut(&7).unwrap();
        (p.x, p.y) = (1800., 2050.);
        let hp = p.hp;
        for t in HZ + 1..=deadline {
            g.tick = t;
            g.pusher();
            assert_eq!(g.players[&7].hp < hp, t == deadline);
        }
        // Erosion can divide a union. Each resulting component inherits
        // the announced deadline until it drops below the threshold.
        let mut parts = Vec::new();
        for x in [0., 100.] {
            Rift::insert(&mut parts, Disk { x, y: 0., r: 100. }, 7);
        }
        parts[0].update_danger(1, 1.);
        for _ in 0..110 {
            for old in std::mem::take(&mut parts) {
                old.decay(&mut parts, 2.);
            }
        }
        assert_eq!(parts.len(), 2);
        for field in &mut parts {
            assert_eq!(field.danger_at, Some(1 + HZ / 2));
            assert!(!field.update_danger(120, 64.));
            assert_eq!(field.danger_at, None);
        }
        // Re-forming a critical region must announce a new deadline.
        Rift::insert(
            &mut parts,
            Disk {
                x: 0.,
                y: 0.,
                r: 1000.,
            },
            7,
        );
        assert!(!parts[0].update_danger(121, 64.));
        assert_eq!(parts[0].danger_at, Some(121 + HZ / 2));
    }

    #[test]
    fn rift_warning_exports_actual_pending_and_active_snapshots() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        g.enemies.clear();
        g.map.rects.clear();
        let p = g.players.get_mut(&7).unwrap();
        p.spawn([2430., 2050.]);
        p.protection.immune_until = 0;
        let hp = p.hp;
        Rift::insert(
            &mut g.field.rifts,
            Disk {
                x: 1800.,
                y: 2050.,
                r: 1000.,
            },
            7,
        );
        let mut frames = vec![g.welcome(7)];
        frames[0]["card"] = json!({"id":"pusher.wave.025","name":"Стабильность","effect":"Порог разрыва","before":64,"after":80,"rarity":"R"});
        for t in 1..=1 + HZ / 2 {
            g.tick = t;
            g.pusher();
            if t == 1 || t == 1 + HZ / 2 {
                let p = g.players.get_mut(&7).unwrap();
                assert_eq!(p.hp < hp, t == 1 + HZ / 2);
                p.read_gauges(t);
                let mut snap = g.snapshot();
                assert_eq!(snap["field"]["rifts"][0]["danger_at"], 1 + HZ / 2);
                snap["replay_label"] = json!(if t == 1 { "warning" } else { "active" });
                frames.push(snap);
            }
        }
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            std::fs::write(
                std::path::PathBuf::from(dir).join("rift-warning-replay.json"),
                serde_json::to_string_pretty(&frames).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn noncritical_front_passes_a_hypnotized_unit_and_then_hits_an_enemy() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        g.enemies.clear();
        let [x, y] = g.center();
        let index = campaign::roster()
            .iter()
            .position(|t| t.key == "reptiloid")
            .unwrap();
        for offset in [52., 92.] {
            g.spawn_profile(index, [x + offset, y]);
        }
        let hp = g.enemies[0].hp;
        let hostile_hp = g.enemies[1].hp;
        g.enemies[0].signal.until = HZ;
        g.field.fronts.push(Front::new(700, 7, [x, y], 0., 1, 16.));
        for tick in 1..=16 {
            g.tick = tick;
            g.pusher();
        }
        assert_eq!(g.enemies[0].hp, hp);
        assert!(g.enemies[1].hp < hostile_hp);
        assert!(!g.field.resonance.contains_key(&g.enemies[0].id));
        assert!(g.field.resonance.contains_key(&g.enemies[1].id));
    }

    #[test]
    fn critical_rift_friendly_death_never_rewards_common_enemy_hit_or_kill() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
        g.enemies.clear();
        g.map.rects.clear();
        g.lab_level(1, 7, "common.wave.001", 10, false).unwrap();
        g.lab_level(1, 7, "common.wave.008", 1, false).unwrap();
        g.spawn("reptiloid", [1850., 2050.]).unwrap();
        let ally = g.enemies[0].id;
        g.enemies[0].hp = 0.2;
        g.enemies[0].signal.until = HZ;
        let p = g.players.get_mut(&7).unwrap();
        (p.x, p.y, p.hp) = (3200., 2050., 20.);
        p.shift_until = 1000;
        p.secondary_until = 2000;
        Rift::insert(
            &mut g.field.rifts,
            Disk {
                x: 1800.,
                y: 2050.,
                r: 1000.,
            },
            7,
        );
        for t in 1..=1 + HZ / 2 {
            g.tick = t;
            g.before_combat();
            g.pusher();
            g.after_combat();
            g.scoreboard();
        }
        assert_eq!(g.enemies[0].hp, 0.);
        let p = &g.players[&7];
        assert_eq!(p.hp, 20.);
        assert_eq!((p.shift_until, p.secondary_until), (1000, 2000));
        assert_eq!(p.stats.score.dealt, 0.);
        assert_eq!(p.stats.score.defeated, 0);
        let events: Vec<_> = g
            .journal
            .events
            .iter()
            .filter(|e| e.target == ally)
            .map(|e| e.kind)
            .collect();
        assert_eq!(events, vec!["ally_hit", "ally_defeated"]);
    }

    #[test]
    fn last_signal_fires_after_actual_critical_rift_death() {
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 7);
            g.enemies.clear();
            g.map.rects.clear();
            if learned {
                g.lab_level(1, 2, "autocomplete.boss.014", 1, false)
                    .unwrap();
            }
            for x in [1850., 1890., 1950.] {
                g.spawn("reptiloid", [x, 2050.]).unwrap();
                let e = g.enemies.last_mut().unwrap();
                e.hp = 10000.;
                e.max_hp = 10000.;
                e.motion.armor = Some(0.);
            }
            g.enemies[0].hp = 0.2;
            for e in &mut g.enemies[..2] {
                e.signal.until = 2 * HZ;
                // Isolate the death reaction, not a simultaneous regular shot.
                e.signal.next = 2 * HZ;
            }
            Rift::insert(
                &mut g.field.rifts,
                Disk {
                    x: 1800.,
                    y: 2050.,
                    r: 1000.,
                },
                7,
            );
            for t in 1..=1 + HZ / 2 {
                g.tick = t;
                g.pusher();
                let survivor = g.enemies[1].hp;
                let hostile = g.enemies[2].hp;
                g.commands();
                assert_eq!(g.enemies[1].hp, survivor);
                if t <= HZ / 2 {
                    assert_eq!(g.enemies[0].hp, 0.2);
                    assert_eq!(g.enemies[2].hp, hostile);
                } else {
                    assert_eq!(g.enemies[0].hp, 0.);
                    assert_eq!(g.enemies[2].hp, hostile - if learned { 42. } else { 0. });
                }
            }
        }
    }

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
                old.decay(&mut list, 2.);
            }
        }
        assert_eq!(list.len(), 2);
    }
}

impl Physics {
    pub(super) fn pending_charge_deadlines(&self, shift: bool) -> &[u32] {
        if shift { &self.shifts } else { &self.alts }
    }
    pub(super) fn charge_hud(&self, now: u32, extra: u32, shift: bool) -> Option<([u32; 2], u32)> {
        if extra == 0 {
            return None;
        }
        let deadlines = if shift { &self.shifts } else { &self.alts };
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
    pub fn new_wave(&mut self) {
        self.scratch = Vec::new();
        self.seen.clear();
        self.refunds.clear();
        self.blocks.clear();
        self.hits.clear();
        self.forces.clear();
        self.collisions.clear();
        self.reflected.clear();
    }
}
