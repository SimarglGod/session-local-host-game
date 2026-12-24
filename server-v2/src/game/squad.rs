use super::*;
use rand::Rng;
mod agents;
mod buildings;
pub(super) use agents::{AgentShot, Army};
pub(super) use buildings::{Deployment, Strike};
use specialists::{Action, Line};

// Interceptors operate in unit order and each sees the remaining hostile
// shots in insertion order. Index only on first use, then compact the full
// projectile buffer once. Reflected shots survive but leave the hostile set.
#[derive(Default)]
struct Interceptions {
    active: Option<Vec<usize>>,
    removed: Vec<usize>,
}
impl Interceptions {
    fn retain(&mut self, shots: &mut [Bullet], mut keep: impl FnMut(&mut Bullet) -> bool) {
        let active = self.active.get_or_insert_with(|| {
            shots
                .iter()
                .enumerate()
                .filter_map(|(i, b)| (b.kind == "hostile").then_some(i))
                .collect()
        });
        active.retain(|&i| {
            let b = &mut shots[i];
            if !keep(b) {
                self.removed.push(i);
                return false;
            }
            b.kind == "hostile"
        });
    }
    fn finish(mut self, shots: &mut Vec<Bullet>) {
        if self.removed.is_empty() {
            return;
        }
        self.removed.sort_unstable();
        let mut next = self.removed.into_iter().peekable();
        let mut index = 0;
        shots.retain(|_| {
            let keep = next.peek() != Some(&index);
            if !keep {
                next.next();
            }
            index += 1;
            keep
        });
    }
}

#[test]
fn ordered_interceptors_preserve_reflections_and_friendly_shots() {
    let mut shots: Vec<_> = (1..=10)
        .map(|id| Bullet {
            id,
            owner: 1,
            kind: if id % 3 == 0 { "bullet" } else { "hostile" },
            expires: 40,
            r: 3.,
            x: 0.,
            y: 0.,
            vx: 2.,
            vy: 3.,
            flight: Default::default(),
            ignore: None,
        })
        .collect();
    let mut sweep = Interceptions::default();
    sweep.retain(&mut shots, |b| {
        if b.id == 4 {
            b.kind = "missile";
        }
        !matches!(b.id, 2 | 8)
    });
    let mut seen = vec![];
    sweep.retain(&mut shots, |b| {
        seen.push(b.id);
        b.id != 1
    });
    sweep.finish(&mut shots);
    assert_eq!(seen, [1, 5, 7, 10]);
    assert_eq!(
        shots.iter().map(|b| b.id).collect::<Vec<_>>(),
        [3, 4, 5, 6, 7, 9, 10]
    );
    assert_eq!(shots[1].kind, "missile");
}

#[test]
fn full_army_mass_creation_replaces_exactly_four_regular_ids_without_death() {
    let mut g = crate::game::tests::room("campus", Mode::Sandbox, 4);
    g.enemies.clear();
    g.map.rects.clear();
    for (id, pos) in [
        (1, [1950., 2050.]),
        (2, [1500., 1750.]),
        (3, [1500., 1800.]),
        (4, [1800., 2050.]),
    ] {
        g.players.get_mut(&id).unwrap().spawn(pos);
    }
    g.lab_level(1, 4, "orchestrator.wave.004", 3, false)
        .unwrap();
    g.lab_level(1, 4, "orchestrator.boss.010", 1, false)
        .unwrap();
    for t in 1..=5 {
        g.tick = t;
        let p = g.players.get_mut(&4).unwrap();
        p.control.cursor = 100.;
        p.angle = 0.;
        p.control.press = true;
        g.specialists();
    }
    let old: Vec<_> = g
        .field
        .units
        .iter()
        .filter(|u| u.regular())
        .map(|u| u.id)
        .collect();
    assert_eq!(old.len(), 5);
    assert_eq!(g.players[&4].kit.slots, 5);
    assert_eq!(g.players[&4].kit.stock, 1);
    for t in 6..=7 {
        g.tick = t;
        g.players.get_mut(&4).unwrap().control.action = Some(Action::Cycle);
        g.specialists();
    }
    assert_eq!(g.players[&4].kit.order, 2);
    assert!(
        g.field
            .units
            .iter()
            .filter(|u| u.regular())
            .all(|u| u.escort == Some(1))
    );
    g.tick = 8;
    g.players.get_mut(&4).unwrap().secondary = true;
    g.specialists();
    let extras: Vec<_> = g
        .field
        .units
        .iter()
        .filter(|u| !u.regular())
        .map(|u| u.id)
        .collect();
    assert_eq!(extras.len(), 5); // legendary and four personal temporary agents
    for card in [7, 8] {
        g.lab_level(1, 4, &format!("orchestrator.wave.{card:03}"), 1, false)
            .unwrap();
    }
    g.tick = 9;
    let p = g.players.get_mut(&4).unwrap();
    p.control.cursor = 9999.;
    p.control.press = true;
    g.specialists();
    assert_eq!(g.players[&4].kit.stock, 1);
    assert_eq!(g.field.units.len(), 10);
    assert!(
        old.iter()
            .all(|id| g.field.units.iter().any(|u| u.id == *id))
    );
    g.tick = 10;
    let p = g.players.get_mut(&4).unwrap();
    p.control.cursor = 100.;
    p.control.press = true;
    g.specialists();
    assert_eq!(g.players[&4].kit.stock, 0);
    let regular: Vec<_> = g.field.units.iter().filter(|u| u.regular()).collect();
    assert_eq!(regular.len(), 5);
    assert_eq!(regular[0].id, old[4]);
    assert!(
        old[..4]
            .iter()
            .all(|id| !g.field.units.iter().any(|u| u.id == *id))
    );
    assert!(regular.iter().all(|u| u.escort == Some(1)));
    assert_eq!(g.field.units.len(), 10);
    assert!(
        extras
            .iter()
            .all(|id| g.field.units.iter().any(|u| u.id == *id))
    );
    assert_eq!(
        g.journal
            .events
            .iter()
            .filter(|e| e.kind == "placed")
            .count(),
        9
    );
    assert!(
        g.journal
            .events
            .iter()
            .all(|e| !matches!(e.kind, "unit_lost" | "enemy_defeated"))
    );
    assert_eq!(g.players[&4].army.kills, 0);
}

#[derive(Serialize)]
pub(super) struct Unit {
    pub id: u32,
    pub owner: u32,
    pub x: f32,
    pub y: f32,
    #[serde(skip)]
    pub aura: context::Support,
    #[serde(skip)]
    pub clinic: patcher::UnitClinic,
    pub shield: f32,
    #[serde(skip_serializing_if = "Barriers::empty")]
    pub barriers: Barriers,
    pub hp: f32,
    #[serde(skip)]
    pub(super) dough_until: u32,
    #[serde(skip)]
    pub(super) stomp_until: u32,
    pub max_hp: f32,
    pub turret: bool,
    pub until: u32,
    escort: Option<u32>,
    pub level: u32,
    pub profile: u32,
    pub barrels: u32,
    armor: f32,
    angle: f32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) barrel_angles: Vec<f32>,
    #[serde(skip)]
    cooldown: f32,
    #[serde(
        rename = "agent_kind",
        serialize_with = "agents::serialize_display_kind",
        skip_serializing_if = "agents::ordinary_display"
    )]
    agent: agents::Agent,
    #[serde(skip)]
    building: buildings::Building,
    pub disabled: bool,
    pub component: u32,
    pub length: f32,
}
impl Unit {
    pub fn reset_station(&mut self) {
        self.building.saved = false;
    }
    fn new(id: u32, owner: u32, turret: bool, [x, y]: [f32; 2]) -> Self {
        let hp = if turret { 150. } else { 100. };
        Self {
            id,
            owner,
            x,
            y,
            hp,
            dough_until: 0,
            stomp_until: 0,
            shield: 0.,
            barriers: Default::default(),
            aura: Default::default(),
            clinic: Default::default(),
            max_hp: hp,
            turret,
            until: 0,
            escort: None,
            level: 0,
            profile: 0,
            barrels: 1,
            armor: 0.,
            angle: 0.,
            barrel_angles: vec![],
            cooldown: 0.,
            agent: Default::default(),
            building: Default::default(),
            disabled: false,
            component: 0,
            length: 0.,
        }
    }
    pub(super) fn control_duration(&self, ticks: u32) -> u32 {
        (ticks as f32 / (1. + self.aura.resistance) * (1. - self.clinic.tonic.immunity).max(0.1))
            .round() as u32
    }
    fn dist(&self, x: f32, y: f32) -> f32 {
        (self.x - x).hypot(self.y - y)
    }
    pub fn hit(&mut self, raw: f32, now: u32, source: u32, log: &mut Journal) {
        if self.building.share > 1 {
            self.building.debt += raw;
            return;
        }
        self.direct(raw, now, source, log)
    }
    fn direct(&mut self, raw: f32, now: u32, source: u32, log: &mut Journal) {
        self.building.last_hit = now;
        let amount = raw * 100. / (100. + self.armor + self.aura.armor + self.clinic.armor(now));
        let pooled = self
            .building
            .pool
            .as_ref()
            .map_or(0., |pool| pool.absorb(amount));
        log.credit_shield(Source::GeneratorPool, self.owner, self.id, "unit", pooled);
        let amount = amount - pooled;
        let before = self.shield;
        let blocked = self.shield.min(amount);
        self.shield -= blocked;
        self.barriers.spend(&mut self.shield, blocked);
        if before > 0. && self.shield <= 0. {
            self.clinic.shield_broken(now);
        }
        for (source, amount) in self.barriers.take_spent() {
            log.credit_shield(source, self.owner, self.id, "unit", amount);
        }
        let lost = (amount - blocked).min(self.hp);
        self.hp -= lost;
        if lost > 0. {
            log.record(now, "unit_hit", source, self.id, [self.x, self.y], lost);
        }
        if self.hp == 0. && self.building.reserve {
            self.hp = 1.;
            self.barriers
                .refresh(&mut self.shield, Source::Reserve, self.max_hp * 0.2);
            self.building.reserve = false;
            self.building.spent = true;
        }
        if lost > 0. && self.hp == 0. {
            log.record(now, "unit_lost", self.owner, self.id, [self.x, self.y], 0.);
        }
    }
}
impl Game {
    pub(super) fn squad(&mut self) {
        let now = self.tick;
        self.buildings();
        let units = &mut self.field.units;
        units.retain(|u| u.hp > 0. && (u.until == 0 || u.until > now));
        if units.is_empty() && !self.players.values().any(|p| p.class == Some(3)) {
            return;
        }
        let team: Vec<_> = self
            .players
            .values()
            .filter(|p| p.hp > 0. && p.online)
            .map(|p| (p.id, p.x, p.y))
            .collect();
        for p in self
            .players
            .values_mut()
            .filter(|p| p.hp > 0. && p.class == Some(3))
        {
            let max = 5
                + p.bonus("orchestrator.slots") as usize
                + 2 * p.per_boss("orchestrator.boss.003") as usize;
            let max = ((max + 3 * p.skill(78) as usize + 6 * p.skill(82) as usize)
                / (1 + p.skill(83) as usize))
                .max(1);
            p.kit.slots = max;
            let [x, y] = p.cursor();
            let capacity = 3 + p.project(13) as usize + p.skill(4) as usize;
            let capacity = capacity + 3 * p.level("orchestrator.wave.079") as usize;
            p.refresh(now, capacity);
            if p.control.action == Some(Action::Profile) {
                let unlocked = [
                    true,
                    p.level("orchestrator.wave.001") > 0,
                    p.level("orchestrator.wave.002") > 0,
                    p.skill(3) > 0,
                ];
                loop {
                    p.kit.profile = (p.kit.profile + 1) % 4;
                    if unlocked[p.kit.profile as usize] {
                        break;
                    }
                }
            }
            let nearest = units
                .iter()
                .enumerate()
                .filter(|(_, u)| {
                    u.owner == p.id && u.until == 0 && u.agent.special == 0 && u.dist(x, y) <= 48.
                })
                .min_by(|(_, a), (_, b)| a.dist(x, y).total_cmp(&b.dist(x, y)))
                .map(|(i, _)| i);
            if p.control.action == Some(Action::Cycle) {
                p.kit.order = (p.kit.order + 1) % 4;
                let escort = team
                    .iter()
                    .filter(|(id, _, _)| *id != p.id)
                    .min_by(|a, b| {
                        (a.1 - x)
                            .hypot(a.2 - y)
                            .total_cmp(&(b.1 - x).hypot(b.2 - y))
                    })
                    .map(|a| a.0)
                    .unwrap_or(p.id);
                for u in units
                    .iter_mut()
                    .filter(|u| u.owner == p.id && u.until == 0 && u.agent.special == 0)
                {
                    u.escort = Some(escort);
                }
            }
            if p.control.action == Some(Action::Remove)
                && let Some(i) = nearest
            {
                units.remove(i);
                p.kit.progress = 0;
                p.control.upgrading = None;
            }
            let valid = p.kit.stock > 0
                && self.map.free(x, y, 18.)
                && self
                    .objectives
                    .iter()
                    .all(|o| (o.x - x).hypot(o.y - y) >= o.r + 18.);
            p.kit.preview = Some((x, y, valid));
            if p.control.press && valid {
                agents::create(
                    units,
                    p,
                    now,
                    [x, y],
                    &mut self.next,
                    &mut self.rng,
                    capacity,
                    &mut self.journal,
                );
            }
            agents::orders(units, p, &team, now, &mut self.next, &self.map, capacity);
        }
        let army = units.iter().filter(|u| u.regular() && u.hp > 0.).count();
        for u in units.iter_mut().filter(|u| !u.turret) {
            let owner = &self.players[&u.owner];
            let formation = 1.
                + 0.10
                    * army.saturating_sub(usize::from(u.regular())) as f32
                    * owner.level("orchestrator.boss.002") as f32
                + 0.50
                    * owner.kit.slots.saturating_sub(army).min(4) as f32
                    * owner.level("orchestrator.boss.006") as f32;
            let hp = [100., 300., 60., 90.][u.profile as usize] * agents::vitality(u, owner);
            let max =
                hp * formation * (1. + owner.bonus("orchestrator.hp") + 0.5 * owner.project(5));
            u.hp = (u.hp + (max - u.max_hp).max(0.)).min(max);
            u.max_hp = max;
            u.armor = owner.bonus("orchestrator.armor");
            if now % HZ == 0 && owner.project(5) > 0. {
                u.hp = (u.hp + 0.01 * max).min(max);
            }
            let order = if u.agent.special == 3 {
                3
            } else if u.until > 0 || u.agent.special == 2 {
                2
            } else {
                owner.kit.order
            };
            let (range, damage, frequency) = match u.profile {
                1 => (72., 45., 1.),
                2 => (900., 120., 0.4),
                3 => (440., 15., 1.2),
                _ => (460., 12., 1.5),
            };
            if now % HZ == 0 {
                u.hp = (u.hp + u.max_hp * 0.02 * owner.level("orchestrator.wave.017") as f32)
                    .min(u.max_hp);
            }
            let start = (u.x, u.y);
            let target = self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0.)
                .min_by(|a, b| u.dist(a.x, a.y).total_cmp(&u.dist(b.x, b.y)));
            let mut dest = (owner.x, owner.y);
            match order {
                0 => {
                    if let Some(e) = target.as_ref() {
                        dest = (e.x, e.y);
                    }
                }
                2 => {
                    if let Some(p) = u.escort.and_then(|id| self.players.get(&id)) {
                        dest = (p.x, p.y);
                    }
                }
                3 => {
                    if let Some(o) = self
                        .objectives
                        .iter()
                        .filter(|o| o.critical)
                        .min_by(|a, b| u.dist(a.x, a.y).total_cmp(&u.dist(b.x, b.y)))
                    {
                        dest = (o.x, o.y);
                    }
                }
                _ => {}
            }
            let d = u.dist(dest.0, dest.1);
            if !u.turret
                && (owner.skill(11) > 0
                    || target.as_ref().is_none_or(|e| u.dist(e.x, e.y) > range)
                    || order != 0)
                && (d > if u.profile == 1 {
                    50.
                } else if order == 0 {
                    170.
                } else {
                    68.
                } || d < 30.)
            {
                let a = if d < 1. {
                    u.id as f32 * 2.4
                } else {
                    (dest.1 - u.y).atan2(dest.0 - u.x)
                };
                let stride = (1.
                    + u.aura.speed
                    + u.clinic.tonic.speed
                    + owner.bonus("orchestrator.move")
                    + 0.15 * owner.project(3))
                    * if target.is_none() {
                        1. + owner.skill(10) as f32
                    } else {
                        1.
                    }
                    * if d < 30. { -180. } else { 260. }
                    * if now < u.dough_until {
                        0.66
                    } else if now < u.stomp_until {
                        0.7
                    } else {
                        1.
                    }
                    / HZ as f32;
                let (x, y) = (u.x + a.cos() * stride, u.y + a.sin() * stride);
                if owner.skill(12) > 0 || self.map.free(x, u.y, 14.) {
                    u.x = x;
                }
                if owner.skill(12) > 0 || self.map.free(u.x, y, 14.) {
                    u.y = y;
                }
            }
            u.clinic.moving = start != (u.x, u.y);
            let rate = owner.rate_for(u.aura.rate, u.clinic.tonic.rate)
                * frequency
                * agents::speed(u, owner, now);
            u.cooldown = (u.cooldown - rate / HZ as f32).max(-rate / HZ as f32);
            let Some(e) = target else { continue };
            if owner.skill(11) == 0 && start != (u.x, u.y) {
                continue;
            }
            let distance = u.dist(e.x, e.y);
            u.angle = (e.y - u.y).atan2(e.x - u.x);
            if distance > range
                || u.cooldown > 0.
                || self.map.distance([u.x, u.y], u.angle, distance, 1.) < distance
            {
                continue;
            }
            // Retain every due volley at high frequencies. Only the current
            // tick's progress can be due when the target re-enters range.
            let volleys = (-u.cooldown).ceil().max(1.) as u32;
            u.cooldown += volleys as f32;
            let damage = damage * formation * (1. + 0.2 * owner.project(5));
            for _ in 0..volleys {
                agents::attack(
                    u,
                    owner,
                    e,
                    &mut self.field.agent_shots,
                    now,
                    damage,
                    range,
                    &mut self.rng,
                    &mut self.next,
                );
            }
        }
        self.agent_shots();
    }
}

#[cfg(test)]
mod contact_tests {
    use super::*;

    #[test]
    fn consumed_barriers_credit_actual_unique_providers_even_after_unit_death() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
        g.start_offline_combat_trace();
        g.tick = 1;
        let p = g.players.get_mut(&1).unwrap();
        p.replenish(Source::Aura, 30.);
        p.replenish(Source::Generator, 15.);
        p.replenish(Source::Module, 20.);
        p.replenish(Source::Injection, 10.);
        p.replenish(Source::Shift, 5.);
        // Refreshing existing stock must not count as absorption.
        p.replenish(Source::Aura, 30.);
        g.scoreboard();
        assert!(g.players.values().all(|p| p.stats.score.absorbed == 0.));
        let p = g.players.get_mut(&1).unwrap();
        p.hit(g.tick, 12.);
        p.hit(g.tick, 1000.);
        assert_eq!(p.protection.shield, 0.);
        let mut unit = Unit::new(700, 6, true, [1800., 2050.]);
        unit.barriers.refresh(&mut unit.shield, Source::Aura, 12.);
        unit.hit(1000., g.tick, 999, &mut g.journal);
        assert_eq!(unit.hp, 0.);
        assert_eq!(unit.shield, 0.);
        // The unit may already be gone by the score update.
        g.scoreboard();
        let wanted = [5., 0., 42., 20., 0., 15., 0., 10.];
        for (i, expected) in wanted.into_iter().enumerate() {
            assert!((g.players[&(i as u32 + 1)].stats.score.absorbed - expected).abs() < 0.001);
        }
        let (drops, rows) = g.drain_offline_combat_trace();
        assert_eq!(drops, 0);
        let credits: Vec<_> = rows
            .iter()
            .filter(|r| r["kind"] == "support_absorbed")
            .collect();
        let total: f64 = credits.iter().map(|r| r["amount"].as_f64().unwrap()).sum();
        assert!((total - 92.).abs() < 0.001);
        assert!(
            credits
                .iter()
                .any(|r| r["target"] == 700 && r["owner"] == 3)
        );
        g.scoreboard();
        for (i, expected) in wanted.into_iter().enumerate() {
            assert!((g.players[&(i as u32 + 1)].stats.score.absorbed - expected).abs() < 0.001);
        }
    }

    #[test]
    fn melee_chooses_nearest_reachable_player_agent_or_turret_on_its_clock() {
        for target in 0..3 {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 6);
            g.map.rects.clear();
            g.enemies.clear();
            let [x, y] = [1800., 2050.];
            let index = campaign::roster()
                .iter()
                .position(|t| t.key == "reptiloid")
                .unwrap();
            g.spawn_profile(index, [x, y]);
            for p in g.players.values_mut() {
                p.spawn([x + 600., y + 200.]);
            }
            let distances = |i| if i == target { 10. } else { 28. };
            g.players.get_mut(&1).unwrap().spawn([x + distances(0), y]);
            g.field
                .units
                .push(Unit::new(700, 4, false, [x - distances(1), y]));
            g.field
                .units
                .push(Unit::new(701, 6, true, [x, y - distances(2)]));
            let before = [g.players[&1].hp, g.field.units[0].hp, g.field.units[1].hp];
            let enemy = g.enemies[0].id;
            for t in 1..=HZ {
                g.tick = t;
                (g.enemies[0].x, g.enemies[0].y) = (x, y);
                g.act_mobs();
            }
            let hits: Vec<_> = g
                .journal
                .events
                .iter()
                .filter(|e| e.actor == enemy && matches!(e.kind, "player_hit" | "unit_hit"))
                .map(|e| (e.tick, e.target))
                .collect();
            let id = [1, 700, 701][target];
            assert_eq!(hits, [(1, id), (53, id)]);
            let after = [g.players[&1].hp, g.field.units[0].hp, g.field.units[1].hp];
            for i in 0..3 {
                assert_eq!(after[i] < before[i], i == target);
            }
            g.enemies[0].signal.until = 3 * HZ;
            for t in HZ + 1..=2 * HZ {
                g.tick = t;
                (g.enemies[0].x, g.enemies[0].y) = (x, y);
                g.act_mobs();
            }
            assert_eq!(
                after,
                [g.players[&1].hp, g.field.units[0].hp, g.field.units[1].hp]
            );
        }
    }

    #[test]
    fn melee_cannot_hit_through_a_wall_even_with_reach_margin() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 1);
        g.map.rects.clear();
        g.enemies.clear();
        let [x, y] = [1800., 2050.];
        let index = campaign::roster()
            .iter()
            .position(|t| t.key == "reptiloid")
            .unwrap();
        g.spawn_profile(index, [x, y]);
        let radius = g.enemies[0].r;
        let c = g.map.cell;
        // The narrow fixture isolates the +1 contact tolerance while both
        // circles actually fit. A real thick wall is even more restrictive.
        let wall = [(x + radius + 0.1) / c, (y - 60.) / c, 0.5 / c, 120. / c];
        g.map.rects.push(wall);
        let px = x + radius + 0.7 + R;
        g.players.get_mut(&1).unwrap().spawn([px, y]);
        assert!(g.map.free(x, y, radius));
        assert!(g.map.free(px, y, R));
        let before = g.players[&1].hp;
        g.tick = 1;
        g.act_mobs();
        assert_eq!(g.players[&1].hp, before);
        g.map.rects.clear();
        g.tick = 2;
        (g.enemies[0].x, g.enemies[0].y) = (x, y);
        g.act_mobs();
        assert!(g.players[&1].hp < before);
    }
    #[test]
    fn hostile_round_chooses_first_player_unit_or_objective_and_is_consumed() {
        for first in 0..4 {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 6);
            g.map.rects.clear();
            g.enemies.clear();
            let (x, y) = (g.objectives[0].x, g.objectives[0].y);
            for p in g.players.values_mut() {
                p.spawn([x + 450., y + 450.]);
            }
            let px = if first == 0 {
                x - 100.
            } else if first == 1 {
                x - 70.
            } else {
                x + 70.
            };
            let ux = if first == 1 {
                x - 100.
            } else if first == 0 {
                x - 70.
            } else {
                x + 100.
            };
            g.players.get_mut(&1).unwrap().spawn([px, y]);
            g.field.units.push(Unit::new(700, 6, true, [ux, y]));
            g.field.units[0].shield = 2.;
            g.objectives[0].protection.shield = 2.;
            if first == 3 {
                let c = g.map.cell;
                g.map
                    .rects
                    .push([(x - 110.) / c, (y - 25.) / c, 10. / c, 50. / c]);
            }
            let hp = [g.players[&1].hp, g.field.units[0].hp, g.objectives[0].hp];
            g.bullets.push(Bullet {
                id: 1000,
                owner: 999,
                kind: "hostile",
                x: x - 150.,
                y,
                r: 5.,
                vx: 300. * HZ as f32,
                vy: 0.,
                expires: HZ,
                ignore: None,
                flight: Default::default(),
            });
            g.tick = 1;
            g.projectiles();
            assert!(g.bullets.is_empty());
            let actual = [g.players[&1].hp, g.field.units[0].hp, g.objectives[0].hp];
            for i in 0..3 {
                assert_eq!(actual[i] < hp[i], i == first);
            }
            assert_eq!(g.field.units[0].shield, if first == 1 { 0. } else { 2. });
            assert_eq!(
                g.objectives[0].protection.shield,
                if first == 2 { 0. } else { 2. }
            );
            g.projectiles();
            assert_eq!(
                actual,
                [g.players[&1].hp, g.field.units[0].hp, g.objectives[0].hp]
            );
        }
    }

    #[test]
    fn real_twin_objectives_receive_only_their_own_projectile() {
        for target in 0..2 {
            let mut g = crate::game::tests::room("twin", Mode::Sandbox, 1);
            g.enemies.clear();
            let (x, y) = (g.objectives[target].x, g.objectives[target].y);
            g.players.get_mut(&1).unwrap().spawn([x + 400., y + 400.]);
            // Select a real unobstructed ray to the intended goal in the
            // actual Twin layout instead of deleting its walls.
            let (a, start) = (0..16)
                .map(|j| j as f32 * std::f32::consts::TAU / 16.)
                .map(|a| (a, [x - 120. * a.cos(), y - 120. * a.sin()]))
                .find(|(a, start)| {
                    g.map.free(start[0], start[1], 5.)
                        && g.map.distance(*start, *a, 120., 5.) >= 120.
                })
                .unwrap();
            let hp = [g.objectives[0].hp, g.objectives[1].hp];
            g.bullets.push(Bullet {
                id: 1000,
                owner: 999,
                kind: "hostile",
                x: start[0],
                y: start[1],
                r: 5.,
                vx: 120. * HZ as f32 * a.cos(),
                vy: 120. * HZ as f32 * a.sin(),
                expires: HZ,
                ignore: None,
                flight: Default::default(),
            });
            g.tick = 1;
            g.projectiles();
            assert!(g.bullets.is_empty());
            for (i, before) in hp.into_iter().enumerate() {
                assert_eq!(g.objectives[i].hp < before, i == target);
            }
        }
    }
}
