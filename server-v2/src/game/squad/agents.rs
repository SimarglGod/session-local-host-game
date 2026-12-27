use super::*;
#[derive(Default)]
pub(in crate::game) struct Army {
    pub buff: context::Support,
    pub guard: Option<u32>,
    pub redirect: f32,
    pub kills: u32,
    shift: Vec<u32>,
    alt: Vec<u32>,
    overflow: u32,
    sacrifice: u32,
    respawn: u32,
    rescue: u32,
}
impl Army {
    pub(in crate::game) fn clear_medical_rescue(&mut self) {
        self.rescue = 0;
    }
    pub(in crate::game) fn pending_charge_deadlines(&self, shift: bool) -> &[u32] {
        if shift { &self.shift } else { &self.alt }
    }
    pub(in crate::game) fn charge_hud(
        &self,
        now: u32,
        base: u32,
        extra: u32,
        swap: bool,
    ) -> Option<([u32; 2], u32)> {
        if extra == 0 {
            return None;
        }
        let reserve = if swap { &self.shift } else { &self.alt };
        let deadlines = reserve
            .iter()
            .copied()
            .chain(std::iter::once(base))
            .filter(|&due| due > now);
        let mut pending = 0;
        let mut next = u32::MAX;
        for due in deadlines {
            pending += 1;
            next = next.min(due);
        }
        let cap = extra + 1;
        let stock = cap.saturating_sub(pending);
        Some(([stock, cap], if pending > 0 { next } else { 0 }))
    }
}
#[derive(Default)]
pub(super) struct Agent {
    pub special: u8,
    scaled: bool,
    factor: f32,
    fused: bool,
    junior: bool,
    child: u32,
    frenzy: u32,
    shots: u32,
    intercept: u32,
    contact: BTreeMap<u32, u32>,
}
// Only serialize this small visual discriminator, not private AI/counters.
// 1 = legendary Super Agent; 2/3 = personal/developer guard;
// 4 = elite/fused ordinary agent; 5 = temporary Scaling (RMB) agent.
// Distinguish the source, not a heuristic on HP or expiry.
fn display_kind(agent: &Agent) -> u8 {
    if agent.special != 0 {
        agent.special
    } else if agent.scaled {
        5
    } else if agent.fused || agent.factor >= 3. {
        4
    } else {
        0
    }
}
pub(super) fn ordinary_display(agent: &Agent) -> bool {
    display_kind(agent) == 0
}
pub(super) fn serialize_display_kind<S: serde::Serializer>(
    agent: &Agent,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_u8(display_kind(agent))
}
fn spawn(next: &mut u32, owner: u32, pos: [f32; 2], profile: u32, mult: f32) -> Unit {
    *next += 1;
    let mut u = Unit::new(*next, owner, false, pos);
    u.profile = profile;
    u.agent.factor = mult;
    u.max_hp = [100., 300., 60., 90.][profile as usize] * mult;
    u.hp = u.max_hp;
    u
}
#[test]
fn equal_health_heavy_and_elite_agents_have_distinct_wire_identity() {
    let mut next = 0;
    let heavy = spawn(&mut next, 1, [1800., 2050.], 1, 1.);
    let mut elite = spawn(&mut next, 1, [1900., 2050.], 0, 3.);
    assert_eq!(heavy.max_hp, elite.max_hp);
    let ordinary = serde_json::to_value(&heavy).unwrap();
    let triple = serde_json::to_value(&elite).unwrap();
    assert!(ordinary.get("agent_kind").is_none());
    assert_eq!(triple["agent_kind"].as_u64(), Some(4));
    assert!(elite.regular());
    for kind in [1, 2, 3] {
        elite.agent.special = kind;
        let special = serde_json::to_value(&elite).unwrap();
        assert_eq!(special["agent_kind"].as_u64(), Some(u64::from(kind)));
        assert!(!elite.regular());
    }
}
fn strength(u: &Unit, p: &Player) -> f32 {
    u.agent.factor
        * (1. + 0.05 * (p.army.kills / 30 * p.legend(7)) as f32)
        * (1. - 0.3 * p.skill(82) as f32)
        * (1. + 1.5 * p.skill(83) as f32)
}
pub(super) fn vitality(u: &Unit, p: &Player) -> f32 {
    strength(u, p)
        * (1. - 0.2 * p.skill(78) as f32)
        * (1. + p.skill(81) as f32)
        * (1. - 0.25 * p.skill(84) as f32)
}
pub(super) fn speed(u: &Unit, p: &Player, t: u32) -> f32 {
    (1. - 0.25 * p.skill(80) as f32)
        * (1. - 0.4 * p.skill(87) as f32)
        * if u.hp * 10. < u.max_hp * 3. {
            1. + p.skill(16) as f32
        } else {
            1.
        }
        * if u.frenzy_active(t) { 2. } else { 1. }
        * if p.kit.active > t {
            1. + 0.5 * p.skill(71) as f32
        } else {
            1.
        }
}
impl Unit {
    fn frenzy_active(&self, t: u32) -> bool {
        self.agent.frenzy > t
    }
    pub(super) fn regular(&self) -> bool {
        !self.turret && self.until == 0 && self.agent.special == 0
    }
}
pub(super) fn create(
    units: &mut Vec<Unit>,
    p: &mut Player,
    t: u32,
    pos: [f32; 2],
    next: &mut u32,
    rng: &mut StdRng,
    cap: usize,
    log: &mut Journal,
) {
    let count =
        1 + p.skill(7) + 2 * p.skill(8) + u32::from(rng.random_range(0..100) < 20 * p.skill(6));
    for _ in 0..count {
        let mut u = spawn(
            next,
            p.id,
            pos,
            p.kit.profile,
            if rng.random_range(0..100) < 25 * p.skill(19) {
                3.
            } else {
                1.
            },
        );
        u.escort = units.iter().find(|u| u.regular()).and_then(|u| u.escort);
        if p.legend(9) > 0
            && let Some(same) = units.iter_mut().find(|a| {
                a.regular()
                    && !a.agent.fused
                    && a.profile == u.profile
                    && (a.agent.factor - u.agent.factor).abs() < 0.001
            })
        {
            same.agent.fused = true;
            same.agent.factor *= 3.;
            continue;
        }
        if units.iter().filter(|a| a.regular()).count() >= p.kit.slots {
            if p.legend(5) > 0 && p.army.overflow <= t {
                u.until = t + 12 * HZ;
                p.army.overflow = t + HZ;
            } else if let Some(i) = units.iter().position(Unit::regular) {
                units.remove(i);
            }
        }
        log.record(t, "placed", p.id, u.id, pos, 0.);
        units.push(u);
    }
    if rng.random_range(0..100) >= 10 * p.skill(5) {
        p.spend(t, 20, cap);
    }
}
pub(super) fn orders(
    units: &mut Vec<Unit>,
    p: &mut Player,
    team: &[(u32, f32, f32)],
    t: u32,
    next: &mut u32,
    map: &Map,
    cap: usize,
) {
    if p.legend(10) > 0 && t >= p.army.respawn && !units.iter().any(|u| u.agent.special == 1) {
        let mut a = spawn(next, p.id, [p.x, p.y], 0, 3.);
        a.agent.special = 1;
        units.push(a);
    }
    if p.legend(11) > 0 {
        for &(id, x, y) in team {
            if !units
                .iter()
                .any(|u| u.agent.special == 2 && u.escort == Some(id))
            {
                let mut a = spawn(next, p.id, [x, y], 0, 1.);
                a.agent.special = 2;
                a.escort = Some(id);
                units.push(a);
            }
        }
        if team.len() == 1 && !units.iter().any(|u| u.agent.special == 3) {
            let mut a = spawn(next, p.id, [p.x, p.y], 0, 1.);
            a.agent.special = 3;
            units.push(a);
        }
    }
    p.army.alt.retain(|&due| due > t);
    if std::mem::take(&mut p.secondary)
        && (t >= p.secondary_until || p.army.alt.len() < p.skill(70) as usize)
    {
        let due = t + p.ability_ticks(false);
        if t >= p.secondary_until {
            p.secondary_until = due;
        } else {
            p.army.alt.push(due);
        }
        if p.skill(69) > 0 {
            p.charges.clear();
            p.refresh(t, cap);
        }
        units.retain(|u| u.turret || u.until == 0 || u.agent.junior);
        p.kit.active = t + p.duration(14., "orchestrator.secondary_duration");
        let factor = 1. + 0.3 * p.skill(67) as f32;
        if p.skill(68) > 0 {
            let copies: Vec<_> = units
                .iter()
                .filter(|u| u.regular())
                .map(|u| {
                    let mut a = spawn(next, p.id, [u.x, u.y], u.profile, u.agent.factor * factor);
                    a.until = p.kit.active;
                    a.agent.scaled = true;
                    a.escort = u.escort;
                    a
                })
                .collect();
            units.extend(copies);
        }
        for &(id, x, y) in team {
            for _ in 0..=p.skill(66) {
                let mut a = spawn(next, p.id, [x, y], 0, factor);
                a.until = p.kit.active;
                a.agent.scaled = true;
                a.escort = Some(id);
                units.push(a);
            }
        }
    }
    p.army.shift.retain(|&due| due > t);
    if !std::mem::take(&mut p.shift)
        || t < p.shift_until && p.army.shift.len() >= p.skill(75) as usize
    {
        return;
    }
    let [x, y] = p.cursor();
    let range = 560. * (1. + 0.25 * p.skill(72) as f32);
    let old = [p.x, p.y];
    if let Some(u) = units
        .iter_mut()
        .filter(|u| !u.turret && u.dist(p.x, p.y) <= range && map.free(u.x, u.y, R))
        .min_by(|a, b| a.dist(x, y).total_cmp(&b.dist(x, y)))
    {
        std::mem::swap(&mut p.x, &mut u.x);
        std::mem::swap(&mut p.y, &mut u.y);
        let percent = 0.25 * p.skill(74) as f32;
        combat::heal(&mut u.hp, u.max_hp, u.max_hp * percent);
        p.restore(p.max_hp as f32 * percent);
        if p.skill(76) > 0 {
            let mut a = spawn(next, p.id, old, u.profile, u.agent.factor);
            a.until = t + 6 * HZ;
            units.push(a);
        }
    } else if p.skill(77) > 0 && !units.iter().any(|u| !u.turret) {
        let d = map.distance(old, p.angle, 200., R);
        p.x += p.angle.cos() * d;
        p.y += p.angle.sin() * d;
        p.protection.immune_until = t + HZ / 4;
    } else {
        return;
    }
    p.replenish(Source::Shift, 40. * p.skill(73) as f32 * p.shield());
    if p.legend(13) > 0 {
        p.boost_until = t + 5 * HZ;
        for a in units.iter_mut().filter(|u| !u.turret) {
            a.x = p.x;
            a.y = p.y;
        }
    }
    let due = t + p.ability_ticks(true);
    if t >= p.shift_until {
        p.shift_until = due;
    } else {
        p.army.shift.push(due);
    }
}
fn plasma_cap(p: &Player) -> u32 {
    if p.skill(53) > 0 {
        u32::MAX
    } else {
        50u32.saturating_add(50u32.saturating_mul(p.skill(51)))
    }
}
fn plasma(p: &Player, id: u32, stacks: &mut BTreeMap<u32, u32>, layers: u32) {
    if layers == 0 {
        return;
    }
    let count = stacks.entry(id).or_default();
    *count = count
        .saturating_add(
            layers + p.skill(52) + 3 * p.skill(88) + if *count > 0 { p.skill(62) } else { 0 },
        )
        .min(plasma_cap(p));
}
#[derive(Serialize)]
pub(in crate::game) struct AgentShot {
    id: u32,
    owner: u32,
    agent: u32,
    pos: [f32; 2],
    angle: f32,
    r: f32,
    layers: u32,
    profile: u32,
    #[serde(skip)]
    damage: f32,
    #[serde(skip)]
    aura_damage: f32,
    #[serde(skip)]
    tonic_damage: f32,
    #[serde(skip)]
    range: f32,
    #[serde(skip)]
    remaining: u32,
    #[serde(skip)]
    hit: Vec<u32>,
    #[serde(skip)]
    melee: Option<(u32, [f32; 2])>,
}

#[cfg(test)]
impl AgentShot {
    pub(in crate::game) fn damage(&self) -> f32 {
        self.damage
    }
}
pub(super) fn attack(
    u: &mut Unit,
    p: &Player,
    target: &Enemy,
    shots: &mut Vec<AgentShot>,
    t: u32,
    dmg: f32,
    range: f32,
    rng: &mut StdRng,
    next: &mut u32,
) {
    let w = |k| p.skill(k) as f32;
    let count = (1 + p.skill(13))
        * (1 + p.skill(20))
        * (if u.profile == 0 {
            1 + 2 * p.skill(41)
        } else {
            1
        })
        * if t < p.kit.active {
            1 + p.legend(15)
        } else {
            1
        };
    let base = dmg
        * strength(u, p)
        * (1. + 0.75 * w(80))
        * (1. - 0.2 * w(81))
        * (1. - 0.3 * w(85))
        * (1. - 0.15 * w(86))
        * (1. - 0.3 * w(88))
        * if t < p.boost_until { 2. } else { 1. }
        * if u.escort.is_some() {
            1. + 0.3 * p.legend(12) as f32
        } else {
            1.
        };
    for _ in 0..count {
        u.agent.shots += 1;
        let fifth = u.agent.shots % 5 == 0;
        let layers = u32::from(
            w(50) > 0.
                || w(53) > 0.
                || p.legend(4) + p.legend(8) > 0
                || p.kit.active > t && w(65) > 0.
                || u.profile == 1 && w(55) > 0.
                || fifth && w(61) > 0.,
        ) + u32::from(fifth) * p.skill(49)
            + if u.profile == 3 { 2 * p.skill(56) } else { 0 };
        let all = u.profile == 2 && w(46) > 0.
            || layers > 0 && w(59) > 0.
            || u.profile == 1 && w(44) > 0.;
        let damage = base
            * if fifth && w(61) > 0. { 3. } else { 1. }
            * if layers > 0 { 1. + 1.5 * w(87) } else { 1. };
        let echo = p.skill(21) > 0 && rng.random_range(0..100) < 15;
        for _ in 0..=u32::from(echo) {
            *next += 1;
            let r = if layers > 0 {
                3. * (1. + 0.75 * w(87)) * if fifth && w(61) > 0. { 1.5 } else { 1. }
            } else {
                3.
            };
            shots.push(AgentShot {
                id: *next,
                owner: p.id,
                agent: u.id,
                pos: [u.x, u.y],
                angle: u.angle,
                r,
                layers,
                profile: u.profile,
                damage,
                aura_damage: u.aura.damage,
                tonic_damage: u.clinic.tonic.damage,
                range,
                remaining: if all { u32::MAX } else { 1 + p.skill(14) },
                hit: vec![],
                melee: (u.profile == 1).then_some((target.id, [target.x, target.y])),
            });
        }
    }
}

fn reward_kill(
    u: &mut Unit,
    p: &Player,
    coated: bool,
    t: u32,
    next: &mut u32,
    births: &mut Vec<Unit>,
) {
    combat::heal(
        &mut u.hp,
        u.max_hp,
        u.max_hp * (0.2 * p.skill(18) as f32 + if coated { 0.1 * p.skill(64) as f32 } else { 0. }),
    );
    if u.profile == 0 && p.skill(42) > 0 {
        u.agent.frenzy = t + 3 * HZ;
    }
    if p.legend(1) > 0 && !u.agent.junior && t >= u.agent.child {
        let mut a = spawn(next, p.id, [u.x, u.y], u.profile, 0.5 * u.agent.factor);
        a.until = t + 10 * HZ;
        a.agent.junior = true;
        births.push(a);
        u.agent.child = t + 5 * HZ;
    }
}

impl Game {
    pub(in crate::game) fn agent_shots(&mut self) {
        if self.field.agent_shots.is_empty() {
            return;
        }
        let t = self.tick;
        let mut births = vec![];
        let mut contacts = vec![];
        let mut kills = 0;
        // A heavy strike can move a target into another cell while resolving the volley.
        self.spatial.rebuild(&self.enemies);
        self.field.agent_shots.retain_mut(|s| {
            let Some(p) = self.players.get(&s.owner) else {
                return false;
            };
            let w = |k| p.skill(k) as f32;
            let (sin, cos) = s.angle.sin_cos();
            contacts.clear();
            let start = s.pos;
            let mut flying = false;
            if let Some((id, center)) = s.melee {
                for i in self.spatial.nearby(center[0], center[1], 110.) {
                    let e = &self.enemies[i];
                    if e.hp > 0.
                        && (e.id == id
                            || w(44) > 0. && (e.x - center[0]).hypot(e.y - center[1]) <= 110.)
                    {
                        contacts.push((0., i));
                    }
                }
                self.field.lines.push(Line {
                    source: None,
                    wall_partner: None,
                    start,
                    end: center,
                    until: t + 5,
                    kind: "agent",
                    width: 2. * s.r,
                });
            } else {
                let speed = if s.profile == 2 { 1440. } else { 800. };
                let step = s.range.min(speed / HZ as f32);
                let d = self.map.distance(start, s.angle, step, s.r);
                s.pos = [start[0] + cos * d, start[1] + sin * d];
                s.range -= d;
                flying = d == step && s.range > 0.;
                for i in self.spatial.nearby(start[0], start[1], d + s.r) {
                    let e = &self.enemies[i];
                    if e.hp > 0.
                        && !s.hit.contains(&e.id)
                        && let Some(f) = contact(start, s.pos, [e.x, e.y], e.r + s.r)
                    {
                        contacts.push((f, i));
                    }
                }
            }
            contacts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut moved = false;
            for &(_, i) in &contacts {
                if s.profile == 3 {
                    let e = &self.enemies[i];
                    let (x, y) = (e.x, e.y);
                    let status = (t + 3 * HZ, 0.1 * (1. + 0.25 * w(47)));
                    self.enemies[i].condition.sabotage = status;
                    if w(48) > 0. {
                        for j in self.spatial.nearby(x, y, 110.) {
                            let other = &mut self.enemies[j];
                            if other.hp > 0. && (other.x - x).hypot(other.y - y) <= 110. {
                                other.condition.sabotage = status;
                            }
                        }
                    }
                }
                let e = &mut self.enemies[i];
                plasma(p, e.id, &mut self.field.plasma, s.layers);
                let mult = if e.boss && s.profile == 2 {
                    1. + 0.5 * w(45)
                } else {
                    1.
                };
                e.armored_hit_local(
                    t,
                    p,
                    s.damage * mult,
                    (0.2 * w(15)).min(1.),
                    (0.25 * w(15), "agent", s.agent),
                    s.aura_damage,
                    s.tonic_damage,
                    &mut self.journal,
                );
                if s.profile == 1 && !e.boss {
                    let d = self
                        .map
                        .distance([e.x, e.y], s.angle, 14. * (1. + 0.3 * w(43)), e.r);
                    e.x += cos * d;
                    e.y += sin * d;
                    moved |= d > 0.;
                }
                if e.hp == 0. {
                    kills += 1;
                    if let Some(u) = self
                        .field
                        .units
                        .iter_mut()
                        .find(|u| u.id == s.agent && u.hp > 0.)
                    {
                        reward_kill(
                            u,
                            p,
                            self.field.plasma.contains_key(&e.id),
                            t,
                            &mut self.next,
                            &mut births,
                        );
                    }
                }
                s.remaining -= 1;
                if s.remaining == 0 {
                    break;
                }
                if flying {
                    s.hit.push(e.id);
                }
            }
            if moved {
                self.spatial.rebuild(&self.enemies);
            }
            flying && s.remaining > 0
        });
        self.field.units.extend(births);
        if let Some(p) = self.players.values_mut().find(|p| p.class == Some(3)) {
            p.army.kills += kills;
        }
    }

    /// Publish only real currently usable agent-rescue paths. In particular,
    /// a party wipe may wait for a living agent beside a fallen player, or
    /// an online Orchestrator with a usable reserve-life command. Neither a
    /// dead/expired unit nor an action after the death deadline qualifies.
    pub(in crate::game) fn refresh_agent_rescues(&mut self) -> bool {
        let t = self.tick;
        let owner = self.players.values().find(|p| p.class == Some(3));
        let medical = owner.filter(|p| p.skill(26) > 0).map(|p| p.id);
        let manual = owner
            .filter(|p| {
                p.online
                    && p.hp <= 0.
                    && p.legend(14) > 0
                    && t.saturating_add(1).max(p.army.sacrifice) < p.downed_until
                    && self
                        .field
                        .units
                        .iter()
                        .any(|u| u.owner == p.id && u.hp > 0. && u.regular())
            })
            .map(|p| (p.id, p.army.sacrifice));
        let mut pending = false;
        for p in self.players.values_mut() {
            p.agent_rescue = None;
            if p.hp > 0. || p.downed_until <= t {
                continue;
            }
            let manual_at = manual.filter(|(id, _)| *id == p.id).map(|(_, at)| at);
            let medical_ticks = medical
                .filter(|&owner| {
                    let completion = t.saturating_add((3 * HZ).saturating_sub(p.army.rescue));
                    completion < p.downed_until
                        && self.field.units.iter().any(|u| {
                            u.owner == owner
                                && !u.turret
                                && u.hp > 0.
                                && (u.until == 0 || u.until > completion)
                                && u.dist(p.x, p.y) < 180.
                        })
                })
                .map(|_| p.army.rescue);
            if manual_at.is_some() || medical_ticks.is_some() {
                p.agent_rescue = Some(super::super::combat::AgentRescue {
                    manual_at,
                    medical_ticks,
                });
                pending = true;
            }
        }
        pending
    }

    pub(in crate::game) fn army_support(&mut self) {
        let t = self.tick;
        for p in self.players.values_mut() {
            p.army.buff = Default::default();
            p.army.guard = None;
        }
        let Some(owner) = self.players.values_mut().find(|p| p.class == Some(3)) else {
            return;
        };
        if owner.hp <= 0.
            && owner.downed_until > t
            && owner.legend(14) > 0
            && owner.control.action == Some(Action::Remove)
            && t >= owner.army.sacrifice
            && let Some(i) = self
                .field
                .units
                .iter()
                .position(|u| u.owner == owner.id && u.hp > 0. && u.regular())
        {
            self.field.units.remove(i);
            owner.revive(t, 0.3);
            owner.army.sacrifice = t + 30 * HZ;
            self.journal.record(
                t,
                "revived",
                owner.id,
                owner.id,
                [owner.x, owner.y],
                owner.hp,
            );
        }
        let provider = owner.id;
        let skills: [u32; 89] = std::array::from_fn(|k| owner.skill(k));
        let w = |k: usize| skills[k] as f32;
        let amp = (1. + 0.5 * w(38))
            * (1. + w(85))
            * if owner.kit.active > t {
                1. + owner.legend(15) as f32
            } else {
                1.
            };
        let escort = 0.3 * owner.legend(12) as f32;
        let order = owner.kit.order;
        let mut repair = vec![];
        let mut interceptions = Interceptions::default();
        for u in self
            .field
            .units
            .iter_mut()
            .filter(|u| !u.turret && u.hp > 0.)
        {
            if w(28) > 0. && u.agent.intercept <= t {
                let mut count = 0;
                interceptions.retain(&mut self.bullets, |b| {
                    if count <= skills[30] && b.kind == "hostile" && u.dist(b.x, b.y) < 100. {
                        count += 1;
                        false
                    } else {
                        true
                    }
                });
                if count > 0 {
                    u.agent.intercept = t + (0.6 * HZ as f32 / (1. + 0.2 * w(29))) as u32;
                }
            }
            if w(63) > 0. {
                u.agent.contact.retain(|_, expiry| *expiry > t);
                for e in self
                    .enemies
                    .iter()
                    .filter(|e| e.hp > 0. && (u.x - e.x).hypot(u.y - e.y) < e.r + 16.)
                {
                    if !u.agent.contact.contains_key(&e.id) {
                        u.agent.contact.insert(e.id, t + HZ);
                        plasma(owner, e.id, &mut self.field.plasma, 1);
                    }
                }
            }
            if t % HZ == 0 {
                repair.push((u.id, u.x, u.y));
            }
        }
        interceptions.finish(&mut self.bullets);
        for p in self.players.values_mut() {
            let nearby = self.field.units.iter().filter(|u| {
                u.owner == provider
                    && !u.turret
                    && u.hp > 0.
                    && (u.until == 0 || u.until > t)
                    && u.dist(p.x, p.y) < 180.
            });
            let guard = nearby.clone().find(|u| {
                u.escort == Some(p.id) && (order == 2 || u.until > 0 || u.agent.special == 2)
            });
            let count = nearby.count();
            if count == 0 {
                p.army.rescue = 0;
                continue;
            }
            if p.hp <= 0. {
                if w(26) > 0. && p.downed_until > t {
                    p.army.rescue += 1;
                    if p.army.rescue >= 3 * HZ {
                        p.revive(t, 0.3);
                        self.journal
                            .record(t, "revived", provider, p.id, [p.x, p.y], p.hp);
                    }
                } else {
                    p.army.rescue = 0;
                }
                continue;
            }
            p.army.rescue = 0;
            let received = p.received_buff_factor();
            let b = &mut p.army.buff;
            b.damage = 0.1 * w(34) * amp;
            b.rate = 0.1 * w(35) * amp;
            b.speed = 0.08 * w(36) * amp;
            b.haste = 0.15 * w(37) * amp;
            if let Some(u) = guard {
                b.armor = 8. * w(32) * amp;
                b.damage += escort;
                if w(33) > 0. {
                    p.army.guard = Some(u.id);
                }
            }
            b.damage *= received;
            b.rate *= received;
            b.speed *= received;
            b.haste *= received;
            b.armor *= received;
            if t % HZ == 0 && w(22) > 0. {
                let amount = (4. + 2. * w(23))
                    * amp
                    * count as f32
                    * if p.hp < 0.4 * p.max_hp as f32 {
                        1. + w(25)
                    } else {
                        1.
                    };
                let gain = combat::heal(&mut p.hp, p.max_hp as f32, amount);
                self.journal
                    .credit_heal(provider, provider, p.id, "player", "army_medicine", gain);
                if w(27) > 0. {
                    p.convert(Source::MedicalSurplus, amount - gain);
                }
            }
            if t % (3 * HZ) == 0 {
                p.replenish(Source::Module, 20. * w(31) * amp * p.shield());
            }
        }
        for (id, x, y) in repair {
            for u in self
                .field
                .units
                .iter_mut()
                .filter(|u| u.id != id && u.hp > 0. && u.dist(x, y) < 180.)
            {
                let amount = if u.turret {
                    u.max_hp * 0.02 * w(39) * (1. + if u.hp < 0.4 * u.max_hp { w(40) } else { 0. })
                } else {
                    (4. + 2. * w(23)) * w(24)
                };
                let gain = combat::heal(&mut u.hp, u.max_hp, amount * amp);
                self.journal
                    .credit_heal(provider, id, u.id, "unit", "army_repair", gain);
            }
            for o in self
                .objectives
                .iter_mut()
                .filter(|o| !o.critical && o.hp > 0. && (o.x - x).hypot(o.y - y) < 180.)
            {
                let amount = o.max_hp
                    * 0.02
                    * w(39)
                    * amp
                    * if o.hp < o.max_hp * 0.4 {
                        1. + w(40)
                    } else {
                        1.
                    };
                let gain = combat::heal(&mut o.hp, o.max_hp, amount);
                self.journal
                    .credit_heal(provider, id, o.id, "objective", "army_repair", gain);
            }
        }
    }
    pub(in crate::game) fn unit_deaths(&mut self) {
        for p in self.players.values_mut() {
            let hit = std::mem::take(&mut p.army.redirect);
            if hit > 0.
                && let Some(u) = self
                    .field
                    .units
                    .iter_mut()
                    .find(|u| Some(u.id) == p.army.guard)
            {
                u.hit(hit, self.tick, p.id, &mut self.journal);
            }
        }
        for u in self.field.units.iter().filter(|u| u.hp <= 0. && !u.turret) {
            let p = self.players.get_mut(&u.owner).unwrap();
            if u.agent.special == 1 {
                p.army.respawn = self.tick + 5 * HZ;
            }
            let refund = 2 * HZ * p.skill(9);
            if refund > 0
                && let Some(c) = p.charges.first_mut()
            {
                *c = c.saturating_sub(refund);
            }
        }
    }
    pub(in crate::game) fn plasma(&mut self) {
        let Some(p) = self.players.values().find(|p| p.class == Some(3)) else {
            return;
        };
        let t = self.tick;
        let mut dead = vec![];
        for e in &mut self.enemies {
            let Some(&n) = self.field.plasma.get(&e.id) else {
                continue;
            };
            e.condition.plasma_armor = 0.1 * n as f32 * p.skill(57) as f32;
            if t % (HZ / (1 + p.legend(8))) == 0 && e.hp > 0. {
                let dmg = 0.2
                    * n as f32
                    * (1. + 0.1 * (p.skill(51) * p.skill(53)) as f32)
                    * (1. + 0.2 * p.skill(54) as f32)
                    * (1. + p.skill(86) as f32)
                    * (1. + 0.3 * p.per_boss("orchestrator.boss.004"));
                e.armored_hit(
                    t,
                    p.id,
                    dmg,
                    0.,
                    (0.5 * p.skill(58) as f32, "plasma", p.id),
                    &mut self.journal,
                );
            }
            if e.hp <= 0. {
                dead.push((e.id, e.x, e.y, n));
            }
        }
        for (id, x, y, n) in dead {
            self.field.plasma.remove(&id);
            if p.skill(60) > 0
                && let Some(e) = self.enemies.iter().filter(|e| e.hp > 0.).min_by(|a, b| {
                    (a.x - x)
                        .hypot(a.y - y)
                        .total_cmp(&(b.x - x).hypot(b.y - y))
                })
            {
                let dest = self.field.plasma.entry(e.id).or_default();
                *dest = dest.saturating_add(n).min(plasma_cap(p));
            }
        }
    }
}
