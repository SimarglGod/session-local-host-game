use super::*;
use rand::Rng;
#[derive(Default, Serialize, Clone, Copy)]
pub(super) struct Tonic {
    pub until: u32,
    pub regen: f32,
    pub armor: f32,
    pub damage: f32,
    pub speed: f32,
    pub rate: f32,
    pub haste: f32,
    pub reload: f32,
}
#[derive(Default)]
pub(super) struct Condition {
    until: u32,
    slow: f32,
    weak: f32,
    vulnerable: f32,
}
impl Condition {
    pub fn output(&self, t: u32) -> f32 {
        if t < self.until {
            1. / (1. + self.weak)
        } else {
            1.
        }
    }
    pub fn mobility(&self, t: u32) -> f32 {
        if t < self.until {
            1. / (1. + self.slow)
        } else {
            1.
        }
    }
    pub fn incoming(&self, t: u32) -> f32 {
        if t < self.until {
            1. + self.vulnerable
        } else {
            1.
        }
    }
}
#[derive(Default, Clone, Copy)]
struct Formula {
    tonic: Tonic,
    heal: f32,
    barrier: f32,
    duration: u32,
    cleanse: bool,
    excess: bool,
    critical: bool,
    legendary: bool,
}
impl Formula {
    fn mix(owner: &Player, dose: f32) -> Self {
        let pos = dose * (1. + owner.bonus("patcher.positive"));
        let stim = pos * (1. + 0.5 * owner.level("patcher.wave.022") as f32);
        let mut result = Self {
            tonic: Tonic {
                regen: 2. * pos * owner.level("patcher.wave.009") as f32,
                armor: 6. * pos * owner.level("patcher.wave.010") as f32,
                damage: 0.1 * stim * owner.level("patcher.wave.017") as f32,
                rate: 0.1 * stim * owner.level("patcher.wave.018") as f32,
                speed: 0.1 * stim * owner.level("patcher.wave.019") as f32,
                haste: 0.15 * stim * owner.level("patcher.wave.020") as f32,
                reload: 0.15 * stim * owner.level("patcher.wave.021") as f32,
                until: 0,
            },
            heal: 4. * dose * (1. + owner.bonus("patcher.healing")),
            barrier: 15. * pos * owner.level("patcher.wave.011") as f32,
            duration: 0,
            cleanse: owner.level("patcher.wave.012") > 0,
            excess: owner.level("patcher.wave.015") > 0,
            critical: owner.level("patcher.wave.014") > 0,
            legendary: owner.level("patcher.boss.004") > 0,
        };
        let t = &result.tonic;
        if t.regen + t.armor + t.damage + t.rate + t.speed + t.haste + t.reload > 0. {
            result.duration =
                (6. * HZ as f32
                    * (1. + owner.bonus("patcher.duration"))
                    * (1. + owner.level("patcher.wave.023") as f32)) as u32;
        }
        result
    }
}

#[derive(Serialize)]
pub(super) struct Needle {
    id: u32,
    owner: u32,
    pub x: f32,
    pub y: f32,
    angle: f32,
    #[serde(skip)]
    remaining: f32,
    #[serde(skip)]
    formula: Formula,
    #[serde(skip)]
    pierced: Vec<u32>,
    #[serde(skip)]
    fifth: bool,
    dose: f32,
    experimental: bool,
    #[serde(skip)]
    healed: Vec<u32>,
}
fn treat(
    p: &mut Player,
    now: u32,
    owner: u32,
    experimental: bool,
    formula: Formula,
    rng: &mut StdRng,
    log: &mut Journal,
) {
    if formula.cleanse {
        p.stats.slow_until = 0;
    }
    if formula.duration > 0 {
        p.stats.tonic = formula.tonic;
        let amp = 1. + 0.5 * p.l(4);
        let t = &mut p.stats.tonic;
        t.regen *= amp;
        t.armor *= amp;
        t.speed *= amp;
        t.rate *= amp;
        t.damage *= amp;
        t.haste *= amp;
        t.reload *= amp;
        t.until = now + formula.duration;
    }
    let ratio = p.hp / p.max_hp as f32;
    let amount = formula.heal
        * p.healing()
        * if formula.critical && ratio < 0.4 {
            2.
        } else {
            1.
        }
        * if formula.legendary {
            3. - 2. * ratio
        } else {
            1.
        };
    let gain = combat::heal(&mut p.hp, p.max_hp as f32, amount);
    let shield = formula.barrier + if formula.excess { amount - gain } else { 0. };
    p.protection.shield += shield * p.shield();
    if gain > 0. {
        log.record(now, "heal", owner, p.id, [p.x, p.y], gain);
    }
    if experimental {
        match rng.random_range(0..3) {
            0 => p.kit.speed += 0.001,
            1 => p.kit.armor += 0.002,
            _ => p.kit.regen += 0.002,
        }
        p.kit.mutations += 1;
        log.record(now, "mutation", owner, p.id, [p.x, p.y], 1.);
    }
}
impl Game {
    pub(super) fn patcher(&mut self) {
        let now = self.tick;
        if let Some(p) = self.players.values_mut().find(|p| p.class == Some(7)) {
            if p.hp <= 0. {
                p.control.history.clear();
                p.kit.anchor = None;
            } else {
                let history = &mut p.control.history;
                history.push_back((now, p.x, p.y, p.hp));
                while history.front().is_some_and(|s| s.0 + 4 * HZ < now) {
                    history.pop_front();
                }
                let past = history
                    .front()
                    .copied()
                    .filter(|s| s.0 + 4 * HZ == now && self.map.free(s.1, s.2, R));
                p.kit.anchor = past.map(|s| (s.1, s.2));
                if std::mem::take(&mut p.shift)
                    && now >= p.shift_until
                    && let Some((_, x, y, hp)) = past
                {
                    p.x = x;
                    p.y = y;
                    let restore = (hp - p.hp).max(0.) * 0.6;
                    let gain = combat::heal(&mut p.hp, p.max_hp as f32, restore);
                    p.shift_until = now + p.cd(8, true);
                    self.journal.record(now, "rewind", p.id, p.id, [x, y], gain);
                }
                if p.ready_alt(now, 12) {
                    p.kit.active = now + (6 + p.level("patcher.wave.076")) * HZ;
                }
                if p.reload > 0 {
                    p.reload -= 1;
                    if p.reload == 0 {
                        p.ammo = p.magazine();
                    }
                }
                if (p.fire || p.control.press) && p.reload == 0 && p.due(now, 5. * p.rate()) {
                    let count = 1
                        + p.level("patcher.wave.001")
                        + 2 * p.level("patcher.wave.002")
                        + 4 * p.level("patcher.wave.003");
                    for i in 0..count.min(p.ammo) {
                        if self.rng.random_range(0..100) >= 10 * p.level("patcher.wave.006") {
                            p.ammo -= 1;
                        }
                        if p.ammo == 0 {
                            if self.rng.random_range(0..100) < 10 * p.level("patcher.wave.007") {
                                p.ammo = p.magazine()
                            } else {
                                p.reload = p.reload_ticks();
                            }
                        }
                        p.control.syringes += 1;
                        let dose = p.dosage(self.rng.random_range(0..100)) as f32;
                        self.next += 1;
                        self.field.needles.push(Needle {
                            id: self.next,
                            owner: p.id,
                            x: p.x,
                            y: p.y,
                            angle: p.angle + 0.07 * (i as f32 - (count - 1) as f32 * 0.5),
                            remaining: 648.,
                            dose,
                            experimental: p.kit.active > now,
                            healed: vec![],
                            pierced: vec![],
                            formula: Formula::mix(p, dose),
                            fifth: p.control.syringes % 5 == 0,
                        });
                    }
                }
            }
        }
        let mut seeds = vec![];
        self.field.needles.retain_mut(|s| {
            let d = s.remaining.min(720. / HZ as f32);
            let start = [s.x, s.y];
            let length = if self.players[&s.owner].level("patcher.wave.005") > 0 {
                d
            } else {
                self.map.distance(start, s.angle, d, 3.)
            };
            let end = [s.x + s.angle.cos() * length, s.y + s.angle.sin() * length];
            let hit = self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0. && !s.pierced.contains(&e.id))
                .filter_map(|e| contact(start, end, [e.x, e.y], e.r + 3.).map(|t| (t, e)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let stop = hit.as_ref().map_or(1., |h| h.0);
            for p in self
                .players
                .values_mut()
                .filter(|p| p.id != s.owner && p.hp > 0.)
            {
                if !s.healed.contains(&p.id)
                    && contact(start, end, [p.x, p.y], R + 3.).is_some_and(|t| t <= stop)
                {
                    s.healed.push(p.id);
                    treat(
                        p,
                        now,
                        s.owner,
                        s.experimental,
                        s.formula,
                        &mut self.rng,
                        &mut self.journal,
                    );
                }
            }
            if let Some((_, e)) = hit {
                let src = &self.players[&s.owner];
                let base = s.dose
                    * (1.
                        + src.bonus("patcher.negative")
                        + 0.5 * src.level("patcher.wave.032") as f32);
                e.condition = Condition {
                    until: now + (4. * HZ as f32 * (1. + src.bonus("patcher.duration"))) as u32,
                    slow: base * 0.1 * src.level("patcher.wave.024") as f32,
                    weak: base * 0.08 * src.level("patcher.wave.025") as f32,
                    vulnerable: base * 0.1 * src.level("patcher.wave.027") as f32,
                };
                e.impact(now, s.owner, 9., &mut self.journal);
                let first = s.pierced.is_empty();
                s.pierced.push(e.id);
                let pass = s.pierced.len() <= src.level("patcher.wave.004") as usize;
                if first && e.hp > 0. {
                    let n = u32::from(
                        src.level("patcher.wave.054")
                            + src.level("patcher.boss.011")
                            + src.level("patcher.boss.012")
                            > 0,
                    ) + u32::from(s.fifth) * src.level("patcher.wave.053")
                        + u32::from(s.experimental) * src.level("patcher.wave.055");
                    for _ in 0..n {
                        let count = 1
                            + 2 * src.level("patcher.wave.065")
                            + u32::from(
                                self.rng.random_range(0..100) < 20 * src.level("patcher.wave.061"),
                            );
                        for _ in 0..count {
                            seeds.push(infection::Outbreak::launch(
                                src,
                                now,
                                e,
                                &mut self.journal,
                                s.dose,
                            ));
                        }
                    }
                }
                if s.experimental && e.hp > 0. {
                    *self.field.weakened.entry(e.id).or_insert(1.) *= 0.99;
                    self.journal
                        .record(now, "weakened", s.owner, e.id, [e.x, e.y], 1.);
                }
                if first
                    && let Some(owner) = self.players.get_mut(&s.owner)
                    && owner.hp > 0.
                {
                    if s.experimental
                        && owner.kit.active > now
                        && owner.level("patcher.boss.008") > 0
                    {
                        owner.kit.active += 6;
                    }
                    owner.kit.hits += 1;
                    if owner.kit.hits == 5 {
                        owner.kit.hits = 0;
                        treat(
                            owner,
                            now,
                            s.owner,
                            owner.kit.active > now,
                            Formula::mix(owner, owner.dosage(self.rng.random_range(0..100)) as f32),
                            &mut self.rng,
                            &mut self.journal,
                        );
                    }
                }
                if !pass {
                    return false;
                }
                let travelled = stop * length;
                s.x += s.angle.cos() * travelled;
                s.y += s.angle.sin() * travelled;
                s.remaining -= travelled;
                return true;
            }
            [s.x, s.y] = end;
            s.remaining -= d;
            length >= d && s.remaining > 0.
        });
        self.field.outbreaks.extend(seeds);
    }
}
