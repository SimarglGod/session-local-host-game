//! Independent, finite game effects. The snapshot contains only counts per target.
use super::*;
use rand::Rng;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn controlled(e: &Enemy, tick: u32) -> bool {
    !e.boss && e.signal.until > tick
}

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
    mutation_returns: u32,
}
impl Outbreak {
    pub(super) fn count(owner: &Player, rng: &mut StdRng) -> u32 {
        let strain = u32::from(rng.random_range(0..100) < 20 * owner.level("patcher.wave.061"));
        (1 + strain) * (1 + 2 * owner.level("patcher.wave.065"))
    }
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
            mutation_returns: 0,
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
            let before = e.condition.mutations;
            e.mutate_enemy(owner, now, rng);
            if owner.legend(6) > 0 {
                self.mutation_returns += e.condition.mutations - before;
            }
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
            * patcher::potency(owner, 0.)
            * (1. - 0.25 * owner.skill(104) as f32)
            * (1. + owner.skill(105) as f32)
            * (1. + 2. * owner.skill(107) as f32)
            * (1. + 0.2 * owner.level("patcher.wave.057") as f32);
        let mut v = Self::new(owner, now, e, power, owner.level("patcher.boss.012") > 0);
        if !controlled(e, now) {
            v.hit(owner, now, e, log);
        }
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
        let mut returns = BTreeMap::<u32, u32>::new();
        let index: BTreeMap<_, _> = self
            .enemies
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();
        self.field.outbreaks.retain_mut(|v| {
            let owner = &self.players[&v.owner];
            if v.mutation_returns > 0 {
                *returns.entry(v.owner).or_default() += std::mem::take(&mut v.mutation_returns);
            }
            if now >= v.end {
                if owner.level("patcher.wave.067") > 0 {
                    for id in v.active.keys() {
                        if let Some(&i) = index.get(id)
                            && !controlled(&self.enemies[i], now)
                        {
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
                if controlled(e, now) {
                    // Preserve the finite history, but do not bank transmissions
                    // or create a cloud from a carrier while it is an ally.
                    *last = now as f64;
                    return e.hp > 0.;
                }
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
                        if e.hp <= 0. || controlled(e, now) || v.seen.contains(&e.id) {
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
                    .filter(|&i| self.enemies[i].hp > 0. && !controlled(&self.enemies[i], now))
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
            if v.mutation_returns > 0 {
                *returns.entry(v.owner).or_default() += std::mem::take(&mut v.mutation_returns);
            }
            !v.active.is_empty() || !v.clouds.is_empty()
        });
        for v in &mut copies {
            if v.mutation_returns > 0 {
                *returns.entry(v.owner).or_default() += std::mem::take(&mut v.mutation_returns);
            }
        }
        self.field.outbreaks.extend(copies);
        for (id, count) in returns {
            if let Some(owner) = self.players.get_mut(&id) {
                owner.mutation_returns(now, count, &mut self.rng, &mut self.journal);
            }
        }
        for v in &self.field.outbreaks {
            for id in v.active.keys() {
                *self.field.infections.entry(*id).or_default() += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(points: &[f32]) -> Game {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
        g.enemies.clear();
        let k = campaign::roster()
            .iter()
            .position(|t| t.key == "reptiloid")
            .unwrap();
        for x in points {
            g.spawn_profile(k, [*x, 2050.]);
            let e = g.enemies.last_mut().unwrap();
            e.max_hp = 10000.;
            e.hp = e.max_hp;
        }
        g.spatial.rebuild(&g.enemies);
        g
    }

    fn launch(g: &mut Game, target: usize) {
        let v = Outbreak::launch(
            &g.players[&8],
            1,
            &mut g.enemies[target],
            &mut g.journal,
            1.,
        );
        g.field.outbreaks.push(v);
    }

    fn single_needle(g: &mut Game) {
        let p = g.players.get_mut(&8).unwrap();
        (p.x, p.y, p.angle) = (1800., 2050., 0.);
        if p.kit.active > 1 {
            p.secondary = true;
        } else {
            p.control.press = true;
        }
        for tick in 1..=24 {
            g.tick = tick;
            g.patcher();
            g.players.get_mut(&8).unwrap().control.press = false;
        }
    }

    fn card(g: &mut Game, id: u32, rank: u32) {
        if rank > 0 {
            g.lab_level(1, 8, &format!("patcher.wave.{id:03}"), rank, false)
                .unwrap();
        }
    }

    fn fire_at(g: &mut Game, start: u32) {
        let p = g.players.get_mut(&8).unwrap();
        (p.x, p.y, p.angle) = (1800., 2050., 0.);
        p.ammo = 30;
        p.reload = 0;
        if p.kit.active > start {
            p.secondary = true;
        } else {
            p.control.press = true;
        }
        for tick in start..start + 24 {
            g.tick = tick;
            g.patcher();
            g.players.get_mut(&8).unwrap().control.press = false;
        }
    }

    #[test]
    fn patcher_wave_fifth_every_and_experimental_syringes_create_independent_real_outbreaks() {
        for (fifth, every, experimental) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (false, false, true),
            (true, true, true),
        ] {
            let mut g = scene(&[1900.]);
            g.map.rects.clear();
            card(&mut g, 53, u32::from(fifth));
            card(&mut g, 54, u32::from(every));
            card(&mut g, 55, u32::from(experimental));
            for shot in 1..=10 {
                g.enemies[0].hp = 10000.;
                let start = 1 + (shot - 1) * HZ;
                // The card is conditional on the real active experimental mode.
                if experimental && shot % 2 == 0 {
                    g.players
                        .get_mut(&8)
                        .unwrap()
                        .prime_test_experiment(start + HZ);
                } else {
                    g.players.get_mut(&8).unwrap().kit.active = 0;
                }
                fire_at(&mut g, start);
                let count = usize::from(every)
                    + usize::from(fifth && shot % 5 == 0)
                    + usize::from(experimental && shot % 2 == 0);
                assert_eq!(g.field.outbreaks.len(), count, "shot {shot}");
                assert!((10000. - g.enemies[0].hp - 9. - 2. * count as f32).abs() < 0.001);
                assert!(g.field.outbreaks.iter().all(|v| v.seen.len() == 1));
                g.field.outbreaks.clear();
            }
        }
    }

    #[test]
    fn patcher_wave_extra_strain_probability_multiplies_actual_independent_viruses() {
        for rank in [0, 1, 3, 5] {
            for multiple in [false, true] {
                let mut g = scene(&[1900.]);
                g.map.rects.clear();
                card(&mut g, 54, 1);
                card(&mut g, 61, rank);
                card(&mut g, 65, u32::from(multiple));
                let base = if multiple { 3 } else { 1 };
                let mut extra = 0;
                for k in 0..400 {
                    g.enemies[0].hp = 10000.;
                    fire_at(&mut g, 1 + k * HZ);
                    let count = g.field.outbreaks.len();
                    assert!(count == base || count == 2 * base);
                    assert_eq!(10000. - g.enemies[0].hp, 9. + 2. * count as f32);
                    extra += u32::from(count == 2 * base);
                    g.field.outbreaks.clear();
                }
                assert!(extra.abs_diff(80 * rank) <= if rank == 0 || rank == 5 { 0 } else { 32 });
            }
        }
    }

    #[test]
    fn patcher_wave_infected_aerosol_launches_once_per_cloud_and_target() {
        for learned in [false, true] {
            let mut g = scene(&[1900., 1900.]);
            g.map.rects.clear();
            g.enemies[1].y = 2110.;
            card(&mut g, 43, 1);
            card(&mut g, 56, u32::from(learned));
            fire_at(&mut g, 1);
            assert_eq!(g.field.outbreaks.len(), if learned { 2 } else { 0 });
            let expected = if learned { 1.2 } else { 0. };
            assert!((10000. - g.enemies[0].hp - 9. - expected).abs() < 0.002);
            assert!((10000. - g.enemies[1].hp - expected).abs() < 0.002);
            for t in 25..=4 * HZ {
                g.tick = t;
                g.patcher();
                assert_eq!(g.field.outbreaks.len(), if learned { 2 } else { 0 });
            }
            assert!(g.field.clouds.is_empty());
            assert!((10000. - g.enemies[1].hp - expected).abs() < 0.002);
        }
    }

    #[test]
    fn patcher_wave_virus_damage_range_cadence_and_lifetime_are_actual() {
        for rank in [0, 1, 3, 5] {
            let mut g = scene(&[1900., 2060.]);
            g.map.rects.clear();
            card(&mut g, 54, 1);
            for id in [57, 58, 59, 60] {
                card(&mut g, id, rank);
            }
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.angle) = (1800., 2050., 0.);
            let mut first = None;
            let mut second = None;
            let mut end = None;
            for t in 1..=10 * HZ {
                g.tick = t;
                g.players.get_mut(&8).unwrap().control.press = t == 1;
                g.patcher();
                g.spread();
                if first.is_none() && !g.field.outbreaks.is_empty() {
                    first = Some(t);
                }
                if second.is_none() && g.enemies[1].hp < 10000. {
                    second = Some(t);
                }
                if first.is_some() && end.is_none() && g.field.outbreaks.is_empty() {
                    end = Some(t);
                }
            }
            let first = first.unwrap();
            let power = 2. * (1. + 0.2 * rank as f32);
            assert!((10000. - g.enemies[0].hp - 9. - power).abs() < 0.002);
            assert_eq!(end, Some(first + (4 + rank) * HZ));
            if rank == 0 {
                assert!(second.is_none());
                assert_eq!(g.enemies[1].hp, 10000.);
            } else {
                let delay = (0.15 * HZ as f64 / (1. + 0.25 * rank as f64)).ceil() as u32;
                assert_eq!(second, Some(first + delay));
                assert!((10000. - g.enemies[1].hp - power).abs() < 0.002);
            }
        }
    }

    #[test]
    fn patcher_wave_mass_transmission_hits_more_actual_distinct_targets_each_pulse() {
        for rank in [0, 1, 3, 7] {
            let mut g = scene(&[
                1900., 1910., 1920., 1930., 1940., 1950., 1960., 1970., 1980., 1990.,
            ]);
            g.map.rects.clear();
            card(&mut g, 54, 1);
            card(&mut g, 62, rank);
            fire_at(&mut g, 1);
            let start = g.field.outbreaks[0].end - 4 * HZ;
            g.tick = start + (0.15 * HZ as f64).ceil() as u32;
            g.spread();
            let count = g.enemies[1..].iter().filter(|e| e.hp < 10000.).count();
            assert_eq!(count, (2 + rank).min(9) as usize);
            assert!(g.enemies[1..=count].iter().all(|e| e.hp == 9998.));
            g.spread();
            assert_eq!(
                g.enemies[1..].iter().filter(|e| e.hp < 10000.).count(),
                count
            );
        }
    }

    #[test]
    fn patcher_wave_chemical_carrier_and_genetic_susceptibility_change_real_infection_damage() {
        for learned in [false, true] {
            let mut g = scene(&[1900., 2010.]);
            g.map.rects.clear();
            card(&mut g, 54, 1);
            card(&mut g, 27, 1);
            card(&mut g, 68, u32::from(learned));
            fire_at(&mut g, 1);
            g.spread();
            let expected = if learned { 2.2 } else { 2. };
            assert!((10000. - g.enemies[1].hp - expected).abs() < 0.002);
            let before = g.enemies[1].hp;
            g.enemies[1].impact(g.tick, 8, 10., &mut g.journal);
            assert!((before - g.enemies[1].hp - if learned { 11. } else { 10. }).abs() < 0.001);

            let mut g = scene(&[1900.]);
            g.map.rects.clear();
            g.players.get_mut(&8).unwrap().prime_test_experiment(HZ);
            fire_at(&mut g, 1);
            assert_eq!(g.enemies[0].condition.mutations, 1);
            g.enemies[0].hp = 10000.;
            card(&mut g, 54, 1);
            card(&mut g, 73, u32::from(learned));
            g.players.get_mut(&8).unwrap().kit.active = 0;
            fire_at(&mut g, 1 + HZ);
            assert_eq!(10000. - g.enemies[0].hp, if learned { 12. } else { 11. });
            assert_eq!(g.enemies[0].condition.mutations, 1);
        }
    }

    #[test]
    fn patcher_wave_mutagenic_strain_and_unstable_organism_use_actual_infection_and_experimental_hits()
     {
        for mutate in [false, true] {
            let mut g = scene(&[1900., 2010.]);
            g.map.rects.clear();
            card(&mut g, 54, 1);
            card(&mut g, 69, u32::from(mutate));
            g.players.get_mut(&8).unwrap().prime_test_experiment(5 * HZ);
            fire_at(&mut g, 1);
            g.spread();
            assert_eq!(g.field.outbreaks.len(), 1);
            assert_eq!(g.enemies[0].condition.mutations, if mutate { 2 } else { 1 });
            assert_eq!(g.enemies[1].condition.mutations, u32::from(mutate));
            assert_eq!(g.field.outbreaks[0].seen.len(), 2);
        }
        let mut results = Vec::new();
        for learned in [false, true] {
            let mut g = scene(&[1900.]);
            g.map.rects.clear();
            card(&mut g, 54, 1);
            card(&mut g, 74, u32::from(learned));
            g.players.get_mut(&8).unwrap().prime_test_experiment(5 * HZ);
            fire_at(&mut g, 1);
            let c = &g.enemies[0].condition;
            assert_eq!(c.mutations, 1);
            results.push(c.mutation_losses());
        }
        for (base, active) in results[0].into_iter().zip(results[1]) {
            assert!((active - 1.5 * base).abs() < 0.0001);
        }
    }

    #[test]
    fn patcher_wave_viral_conditions_change_real_stride_projectile_and_hit_without_stacking() {
        for learned in [false, true] {
            for multiple in [false, true] {
                let mut g = scene(&[1900.]);
                g.map.rects.clear();
                card(&mut g, 54, 1);
                card(&mut g, 65, u32::from(multiple));
                for id in [70, 71, 72] {
                    card(&mut g, id, u32::from(learned));
                }
                for p in g.players.values_mut() {
                    p.x = 1600.;
                    p.y = 1800.;
                }
                fire_at(&mut g, 1);
                assert_eq!(g.field.outbreaks.len(), if multiple { 3 } else { 1 });
                g.tick += 1;
                let x = g.enemies[0].x;
                g.act_mobs();
                let stride = x - g.enemies[0].x;
                let expected = g.enemies[0].speed * if learned { 0.9 } else { 1. } / HZ as f32;
                assert!((stride - expected).abs() < 0.001);
                let before = g.enemies[0].hp;
                g.enemies[0].impact(g.tick, 8, 10., &mut g.journal);
                assert!(
                    (before - g.enemies[0].hp - if learned { 11.5 } else { 10. }).abs() < 0.001
                );
                fn hit(g: &mut Game) -> f32 {
                    let p = g.players.get_mut(&8).unwrap();
                    p.protection.immune_until = 0;
                    let before = p.hp;
                    g.bullets.clear();
                    g.bullets.push(Bullet {
                        id: 10000,
                        owner: g.enemies[0].id,
                        kind: "hostile",
                        x: p.x - 20.,
                        y: p.y,
                        r: 5.,
                        vx: 520.,
                        vy: 0.,
                        expires: g.tick + HZ,
                        ignore: None,
                        flight: spam::Flight {
                            power: 10.,
                            ..Default::default()
                        },
                    });
                    g.projectiles();
                    before - g.players[&8].hp
                }
                let active = hit(&mut g);
                g.tick = g.field.outbreaks[0].end;
                g.spread();
                let expired = hit(&mut g);
                assert!(expired > 0.);
                assert!((active / expired - if learned { 0.9 } else { 1. }).abs() < 0.001);
            }
        }
    }

    #[test]
    fn patcher_wave_viral_tradeoffs_change_actual_transmission_distance_time_and_hit_power() {
        for (id, power, direct, range, interval) in [
            (0, 2., 9., 150., 10),
            (104, 1.5, 9., 150., 5),
            (105, 4., 9., 105., 10),
            (107, 6., 5.4, 150., 10),
        ] {
            let mut g = scene(&[1900., 2000., 2040.]);
            g.map.rects.clear();
            card(&mut g, 54, 1);
            if id != 0 {
                // local variable kept distinct from the card helper
                g.lab_level(1, 8, &format!("patcher.wave.{id:03}"), 1, false)
                    .unwrap();
            }
            fire_at(&mut g, 1);
            let first = g.field.outbreaks[0].end - 4 * HZ;
            assert!((10000. - g.enemies[0].hp - direct - power).abs() < 0.002);
            g.tick = first + interval - 1;
            g.spread();
            assert_eq!(g.enemies[1].hp, 10000.);
            g.tick += 1;
            g.spread();
            assert!((10000. - g.enemies[1].hp - power).abs() < 0.002);
            let expected = if range >= 140. { power } else { 0. };
            assert!((10000. - g.enemies[2].hp - expected).abs() < 0.002);
        }
    }

    #[test]
    fn patcher_legend_dominant_strain_grows_from_each_actual_distinct_carrier() {
        let mut g = scene(&[1900., 1920., 1940., 1960., 1980., 2000.]);
        g.map.rects.clear();
        g.lab_level(1, 8, "patcher.boss.011", 1, true).unwrap();
        card(&mut g, 62, 3);
        fire_at(&mut g, 1);
        assert_eq!(g.field.outbreaks.len(), 1);
        g.spread();
        assert_eq!(g.field.outbreaks[0].seen.len(), 6);
        for (i, e) in g.enemies.iter().enumerate() {
            let expected = 2. * (1. + 0.005 * i as f32) + if i == 0 { 9. } else { 0. };
            assert!((10000. - e.hp - expected).abs() < 0.002);
        }
    }

    #[test]
    fn patcher_legend_self_improvement_counts_real_mutagenic_virus_events_without_recursion() {
        let mut g = scene(&[1900., 2010.]);
        g.map.rects.clear();
        card(&mut g, 54, 1);
        card(&mut g, 69, 1);
        g.lab_level(1, 8, "patcher.boss.006", 1, true).unwrap();
        for k in 0..200 {
            let start = 1 + k * HZ;
            g.players
                .get_mut(&8)
                .unwrap()
                .prime_test_experiment(start + HZ);
            g.players.get_mut(&8).unwrap().kit.hits = 0;
            for e in &mut g.enemies {
                e.hp = 10000.;
            }
            fire_at(&mut g, start);
            g.spread();
            let before = g.players[&8].kit.mutations;
            g.spread();
            assert_eq!(g.players[&8].kit.mutations, before);
            g.field.outbreaks.clear();
        }
        let count = g.enemies.iter().map(|e| e.condition.mutations).sum::<u32>();
        assert_eq!(count, 600);
        assert!((g.players[&8].kit.mutations as f32 / count as f32 - 0.25).abs() < 0.07);
    }

    #[test]
    fn replication_without_other_cards_opens_infection_on_a_real_syringe() {
        for learned in [false, true] {
            let mut g = scene(&[1900.]);
            if learned {
                g.lab_level(1, 8, "patcher.boss.012", 1, true).unwrap();
            }
            single_needle(&mut g);
            assert_eq!(g.field.outbreaks.len(), usize::from(learned));
            assert_eq!(g.enemies[0].hp, 9991. - 2. * u8::from(learned) as f32);
        }
    }

    #[test]
    fn safe_syringes_pass_hypnotized_allies_to_reach_hostiles() {
        for secondary in [false, true] {
            let mut g = scene(&[1900., 2000.]);
            g.enemies[0].signal.until = HZ;
            let p = g.players.get_mut(&8).unwrap();
            if secondary {
                p.prime_test_experiment(HZ);
            }
            single_needle(&mut g);
            assert_eq!(g.enemies[0].hp, 10000.);
            assert!(g.enemies[1].hp < 10000.);
        }
    }

    #[test]
    fn ten_separate_outbreaks_copy_once_from_the_farthest_and_expire_separately() {
        for points in [
            &[1900.][..],
            &[1900., 1925., 1950., 1975.][..],
            &[1900., 1925., 1950., 1975., 2000.][..],
            &[1900., 1925., 1950., 1975., 2000., 2025.][..],
        ] {
            let mut g = scene(points);
            g.lab_level(1, 8, "patcher.boss.012", 1, true).unwrap();
            for _ in 0..10 {
                launch(&mut g, 0);
            }
            let groups = if points.len() < 5 { 10 } else { 20 };
            for tick in 1..=21 {
                g.tick = tick;
                g.spread();
                if tick < 21 {
                    assert_eq!(g.field.outbreaks.len(), 10);
                }
            }
            assert_eq!(g.field.outbreaks.len(), groups);
            if groups == 20 {
                assert!(g.field.outbreaks[10..].iter().all(|v| v.origin
                    == [*points.last().unwrap(), 2050.]
                    && !v.replicate
                    && v.seen.len() == 1
                    && v.end == 21 + 4 * HZ));
                assert_eq!(g.enemies.last().unwrap().hp, 9960.);
                assert_eq!(g.enemies[0].hp, 9980.);
            }
            for tick in 22..=4 * HZ + 21 {
                g.tick = tick;
                g.spread();
                assert!(g.field.outbreaks.len() <= groups);
                if tick == 1 + 4 * HZ {
                    assert_eq!(g.field.outbreaks.len(), groups - 10);
                }
            }
            assert!(g.field.infections.is_empty() && g.field.outbreaks.is_empty());
            assert!(
                g.enemies
                    .iter()
                    .all(|e| e.hp == if groups == 20 { 9960. } else { 9980. })
            );
        }
    }

    #[test]
    fn outbreak_does_not_infect_or_burst_against_hypnotized_allies() {
        let mut g = scene(&[1900., 1940., 1980.]);
        g.lab_level(1, 8, "patcher.wave.067", 1, true).unwrap();
        g.enemies[1].signal.until = 5 * HZ;
        launch(&mut g, 0);
        launch(&mut g, 1);
        for tick in 1..=12 {
            g.tick = tick;
            g.spread();
        }
        assert_eq!(g.enemies[1].hp, 10000.);
        assert_eq!(g.enemies[2].hp, 9998.);
        assert!(!g.field.infections.contains_key(&g.enemies[1].id));
        g.enemies[0].signal.until = 5 * HZ;
        g.tick = 1 + 4 * HZ;
        g.spread();
        assert_eq!(g.enemies[0].hp, 9998., "secondary damage struck an ally");
        assert_eq!(g.enemies[2].hp, 9996.);
        assert!(g.field.outbreaks.is_empty());
    }
}
