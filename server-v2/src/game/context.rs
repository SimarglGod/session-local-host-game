//! Contact geometry is shared by damage, projectile removal and the client.
use super::*;
use std::f32::consts::TAU;

#[derive(Default, Clone, Copy, Serialize)]
pub(super) struct Support {
    pub damage: f32,
    pub speed: f32,
    pub armor: f32,
    pub regen: f32,
    pub rate: f32,
    pub haste: f32,
    pub shield: f32,
    pub resistance: f32,
    pub projectile: f32,
}
impl Support {
    fn amplified(mut self, f: f32) -> Self {
        self.damage *= f;
        self.speed *= f;
        self.armor *= f;
        self.regen *= f;
        self.rate *= f;
        self.haste *= f;
        self.shield *= f;
        self.resistance = (self.resistance * f).min(1.);
        self.projectile = (self.projectile * f).min(1.);
        self
    }
}
#[derive(Serialize)]
pub(super) struct Shape {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub r: f32,
    pub orb: bool,
    pub cancel: bool,
    #[serde(skip)]
    key: u32,
    #[serde(skip)]
    damage: f32,
    #[serde(skip)]
    period: u32,
}
impl Shape {
    fn contains(&self, x: f32, y: f32, r: f32) -> bool {
        contact(self.a, self.b, [x, y], self.r + r).is_some()
    }
}
/// Shared authoritative aura profile for players and moving summoned allies.
pub(super) fn support_profile(c: &Player, solo: bool) -> ([f32; 2], f32, Support) {
    let r = if c.hp > 0. {
        if c.aura == 0. { 180. } else { c.aura }
    } else {
        -1.
    };
    let stay = c.skill(57) > 0;
    let strength = (1. + 0.4 * c.skill(56) as f32 + if solo && stay { 0.15 } else { 0. })
        * (1. + c.legend(10) as f32)
        * (1. + c.skill(90) as f32);
    let boost = Support {
        damage: 0.1 * c.skill(47).max(c.legend(10)) as f32,
        speed: 0.08 * c.level("context.wave.048") as f32,
        armor: 5. * c.level("context.wave.049") as f32,
        regen: c.level("context.wave.050") as f32,
        rate: 0.12 * c.level("context.wave.051") as f32,
        haste: 0.15 * c.level("context.wave.052") as f32,
        shield: 20. * c.level("context.wave.053") as f32,
        resistance: 0.2 * c.level("context.wave.054") as f32,
        projectile: 0.25 * c.level("context.wave.055") as f32,
    }
    .amplified(strength);
    ([c.x, c.y], r, boost)
}

impl Game {
    pub(super) fn support(&mut self) {
        let now = self.tick;
        let Some(c) = self.players.values().find(|p| p.class == Some(2)) else {
            return;
        };
        let provider = c.id;
        let solo = self.players.len() == 1;
        let ([x, y], r, boost) = support_profile(c, solo);
        let cover = c.legend(13) > 0;
        let stay = c.skill(57) > 0;
        if c.legend(6) > 0 && now % (HZ / 2) == 0 && c.hp > 0. {
            let centers = self
                .players
                .values()
                .filter(|v| v.id != c.id && v.hp > 0.)
                .map(|v| [v.x, v.y])
                .chain(
                    self.objectives
                        .iter()
                        .filter(|o| solo && o.critical && o.hp > 0.)
                        .map(|o| [o.x, o.y]),
                )
                .chain(self.field.units.iter().map(|u| [u.x, u.y]));
            for pos in centers.filter(|a| (a[0] - x).hypot(a[1] - y) <= r) {
                self.field.echoes.push(Echo {
                    born: now,
                    pos,
                    r: r * 0.7,
                    end: now + HZ / 2,
                    power: 8.,
                    overload_locked: false,
                });
            }
        }
        let inside = |px: f32, py: f32| {
            if (px - x).hypot(py - y) <= r {
                boost
            } else {
                Support::default()
            }
        };
        for p in self.players.values_mut() {
            let in_range = (p.x - x).hypot(p.y - y) <= r;
            p.aura_state.covered = cover && in_range;
            if in_range || !stay || p.aura_state.linger <= now {
                p.stats.aura = inside(p.x, p.y).amplified(p.received_buff_factor());
                p.aura_state.linger = if in_range { now + 8 * HZ } else { 0 };
            }
            p.aura_state.armor.retain(|&end| end > now);
            p.aura_state.fury = if p.aura_state.fury_until > now {
                0.3
            } else {
                0.
            };
            if now % (3 * HZ) == 0 && p.hp > 0. {
                p.replenish(Source::Aura, p.stats.aura.shield * p.shield());
            }
        }
        for e in self
            .enemies
            .iter_mut()
            .filter(|e| e.hp > 0. && infection::controlled(e, now))
        {
            let aura = inside(e.x, e.y);
            // Do not allocate a state for ordinary unbuffed enemies.
            if (e.x - x).hypot(e.y - y) > r && e.signal.support.is_none() {
                continue;
            }
            let state = e.signal.support.get_or_insert_with(Default::default);
            state.aura = aura;
            if now % HZ == 0 {
                let gain = combat::heal(&mut e.hp, e.max_hp, aura.regen);
                self.journal.credit_heal(
                    provider,
                    provider,
                    e.id,
                    "controlled",
                    "aura_regen",
                    gain,
                );
            }
            if now % (3 * HZ) == 0 {
                state
                    .barriers
                    .refresh(&mut e.protection.ally_shield, Source::Aura, aura.shield);
            }
        }
        for u in &mut self.field.units {
            u.aura = inside(u.x, u.y);
            if now % HZ == 0 {
                let gain = combat::heal(&mut u.hp, u.max_hp, u.aura.regen);
                self.journal
                    .credit_heal(provider, provider, u.id, "unit", "aura_regen", gain);
            }
            if now % (3 * HZ) == 0 {
                u.barriers
                    .refresh(&mut u.shield, Source::Aura, u.aura.shield);
            }
        }
    }
    pub(super) fn geometry(&mut self) {
        self.field.echoes.retain(|e| e.end > self.tick);
        let now = self.tick;
        let f = &mut self.field;
        f.shapes.clear();
        let Some(p) = self
            .players
            .values_mut()
            .find(|p| p.class == Some(2) && p.hp > 0.)
        else {
            return;
        };
        let alt = now < p.overload_until;
        let mult = (if p.boost_until > now {
            1. + p.level("context.wave.029") as f32
        } else {
            1.
        }) * if alt {
            (1. + p.level("context.boss.015") as f32) * (1. + p.bonus("context.secondary_damage"))
        } else {
            1.
        };
        let center = [p.x, p.y];
        for orb in [true, false] {
            let (count, reverse, r, power, frequency, cancel) = if orb {
                (
                    p.skill(4).max(p.legend(4)).max(p.legend(7))
                        + 4 * p.skill(84)
                        + p.level("context.wave.005")
                        + 2 * p.level("context.wave.006"),
                    p.level("context.wave.012"),
                    18. * (1. + 0.2 * p.level("context.wave.008") as f32),
                    20. * (1.
                        + 0.2 * p.level("context.wave.007") as f32
                        + 0.15 * p.level("context.wave.008") as f32),
                    1. + 0.25 * p.level("context.wave.009") as f32,
                    p.skill(11) + p.legend(7) > 0,
                )
            } else {
                (
                    (p.skill(15).max(p.legend(2)).max(p.skill(30))
                        + 3 * p.skill(85)
                        + 6 * p.skill(87)
                        + p.level("context.wave.018")
                        + 2 * p.level("context.wave.019"))
                        * if alt {
                            1 + p.level("context.wave.025")
                        } else {
                            1
                        },
                    p.level("context.wave.023"),
                    12. * (1. + 0.25 * p.level("context.wave.017") as f32),
                    35. * (1. + 0.2 * p.level("context.wave.016") as f32)
                        * (1. + p.level("context.wave.024") as f32),
                    1. + 0.3 * p.level("context.wave.020") as f32,
                    p.level("context.wave.022") > 0,
                )
            };
            let total = count * if orb && alt { 1 + p.skill(68) } else { 1 };
            let triples = if orb && p.skill(14) > 0 { total / 3 } else { 0 };
            let count = total - 2 * triples;
            let burst = !orb && p.legend(2) > 0 && p.aura_state.spin > now;
            let r = if orb {
                r
            } else {
                r * (1. - 0.25 * p.skill(86) as f32)
            };
            let power = if orb {
                power * (1. + p.legend(4) as f32)
            } else {
                power
                    * (1. - 0.2 * p.skill(85) as f32)
                    * (1. + p.skill(86) as f32)
                    * if burst { 3. } else { 1. }
            };
            for side in 0..=reverse {
                for j in 0..count {
                    let phase = now as f32 * frequency / (4. * HZ as f32)
                        + if burst {
                            1. - (p.aura_state.spin - now) as f32 / HZ as f32
                        } else {
                            0.
                        };
                    let angle =
                        TAU * (j as f32 / count as f32 + if side == 0 { phase } else { -phase });
                    let range = p.aura
                        * if orb {
                            if side == 0 { 0.78 } else { 0.52 }
                        } else {
                            1.
                        };
                    let b = [p.x + range * angle.cos(), p.y + range * angle.sin()];
                    f.shapes.push(Shape {
                        a: if orb { b } else { center },
                        b,
                        r,
                        orb,
                        cancel,
                        key: j * 4 + side * 2 + u32::from(orb),
                        damage: power * mult * if j < triples { 8. } else { 1. },
                        period: (0.5 * HZ as f32 / frequency).ceil() as u32,
                    });
                }
            }
        }
        p.control.contacts.retain(|_, until| *until > now);
        for shape in &f.shapes {
            for e in self.enemies.iter_mut().filter(|e| e.hp > 0.) {
                if !shape.contains(e.x, e.y, e.r)
                    || p.control.contacts.contains_key(&(shape.key, e.id))
                {
                    continue;
                }
                p.control
                    .contacts
                    .insert((shape.key, e.id), now + shape.period);
                let shield = if shape.orb {
                    0.
                } else {
                    0.5 * p.skill(21) as f32
                };
                e.armored_hit(
                    now,
                    p.id,
                    shape.damage,
                    0.,
                    (shield, if shape.orb { "orb" } else { "strip" }, shape.key),
                    &mut self.journal,
                );
                if !shape.orb && e.hp == 0. && p.level("context.wave.026") > 0 {
                    combat::heal(&mut p.hp, p.max_hp as f32, 5.);
                }
            }
        }
        let before = self.bullets.len();
        self.bullets.retain(|b| {
            b.kind != "hostile"
                || !f
                    .shapes
                    .iter()
                    .any(|s| s.cancel && s.contains(b.x, b.y, b.r))
        });
        if p.legend(7) > 0 {
            p.aura_state.absorbed += (before - self.bullets.len()) as u32;
        }
        p.orbits(now, f, &mut self.enemies, &mut self.journal);
    }
}

use std::collections::{BTreeSet, VecDeque};
#[derive(Default)]
pub(super) struct State {
    pub shifts: Vec<u32>,
    alts: Vec<u32>,
    pub covered: bool,
    pub rescued: bool,
    pub armor: VecDeque<u32>,
    pub shell: f32,
    pub fury: f32,
    fury_until: u32,
    absorbed: u32,
    spin: u32,
    linger: u32,
    pressed: u32,
    growth: VecDeque<u32>,
    pairs: BTreeMap<u32, ContactMask>,
    clock: f32,
    timer: f32,
    ring_timer: f32,
}
// A train represents consecutive identical casts at one centre. Only active
// radii are materialized. Each launch keeps its own outbound/return hit set.
pub(super) struct Ring {
    pos: [f32; 2],
    others: Vec<(f32, f32, u32)>,
    limit: f32,
    next: u32,
    born: u32,
    ordinal: u32,
    first_seen: Option<u32>,
    pending: u32,
    repeats: u32,
    active: VecDeque<Pulse>,
}
#[derive(Default)]
struct Pulse {
    r: f32,
    start: u32,
    returning: bool,
    hits: BTreeSet<(usize, u32)>,
}
pub(super) struct RingView<'a> {
    pub rings: &'a [Ring],
    pub after: u32,
}
impl Serialize for RingView<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct View<'a> {
            pos: [f32; 2],
            r: f32,
            limit: f32,
            returning: bool,
            start: u32,
            #[serde(skip_serializing_if = "is_single")]
            repeats: u32,
            #[serde(skip_serializing_if = "is_single")]
            count: u32,
            #[serde(skip_serializing_if = "Option::is_none")]
            group: Option<(u32, u32)>,
            #[serde(skip_serializing_if = "Option::is_none")]
            others: Option<&'a [(f32, f32, u32)]>,
        }
        fn is_single(n: &u32) -> bool {
            *n == 1
        }
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(None)?;
        for train in self.rings {
            let mut i = 0;
            while i < train.active.len() {
                let first = &train.active[i];
                let dr = if first.returning { 1. } else { -1. } * (8. * 300. / HZ as f32);
                let mut n = 1;
                while let Some(pulse) = train.active.get(i + n) {
                    if pulse.returning != first.returning
                        || pulse.start != first.start + 8 * n as u32
                        || pulse.r != first.r + dr * n as f32
                    {
                        break;
                    }
                    n += 1;
                }
                // Positions in a group are immutable after its first tick.
                // A reference is valid only when a previous frame included it.
                let group = (!train.others.is_empty()).then_some((train.born, train.ordinal));
                let inherited = self.after > 0 && train.first_seen.is_some_and(|t| t <= self.after);
                seq.serialize_element(&View {
                    pos: train.pos,
                    r: first.r,
                    returning: first.returning,
                    start: first.start,
                    limit: train.limit,
                    repeats: train.repeats,
                    count: n as u32,
                    group,
                    others: (group.is_some() && !inherited).then_some(&train.others),
                })?;
                i += n;
            }
        }
        seq.end()
    }
}
type ContactMask = std::sync::Arc<[u64]>;
// Every radial strip has the same width and origin. When the orb covers
// that origin, the exact mask can be shared, even across opposite rotations.
// The minimum and maximum of a linear form over a block of
// endpoints are attained at its bounding box. Reject or accept a
// block only with a margin, evaluating the original predicate at edges.
struct Block {
    start: usize,
    end: usize,
    min: [f32; 2],
    max: [f32; 2],
    l2: [f32; 2],
    word: usize,
    bits: u64,
}
impl Block {
    fn new(bars: &[&Shape], start: usize, end: usize) -> Self {
        let mut b = Self {
            start,
            end,
            min: [f32::INFINITY; 2],
            max: [f32::NEG_INFINITY; 2],
            l2: [f32::INFINITY, 0.],
            word: bars[start].key as usize / 128,
            bits: 0,
        };
        for bar in &bars[start..end] {
            let u = [bar.b[0] - bar.a[0], bar.b[1] - bar.a[1]];
            for k in 0..2 {
                b.min[k] = b.min[k].min(u[k]);
                b.max[k] = b.max[k].max(u[k]);
            }
            let d = u[0] * u[0] + u[1] * u[1];
            b.l2 = [b.l2[0].min(d), b.l2[1].max(d)];
            b.bits |= 1u64 << ((bar.key >> 1) % 64);
        }
        b
    }
}
struct Strips<'a> {
    bars: Vec<&'a Shape>,
    all: ContactMask,
    blocks: Vec<Block>,
}
impl<'a> Strips<'a> {
    fn new(shapes: &'a [Shape]) -> Self {
        let bars: Vec<_> = shapes.iter().filter(|s| !s.orb).collect();
        let mut all = vec![];
        for bar in &bars {
            let i = (bar.key >> 1) as usize;
            if i / 64 >= all.len() {
                all.resize(i / 64 + 1, 0u64);
            }
            all[i / 64] |= 1u64 << (i % 64);
        }
        let mut blocks = Vec::new();
        if bars.len() >= 128 {
            let mut start = 0;
            while start < bars.len() {
                let mut end = start + 1;
                while end < bars.len() && bars[end].key / 128 == bars[start].key / 128 {
                    end += 1;
                }
                blocks.push(Block::new(&bars, start, end));
                start = end;
            }
        }
        Self {
            blocks,
            bars,
            all: all.into(),
        }
    }
    fn contacts(&self, ball: &Shape) -> ContactMask {
        if let Some(first) = self.bars.first() {
            let dx = first.a[0] - ball.a[0];
            let dy = first.a[1] - ball.a[1];
            let r = first.r + ball.r;
            if dx * dx + dy * dy <= r * r {
                return self.all.clone();
            }
        }
        let mut bits = vec![0u64; self.all.len()];
        let individual = |bits: &mut [u64], bars: &[&Shape]| {
            for bar in bars {
                if bar.contains(ball.a[0], ball.a[1], ball.r) {
                    let i = (bar.key >> 1) as usize;
                    bits[i / 64] |= 1u64 << (i % 64);
                }
            }
        };
        if self.blocks.is_empty() {
            individual(&mut bits, &self.bars);
        } else {
            let first = self.bars[0];
            let x = ball.a[0] - first.a[0];
            let y = ball.a[1] - first.a[1];
            let r = first.r + ball.r;
            let dist = x * x + y * y;
            let c = dist - r * r;
            for b in &self.blocks {
                let (l, h) = (x * b.min[0], x * b.max[0]);
                let (a, z) = (y * b.min[1], y * b.max[1]);
                let low = l.min(h) + a.min(z);
                let high = l.max(h) + a.max(z);
                if high < 0. || high * high < b.l2[0] * c * 0.99999 {
                    continue;
                }
                if low > 0. && low * low > b.l2[1] * c * 1.00001 && dist < b.l2[0] * 0.99999 {
                    bits[b.word] |= b.bits;
                } else {
                    individual(&mut bits, &self.bars[b.start..b.end]);
                }
            }
        }
        bits.into()
    }
}
fn entered(current: &[u64], previous: &[u64]) -> u32 {
    current
        .iter()
        .enumerate()
        .map(|(i, word)| (word & !previous.get(i).copied().unwrap_or(0)).count_ones())
        .sum()
}
#[derive(Serialize)]
pub(super) struct Echo {
    #[serde(skip)]
    pub born: u32,
    pos: [f32; 2],
    r: f32,
    pub end: u32,
    #[serde(skip)]
    power: f32,
    #[serde(skip)]
    overload_locked: bool,
}
impl Player {
    pub(super) fn restore(&mut self, heal: f32) {
        let gain = combat::heal(&mut self.hp, self.max_hp as f32, heal);
        if self.hp > 0. && self.class == Some(2) && self.legend(11) > 0 {
            let cap = self.max_hp as f32 * 0.5;
            self.bank(Source::ProtectiveSurplus, heal - gain, cap);
        }
    }
    fn rings(&self, now: u32, pos: [f32; 2], out: &mut Vec<Ring>) {
        self.ring_train(now, pos, 1, out);
    }
    fn ring_train(&self, now: u32, pos: [f32; 2], repeats: u32, out: &mut Vec<Ring>) {
        if repeats != 0 {
            let mut ordinal = 0;
            if let Some(last) = out.last_mut().filter(|s| s.born == now) {
                if last.first_seen.is_none()
                    && last.limit == self.aura.max(180.)
                    && last.pending == 1 + self.skill(37)
                {
                    last.others.push((pos[0], pos[1], repeats));
                    return;
                }
                ordinal = last.ordinal + 1;
            }
            out.push(Ring {
                pos,
                others: vec![],
                born: now,
                ordinal,
                first_seen: None,
                limit: self.aura.max(180.),
                next: now,
                pending: 1 + self.skill(37),
                repeats,
                active: VecDeque::new(),
            });
        }
    }
    pub(super) fn pulse(
        &mut self,
        map: &Map,
        now: u32,
        alt: bool,
        enemies: &mut [Enemy],
        field: &mut specialists::Field,
        log: &mut Journal,
    ) {
        let pos = [self.x, self.y];
        let haste = 1. + self.bonus("context.primary_haste") + 0.25 * self.skill(59) as f32;
        let press = (self.fire || self.control.press) && now >= self.primary_until;
        if press {
            self.aura_state.pressed = now;
            self.aura_state.spin = now + HZ;
            self.primary_until =
                now + ((3.2 + 1.2 * self.skill(62) as f32) * HZ as f32 / haste).ceil() as u32;
            if self.skill(61) > 0 {
                self.rings(now, pos, &mut field.rings);
            }
            if self.skill(63) > 0 {
                field.echoes.push(Echo {
                    born: now,
                    pos,
                    r: 180.,
                    power: 16.,
                    overload_locked: false,
                    end: now + 3 * HZ,
                });
            }
        }
        if alt {
            self.aura_state.alts.retain(|&t| t > now);
            self.aura_state.alts.push(now + self.ability_ticks(false));
            self.secondary_until = if self.aura_state.alts.len() > self.skill(69) as usize {
                self.aura_state.alts[0]
            } else {
                now + 1
            };
            self.overload_until = now + self.duration(2.6, "context.secondary_duration");
            self.replenish(
                Source::Overload,
                30. * self.skill(67) as f32 * self.shield(),
            );
            if self.legend(12) > 0 {
                self.shift_until = self.shift_until.saturating_sub(3 * HZ);
            }
        }
        let elapsed = now - self.aura_state.pressed;
        self.aura_state.shell = if self.aura_state.pressed > 0 && elapsed < 2 * HZ {
            15. * self.skill(58) as f32
        } else {
            0.
        };
        let t = elapsed as f32 * haste / HZ as f32;
        let expansion = if self.aura_state.pressed > 0 && t < 1.2 * (1 + self.skill(62)) as f32 {
            1. - ((t % 1.2) - 0.6).abs() / 0.6
        } else {
            0.
        };
        let prior = self.aura;
        self.aura_state.growth.retain(|&v| v > now);
        let area = (1. + self.bonus("context.area") + self.aura_state.growth.len() as f32 * 0.05)
            * (1. + self.skill(81) as f32)
            * (1. - 0.35 * self.skill(82) as f32)
            * (1. - 0.25 * self.skill(84) as f32)
            * (1. - 0.5 * self.skill(88) as f32)
            * (1. + 2. * self.skill(89) as f32);
        let over = now < self.overload_until;
        let base = if over {
            9. + 2.4 * self.skill(65) as f32
        } else {
            1. + (2. * expansion + expansion * expansion)
                * (1. + self.bonus("context.primary_area"))
        };
        self.aura = 180. * (base * area).sqrt();
        if self.skill(64) > 0 && self.aura_state.pressed > 0 {
            self.aura = self.aura.max(180.);
        }
        self.control.peak = self.control.peak.max(prior);
        let shrink = prior > self.aura && (expansion == 0. || self.overload_until == now);
        let peak = if shrink {
            std::mem::take(&mut self.control.peak)
        } else {
            0.
        };
        let alt_power = if over {
            (1. + self.bonus("context.secondary_damage") + 0.3 * self.skill(66) as f32)
                * (1. + self.legend(15) as f32)
                * (1. + 2. * self.skill(91) as f32)
        } else {
            1.
        };
        let factor = alt_power
            * (1. - 0.2 * self.skill(81) as f32)
            * (1. + self.skill(82) as f32)
            * (1. - 0.25 * self.skill(83) as f32)
            * (1. - 0.3 * self.skill(87) as f32)
            * (1. + 1.5 * self.skill(88) as f32)
            * (1. - 0.4 * self.skill(89) as f32)
            * if now < self.boost_until {
                1. + self.skill(80) as f32
            } else {
                1.
            };
        let freq = 1. + 0.2 * self.skill(36) as f32;
        let moving = self.dir != [0., 0.];
        self.aura_state.timer += freq
            * if moving {
                1. + self.skill(40) as f32
            } else {
                1.
            };
        let pulse = self.skill(32) > 0 && self.aura_state.timer >= (3 * HZ) as f32;
        if pulse {
            self.aura_state.timer %= (3 * HZ) as f32;
        }
        self.aura_state.ring_timer += freq;
        if self.skill(34) > 0 && self.aura_state.ring_timer >= (4 * HZ) as f32 {
            self.aura_state.ring_timer %= (4 * HZ) as f32;
            self.rings(now, pos, &mut field.rings);
        }
        if pulse && self.skill(39) > 0 || over && now % HZ == 0 && self.skill(70) > 0 {
            self.rings(now, pos, &mut field.rings);
        }
        if now % 12 == 0
            && (moving && self.skill(33) > 0 || now < self.boost_until && self.skill(77) > 0)
        {
            field.echoes.push(Echo {
                born: now,
                pos,
                r: if now < self.boost_until && self.skill(77) > 0 {
                    self.aura
                } else {
                    55.
                },
                end: now + 2 * HZ,
                power: 8.,
                overload_locked: false,
            });
        }
        let rate = self.rate() * (1. + 0.75 * self.skill(83) as f32);
        self.aura_state.clock += rate;
        let regular = if rate == 1. {
            u32::from(now % (HZ / 2) == 0)
        } else {
            (self.aura_state.clock / (HZ / 2) as f32) as u32
        };
        self.aura_state.clock %= (HZ / 2) as f32;
        let impulse = if regular > 0 {
            std::mem::take(&mut self.aura_state.absorbed)
        } else {
            0
        };
        let mut inside = BTreeMap::new();
        for e in enemies.iter_mut().filter(|e| e.hp > 0.) {
            e.status.exposed = 0.;
            e.status.suppressed = 0.;
            let d = (e.x - self.x).hypot(e.y - self.y);
            if shrink && d <= peak + e.r && (self.legend(3) + self.skill(60) > 0) {
                e.impact(
                    now,
                    self.id,
                    16. * factor * (3 * self.legend(3) + self.skill(60)) as f32,
                    log,
                );
            }
            if d > self.aura + e.r {
                continue;
            }
            e.status.exposed = 0.15 * self.skill(43) as f32;
            e.status.suppressed = (0.08 * self.skill(42) as f32).min(0.8);
            e.status.aura_interval = ((3 * self.skill(45)).min(9), now + 1);
            if self.skill(41) > 0 {
                e.status.slow_until = now + 2;
                e.status.slow = 0.1 * self.skill(41) as f32;
            }
            let ticks = self.control.aura_targets.get(&e.id).copied().unwrap_or(0) + 1;
            if self.legend(8) > 0 {
                inside.insert(e.id, ticks);
            }
            let core =
                d <= 90. * (1. + 0.25 * self.skill(2) as f32).sqrt() + e.r && self.skill(1) > 0;
            let n = regular + u32::from(core && self.skill(31) > 0 && now % (HZ / 2) == HZ / 4);
            let bonus = if core {
                8. * self.skill(1) as f32 * (1. + 0.2 * self.skill(2) as f32)
                    + 16. * self.skill(3) as f32
            } else {
                0.
            };
            for _ in 0..n {
                let damage = (16. + bonus + 2. * impulse as f32)
                    * factor
                    * (1. + 0.1 * (ticks / HZ * self.legend(8)) as f32);
                e.armored_hit(
                    now,
                    self.id,
                    damage,
                    0.,
                    (0.5 * self.skill(46) as f32, "aura", self.id),
                    log,
                );
            }
            if pulse {
                e.impact(
                    now,
                    self.id,
                    25. * factor * (1. + 0.2 * self.skill(35) as f32),
                    log,
                );
                if !e.boss && d > 0. {
                    let k = 30. * self.skill(44) as f32 / d;
                    let x = e.x + (e.x - self.x) * k;
                    let y = e.y + (e.y - self.y) * k;
                    if map.free(x, y, e.r) {
                        e.x = x;
                        e.y = y;
                    }
                }
            }
            if e.hp <= 0. {
                if self.legend(1) > 0 {
                    self.aura_state.growth.push_back(now + 4 * HZ);
                }
                if self.legend(5) > 0 {
                    field.echoes.push(Echo {
                        born: now,
                        pos: [e.x, e.y],
                        r: 180.,
                        end: now + 3 * HZ,
                        power: 8. * factor,
                        overload_locked: over && self.legend(15) > 0,
                    });
                }
                if self.legend(14) > 0 {
                    self.aura_state.fury_until = now + 5 * HZ;
                }
            }
        }
        self.control.aura_targets = inside;
    }
    fn orbits(
        &mut self,
        now: u32,
        f: &mut specialists::Field,
        enemies: &mut [Enemy],
        log: &mut Journal,
    ) {
        let overload = if now < self.overload_until {
            1. + self.legend(15) as f32
        } else {
            1.
        };
        let mut pairs = BTreeMap::new();
        let strips = (self.skill(27) > 0).then(|| Strips::new(&f.shapes));
        let balls: Vec<_> = f.shapes.iter().filter(|s| s.orb).collect();
        for (i, s) in balls.iter().enumerate() {
            if (self.skill(10) + self.legend(4) > 0 && now % (3 * HZ) == 0)
                || (self.skill(28) > 0 && self.aura_state.pressed == now)
            {
                self.rings(now, s.a, &mut f.rings);
            }
            if let Some(strips) = &strips {
                let mask = strips.contacts(s);
                let count = entered(
                    &mask,
                    self.aura_state
                        .pairs
                        .get(&s.key)
                        .map_or(&[], |m| m.as_ref()),
                );
                self.ring_train(now, s.a, count, &mut f.rings);
                pairs.insert(s.key, mask);
            }
            if now % (HZ / 2) == 0 {
                let mut ends = vec![];
                if self.skill(30) > 0 {
                    ends.push([self.x, self.y]);
                }
                if self.skill(13) + self.skill(30) > 0
                    && (balls.len() > 2 || balls.len() == 2 && i == 0)
                {
                    ends.push(balls[(i + 1) % balls.len()].a);
                }
                for end in ends {
                    f.lines.push(specialists::Line {
                        source: None,
                        wall_partner: None,
                        start: s.a,
                        end,
                        kind: "arc",
                        width: 4.,
                        until: now + 12,
                    });
                    for e in enemies
                        .iter_mut()
                        .filter(|e| contact(s.a, end, [e.x, e.y], e.r + 2.).is_some())
                    {
                        e.impact(now, self.id, 20. * overload, log);
                    }
                }
            }
        }
        self.aura_state.pairs = pairs;
        let dmg = 25. * (1. + 0.2 * self.skill(35) as f32) * overload;
        let returning = self.skill(38) > 0;
        let mut order = vec![];
        // Earlier abilities can leave only dead targets in the arena until
        // the end of the step. All radii and expiry clocks still advance.
        let mut first_live = 0;
        f.rings.retain_mut(|train| {
            while train.pending > 0 && now >= train.next {
                train.active.push_back(Pulse {
                    start: train.next,
                    ..Default::default()
                });
                train.next += 8;
                train.pending -= 1;
            }
            for pulse in &mut train.active {
                pulse.r += if pulse.returning { -300. } else { 300. } / HZ as f32;
            }
            if first_live < enemies.len() {
                let positions = std::iter::once((train.pos[0], train.pos[1], train.repeats))
                    .chain(train.others.iter().copied());
                for (idx, (x, y, repeats)) in positions.enumerate() {
                    while first_live < enemies.len() && enemies[first_live].hp <= 0. {
                        first_live += 1;
                    }
                    if first_live == enemies.len() {
                        break;
                    }
                    order.clear();
                    for pulse in &mut train.active {
                        for (i, e) in enemies.iter_mut().enumerate().skip(first_live) {
                            if e.hp > 0.
                                && ((e.x - x).hypot(e.y - y) - pulse.r).abs() <= e.r + 3.
                                && pulse.hits.insert((idx, e.id))
                            {
                                e.impact(now, self.id, dmg, log);
                                if repeats > 1 {
                                    order.push(i);
                                }
                            }
                        }
                    }
                    // Replay all hits in original cast, pulse and target order.
                    // Critical rolls, penetration and triggers stay independent.
                    if !order.is_empty() {
                        for _ in 1..repeats {
                            let mut live = false;
                            for &i in &order {
                                let e = &mut enemies[i];
                                if e.hp > 0. {
                                    live = true;
                                    e.impact(now, self.id, dmg, log);
                                }
                            }
                            if !live {
                                break;
                            }
                        }
                    }
                }
            }
            train.active.retain_mut(|pulse| {
                if pulse.r >= train.limit && !pulse.returning {
                    if !returning {
                        return false;
                    }
                    pulse.returning = true;
                    pulse.hits.clear();
                }
                pulse.r > 0.
            });
            if train.active.is_empty() {
                train.first_seen = None;
            } else {
                train.first_seen.get_or_insert(now);
            }
            train.pending != 0 || !train.active.is_empty()
        });

        if now % (HZ / 2) == 0 {
            for e in enemies.iter_mut().filter(|e| e.hp > 0.) {
                let power = f
                    .echoes
                    .iter()
                    .filter(|a| (a.pos[0] - e.x).hypot(a.pos[1] - e.y) <= a.r + e.r)
                    // Death echoes already capture the multiplier at birth.
                    // Ordinary echoes gain it only while overload is active.
                    .map(|a| a.power * if a.overload_locked { 1. } else { overload })
                    .fold(0., f32::max);
                if power > 0. {
                    e.impact(now, self.id, power, log);
                }
            }
        }
    }
}

#[cfg(test)]
mod probes;

#[cfg(test)]
mod tests {
    use super::*;
    fn shape(key: u32, a: [f32; 2], b: [f32; 2], r: f32, orb: bool) -> Shape {
        Shape {
            a,
            b,
            r,
            orb,
            cancel: false,
            key,
            damage: 0.,
            period: 1,
        }
    }
    #[test]
    fn strip_mask_matches_individual_contacts_on_both_rotations() {
        let mut last = BTreeSet::new();
        let mut previous = Vec::new();
        for (tick, count) in [31, 36, 260, 5, 0, 130, 130, 92, 91, 36]
            .into_iter()
            .enumerate()
        {
            let mut bars = vec![];
            for side in 0..=u32::from(tick % 3 != 0) {
                for j in 0..count {
                    let a =
                        (j as f32 * 0.53 + tick as f32 * 0.22) * if side == 1 { -1. } else { 1. };
                    bars.push(shape(
                        4 * j + 2 * side,
                        [0., 0.],
                        [180. * a.cos(), 180. * a.sin()],
                        12.,
                        false,
                    ));
                }
            }
            let ball = shape(
                1,
                [135., 5.],
                [135., 5.],
                if tick % 2 == 0 { 130. } else { 18. },
                true,
            );
            let current = Strips::new(&bars).contacts(&ball);
            let expected: BTreeSet<_> = bars
                .iter()
                .filter(|s| s.contains(ball.a[0], ball.a[1], ball.r))
                .map(|s| s.key)
                .collect();
            assert_eq!(
                entered(&current, &previous) as usize,
                expected.difference(&last).count()
            );
            last = expected;
            previous = current.to_vec();
        }
    }

    fn trace(batched: bool) -> (Vec<Value>, Vec<f32>) {
        let mut g = super::super::tests::room("campus", Mode::Sandbox, 1);
        g.enemies.clear();
        for (i, x) in [1830., 1867.5, 1905., 1830.].into_iter().enumerate() {
            g.spawn("reptiloid", [x, 2050.]).unwrap();
            let e = g.enemies.last_mut().unwrap();
            e.hp = if i == 3 { 95. } else { 10000. };
            e.protection.shield = 40.;
            e.motion.armor = Some(20.);
        }
        let p = g.players.get_mut(&1).unwrap();
        p.class = Some(2);
        p.spawn([1800., 2050.]);
        p.levels.insert("context.wave.037".into(), 2);
        p.levels.insert("context.wave.038".into(), 1);
        p.levels.insert("common.boss.006".into(), 1);
        p.recalculate(&g.catalog);
        g.journal.power.insert(1, p.offense(false));
        g.journal.trace = Some(Default::default());
        if batched {
            p.ring_train(1, [1800., 2050.], 5, &mut g.field.rings);
        } else {
            for _ in 0..5 {
                p.rings(1, [1800., 2050.], &mut g.field.rings);
            }
        }
        for tick in 1..=104 {
            p.orbits(tick, &mut g.field, &mut g.enemies, &mut g.journal);
        }
        assert!(g.field.rings.is_empty());
        assert_eq!(g.enemies[3].hp, 0.);
        (
            g.journal.trace.unwrap().into_iter().collect(),
            g.enemies.iter().map(|e| e.hp).collect(),
        )
    }

    #[test]
    fn map_sized_aura_has_uniform_body_damage_and_only_shapes_cancel_shots() {
        let mut g = crate::game::tests::room("twin", Mode::Sandbox, 8);
        g.enemies.clear();
        g.map.rects.clear();
        let center = [g.map.w / 2., g.map.h / 2.];
        let points = [
            [center[0] + 70., center[1]],
            [100., 100.],
            [g.map.w - 100., g.map.h - 100.],
        ];
        for (i, p) in g.players.values_mut().enumerate() {
            p.spawn(points[i % points.len()]);
        }
        g.players.get_mut(&3).unwrap().spawn(center);
        g.lab_level(1, 3, "context.shop.004", 285, false).unwrap();
        for card in [47, 53] {
            g.lab_level(1, 3, &format!("context.wave.{card:03}"), 1, false)
                .unwrap();
        }
        g.tick = 1;
        g.abilities();
        assert!(g.players[&3].aura > center[0].hypot(center[1]));
        g.support();
        g.support();
        for p in g.players.values() {
            assert_eq!(p.offense(false).ordinary, 1.1);
        }
        for pos in points {
            g.spawn("reptiloid", pos).unwrap();
        }
        for e in &mut g.enemies {
            e.hp = 1000.;
            e.max_hp = 1000.;
            e.motion.armor = Some(0.);
        }
        g.tick = HZ / 2;
        g.before_combat();
        g.abilities();
        assert!(
            g.enemies
                .iter()
                .all(|e| (1000. - e.hp - 17.6).abs() < 0.001)
        );
        for card in [4, 15] {
            g.lab_level(1, 3, &format!("context.wave.{card:03}"), 1, false)
                .unwrap();
        }
        g.geometry();
        let orb = g.field.shapes.iter().find(|s| s.orb).unwrap().a;
        let strip = g.field.shapes.iter().find(|s| !s.orb).unwrap();
        let bar = [
            (strip.a[0] + strip.b[0]) / 2.,
            (strip.a[1] + strip.b[1]) / 2.,
        ];
        let away = [center[0] - 500., center[1] + 200.];
        assert!(
            g.field
                .shapes
                .iter()
                .all(|s| !s.contains(away[0], away[1], 5.))
        );
        for (id, [x, y]) in [(300, orb), (301, bar), (302, away)] {
            assert!(g.map.free(x, y, 5.));
            g.bullets.push(Bullet {
                flight: Default::default(),
                id,
                owner: 123,
                kind: "hostile",
                r: 5.,
                x,
                y,
                vx: 0.,
                vy: 0.,
                expires: 999,
                ignore: None,
            });
        }
        g.geometry();
        assert_eq!(g.bullets.len(), 3);
        g.lab_level(1, 3, "context.wave.011", 1, false).unwrap();
        g.geometry();
        assert_eq!(
            g.bullets.iter().map(|b| b.id).collect::<Vec<_>>(),
            [301, 302]
        );
        g.lab_level(1, 3, "context.wave.022", 1, false).unwrap();
        g.geometry();
        assert_eq!(g.bullets.iter().map(|b| b.id).collect::<Vec<_>>(), [302]);
        g.tick = 3 * HZ;
        g.support();
        g.support();
        for p in g.players.values() {
            assert_eq!(p.protection.shield, 20.);
            assert_eq!(p.offense(false).ordinary, 1.1);
        }
    }

    #[test]
    fn simultaneous_rings_preserve_every_hit_roll_and_return() {
        let actual = trace(true);
        assert!(actual.0.len() > 150);
        assert_eq!(actual, trace(false));
    }

    #[test]
    fn millions_of_strip_contacts_count_once_and_queue_all_repeats() {
        let mut p = Player {
            class: Some(2),
            ..Default::default()
        };
        p.levels.insert("context.wave.027".into(), 1);
        p.levels.insert("context.wave.037".into(), 1000);
        p.refresh_build();
        let mut field = specialists::Field::default();
        for i in 0..2000 {
            field
                .shapes
                .push(shape(4 * i + 1, [10., 0.], [10., 0.], 30., true));
        }
        for i in 0..6000 {
            field
                .shapes
                .push(shape(4 * i, [0., 0.], [180., 0.], 12., false));
        }
        let mut log = Journal::default();
        for now in 1..=9 {
            p.orbits(now, &mut field, &mut [], &mut log);
            assert_eq!(field.rings.len(), 1);
            let count: u64 = field
                .rings
                .iter()
                .map(|s| {
                    (s.repeats as u64 + s.others.iter().map(|t| u64::from(t.2)).sum::<u64>())
                        * (s.active.len() as u64 + s.pending as u64)
                })
                .sum();
            assert_eq!(count, 12_012_000_000);
        }
        let json = serde_json::to_value(field.view(0, 9)).unwrap();
        let delta = serde_json::to_value(field.view(8, 9)).unwrap();
        assert_eq!(json["rings"][0]["group"], delta["rings"][0]["group"]);
        assert!(delta["rings"][0].get("others").is_none());
        assert_eq!(json["rings"].as_array().unwrap().len(), 1);
        assert_eq!(json["rings"][0]["others"].as_array().unwrap().len(), 1999);
        assert_eq!(json["rings"][0]["repeats"], 6000);
        assert_eq!(json["rings"][0]["count"], 2);
        assert_eq!(json["rings"][0]["start"], 1);
    }
}
