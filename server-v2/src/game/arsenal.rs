use super::*;
use specialists::Line;
use std::f32::consts::TAU;
#[derive(Serialize)]
pub(super) struct Drone {
    pub x: f32,
    pub y: f32,
    angle: f32,
}
// Only used to deduplicate a physical dose and its own spray; never a
// world entity ID or a wire-format field.
pub(super) fn drone_tag(slot: usize) -> u32 {
    u32::MAX - slot as u32
}
pub(super) fn nearest(
    enemies: &[Enemy],
    now: u32,
    origin: [f32; 2],
    range: f32,
    skip: &[usize],
) -> Option<usize> {
    enemies
        .iter()
        .enumerate()
        .filter(|(i, e)| e.hp > 0. && !infection::controlled(e, now) && !skip.contains(i))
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
        let Some(auto) = self
            .players
            .values()
            .find(|p| p.class == Some(1) && p.hp > 0.)
        else {
            return;
        };
        let owner = auto.id;
        let has_drones = auto.level("autocomplete.wave.019")
            + auto.level("autocomplete.boss.002")
            + auto.level("autocomplete.boss.003")
            + auto.legend(10)
            + auto.legend(11)
            + auto.legend(12)
            > 0;
        let aura = has_drones
            .then(|| {
                self.players
                    .values()
                    .find(|p| p.class == Some(2))
                    .map(|p| context::support_profile(p, false))
            })
            .flatten();
        let p = self.players.get_mut(&owner).unwrap();
        if p.skill(14) + p.legend(15) + p.legend(5) + p.skill(71) > 0 {
            p.control.automatic += (1. + 0.75 * p.skill(71) as f64)
                * (1. + 0.25 * p.per_boss("autocomplete.boss.015") as f64)
                * (1. + 0.2 * p.level("autocomplete.wave.015") as f64)
                / (1.6 * HZ as f64);
            let launches = p.control.automatic.floor() as u32;
            p.control.automatic -= launches as f64;
            while p
                .computer
                .auto_repeat
                .first_key_value()
                .is_some_and(|(&at, _)| at < now)
            {
                p.computer.auto_repeat.pop_first();
            }
            let repeats = p.computer.auto_repeat.remove(&now).unwrap_or_default();
            if launches + repeats > 0
                && let Some(i) = nearest(&self.enemies, now, [p.x, p.y], 760., &[])
            {
                if launches > 0 && p.legend(5) > 0 {
                    for j in 1..=p.skill(2) {
                        let at = now + (j as f32 * 0.18 * HZ as f32).ceil() as u32;
                        *p.computer.auto_repeat.entry(at).or_default() += launches;
                    }
                }
                let e = &self.enemies[i];
                let aim = (e.y - p.y).atan2(e.x - p.x);
                let count = 1 + p.skill(17) + p.legend(5) * (p.rockets() - 1 + p.skill(11));
                let heavy = p.legend(5) > 0 && p.skill(4) > 0;
                for _ in 0..launches + repeats {
                    for j in 0..count + u32::from(heavy) {
                        let is_heavy = j == count;
                        let a = if is_heavy {
                            aim
                        } else {
                            aim + (j as f32 - (count - 1) as f32 * 0.5) * 0.14
                        };
                        self.next += 1;
                        self.bullets.push(Bullet {
                            flight: spam::Flight {
                                power: if is_heavy { 2. } else { 0. },
                                ..Default::default()
                            },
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
        }
        if !has_drones {
            return;
        }
        let base_rate = (1.
            + 0.05
                * (1 + p.level("autocomplete.wave.020")) as f64
                * p.level("autocomplete.boss.002") as f64)
            * 1.5
            * (1. + 0.15 * p.level("autocomplete.wave.022") as f64)
            / HZ as f64;
        let previous_phase = p.control.drone_clock;
        p.control.drone_clock += base_rate;
        p.control.drone_clock -= p.control.drone_clock.floor();
        let forced = u32::from(std::mem::take(&mut p.computer.drone_salvo));
        let raw = 2 + p.skill(20) + 4 * p.skill(72);
        let count = if p.legend(11) > 0 {
            1
        } else if p.skill(24) > 0 {
            raw.div_ceil(2)
        } else {
            raw
        };
        p.computer.drone_support.resize(
            count as usize,
            network::DroneSupport {
                clock: previous_phase,
                ..Default::default()
            },
        );
        for j in 0..count {
            let a = TAU * (j as f32 / count as f32 + now as f32 / (4. * HZ as f32));
            let (x, y) = (p.x + a.cos() * 78., p.y + a.sin() * 78.);
            let local_aura = aura.map_or(context::Support::default(), |(point, r, boost)| {
                if (x - point[0]).hypot(y - point[1]) <= r {
                    boost
                } else {
                    context::Support::default()
                }
            });
            let state = &mut p.computer.drone_support[j as usize];
            state.tonic.expire(now);
            state.clock += base_rate * (1. + f64::from(local_aura.rate + state.tonic.rate));
            let shots = state.clock.floor() as u32;
            state.clock -= shots as f64;
            let shots = shots + forced;
            let local = (local_aura.damage, state.tonic.damage);
            let target = nearest(&self.enemies, now, [x, y], 620., &[]);
            let angle = target.map_or(a, |i| (self.enemies[i].y - y).atan2(self.enemies[i].x - x));
            self.field.drones.push(Drone { x, y, angle });
            if target.is_none() {
                continue;
            }
            if now % (HZ * 3 / 2) == 0 && p.level("autocomplete.boss.003") > 0 {
                self.next += 1;
                self.bullets.push(Bullet {
                    flight: spam::Flight {
                        drone_local: Some(local),
                        ..Default::default()
                    },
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
            let multiplier = if p.legend(11) > 0 {
                3. * raw as f32
            } else if p.skill(24) > 0 && j < raw / 2 {
                5.
            } else {
                1.
            };
            if p.legend(12) > 0 && shots > 0 {
                network::Electricity {
                    now,
                    enemies: &mut self.enemies,
                    log: &mut self.journal,
                    lines: &mut self.field.lines,
                    fields: &mut self.field.electric,
                    rng: &mut self.rng,
                }
                .arc_source(
                    p,
                    [x, y],
                    None,
                    13. * multiplier,
                    network::AttackSupport::Drone(local),
                );
            }
            let extra = p.level("autocomplete.wave.023");
            for _ in 0..shots {
                for k in 0..=extra {
                    let dir = angle + 0.07 * (k as f32 - extra as f32 * 0.5);
                    self.next += 1;
                    self.bullets.push(Bullet {
                        flight: spam::Flight {
                            power: multiplier,
                            drone_local: Some(local),
                            ..Default::default()
                        },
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
        matches!(
            self.kind,
            "missile" | "auto_missile" | "barrage" | "echo_missile"
        )
    }
    pub(super) fn power_multiplier(&self) -> f32 {
        let power = if self.flight.power > 0. {
            self.flight.power
        } else {
            1.
        };
        power
            * if self.flight.firewall_factor > 0. {
                self.flight.firewall_factor
            } else {
                1.
            }
    }
    pub(super) fn strength(&self, p: &Player) -> f32 {
        match self.kind {
            "missile" | "echo_missile" => 120. * (1. - 0.25 * p.skill(71) as f32),
            "barrage" => 120. * (1. + p.bonus("autocomplete.secondary_damage")),
            "auto_missile" => 48. * (1. + 0.25 * p.level("autocomplete.wave.016") as f32),
            "drone" => {
                (13. + p.computer.drone_bonus)
                    * (1. - 0.25 * p.skill(72) as f32)
                    * (1.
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
    pub map: &'a Map,
    pub rng: &'a mut StdRng,
    pub electric: &'a mut Vec<network::Field>,
    pub flames: &'a mut Vec<spam::Flame>,
    pub enemies: &'a mut [Enemy],
    pub grid: &'a Spatial,
    pub log: &'a mut Journal,
    pub next: &'a mut u32,
    pub spawned: &'a mut Vec<Bullet>,
    pub lines: &'a mut Vec<Line>,
}
impl Impacts<'_> {
    pub fn hit(&mut self, b: &Bullet, p: &mut Player, i: usize) {
        let flight = ((2.4 * HZ as f32).ceil() - (b.expires.saturating_sub(self.now)) as f32)
            .max(0.)
            / HZ as f32;
        let damage = b.strength(p)
            * if b.homing() {
                1. + (0.25 * flight).min(1.) * p.level("autocomplete.boss.007") as f32
            } else {
                1.
            };
        let spam = p.class == Some(0) && b.spam_active(p);
        let target = &mut self.enemies[i];
        let mut damage = damage * b.power_multiplier();
        if b.homing() {
            damage *= (1. + 0.6 * p.skill(70) as f32) * (1. + 1.5 * p.skill(74) as f32);

            if p.skill(12) > 0 {
                target.status.slow_until = self.now + 2 * HZ;
                target.status.slow = 0.1 * p.skill(12) as f32;
            }
        }
        if b.kind == "reflected" && p.class == Some(6) && p.legend(13) > 0 {
            if p.skill(39) > 0 {
                target.status.slow_until = self.now + 2 * HZ;
                target.status.slow = 0.1 * p.skill(39) as f32;
            }
            if p.skill(40) > 0 {
                target.status.interval = p.skill(40);
            }
        }
        if spam {
            let f = &b.flight;
            damage *= (1. - 0.2 * p.skill(36) as f32)
                * (1. + 0.6 * p.skill(37) as f32)
                * (1. + 1.5 * p.skill(41) as f32)
                * (1.
                    + 0.25 * (p.legend(6) * f.pierces) as f32
                    + 0.15 * (p.legend(7) * f.bounce) as f32);

            if p.skill(21) > 0 && rand::Rng::random_range(self.rng, 0..100) < p.skill(21) * 10 {
                target.status.stun = self.now + HZ / 3;
            }
            if p.skill(22) > 0 {
                target.status.slow_until = self.now + HZ * 2;
                target.status.slow = 0.08 * p.skill(22) as f32;
            }
            if p.skill(30) + p.legend(10) > 0 {
                target.status.burning = self.now + 3 * HZ;
                target.status.source = p.id;
            }
            if p.skill(18) > 0 && !target.boss {
                let dist = 12. * (1. + 0.2 * p.skill(18) as f32) / b.vx.hypot(b.vy).max(1.);
                let (x, y) = (target.x + b.vx * dist, target.y + b.vy * dist);
                if self.map.free(x, y, target.r) {
                    target.x = x;
                    target.y = y;
                }
            }
        }
        let (x, y) = (target.x, target.y);
        let parent = target.id;
        // The general offense bonus is applied inside armored_hit. The rocket
        // keeps its compatible missile effects, but the controlled attacker
        // gets only the share granted by Command Inheritance, even on retarget.
        let origin = (
            if b.homing() {
                0.5 * p.skill(13) as f32
            } else if spam {
                0.2 * p.skill(19) as f32
            } else {
                0.
            },
            b.kind,
            b.id,
        );
        if b.flight.controlled_missile {
            target.armored_hit_controlled(
                self.now,
                p,
                damage,
                origin,
                b.flight.controlled_local,
                self.log,
            );
        } else if let Some((aura, tonic)) = b.flight.drone_local {
            target.armored_hit_local(self.now, p, damage, 0., origin, aura, tonic, self.log);
        } else {
            target.armored_hit_shared(
                self.now,
                p.id,
                damage,
                if spam { 0.08 * p.skill(20) as f32 } else { 0. },
                origin,
                1.,
                self.log,
            );
        }
        // Only a primary bullet can create fragments. They are processed next tick.
        if b.kind == "bullet" && p.legend(3) > 0 && b.flight.generation < 2 {
            let generation = b.flight.generation + 1;
            spam::radial(
                self.spawned,
                self.next,
                self.now,
                p.id,
                [x, y],
                3,
                "bullet",
                1. - 0.4 * generation as f32,
                Some(parent),
                generation,
            );
        }
        if b.kind == "bullet" || spam && p.legend(1) > 0 {
            let mut count = 2 * p.skill(28).max(p.legend(1));
            if p.level("spammer.wave.027") + p.level("spammer.boss.005") > 0 {
                let power = p.level("spammer.boss.005") as f32;
                let radius = 70. * (1. + power).sqrt();
                if p.skill(32) > 0 {
                    self.flames.push(spam::Flame {
                        x,
                        y,
                        r: radius,
                        end: self.now + 3 * HZ,
                        owner: p.id,
                        dps: 5.,
                    });
                }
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
            if b.kind == "shard" {
                count = 0;
            }
            for n in 0..count {
                let a = TAU * n as f32 / count as f32;
                *self.next += 1;
                self.spawned.push(Bullet {
                    flight: spam::Flight {
                        start: self.now,
                        ..Default::default()
                    },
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
        if p.class == Some(1) {
            if b.kind == "drone" && self.enemies[i].hp <= 0. && p.legend(10) > 0 {
                p.computer.drone_bonus += 0.5;
            }
            if b.kind == "echo_missile" && self.enemies[i].hp <= 0. {
                self.enemies[i].signal.no_spawn = true;
            }
            let chance = match b.kind {
                "drone" => 15 * p.skill(42),
                "barrage" if p.skill(45) > 0 => 100,
                "auto_missile" if p.skill(44) > 0 => 30,
                _ => {
                    25 * p
                        .skill(41)
                        .max(p.legend(4))
                        .max(p.legend(8))
                        .max(p.legend(14))
                }
            };
            if chance > 0 && rand::Rng::random_range(self.rng, 0..100) < chance + 10 * p.skill(47) {
                network::control(self.enemies, i, p, self.now);
            }
            if b.homing()
                && (p.skill(53) + p.legend(9) > 0 || b.kind == "barrage" && p.skill(57) > 0)
                || b.kind == "drone" && p.skill(56) > 0
            {
                network::Electricity {
                    now: self.now,
                    enemies: self.enemies,
                    log: self.log,
                    lines: self.lines,
                    fields: self.electric,
                    rng: self.rng,
                }
                .arc_source(
                    p,
                    [x, y],
                    Some(i),
                    damage * 0.35,
                    network::AttackSupport::projectile(b),
                );
            }
        }
    }
}
