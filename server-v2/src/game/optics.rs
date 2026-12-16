//! Beam geometry and damage share the same clipped segments. Secondary paths
//! carry a finite generation, remaining path length and explicit source.
use super::*;
use rand::Rng;
use specialists::Line;
use std::collections::{BTreeSet, VecDeque};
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
                self.optics
                    .boosts
                    .push(now + self.cd(12, false) * (1 + self.skill(67)));
                self.secondary_until = if self.optics.boosts.len() > self.skill(48) as usize {
                    self.optics.boosts[0]
                } else {
                    now + 1
                };
                if self.skill(49) > 0 {
                    self.optics.repeat = now + duration;
                }
                if self.skill(51) > 0 {
                    self.kit.power = if self.legend(1) > 0 {
                        self.kit.power + 1.
                    } else {
                        self.capacity()
                    };
                }
            }
        }
        if std::mem::take(&mut self.shift) && now >= self.shift_until {
            self.boost_until = now + (4 + self.skill(52)) * HZ;
            self.protection.shield += 30. * self.skill(54) as f32 * self.shield();
            self.optics.shifts.retain(|&t| t > now);
            self.optics.shifts.push(now + self.cd(10, true));
            self.shift_until = if self.optics.shifts.len() > self.skill(56) as usize {
                self.optics.shifts[0]
            } else {
                now + 1
            };
        }
    }
    fn energy(&mut self, firing: bool, alt: bool) -> bool {
        let prep = if self.skill(38) > 0 {
            0
        } else {
            (30. / (1. + 0.30 * self.skill(37) as f32)).ceil() as u32
        };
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
        let width = 16.
            * (1. + p.bonus("compiler.width"))
            * (1. - 0.3 * p.skill(59) as f32)
            * (1. + p.skill(60) as f32)
            * (1. + 0.5 * p.skill(63) as f32)
            * if alt {
                1. + 0.3 * p.skill(45) as f32
            } else {
                1.
            };
        let range = 760. * (1. + p.bonus("compiler.range")) * (1. + p.skill(61) as f32);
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
        let mut queue = VecDeque::new();
        let mut focus = BTreeSet::new();
        let mut affected = BTreeSet::new();
        let mut contacts = BTreeSet::new();
        let mut splash = vec![];
        let tick = now >= p.shot;
        let heat_enabled = p.skill(21) + p.legend(3) + p.legend(9) + p.skill(34) > 0;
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
                .distance(ray.origin, ray.angle, ray.range, width / 2.);
            if length <= 0. {
                continue;
            }
            let mut end = [x + length * dx, y + length * dy];
            let mut hits: Vec<_> = self
                .enemies
                .iter()
                .enumerate()
                .filter(|(_, e)| e.hp > 0. && e.id != ray.ignore)
                .filter_map(|(i, e)| {
                    contact(ray.origin, end, [e.x, e.y], e.r + width / 2.).map(|t| (t, i))
                })
                .collect();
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
            f.lines.push(Line {
                start: ray.origin,
                end,
                width,
                kind: if !active {
                    "aim"
                } else if alt {
                    "overdrive"
                } else {
                    "beam"
                },
                until: now + 1,
            });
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
                p.optics.reflected.push(line);
            }
            let prism = optical && p.skill(9) + p.legend(6) > 0 && ray.depth < 1 + 2 * p.legend(6);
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
                    *h += 20. * (1. + 0.2 * p.skill(22) as f32) * (1. + 2. * p.skill(66) as f32)
                        / HZ as f32;
                    if p.legend(3) == 0 {
                        *h = h.min(100.);
                    }
                    if *h >= 100. {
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
                    let pen = if p.legend(4) > 0 {
                        1.
                    } else if hot {
                        0.4 * (1. + 0.2 * p.skill(24) as f32)
                    } else {
                        0.
                    };
                    let mut damage = ray.power
                        * (1. + 0.25 * (heat / 100.).floor())
                        * if hot { 1. + p.skill(28) as f32 } else { 1. };
                    let bonus =
                        p.legend(4) as f32 + if hot { 0.5 * p.skill(25) as f32 } else { 0. };
                    damage += (e.protection.shield - damage).clamp(0., bonus * damage);
                    if p.legend(2) > 0 && affected.insert(e.id) {
                        damage += 0.005 * e.max_hp / 8.;
                    }
                    e.armored_hit(now, p.id, damage, pen, &mut self.journal);
                    if e.hp == 0. && p.legend(8) > 0 && !ray.secondary {
                        p.optics.bursts.push(([e.x, e.y], now + HZ));
                    }
                }
            }
            if p.skill(41) + p.legend(13) > 0 {
                self.bullets.retain(|b| {
                    if b.kind != "hostile"
                        || contact(ray.origin, end, [b.x, b.y], width / 2. + b.r).is_none()
                        || !contacts.insert(b.id)
                        || p.optics.touching.contains(&b.id)
                    {
                        return true;
                    }
                    if self.rng.random_range(0..100) >= 25 + 10 * p.skill(42) {
                        return true;
                    }
                    if p.legend(13) > 0 {
                        p.optics.blocked += 1;
                    }
                    if p.skill(43) > 0 {
                        p.restore(2.);
                    }
                    p.protection.shield += 2. * p.skill(44) as f32 * p.shield();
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
        p.optics.touching = contacts;
        if tick && (ready || !p.optics.bursts.is_empty()) {
            p.shot = now + HZ / 8;
        }
        for center in splash {
            for e in &self.enemies {
                if !focus.contains(&e.id) && (center[0] - e.x).hypot(center[1] - e.y) < 120. {
                    let h = f.heat.entry(e.id).or_default();
                    *h = (*h + 10. / HZ as f32).min(100.);
                    focus.insert(e.id);
                }
            }
        }
        p.optics.lingering.retain(|r| r.end > now);
        let mut residual = BTreeMap::<usize, f32>::new();
        for r in &p.optics.lingering {
            let l = r.line;
            f.lines.push(Line {
                start: l.start,
                end: l.end,
                width: l.width,
                kind: "thermal",
                until: now + 1,
            });
            for (i, e) in self.enemies.iter().enumerate() {
                if contact(l.start, l.end, [e.x, e.y], l.width / 2. + e.r).is_some() {
                    *residual.entry(i).or_default() += l.power;
                    if r.heat && focus.insert(e.id) {
                        let h = f.heat.entry(e.id).or_default();
                        *h = (*h + 20. / HZ as f32).min(100.);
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
    }
}
