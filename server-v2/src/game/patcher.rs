use super::squad::Unit;
use super::*;
use rand::Rng;
#[derive(Default, Serialize, Clone, Copy)]
pub(super) struct Tonic {
    pub until: u32,
    #[serde(skip_serializing_if = "no_effects")]
    pub expires: [u32; 9],
    #[serde(skip)]
    stacks: [u8; 9],
    pub regen: f32,
    pub moving: f32,
    pub armor: f32,
    pub damage: f32,
    pub speed: f32,
    pub rate: f32,
    pub haste: f32,
    pub reload: f32,
    #[serde(skip_serializing_if = "zero")]
    pub immunity: f32,
}
fn zero(v: &f32) -> bool {
    *v == 0.
}
fn no_effects(t: &[u32; 9]) -> bool {
    *t == [0; 9]
}

// A repeat refreshes the normal duration or adds half a second to the
// remaining time, whichever is longer. No carry-over after expiration.
fn deadline(now: u32, previous: u32, duration: u32, extend: bool) -> u32 {
    let extra = if extend && previous > now {
        (previous - now + HZ / 2).min(duration * 2)
    } else {
        0
    };
    now + duration.max(extra)
}

impl Tonic {
    // Keep this order in sync with the timer labels in sheet.js.
    fn entries(&mut self) -> impl Iterator<Item = (&mut f32, &mut u32, &mut u8)> {
        [
            &mut self.regen,
            &mut self.moving,
            &mut self.armor,
            &mut self.damage,
            &mut self.speed,
            &mut self.rate,
            &mut self.haste,
            &mut self.reload,
            &mut self.immunity,
        ]
        .into_iter()
        .zip(&mut self.expires)
        .zip(&mut self.stacks)
        .map(|((v, end), stack)| (v, end, stack))
    }
    fn update(&mut self, now: u32, mut f: Formula, amp: f32) {
        self.expire(now);
        for ((value, end, stack), (source, _, _)) in self.entries().zip(f.tonic.entries()) {
            if *source == 0. {
                continue;
            }
            *stack = if *end > now {
                (*stack + 1).min(f.stacks as u8)
            } else {
                0
            };
            *value = *source * amp * (1. + 0.1 * *stack as f32);
            *end = deadline(now, *end, f.duration, f.extend);
        }
        self.immunity = self.immunity.min(0.9);
        self.until = *self.expires.iter().max().unwrap();
    }
    pub(super) fn expire(&mut self, now: u32) {
        if self.until == 0 {
            return;
        }
        if self.until <= now {
            *self = Self::default();
            return;
        }
        for (value, end, stack) in self.entries() {
            if *end != 0 && *end <= now {
                *value = 0.;
                *end = 0;
                *stack = 0;
            }
        }
    }
    fn restore(&mut self, now: u32, then: u32, mut snapshot: Self) {
        self.expire(now);
        for ((value, end, stack), (old, expires, count)) in self.entries().zip(snapshot.entries()) {
            if *expires <= then || *end >= now + (*expires - then) {
                continue;
            }
            *value = *old;
            *end = now + (*expires - then);
            *stack = *count;
        }
        self.until = *self.expires.iter().max().unwrap();
    }
}
#[derive(Default)]
pub(super) struct Condition {
    until: u32,
    drug_boss: bool,
    slow: f32,
    viral: [f32; 3],
    virus_until: u32,
    pub mutations: u32,
    pub plasma_armor: f32,
    pub laser: f32,
    // Temperature lowers the target's armor, not just the laser's own
    // penetration. It is refreshed by the optics step while the target is hot.
    pub heat_armor: f32,
    pub sabotage: (u32, f32),
    pub penalty: f32,
    mutation_rate: f32,
    mutation_speed: f32,
    mutation_armor: f32,
    mutation_regen: f32,
    armor: f32,
    shield: f32,
    healing: f32,
    delay: f32,
    stacks: u32,
    start: u32,
    weak: f32,
    vulnerable: f32,
}
// Linear to a 50% reduction, then approach the per-role limit smoothly.
// A stronger dose remains valuable without freezing ordinary or boss AI.
fn drug_reduction(value: f32, boss: bool) -> f32 {
    let extra = (value - 0.5).max(0.);
    let tail = if boss { 0.1 } else { 0.3 };
    value.min(0.5) + tail * extra / (tail + extra)
}
impl Condition {
    pub fn interval(&self, t: u32, base: u32) -> u32 {
        (base as f32
            / (1.
                - if t < self.sabotage.0 {
                    self.sabotage.1
                } else {
                    0.
                })
            / (1. - self.mutation_rate).max(0.25)
            / if t < self.until {
                1. - drug_reduction(self.delay, self.drug_boss)
            } else {
                1.
            }) as u32
    }
    pub fn mutation_regeneration(&self) -> f32 {
        (1. - self.mutation_regen).max(0.)
    }
    pub fn mutation_damage(&self) -> f32 {
        (1. - self.penalty).max(0.2)
    }
    pub fn mutation_losses(&self) -> [f32; 5] {
        [
            self.penalty,
            self.mutation_rate,
            self.mutation_speed,
            self.mutation_armor,
            self.mutation_regen,
        ]
    }
    fn inherit(&mut self, n: u32, losses: [f32; 5]) {
        self.mutations += n;
        for (i, loss) in losses.into_iter().enumerate() {
            self.degrade(i, loss);
        }
    }
    fn degrade(&mut self, i: usize, loss: f32) {
        let (value, limit) = match i {
            0 => (&mut self.penalty, 0.8),
            1 => (&mut self.mutation_rate, 0.75),
            2 => (&mut self.mutation_speed, 0.75),
            3 => (&mut self.mutation_armor, 1.),
            _ => (&mut self.mutation_regen, 1.),
        };
        *value = (1. - (1. - *value) * (1. - loss.clamp(0., 1.))).min(limit);
    }
    pub fn healing(&self, t: u32) -> f32 {
        self.mutation_regeneration()
            * if t < self.until {
                (1. - self.healing).max(0.)
            } else {
                1.
            }
    }
    pub fn armor(&self, t: u32) -> f32 {
        (1. - self.mutation_armor).max(0.)
            * if t < self.until {
                (1. - self.armor).max(0.)
            } else {
                1.
            }
    }
    pub fn shield(&self, t: u32) -> f32 {
        if t < self.until { 1. + self.shield } else { 1. }
    }
    fn virus(&self, t: u32, k: usize) -> f32 {
        if t < self.virus_until {
            self.viral[k]
        } else {
            0.
        }
    }
    pub fn output(&self, t: u32) -> f32 {
        (1. - if t < self.sabotage.0 {
            self.sabotage.1
        } else {
            0.
        }) * (1. - self.virus(t, 0))
            * if t < self.until {
                1. - drug_reduction(self.weak, self.drug_boss)
            } else {
                1.
            }
    }
    pub fn mobility(&self, t: u32) -> f32 {
        (1. - self.virus(t, 1))
            * (1. - self.mutation_speed).max(0.25)
            * if t < self.until {
                1. - drug_reduction(self.slow, self.drug_boss)
            } else {
                1.
            }
    }
    pub fn incoming(&self, t: u32) -> f32 {
        (1. + self.virus(t, 2))
            * if t < self.until {
                1. + self.vulnerable
            } else {
                1.
            }
    }
}
#[derive(Default, Clone, Copy)]
struct Formula {
    tonic: Tonic,
    strength: f32,
    extra: u32,
    dual: bool,
    twin: bool,
    missing: bool,
    stacks: u32,
    extend: bool,
    purge: f32,
    fracture: f32,
    heal: f32,
    barrier: f32,
    serum: f32,
    duration: u32,
    cleanse: bool,
    excess: bool,
    critical: bool,
    legendary: bool,
}
impl Formula {
    fn mix(owner: &Player, dose: f32) -> Self {
        let w = |k| owner.skill(k) as f32;
        let positive = owner.bonus("patcher.positive");
        let base = dose * (1. + 2. * w(100));
        let pos = base * potency(owner, positive);
        let rx = 1. + 2. * owner.legend(7) as f32;
        let stim = base * potency(owner, positive + 0.5 * w(22));
        let mut result = Self {
            strength: (1. + 0.25 * w(77))
                * (1. + w(83))
                * (1. - 0.5 * w(108))
                * (1. + 2. * w(109))
                * (1. + owner.legend(15) as f32),
            extra: 20 * owner.skill(80),
            dual: w(85) > 0.,
            twin: owner.legend(15) > 0,
            missing: w(16) > 0.,
            stacks: (2 * owner.skill(51)).max(10 * owner.legend(9)),
            extend: w(52) > 0.,
            purge: 0.05 * w(38) * rx,
            fracture: 10. * w(39) * rx,
            tonic: Tonic {
                moving: 0.5 * w(37) * rx,
                immunity: 0.3 * w(13),
                regen: 2. * (1. + w(35) * rx) * pos * owner.level("patcher.wave.009") as f32,
                armor: 6. * pos * owner.level("patcher.wave.010") as f32,
                damage: 0.1 * stim * owner.level("patcher.wave.017") as f32,
                rate: 0.1 * stim * owner.level("patcher.wave.018") as f32,
                speed: 0.1 * stim * owner.level("patcher.wave.019") as f32,
                haste: 0.15 * stim * owner.level("patcher.wave.020") as f32,
                reload: 0.15 * stim * owner.level("patcher.wave.021") as f32,
                ..Default::default()
            },
            heal: 4.
                * dose
                * (1. - 0.5 * w(96))
                * (1. + w(97))
                * (1. - 0.5 * w(101))
                * (1. + owner.bonus("patcher.healing")),
            serum: 10. * pos * w(36) * rx,
            barrier: 15. * pos * owner.level("patcher.wave.011") as f32,
            duration: 0,
            cleanse: owner.level("patcher.wave.012") > 0,
            excess: owner.level("patcher.wave.015") > 0,
            critical: owner.level("patcher.wave.014") > 0,
            legendary: owner.level("patcher.boss.004") > 0,
        };
        let t = &result.tonic;
        if t.regen
            + t.armor
            + t.damage
            + t.rate
            + t.speed
            + t.haste
            + t.reload
            + t.moving
            + t.immunity
            > 0.
        {
            result.duration =
                (6. * HZ as f32
                    * (1. - 0.5 * w(100))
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
    #[serde(skip)]
    direct: f32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hostile: bool,
    #[serde(skip)]
    share: bool,
    dose: f32,
    experimental: bool,
    // A delayed hit may extend only the magazine which launched it.
    #[serde(skip)]
    experiment_serial: u32,
    #[serde(skip)]
    healed: Vec<u32>,
}
/// A finite-lived ally has local preparations, never player mutations or
/// revival. Two recipients of the same Patcher do not share their clocks.
#[derive(Default)]
pub(super) struct UnitClinic {
    pub tonic: Tonic,
    pub moving: bool,
    rescue: u32,
    purge_ready: u32,
    fracture: f32,
    reaction: f32,
    reaction_until: u32,
}
impl UnitClinic {
    pub(super) fn armor(&self, now: u32) -> f32 {
        self.tonic.armor
            + if self.reaction_until > now {
                self.reaction
            } else {
                0.
            }
    }
    pub(super) fn shield_broken(&mut self, now: u32) {
        if self.tonic.armor > 0. && self.fracture > 0. {
            self.reaction = self.fracture;
            self.reaction_until = now + 3 * HZ;
        }
    }
}
/// Positive treatments belong to the live controlled recipient, not the
/// controller. The temporary reserve never changes its natural shield.
#[derive(Default)]
pub(super) struct ControlledClinic {
    pub clinic: UnitClinic,
    pub aura: context::Support,
    pub barriers: Barriers,
}
fn treat_controlled(e: &mut Enemy, now: u32, owner: u32, mut f: Formula, log: &mut Journal) {
    if e.hp <= 0. || !infection::controlled(e, now) {
        return;
    }
    let ratio = e.hp / e.max_hp;
    let state = e.signal.support.get_or_insert_with(Default::default);
    let mut purge = 0.;
    if f.cleanse
        && (e.status.slow_until > now || e.status.stun > now || e.status.disorient_until > now)
    {
        e.status.slow_until = 0;
        e.status.stun = 0;
        e.status.disorient_until = 0;
        if f.purge > 0. && state.clinic.purge_ready <= now {
            state.clinic.purge_ready = now + 2 * HZ;
            purge = f.purge * (e.max_hp - e.hp).max(0.);
        }
    }
    let rescue = if f.missing && now >= state.clinic.rescue && ratio < 1. {
        state.clinic.rescue = now + 5 * HZ;
        0.2 * (e.max_hp - e.hp)
    } else {
        0.
    };
    state
        .barriers
        .refresh(&mut e.protection.ally_shield, Source::Injection, f.barrier);
    state
        .barriers
        .refresh(&mut e.protection.ally_shield, Source::Serum, f.serum);
    if f.fracture > 0. {
        state.clinic.fracture = f.fracture;
    }
    f.tonic.reload = 0.;
    f.tonic.haste = 0.;
    if f.duration > 0 {
        state.clinic.tonic.update(now, f, 1.);
    }
    let amount = (purge + rescue + f.heal * if f.critical && ratio < 0.4 { 2. } else { 1. })
        * if f.legendary { 3. - 2. * ratio } else { 1. };
    let gain = combat::heal(&mut e.hp, e.max_hp, amount);
    if f.excess {
        state.barriers.bank(
            &mut e.protection.ally_shield,
            Source::HealthReserve,
            amount - gain,
            0.5 * e.max_hp,
        );
    }
    if gain > 0. {
        log.record(now, "heal", owner, e.id, [e.x, e.y], gain);
        log.credit_heal(owner, owner, e.id, "controlled", "injection", gain);
    }
}

fn treat_drone(u: &mut network::DroneSupport, now: u32, mut f: Formula) {
    // An immortal drone has no health, defensive reserve, own ability
    // cooldown, or permanent mutation. Only attack modifiers are compatible.
    f.tonic = Tonic {
        damage: f.tonic.damage,
        rate: f.tonic.rate,
        ..Default::default()
    };
    if f.duration > 0 {
        u.tonic.update(now, f, 1.);
    }
}

fn treat_unit(u: &mut Unit, now: u32, owner: u32, mut f: Formula, log: &mut Journal) {
    if u.hp <= 0. {
        return;
    }
    let ratio = u.hp / u.max_hp;
    let mut purge = 0.;
    if f.cleanse && (u.dough_until > now || u.stomp_until > now) {
        u.dough_until = 0;
        u.stomp_until = 0;
        if f.purge > 0. && u.clinic.purge_ready <= now {
            purge = f.purge * (u.max_hp - u.hp).max(0.);
            u.clinic.purge_ready = now + 2 * HZ;
        }
    }
    let bonus = if f.missing && now >= u.clinic.rescue && ratio < 1. {
        u.clinic.rescue = now + 5 * HZ;
        0.2 * (u.max_hp - u.hp)
    } else {
        0.
    };
    u.barriers
        .refresh(&mut u.shield, Source::Injection, f.barrier);
    u.barriers.refresh(&mut u.shield, Source::Serum, f.serum);
    if f.fracture > 0. {
        u.clinic.fracture = f.fracture;
    }
    if u.turret {
        f.tonic.speed = 0.;
        f.tonic.moving = 0.;
    }
    // Buildings/agents have no personal reload, Shift or secondary clock.
    f.tonic.reload = 0.;
    f.tonic.haste = 0.;
    if f.duration > 0 {
        u.clinic.tonic.update(now, f, 1.);
    }
    let amount = (purge + bonus + f.heal * if f.critical && ratio < 0.4 { 2. } else { 1. })
        * if f.legendary { 3. - 2. * ratio } else { 1. };
    let gain = combat::heal(&mut u.hp, u.max_hp, amount);
    if f.excess {
        u.barriers.bank(
            &mut u.shield,
            Source::HealthReserve,
            amount - gain,
            0.5 * u.max_hp,
        );
    }
    if gain > 0. {
        log.record(now, "heal", owner, u.id, [u.x, u.y], gain);
        log.credit_heal(owner, owner, u.id, "unit", "injection", gain);
    }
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
    let purge = p.medicate(now, formula);
    let ratio = p.hp / p.max_hp as f32;
    let bonus = if formula.missing && now >= p.clinic.rescue && ratio < 1. {
        p.clinic.rescue = now + 5 * HZ;
        0.2 * (p.max_hp as f32 - p.hp)
    } else {
        0.
    };
    let amount = (purge
        + bonus
        + formula.heal
            * p.healing()
            * if formula.critical && ratio < 0.4 {
                2.
            } else {
                1.
            })
        * if formula.legendary {
            3. - 2. * ratio
        } else {
            1.
        };
    let gain = combat::heal(&mut p.hp, p.max_hp as f32, amount);
    if formula.excess {
        p.convert(Source::HealthReserve, amount - gain);
    }
    if gain > 0. {
        log.record(now, "heal", owner, p.id, [p.x, p.y], gain);
        log.credit_heal(owner, owner, p.id, "player", "injection", gain);
    }
    if experimental {
        mutate(p, formula, rng);
        log.record(now, "mutation", owner, p.id, [p.x, p.y], 1.);
    }
}
impl Game {
    pub(super) fn unit_clinic_step(&mut self) {
        let now = self.tick;
        let provider = self
            .players
            .values()
            .find(|p| p.class == Some(7))
            .map(|p| p.id);
        for e in &mut self.enemies {
            if !infection::controlled(e, now) {
                if e.signal.support.take().is_some() {
                    e.protection.ally_shield = 0.;
                }
                continue;
            }
            if let Some(state) = &mut e.signal.support {
                state.clinic.tonic.expire(now);
                if now % HZ == 0 && e.hp > 0. {
                    let gain = combat::heal(&mut e.hp, e.max_hp, state.clinic.tonic.regen);
                    if let Some(owner) = provider {
                        self.journal.credit_heal(
                            owner,
                            owner,
                            e.id,
                            "controlled",
                            "tonic_regen",
                            gain,
                        );
                    }
                }
            }
        }
        for u in &mut self.field.units {
            u.clinic.tonic.expire(now);
            if now % HZ == 0 && u.hp > 0. && u.clinic.tonic.regen > 0. {
                let rate = u.clinic.tonic.regen
                    * if !u.turret && u.clinic.moving {
                        1. + u.clinic.tonic.moving
                    } else {
                        1.
                    };
                let gain = combat::heal(&mut u.hp, u.max_hp, rate);
                if let Some(owner) = provider {
                    self.journal
                        .credit_heal(owner, owner, u.id, "unit", "tonic_regen", gain);
                }
            }
        }
    }

    pub(super) fn transfer_mutations(&mut self) {
        let Some(p) = self.players.values().find(|p| p.class == Some(7)) else {
            return;
        };
        let inherit = p.legend(13) > 0;
        let mut dead = vec![];
        for e in &mut self.enemies {
            let c = &mut e.condition;
            if c.mutations == 0 {
                continue;
            }
            if e.hp > 0. {
                self.field.weakened.insert(e.id, c.mutation_damage());
            } else if inherit {
                dead.push((e.x, e.y, c.mutations, c.mutation_losses()));
                // Consume before selecting the next carrier; a dead record may
                // still be present during another same-tick combat pass.
                c.mutations = 0;
                c.penalty = 0.;
                c.mutation_rate = 0.;
                c.mutation_speed = 0.;
                c.mutation_armor = 0.;
                c.mutation_regen = 0.;
            }
        }
        for (x, y, n, losses) in dead {
            let rank = |e: &Enemy| {
                let d = (e.x - x).hypot(e.y - y);
                if e.boss { d - 251. } else { d }
            };
            if let Some(e) = self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0. && (e.x - x).hypot(e.y - y) <= 250.)
                .min_by(|a, b| rank(a).total_cmp(&rank(b)))
            {
                e.condition.inherit(n, losses);
                self.field
                    .weakened
                    .insert(e.id, e.condition.mutation_damage());
            }
        }
    }

    pub(super) fn patcher(&mut self) {
        let now = self.tick;
        if let Some(p) = self.players.values_mut().find(|p| p.class == Some(7)) {
            if p.hp <= 0. {
                p.clinic.alt_held = false;
                p.clinic.alt_ammo = 0;
                p.secondary = false;
                p.control.history.clear();
                p.clinic.snapshots.clear();
                p.kit.anchor = None;
            } else {
                let depth = (4 + p.skill(89)) * HZ;
                p.control.history.push_back((now, p.x, p.y, p.hp));
                p.clinic.snapshots.push_back((now, p.ammo, p.stats.tonic));
                while p.control.history.front().is_some_and(|s| s.0 + depth < now) {
                    p.control.history.pop_front();
                }
                while p
                    .clinic
                    .snapshots
                    .front()
                    .is_some_and(|s| s.0 + depth < now)
                {
                    p.clinic.snapshots.pop_front();
                }
                p.kit.anchor = p
                    .control
                    .history
                    .front()
                    .filter(|s| s.0 + depth == now && self.map.free(s.1, s.2, R))
                    .map(|s| (s.1, s.2));
                let before = p.hp;
                if std::mem::take(&mut p.shift) && p.rewind(now) {
                    self.journal
                        .record(now, "rewind", p.id, p.id, [p.x, p.y], p.hp - before);
                }
                // RMB is a separate, held fire mode. The rising edge is also
                // latched so a short click between simulation ticks is not lost.
                let experimental = p.clinic.alt_held || std::mem::take(&mut p.secondary);
                p.secondary = false;
                // The activation clock belongs to duration-based talents,
                // not to stored rounds. Releasing RMB or waiting out that
                // clock must never throw away the independent magazine.
                if experimental
                    && now >= p.stats.suppressed_until
                    && p.clinic.alt_ammo == 0
                    && p.clinic_ability(now, false, true)
                {
                    p.activate(now);
                }
                if let Some(pos) = p.clinic.exit.take() {
                    let mut cloud = Cloud::new(p, pos, now, false, 0);
                    // The rewind remnant carries all learned preparations,
                    // unlike an ordinary aerosol without Medical Mist.
                    cloud.medical = true;
                    self.field.clouds.push(cloud);
                }
                if p.skill(47) > 0 {
                    let [x, y] = *p.clinic.trail.get_or_insert([p.x, p.y]);
                    if (x - p.x).hypot(y - p.y) >= 75. {
                        self.field.clouds.push(Cloud::new(p, [x, y], now, false, 0));
                        p.clinic.trail = Some([p.x, p.y]);
                    }
                }
                if p.reload > 0 {
                    p.reload -= 1;
                    if p.reload == 0 {
                        p.ammo = p.magazine();
                    }
                }
                // RMB takes precedence even while empty or on cooldown;
                // neither trigger spends ammo or advances the other's cadence.
                let rate = 5.
                    * (p.rate() + 0.6 * p.skill(98) as f32 + 0.5 * p.skill(103) as f32)
                    * (1. - 0.3 * p.skill(99) as f32);
                while if experimental {
                    now >= p.stats.suppressed_until
                        && p.clinic.alt_ammo > 0
                        && super::specialists::cadence_due(&mut p.clinic.alt_cadence, now, rate, HZ)
                } else {
                    (p.fire || p.control.press) && p.reload == 0 && p.ammo > 0 && p.due(now, rate)
                } {
                    let count = 1
                        + if experimental { p.skill(79) } else { 0 }
                        + p.level("patcher.wave.001")
                        + 2 * p.level("patcher.wave.002")
                        + 4 * p.level("patcher.wave.003");
                    let ammo = if experimental {
                        p.clinic.alt_ammo
                    } else {
                        p.ammo
                    };
                    for i in 0..count.min(ammo) {
                        if self.rng.random_range(0..100) >= 10 * p.level("patcher.wave.006") {
                            if experimental {
                                p.clinic.alt_ammo -= 1;
                            } else {
                                p.ammo -= 1;
                            }
                        }
                        if !experimental && p.ammo == 0 {
                            if self.rng.random_range(0..100) < 10 * p.level("patcher.wave.007") {
                                p.ammo = p.magazine()
                            } else {
                                p.start_patcher_reload(now);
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
                            experimental,
                            experiment_serial: p.clinic.experiment_serial,
                            healed: vec![],
                            pierced: vec![],
                            formula: Formula::mix(p, dose * (1. + 0.2 * p.skill(48) as f32)),
                            direct: p.needle_damage(),
                            hostile: p.skill(103) > 0 && !experimental,
                            share: p.legend(2) > 0,
                            fifth: p.control.syringes % 5 == 0,
                        });
                    }
                }
            }
        }
        let Some(id) = self
            .players
            .values()
            .find(|p| p.class == Some(7))
            .map(|p| p.id)
        else {
            return;
        };
        let src = self.players.get_mut(&id).unwrap();
        if std::mem::take(&mut src.clinic.activated) {
            let f = Formula::mix(src, 1.);
            let group = src.skill(87);
            for _ in 0..3 * src.skill(86) {
                mutate(src, f, &mut self.rng);
            }
            if group > 0 {
                for p in self.players.values_mut().filter(|p| p.hp > 0.) {
                    mutate(p, f, &mut self.rng);
                }
            }
        }
        let mut seeds = vec![];
        let mut shares = vec![];
        let mut ally_sprays = vec![];
        self.field.needles.retain_mut(|s| {
            let spray_allies = self.players[&s.owner].skill(40) > 0;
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
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.hp > 0. && !s.pierced.contains(&e.id) && !infection::controlled(e, now)
                })
                .filter_map(|(i, e)| contact(start, end, [e.x, e.y], e.r + 3.).map(|t| (t, i)))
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
                    if s.hostile {
                        let amount = p.hit(now, s.direct);
                        if amount > 0. {
                            self.journal.record(
                                now,
                                "player_hit",
                                s.owner,
                                p.id,
                                [p.x, p.y],
                                amount,
                            );
                            if p.hp <= 0. {
                                self.journal
                                    .record(now, "down", s.owner, p.id, [p.x, p.y], 0.);
                            }
                        }
                        continue;
                    }
                    if s.share {
                        shares.push((p.id, p.x, p.y, s.formula));
                    }
                    if spray_allies {
                        ally_sprays.push((s.owner, [p.x, p.y], p.id, s.dose));
                    }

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
            for u in self.field.units.iter_mut().filter(|u| u.hp > 0.) {
                if !s.healed.contains(&u.id)
                    && contact(start, end, [u.x, u.y], 19.).is_some_and(|t| t <= stop)
                {
                    s.healed.push(u.id);
                    if s.hostile {
                        u.hit(s.direct, now, s.owner, &mut self.journal);
                        continue;
                    }
                    if s.share {
                        shares.push((u.id, u.x, u.y, s.formula));
                    }
                    if spray_allies {
                        ally_sprays.push((s.owner, [u.x, u.y], u.id, s.dose));
                    }
                    treat_unit(u, now, s.owner, s.formula, &mut self.journal);
                }
            }
            for e in self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0. && infection::controlled(e, now))
            {
                if !s.healed.contains(&e.id)
                    && contact(start, end, [e.x, e.y], e.r + 3.).is_some_and(|t| t <= stop)
                {
                    s.healed.push(e.id);
                    if s.hostile {
                        e.armored_hit_shared(
                            now,
                            s.owner,
                            s.direct,
                            0.,
                            (0., "needle", s.owner),
                            0.,
                            &mut self.journal,
                        );
                        continue;
                    }
                    if s.share {
                        shares.push((e.id, e.x, e.y, s.formula));
                    }
                    if spray_allies {
                        ally_sprays.push((s.owner, [e.x, e.y], e.id, s.dose));
                    }
                    treat_controlled(e, now, s.owner, s.formula, &mut self.journal);
                }
            }
            if !s.hostile
                && !self.field.drones.is_empty()
                && let Some(auto) = self.players.values_mut().find(|p| p.class == Some(1))
            {
                for (slot, (drone, state)) in self
                    .field
                    .drones
                    .iter()
                    .zip(&mut auto.computer.drone_support)
                    .enumerate()
                {
                    let tag = arsenal::drone_tag(slot);
                    if !s.healed.contains(&tag)
                        && contact(start, end, [drone.x, drone.y], 19.).is_some_and(|t| t <= stop)
                    {
                        s.healed.push(tag);
                        if s.share {
                            shares.push((tag, drone.x, drone.y, s.formula));
                        }
                        if spray_allies {
                            ally_sprays.push((s.owner, [drone.x, drone.y], tag, s.dose));
                        }
                        treat_drone(state, now, s.formula);
                    }
                }
            }
            if let Some((_, i)) = hit {
                let e = &mut self.enemies[i];
                let src = &self.players[&s.owner];
                let reaction = e.drug(src, now, s.dose * (1. + 0.2 * src.skill(48) as f32));
                if !e.boss
                    && src.skill(28) > 0
                    && self.rng.random_range(0..100) < 10 * src.skill(28)
                {
                    e.status.stun = now + HZ;
                }
                e.impact(now, s.owner, s.direct * reaction, &mut self.journal);
                if src.skill(40) > 0 {
                    self.field
                        .clouds
                        .push(Cloud::new(src, [e.x, e.y], now, true, e.id).with_dose(s.dose));
                }
                if src.skill(43) > 0 {
                    self.field
                        .clouds
                        .push(Cloud::new(src, [e.x, e.y], now, false, 0).with_dose(s.dose));
                }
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
                        let count = infection::Outbreak::count(src, &mut self.rng);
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
                let mut negative_events = 0;
                if s.experimental && e.hp > 0. {
                    let before = e.condition.mutations;
                    e.mutate_enemy(src, now, &mut self.rng);
                    negative_events = e.condition.mutations - before;
                    self.field
                        .weakened
                        .insert(e.id, e.condition.mutation_damage());
                    self.journal
                        .record(now, "weakened", s.owner, e.id, [e.x, e.y], 1.);
                }
                if let Some(owner) = self.players.get_mut(&s.owner)
                    && owner.hp > 0.
                {
                    owner.mutation_returns(now, negative_events, &mut self.rng, &mut self.journal);
                    if first
                        && s.experimental
                        && s.experiment_serial == owner.clinic.experiment_serial
                        && owner.level("patcher.boss.008") > 0
                    {
                        // An extra tenth-second restores its equivalent in
                        // rounds: half a round at 30 rounds per six seconds.
                        // Preserve the actual timed bonus while it is active.
                        if owner.kit.active > now {
                            let time = HZ + owner.clinic.extension_remainder;
                            owner.kit.active += time / 10;
                            owner.clinic.extension_remainder = time % 10;
                        }
                        let credit = owner
                            .clinic
                            .extension_ammo_remainder
                            .saturating_add(owner.clinic.experiment_base_mag);
                        owner.clinic.extension_ammo_remainder = credit % 60;
                        owner.clinic.alt_ammo = owner
                            .clinic
                            .alt_ammo
                            .saturating_add(credit / 60)
                            .min(owner.clinic.alt_capacity);
                    }
                    if first {
                        owner.kit.hits += 1;
                    }
                    if first && owner.kit.hits == 5 {
                        owner.kit.hits = 0;
                        treat(
                            owner,
                            now,
                            s.owner,
                            s.experimental,
                            Formula::mix(
                                owner,
                                owner.dosage(self.rng.random_range(0..100)) as f32
                                    * (1. + 0.3 * owner.legend(2) as f32),
                            ),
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
            let keep = length >= d && s.remaining > 0.;
            if !keep && self.players[&s.owner].skill(43) > 0 {
                self.field.clouds.push(
                    Cloud::new(&self.players[&s.owner], end, now, false, 0).with_dose(s.dose),
                );
            }
            keep
        });
        for (owner, pos, target, dose) in ally_sprays {
            self.field
                .clouds
                .push(Cloud::new(&self.players[&owner], pos, now, true, target).with_dose(dose));
        }
        for (target, x, y, f) in shares {
            for p in self
                .players
                .values_mut()
                .filter(|p| p.id != target && p.hp > 0. && (p.x - x).hypot(p.y - y) <= 180.)
            {
                treat(p, now, id, false, f, &mut self.rng, &mut self.journal);
            }
            for u in self
                .field
                .units
                .iter_mut()
                .filter(|u| u.id != target && u.hp > 0. && (u.x - x).hypot(u.y - y) <= 180.)
            {
                treat_unit(u, now, id, f, &mut self.journal);
            }
            for e in self.enemies.iter_mut().filter(|e| {
                e.id != target
                    && e.hp > 0.
                    && infection::controlled(e, now)
                    && (e.x - x).hypot(e.y - y) <= 180.
            }) {
                treat_controlled(e, now, id, f, &mut self.journal);
            }
            if !self.field.drones.is_empty()
                && let Some(auto) = self.players.values_mut().find(|p| p.class == Some(1))
            {
                for (slot, (drone, state)) in self
                    .field
                    .drones
                    .iter()
                    .zip(&mut auto.computer.drone_support)
                    .enumerate()
                {
                    if arsenal::drone_tag(slot) != target
                        && (drone.x - x).hypot(drone.y - y) <= 180.
                    {
                        treat_drone(state, now, f);
                    }
                }
            }
        }
        self.field.clouds.retain_mut(|c| {
            if now >= c.until {
                return false;
            }
            if now < c.next {
                return true;
            }
            c.next = now + HZ / 2;
            let src = &self.players[&id];
            let [x, y] = c.pos;
            for e in self.enemies.iter_mut().filter(|e| {
                e.hp > 0.
                    && !infection::controlled(e, now)
                    && e.id != c.skip
                    && (e.x - x).hypot(e.y - y) <= c.radius + e.r
            }) {
                e.drug(src, now, c.dose);
                if !c.spray && src.skill(56) > 0 && !c.seen.contains(&e.id) {
                    c.seen.push(e.id);
                    for _ in 0..infection::Outbreak::count(src, &mut self.rng) {
                        seeds.push(infection::Outbreak::launch(
                            src,
                            now,
                            e,
                            &mut self.journal,
                            c.dose,
                        ));
                    }
                }
            }
            if c.spray || c.medical || src.skill(46) > 0 {
                let f = Formula::mix(src, c.dose);
                for p in self.players.values_mut().filter(|p| {
                    p.hp > 0. && p.id != c.skip && (p.x - x).hypot(p.y - y) <= c.radius + R
                }) {
                    treat(p, now, id, false, f, &mut self.rng, &mut self.journal);
                }
                for u in self.field.units.iter_mut().filter(|u| {
                    u.hp > 0. && u.id != c.skip && (u.x - x).hypot(u.y - y) <= c.radius + 16.
                }) {
                    treat_unit(u, now, id, f, &mut self.journal);
                }
                for e in self.enemies.iter_mut().filter(|e| {
                    e.hp > 0.
                        && e.id != c.skip
                        && infection::controlled(e, now)
                        && (e.x - x).hypot(e.y - y) <= c.radius + e.r
                }) {
                    treat_controlled(e, now, id, f, &mut self.journal);
                }
                if !self.field.drones.is_empty()
                    && let Some(auto) = self.players.values_mut().find(|p| p.class == Some(1))
                {
                    for (slot, (drone, state)) in self
                        .field
                        .drones
                        .iter()
                        .zip(&mut auto.computer.drone_support)
                        .enumerate()
                    {
                        if arsenal::drone_tag(slot) != c.skip
                            && (drone.x - x).hypot(drone.y - y) <= c.radius + 16.
                        {
                            treat_drone(state, now, f);
                        }
                    }
                }
            }
            !c.spray
        });
        self.field.outbreaks.extend(seeds);
    }
}

#[derive(Default)]
pub(super) struct Clinic {
    snapshots: std::collections::VecDeque<(u32, u32, Tonic)>,
    purge_ready: u32,
    rescue: u32,
    fracture: f32,
    pub reaction: f32,
    reaction_until: u32,
    pub(super) spare: u32,
    pub(super) alt_held: bool,
    alt_ammo: u32,
    alt_cadence: f64,
    alt_capacity: u32,
    experiment_serial: u32,
    experiment_base_mag: u32,
    extension_ammo_remainder: u32,
    alts: Vec<u32>,
    shifts: Vec<u32>,
    trail: Option<[f32; 2]>,
    exit: Option<[f32; 2]>,
    activated: bool,
    extension_remainder: u32,
}
impl Clinic {
    pub(super) fn pending_charge_deadlines(&self, shift: bool) -> &[u32] {
        if shift { &self.shifts } else { &self.alts }
    }
    pub(super) fn charge_hud(&self, now: u32, extra: u32, shift: bool) -> Option<([u32; 2], u32)> {
        if extra == 0 {
            return None;
        }
        let deadlines = if shift { &self.shifts } else { &self.alts };
        let cap = extra + 1;
        let pending = deadlines.iter().filter(|&&t| t > now).count() as u32;
        let stock = cap.saturating_sub(pending);
        let due = deadlines.iter().copied().find(|&t| t > now).unwrap_or(0);
        Some(([stock, cap], due))
    }
}
#[derive(Serialize)]
pub(super) struct Cloud {
    pos: [f32; 2],
    radius: f32,
    until: u32,
    #[serde(skip)]
    next: u32,
    #[serde(skip)]
    dose: f32,
    #[serde(skip)]
    seen: Vec<u32>,
    #[serde(skip)]
    spray: bool,
    #[serde(skip)]
    medical: bool,
    #[serde(skip)]
    skip: u32,
}
impl Cloud {
    fn new(src: &Player, pos: [f32; 2], now: u32, spray: bool, skip: u32) -> Self {
        let w = |k| src.skill(k) as f32;
        Self {
            pos,
            radius: if spray {
                120. * (1. + 0.25 * w(41)).sqrt()
            } else {
                80.
            },
            until: now + if spray { 1 } else { (3 + src.skill(44)) * HZ },
            next: now,
            dose: if spray {
                0.5 * (1. + 0.25 * w(42))
            } else {
                0.6 * (1. + 0.2 * w(45))
            },
            seen: vec![],
            spray,
            medical: false,
            skip,
        }
    }
    fn with_dose(mut self, dose: f32) -> Self {
        self.dose *= dose;
        self
    }
}
pub(super) fn potency(p: &Player, extra: f32) -> f32 {
    let types = [
        9, 10, 11, 12, 17, 18, 19, 20, 21, 24, 25, 26, 27, 28, 29, 30, 31,
    ]
    .iter()
    .filter(|&&k| p.skill(k) > 0)
    .count()
        + usize::from(
            p.skill(53) + p.skill(54) + p.skill(55) + p.skill(56) + p.legend(11) + p.legend(12) > 0,
        );
    (1. + 0.1 * p.legend(1) as f32 * types.saturating_sub(1) as f32 + p.skill(99) as f32 + extra)
        * (1. - 0.25 * p.skill(98) as f32)
}
fn mutate(p: &mut Player, f: Formula, rng: &mut StdRng) {
    fn apply(p: &mut Player, kind: u32, strength: f32) {
        match kind {
            0 => {
                p.kit.mutation_hp += 0.002 * strength;
                p.refresh_max_hp();
            }
            1 => p.kit.mutation_damage += 0.002 * strength,
            2 => p.kit.mutation_rate += 0.002 * strength,
            3 => p.kit.armor += 0.002 * strength,
            4 => p.kit.regen += 0.002 * strength,
            5 => p.kit.mutation_haste += 0.002 * strength,
            _ => p.kit.speed += 0.001 * strength,
        }
        p.kit.mutations += 1;
    }
    let first = rng.random_range(0..7);
    let additional = rng.random_range(0..100) < f.extra;
    let mut picks = vec![first];
    if f.dual {
        let other = rng.random_range(0..6);
        picks.push(other + u32::from(other >= first));
    }
    if additional {
        picks.push(rng.random_range(0..7));
    }
    for kind in picks {
        apply(p, kind, f.strength);
        if f.twin {
            apply(p, rng.random_range(0..7), f.strength);
        }
    }
}

impl Player {
    pub(super) fn start_patcher_reload(&mut self, now: u32) {
        let delay = self.reload_ticks();
        if self.skill(8) == 0 {
            self.reload = delay;
            return;
        }
        let other = self.clinic.spare;
        let completion = now + delay;
        if other <= now {
            self.ammo = self.magazine();
            self.clinic.spare = completion;
        } else {
            // The currently loaded magazine and its spare keep independent
            // deadlines. Use the first one ready, not the last one emptied.
            self.reload = other.min(completion) - now;
            self.clinic.spare = other.max(completion);
            self.ammo = 0;
        }
    }

    pub(super) fn expire_drugs(&mut self, now: u32) {
        self.stats.tonic.expire(now);
        if self.stats.marked_until <= now {
            self.stats.marked_until = 0;
        }
        if self.stats.vulnerable_until <= now {
            self.stats.vulnerable_until = 0;
            self.stats.vulnerability = 0.;
        }
        if self.clinic.reaction_until <= now {
            self.clinic.reaction = 0.;
        }
    }
    pub(super) fn slow_duration(&self, now: u32, base: u32) -> u32 {
        if now >= self.stats.tonic.expires[8] {
            return base;
        }
        (base as f32 * (1. - self.stats.tonic.immunity).max(0.1)).round() as u32
    }
    pub(super) fn shield_broken(&mut self, now: u32) {
        if self.stats.tonic.armor > 0. && self.clinic.fracture > 0. {
            self.clinic.reaction_until = now + 3 * HZ;
            self.clinic.reaction = self.clinic.fracture * self.received_buff_factor();
        }
    }
    fn medicate(&mut self, now: u32, f: Formula) -> f32 {
        let mut purge = 0.;
        if f.cleanse
            && (self.stats.slow_until > now
                || self.stats.dough_until > now
                || self.stats.suppressed_until > now
                || self.stats.rooted_until > now
                || self.stats.marked_until > now
                || self.stats.vulnerable_until > now)
        {
            self.stats.slow_until = 0;
            self.stats.dough_until = 0;
            self.stats.suppressed_until = 0;
            self.stats.rooted_until = 0;
            self.stats.marked_until = 0;
            self.stats.vulnerable_until = 0;
            self.stats.vulnerability = 0.;
            if f.purge > 0. && self.clinic.purge_ready <= now {
                purge = f.purge * (self.max_hp as f32 - self.hp).max(0.);
                self.clinic.purge_ready = now + 2 * HZ;
            }
        }
        self.replenish(Source::Injection, f.barrier * self.shield());
        self.replenish(Source::Serum, f.serum * self.shield());
        if f.fracture > 0. {
            self.clinic.fracture = f.fracture;
        }
        if f.duration > 0 {
            let received = self.received_buff_factor();
            self.stats.tonic.update(now, f, received);
        }
        purge
    }
    fn needle_damage(&self) -> f32 {
        9. * (1. + self.skill(96) as f32)
            * (1. - 0.3 * self.skill(97) as f32)
            * (1. + 1.5 * self.skill(102) as f32)
            * (1. + self.skill(103) as f32)
            * (1. - 0.4 * self.skill(107) as f32)
    }
    pub(super) fn needle_values(&self) -> [f32; 2] {
        [
            Formula::mix(self, 1. + 0.2 * self.skill(48) as f32).heal,
            self.needle_damage(),
        ]
    }
    pub(super) fn mutation_returns(
        &mut self,
        now: u32,
        count: u32,
        rng: &mut StdRng,
        log: &mut Journal,
    ) {
        if self.hp <= 0. || self.legend(6) == 0 {
            return;
        }
        for _ in 0..count {
            if rng.random_range(0..4) == 0 {
                mutate(self, Formula::mix(self, 1.), rng);
                log.record(now, "mutation", self.id, self.id, [self.x, self.y], 1.);
            }
        }
    }

    fn experiment_duration(&self) -> u32 {
        ((6 + self.skill(76)) * HZ) * if self.skill(106) > 0 { 3 } else { 5 } / 5
    }
    fn experiment_capacity(&self) -> u32 {
        // At baseline: 30 experimental syringes in a six-second magazine.
        // Duration talents proportionally change the amount available as well
        // as the deadline; every actual added needle still spends one round.
        self.magazine()
            .saturating_mul(self.experiment_duration())
            .div_ceil(6 * HZ)
    }
    pub(super) fn experiment_hud(&self, _now: u32) -> [u32; 2] {
        if self.clinic.alt_capacity > 0 && self.clinic.alt_ammo > 0 {
            [self.clinic.alt_ammo, self.clinic.alt_capacity]
        } else {
            [0, self.experiment_capacity()]
        }
    }
    #[cfg(test)]
    pub(super) fn prime_test_experiment(&mut self, deadline: u32) {
        self.kit.active = deadline;
        self.load_experiment_magazine();
    }
    fn load_experiment_magazine(&mut self) {
        self.clinic.extension_ammo_remainder = 0;
        self.clinic.experiment_serial = self.clinic.experiment_serial.wrapping_add(1);
        self.clinic.experiment_base_mag = self.magazine();
        self.clinic.alt_capacity = self.experiment_capacity();
        self.clinic.alt_ammo = self.clinic.alt_capacity;
    }
    fn activate(&mut self, now: u32) {
        self.clinic.extension_remainder = 0;
        self.kit.active = now + self.experiment_duration();
        self.load_experiment_magazine();
        self.clinic.activated = true;
    }
    fn clinic_ability(&mut self, now: u32, shift: bool, consume: bool) -> bool {
        let extra = self.skill(if shift { 92 } else { 82 });
        let cd = self.ability_ticks(shift);
        let (deadlines, cooldown) = if shift {
            (&mut self.clinic.shifts, &mut self.shift_until)
        } else {
            (&mut self.clinic.alts, &mut self.secondary_until)
        };
        deadlines.retain(|&t| t > now);
        if deadlines.is_empty() && *cooldown > now && !(*cooldown == now + 1 && extra > 0) {
            deadlines.push(*cooldown);
        }
        if deadlines.len() > extra as usize {
            return false;
        }
        if consume {
            let due = now + cd;
            let index = deadlines.partition_point(|&t| t <= due);
            deadlines.insert(index, due);
            *cooldown = if deadlines.len() > extra as usize {
                deadlines[0]
            } else {
                now + 1
            };
        }
        true
    }

    pub(super) fn refund_clinic_ability(&mut self, now: u32, shift: bool, amount: u32) {
        let extra = self.skill(if shift { 92 } else { 82 });
        let (deadlines, cooldown) = if shift {
            (&mut self.clinic.shifts, &mut self.shift_until)
        } else {
            (&mut self.clinic.alts, &mut self.secondary_until)
        };
        deadlines.retain(|&t| t > now);
        if let Some(first) = deadlines.first_mut() {
            *first = first.saturating_sub(amount);
            deadlines.retain(|&t| t > now);
            *cooldown = if deadlines.len() > extra as usize {
                deadlines[0]
            } else {
                now
            };
        } else {
            *cooldown = cooldown.saturating_sub(amount);
        }
    }

    pub(super) fn rewind(&mut self, now: u32) -> bool {
        if !self.clinic_ability(now, true, false) {
            return false;
        }
        let Some((x, y)) = self.kit.anchor else {
            return false;
        };
        let Some(&(stamp, _, _, hp)) = self.control.history.front() else {
            return false;
        };
        if hp <= 0. || now > stamp + (4 + self.skill(89)) * HZ + 1 {
            return false;
        }
        // A missing/invalid anchor must not spend any of the reserve.
        if !self.clinic_ability(now, true, true) {
            return false;
        }
        let full = self.legend(10) > 0;
        if self.skill(95) > 0 {
            self.clinic.exit = Some([self.x, self.y]);
        }
        self.x = x;
        self.y = y;
        let restore = (hp - self.hp).max(0.)
            * if full {
                1.
            } else {
                (0.6 + 0.1 * self.skill(88) as f32).min(1.)
            };
        self.hp = (self.hp + restore).min(self.max_hp as f32);
        if self.skill(90) > 0 {
            self.stats.slow_until = 0;
            self.stats.dough_until = 0;
            self.stats.suppressed_until = 0;
            self.stats.rooted_until = 0;
            self.stats.marked_until = 0;
            self.stats.vulnerable_until = 0;
            self.stats.vulnerability = 0.;
        }
        if let Some(&(then, ammo, tonic)) = self.clinic.snapshots.front().filter(|s| s.0 == stamp) {
            if full || self.skill(93) > 0 {
                self.ammo = self.ammo.max(ammo.min(self.magazine()));
                if self.ammo > 0 {
                    self.reload = 0
                }
            }
            if (full || self.skill(91) > 0) && tonic.until > then {
                self.stats.tonic.restore(now, then, tonic);
            }
        }
        if self.skill(94) > 0 {
            let f = Formula::mix(self, 1.);
            let purge = self.medicate(now, f);
            let serum = if f.missing && now >= self.clinic.rescue && self.hp < self.max_hp as f32 {
                self.clinic.rescue = now + 5 * HZ;
                0.2 * (self.max_hp as f32 - self.hp).max(0.)
            } else {
                0.
            };
            let adaptive = if f.legendary {
                3. - 2. * self.hp / self.max_hp as f32
            } else {
                1.
            };
            combat::heal(&mut self.hp, self.max_hp as f32, (purge + serum) * adaptive);
        }
        if full {
            self.activate(now);
        }
        true
    }
}
impl Enemy {
    pub(super) fn drug(&mut self, p: &Player, now: u32, dose: f32) -> f32 {
        let w = |k| p.skill(k) as f32;
        let c = &mut self.condition;
        c.drug_boss = self.boss;
        let left = c.until.saturating_sub(now);
        if left == 0 {
            c.start = now;
            c.stacks = 0;
        } else {
            c.stacks = (c.stacks + 1).min(2 * p.skill(51));
        }
        let base = dose
            * potency(p, p.bonus("patcher.negative") + 0.5 * w(32))
            * (1. + w(101))
            * (1. + 0.1 * c.stacks as f32)
            * (1. + 0.01 * w(75) * c.mutations as f32);
        c.until = deadline(
            now,
            c.until,
            (4. * HZ as f32 * (1. + p.bonus("patcher.duration"))) as u32,
            p.skill(52) > 0,
        );
        c.slow = base * 0.1 * w(24);
        c.weak = base * 0.08 * w(25);
        c.vulnerable = base * 0.1 * w(27);
        c.armor = base * 0.15 * w(26);
        c.shield = base * 0.25 * w(30);
        c.healing = base * 0.15 * w(31);
        let rx = 1. + 2. * p.legend(7) as f32;
        let nerve = if w(24) > 0. && w(25) > 0. {
            w(33) * rx
        } else {
            0.
        };
        c.delay = base * 0.1 * (w(29) + nerve);
        let reagents = (24..=31).filter(|&k| w(k) > 0.).count();
        let tissue = if w(26) > 0. && w(27) > 0. { w(34) } else { 0. };
        1. + rx
            * (0.2 * p.legend(7) as f32 * f32::from(reagents >= 2)
                + tissue * 0.05 * ((now - c.start) as f32 / HZ as f32).min(4.))
    }
    pub(super) fn mutate_enemy(&mut self, p: &Player, now: u32, rng: &mut StdRng) {
        let w = |k| p.skill(k) as f32;
        let scale = (1. + 0.25 * w(78))
            * (1. + w(84))
            * (1. + 2. * w(108))
            * (1. - 0.5 * w(109))
            * if self.condition.virus_until > now {
                1. + 0.5 * w(74)
            } else {
                1.
            };
        let mut available = Vec::new();
        if self.boss || profiles::can_mutate_attack(self.art) {
            available.extend([0, 1]);
        }
        if self.speed > 0. {
            available.push(2);
        }
        let armor = self.motion.armor.unwrap_or(if self.elite {
            20.
        } else if self.boss && self.weight == 0 && self.speed > 0. {
            10.
        } else {
            0.
        });
        if armor > 0. {
            available.push(3);
        }
        if profiles::has_regeneration(self.art) {
            available.push(4);
        }
        if available.is_empty() {
            return;
        }
        let first = rng.random_range(0..available.len());
        let additional = rng.random_range(0..100) < 20 * p.skill(80);
        let mut picks = vec![available[first]];
        if p.skill(85) > 0 && available.len() > 1 {
            let other = rng.random_range(0..available.len() - 1);
            picks.push(available[other + usize::from(other >= first)]);
        }
        if additional {
            picks.push(available[rng.random_range(0..available.len())]);
        }
        for selected in picks {
            self.condition.mutations += 1;
            for &kind in &available {
                if p.legend(14) > 0 || kind == selected {
                    self.condition
                        .degrade(kind, scale * if kind >= 3 { 0.02 } else { 0.01 });
                }
            }
        }
    }
    pub(super) fn infected(&mut self, p: &Player, now: u32, end: u32) {
        self.condition.virus_until = self.condition.virus_until.max(end);
        self.condition.viral = [
            0.1 * p.skill(70) as f32,
            0.1 * p.skill(71) as f32,
            0.15 * p.skill(72) as f32,
        ];
        if p.skill(68) > 0 {
            self.drug(p, now, 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patcher_shop_magazines_and_reload_use_actual_empty_and_ready_ticks() {
        for group in 0..2 {
            for rarity in 0..4 {
                for rank in [0, 1, 7] {
                    let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
                    g.enemies.clear();
                    g.map.rects.clear();
                    if rank > 0 {
                        let key = format!("patcher.shop.{:03}", 1 + group * 4 + rarity);
                        g.lab_level(1, 8, &key, rank, false).unwrap();
                    }
                    let extra = if group == 0 {
                        [6, 12, 20, 35][rarity] * rank
                    } else {
                        0
                    };
                    let cap = 30 + extra;
                    let haste = if group == 1 {
                        [0.20, 0.35, 0.55, 0.85][rarity] * rank as f32
                    } else {
                        0.
                    };
                    let duration = (96. / (1. + haste)).ceil() as u32;
                    let p = g.players.get_mut(&8).unwrap();
                    p.x = 1800.;
                    p.y = 2050.;
                    p.angle = 0.;
                    p.ammo = 0;
                    p.start_patcher_reload(0);
                    for t in 1..=duration {
                        g.tick = t;
                        g.patcher();
                        let expected = if t == duration { cap } else { 0 };
                        assert_eq!(g.players[&8].ammo, expected);
                    }
                    g.players.get_mut(&8).unwrap().control.press = true;
                    let mut empty = 0;
                    for t in duration + 1..duration + cap * HZ / 5 + HZ {
                        g.tick = t;
                        g.patcher();
                        if g.players[&8].reload > 0 {
                            empty = t;
                            break;
                        }
                    }
                    assert!(empty > 0);
                    let p = g.players.get_mut(&8).unwrap();
                    assert_eq!(p.control.syringes, cap);
                    assert_eq!(p.ammo, 0);
                    assert_eq!(p.reload, duration);
                    p.control.press = false;
                    for t in empty + 1..=empty + duration {
                        g.tick = t;
                        g.patcher();
                        let expected = if t == empty + duration { cap } else { 0 };
                        assert_eq!(g.players[&8].ammo, expected);
                    }
                    assert_eq!(g.players[&8].control.syringes, cap);
                }
            }
        }
    }

    #[test]
    fn patcher_shop_drug_ranks_affect_real_healing_armor_hits_and_expiry() {
        for group in 0..4 {
            for rarity in 0..4 {
                for rank in [0, 1, 7] {
                    let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
                    g.enemies.clear();
                    g.map.rects.clear();
                    g.lab_level(1, 8, "patcher.wave.010", 1, false).unwrap();
                    g.lab_level(1, 8, "patcher.wave.026", 1, false).unwrap();
                    if rank > 0 {
                        let key = format!("patcher.shop.{:03}", 9 + group * 4 + rarity);
                        g.lab_level(1, 8, &key, rank, false).unwrap();
                    }
                    for p in g.players.values_mut() {
                        p.x = 1600.;
                        p.y = 1800.;
                    }
                    let p = g.players.get_mut(&1).unwrap();
                    p.x = 1850.;
                    p.y = 2050.;
                    p.hp = 20.;
                    let base_armor = p.armor();
                    let p = g.players.get_mut(&8).unwrap();
                    p.x = 1800.;
                    p.y = 2050.;
                    p.angle = 0.;
                    p.control.press = true;
                    g.spawn("reptiloid", [1920., 2050.]).unwrap();
                    let e = &mut g.enemies[0];
                    e.hp = 10000.;
                    e.max_hp = 10000.;
                    e.motion.armor = Some(100.);
                    g.tick = 1;
                    g.patcher();
                    assert_eq!(g.field.needles.len(), 1);
                    assert_eq!(g.field.needles[0].dose, 1.);
                    g.players.get_mut(&8).unwrap().control.press = false;
                    for t in 2..=16 {
                        g.tick = t;
                        g.patcher();
                    }
                    assert!(g.field.needles.is_empty());
                    let amount = [0.10, 0.20, 0.35, 0.60][rarity] * rank as f32;
                    let heal = if group == 0 {
                        4. * (1. + [0.15, 0.30, 0.50, 0.85][rarity] * rank as f32)
                    } else {
                        4.
                    };
                    let buff = 6. * if group == 1 { 1. + amount } else { 1. };
                    let reduction = 0.15 * if group == 2 { 1. + amount } else { 1. };
                    let duration = if group == 3 { 1. + amount } else { 1. };
                    let p = g.players.get_mut(&1).unwrap();
                    assert!((p.hp - 20. - heal).abs() < 0.001);
                    assert!((p.armor() - base_armor - buff).abs() < 0.001);
                    let heal_tick = g
                        .journal
                        .events
                        .iter()
                        .find(|e| e.kind == "heal" && e.target == 1)
                        .unwrap()
                        .tick;
                    let positive_end = heal_tick + (6. * HZ as f32 * duration) as u32;
                    assert_eq!(p.stats.tonic.expires[2], positive_end);
                    let e = &mut g.enemies[0];
                    let hit_tick = g
                        .journal
                        .events
                        .iter()
                        .find(|h| h.kind == "enemy_hit" && h.target == e.id)
                        .unwrap()
                        .tick;
                    let negative_end = hit_tick + (4. * HZ as f32 * duration) as u32;
                    assert_eq!(e.condition.until, negative_end);
                    let before = e.hp;
                    e.impact(negative_end - 1, 1, 100., &mut g.journal);
                    let expected = 10000. / (100. + 100. * (1. - reduction));
                    assert!((before - e.hp - expected).abs() < 0.001);
                    let before = e.hp;
                    e.impact(negative_end, 1, 100., &mut g.journal);
                    assert!((before - e.hp - 50.).abs() < 0.001);
                    p.expire_drugs(positive_end - 1);
                    let before = p.hp;
                    let expected = 1000. / (100. + base_armor + buff);
                    p.hit(positive_end - 1, 10.);
                    assert!((before - p.hp - expected).abs() < 0.001);
                    p.expire_drugs(positive_end);
                    let before = p.hp;
                    p.hit(positive_end, 10.);
                    let expected = 1000. / (100. + base_armor);
                    assert!((before - p.hp - expected).abs() < 0.001);
                }
            }
        }
    }

    fn patcher_fixture() -> Game {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
        g.enemies.clear();
        g.map.rects.clear();
        for p in g.players.values_mut() {
            p.x = 1600.;
            p.y = 1800.;
        }
        let p = g.players.get_mut(&8).unwrap();
        p.x = 1800.;
        p.y = 2050.;
        p.angle = 0.;
        g
    }

    fn patcher_card(g: &mut Game, id: u32, rank: u32) {
        if rank > 0 {
            let key = format!("patcher.wave.{id:03}");
            g.lab_level(1, 8, &key, rank, false).unwrap();
        }
    }

    fn injection(g: &mut Game, start: u32) {
        let p = g.players.get_mut(&8).unwrap();
        // Existing experimental effect fixtures specify the active deadline;
        // drive their requested physical shot with RMB, not a regular needle.
        if p.secondary || p.kit.active > start {
            p.secondary = true;
        } else {
            p.control.press = true;
        }
        g.tick = start;
        g.patcher();
        g.players.get_mut(&8).unwrap().control.press = false;
        for t in start + 1..start + HZ {
            g.tick = t;
            g.patcher();
        }
        assert!(g.field.needles.is_empty());
    }

    fn drug_target(g: &mut Game, key: &str) -> u32 {
        let idx = campaign::roster()
            .iter()
            .position(|t| t.key == key)
            .unwrap();
        g.spawn_profile(idx, [1900., 2050.]);
        let e = &mut g.enemies[0];
        e.hp = 1000.;
        e.max_hp = 1000.;
        e.id
    }

    fn two_medical_units(g: &mut Game) {
        for (id, x) in [(4, 1900.), (6, 2000.)] {
            let p = g.players.get_mut(&id).unwrap();
            (p.x, p.y) = (x, 1950.);
            p.angle = std::f32::consts::FRAC_PI_2;
            p.control.cursor = 100.;
            p.control.press = true;
        }
        g.tick = 1;
        g.squad();
        assert_eq!(g.field.units.len(), 2);
        for u in &mut g.field.units {
            (u.x, u.y, u.hp) = (if u.turret { 2000. } else { 1900. }, 2050., 50.);
        }
        for (id, y) in [(4, 2150.), (6, 2250.)] {
            let p = g.players.get_mut(&id).unwrap();
            (p.x, p.y) = (1800., y);
            p.control.press = false;
        }
    }

    #[test]
    fn drones_receive_only_local_attack_modifiers_and_fire_independently() {
        let mut g = patcher_fixture();
        g.lab_level(1, 2, "autocomplete.wave.019", 1, false)
            .unwrap();
        for card in [9, 10, 11, 17, 18, 19] {
            patcher_card(&mut g, card, 1);
        }
        let auto = g.players.get_mut(&2).unwrap();
        (auto.x, auto.y) = (1900., 2128.);
        g.tick = HZ;
        g.automation();
        assert_eq!(g.field.drones.len(), 2);
        // Actual orbital position at the moment of this physical needle.
        assert!((g.field.drones[1].y - 2050.).abs() < 0.001);
        injection(&mut g, HZ + 1);
        let states = &g.players[&2].computer.drone_support;
        assert_eq!(states[0].tonic.until, 0);
        let treated = states[1].tonic;
        assert_eq!(treated.damage, 0.1);
        assert_eq!(treated.rate, 0.1);
        assert_eq!(
            (
                treated.regen,
                treated.armor,
                treated.speed,
                treated.haste,
                treated.reload
            ),
            (0., 0., 0., 0., 0.)
        );
        g.lab_level(1, 3, "context.wave.047", 1, false).unwrap();
        g.lab_level(1, 3, "context.wave.051", 1, false).unwrap();
        let c = g.players.get_mut(&3).unwrap();
        (c.x, c.y) = (1900., 2128.);
        let auto = g.players.get_mut(&2).unwrap();
        // The owner has a separate and stronger preparation. His dose
        // does not become either drone's own dose.
        auto.stats.tonic.damage = 0.5;
        auto.stats.tonic.rate = 0.5;
        for s in &mut auto.computer.drone_support {
            s.clock = 0.;
        }
        g.spawn("reptiloid", [1900., 2128.]).unwrap();
        g.enemies[0].hp = 10000.;
        g.enemies[0].max_hp = 10000.;
        g.enemies[0].motion.armor = Some(0.);
        g.journal.trace = Some(Default::default());
        let mut shots = BTreeMap::new();
        for t in 2 * HZ + 1..=6 * HZ {
            g.tick = t;
            g.support();
            g.before_combat();
            let previous = g.next;
            g.automation();
            for b in g.bullets.iter().filter(|b| b.id > previous) {
                assert_eq!(b.kind, "drone");
                let local = b.flight.drone_local.unwrap();
                assert!((local.0 - 0.1).abs() < 0.001);
                shots.insert(b.id, local.1 > 0.);
            }
            g.spatial.rebuild(&g.enemies);
            g.projectiles();
        }
        assert_eq!(shots.values().filter(|&&buffed| buffed).count(), 7);
        assert_eq!(shots.values().filter(|&&buffed| !buffed).count(), 6);
        for t in 6 * HZ + 1..=7 * HZ {
            g.tick = t;
            g.spatial.rebuild(&g.enemies);
            g.projectiles();
        }
        let trace = g.journal.trace.as_ref().unwrap();
        let hits: Vec<_> = trace
            .iter()
            .filter(|r| r["kind"] == "impact" && r["attack"] == "drone")
            .collect();
        assert_eq!(hits.len(), 13);
        for hit in hits {
            let projectile = hit["executor"].as_u64().unwrap() as u32;
            let expected = if shots[&projectile] { 15.73 } else { 14.3 };
            assert!((hit["hp"].as_f64().unwrap() - expected).abs() < 0.002);
        }
        g.tick = treated.until;
        g.automation();
        assert_eq!(g.players[&2].computer.drone_support[1].tonic.until, 0);
    }

    #[test]
    fn rockets_and_laser_drones_retain_their_local_attack_sources() {
        let mut g = patcher_fixture();
        for card in ["autocomplete.boss.003", "autocomplete.boss.012"] {
            g.lab_level(1, 2, card, 1, false).unwrap();
        }
        patcher_card(&mut g, 17, 1);
        let auto = g.players.get_mut(&2).unwrap();
        (auto.x, auto.y) = (1900., 2128.);
        g.tick = HZ;
        g.automation();
        injection(&mut g, HZ + 1);
        assert_eq!(g.players[&2].computer.drone_support[1].tonic.damage, 0.1);
        g.lab_level(1, 3, "context.wave.047", 1, false).unwrap();
        let c = g.players.get_mut(&3).unwrap();
        (c.x, c.y) = (1900., 2128.);
        let auto = g.players.get_mut(&2).unwrap();
        auto.stats.tonic.damage = 0.5;
        auto.computer.drone_salvo = true;
        g.spawn("reptiloid", [1900., 2128.]).unwrap();
        g.enemies[0].hp = 10000.;
        g.enemies[0].max_hp = 10000.;
        g.enemies[0].motion.armor = Some(0.);
        g.journal.trace = Some(Default::default());
        g.tick = 3 * HZ;
        g.support();
        g.before_combat();
        g.automation();
        assert_eq!(g.bullets.len(), 4);
        let locals: BTreeMap<_, _> = g
            .bullets
            .iter()
            .map(|b| (b.id, b.flight.drone_local.unwrap().1 > 0.))
            .collect();
        for t in 3 * HZ + 1..=4 * HZ {
            g.tick = t;
            g.spatial.rebuild(&g.enemies);
            g.projectiles();
        }
        let trace = g.journal.trace.as_ref().unwrap();
        let mut arcs = vec![];
        let mut projectiles = 0;
        for row in trace.iter().filter(|r| r["kind"] == "impact") {
            let attack = row["attack"].as_str().unwrap();
            let loss = row["hp"].as_f64().unwrap();
            if attack == "impact" {
                arcs.push(loss);
                continue;
            }
            let bullet = row["executor"].as_u64().unwrap() as u32;
            let base = if attack == "missile" { 120. } else { 13. };
            let expected = base * if locals[&bullet] { 1.21 } else { 1.1 };
            assert!((loss - expected).abs() < 0.002, "{row}");
            projectiles += 1;
        }
        arcs.sort_by(f64::total_cmp);
        assert_eq!(arcs.len(), 2);
        assert!((arcs[0] - 14.3).abs() < 0.002);
        assert!((arcs[1] - 15.73).abs() < 0.002);
        assert_eq!(projectiles, 4);
    }

    #[test]
    fn controlled_recipient_receives_own_injection_aura_and_finite_shield() {
        for missile in [false, true] {
            let mut g = patcher_fixture();
            g.map.rects.clear();
            for card in [9, 10, 11, 17, 18, 19] {
                patcher_card(&mut g, card, 1);
            }
            g.lab_level(1, 2, "autocomplete.wave.041", 1, false)
                .unwrap();
            g.lab_level(1, 2, "autocomplete.wave.052", 1, false)
                .unwrap();
            if missile {
                g.lab_level(1, 2, "autocomplete.boss.008", 1, false)
                    .unwrap();
            }
            g.lab_level(1, 3, "context.wave.047", 1, false).unwrap();
            g.lab_level(1, 3, "context.wave.051", 1, false).unwrap();
            let c = g.players.get_mut(&3).unwrap();
            (c.x, c.y) = (1900., 2050.);
            let id = drug_target(&mut g, "reptiloid");
            let e = &mut g.enemies[0];
            e.hp = 50.;
            e.max_hp = 100.;
            e.protection.shield = 10.;
            e.motion.armor = Some(0.);
            network::control(&mut g.enemies, 0, &g.players[&2], 1);
            injection(&mut g, 2);
            let e = &g.enemies[0];
            assert_eq!(e.hp, 54.);
            assert_eq!(e.protection.shield, 10.);
            assert_eq!(e.protection.ally_shield, 15.);
            assert_eq!(g.snapshot()["enemies"][0]["protection"]["shield"], 25.);
            assert_eq!(e.signal.support.as_ref().unwrap().clinic.tonic.damage, 0.1);
            let healed: f32 = g
                .journal
                .healing
                .iter()
                .filter(|h| h.recipient == id)
                .map(|h| h.amount)
                .sum();
            assert_eq!(healed, 4.);
            g.enemies[0].impact(g.tick, 7, 10.6, &mut g.journal);
            assert!((g.enemies[0].protection.ally_shield - 5.).abs() < 0.001);
            assert_eq!(g.enemies[0].protection.shield, 10.);
            assert_eq!(g.enemies[0].hp, 54.);
            let absorbed: f32 = g
                .journal
                .absorption
                .iter()
                .filter(|s| s.recipient == id)
                .map(|s| s.amount)
                .sum();
            assert!((absorbed - 10.).abs() < 0.001);

            g.players.get_mut(&2).unwrap().stats.tonic.damage = 0.5;
            g.spawn("reptiloid", [2050., 2050.]).unwrap();
            g.enemies[1].hp = 10000.;
            g.enemies[1].max_hp = 10000.;
            g.enemies[1].motion.armor = Some(0.);
            g.support();
            g.before_combat();
            let now = g.tick;
            g.commands();
            assert_eq!(g.enemies[0].signal.next, now + 53);
            if missile {
                assert_eq!(g.bullets.len(), 1);
                for _ in 0..32 {
                    g.tick += 1;
                    g.spatial.rebuild(&g.enemies);
                    g.projectiles();
                }
            }
            assert!((10000. - g.enemies[1].hp - 29.04).abs() < 0.001);
            g.tick = 2 * HZ;
            g.unit_clinic_step();
            assert_eq!(g.enemies[0].hp, 56.);
            let deadline = g.enemies[0].signal.until;
            g.tick = deadline;
            g.unit_clinic_step();
            assert!(g.enemies[0].signal.support.is_none());
            assert_eq!(g.enemies[0].protection.ally_shield, 0.);
            assert_eq!(g.enemies[0].protection.shield, 10.);
            assert_eq!(g.enemies[0].hp, 56.);
            assert_eq!(g.snapshot()["enemies"][0]["protection"]["shield"], 10.);
        }
    }

    #[test]
    fn controlled_local_electric_chain_and_field_use_the_origin_once() {
        let mut g = patcher_fixture();
        for card in [17, 18] {
            patcher_card(&mut g, card, 1);
        }
        assert_eq!(
            g.lab_level(1, 2, "autocomplete.wave.065", 1, false),
            Err("ineligible")
        );
        for card in [41, 52, 68, 65] {
            let key = format!("autocomplete.wave.{card:03}");
            g.lab_level(1, 2, &key, 1, false).unwrap();
        }
        g.lab_level(1, 3, "context.wave.047", 1, false).unwrap();
        let c = g.players.get_mut(&3).unwrap();
        (c.x, c.y) = (1900., 2050.);
        drug_target(&mut g, "reptiloid");
        g.enemies[0].hp = 50.;
        network::control(&mut g.enemies, 0, &g.players[&2], 1);
        injection(&mut g, 2);
        // Keep the ordinary controlled volley separate from its periodic arc.
        g.enemies[0].signal.next = 4 * HZ;
        g.spawn("reptiloid", [2050., 2050.]).unwrap();
        g.enemies[1].hp = 10000.;
        g.enemies[1].max_hp = 10000.;
        g.enemies[1].motion.armor = Some(0.);
        g.players.get_mut(&2).unwrap().stats.tonic.damage = 0.5;
        g.tick = 2 * HZ;
        g.support();
        g.before_combat();
        g.commands();
        let after_arc = g.enemies[1].hp;
        assert!((10000. - after_arc - 50.82).abs() < 0.002);
        assert_eq!(g.field.electric.len(), 1);
        // The field keeps the initiating recipient's local attack state,
        // even when a finite control ends before its next damage pulse.
        g.enemies[0].signal.until = g.tick;
        g.unit_clinic_step();
        g.tick += HZ / 4;
        g.before_combat();
        g.commands();
        assert!((after_arc - g.enemies[1].hp - 10.164).abs() < 0.002);
    }

    #[test]
    fn controlled_recipient_friendly_needle_never_applies_enemy_mutation() {
        for experimental in [false, true] {
            let mut g = patcher_fixture();
            g.map.rects.clear();
            patcher_card(&mut g, 103, 1);
            drug_target(&mut g, "reptiloid");
            g.enemies[0].hp = 50.;
            g.enemies[0].max_hp = 100.;
            g.enemies[0].motion.armor = Some(0.);
            network::control(&mut g.enemies, 0, &g.players[&2], 1);
            if experimental {
                g.players.get_mut(&8).unwrap().secondary = true;
            }
            injection(&mut g, 2);
            assert_eq!(g.enemies[0].hp, if experimental { 54. } else { 32. });
            assert_eq!(g.enemies[0].condition.mutations, 0);
        }
    }

    #[test]
    fn joint_context_patcher_unit_support_affects_actual_recipients_once() {
        let mut g = patcher_fixture();
        two_medical_units(&mut g);
        for card in [9, 10, 11, 17, 18, 19] {
            patcher_card(&mut g, card, 1);
        }
        for id in [4, 6] {
            g.lab_level(1, id, "common.shop.003", 1, false).unwrap();
        }
        g.lab_level(1, 3, "context.wave.047", 1, false).unwrap();
        g.lab_level(1, 3, "context.wave.051", 1, false).unwrap();
        let c = g.players.get_mut(&3).unwrap();
        (c.x, c.y) = (1900., 2050.);
        injection(&mut g, 2);
        for u in &g.field.units {
            assert_eq!(u.hp, 54.);
            assert_eq!(u.shield, 15.);
            assert_eq!(u.clinic.tonic.armor, 6.);
            assert_eq!(u.clinic.tonic.regen, 2.);
            assert_eq!(u.clinic.tonic.damage, 0.1);
            assert_eq!(u.clinic.tonic.rate, 0.1);
            assert_eq!(u.clinic.tonic.speed, if u.turret { 0. } else { 0.1 });
        }
        // Give both player owners their own dose along a different trajectory.
        // Two independent physical doses must not be multiplied through ownership.
        g.players.get_mut(&8).unwrap().angle = std::f32::consts::FRAC_PI_2;
        injection(&mut g, 2 + HZ);
        for id in [4, 6] {
            assert_eq!(g.players[&id].stats.tonic.damage, 0.1);
        }
        g.tick = 2 + 2 * HZ;
        g.support();
        for u in &g.field.units {
            assert_eq!(u.aura.damage, 0.1);
            assert!((u.aura.rate - 0.12).abs() < 0.001);
            assert!(
                (g.players[&u.owner].rate_for(u.aura.rate, u.clinic.tonic.rate) - 1.22).abs()
                    < 0.001
            );
        }
        g.spawn("reptiloid", [2150., 2050.]).unwrap();
        g.enemies[0].hp = 10000.;
        g.enemies[0].max_hp = 10000.;
        let start = g.tick;
        let mut hits = BTreeMap::new();
        for t in start..start + HZ {
            g.tick = t;
            g.before_combat();
            g.squad();
            for e in g
                .journal
                .events
                .iter()
                .filter(|e| e.kind == "enemy_hit" && e.tick == t)
            {
                if e.actor == 4 || e.actor == 6 {
                    hits.entry(e.actor).or_insert(e.amount);
                }
            }
            if hits.len() == 2 {
                break;
            }
        }
        // 12 raw × (1 + .20 shop + .10 local tonic) × (1 + .10 local aura).
        for id in [4, 6] {
            assert!((hits[&id] - 17.16).abs() < 0.001, "owner {id}: {hits:?}");
        }
        // The extra health from a genuine local preparation is credited and
        // expires, without inheriting the owners' separate dose.
        g.enemies.clear();
        let expires = g
            .field
            .units
            .iter()
            .map(|u| u.clinic.tonic.until)
            .max()
            .unwrap();
        for u in &mut g.field.units {
            u.hp = 50.;
        }
        g.tick = 3 * HZ;
        g.unit_clinic_step();
        for u in &g.field.units {
            assert_eq!(u.hp, 52.);
        }
        g.tick = expires;
        g.unit_clinic_step();
        assert!(g.field.units.iter().all(|u| u.clinic.tonic.until == 0));
    }

    #[test]
    fn units_receive_compatible_needle_treatment_and_friendly_fire() {
        for experimental in [false, true] {
            let mut g = patcher_fixture();
            two_medical_units(&mut g);
            patcher_card(&mut g, 103, 1);
            if experimental {
                g.players.get_mut(&8).unwrap().secondary = true;
            }
            injection(&mut g, 2);
            for u in &g.field.units {
                assert_eq!(u.hp, if experimental { 54. } else { 32. });
            }
        }
    }

    #[test]
    fn patcher_wave_negative_drugs_change_actual_stride_and_hostile_rounds() {
        for rank in [0, 1, 3, 5] {
            for amplified in [false, true] {
                if amplified && rank == 0 {
                    continue;
                }
                let mut g = patcher_fixture();
                patcher_card(&mut g, 24, rank);
                patcher_card(&mut g, 25, rank);
                patcher_card(&mut g, 32, u32::from(amplified));
                let id = drug_target(&mut g, "reptiloid");
                injection(&mut g, 1);
                let amp = if amplified { 1.5 } else { 1. };
                let expected_speed = 1. - drug_reduction(0.1 * rank as f32 * amp, false);
                let expected_power = 1. - drug_reduction(0.08 * rank as f32 * amp, false);
                let before_x = g.enemies[0].x;
                g.tick += 1;
                g.act_mobs();
                let stride = before_x - g.enemies[0].x;
                assert!((stride - g.enemies[0].speed * expected_speed / HZ as f32).abs() < 0.001);
                fn hit(g: &mut Game, id: u32) -> f32 {
                    let p = &g.players[&8];
                    let before = p.hp;
                    g.bullets.clear();
                    g.bullets.push(Bullet {
                        id: 10000,
                        owner: id,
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
                g.players.get_mut(&8).unwrap().protection.immune_until = 0;
                let active = hit(&mut g, id);
                g.tick += 5 * HZ;
                let expired = hit(&mut g, id);
                assert!(expired > 0.);
                assert!((active / expired - expected_power).abs() < 0.001);
            }
        }
        // Very concentrated drugs have different soft limits for ordinary and boss targets.
        assert!((drug_reduction(0.5, false) - 0.5).abs() < 0.0001);
        assert!(drug_reduction(100., false) < 0.8);
        assert!(drug_reduction(100., true) < 0.6);
        assert!(drug_reduction(5., true) > drug_reduction(1., true));
    }

    #[test]
    fn patcher_wave_corrosion_cytotoxin_shield_breaker_and_regen_change_actual_hits() {
        for rank in [0, 1, 3, 5] {
            let mut g = patcher_fixture();
            for card in [26, 27, 30, 31] {
                patcher_card(&mut g, card, rank);
            }
            drug_target(&mut g, "infinity");
            g.enemies[0].motion.armor = Some(40.);
            injection(&mut g, 1);
            let e = &mut g.enemies[0];
            e.hp = 500.;
            e.protection.shield = 100.;
            let armor = 40. * (1. - 0.15 * rank as f32);
            let base = 1000. * (1. + 0.1 * rank as f32) / (100. + armor);
            e.impact(g.tick, 8, 10., &mut g.journal);
            assert!((100. - e.protection.shield - base * (1. + 0.25 * rank as f32)).abs() < 0.001);
            assert_eq!(e.hp, 500.);
            e.protection.shield = 0.;
            e.impact(g.tick, 8, 10., &mut g.journal);
            assert!((500. - e.hp - base).abs() < 0.001);
            let before = e.hp;
            g.tick += 1;
            g.act_mobs();
            let heal = 1000. * 0.035 * (1. - 0.15 * rank as f32) / HZ as f32;
            assert!((g.enemies[0].hp - before - heal).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_wave_paralysis_is_actual_for_all_ranks() {
        for rank in [0, 1, 3, 5] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 28, rank);
            // 1000 actual independently seeded projectiles, not a direct RNG probe.
            let mut paralyzed = 0;
            for k in 0..1000 {
                g.enemies.clear();
                let t = 1 + k * 2 * HZ;
                drug_target(&mut g, "reptiloid");
                g.players.get_mut(&8).unwrap().ammo = 20;
                injection(&mut g, t);
                paralyzed += u32::from(g.enemies[0].status.stun > 0);
            }
            let expected = 100 * rank;
            assert!(paralyzed.abs_diff(expected) <= if rank == 0 { 0 } else { 65 });
        }
    }

    #[test]
    fn patcher_wave_destabilizer_and_nerve_reaction_change_real_cast_frequency() {
        for (rank, nerve) in [
            (0, false),
            (1, false),
            (3, false),
            (5, false),
            (0, true),
            (3, true),
        ] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 24, u32::from(nerve));
            patcher_card(&mut g, 25, u32::from(nerve));
            patcher_card(&mut g, 29, rank);
            patcher_card(&mut g, 33, u32::from(nerve));
            let id = drug_target(&mut g, "nudp");
            injection(&mut g, 1);
            g.enemies[0].speed = 0.;
            let mut times = Vec::new();
            // The first volley itself has a warmup. Rank five then doubles the
            // full 2.2-second interval; the second shot can be after six seconds.
            for t in HZ..8 * HZ {
                g.tick = t;
                g.bullets.clear();
                g.act_mobs();
                if g.bullets.iter().any(|b| b.owner == id) {
                    times.push(t);
                    if times.len() == 2 {
                        break;
                    }
                }
            }
            let interval = (2.2 * HZ as f32).ceil();
            let reduction = drug_reduction(0.1 * (rank + u32::from(nerve)) as f32, false);
            assert_eq!(
                times.len(),
                2,
                "rank {rank}, nerve {nerve}, times {times:?}"
            );
            assert_eq!(times[1] - times[0], (interval / (1. - reduction)) as u32);
        }
    }

    #[test]
    fn patcher_wave_tissue_reaction_increases_only_later_direct_injection_damage() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 26, 1);
            patcher_card(&mut g, 27, 1);
            patcher_card(&mut g, 34, u32::from(learned));
            drug_target(&mut g, "reptiloid");
            let initial = g.enemies[0].hp;
            injection(&mut g, 1);
            let first = initial - g.enemies[0].hp;
            let before = g.enemies[0].hp;
            injection(&mut g, 1 + 2 * HZ);
            let second = before - g.enemies[0].hp;
            assert!(first > 0.);
            let multiplier = if learned { 1.1 } else { 1. };
            assert!((second / first - multiplier).abs() < 0.001);
            // After the reagent expires the accumulated reaction is gone.
            let before = g.enemies[0].hp;
            injection(&mut g, 1 + 7 * HZ);
            assert!((before - g.enemies[0].hp - first).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_wave_adrenaline_regeneration_and_motor_synergies_restore_actual_hp() {
        for (card, learned, moving) in [
            (35, false, false),
            (35, true, false),
            (37, false, false),
            (37, true, false),
            (37, false, true),
            (37, true, true),
        ] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 18, 1);
            patcher_card(&mut g, if card == 35 { 9 } else { 19 }, 1);
            patcher_card(&mut g, card, u32::from(learned));
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            p.hp = 20.;
            injection(&mut g, 1);
            assert_eq!(g.players[&1].hp, 24.);
            g.tick = 2 * HZ - 1;
            let p = g.players.get_mut(&1).unwrap();
            p.dir = if moving { [0., 1.] } else { [0., 0.] };
            p.last_input = g.tick;
            g.step();
            let regen = if card == 35 {
                REGEN[0] + if learned { 4. } else { 2. }
            } else {
                REGEN[0] * if learned && moving { 1.5 } else { 1. }
            };
            assert!((g.players[&1].hp - 24. - regen).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_wave_battle_serum_and_protective_reaction_use_real_barriers_and_hits() {
        for (card, learned) in [(36, false), (36, true), (39, false), (39, true)] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 10, 1);
            patcher_card(&mut g, if card == 36 { 17 } else { 11 }, 1);
            patcher_card(&mut g, card, u32::from(learned));
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            let base_armor = p.armor();
            injection(&mut g, 1);
            let p = g.players.get_mut(&1).unwrap();
            p.protection.immune_until = 0;
            assert_eq!(p.armor(), base_armor + 6.);
            let shield = if card == 36 {
                if learned { 10. } else { 0. }
            } else {
                15.
            };
            assert_eq!(p.protection.shield, shield);
            let before = p.hp;
            p.hit(HZ + 1, 25.);
            let expected = 2500. / (100. + base_armor + 6.) - shield;
            assert!((before - p.hp - expected).abs() < 0.001);
            assert_eq!(p.protection.shield, 0.);
            let bonus = if card == 39 && learned { 10. } else { 0. };
            assert_eq!(p.armor(), base_armor + 6. + bonus);
            let before = p.hp;
            p.hit(HZ + 2, 10.);
            assert!((before - p.hp - 1000. / (100. + base_armor + 6. + bonus)).abs() < 0.001);
            p.expire_drugs(4 * HZ + 1);
            assert_eq!(p.armor(), base_armor + 6.);
        }
    }

    #[test]
    fn patcher_wave_adaptive_organism_heals_only_on_actual_cleanse_and_respects_cooldown() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 9, 1);
            patcher_card(&mut g, 12, 1);
            patcher_card(&mut g, 38, u32::from(learned));
            let bonus = if learned { 4. } else { 0. };
            for (seconds, status, expected) in [
                (0, true, bonus),
                (1, true, 0.),
                (2, true, bonus),
                (4, false, 0.),
            ] {
                let p = g.players.get_mut(&1).unwrap();
                p.x = 1850.;
                p.y = 2050.;
                p.hp = 20.;
                p.max_hp = 100;
                p.stats.slow_until = if status { 10 * HZ } else { 0 };
                injection(&mut g, 1 + seconds * HZ);
                let p = &g.players[&1];
                assert_eq!(p.stats.slow_until, 0);
                assert!((p.hp - 24. - expected).abs() < 0.001);
            }
        }
    }

    #[test]
    fn patcher_wave_spray_transfers_real_drugs_to_nearby_targets_without_new_direct_hits() {
        for (learned, area, strength) in [(false, 0, 0), (true, 0, 0), (true, 1, 1), (true, 3, 7)] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 27, 1);
            patcher_card(&mut g, 17, 1);
            patcher_card(&mut g, 40, u32::from(learned));
            patcher_card(&mut g, 41, area);
            patcher_card(&mut g, 42, strength);
            drug_target(&mut g, "reptiloid");
            for y in [2130., 2200.] {
                g.spawn("reptiloid", [1900., y]).unwrap();
                g.enemies.last_mut().unwrap().hp = 1000.;
            }
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1900.;
            p.y = 2130.;
            p.hp = 20.;
            injection(&mut g, 1);
            assert!((1000. - g.enemies[0].hp - 9.9).abs() < 0.001);
            for e in &g.enemies[1..] {
                assert_eq!(e.hp, 1000.);
            }
            let amp = if learned {
                0.5 * (1. + 0.25 * strength as f32)
            } else {
                0.
            };
            assert!((g.players[&1].hp - 20. - 4. * amp).abs() < 0.001);
            assert!((g.players[&1].stats.tonic.damage - 0.1 * amp).abs() < 0.001);
            for (i, e) in g.enemies[1..].iter_mut().enumerate() {
                e.impact(g.tick, 8, 10., &mut g.journal);
                let covered = learned
                    && (if i == 0 { 80. } else { 150. })
                        <= 120. * (1. + 0.25 * area as f32).sqrt() + e.r;
                let expected = 10. * (1. + if covered { 0.1 * amp } else { 0. });
                assert!((1000. - e.hp - expected).abs() < 0.001);
            }
            assert!(g.field.clouds.is_empty());
        }
        // An allied primary is an actual syringe hit as well. It is not treated
        // a second time by its own spray; an off-axis ally receives only spray.
        let mut g = patcher_fixture();
        patcher_card(&mut g, 40, 1);
        for (id, y) in [(1, 2050.), (2, 2130.)] {
            let p = g.players.get_mut(&id).unwrap();
            p.x = 1900.;
            p.y = y;
            p.hp = 20.;
        }
        injection(&mut g, 1);
        assert_eq!(g.players[&1].hp, 24.);
        assert_eq!(g.players[&2].hp, 22.);
    }

    #[test]
    fn patcher_wave_aerosol_duration_density_and_medical_mist_use_actual_pulses() {
        for (cloud, duration, density, medical) in [
            (false, 0, 0, false),
            (true, 0, 0, false),
            (true, 0, 0, true),
            (true, 1, 1, true),
            (true, 5, 5, true),
        ] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 43, u32::from(cloud));
            patcher_card(&mut g, 44, duration);
            patcher_card(&mut g, 45, density);
            patcher_card(&mut g, 46, u32::from(medical));
            patcher_card(&mut g, 27, 1);
            drug_target(&mut g, "reptiloid");
            g.spawn("reptiloid", [1900., 2110.]).unwrap();
            g.enemies.last_mut().unwrap().hp = 1000.;
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1900.;
            p.y = 2110.;
            p.hp = 20.;
            p.max_hp = 1000;
            injection(&mut g, 1);
            assert_eq!(g.field.clouds.len(), usize::from(cloud));
            let amp = 0.6 * (1. + 0.2 * density as f32);
            assert_eq!(g.enemies[1].hp, 1000.);
            g.enemies[1].impact(g.tick, 8, 10., &mut g.journal);
            let expected = 10. * (1. + if cloud { 0.1 * amp } else { 0. });
            assert!((1000. - g.enemies[1].hp - expected).abs() < 0.001);
            if cloud {
                let end = g.field.clouds[0].until;
                let start = end - (3 + duration) * HZ;
                assert!((1..=16).contains(&start));
                assert_eq!(g.field.clouds[0].radius, 80.);
                while g.tick < end {
                    g.tick += 1;
                    g.patcher();
                }
                assert!(g.field.clouds.is_empty());
            }
            let heal = if medical {
                4. * amp * 2. * (3 + duration) as f32
            } else {
                0.
            };
            assert!((g.players[&1].hp - 20. - heal).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_wave_trail_and_direct_dose_modify_real_coverage_and_hit_strength() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 43, 1);
            patcher_card(&mut g, 46, 1);
            patcher_card(&mut g, 47, u32::from(learned));
            let ally = g.players.get_mut(&1).unwrap();
            ally.x = 1800.;
            ally.y = 2100.;
            ally.hp = 20.;
            g.tick = 1;
            g.patcher();
            g.players.get_mut(&8).unwrap().x = 1874.;
            g.tick += 1;
            g.patcher();
            assert!(g.field.clouds.is_empty());
            g.players.get_mut(&8).unwrap().x = 1875.;
            g.tick += 1;
            g.patcher();
            assert_eq!(g.field.clouds.len(), usize::from(learned));
            assert!((g.players[&1].hp - 20. - if learned { 2.4 } else { 0. }).abs() < 0.001);
            assert_eq!(g.players[&8].control.syringes, 0);
        }
        for rank in [0, 1, 7] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 17, 1);
            patcher_card(&mut g, 27, 1);
            patcher_card(&mut g, 48, rank);
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            p.hp = 20.;
            drug_target(&mut g, "reptiloid");
            injection(&mut g, 1);
            let dose = 1. + 0.2 * rank as f32;
            assert!((g.players[&1].hp - 20. - 4. * dose).abs() < 0.001);
            assert!((g.players[&1].stats.tonic.damage - 0.1 * dose).abs() < 0.001);
            assert!((1000. - g.enemies[0].hp - 9. * (1. + 0.1 * dose)).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_wave_repeated_real_injections_stack_to_rank_cap_then_expire() {
        for rank in [0, 1, 3, 5] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 10, 1);
            patcher_card(&mut g, 27, 1);
            patcher_card(&mut g, 51, rank);
            let ally = g.players.get_mut(&1).unwrap();
            ally.x = 1850.;
            ally.y = 2050.;
            let base_armor = ally.armor();
            drug_target(&mut g, "reptiloid");
            for k in 0..13 {
                let t = 1 + k * HZ;
                g.enemies[0].hp = 1000.;
                injection(&mut g, t);
                let stack = k.min(2 * rank) as f32;
                let amp = 1. + 0.1 * stack;
                assert!((g.players[&1].armor() - base_armor - 6. * amp).abs() < 0.001);
                assert!((1000. - g.enemies[0].hp - 9. * (1. + 0.1 * amp)).abs() < 0.001);
            }
            let t = 20 * HZ;
            g.players.get_mut(&1).unwrap().expire_drugs(t);
            assert_eq!(g.players[&1].armor(), base_armor);
            g.enemies[0].hp = 1000.;
            injection(&mut g, t);
            assert!((g.players[&1].armor() - base_armor - 6.).abs() < 0.001);
            assert!((1000. - g.enemies[0].hp - 9.9).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_wave_rapid_real_injections_extend_positive_and_negative_deadlines() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 10, 1);
            patcher_card(&mut g, 27, 1);
            patcher_card(&mut g, 52, u32::from(learned));
            let ally = g.players.get_mut(&1).unwrap();
            ally.x = 1850.;
            ally.y = 2050.;
            drug_target(&mut g, "reptiloid");
            let mut positive = Vec::new();
            let mut negative = Vec::new();
            for t in 1..=64 {
                g.tick = t;
                g.players.get_mut(&8).unwrap().control.press = (t - 1) % 16 == 0;
                g.patcher();
                let end = g.players[&1].stats.tonic.expires[2];
                if end > 0 && positive.last() != Some(&end) {
                    positive.push(end);
                }
                let end = g.enemies[0].condition.until;
                if end > 0 && negative.last() != Some(&end) {
                    negative.push(end);
                }
            }
            for deadlines in [positive, negative] {
                assert_eq!(deadlines.len(), 4);
                assert!(
                    deadlines
                        .windows(2)
                        .all(|d| d[1] - d[0] == if learned { HZ / 2 } else { 16 })
                );
            }
        }
    }

    fn positive_mass(p: &Player) -> f32 {
        (p.kit.mutation_hp
            + p.kit.mutation_damage
            + p.kit.mutation_rate
            + p.kit.armor
            + p.kit.regen
            + p.kit.mutation_haste)
            / 0.002
            + p.kit.speed / 0.001
    }

    #[test]
    fn actual_experimental_syringes_mutate_all_seven_player_stats_and_only_available_enemy_stats() {
        let mut g = patcher_fixture();
        let ally = g.players.get_mut(&1).unwrap();
        ally.x = 1850.;
        ally.y = 2050.;
        let before = (
            ally.max_hp,
            ally.offense(false).ordinary,
            ally.rate(),
            ally.armor(),
            ally.recovery(),
            ally.ability_ticks(false),
            ally.speed(0),
        );
        drug_target(&mut g, "reptiloid");
        for k in 0..100 {
            let time = 1 + k * HZ;
            let p = g.players.get_mut(&8).unwrap();
            p.prime_test_experiment(time + HZ);
            p.ammo = 30;
            p.reload = 0;
            g.enemies[0].hp = 1000.;
            injection(&mut g, time);
        }
        let p = &g.players[&1];
        assert_eq!(p.kit.mutations, 100);
        assert!((positive_mass(p) - 100.).abs() < 0.01);
        assert!(p.max_hp > before.0);
        assert!(p.offense(false).ordinary > before.1);
        assert!(p.rate() > before.2);
        assert!(p.armor() > before.3);
        assert!(p.recovery() > before.4);
        assert!(p.ability_ticks(false) < before.5);
        assert!(p.speed(g.tick) > before.6);
        let c = &g.enemies[0].condition;
        assert_eq!(c.mutations, 100);
        let losses = c.mutation_losses();
        assert!(losses[..3].iter().all(|&v| v > 0.));
        assert_eq!(losses[3..], [0., 0.]);
        assert!(c.mutation_damage() < 1.);
        assert!(c.interval(g.tick, 100) > 100);
        assert!(c.mobility(g.tick) < 1.);
        // Dose is not a mutation multiplier and ordinary expiration cannot undo it.
        g.players
            .get_mut(&1)
            .unwrap()
            .expire_drugs(g.tick + 100 * HZ);
        assert!((positive_mass(&g.players[&1]) - 100.).abs() < 0.01);
        assert_eq!(g.enemies[0].condition.mutation_losses(), losses);
    }

    #[test]
    fn patcher_wave_mutation_strength_and_distinct_selection_change_real_permanent_contributions() {
        fn scene(cards: &[(u32, u32)], legend: u32) -> (f32, u32, [f32; 5], u32) {
            let mut g = patcher_fixture();
            for &(id, rank) in cards {
                patcher_card(&mut g, id, rank);
            }
            if legend != 0 {
                g.lab_level(1, 8, &format!("patcher.boss.{legend:03}"), 1, true)
                    .unwrap();
            }
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            drug_target(&mut g, "infinity");
            g.enemies[0].motion.armor = Some(40.);
            g.players.get_mut(&8).unwrap().prime_test_experiment(2 * HZ);
            injection(&mut g, 1);
            let ally = &g.players[&1];
            let c = &g.enemies[0].condition;
            (
                positive_mass(ally),
                ally.kit.mutations,
                c.mutation_losses(),
                c.mutations,
            )
        }
        let baseline = scene(&[], 0);
        assert!((baseline.0 - 1.).abs() < 0.001);
        assert_eq!((baseline.1, baseline.3), (1, 1));
        assert_eq!(baseline.2.iter().filter(|v| **v > 0.).count(), 1);
        for (card, rank, positive, negative) in [
            (77, 3, 1.75, 1.),
            (78, 3, 1., 1.75),
            (83, 1, 2., 1.),
            (84, 1, 1., 2.),
            (108, 1, 0.5, 3.),
            (109, 1, 3., 0.5),
        ] {
            let active = scene(&[(card, rank)], 0);
            assert!((active.0 - positive).abs() < 0.001);
            for (base, changed) in baseline.2.into_iter().zip(active.2) {
                assert!((base * negative - changed).abs() < 0.0001);
            }
        }
        let dual = scene(&[(85, 1)], 0);
        assert_eq!((dual.1, dual.3), (2, 2));
        assert_eq!(dual.2.iter().filter(|v| **v > 0.).count(), 2);
        assert!((dual.0 - 2.).abs() < 0.001);
        let extra = scene(&[(80, 5)], 0);
        assert_eq!((extra.1, extra.3), (2, 2));
        let perfect = scene(&[], 15);
        assert_eq!((perfect.1, perfect.3), (2, 1));
        assert!((perfect.0 - 4.).abs() < 0.001);
        let catastrophe = scene(&[], 14);
        assert_eq!(catastrophe.3, 1);
        for (i, loss) in catastrophe.2.into_iter().enumerate() {
            assert!((loss - if i >= 3 { 0.02 } else { 0.01 }).abs() < 0.0001);
        }
        let capped = scene(&[(78, 1000)], 14);
        assert_eq!(capped.2, [0.8, 0.75, 0.75, 1., 1.]);
    }

    #[test]
    fn patcher_wave_adaptive_formula_uses_actual_prior_enemy_mutation_in_next_real_injection() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 27, 1);
            patcher_card(&mut g, 75, u32::from(learned));
            drug_target(&mut g, "reptiloid");
            g.players.get_mut(&8).unwrap().prime_test_experiment(HZ);
            injection(&mut g, 1);
            assert_eq!(g.enemies[0].condition.mutations, 1);
            g.enemies[0].hp = 1000.;
            g.players.get_mut(&8).unwrap().kit.active = 0;
            injection(&mut g, 1 + HZ);
            let mult = if learned { 1.01 } else { 1. };
            assert!((1000. - g.enemies[0].hp - 9. * (1. + 0.1 * mult)).abs() < 0.001);
            assert_eq!(g.enemies[0].condition.mutations, 1);
        }
    }

    #[test]
    fn patcher_legend_mutation_inheritance_preserves_calculated_losses_without_copying() {
        let mut g = patcher_fixture();
        g.lab_level(1, 8, "patcher.boss.013", 1, true).unwrap();
        g.lab_level(1, 8, "patcher.boss.014", 1, true).unwrap();
        drug_target(&mut g, "infinity");
        g.enemies[0].motion.armor = Some(40.);
        for x in [2010., 2100.] {
            g.spawn("reptiloid", [x, 2050.]).unwrap();
        }
        g.enemies[2].boss = true;
        g.players.get_mut(&8).unwrap().prime_test_experiment(HZ);
        injection(&mut g, 1);
        let count = g.enemies[0].condition.mutations;
        let losses = g.enemies[0].condition.mutation_losses();
        assert_eq!(count, 1);
        assert!(losses.iter().all(|&loss| loss > 0.));
        g.enemies[0].hp = 0.;
        for _ in 0..2 {
            g.transfer_mutations();
            assert_eq!(g.enemies[0].condition.mutations, 0);
            assert_eq!(g.enemies[1].condition.mutations, 0);
            assert_eq!(g.enemies[2].condition.mutations, count);
            assert_eq!(g.enemies[2].condition.mutation_losses(), losses);
        }
    }

    #[test]
    fn actual_antidote_inheritance_teacher_cycle_and_rewind_preserve_mutations() {
        let mut g = patcher_fixture();
        for id in [12, 87, 90, 91, 93] {
            patcher_card(&mut g, id, 1);
        }
        for card in [13, 14] {
            g.lab_level(1, 8, &format!("patcher.boss.{card:03}"), 1, true)
                .unwrap();
        }
        let p = g.players.get_mut(&1).unwrap();
        (p.x, p.y, p.hp) = (1850., 2050., 50.);
        p.stats.slow_until = 10 * HZ;
        let p = g.players.get_mut(&8).unwrap();
        p.hp = 80.;
        p.secondary = true;
        let donor = drug_target(&mut g, "infinity");
        g.enemies[0].motion.armor = Some(40.);
        g.spawn("reptiloid", [1980., 2050.]).unwrap();
        g.wave = 4;
        g.wave_start = 0;
        g.spawn_profile(0, [2100., 2050.]);
        let boss = g.enemies[2].id;
        injection(&mut g, 1);
        assert_eq!(g.enemies[0].id, donor);
        assert_eq!(g.enemies[0].condition.mutations, 1);
        let losses = g.enemies[0].condition.mutation_losses();
        assert!(losses.iter().all(|&loss| loss > 0.));
        assert_eq!(g.players[&1].stats.slow_until, 0);
        assert_eq!(g.players[&1].kit.mutations, 2);
        assert_eq!(g.players[&8].kit.mutations, 1);
        let mass = positive_mass(&g.players[&8]);
        assert!((mass - 1.).abs() < 0.001);
        let p = g.players.get_mut(&8).unwrap();
        assert_eq!(p.ammo, 30);
        assert_eq!(p.clinic.alt_ammo, 29);
        (p.x, p.y, p.hp) = (1900., 2050., 20.);
        p.stats.slow_until = 8 * HZ;
        g.enemies[0].impact(g.tick, 8, 100000., &mut g.journal);
        assert_eq!(g.enemies[0].hp, 0.);
        g.transfer_mutations();
        g.transfer_mutations();
        assert_eq!(g.enemies[0].condition.mutations, 0);
        assert_eq!(g.enemies[1].condition.mutations, 0);
        assert_eq!(g.enemies[2].id, boss);
        assert_eq!(g.enemies[2].condition.mutations, 1);
        assert_eq!(g.enemies[2].condition.mutation_losses(), losses);
        for t in HZ..=4 * HZ + 1 {
            g.tick = t;
            if matches!(t, 192 | 193) {
                g.campaign_attacks();
            }
            g.players.get_mut(&8).unwrap().shift = t == 4 * HZ + 1;
            g.patcher();
            g.transfer_mutations();
            assert_eq!(g.enemies[2].id, boss);
            assert_eq!(g.enemies[2].condition.mutations, 1);
            assert_eq!(g.enemies[2].condition.mutation_losses(), losses);
        }
        assert!(
            g.journal
                .events
                .iter()
                .any(|e| e.kind == "formation" && e.actor == boss && e.amount == 1.)
        );
        let p = &g.players[&8];
        assert_eq!((p.x, p.y, p.hp, p.ammo), (1800., 2050., 56., 30));
        assert_eq!(p.stats.slow_until, 0);
        assert_eq!(p.kit.mutations, 1);
        assert_eq!(positive_mass(p), mass);
    }

    #[test]
    fn held_rmb_spends_only_experimental_magazine_and_never_combines_fire() {
        let mut g = patcher_fixture();
        let send = |g: &mut Game, seq, fire, secondary| {
            g.command(
                8,
                g.session,
                Command::Input {
                    seq,
                    dx: 0.,
                    dy: 0.,
                    angle: 0.,
                    cursor: 120.,
                    action: None,
                    fire,
                    reload: false,
                    interact: false,
                    shift: false,
                    secondary,
                },
            )
            .unwrap();
        };
        let p = g.players.get_mut(&8).unwrap();
        p.ammo = 7;
        p.control.cadence = 0.;
        let mut seq = 0;
        // Hold both physical buttons: only the experimental gun may fire.
        for t in 1..=40 {
            g.tick = t;
            seq += 1;
            send(&mut g, seq, true, true);
            g.patcher();
        }
        let p = &g.players[&8];
        let fired = p.control.syringes;
        assert!(fired > 1);
        assert_eq!(p.ammo, 7);
        assert_eq!(p.control.cadence, 0.);
        assert_eq!(p.clinic.alt_ammo, 30 - fired);
        assert_eq!(p.secondary_until, 1 + 12 * HZ);
        assert!(g.field.needles.iter().all(|n| n.experimental));
        g.field.needles.clear();
        // Releasing RMB returns immediately to the normal magazine, even
        // while the experimental magazine and its cooldown still exist.
        g.tick += 1;
        seq += 1;
        send(&mut g, seq, true, false);
        g.patcher();
        assert_eq!(g.field.needles.len(), 1);
        assert!(!g.field.needles[0].experimental);
        assert_eq!(g.players[&8].ammo, 6);
        assert_eq!(g.players[&8].clinic.alt_ammo, 30 - fired);
        // Exhausted experimental stock must not fall through to LMB.
        g.players.get_mut(&8).unwrap().clinic.alt_ammo = 0;
        let cadence = g.players[&8].control.cadence;
        g.field.needles.clear();
        for t in 50..=100 {
            g.tick = t;
            seq += 1;
            send(&mut g, seq, true, true);
            g.patcher();
        }
        assert!(g.field.needles.is_empty());
        assert_eq!(g.players[&8].ammo, 6);
        assert_eq!(g.players[&8].control.cadence, cadence);
        g.tick = 1 + 12 * HZ;
        seq += 1;
        send(&mut g, seq, true, true);
        g.patcher();
        assert_eq!(g.field.needles.len(), 1);
        assert!(g.field.needles[0].experimental);
        assert_eq!(g.players[&8].clinic.alt_ammo, 29);
        assert_eq!(g.players[&8].ammo, 6);
        assert_eq!(g.players[&8].control.cadence, cadence);
        g.players.get_mut(&8).unwrap().read_gauges(g.tick);
        assert_eq!(g.players[&8].gauges.experiment, Some([29, 30]));
    }

    #[test]
    fn suppression_blocks_held_rmb_without_falling_through_to_lmb() {
        let mut g = patcher_fixture();
        let p = g.players.get_mut(&8).unwrap();
        p.fire = true;
        p.clinic.alt_held = true;
        p.secondary = true;
        p.stats.suppressed_until = 5;
        g.tick = 1;
        g.abilities();
        g.patcher();
        assert!(g.field.needles.is_empty());
        assert_eq!(g.players[&8].ammo, 30);
        assert!(g.players[&8].clinic.alt_held);
        assert_eq!(g.players[&8].experiment_hud(g.tick), [0, 30]);
        g.tick = 5;
        g.abilities();
        g.patcher();
        assert_eq!(g.field.needles.len(), 1);
        assert!(g.field.needles[0].experimental);
        assert_eq!(g.players[&8].ammo, 30);
        assert_eq!(g.players[&8].experiment_hud(g.tick), [29, 30]);
    }

    #[test]
    fn loaded_experimental_rounds_survive_timer_and_normal_reload() {
        let mut g = patcher_fixture();
        let p = g.players.get_mut(&8).unwrap();
        p.ammo = 7;
        p.secondary = true;
        g.tick = 1;
        g.patcher();
        assert_eq!(g.players[&8].experiment_hud(g.tick), [29, 30]);
        assert_eq!(g.players[&8].ammo, 7);
        let activation = g.players[&8].kit.active;
        let cooldown = g.players[&8].secondary_until;
        g.tick = activation + 1;
        g.field.needles.clear();
        // LMB is ordinary even with a still-loaded experimental magazine.
        g.players.get_mut(&8).unwrap().control.press = true;
        g.patcher();
        assert!(!g.field.needles[0].experimental);
        assert_eq!(g.players[&8].ammo, 6);
        assert_eq!(g.players[&8].experiment_hud(g.tick), [29, 30]);
        let p = g.players.get_mut(&8).unwrap();
        p.control.press = false;
        p.start_patcher_reload(g.tick);
        let reload = p.reload;
        p.secondary = true;
        g.field.needles.clear();
        g.tick += 1;
        g.patcher();
        // RMB remains useful after the timer and during ordinary reload.
        assert!(g.field.needles[0].experimental);
        assert_eq!(g.players[&8].ammo, 6);
        assert_eq!(g.players[&8].reload, reload - 1);
        assert_eq!(g.players[&8].experiment_hud(g.tick), [28, 30]);
        for _ in 1..reload {
            g.tick += 1;
            g.patcher();
        }
        assert_eq!(g.players[&8].ammo, 30);
        assert_eq!(g.players[&8].experiment_hud(g.tick), [28, 30]);
        // A ready ability charge cannot replace a partly used magazine.
        g.field.needles.clear();
        g.tick = cooldown + 1;
        g.players.get_mut(&8).unwrap().secondary = true;
        g.patcher();
        assert_eq!(g.players[&8].experiment_hud(g.tick), [27, 30]);
        assert_eq!(g.players[&8].secondary_until, cooldown);
        assert!(g.field.needles[0].experimental);
    }

    #[test]
    fn patcher_wave_ability_reserves_match_real_casts_rewind_refund_and_hud() {
        for rank in 0..=3 {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 82, rank);
            patcher_card(&mut g, 92, rank);
            let start = 4 * HZ + 1;
            let (alt, shift) = (12 * HZ, 8 * HZ);
            let prepare_rewind = |g: &mut Game, t| {
                let p = g.players.get_mut(&8).unwrap();
                (p.x, p.y, p.hp) = (1900., 2050., 20.);
                p.control.history.clear();
                p.control.history.push_back((t - 4 * HZ, 1850., 2050., 80.));
                p.clinic.snapshots.clear();
                p.shift = true;
            };
            g.tick = start - 1;
            g.players.get_mut(&8).unwrap().shift = true;
            g.patcher();
            assert!(g.players[&8].clinic.shifts.is_empty());
            for offset in 0..=rank + 1 {
                let t = start + offset;
                prepare_rewind(&mut g, t);
                // Spend the current magazine before requesting its reserve.
                g.players.get_mut(&8).unwrap().clinic.alt_ammo = 0;
                g.players.get_mut(&8).unwrap().secondary = true;
                g.tick = t;
                g.patcher();
                let p = g.players.get_mut(&8).unwrap();
                let casts = (offset + 1).min(rank + 1);
                assert_eq!(p.kit.active, start + casts - 1 + 6 * HZ);
                assert_eq!(p.x, if offset <= rank { 1850. } else { 1900. });
                assert_eq!(p.hp, if offset <= rank { 56. } else { 20. });
                p.read_gauges(t);
                if rank > 0 {
                    let stock = [rank + 1 - casts, rank + 1];
                    assert_eq!(p.gauges.alt_stock, Some(stock));
                    assert_eq!(p.gauges.shift_stock, Some(stock));
                    assert_eq!(p.gauges.alt[1], start + alt);
                    assert_eq!(p.gauges.shift[1], start + shift);
                    for (cd, bars) in [(alt, &p.gauges.alt_bars), (shift, &p.gauges.shift_bars)] {
                        assert_eq!(bars.len(), casts as usize);
                        for (i, bar) in bars.iter().enumerate() {
                            let cast = start + i as u32;
                            assert_eq!(*bar, [cast, cast + cd]);
                        }
                    }
                }
            }
            let p = g.players.get_mut(&8).unwrap();
            let now = start + rank + 1;
            assert_eq!(p.clinic.alts.len(), (rank + 1) as usize);
            assert_eq!(p.clinic.shifts.len(), (rank + 1) as usize);
            p.refund_clinic_ability(now, false, HZ);
            p.refund_clinic_ability(now, true, HZ);
            assert_eq!(p.clinic.alts[0], start + alt - HZ);
            assert_eq!(p.clinic.shifts[0], start + shift - HZ);
            if rank > 0 {
                assert_eq!(p.clinic.alts[1], start + alt + 1);
                assert_eq!(p.clinic.shifts[1], start + shift + 1);
            }
            let t = start + shift - HZ;
            g.tick = t;
            prepare_rewind(&mut g, t);
            g.patcher();
            assert_eq!(g.players[&8].x, 1850.);
            let t = start + alt - HZ;
            g.tick = t;
            g.players.get_mut(&8).unwrap().clinic.alt_ammo = 0;
            g.players.get_mut(&8).unwrap().secondary = true;
            g.patcher();
            assert_eq!(g.players[&8].kit.active, t + 6 * HZ);
        }
    }

    #[test]
    fn patcher_wave_experiment_duration_volley_and_resistance_use_real_hits_and_ammo() {
        for rank in [0, 1, 3, 5] {
            let mut g = patcher_fixture();
            for id in [76, 79, 81] {
                patcher_card(&mut g, id, rank);
            }
            g.players.get_mut(&8).unwrap().secondary = true;
            g.tick = 1;
            g.patcher();
            g.field.needles.clear();
            g.spawn("reptiloid", [1810., 2050.]).unwrap();
            g.enemies[0].hp = 1000.;
            let expiry = 1 + (6 + rank) * HZ;
            assert_eq!(g.players[&8].kit.active, expiry);
            let armor = g.players[&8].armor();
            let p = g.players.get_mut(&8).unwrap();
            p.protection.immune_until = 0;
            let before = p.hp;
            p.hit(expiry - 1, 10.);
            assert!(
                (before - p.hp - 1000. / (100. + armor) * (1. - 0.1 * rank as f32)).abs() < 0.001
            );
            // Fire during the timed bonus; remaining stored rounds
            // survive its expiration and are independent of normal ammo.
            g.players.get_mut(&8).unwrap().secondary = true;
            g.tick = expiry - 1;
            g.patcher();
            assert_eq!(g.players[&8].ammo, 30);
            assert_eq!(
                g.players[&8].clinic.alt_ammo,
                30 + 5 * rank - 2 * (rank + 1)
            );
            for t in expiry..expiry - 1 + HZ {
                g.tick = t;
                g.patcher();
            }
            assert_eq!(
                g.players[&8].clinic.alt_ammo,
                30 + 5 * rank - 2 * (rank + 1)
            );
            assert_eq!(g.enemies[0].hp, 1000. - 9. * (rank + 1) as f32);
            assert_eq!(g.enemies[0].condition.mutations, rank + 1);
            let p = g.players.get_mut(&8).unwrap();
            let before = p.hp;
            p.hit(expiry + HZ, 10.);
            let armor = p.armor();
            assert!((before - p.hp - 1000. / (100. + armor)).abs() < 0.001);
            let hp = g.enemies[0].hp;
            injection(&mut g, expiry + HZ);
            assert_eq!(g.players[&8].ammo, 29);
            assert_eq!(
                g.players[&8].clinic.alt_ammo,
                30 + 5 * rank - 2 * (rank + 1)
            );
            assert_eq!(g.enemies[0].hp, hp - 9.);
            assert_eq!(g.enemies[0].condition.mutations, rank + 1);
        }
    }

    #[test]
    fn patcher_wave_activation_mutates_self_and_only_living_team_members() {
        for (personal, group) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 86, u32::from(personal));
            patcher_card(&mut g, 87, u32::from(group));
            g.players.get_mut(&2).unwrap().hp = 0.;
            g.players.get_mut(&8).unwrap().secondary = true;
            g.tick = 1;
            g.patcher();
            for (&id, p) in &g.players {
                let count = if id == 2 {
                    0
                } else {
                    u32::from(group) + if id == 8 && personal { 3 } else { 0 }
                };
                assert_eq!(p.kit.mutations, count);
                assert!((positive_mass(p) - count as f32).abs() < 0.001);
            }
            g.tick += 1;
            g.patcher();
            assert_eq!(
                g.players[&8].kit.mutations,
                3 * u32::from(personal) + u32::from(group)
            );
        }
    }

    #[test]
    fn patcher_wave_rewind_depth_and_recovered_fraction_follow_actual_history() {
        for (fraction, depth) in [(0, 0), (1, 1), (4, 5)] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 88, fraction);
            patcher_card(&mut g, 89, depth);
            let target = 1 + (4 + depth) * HZ;
            for t in 1..=target {
                let p = g.players.get_mut(&8).unwrap();
                (p.x, p.y, p.hp) = if t == 1 {
                    (1850., 2050., 90.)
                } else {
                    (1900., 2050., 20.)
                };
                p.shift = t == target;
                g.tick = t;
                g.patcher();
            }
            let p = &g.players[&8];
            assert_eq!((p.x, p.y), (1850., 2050.));
            assert!((p.hp - 20. - 70. * (0.6 + 0.1 * fraction as f32).min(1.)).abs() < 0.001);
            assert_eq!(p.shift_until, target + 8 * HZ);
        }
    }

    #[test]
    fn patcher_wave_rewind_cleans_and_restores_actual_historical_drugs_and_magazine() {
        for (clean, tonic, ammo) in [(false, false, false), (true, true, true)] {
            let mut g = patcher_fixture();
            for (id, learned) in [(90, clean), (91, tonic), (93, ammo)] {
                patcher_card(&mut g, id, u32::from(learned));
            }
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp, p.ammo) = (1850., 2050., 80., 20);
            let f = Formula::mix(p, 1.);
            let mut f = f;
            f.tonic.armor = 8.;
            f.duration = 2 * HZ;
            p.medicate(1, f);
            g.tick = 1;
            g.patcher();
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp, p.ammo) = (1900., 2050., 20., 5);
            p.stats.tonic = Default::default();
            p.stats.slow_until = 10 * HZ;
            p.stats.dough_until = 10 * HZ;
            p.stats.suppressed_until = 10 * HZ;
            p.stats.rooted_until = 10 * HZ;
            p.stats.marked_until = 10 * HZ;
            p.stats.vulnerable_until = 10 * HZ;
            p.stats.vulnerability = 0.25;
            for t in 2..=4 * HZ + 1 {
                g.tick = t;
                g.players.get_mut(&8).unwrap().shift = t == 4 * HZ + 1;
                g.patcher();
            }
            let p = &g.players[&8];
            assert_eq!(p.ammo, if ammo { 20 } else { 5 });
            assert_eq!(p.stats.tonic.armor, if tonic { 8. } else { 0. });
            assert_eq!(
                p.stats.tonic.expires[2],
                if tonic { g.tick + 2 * HZ } else { 0 }
            );
            let expected = if clean { 0 } else { 10 * HZ };
            assert_eq!(
                [
                    p.stats.slow_until,
                    p.stats.dough_until,
                    p.stats.suppressed_until,
                    p.stats.rooted_until,
                    p.stats.marked_until,
                    p.stats.vulnerable_until
                ],
                [expected; 6]
            );
            assert_eq!(p.stats.vulnerability, if clean { 0. } else { 0.25 });
        }
    }

    #[test]
    fn patcher_wave_rewind_reinjection_and_remnant_give_real_drugs_at_correct_positions() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            for id in [9, 10, 11, 16, 27] {
                patcher_card(&mut g, id, 1);
            }
            for id in [94, 95] {
                patcher_card(&mut g, id, u32::from(learned));
            }
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp) = (1700., 2050., 80.);
            g.tick = 1;
            g.patcher();
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp) = (1900., 2050., 20.);
            let max = p.max_hp as f32;
            let ally = g.players.get_mut(&1).unwrap();
            (ally.x, ally.y, ally.hp) = (1900., 2100., 20.);
            g.spawn("reptiloid", [1900., 2110.]).unwrap();
            g.enemies[0].hp = 1000.;
            for t in 2..=4 * HZ + 1 {
                g.tick = t;
                g.players.get_mut(&8).unwrap().shift = t == 4 * HZ + 1;
                g.patcher();
            }
            let p = &g.players[&8];
            assert_eq!((p.x, p.y), (1700., 2050.));
            let expected = 56. + if learned { 0.2 * (max - 56.) } else { 0. };
            assert!((p.hp - expected).abs() < 0.001);
            assert_eq!(p.stats.tonic.armor, if learned { 6. } else { 0. });
            assert_eq!(p.stats.tonic.regen, if learned { 2. } else { 0. });
            assert_eq!(p.protection.shield, if learned { 15. } else { 0. });
            assert_eq!(g.field.clouds.len(), usize::from(learned));
            if learned {
                assert_eq!(g.field.clouds[0].pos, [1900., 2050.]);
            }
            assert!(g.players[&1].hp > 20. || !learned);
            assert!(
                (g.players[&1].stats.tonic.armor - if learned { 3.6 } else { 0. }).abs() < 0.001
            );
            assert_eq!(g.enemies[0].hp, 1000.);
            let expected = if learned { 10.6 } else { 10. };
            g.enemies[0].impact(g.tick, 8, 10., &mut g.journal);
            assert!((1000. - g.enemies[0].hp - expected).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_wave_damage_healing_and_magazine_tradeoffs_change_actual_needle_hits() {
        for (card, damage, heal, negative, magazine) in [
            (0, 9., 4., 1., 30),
            (96, 18., 2., 1., 30),
            (97, 6.3, 8., 1., 30),
            (101, 9., 2., 2., 30),
            (102, 22.5, 4., 1., 15),
        ] {
            let mut g = patcher_fixture();
            if card != 0 {
                patcher_card(&mut g, card, 1);
            }
            patcher_card(&mut g, 27, 1);
            let ally = g.players.get_mut(&1).unwrap();
            (ally.x, ally.y, ally.hp) = (1850., 2050., 20.);
            drug_target(&mut g, "reptiloid");
            assert_eq!(g.players[&8].magazine(), magazine);
            assert_eq!(g.players[&8].ammo, magazine);
            injection(&mut g, 1);
            assert!((g.players[&1].hp - 20. - heal).abs() < 0.001);
            assert!((1000. - g.enemies[0].hp - damage * (1. + 0.1 * negative)).abs() < 0.001);
            assert_eq!(g.players[&8].ammo, magazine - 1);
        }
    }

    #[test]
    fn patcher_wave_cadence_and_formula_tradeoffs_change_real_rates_strength_and_expiry() {
        for (card, strength, rate, positive_duration) in [
            (0, 1., 5., 6 * HZ),
            (98, 0.75, 8., 6 * HZ),
            (99, 2., 3.5, 6 * HZ),
            (100, 3., 5., 3 * HZ),
        ] {
            let mut g = patcher_fixture();
            if card != 0 {
                patcher_card(&mut g, card, 1);
            }
            patcher_card(&mut g, 10, 1);
            patcher_card(&mut g, 27, 1);
            let ally = g.players.get_mut(&1).unwrap();
            (ally.x, ally.y, ally.hp) = (1850., 2050., 20.);
            let armor = ally.armor();
            drug_target(&mut g, "reptiloid");
            g.players.get_mut(&8).unwrap().fire = true;
            let mut times = Vec::new();
            for t in 1..=32 {
                g.tick = t;
                g.patcher();
                if g.players[&8].control.syringes as usize > times.len() {
                    times.push(t);
                }
                if times.len() == 2 {
                    g.players.get_mut(&8).unwrap().fire = false;
                    break;
                }
            }
            assert_eq!(times, [1, (1e-6_f64 + HZ as f64 / rate).ceil() as u32]);
            for _ in 0..24 {
                g.tick += 1;
                g.patcher();
            }
            let p = g.players.get_mut(&1).unwrap();
            assert!((p.armor() - armor - 6. * strength).abs() < 0.001);
            assert_eq!(p.hp, 28.);
            let expires = p.stats.tonic.expires[2];
            assert!((times[1]..=times[1] + 8).contains(&(expires - positive_duration)));
            let negative = if card == 100 { 1. } else { strength };
            assert!((1000. - g.enemies[0].hp - 18. * (1. + 0.1 * negative)).abs() < 0.001);
            assert_eq!(g.players[&8].ammo, 28);
            let p = g.players.get_mut(&1).unwrap();
            p.expire_drugs(expires);
            assert_eq!(p.armor(), armor);
        }
    }

    #[test]
    fn patcher_wave_friendly_fire_is_a_real_hostile_round_but_experiment_is_safe() {
        for experimental in [false, true] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 103, 1);
            let p = g.players.get_mut(&1).unwrap();
            (p.x, p.y, p.hp) = (1850., 2050., 50.);
            p.protection.immune_until = 0;
            let armor = p.armor();
            drug_target(&mut g, "reptiloid");
            if experimental {
                g.players.get_mut(&8).unwrap().secondary = true;
            }
            g.players.get_mut(&8).unwrap().control.press = true;
            g.tick = 1;
            g.patcher();
            let shot = serde_json::to_value(&g.field.needles[0]).unwrap();
            assert_eq!(shot["experimental"], experimental);
            assert_eq!(shot["hostile"].as_bool().unwrap_or(false), !experimental);
            g.players.get_mut(&8).unwrap().control.press = false;
            for t in 2..=HZ {
                g.tick = t;
                g.patcher();
            }
            let p = &g.players[&1];
            let expected = if experimental {
                54.
            } else {
                50. - 1800. / (100. + armor)
            };
            assert!((p.hp - expected).abs() < 0.001);
            assert_eq!(g.enemies[0].hp, 982.);
            assert_eq!(p.kit.mutations, u32::from(experimental));
        }
    }

    #[test]
    fn hostile_and_experimental_needles_leave_only_safe_ally_cloud_pulses() {
        for (experimental, medical) in [(false, false), (false, true), (true, false), (true, true)]
        {
            let mut g = patcher_fixture();
            for id in [17, 27, 43, 103] {
                patcher_card(&mut g, id, 1);
            }
            patcher_card(&mut g, 46, u32::from(medical));
            let p = g.players.get_mut(&1).unwrap();
            (p.x, p.y, p.hp) = (1850., 2050., 50.);
            p.protection.immune_until = 0;
            let armor = p.armor();
            let p = g.players.get_mut(&2).unwrap();
            (p.x, p.y, p.hp) = (1900., 2110., 20.);
            drug_target(&mut g, "reptiloid");
            g.spawn("reptiloid", [1900., 2110.]).unwrap();
            g.enemies[1].hp = 1000.;
            g.enemies[1].max_hp = 1000.;
            if experimental {
                g.players.get_mut(&8).unwrap().secondary = true;
            }
            injection(&mut g, 1);
            assert_eq!(g.field.clouds.len(), 1);
            let end = g.field.clouds[0].until;
            while g.tick < end {
                g.tick += 1;
                g.patcher();
            }
            assert!(g.field.clouds.is_empty());
            let heal = if medical { 14.4 } else { 0. };
            let direct = if experimental {
                54.
            } else {
                50. - 1800. / (100. + armor)
            };
            assert!((g.players[&1].hp - direct - heal).abs() < 0.001);
            assert!((g.players[&2].hp - 20. - heal).abs() < 0.001);
            assert_eq!(g.players[&1].kit.mutations, u32::from(experimental));
            assert_eq!(g.players[&2].kit.mutations, 0);
            // W027 is applied before the same direct enemy impact.
            assert!((g.enemies[0].hp - 980.2).abs() < 0.001);
            assert_eq!(g.enemies[1].hp, 1000.);
            assert_eq!(g.players[&8].ammo, if experimental { 30 } else { 29 });
        }
    }

    #[test]
    fn patcher_wave_short_experiment_uses_actual_reduced_duration_and_cooldown() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 106, u32::from(learned));
            g.players.get_mut(&8).unwrap().secondary = true;
            g.tick = 1;
            g.patcher();
            let cd = if learned { 6 * HZ } else { 12 * HZ };
            let duration = if learned { 6 * HZ * 3 / 5 } else { 6 * HZ };
            assert_eq!(g.players[&8].kit.active, 1 + duration);
            assert_eq!(g.players[&8].secondary_until, 1 + cd);
            g.players.get_mut(&8).unwrap().clinic.alt_ammo = 0;
            g.tick = cd;
            g.players.get_mut(&8).unwrap().secondary = true;
            g.patcher();
            assert_eq!(g.players[&8].kit.active, 1 + duration);
            g.tick = cd + 1;
            g.players.get_mut(&8).unwrap().secondary = true;
            g.patcher();
            assert_eq!(g.players[&8].kit.active, cd + 1 + duration);
        }
    }

    fn legend(g: &mut Game, id: u32, learned: bool) {
        if learned {
            g.lab_level(1, 8, &format!("patcher.boss.{id:03}"), 1, true)
                .unwrap();
        }
    }

    #[test]
    fn patcher_legend_universal_preparations_strengthen_actual_ally_enemy_and_virus_hits() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            for id in [10, 17, 24, 27, 54] {
                patcher_card(&mut g, id, 1);
            }
            legend(&mut g, 1, learned);
            let ally = g.players.get_mut(&1).unwrap();
            (ally.x, ally.y, ally.hp) = (1850., 2050., 20.);
            drug_target(&mut g, "reptiloid");
            injection(&mut g, 1);
            let amp = if learned { 1.4 } else { 1. };
            assert!((g.players[&1].stats.tonic.armor - 6. * amp).abs() < 0.001);
            assert!((g.players[&1].stats.tonic.damage - 0.1 * amp).abs() < 0.001);
            assert_eq!(g.field.outbreaks.len(), 1);
            assert!((1000. - g.enemies[0].hp - (9. + 2. * amp) * (1. + 0.1 * amp)).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_legend_collective_vaccination_shares_real_drugs_not_mutations_and_boosts_fifth_hit()
    {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            legend(&mut g, 2, learned);
            patcher_card(&mut g, 10, 1);
            for (id, y) in [(1, 2050.), (2, 2110.)] {
                let p = g.players.get_mut(&id).unwrap();
                (p.x, p.y, p.hp) = (1850., y, 20.);
            }
            g.players.get_mut(&8).unwrap().secondary = true;
            injection(&mut g, 1);
            assert_eq!(g.players[&1].hp, 24.);
            assert_eq!(g.players[&1].kit.mutations, 1);
            assert_eq!(g.players[&2].hp, if learned { 24. } else { 20. });
            assert_eq!(
                g.players[&2].stats.tonic.armor,
                if learned { 6. } else { 0. }
            );
            assert_eq!(g.players[&2].kit.mutations, 0);
            let mut g = patcher_fixture();
            legend(&mut g, 2, learned);
            patcher_card(&mut g, 10, 1);
            drug_target(&mut g, "reptiloid");
            for k in 0..5 {
                g.players.get_mut(&8).unwrap().hp = 20.;
                injection(&mut g, 1 + k * HZ);
                let amp = if learned { 1.3 } else { 1. };
                let expected = 20. + if k == 4 { 4. * amp } else { 0. };
                assert!((g.players[&8].hp - expected).abs() < 0.001);
                assert!(
                    (g.players[&8].stats.tonic.armor - if k == 4 { 6. * amp } else { 0. }).abs()
                        < 0.001
                );
            }
        }
    }

    #[test]
    fn patcher_legend_adaptive_medicine_multiplies_actual_missing_hp_healing() {
        for learned in [false, true] {
            for serum in [false, true] {
                let mut g = patcher_fixture();
                legend(&mut g, 4, learned);
                patcher_card(&mut g, 16, u32::from(serum));
                let p = g.players.get_mut(&1).unwrap();
                (p.x, p.y, p.hp) = (1850., 2050., 20.);
                injection(&mut g, 1);
                let raw = 4. + if serum { 16. } else { 0. };
                let expected = 20. + raw * if learned { 2.6 } else { 1. };
                assert!((g.players[&1].hp - expected).abs() < 0.001);
            }
        }
    }

    #[test]
    fn patcher_legend_emergency_version_uses_real_lethal_hit_and_only_valid_history() {
        for (learned, valid) in [(false, true), (true, false), (true, true)] {
            let mut g = patcher_fixture();
            legend(&mut g, 5, learned);
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp) = (1850., 2050., 80.);
            for t in 1..=4 * HZ + 1 {
                g.tick = t;
                if t > 1 {
                    let p = g.players.get_mut(&8).unwrap();
                    (p.x, p.y, p.hp) = (1900., 2050., 20.);
                }
                g.patcher();
            }
            let p = g.players.get_mut(&8).unwrap();
            if !valid {
                p.kit.anchor = None;
            }
            p.protection.immune_until = 0;
            p.hit(g.tick, 1000.);
            if learned && valid {
                assert_eq!((p.x, p.y, p.hp), (1850., 2050., 48.));
                assert_eq!(p.shift_until, g.tick + 8 * HZ);
                assert_eq!(p.downed_until, 0);
            } else {
                assert_eq!(p.hp, 0.);
                assert!(p.downed_until > g.tick);
                assert!(p.clinic.shifts.is_empty());
            }
        }
    }

    #[test]
    fn patcher_legend_self_improvement_rolls_for_each_actual_negative_mutation() {
        for (learned, dual) in [(false, false), (true, false), (true, true)] {
            let mut g = patcher_fixture();
            legend(&mut g, 6, learned);
            patcher_card(&mut g, 85, u32::from(dual));
            drug_target(&mut g, "reptiloid");
            for k in 0..400 {
                let t = 1 + k * HZ;
                let p = g.players.get_mut(&8).unwrap();
                p.prime_test_experiment(t + HZ);
                p.kit.hits = 0;
                p.ammo = 30;
                p.reload = 0;
                g.enemies[0].hp = 1000.;
                injection(&mut g, t);
            }
            let count = g.enemies[0].condition.mutations;
            assert_eq!(count, if dual { 800 } else { 400 });
            let returned = g.players[&8].kit.mutations / if dual { 2 } else { 1 };
            assert_eq!(
                g.players[&8].kit.mutations,
                returned * if dual { 2 } else { 1 }
            );
            if learned {
                assert!((returned as f32 / count as f32 - 0.25).abs() < 0.07);
            } else {
                assert_eq!(returned, 0);
            }
        }
    }

    #[test]
    fn patcher_legend_catalyst_scales_actual_reaction_shield_regen_and_direct_damage() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            legend(&mut g, 7, learned);
            for id in [9, 10, 17, 18, 24, 25, 35, 36] {
                patcher_card(&mut g, id, 1);
            }
            let p = g.players.get_mut(&1).unwrap();
            (p.x, p.y, p.hp) = (1850., 2050., 20.);
            drug_target(&mut g, "reptiloid");
            injection(&mut g, 1);
            assert_eq!(
                g.players[&1].stats.tonic.regen,
                if learned { 8. } else { 4. }
            );
            assert_eq!(
                g.players[&1].protection.shield,
                if learned { 30. } else { 10. }
            );
            assert!((1000. - g.enemies[0].hp - if learned { 14.4 } else { 9. }).abs() < 0.001);
        }
    }

    #[test]
    fn patcher_legend_experiment_extension_counts_actual_independent_hits_not_pierced_targets() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            legend(&mut g, 8, learned);
            patcher_card(&mut g, 4, 1);
            patcher_card(&mut g, 76, 5);
            drug_target(&mut g, "reptiloid");
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.enemies[1].hp = 1000.;
            g.players.get_mut(&8).unwrap().secondary = true;
            for k in 0..10 {
                injection(&mut g, 1 + k * HZ);
                let expected = 1 + 11 * HZ + if learned { (k + 1) * HZ / 10 } else { 0 };
                assert_eq!(g.players[&8].kit.active, expected);
            }
            assert_eq!(g.players[&8].control.syringes, 10);
            // 11s = 55 rounds; ten independent shots spend 10.
            // Legendary extension grants 5 rounds (+0.1s per shot at 5/s).
            assert_eq!(g.players[&8].clinic.alt_ammo, if learned { 50 } else { 45 });
            assert_eq!(g.enemies[0].condition.mutations, 10);
            assert_eq!(g.enemies[1].condition.mutations, 10);
        }
    }

    #[test]
    fn patcher_legend_accumulated_vaccination_stacks_only_positive_temporary_drugs_to_cap() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            legend(&mut g, 9, learned);
            patcher_card(&mut g, 10, 1);
            patcher_card(&mut g, 27, 1);
            let p = g.players.get_mut(&1).unwrap();
            (p.x, p.y) = (1850., 2050.);
            drug_target(&mut g, "reptiloid");
            for k in 0..13 {
                g.enemies[0].hp = 1000.;
                injection(&mut g, 1 + k * HZ);
                let amp = if learned {
                    1. + 0.1 * k.min(10) as f32
                } else {
                    1.
                };
                assert!((g.players[&1].stats.tonic.armor - 6. * amp).abs() < 0.001);
                assert!((1000. - g.enemies[0].hp - 9.9).abs() < 0.001);
                assert_eq!(g.players[&1].kit.mutations, 0);
            }
            injection(&mut g, 20 * HZ);
            assert_eq!(g.players[&1].stats.tonic.armor, 6.);
        }
    }

    #[test]
    fn patcher_legend_perfect_version_restores_real_history_and_freely_activates_experiment() {
        for learned in [false, true] {
            let mut g = patcher_fixture();
            legend(&mut g, 10, learned);
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp, p.ammo) = (1850., 2050., 80., 20);
            let mut f = Formula::mix(p, 1.);
            f.tonic.armor = 8.;
            f.duration = 2 * HZ;
            p.medicate(1, f);
            g.tick = 1;
            p.secondary_until = 20 * HZ;
            g.patcher();
            let p = g.players.get_mut(&8).unwrap();
            (p.x, p.y, p.hp, p.ammo) = (1900., 2050., 20., 5);
            p.stats.tonic = Default::default();
            for t in 2..=4 * HZ + 1 {
                g.tick = t;
                g.players.get_mut(&8).unwrap().shift = t == 4 * HZ + 1;
                g.patcher();
            }
            let p = &g.players[&8];
            assert_eq!(p.hp, if learned { 80. } else { 56. });
            assert_eq!(p.ammo, if learned { 20 } else { 5 });
            assert_eq!(p.stats.tonic.armor, if learned { 8. } else { 0. });
            assert_eq!(p.kit.active, if learned { g.tick + 6 * HZ } else { 0 });
            assert_eq!(p.secondary_until, 20 * HZ);
            assert!(p.clinic.alts.is_empty());
        }
    }

    #[test]
    fn patcher_wave_salvo_and_penetration_spend_each_actual_needle() {
        for (card, extra) in [(1, 1), (2, 2), (3, 4)] {
            for rank in [0, 1, 7, 1000] {
                let mut g = patcher_fixture();
                patcher_card(&mut g, card, rank);
                g.spawn("reptiloid", [1810., 2050.]).unwrap();
                g.enemies[0].hp = 10000.;
                let count = (1 + extra * rank).min(30);
                injection(&mut g, 1);
                assert_eq!(g.players[&8].control.syringes, count);
                assert_eq!(g.players[&8].ammo, 30 - count);
                assert_eq!(10000. - g.enemies[0].hp, 9. * count as f32);
            }
        }

        for (rank, wall, phase) in [
            (0, false, false),
            (1, false, false),
            (3, false, false),
            (5, false, false),
            (0, true, false),
            (0, true, true),
            (3, true, true),
        ] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 4, rank);
            patcher_card(&mut g, 5, u32::from(phase));
            if wall {
                let c = g.map.cell;
                g.map.rects.push([1850. / c, 1800. / c, 20. / c, 500. / c]);
            }
            for i in 0..6 {
                g.spawn("reptiloid", [1900. + i as f32 * 60., 2050.])
                    .unwrap();
                g.enemies.last_mut().unwrap().hp = 10000.;
            }
            injection(&mut g, 1);
            let count = if !wall || phase { rank + 1 } else { 0 };
            for (i, e) in g.enemies.iter().enumerate() {
                let damage = if i < count as usize { 9. } else { 0. };
                assert_eq!(10000. - e.hp, damage);
            }
            assert_eq!(g.players[&8].ammo, 29);
        }
    }

    #[test]
    fn patcher_wave_ammo_chances_use_real_shots_and_empty_magazines() {
        for card in [6, 7] {
            for rank in [0, 1, 3, 5] {
                let mut g = patcher_fixture();
                patcher_card(&mut g, card, rank);
                let mut procs = 0;
                for i in 0..1000 {
                    let p = g.players.get_mut(&8).unwrap();
                    p.ammo = if card == 6 { 30 } else { 1 };
                    p.reload = 0;
                    p.control.press = true;
                    g.tick = 1 + i * 2 * HZ;
                    g.patcher();
                    let p = &g.players[&8];
                    assert_eq!(p.control.syringes, i + 1);
                    procs += usize::from(if card == 6 {
                        p.ammo == 30
                    } else {
                        p.reload == 0
                    });
                    if card == 7 {
                        assert_eq!(p.ammo, if p.reload == 0 { 30 } else { 0 });
                    }
                    g.field.needles.clear();
                }
                assert!((procs as f32 / 1000. - 0.1 * rank as f32).abs() < 0.05);
                if rank == 0 {
                    assert_eq!(procs, 0);
                }
            }
        }
    }

    #[test]
    fn patcher_wave_defensive_injections_change_actual_regen_armor_and_barrier() {
        for rank in [0, 1, 3, 5] {
            let mut g = patcher_fixture();
            for card in [9, 10, 11] {
                patcher_card(&mut g, card, rank);
            }
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            p.hp = 20.;
            let armor = p.armor();
            injection(&mut g, 1);
            let p = &g.players[&1];
            assert_eq!(p.hp, 24.);
            assert_eq!(p.protection.shield, 15. * rank as f32);
            assert!((p.armor() - armor - 6. * rank as f32).abs() < 0.001);
            while g.tick < 2 * HZ {
                g.step();
            }
            let p = g.players.get_mut(&1).unwrap();
            assert!((p.hp - 24. - REGEN[0] - 2. * rank as f32).abs() < 0.001);
            let before = p.hp;
            p.hit(2 * HZ + 1, 10.);
            if rank > 0 {
                let expected = 1000. / (100. + armor + 6. * rank as f32);
                assert_eq!(p.hp, before);
                assert!((p.protection.shield - 15. * rank as f32 + expected).abs() < 0.001);
            } else {
                assert!((before - p.hp - 1000. / (100. + armor)).abs() < 0.001);
            }
        }
    }

    #[test]
    fn patcher_wave_antidote_and_immunity_cure_and_shorten_actual_statuses() {
        for (cleanse, rank) in [(false, 0), (true, 0), (true, 1), (true, 2), (true, 3)] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, 12, u32::from(cleanse));
            patcher_card(&mut g, 13, rank);
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            p.hp = 20.;
            p.stats.slow_until = 5 * HZ;
            p.stats.dough_until = 5 * HZ;
            p.stats.suppressed_until = 5 * HZ;
            p.stats.rooted_until = 5 * HZ;
            p.kit.mutations = 3;
            injection(&mut g, 1);
            let p = &g.players[&1];
            for t in [
                p.stats.slow_until,
                p.stats.dough_until,
                p.stats.suppressed_until,
                p.stats.rooted_until,
            ] {
                assert_eq!(t, if cleanse { 0 } else { 5 * HZ });
            }
            assert_eq!(p.kit.mutations, 3);
            if cleanse {
                g.mode = Mode::Campaign;
                g.tick = HZ + 1;
                g.bullets.push(Bullet {
                    id: 10000,
                    owner: 999,
                    kind: "hostile",
                    x: p.x + 5.,
                    y: p.y,
                    r: 7.,
                    vx: -128.,
                    vy: 0.,
                    expires: 2 * HZ,
                    flight: Default::default(),
                    ignore: None,
                });
                g.projectiles();
                let duration = (2. * HZ as f32 * (1. - 0.3 * rank as f32).max(0.1)).round() as u32;
                assert_eq!(g.players[&1].stats.slow_until, HZ + 1 + duration);
            }
        }
    }

    #[test]
    fn patcher_wave_emergency_health_reserve_and_missing_hp_cooldown_are_actual() {
        for (card, initial, wanted) in [
            (0, 39., 43.),
            (14, 39., 47.),
            (14, 40., 44.),
            (15, 98., 100.),
            (16, 20., 40.),
        ] {
            let mut g = patcher_fixture();
            patcher_card(&mut g, card, u32::from(card > 0));
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            p.hp = initial;
            injection(&mut g, 1);
            assert_eq!(g.players[&1].hp, wanted);
            g.scoreboard();
            assert_eq!(
                g.players[&8].stats.score.healed,
                f64::from(wanted - initial)
            );
            g.scoreboard();
            assert_eq!(
                g.players[&8].stats.score.healed,
                f64::from(wanted - initial)
            );
            assert_eq!(
                g.players[&1].protection.shield,
                if card == 15 { 2. } else { 0. }
            );
            if card == 16 {
                g.players.get_mut(&1).unwrap().hp = 20.;
                injection(&mut g, 2 * HZ);
                assert_eq!(g.players[&1].hp, 24.);
                g.players.get_mut(&1).unwrap().hp = 20.;
                injection(&mut g, 6 * HZ);
                assert_eq!(g.players[&1].hp, 40.);
            }
        }
    }

    #[test]
    fn patcher_wave_stimulants_modify_real_hits_movement_cadence_and_recovery() {
        for (rank, enhanced, extended) in [
            (0, false, false),
            (1, false, false),
            (3, true, false),
            (5, true, true),
        ] {
            let mut g = patcher_fixture();
            for card in 17..=21 {
                patcher_card(&mut g, card, rank);
            }
            patcher_card(&mut g, 22, u32::from(enhanced));
            patcher_card(&mut g, 23, u32::from(extended));
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1850.;
            p.y = 2050.;
            p.hp = 20.;
            let p = g.players.get_mut(&6).unwrap();
            p.x = 1900.;
            p.y = 2050.;
            injection(&mut g, 1);
            let mult = rank as f32 * if enhanced { 1.5 } else { 1. };
            let now = HZ + 1;
            g.tick = now;
            g.before_combat();
            g.spawn("reptiloid", [2050., 2200.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].impact(now, 1, 10., &mut g.journal);
            assert!((10000. - g.enemies[0].hp - 10. * (1. + 0.1 * mult)).abs() < 0.001);

            let p = g.players.get_mut(&1).unwrap();
            let x = p.x;
            p.dir = [1., 0.];
            p.last_input = now;
            p.secondary = true;
            p.control.press = true;
            g.abilities();
            let p = g.players.get_mut(&1).unwrap();
            let speed_bonus = 0.1 * mult;
            let stride = SPEED[0] / HZ as f32 * (1. + 2. * speed_bonus / (2. + speed_bonus));
            assert!((p.x - x - stride).abs() < 0.001);
            let haste = 1. + 0.15 * mult;
            let alt = (10. * HZ as f32 / haste).ceil() as u32;
            assert_eq!(p.secondary_until, now + alt);
            p.dir = [0., 0.];
            assert_eq!(g.bullets.len(), 1);
            let rate = 8. * (1. + 0.1 * mult);
            let next_shot = (f64::from(now) - 1. + 1e-6 + HZ as f64 / rate as f64).ceil() as u32;
            for t in now + 1..=next_shot {
                g.tick = t;
                g.players.get_mut(&1).unwrap().last_input = t;
                g.abilities();
                assert_eq!(g.bullets.len(), if t < next_shot { 1 } else { 2 });
            }
            let p = g.players.get_mut(&1).unwrap();
            p.control.press = false;
            p.ammo = 1;
            p.control.cadence = 0.;
            p.control.press = true;
            g.tick += 1;
            p.last_input = g.tick;
            g.abilities();
            assert_eq!(g.players[&1].ammo, 0);
            let expected = (96. / haste).ceil() as u32;
            assert_eq!(g.players[&1].reload, expected);

            let p = g.players.get_mut(&6).unwrap();
            p.control.cursor = 100.;
            p.angle = 0.;
            p.control.press = true;
            g.tick += 1;
            g.squad();
            let due = g.tick + (20. * HZ as f32 / haste).ceil() as u32;
            assert_eq!(g.players[&6].charges, vec![due]);
            if rank > 0 {
                let p = g.players.get_mut(&1).unwrap();
                let end = p.stats.tonic.expires[3];
                let hit = end - if extended { 12 * HZ } else { 6 * HZ };
                assert!((1..=16).contains(&hit));
                p.expire_drugs(end - 1);
                assert!((p.stats.tonic.damage - 0.1 * mult).abs() < 0.001);
                p.expire_drugs(end);
                assert_eq!(p.stats.tonic.damage, 0.);
            }
        }
    }

    #[test]
    fn additive_drug_potency_and_multiplicative_dose() {
        let mut g = super::super::tests::room("campus", Mode::Sandbox, 8);
        for id in [
            "patcher.wave.009",
            "patcher.wave.018",
            "patcher.wave.022",
            "patcher.wave.098",
            "patcher.wave.099",
            "patcher.wave.100",
            "patcher.boss.001",
        ] {
            g.grant(1, 8, id.into()).unwrap();
        }
        let f = Formula::mix(&g.players[&8], 12.);
        // Two drug types, the special bonus applies only to the stimulant.
        assert!((f.tonic.rate - 0.1 * 12. * 3. * (1. + 0.1 + 1. + 0.5) * 0.75).abs() < 0.001);
        assert!((f.tonic.regen - 2. * 12. * 3. * (1. + 0.1 + 1.) * 0.75).abs() < 0.001);
    }
    #[test]
    fn separate_expiry_stacks_and_historical_merge() {
        let mut t = Tonic::default();
        let armor = Formula {
            duration: 6 * HZ,
            stacks: 2,
            tonic: Tonic {
                armor: 6.,
                ..Default::default()
            },
            ..Default::default()
        };
        let stim = Formula {
            duration: 4 * HZ,
            stacks: 2,
            tonic: Tonic {
                damage: 0.1,
                ..Default::default()
            },
            ..Default::default()
        };
        t.update(1, armor, 1.);
        t.update(1 + HZ, stim, 1.);
        let snapshot = t;
        assert_eq!((t.armor, t.damage), (6., 0.1));
        for n in 2..5 {
            t.update(1 + n * HZ, armor, 1.);
        }
        assert!((t.armor - 7.2).abs() < 0.001);
        t.expire(1 + 5 * HZ);
        assert!(t.armor > 7. && t.damage == 0.);
        t.restore(1 + 5 * HZ, 1 + HZ, snapshot);
        assert!(t.armor > 7.);
        assert_eq!(t.damage, 0.1);
        assert_eq!(t.expires[3], 1 + 9 * HZ);
        t.expire(1 + 10 * HZ);
        assert_eq!(t.until, 0);
        t.update(1 + 10 * HZ, armor, 1.);
        assert_eq!(t.armor, 6.);
    }
    #[test]
    fn extension_adds_half_a_second_with_a_double_duration_ceiling() {
        for base in [4 * HZ, 6 * HZ, 12 * HZ] {
            let mut end = deadline(1, 0, base, true);
            assert_eq!(end, 1 + base);
            end = deadline(2, end, base, true);
            assert_eq!(end, 1 + base + HZ / 2);
            for now in 3..=128 {
                end = deadline(now, end, base, true);
            }
            assert_eq!(end, 128 + base * 2);
            assert_eq!(deadline(129, end, base, false), 129 + base);
            assert_eq!(deadline(end, end, base, true), end + base);
        }
    }
    #[test]
    fn double_efficiency_amplifies_the_received_tonic_once_until_expiry() {
        for (enhanced, expected) in [(false, 16.), (true, 19.)] {
            let mut p = Player {
                class: Some(0),
                max_hp: 100,
                hp: 100.,
                ..Default::default()
            };
            if enhanced {
                p.levels.insert("common.boss.004".into(), 1);
                p.refresh_build();
            }
            let tonic = Formula {
                duration: 6 * HZ,
                tonic: Tonic {
                    armor: 6.,
                    ..Default::default()
                },
                ..Default::default()
            };
            for _ in 0..10 {
                p.medicate(1, tonic);
            }
            assert_eq!(p.armor(), expected);
            p.expire_drugs(6 * HZ);
            assert_eq!(p.armor(), expected);
            p.expire_drugs(6 * HZ + 1);
            assert_eq!(p.armor(), 10.);
        }
    }

    #[test]
    fn immunity_applies_to_future_slows_and_antidote_has_per_player_cooldown() {
        let mut p = Player {
            class: Some(0),
            max_hp: 100,
            hp: 20.,
            ..Default::default()
        };
        p.stats.slow_until = 100;
        p.stats.rooted_until = 101;
        p.stats.suppressed_until = 102;
        let f = Formula {
            duration: 6 * HZ,
            tonic: Tonic {
                immunity: 0.9,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(p.medicate(1, f), 0.);
        assert_eq!(p.stats.slow_until, 100);
        assert_eq!(p.stats.rooted_until, 101);
        assert_eq!(p.stats.suppressed_until, 102);
        assert_eq!(p.slow_duration(2, 2 * HZ), 13);
        assert_eq!(p.slow_duration(1 + 6 * HZ, 2 * HZ), 2 * HZ);
        let antidote = Formula {
            cleanse: true,
            purge: 0.05,
            ..Default::default()
        };
        assert_eq!(p.medicate(2, antidote), 4.);
        assert_eq!(p.stats.slow_until, 0);
        assert_eq!(p.stats.rooted_until, 0);
        assert_eq!(p.stats.suppressed_until, 0);
        p.stats.slow_until = 999;
        assert_eq!(p.medicate(2 + 2 * HZ - 1, antidote), 0.);
        assert_eq!(p.stats.slow_until, 0);
        p.stats.slow_until = 999;
        assert_eq!(p.medicate(2 + 2 * HZ, antidote), 4.);
    }
    #[test]
    fn barrier_break_grants_ten_armor_for_three_seconds_without_stacking() {
        let mut p = Player {
            class: Some(0),
            max_hp: 100,
            hp: 100.,
            ..Default::default()
        };
        let f = Formula {
            fracture: 10.,
            barrier: 15.,
            serum: 10.,
            duration: 6 * HZ,
            tonic: Tonic {
                armor: 6.,
                ..Default::default()
            },
            ..Default::default()
        };
        for _ in 0..50 {
            p.medicate(1, f);
        }
        assert_eq!(p.protection.shield, 25.);
        assert_eq!(p.armor(), 16.);
        p.hit(2, 30.);
        assert_eq!(p.armor(), 26.);
        p.medicate(3, f);
        p.hit(4, 32.);
        assert_eq!(p.armor(), 26.);
        p.expire_drugs(3 + 3 * HZ);
        assert_eq!(p.armor(), 26.);
        p.expire_drugs(4 + 3 * HZ);
        assert_eq!(p.armor(), 16.);
    }
}
