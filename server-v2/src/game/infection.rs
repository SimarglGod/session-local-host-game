//! Independent, finite game effects. The snapshot contains only counts per target.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Outbreak {
    owner: u32,
    origin: [f32; 2],
    active: BTreeMap<u32, f64>,
    seen: BTreeSet<u32>,
    clouds: Vec<[f32; 2]>,
    next: u32,
    end: u32,
    power: f32,
    replicate: bool,
}
impl Outbreak {
    fn new(owner: &Player, now: u32, e: &Enemy, power: f32, replicate: bool) -> Self {
        Self {
            owner: owner.id,
            origin: [e.x, e.y],
            active: BTreeMap::new(),
            seen: BTreeSet::new(),
            clouds: vec![],
            next: now,
            end: now + (4 + owner.level("patcher.wave.060")) * HZ,
            power,
            replicate,
        }
    }
    fn hit(&mut self, owner: &Player, now: u32, e: &mut Enemy, log: &mut Journal) {
        let strength = 1. + 0.005 * owner.level("patcher.boss.011") as f32 * self.seen.len() as f32;
        self.seen.insert(e.id);
        self.active.insert(e.id, now as f64);
        e.infected(owner, now, self.end);
        if owner.skill(69) > 0 && owner.kit.active > now {
            let rng = log
                .crit_rng
                .get_or_insert_with(|| StdRng::seed_from_u64(912));
            e.mutate_enemy(owner, now, rng);
        }
        let mult = if e.condition.mutations > 0 {
            1. + 0.5 * owner.skill(73) as f32
        } else {
            1.
        };
        e.impact(now, self.owner, self.power * strength * mult, log);
    }
    pub fn launch(owner: &Player, now: u32, e: &mut Enemy, log: &mut Journal, dose: f32) -> Self {
        let power = 2.
            * dose
            * (1. - 0.25 * owner.skill(104) as f32)
            * (1. + owner.skill(105) as f32)
            * (1. + 2. * owner.skill(107) as f32)
            * (1. + 0.2 * owner.level("patcher.wave.057") as f32);
        let mut v = Self::new(owner, now, e, power, owner.level("patcher.boss.012") > 0);
        v.hit(owner, now, e, log);
        v
    }
}
impl Game {
    pub(super) fn spread(&mut self) {
        let now = self.tick;
        self.field.infections.clear();
        if self.field.outbreaks.is_empty() {
            return;
        }
        let mut copies = vec![];
        let index: BTreeMap<_, _> = self
            .enemies
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();
        self.field.outbreaks.retain_mut(|v| {
            let owner = &self.players[&v.owner];
            if now >= v.end {
                if owner.level("patcher.wave.067") > 0 {
                    for id in v.active.keys() {
                        if let Some(&i) = index.get(id) {
                            self.enemies[i].impact(now, owner.id, v.power, &mut self.journal);
                        }
                    }
                }
                return false;
            }
            let interval = 0.15 * HZ as f64
                / (1. + owner.skill(104) as f64)
                / (1. + 0.25 * owner.level("patcher.wave.059") as f64);
            let range = 150.
                * (1. - 0.3 * owner.skill(105) as f32)
                * (1. + 0.15 * owner.level("patcher.wave.058") as f32);
            let limit = 2 + owner.level("patcher.wave.062") as usize;
            let mut origins = vec![];
            v.active.retain(|id, last| {
                let Some(&i) = index.get(id) else {
                    return false;
                };
                let e = &self.enemies[i];
                if e.hp <= 0. {
                    if owner.skill(63) > 0 {
                        origins.push([e.x, e.y]);
                    }
                    if owner.skill(66) > 0 {
                        v.clouds.push([e.x, e.y]);
                    }
                    return false;
                }
                if *last + interval <= now as f64 {
                    *last += interval;
                    origins.push([e.x, e.y])
                }
                true
            });
            if now >= v.next {
                origins.extend_from_slice(&v.clouds);
                v.next = now + interval.ceil() as u32;
            }
            for [x, y] in origins {
                if v.seen.len() >= index.len() && index.keys().all(|i| v.seen.contains(i)) {
                    break;
                }
                let mut targets: Vec<_> = self
                    .spatial
                    .nearby(x, y, range)
                    .filter_map(|i| {
                        let e = &self.enemies[i];
                        if e.hp <= 0. || v.seen.contains(&e.id) {
                            return None;
                        }
                        let dist = (e.x - x).hypot(e.y - y);
                        if dist > range {
                            return None;
                        }
                        if owner.level("patcher.wave.064") == 0
                            && self
                                .map
                                .distance([x, y], (e.y - y).atan2(e.x - x), dist, 0.5)
                                < dist
                        {
                            return None;
                        }
                        Some((dist, i))
                    })
                    .collect();
                targets.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                for (_, i) in targets.into_iter().take(limit) {
                    v.hit(owner, now, &mut self.enemies[i], &mut self.journal);
                }
            }
            if v.replicate && v.seen.len() >= 5 {
                v.replicate = false;
                let far = v
                    .active
                    .keys()
                    .filter_map(|id| index.get(id))
                    .copied()
                    .filter(|&i| self.enemies[i].hp > 0.)
                    .max_by(|&a, &b| {
                        let dist = |i: usize| {
                            (self.enemies[i].x - v.origin[0]).hypot(self.enemies[i].y - v.origin[1])
                        };
                        dist(a).total_cmp(&dist(b))
                    });
                if let Some(i) = far {
                    let mut copy = Outbreak::new(owner, now, &self.enemies[i], v.power, false);
                    copy.hit(owner, now, &mut self.enemies[i], &mut self.journal);
                    copies.push(copy);
                }
            }
            !v.active.is_empty() || !v.clouds.is_empty()
        });
        self.field.outbreaks.extend(copies);
        for v in &self.field.outbreaks {
            for id in v.active.keys() {
                *self.field.infections.entry(*id).or_default() += 1;
            }
        }
    }
}
