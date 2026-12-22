use super::*;
use rand::Rng;
use std::f32::consts::TAU;

#[derive(Default, Serialize)]
pub(super) struct State {
    pub dashes: Vec<u32>,
    pub reserve: Vec<u32>,
    pub streak: u32,
    #[serde(skip)]
    repeats: Vec<(u32, bool)>,
    #[serde(skip)]
    sweep: u32,
    #[serde(skip)]
    pub manual: bool,
    #[serde(skip)]
    pub held: bool,
}
#[derive(Default)]
pub(super) struct Flight {
    pub changed: u32,
    pub power: f32,
    pub origin: u32,
    pub start: u32,
    pub generation: u8,
    pub ac: bool,
    pub controlled_missile: bool,
    pub controlled_local: (f32, f32),
    pub drone_local: Option<(f32, f32)>,
    pub returned: bool,
    pub passed: Vec<u32>,
    pub bounce: u32,
    pub redirects: u32,
    pub pierces: u32,
    pub hostile_turn_at: u32,
    pub hostile_split_at: u32,
    pub hostile_homing: f32,
    pub hostile_target: u32,
    pub firewall_factor: f32,
}
#[derive(Default)]
pub(super) struct Status {
    pub stun: u32,
    pub disorient_until: u32,
    pub exposed: f32,
    pub resonance: f32,
    pub suppressed: f32,
    pub interval: u32,
    pub aura_interval: (u32, u32),
    pub slow_until: u32,
    pub slow: f32,
    pub burning: u32,
    pub source: u32,
}
impl Status {
    pub fn disorientation(&self, now: u32) -> f32 {
        if now < self.disorient_until { 0.7 } else { 1. }
    }
    pub fn attack_penalty(&self, now: u32) -> u32 {
        let local = if now < self.aura_interval.1 {
            self.aura_interval.0
        } else {
            0
        };
        // One attack-rate condition. Preserve the stronger effect without
        // erasing the lasting front mark when the enemy leaves an aura.
        self.interval.max(local)
    }

    pub fn attack_interval(&self, now: u32, base: u32) -> u32 {
        let penalty = self.attack_penalty(now);
        if penalty == 0 {
            return base;
        }
        // Each stored point removes a tenth of attack frequency, not of delay.
        (base as u64 * 10)
            .div_ceil((10 - penalty.min(9)) as u64)
            .min(u32::MAX as u64) as u32
    }

    pub fn speed(&self, now: u32) -> f32 {
        if now < self.slow_until {
            1. - self.slow.min(0.8)
        } else {
            1.
        }
    }
}
#[derive(Serialize)]
pub(super) struct Flame {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub end: u32,
    pub owner: u32,
    pub dps: f32,
}
pub(super) fn radial(
    out: &mut Vec<Bullet>,
    next: &mut u32,
    now: u32,
    owner: u32,
    point: [f32; 2],
    n: u32,
    kind: &'static str,
    power: f32,
    parent: Option<u32>,
    generation: u8,
) {
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        *next += 1;
        out.push(Bullet {
            flight: Flight {
                power,
                start: now,
                generation,
                ..Default::default()
            },
            ignore: parent,
            id: *next,
            owner,
            x: point[0],
            y: point[1],
            kind,
            r: if kind == "shard" { 2. } else { 3. },
            expires: now + if kind == "shard" { HZ / 2 } else { HZ * 3 / 2 },
            vx: a.cos() * 520.,
            vy: a.sin() * 520.,
        });
    }
}
impl Player {
    pub(super) fn spam_rate(&self) -> f32 {
        (self.rate()
            + 0.6 * self.skill(36) as f32
            + self.legend(4) as f32 * 0.25 * (self.spam.streak / HZ) as f32)
            * (1. - 0.3 * self.skill(37) as f32)
    }
    fn reload_spam(
        &mut self,
        now: u32,
        next: &mut u32,
        bullets: &mut Vec<Bullet>,
        rng: &mut StdRng,
    ) {
        let size = self.magazine();
        radial(
            bullets,
            next,
            now,
            self.id,
            [self.x, self.y],
            4 * self.skill(13),
            "shard",
            1.,
            None,
            0,
        );
        let delay = if self.skill(11) > 0 && rng.random_range(0..100) < 10 * self.skill(11) {
            0
        } else {
            self.reload_ticks()
        };
        if delay == 0 {
            self.ammo = size;
        } else if self.spam.reserve.len() < self.skill(14) as usize {
            self.spam.reserve.push(now + delay);
            self.ammo = size;
        } else {
            self.spam.reserve.push(now + delay);
            self.spam.reserve.sort_unstable();
            self.reload = self.spam.reserve.remove(0) - now;
            self.ammo = 0;
        }
    }
    pub(super) fn fire_spam(
        &mut self,
        now: u32,
        next: &mut u32,
        bullets: &mut Vec<Bullet>,
        rng: &mut StdRng,
    ) {
        let size = self.magazine();
        self.spam.reserve.retain(|&t| t > now);
        if self.reload > 0 {
            self.reload -= 1;
            if self.reload == 0 {
                self.ammo = size;
            }
        }
        if std::mem::take(&mut self.spam.manual) && self.reload == 0 && self.ammo < size {
            self.reload_spam(now, next, bullets, rng);
        }
        let held = self.fire || self.control.press;
        self.spam.streak = if held {
            (self.spam.streak + 1).min(10 * HZ)
        } else {
            self.spam.streak.saturating_sub(2)
        };
        let rate = self.spam_rate();
        let mut due = vec![];
        self.spam.repeats.retain(|&(t, free)| {
            if t <= now {
                due.push(free);
                false
            } else {
                true
            }
        });
        let mut queued = due.into_iter();
        loop {
            let free = if let Some(free) = queued.next() {
                free
            } else if held && self.reload == 0 && self.due(now, 8. * rate) {
                let n = self.skill(2) + 2 * self.skill(4);
                let extra = self.legend(11) > 0 && rng.random_ratio(1, 4);
                for i in 1..=n + u32::from(extra) {
                    let delay = (0.1 * HZ as f32 * i as f32 / (1. + 0.15 * self.skill(3) as f32))
                        .ceil() as u32;
                    self.spam
                        .repeats
                        .push((now + delay, i > n || self.skill(6) > 0));
                }
                false
            } else {
                break;
            };
            if !free && self.reload > 0 {
                continue;
            }
            let (guns, spread) = self.kit.volley.unwrap();
            let count = if free { guns } else { guns.min(self.ammo) };
            if count == 0 {
                continue;
            }
            for i in 0..count + self.skill(7) {
                let bonus = i >= count;
                let consume = !free
                    && !bonus
                    && (self.skill(12) == 0 || rng.random_range(0..100) >= 15 * self.skill(12));
                if consume {
                    self.ammo -= 1;
                }
                let last = consume && self.ammo == 0;
                let power = (1. + if last { self.skill(9) as f32 } else { 0. })
                    * (1. + self.legend(15) as f32 * (1. - self.ammo as f32 / size as f32));
                let offset = if bonus {
                    18.
                } else {
                    (i as f32 - (count - 1) as f32 / 2.) * 5.
                };
                let aim = if self.legend(13) > 0 {
                    self.angle - offset.atan2(self.control.cursor.max(1.))
                } else if count > 1 && !bonus {
                    self.angle + spread * (i as f32 / (count - 1) as f32 - 0.5)
                } else {
                    self.angle
                };
                let speed =
                    760. * (1. + self.bonus("spammer.speed")) * (1. + self.skill(39) as f32);
                let lifetime = 1.5 * (1. + self.bonus("spammer.range"))
                    / (1. + self.bonus("spammer.speed"))
                    * (1. - 0.25 * self.skill(39) as f32);
                *next += 1;
                bullets.push(Bullet {
                    flight: Flight {
                        power,
                        start: now,
                        ..Default::default()
                    },
                    ignore: None,
                    id: *next,
                    owner: self.id,
                    x: self.x - self.angle.sin() * offset,
                    y: self.y + self.angle.cos() * offset,
                    kind: "bullet",
                    expires: now + (lifetime * HZ as f32).ceil() as u32 + 1,
                    r: 3.
                        * (1.
                            + self.bonus("spammer.size")
                            + 0.30 * self.skill(37) as f32
                            + 0.75 * self.skill(41) as f32),
                    vx: aim.cos() * speed,
                    vy: aim.sin() * speed,
                });
                if last {
                    if self.legend(12) > 0 {
                        radial(
                            bullets,
                            next,
                            now,
                            self.id,
                            [self.x, self.y],
                            12,
                            "bullet",
                            1.,
                            None,
                            0,
                        );
                    }
                    self.reload_spam(now, next, bullets, rng);
                }
            }
        }
    }
    pub fn sweep_due(&mut self, now: u32, alt: bool) -> bool {
        if alt {
            self.secondary_until = now + self.ability_ticks(false);
            if self.skill(35) > 0 {
                self.spam.sweep = now + HZ / 4;
            }
        }
        alt || self.spam.sweep == now
    }
}
impl Game {
    pub(super) fn fire_effects(&mut self) {
        let now = self.tick;
        self.field.flames.retain(|f| f.end > now);
        for p in self
            .players
            .values()
            .filter(|p| p.class == Some(0) && p.skill(24) > 0 && p.dash_ticks > 0 && now % 3 == 0)
        {
            self.field.flames.push(Flame {
                x: p.x,
                y: p.y,
                r: 36.,
                end: now + HZ * 3,
                owner: p.id,
                dps: 5. * (1. + 0.25 * p.skill(24) as f32),
            });
        }
        let mut transfer = vec![];
        for e in &mut self.enemies {
            if now % (HZ / 4) == 0 {
                if let Some(f) = self
                    .field
                    .flames
                    .iter()
                    .filter(|f| (e.x - f.x).hypot(e.y - f.y) <= f.r + e.r)
                    .max_by(|a, b| a.dps.total_cmp(&b.dps))
                {
                    e.impact(now, f.owner, f.dps / 4., &mut self.journal);
                }
                if e.status.burning >= now && e.status.source > 0 {
                    e.impact(now, e.status.source, 1.25, &mut self.journal);
                }
            }
            if e.hp <= 0.
                && e.status.burning >= now
                && self
                    .players
                    .get(&e.status.source)
                    .is_some_and(|p| p.legend(10) > 0)
            {
                transfer.push((e.status.source, e.x, e.y));
            }
        }
        for (owner, x, y) in transfer {
            for e in self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0. && (e.x - x).hypot(e.y - y) <= 150.)
            {
                e.status.source = owner;
                e.status.burning = now + 3 * HZ;
            }
        }
    }
}
impl Bullet {
    pub fn spam_active(&self, p: &Player) -> bool {
        self.kind == "bullet" || self.kind == "shard" && p.legend(1) > 0
    }
    pub fn end_path(&self, p: &Player, next: &mut u32, out: &mut Vec<Bullet>, now: u32) {
        if self.kind == "bullet" && self.flight.generation == 0 {
            radial(
                out,
                next,
                now,
                p.id,
                [self.x, self.y],
                2 * p.skill(29),
                "shard",
                1.,
                self.ignore,
                0,
            );
        }
    }
    pub fn wall(&mut self, p: &Player, map: &Map, x: f32, now: u32) -> bool {
        if !self.spam_active(p) || self.flight.bounce >= p.skill(16).max(p.legend(7)) {
            return false;
        }
        let horizontal = !map.free(x, self.y, self.r);
        if horizontal {
            self.vx *= -1.;
        } else {
            self.vy *= -1.;
        }
        self.flight.bounce += 1;
        self.flight.changed = now;
        if p.legend(7) > 0 {
            self.vx *= 1.15;
            self.vy *= 1.15;
        }
        true
    }
    pub fn continue_after(&mut self, p: &Player, enemies: &[Enemy], i: usize, now: u32) -> bool {
        if !self.spam_active(p) {
            return false;
        }
        let f = &mut self.flight;
        f.passed.push(enemies[i].id);
        if f.pierces < p.skill(15).max(p.legend(6)) {
            f.pierces += 1;
            return true;
        }
        if f.redirects < p.skill(17) {
            let d = |e: &Enemy| (e.x - self.x).hypot(e.y - self.y);
            if let Some(e) = enemies
                .iter()
                .filter(|e| e.hp > 0. && !f.passed.contains(&e.id) && d(e) < 360.)
                .min_by(|a, b| d(a).total_cmp(&d(b)))
            {
                let a = (e.y - self.y).atan2(e.x - self.x);
                let speed = self.vx.hypot(self.vy);
                self.vx = speed * a.cos();
                self.vy = speed * a.sin();
                f.changed = now;
                f.redirects += 1;
                return true;
            }
        }
        false
    }
}

impl State {
    pub fn clear_pending(&mut self) {
        self.sweep = 0;
        self.repeats.clear();
    }
}
