//! Autocomplete. Commands and electric effects are resolved on the server.
use super::*;
use rand::Rng;
use specialists::Line;
use std::f32::consts::TAU;

#[derive(Default, Clone, Copy)]
pub(super) struct DroneSupport {
    pub tonic: patcher::Tonic,
    pub clock: f64,
}

#[derive(Default, Serialize)]
pub(super) struct Computer {
    pub drone_bonus: f32,
    #[serde(skip)]
    pub drone_support: Vec<DroneSupport>,
    pub skips: Vec<u32>,
    pub barrage: Vec<u32>,
    #[serde(skip)]
    pub repeat: Vec<(u32, bool)>,
    #[serde(skip)]
    pub auto_repeat: BTreeMap<u32, u32>,
    #[serde(skip)]
    pub manual: u32,
    #[serde(skip)]
    pub backup: u32,
    #[serde(skip)]
    pub extra: u32,
    #[serde(skip)]
    pub intercept: u32,
    #[serde(skip)]
    pub hit: u32,
    #[serde(skip)]
    pub retaliate: u32,
    #[serde(skip)]
    pub skip: Option<[f32; 2]>,
    #[serde(skip)]
    pub drone_salvo: bool,
}
#[derive(Default)]
pub(super) struct Signal {
    pub until: u32,
    pub next: u32,
    pub shock: u32,
    pub no_spawn: bool,
    pub owner: u32,
    pub support: Option<Box<patcher::ControlledClinic>>,
}
#[derive(Clone, Copy)]
pub(super) enum AttackSupport {
    Owner,
    Controlled((f32, f32)),
    Drone((f32, f32)),
}
impl AttackSupport {
    pub(super) fn projectile(b: &Bullet) -> Self {
        if b.flight.controlled_missile {
            Self::Controlled(b.flight.controlled_local)
        } else if let Some(local) = b.flight.drone_local {
            Self::Drone(local)
        } else {
            Self::Owner
        }
    }

    fn controlled(e: &Enemy) -> Self {
        Self::Controlled(
            e.signal
                .support
                .as_ref()
                .map_or((0., 0.), |s| (s.aura.damage, s.clinic.tonic.damage)),
        )
    }
}

#[derive(Serialize)]
pub(super) struct Field {
    pub pos: [f32; 2],
    pub end: u32,
    pub power: f32,
    #[serde(skip)]
    support: AttackSupport,
}

pub(super) fn missile(
    next: &mut u32,
    out: &mut Vec<Bullet>,
    p: &Player,
    now: u32,
    [x, y]: [f32; 2],
    a: f32,
    kind: &'static str,
    scale: f32,
) {
    *next += 1;
    out.push(Bullet {
        id: *next,
        ignore: None,
        owner: p.id,
        x,
        y,
        kind,
        flight: spam::Flight {
            power: scale,
            start: now,
            ..Default::default()
        },
        expires: now + (2.4 * HZ as f32).ceil() as u32,
        vx: 430. * a.cos(),
        vy: 430. * a.sin(),
        r: 7.
            * (1.
                + 0.75 * p.skill(74) as f32
                + if kind == "barrage" {
                    0.3 * p.skill(33) as f32
                } else {
                    0.
                }),
    });
}
impl Player {
    pub(super) fn rocket_delay(&self) -> u32 {
        (self.charge_ticks(6) as f32
            / ((1. - 0.25 * self.skill(70) as f32)
                * (1. - 0.25 * self.skill(73) as f32)
                * (1. - 0.5 * self.skill(74) as f32)))
            .ceil() as u32
    }
    pub(super) fn launch(
        &mut self,
        now: u32,
        alt: bool,
        next: &mut u32,
        out: &mut Vec<Bullet>,
        rng: &mut StdRng,
    ) {
        let max = (3 + self.bonus("autocomplete.charges") as usize + self.project(13) as usize)
            * (1 + self.skill(73) as usize);
        let before = self.charges.len();
        self.charges.retain(|&t| t > now);
        for _ in self.charges.len()..before {
            if !self.charges.is_empty() && rng.random_range(0..100) < 15 * self.skill(8) {
                self.charges.remove(0);
            }
        }
        let mut volleys = vec![];
        self.computer.repeat.retain(|&(due, barrage)| {
            if due <= now {
                volleys.push(barrage);
                false
            } else {
                true
            }
        });
        if self.charges.is_empty() && self.legend(6) > 0 {
            if self.computer.extra == 0 {
                self.computer.extra = now + self.rocket_delay()
            } else if now >= self.computer.extra {
                volleys.push(false);
                self.computer.extra = 0;
            }
        } else {
            self.computer.extra = 0;
        }
        if self.fire || self.control.press {
            if self.charges.len() < max {
                while self.charges.len() < max && self.due(now, 2. * self.rate()) {
                    if self.skill(6) == 0 || rng.random_range(0..100) >= 10 * self.skill(6) {
                        self.queue_charge(now + self.rocket_delay());
                    }
                    self.computer.manual += 1;
                    if self.computer.manual % 5 == 0
                        && self.skill(10) > 0
                        && !self.charges.is_empty()
                    {
                        self.charges.remove(0);
                    }
                    volleys.push(false);
                    for j in 1..=self.skill(2) {
                        self.computer
                            .repeat
                            .push((now + (j as f32 * 0.18 * HZ as f32).ceil() as u32, false));
                    }
                }
            } else if now >= self.computer.backup && self.skill(9) > 0 {
                self.computer.backup = now + 5 * HZ;
                for _ in 0..self.skill(9) {
                    missile(
                        next,
                        out,
                        self,
                        now,
                        [self.x, self.y],
                        self.angle,
                        "missile",
                        1.,
                    );
                }
            }
        }
        if self.computer.skip.is_some() {
            for _ in 0..self.skill(37).min(self.charges.len() as u32) {
                self.charges.remove(0);
            }
            self.replenish(Source::Shift, 20. * self.shield() * self.skill(38) as f32);
            if self.skill(39) > 0 {
                volleys.push(false);
            }
        }
        if alt {
            self.computer.barrage.retain(|&t| t > now);
            self.computer.barrage.push(now + self.ability_ticks(false));
            self.secondary_until = if self.computer.barrage.len() > self.skill(35) as usize {
                self.computer.barrage[0]
            } else {
                now + 1
            };
            if self.skill(34) > 0 {
                self.charges.clear();
            }
            volleys.push(true);
            for i in 1..=self.skill(32) {
                self.computer.repeat.push((now + i * 12, true));
            }
            self.computer.drone_salvo = self.skill(25) > 0;
        }
        self.missiles = max.saturating_sub(self.charges.len());
        for barrage in volleys {
            let n = if barrage {
                10 + 3 * self.skill(31)
            } else {
                self.rockets() + self.skill(11)
            };
            for i in 0..n {
                let a = self.angle
                    + if barrage {
                        TAU * i as f32 / n as f32
                    } else {
                        (i as f32 - (n - 1) as f32 / 2.) * 0.14
                    };
                missile(
                    next,
                    out,
                    self,
                    now,
                    [self.x, self.y],
                    a,
                    if barrage { "barrage" } else { "missile" },
                    1.,
                );
            }
            if !barrage && self.skill(4) > 0 {
                missile(
                    next,
                    out,
                    self,
                    now,
                    [self.x, self.y],
                    self.angle,
                    "missile",
                    2.,
                );
            }
        }
    }
}
fn take(e: &mut Enemy, p: &Player, now: u32) {
    if e.signal.until <= now || e.signal.owner != p.id {
        e.signal.support = None;
        e.protection.ally_shield = 0.;
    }
    e.signal.owner = p.id;
    e.signal.until = now + (3 + p.skill(46)) * HZ / if e.elite { 2 } else { 1 };
}
pub(super) fn control(enemies: &mut [Enemy], i: usize, p: &Player, now: u32) {
    if enemies[i].hp <= 0. {
        return;
    }
    let origin = [enemies[i].x, enemies[i].y];
    take(&mut enemies[i], p, now);
    if p.legend(4) > 0 {
        let mut skip = vec![i];
        for _ in 0..2 {
            if let Some(j) = arsenal::nearest(enemies, now, origin, 240., &skip) {
                skip.push(j);
                take(&mut enemies[j], p, now);
            }
        }
    }
}
pub(super) struct Electricity<'a> {
    pub now: u32,
    pub enemies: &'a mut [Enemy],
    pub log: &'a mut Journal,
    pub lines: &'a mut Vec<Line>,
    pub fields: &'a mut Vec<Field>,
    pub rng: &'a mut StdRng,
}
impl Electricity<'_> {
    fn zap(&mut self, p: &Player, i: usize, power: f32, support: AttackSupport) {
        let e = &mut self.enemies[i];
        if infection::controlled(e, self.now) {
            return;
        }
        let scale = 1. + if e.signal.shock > self.now { 0.2 } else { 0. };
        let damage = power * scale * (1. + 0.15 * p.skill(59) as f32);
        let origin = (0., "impact", p.id);
        match support {
            AttackSupport::Owner => e.armored_hit(self.now, p.id, damage, 0., origin, self.log),
            AttackSupport::Controlled(local) => {
                e.armored_hit_controlled(self.now, p, damage, origin, local, self.log);
            }
            AttackSupport::Drone((aura, tonic)) => {
                e.armored_hit_local(self.now, p, damage, 0., origin, aura, tonic, self.log);
            }
        }
        if p.skill(63) > 0 {
            e.signal.shock = self.now + 2 * HZ;
        }
        if p.skill(62) > 0 && self.rng.random_range(0..100) < 10 * p.skill(62) {
            e.status.stun = self.now + HZ / 3;
        }
        if p.skill(67) > 0 && self.rng.random_range(0..100) < 10 * p.skill(67) {
            take(e, p, self.now);
        }
    }
    pub fn arc(&mut self, p: &Player, start: [f32; 2], seed: Option<usize>, damage: f32) {
        self.arc_source(p, start, seed, damage, AttackSupport::Owner);
    }
    pub(super) fn arc_source(
        &mut self,
        p: &Player,
        start: [f32; 2],
        seed: Option<usize>,
        damage: f32,
        support: AttackSupport,
    ) {
        // Every electrical source treats a hypnotized unit as an ally.
        // nearest also checks the live signal after each proc in this chain.
        let allies: Vec<_> = self
            .enemies
            .iter()
            .enumerate()
            .filter_map(|(i, e)| infection::controlled(e, self.now).then_some(i))
            .collect();
        let mut queue = vec![(start, seed, true); 1 + p.skill(66) as usize];
        while let Some((mut from, root, primary)) = queue.pop() {
            let mut visited = allies.clone();
            if let Some(root) = root
                && !visited.contains(&root)
            {
                visited.push(root);
            }
            for _ in 0..3 + p.skill(60) + 2 * p.skill(61) {
                let Some(j) = arsenal::nearest(self.enemies, self.now, from, 190., &visited) else {
                    break;
                };
                visited.push(j);
                let to = [self.enemies[j].x, self.enemies[j].y];
                self.zap(p, j, damage, support);
                if p.skill(64) > 0 {
                    for k in 0..self.enemies.len() {
                        let e = &self.enemies[k];
                        if e.hp > 0.
                            && !visited.contains(&k)
                            && contact(from, to, [e.x, e.y], e.r + 1.5).is_some()
                        {
                            self.zap(p, k, damage, support);
                        }
                    }
                }
                if p.skill(65) > 0 {
                    self.fields.push(Field {
                        pos: to,
                        end: self.now + 2 * HZ,
                        power: damage * 0.2,
                        support,
                    });
                }
                self.lines.push(Line {
                    source: None,
                    wall_partner: None,
                    width: 3.,
                    start: from,
                    end: to,
                    kind: "arc",
                    until: self.now + 9,
                });
                if primary && p.legend(9) > 0 {
                    queue.push((to, Some(j), false));
                }
                from = to;
            }
        }
    }
}
impl Game {
    pub(super) fn commands(&mut self) {
        let now = self.tick;
        let allies: Vec<_> = self
            .players
            .values()
            .filter(|p| p.hp > 0.)
            .map(|p| [p.x, p.y])
            .collect();
        let Some(p) = self.players.values_mut().find(|p| p.class == Some(1)) else {
            return;
        };
        let f = &mut self.field;
        f.controlled.clear();
        f.electric.retain(|field| field.end > now);
        let origin = [p.x, p.y];
        let mut chains = vec![];
        let watermark = self.journal.seq;
        kill_reactions(
            p,
            now,
            0,
            &self.journal,
            &self.enemies,
            &mut self.next,
            &mut self.bullets,
        );
        if let Some(point) = p.computer.skip.take() {
            if p.skill(43) > 0 {
                let mut skip = vec![];
                for _ in 0..3 {
                    if let Some(i) = arsenal::nearest(&self.enemies, now, origin, 180., &skip) {
                        control(&mut self.enemies, i, p, now);
                        skip.push(i);
                    }
                }
            }
            if p.skill(40) > 0 {
                f.lines.push(Line {
                    source: None,
                    wall_partner: None,
                    width: 6.,
                    start: point,
                    end: origin,
                    kind: "arc",
                    until: now + HZ / 2,
                });
                for e in &mut self.enemies {
                    if !infection::controlled(e, now)
                        && contact(point, origin, [e.x, e.y], e.r + 6.).is_some()
                    {
                        e.impact(now, p.id, 42., &mut self.journal);
                    }
                }
            }
        }
        // Some enemy hazards deal damage after this pass. Consume that hit
        // on the next step, keeping the cooldown based on the actual impact.
        let hit = std::mem::take(&mut p.computer.hit);
        if p.hp > 0. && hit > 0 && hit <= now && hit >= p.computer.retaliate {
            p.computer.retaliate = hit + HZ;
            if p.skill(58) > 0 {
                chains.push((origin, None, AttackSupport::Owner));
            }
            for j in 0..2 * p.skill(18) {
                missile(
                    &mut self.next,
                    &mut self.bullets,
                    p,
                    now,
                    origin,
                    p.angle + j as f32 * 2.4,
                    "missile",
                    1.,
                );
            }
        }
        if p.hp > 0. && now >= p.computer.intercept && p.skill(26) + p.legend(13) > 0 {
            let radius = 120. * (1. + 0.2 * p.skill(27) as f32).sqrt();
            p.computer.intercept = now + (16. / (1. + 0.2 * p.skill(28) as f32)).ceil() as u32;
            let mut limit = 1 + p.skill(29);
            let mut converted = vec![];
            self.bullets.retain(|b| {
                if limit == 0 || b.kind != "hostile" {
                    return true;
                }
                if (p.x - b.x).hypot(p.y - b.y) > radius
                    && !(p.skill(30) > 0
                        && allies
                            .iter()
                            .any(|a| (a[0] - b.x).hypot(a[1] - b.y) <= radius))
                {
                    return true;
                }
                limit -= 1;
                if p.legend(13) > 0 {
                    missile(
                        &mut self.next,
                        &mut converted,
                        p,
                        now,
                        [b.x, b.y],
                        (-b.vy).atan2(-b.vx),
                        "missile",
                        1.,
                    );
                }
                false
            });
            self.bullets.extend(converted);
        }
        let mut team = vec![];
        for (i, e) in self.enemies.iter().enumerate() {
            if now < e.signal.until {
                f.controlled.insert(e.id, e.signal.until);
                if !e.boss {
                    if e.hp > 0. {
                        team.push(i)
                    } else if p.legend(14) > 0 {
                        chains.push(([e.x, e.y], Some(i), AttackSupport::controlled(e)));
                    }
                }
            }
        }
        let mut links = vec![];
        for &i in &team {
            let e = &mut self.enemies[i];
            let source = e.id;
            let pos = [e.x, e.y];
            if p.skill(69) > 0 {
                links.push((pos, AttackSupport::controlled(e)));
            }
            if now % (2 * HZ) == 0 && p.skill(68) > 0 {
                chains.push((pos, Some(i), AttackSupport::controlled(e)));
            }
            if e.signal.next > now {
                continue;
            }
            let (aura, tonic) = e
                .signal
                .support
                .as_ref()
                .map_or((0., 0.), |s| (s.aura.damage, s.clinic.tonic.damage));
            let rate = e
                .signal
                .support
                .as_ref()
                .map_or(0., |s| s.aura.rate + s.clinic.tonic.rate);
            e.signal.next =
                now + (HZ as f32 / (1. + 0.25 * p.skill(49) as f32 + rate)).ceil() as u32;
            let Some(j) = arsenal::nearest(&self.enemies, now, pos, 720., &team) else {
                continue;
            };
            let t = &mut self.enemies[j];
            let power = 24.
                * (1.
                    + 0.3 * p.skill(48) as f32
                    + 0.05 * (team.len() - 1) as f32 * p.skill(51) as f32)
                * if t.boss && p.skill(50) > 0 { 2. } else { 1. };
            if p.legend(8) > 0 {
                missile(
                    &mut self.next,
                    &mut self.bullets,
                    p,
                    now,
                    pos,
                    (t.y - pos[1]).atan2(t.x - pos[0]),
                    "missile",
                    power / 120.,
                );
                let shot = self.bullets.last_mut().expect("missile appended");
                shot.ignore = Some(source);
                shot.flight.controlled_missile = true;
                shot.flight.controlled_local = (aura, tonic);
            } else {
                t.armored_hit_controlled(
                    now,
                    p,
                    power,
                    (0., "controlled", source),
                    (aura, tonic),
                    &mut self.journal,
                );
                f.lines.push(Line {
                    source: None,
                    wall_partner: None,
                    start: pos,
                    end: [t.x, t.y],
                    width: 3.,
                    kind: "arc",
                    until: now + 10,
                });
            }
        }
        if now % (HZ / 4) == 0 {
            let rockets: Vec<_> = self
                .bullets
                .iter()
                .filter(|b| b.owner == p.id && b.homing())
                .map(|b| ([b.x, b.y], AttackSupport::projectile(b)))
                .collect();
            if p.skill(55) > 0 {
                for &(pos, support) in &rockets {
                    f.electric.push(Field {
                        pos,
                        end: now + HZ / 4,
                        power: 8.,
                        support,
                    });
                }
            }
            let groups = [links, if p.skill(54) > 0 { rockets } else { vec![] }];
            let mut electricity = Electricity {
                now,
                enemies: &mut self.enemies,
                log: &mut self.journal,
                lines: &mut f.lines,
                fields: &mut f.electric,
                rng: &mut self.rng,
            };
            for group in groups {
                for pair in group.windows(2) {
                    electricity.lines.push(Line {
                        source: None,
                        wall_partner: None,
                        start: pair[0].0,
                        end: pair[1].0,
                        width: 3.,
                        kind: "arc",
                        until: now + HZ / 4,
                    });
                    for i in 0..electricity.enemies.len() {
                        let e = &electricity.enemies[i];
                        if e.hp > 0.
                            && !team.contains(&i)
                            && contact(pair[0].0, pair[1].0, [e.x, e.y], e.r + 2.).is_some()
                        {
                            electricity.zap(p, i, 9., pair[0].1);
                        }
                    }
                }
            }
            for k in 0..electricity.fields.len() {
                let Field {
                    pos,
                    power,
                    support,
                    ..
                } = electricity.fields[k];
                for i in 0..electricity.enemies.len() {
                    let e = &electricity.enemies[i];
                    if e.hp > 0. && (e.x - pos[0]).hypot(e.y - pos[1]) <= 70. + e.r {
                        electricity.zap(p, i, power, support);
                    }
                }
            }
        }
        for (point, seed, support) in chains {
            Electricity {
                now,
                enemies: &mut self.enemies,
                log: &mut self.journal,
                lines: &mut f.lines,
                fields: &mut f.electric,
                rng: &mut self.rng,
            }
            .arc_source(p, point, seed, 42., support);
        }
        // Controlled units, skip arcs and electricity can kill during this
        // pass. Apply reactions to those new kills, not to the earlier kills.
        if self.journal.seq > watermark {
            kill_reactions(
                p,
                now,
                watermark,
                &self.journal,
                &self.enemies,
                &mut self.next,
                &mut self.bullets,
            );
        }
    }
}

fn kill_reactions(
    p: &mut Player,
    now: u32,
    watermark: u64,
    journal: &Journal,
    enemies: &[Enemy],
    next: &mut u32,
    bullets: &mut Vec<Bullet>,
) {
    for ev in journal
        .events
        .iter()
        .rev()
        .take_while(|ev| ev.tick == now && ev.id > watermark)
        .filter(|ev| ev.kind == "enemy_defeated" && ev.actor == p.id)
    {
        if p.skill(7) > 0
            && let Some(t) = p.charges.iter_mut().min()
        {
            *t = t.saturating_sub(HZ / 2);
        }
        if p.legend(1) > 0
            && !enemies
                .iter()
                .any(|e| e.id == ev.target && e.signal.no_spawn)
        {
            for angle in [0., TAU / 2.] {
                missile(
                    next,
                    bullets,
                    p,
                    now,
                    [ev.x, ev.y],
                    angle,
                    "echo_missile",
                    0.55,
                );
            }
        }
    }
}
