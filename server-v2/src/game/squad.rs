use super::*;
use specialists::{Action, Line};

#[derive(Serialize)]
pub(super) struct Unit {
    pub id: u32,
    pub owner: u32,
    pub x: f32,
    pub y: f32,
    #[serde(skip)]
    pub aura: context::Support,
    pub shield: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub turret: bool,
    pub until: u32,
    escort: Option<u32>,
    pub level: u32,
    pub profile: u32,
    pub barrels: u32,
    armor: f32,
    angle: f32,
    #[serde(skip)]
    cooldown: f32,
}
impl Unit {
    fn new(id: u32, owner: u32, turret: bool, [x, y]: [f32; 2]) -> Self {
        let hp = if turret { 150. } else { 100. };
        Self {
            id,
            owner,
            x,
            y,
            hp,
            shield: 0.,
            aura: Default::default(),
            max_hp: hp,
            turret,
            until: 0,
            escort: None,
            level: 0,
            profile: 0,
            barrels: 1,
            armor: 0.,
            angle: 0.,
            cooldown: 0.,
        }
    }
    fn dist(&self, x: f32, y: f32) -> f32 {
        (self.x - x).hypot(self.y - y)
    }
    pub fn hit(&mut self, raw: f32, now: u32, source: u32, log: &mut Journal) {
        let amount = raw * 100. / (100. + self.armor + self.aura.armor);
        let blocked = self.shield.min(amount);
        self.shield -= blocked;
        let lost = (amount - blocked).min(self.hp);
        self.hp -= lost;
        if lost > 0. {
            log.record(now, "unit_hit", source, self.id, [self.x, self.y], lost);
        }
        if lost > 0. && self.hp == 0. {
            log.record(now, "unit_lost", self.owner, self.id, [self.x, self.y], 0.);
        }
    }
}
impl Game {
    pub(super) fn squad(&mut self) {
        let now = self.tick;
        let units = &mut self.field.units;
        units.retain(|u| u.hp > 0. && (u.until == 0 || u.until > now));
        if units.is_empty()
            && !self
                .players
                .values()
                .any(|p| matches!(p.class, Some(3 | 5)))
        {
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
            .filter(|p| p.hp > 0. && matches!(p.class, Some(3 | 5)))
        {
            let turret = p.class == Some(5);
            let max = if turret {
                8 + p.bonus("deployer.slots") as usize
                    + 2 * p.per_boss("deployer.boss.013") as usize
            } else {
                5 + p.bonus("orchestrator.slots") as usize
                    + 2 * p.per_boss("orchestrator.boss.003") as usize
            };
            p.kit.slots = max;
            let [x, y] = p.cursor();
            let capacity = 3
                + p.project(13) as usize
                + p.level(if turret {
                    "deployer.wave.008"
                } else {
                    "orchestrator.wave.004"
                }) as usize;
            p.refresh(now, capacity);
            if !turret && p.control.action == Some(Action::Profile) {
                let unlocked = [
                    true,
                    p.level("orchestrator.wave.001") > 0,
                    p.level("orchestrator.wave.002") > 0,
                ];
                loop {
                    p.kit.profile = (p.kit.profile + 1) % 3;
                    if unlocked[p.kit.profile as usize] {
                        break;
                    }
                }
            }
            let nearest = units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.owner == p.id && u.until == 0 && u.dist(x, y) <= 48.)
                .min_by(|(_, a), (_, b)| a.dist(x, y).total_cmp(&b.dist(x, y)))
                .map(|(i, _)| i);
            if p.control.action == Some(Action::Cycle) && !turret {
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
                for u in units.iter_mut().filter(|u| u.owner == p.id && u.until == 0) {
                    u.escort = Some(escort);
                }
            }
            if p.control.action == Some(Action::Remove)
                && let Some(i) = nearest
            {
                units.remove(i);
                p.kit.progress = 0;
                p.control.upgrading = None;
            } else if turret
                && p.interact
                && let Some(i) = nearest
                && units[i].dist(p.x, p.y) <= 100.
            {
                let u = &mut units[i];
                if p.control.upgrading != Some(u.id) {
                    p.kit.progress = 0;
                    p.control.upgrading = Some(u.id);
                }
                if u.hp < u.max_hp {
                    u.hp = (u.hp + u.max_hp * 0.25 / HZ as f32).min(u.max_hp);
                    p.kit.progress = 0;
                } else if u.level < 4 && p.kit.stock > 0 {
                    p.kit.progress += 1;
                    if p.kit.progress >= 3 * HZ {
                        u.level += 1;

                        p.spend(now, 20, capacity);
                        p.kit.progress = 0;
                    }
                }
            } else {
                p.kit.progress = 0;
                p.control.upgrading = None;
            }
            let valid = p.kit.stock > 0
                && (!turret || p.control.cursor <= 460.)
                && self.map.free(x, y, 18.)
                && (!turret || units.iter().all(|u| !u.turret || u.dist(x, y) >= 100.))
                && self
                    .objectives
                    .iter()
                    .all(|o| (o.x - x).hypot(o.y - y) >= o.r + 18.);
            p.kit.preview = Some((x, y, valid));
            if p.control.press && valid {
                // Only commit FIFO replacement after checking placement and available charges.
                let mut owned = units
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| u.owner == p.id && u.until == 0);
                if let Some((i, _)) = owned.next()
                    && owned.count() + 1 >= max
                {
                    units.remove(i);
                }
                self.next += 1;
                let mut new = Unit::new(self.next, p.id, turret, [x, y]);
                if !turret {
                    new.profile = p.kit.profile;
                    new.max_hp = [100., 300., 60.][new.profile as usize];
                    new.hp = new.max_hp;
                }
                new.escort = units
                    .iter()
                    .find(|u| u.owner == p.id && u.until == 0)
                    .and_then(|u| u.escort);
                units.push(new);
                p.spend(now, 20, capacity);
                self.journal
                    .record(now, "placed", p.id, self.next, [x, y], 0.);
            }
            if turret {
                if p.ready_alt(now, 20) {
                    p.kit.active = now + p.duration(8., "deployer.secondary_duration");
                }
                if std::mem::take(&mut p.shift) && now >= p.shift_until {
                    let amount = 25. + 5. * units.iter().filter(|u| u.owner == p.id).count() as f32;
                    let amount = amount * p.shield();
                    p.protection.shield += amount;
                    p.boost_until = now + 4 * HZ;
                    p.shift_until = now + p.cd(12, true);
                    self.journal
                        .record(now, "barrier", p.id, p.id, [p.x, p.y], amount);
                }
            } else {
                if p.ready_alt(now, 18) {
                    units.retain(|u| u.owner != p.id || u.until == 0);
                    for &(id, px, py) in &team {
                        self.next += 1;
                        let mut u = Unit::new(self.next, p.id, false, [px, py]);
                        u.until = now + p.duration(14., "orchestrator.secondary_duration");
                        u.escort = Some(id);
                        units.push(u);
                    }
                }
                if std::mem::take(&mut p.shift)
                    && now >= p.shift_until
                    && let Some(u) = units
                        .iter_mut()
                        .filter(|u| u.owner == p.id && u.dist(p.x, p.y) <= 560.)
                        .min_by(|a, b| a.dist(x, y).total_cmp(&b.dist(x, y)))
                    && self.map.free(u.x, u.y, R)
                    && self.map.free(p.x, p.y, 14.)
                {
                    std::mem::swap(&mut p.x, &mut u.x);
                    std::mem::swap(&mut p.y, &mut u.y);
                    p.shift_until = now + p.cd(6, true);
                }
            }
        }
        let army = units
            .iter()
            .filter(|u| !u.turret && u.until == 0 && u.hp > 0.)
            .count();
        for u in units {
            let owner = &self.players[&u.owner];
            let formation = if u.turret {
                1.
            } else {
                1. + 0.10
                    * army.saturating_sub(usize::from(u.until == 0)) as f32
                    * owner.level("orchestrator.boss.002") as f32
                    + 0.50
                        * owner.kit.slots.saturating_sub(army).min(4) as f32
                        * owner.level("orchestrator.boss.006") as f32
            };
            let level = u.level as f32 * (1. + owner.level("deployer.boss.006") as f32);
            let hp = if u.turret {
                150. + 30. * level
            } else {
                [100., 300., 60.][u.profile as usize]
            };
            let max = hp
                * formation
                * (1.
                    + owner.bonus(if u.turret {
                        "deployer.hp"
                    } else {
                        "orchestrator.hp"
                    })
                    + 0.5 * owner.project(5));
            u.hp = (u.hp + (max - u.max_hp).max(0.)).min(max);
            u.max_hp = max;
            u.armor = owner.bonus(if u.turret {
                "deployer.armor"
            } else {
                "orchestrator.armor"
            });
            if now % HZ == 0 && owner.project(5) > 0. {
                u.hp = (u.hp + 0.01 * max).min(max);
            }
            let boost = u.turret && owner.kit.active > now;
            let order = if u.until > 0 { 2 } else { owner.kit.order };
            u.barrels = if u.turret { owner.barrels() } else { 1 };
            let (range, damage, frequency) = match u.profile {
                1 => (72., 45., 1.),
                2 => (900., 120., 0.4),
                _ if u.turret => (650., 12., 1.5),
                _ => (460., 12., 1.5),
            };
            if !u.turret && now % HZ == 0 {
                u.hp = (u.hp + u.max_hp * 0.02 * owner.level("orchestrator.wave.017") as f32)
                    .min(u.max_hp);
            }
            let range = range
                * if u.turret {
                    1. + owner.bonus("deployer.range")
                } else {
                    1.
                };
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
                    + owner.bonus("orchestrator.move")
                    + 0.15 * owner.project(3))
                    * if d < 30. { -180. } else { 260. }
                    / HZ as f32;
                let (x, y) = (u.x + a.cos() * stride, u.y + a.sin() * stride);
                if self.map.free(x, u.y, 14.) {
                    u.x = x;
                }
                if self.map.free(u.x, y, 14.) {
                    u.y = y;
                }
            }
            let rate = (owner.rate() - owner.stats.aura.rate + u.aura.rate)
                * frequency
                * (1. + 0.10 * level)
                * if boost { 1.5 } else { 1. };
            u.cooldown = (u.cooldown - rate / HZ as f32).max(-rate / HZ as f32);
            let Some(e) = target else { continue };
            let distance = u.dist(e.x, e.y);
            u.angle = (e.y - u.y).atan2(e.x - u.x);
            if distance > range
                || u.cooldown > 0.
                || self.map.distance([u.x, u.y], u.angle, distance, 1.) < distance
            {
                continue;
            }
            u.cooldown += 1.;
            let damage = damage * (1. + u.aura.damage) / (1. + owner.stats.aura.damage)
                * formation
                * (1. + 0.2 * owner.project(5))
                * (1. + 0.15 * level)
                * if boost { 2. } else { 1. };
            for barrel in 0..u.barrels {
                let before = e.hp + e.protection.shield;
                e.impact(now, u.owner, damage, &mut self.journal);
                if u.turret && owner.level("deployer.boss.002") > 0 {
                    let dealt = (before - e.hp - e.protection.shield).max(0.);
                    combat::heal(&mut u.hp, u.max_hp, 0.05 * dealt);
                }
                let across = (barrel as f32 - (u.barrels - 1) as f32 / 2.) * 4.;
                self.field.lines.push(Line {
                    width: 3.,
                    start: [u.x - u.angle.sin() * across, u.y + u.angle.cos() * across],
                    end: [e.x, e.y],
                    kind: if u.turret { "turret" } else { "agent" },
                    until: now + 5,
                });
            }
        }
    }
}
