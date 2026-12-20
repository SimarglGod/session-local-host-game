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
impl Game {
    pub(super) fn support(&mut self) {
        let now = self.tick;
        let Some(c) = self.players.values().find(|p| p.class == Some(2)) else {
            return;
        };
        let (x, y, r) = (
            c.x,
            c.y,
            if c.hp > 0. {
                if c.aura == 0. { 180. } else { c.aura }
            } else {
                -1.
            },
        );
        let solo = self.players.len() == 1;
        let cover = c.legend(13) > 0;
        let stay = c.skill(57) > 0;
        let strength = (1. + 0.4 * c.skill(56) as f32 + if solo && stay { 0.15 } else { 0. })
            * (1. + c.legend(10) as f32)
            * (1. + c.skill(90) as f32);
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
                });
            }
        }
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
                p.stats.aura = inside(p.x, p.y).amplified(1. + 0.5 * p.l(4));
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
        for u in &mut self.field.units {
            u.aura = inside(u.x, u.y);
            if now % HZ == 0 {
                combat::heal(&mut u.hp, u.max_hp, u.aura.regen);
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
    pairs: BTreeSet<(u32, u32)>,
    clock: f32,
    timer: f32,
    ring_timer: f32,
}
#[derive(Serialize)]
pub(super) struct Ring {
    pos: [f32; 2],
    r: f32,
    limit: f32,
    returning: bool,
    start: u32,
    #[serde(skip)]
    hits: BTreeSet<u32>,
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
        for j in 0..=self.skill(37) {
            out.push(Ring {
                pos,
                r: 0.,
                limit: self.aura.max(180.),
                returning: false,
                start: now + 8 * j,
                hits: Default::default(),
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
                    end: now + 3 * HZ,
                });
            }
        }
        if alt {
            self.aura_state.alts.retain(|&t| t > now);
            self.aura_state.alts.push(
                now + (self.cd(12, false) as f32 * (1. + 0.5 * self.skill(91) as f32)) as u32,
            );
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
            e.status.interval = 0;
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
            e.status.interval = (3 * self.skill(45)).min(9);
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
        let mut pairs = BTreeSet::new();
        let balls: Vec<_> = f.shapes.iter().filter(|s| s.orb).collect();
        for (i, s) in balls.iter().enumerate() {
            if (self.skill(10) + self.legend(4) > 0 && now % (3 * HZ) == 0)
                || (self.skill(28) > 0 && self.aura_state.pressed == now)
            {
                self.rings(now, s.a, &mut f.rings);
            }
            if self.skill(27) > 0 {
                for bar in f
                    .shapes
                    .iter()
                    .filter(|v| !v.orb && v.contains(s.a[0], s.a[1], s.r))
                {
                    let key = (s.key, bar.key);
                    pairs.insert(key);
                    if !self.aura_state.pairs.contains(&key) {
                        self.rings(now, s.a, &mut f.rings);
                    }
                }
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
                        e.impact(now, self.id, 20., log);
                    }
                }
            }
        }
        self.aura_state.pairs = pairs;
        f.rings.retain_mut(|ring| {
            if now < ring.start {
                return true;
            }
            ring.r += if ring.returning { -300. } else { 300. } / HZ as f32;
            for e in enemies.iter_mut().filter(|e| e.hp > 0.) {
                if ((e.x - ring.pos[0]).hypot(e.y - ring.pos[1]) - ring.r).abs() <= e.r + 3.
                    && ring.hits.insert(e.id)
                {
                    e.impact(now, self.id, 25. * (1. + 0.2 * self.skill(35) as f32), log);
                }
            }
            if ring.r >= ring.limit && !ring.returning {
                if self.skill(38) == 0 {
                    return false;
                }
                ring.returning = true;
                ring.hits.clear();
            }
            ring.r > 0.
        });

        if now % (HZ / 2) == 0 {
            for e in enemies.iter_mut().filter(|e| e.hp > 0.) {
                let power = f
                    .echoes
                    .iter()
                    .filter(|a| (a.pos[0] - e.x).hypot(a.pos[1] - e.y) <= a.r + e.r)
                    .map(|a| a.power)
                    .fold(0., f32::max);
                if power > 0. {
                    e.impact(now, self.id, power, log);
                }
            }
        }
    }
}
