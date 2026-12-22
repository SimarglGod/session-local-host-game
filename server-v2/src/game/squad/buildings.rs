use super::*;
#[cfg(test)]
impl Unit {
    pub(in crate::game) fn building_effect(&self) -> f32 {
        self.building.effect
    }
}
use std::sync::{Arc, Mutex};
/// Each recipient references the same finite pool owned by the generator.
/// Only the room simulation changes its balance. No reserve is allocated per player.
#[derive(Clone, Default)]
pub(in crate::game) struct Pool(Arc<Mutex<(f32, f32)>>);
impl Pool {
    pub fn absorb(&self, amount: f32) -> f32 {
        let mut account = self.0.lock().unwrap();
        let paid = account.0.min(amount.max(0.));
        account.0 -= paid;
        account.1 += paid;
        paid
    }
    fn collect(&self) -> f32 {
        std::mem::take(&mut self.0.lock().unwrap().1)
    }
    fn refill(&self, n: f32) {
        self.0.lock().unwrap().0 = n;
    }
}
#[derive(Default)]
struct Network {
    layout: Vec<(u32, f32, f32, bool)>,
    reach: f32,
    edges: Vec<([f32; 2], [f32; 2])>,
}
const BASE: [f32; 9] = [150., 180., 140., 150., 170., 130., 120., 400., 500.];
#[derive(Default)]
pub(in crate::game) struct Deployment {
    pub cover: bool,
    pub pool: Option<Pool>,
    graph: Network,
    pub accel: bool,
    pub armor: f32,
    pub damage: f32,
    pub haste: f32,
    pub haste_charge: f32,
    pub triple: bool,
    shifts: Vec<u32>,
    alts: Vec<u32>,
    share: f32,
    plans: Vec<(f32, f32, u32, u32)>,
    confirm_id: u32,
}
impl Deployment {
    pub(in crate::game) fn pending_charge_deadlines(&self, shift: bool) -> &[u32] {
        if shift { &self.shifts } else { &self.alts }
    }
    pub(in crate::game) fn charge_hud(
        &self,
        now: u32,
        extra: u32,
        shift: bool,
    ) -> Option<([u32; 2], u32)> {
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
impl Player {
    fn deploy_ability(&mut self, now: u32, shift: bool) -> bool {
        let extra = self.skill(if shift { 99 } else { 92 });
        let duration = self.ability_ticks(shift);
        let (deadlines, cooldown, pressed) = if shift {
            (
                &mut self.deploy.shifts,
                &mut self.shift_until,
                &mut self.shift,
            )
        } else {
            (
                &mut self.deploy.alts,
                &mut self.secondary_until,
                &mut self.secondary,
            )
        };
        deadlines.retain(|&t| t > now);
        // Keep the ordinary single-charge cooldown compatible with state restored by the lab.
        if deadlines.is_empty() && *cooldown > now && !(*cooldown == now + 1 && extra > 0) {
            deadlines.push(*cooldown);
        }
        if !std::mem::take(pressed) || deadlines.len() > extra as usize {
            return false;
        }
        let due = now + duration;
        let i = deadlines.partition_point(|&t| t <= due);
        deadlines.insert(i, due);
        *cooldown = if deadlines.len() > extra as usize {
            deadlines[0]
        } else {
            now + 1
        };
        true
    }

    pub(in crate::game) fn refund_deploy_ability(&mut self, now: u32, shift: bool, amount: u32) {
        let extra = self.skill(if shift { 99 } else { 92 });
        let (deadlines, cooldown) = if shift {
            (&mut self.deploy.shifts, &mut self.shift_until)
        } else {
            (&mut self.deploy.alts, &mut self.secondary_until)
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
}
#[derive(Default)]
pub(super) struct Building {
    supply: Option<Pool>,
    pub pool: Option<Pool>,
    pub reserve: bool,
    pub spent: bool,
    pub share: usize,
    pub debt: f32,
    pub last_hit: u32,
    pub saved: bool,
    repair: bool,
    global: u32,
    boost: u32,
    last_shot: u32,
    chain: u32,
    work: f32,
    pulse: u32,
    effect: f32,
    rate: f32,
}
#[derive(Serialize)]
pub(in crate::game) struct Strike {
    pub pos: [f32; 2],
    pub radius: f32,
    pub until: u32,
    #[serde(skip)]
    damage: f32,
    #[serde(skip)]
    id: u32,
    #[serde(skip)]
    aura_damage: f32,
    #[serde(skip)]
    tonic_damage: f32,
}
fn linked(p: &Player) -> bool {
    p.skill(22) + p.legend(1) + p.legend(3) + p.legend(11) + p.legend(14) + p.legend(15) > 0
}
fn max_level(p: &Player) -> u32 {
    4 + p.skill(15)
}
fn unlocked(p: &Player, k: u32) -> bool {
    match k {
        0 => true,
        1 => p.skill(1) + p.legend(7) > 0,
        4 => p.skill(4) + p.legend(15) > 0,
        8 => p.legend(14) > 0,
        _ => p.skill(k as usize) > 0,
    }
}
fn controls(
    p: &mut Player,
    t: u32,
    units: &mut Vec<Unit>,
    map: &Map,
    objectives: &[Objective],
    next: &mut u32,
    rng: &mut StdRng,
    log: &mut Journal,
) {
    let slots = 8
        + p.bonus("deployer.slots") as usize
        + 2 * p.per_boss("deployer.boss.013") as usize
        + 3 * p.skill(100) as usize
        + 6 * p.skill(104) as usize;
    p.kit.slots = (slots / (1 + p.skill(105) as usize)).max(1);
    let cap = 3 + p.project(13) as usize + (p.skill(8) + p.skill(100) + 3 * p.skill(101)) as usize;
    p.refresh(t, cap);
    let [x, y] = p.cursor();
    let act = p.control.action;
    let nearest = units.iter().position(|u| u.turret && u.dist(x, y) <= 40.);
    if act == Some(Action::Profile) {
        p.kit.moving = None;
        loop {
            p.kit.profile = (p.kit.profile + 1) % 9;
            if unlocked(p, p.kit.profile) {
                break;
            }
        }
    }
    if act == Some(Action::Cycle) && p.skill(14) > 0 {
        p.kit.moving = nearest.map(|i| units[i].id);
    }
    if act == Some(Action::Remove)
        && let Some(i) = nearest
    {
        if units[i].profile == 8 && (p.kit.confirm <= t || p.deploy.confirm_id != units[i].id) {
            p.kit.confirm = t + 3 * HZ;
            p.deploy.confirm_id = units[i].id;
        } else {
            if units[i].profile == 8 {
                p.kit.offline = t + 30 * HZ;
                p.kit.confirm = 0;
            }
            units.remove(i);
            p.kit.moving = None;
        }
    } else if p.interact
        && let Some(i) = nearest
        && units[i].dist(p.x, p.y) <= if p.skill(21) > 0 { 460. } else { 100. }
    {
        let u = &mut units[i];
        if p.control.upgrading != Some(u.id) {
            p.kit.progress = 0;
            p.control.upgrading = Some(u.id);
        }
        if u.hp < u.max_hp {
            u.hp = (u.hp + u.max_hp * 0.25 * (1. + 0.25 * p.skill(84) as f32) / HZ as f32)
                .min(u.max_hp);
            p.kit.progress = 0;
            if u.hp == u.max_hp && p.skill(57) > 0 {
                u.building.boost = t + 4 * HZ;
            }
        } else if u.level < max_level(p) && p.kit.stock > 0 {
            p.kit.progress += 1;
            if p.kit.progress >= 3 * HZ {
                u.level = (u.level + 1 + p.skill(18)).min(max_level(p));
                let (cx, cy, kind, net) = (u.x, u.y, u.profile, u.component);
                p.spend(t, 20, cap);
                p.kit.progress = 0;
                if p.legend(3) > 0
                    && net != 0
                    && let Some(b) = units
                        .iter_mut()
                        .filter(|v| {
                            v.turret
                                && v.component == net
                                && v.profile != kind
                                && v.level < max_level(p)
                        })
                        .min_by(|a, b| a.dist(cx, cy).total_cmp(&b.dist(cx, cy)))
                {
                    b.level += 1;
                }
            }
        }
    } else {
        p.kit.progress = 0;
        p.control.upgrading = None;
    }
    let min = (100. * (1. - 0.15 * p.skill(11) as f32)).max(36.);
    let moving = p
        .kit
        .moving
        .and_then(|id| units.iter().position(|u| u.id == id));
    let plan = p
        .deploy
        .plans
        .iter()
        .position(|a| (a.0 - x).hypot(a.1 - y) < 40.);
    let kind = if let Some(i) = moving {
        units[i].profile
    } else if let Some(i) = plan {
        p.deploy.plans[i].2
    } else {
        p.kit.profile
    };
    let count = if kind == 8 || moving.is_some() || plan.is_some() {
        1
    } else {
        1 + p.skill(12) + 2 * p.skill(13)
    };
    let mut pos = vec![];
    let mut valid = p.kit.stock > 0
        && count as usize <= p.kit.slots
        && (kind != 8 || moving.is_some() || !units.iter().any(|u| u.turret && u.profile == 8));
    let spacing = if kind == 7 {
        min.max(104. + 25. * p.skill(78) as f32)
    } else {
        min
    } + 0.1;
    for j in 0..count {
        let delta = spacing * j.div_ceil(2) as f32 * if j % 2 == 1 { 1. } else { -1. };
        let (a, b) = (x - delta * p.angle.sin(), y + delta * p.angle.cos());
        valid &= (a - p.x).hypot(b - p.y) <= 460.
            && map.free(a, b, 18.)
            && units
                .iter()
                .all(|u| !u.turret || Some(u.id) == p.kit.moving || u.dist(a, b) >= min)
            && objectives
                .iter()
                .all(|o| (o.x - a).hypot(o.y - b) >= o.r + 18.);
        if kind == 7 {
            for sign in [-1., 1.] {
                let d = sign * 50. * (1. + 0.25 * p.skill(78) as f32);
                valid &= map.free(a - p.angle.sin() * d, b + p.angle.cos() * d, 12.);
            }
        }
        pos.push([a, b]);
    }
    let total = units.iter().filter(|u| u.turret).count();
    let replace =
        (total + if moving.is_some() { 0 } else { count as usize }).saturating_sub(p.kit.slots);
    valid &= replace <= units.iter().filter(|u| u.turret && u.profile != 8).count();
    p.kit.preview = Some((x, y, valid));
    if p.control.press && valid {
        if let Some(i) = moving {
            let u = &mut units[i];
            u.x = x;
            u.y = y;
            u.angle = p.angle;
            p.kit.moving = None;
            p.spend(t, 20, cap);
        } else {
            for _ in 0..replace {
                let i = units
                    .iter()
                    .position(|u| u.turret && u.profile != 8)
                    .unwrap();
                units.remove(i);
            }
            let level = if let Some(i) = plan {
                p.deploy.plans.remove(i).3
            } else {
                2 * p.skill(19) + p.skill(20)
            };
            for xy in pos {
                *next += 1;
                let mut u = Unit::new(*next, p.id, true, xy);
                u.angle = p.angle;
                u.level = level.min(max_level(p));
                u.profile = kind;
                u.building.global = p.skill(20);
                u.hp = BASE[kind as usize];
                u.max_hp = u.hp;
                units.push(u);
                log.record(t, "placed", p.id, *next, xy, 0.);
            }
            if plan.is_some() || rng.random_range(0..100) >= 10 * p.skill(9) {
                p.spend(t, 20, cap);
            }
        }
    }
    if p.deploy_ability(t, false) {
        p.kit.active = t + p.duration(8., "deployer.secondary_duration");
        if p.skill(91) > 0 {
            p.charges.clear();
            p.refresh(t, cap);
        }
    }
    if p.deploy_ability(t, true) {
        let amount = (25. + 5. * units.iter().filter(|u| u.turret).count() as f32)
            * (1. + 0.25 * p.skill(94) as f32);
        p.replenish(Source::Shift, amount * p.shield());
        p.boost_until = t + 4 * HZ;
        if p.skill(97) > 0 {
            for u in units.iter_mut().filter(|u| u.turret) {
                u.barriers.refresh(&mut u.shield, Source::Shift, amount);
            }
        }
        if p.skill(98) > 0 {
            p.deploy.share = amount;
        }
        if let Some(c) = p.charges.first_mut() {
            *c = c.saturating_sub(3 * HZ * p.levels.get("deployer.wave.109").copied().unwrap_or(0));
        }
        log.record(t, "barrier", p.id, p.id, [p.x, p.y], amount);
    }
}
fn graph(units: &mut [Unit], p: &Player, t: u32, lines: &mut Vec<Line>, cache: &mut Network) {
    let w = |k| p.skill(k) as f32;
    let reach = 280. * (1. + 0.25 * w(25));
    for u in units.iter_mut().filter(|u| u.turret) {
        if w(87) > 0. && u.hp < 0.2 * u.max_hp {
            u.building.repair = true;
        }
        if u.hp >= 0.4 * u.max_hp {
            u.building.repair = false;
        }
        u.disabled = p.kit.offline > t || u.building.repair || u.building.saved || u.hp <= 0.;
        u.length = if u.profile == 7 {
            100. * (1. + 0.25 * w(78))
        } else {
            0.
        };
    }
    let distance = if linked(p) { reach } else { 0. };
    let layout = units
        .iter()
        .filter(|u| u.turret)
        .map(|u| (u.id, u.x, u.y, u.disabled));
    if cache.reach != distance || !cache.layout.iter().copied().eq(layout.clone()) {
        cache.layout.clear();
        cache.layout.extend(layout);
        cache.reach = distance;
        cache.edges.clear();
        for u in units.iter_mut().filter(|u| u.turret) {
            u.component = if u.disabled { 0 } else { u.id };
        }
        if linked(p) {
            for i in 0..units.len() {
                if units[i].component == 0 {
                    continue;
                }
                for j in 0..i {
                    if units[j].component == 0 || units[i].dist(units[j].x, units[j].y) > reach {
                        continue;
                    }
                    let a = &units[i];
                    let b = &units[j];
                    cache.edges.push(([a.x, a.y], [b.x, b.y]));
                    let from = a.component;
                    let to = b.component;
                    if from != to {
                        for v in units.iter_mut().filter(|v| v.component == from) {
                            v.component = to;
                        }
                    }
                }
            }
        }
    }
    lines.extend(cache.edges.iter().map(|&(start, end)| Line {
        source: None,
        wall_partner: None,
        start,
        end,
        width: 1.5,
        kind: "link",
        until: t + 1,
    }));
    for i in 0..units.len() {
        let u = &units[i];
        if !u.turret {
            continue;
        }
        let mut types = [0u32; 9];
        let mut support = [false; 5];
        let mut node = false;
        for v in units.iter().filter(|v| v.turret && !v.disabled) {
            let same = u.component != 0 && u.component == v.component;
            if same {
                types[v.profile as usize] += 1;
            }
            let d = u.dist(v.x, v.y);
            if v.profile == 6 && (d <= 300. * (1. + 0.25 * w(72)).sqrt() || w(31) > 0. && same) {
                node = true;
            }
            if (3..=7).contains(&v.profile) && d <= 280. {
                support[(v.profile - 3) as usize] = true;
            }
        }
        let size = types.iter().sum::<u32>();
        let net = size > 1;
        let unique = types[..8].iter().filter(|&&n| n > 0).count();
        let sets = (*types[..8].iter().min().unwrap()).max(1);
        let mega = 1.
            + 0.2
                * p.legend(1) as f32
                * (unique.saturating_sub(1) as f32 * sets as f32 + f32::from(types[8] > 0 && net));
        let u = &mut units[i];
        let b = &mut u.building;
        u.level = (u.level + p.skill(20).saturating_sub(b.global)).min(max_level(p));
        b.global = p.skill(20);
        if p.legend(4) > 0 && b.work >= 50. {
            let n = (b.work / 50.) as u32;
            u.level = (u.level + n).min(max_level(p));
            b.work -= 50. * n as f32;
        }
        let lv = u.level as f32 * (1. + p.legend(6) as f32);
        let max = BASE[u.profile as usize]
            * (1. + 0.2 * lv + 0.1 * w(16) * u.level as f32)
            * (1. + p.bonus("deployer.hp") + 0.5 * p.project(5))
            * mega
            * (1. + w(103))
            * (1. - 0.3 * w(104))
            * (1. + 1.5 * w(105))
            * (1. - 0.3 * w(106))
            * (1. - 0.25 * w(107))
            * if net {
                1. + 0.15 * (1. + 0.15 * w(24))
            } else {
                1.
            }
            * if u.profile == 7 { 1. + 0.3 * w(77) } else { 1. };
        u.hp = (u.hp + (max - u.max_hp).max(0.)).min(max);
        u.max_hp = max;
        u.barrels = if u.profile == 0 { p.barrels() } else { 1 };
        u.armor = p.bonus("deployer.armor");
        b.share = if net && w(29) > 0. { size as usize } else { 1 };
        b.reserve = w(88) > 0. && !b.spent;
        let boost = if p.kit.active > t {
            (1. + 0.25 * w(89)) * (1. + w(93)) * (1. + w(107))
        } else {
            0.
        };
        let node = if node {
            0.15 * (1. + 0.2 * w(71)) * (1. + w(76))
        } else {
            0.
        };
        b.effect = mega
            * (1. + 0.2 * p.project(5))
            * (1. + 0.15 * lv + 0.1 * w(17) * u.level as f32)
            * (1. + node)
            * if net {
                1. + 0.1 * (1. + 0.15 * w(23))
            } else {
                1.
            }
            * if net && types[8] > 0 { 2. } else { 1. };
        b.rate = (1. + 0.1 * lv) * (1. + 0.5 * boost) * (1. + node * w(73)) * (1. - 0.25 * w(102));
        if u.profile <= 2 {
            b.effect *= (1. + boost)
                * (1. + 0.25 * p.legend(9) as f32 * u.level as f32)
                * (1. + 0.5 * p.legend(10) as f32 * support.iter().filter(|&&a| a).count() as f32)
                * (1. - 0.2 * w(100))
                * (1. + 0.75 * w(102))
                * (1. - 0.2 * w(103))
                * (1. - 0.3 * w(104))
                * (1. + 1.5 * w(105))
                * (1. - 0.25 * w(108))
                * if b.boost > t { 2. } else { 1. }
                * if net && u.profile == 0 {
                    1. + 0.5 * w(30)
                } else {
                    1.
                };
        } else {
            b.effect *= (1. + 0.5 * boost) * (1. + w(108));
        }
        if t % HZ == 0 && t >= p.kit.offline {
            let regen = if b.repair {
                0.05
            } else if u.disabled {
                0.
            } else {
                (0.01 * w(85)
                    + 0.01 * p.project(5)
                    + if net { 0.02 * w(26) } else { 0. }
                    + if u.profile == 7 { 0.02 * w(79) } else { 0. })
                    * if t > b.last_hit + 4 * HZ {
                        1. + w(86)
                    } else {
                        1.
                    }
                    + if boost > 0. { 0.05 * w(90) } else { 0. }
            };
            combat::heal(&mut u.hp, max, max * regen);
        }
    }
}
impl Game {
    pub(super) fn buildings(&mut self) {
        let t = self.tick;
        let Some(p) = self.players.values_mut().find(|p| p.class == Some(5)) else {
            return;
        };
        let id = p.id;
        let units = &mut self.field.units;
        if p.hp > 0. {
            controls(
                p,
                t,
                units,
                &self.map,
                &self.objectives,
                &mut self.next,
                &mut self.rng,
                &mut self.journal,
            );
        }
        let mut cache = std::mem::take(&mut p.deploy.graph);
        graph(units, p, t, &mut self.field.lines, &mut cache);
        p.deploy.graph = cache;
        self.field.blueprints.clone_from(&p.deploy.plans);
        let skills: [u32; 110] = std::array::from_fn(|k| p.skill(k));
        let w = |k: usize| skills[k] as f32;
        let global = p.legend(11) > 0;
        let cover = p.legend(12) > 0;
        let generator = p.legend(15) > 0;
        let share = std::mem::take(&mut p.deploy.share);
        let (px, py) = (p.x, p.y);

        for u in units
            .iter_mut()
            .filter(|u| u.turret && !u.disabled && u.profile == 4)
        {
            let pool = u.building.supply.get_or_insert_with(Default::default);
            u.building.work += pool.collect() / 100.;
            if u.building.pulse <= t {
                u.building.pulse = t + (3. * HZ as f32 / (1. + 0.2 * w(59))) as u32;
                pool.refill(20. * u.building.effect * (1. + 0.2 * w(58)) * w(63));
            }
        }

        for target in self.players.values_mut() {
            let received = target.received_buff_factor();
            let d = &mut target.deploy;
            d.cover = false;
            d.haste = 0.;
            d.damage = 0.;
            d.haste_charge = 0.;
            d.accel = false;
            d.armor = if target.id == id && target.boost_until > t {
                10. * w(95) * received
            } else {
                0.
            };
            d.triple = target.id == id && w(96) > 0.;
            if target.id != id && (target.x - px).hypot(target.y - py) <= 240. && target.hp > 0. {
                target.replenish(Source::SharedShift, share * target.shield());
            }
            let mut best = [None; 9];
            let nets: Vec<_> = units
                .iter()
                .filter(|u| u.turret && !u.disabled && u.dist(target.x, target.y) <= 180.)
                .map(|u| u.component)
                .collect();
            target.deploy.cover = cover && !nets.is_empty();
            for (i, u) in units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.turret && !u.disabled)
            {
                let k = u.profile as usize;
                let radius = match k {
                    3 => 240. * (1. + 0.25 * w(53)).sqrt(),
                    4 => 260. * (1. + 0.25 * w(60)).sqrt(),
                    6 => 300. * (1. + 0.25 * w(72)).sqrt(),
                    _ => continue,
                };
                if u.dist(target.x, target.y) <= radius || global && nets.contains(&u.component) {
                    if best[k].is_none_or(|j: usize| units[j].building.effect < u.building.effect) {
                        best[k] = Some(i);
                    }
                }
            }
            if let Some(i) = best[3] {
                let u = &mut units[i];
                if target.hp == 0. && w(56) > 0. && target.downed_until > t {
                    target.revive(t, 0.3);
                    self.journal.record(
                        t,
                        "revived",
                        u.id,
                        target.id,
                        [target.x, target.y],
                        target.hp,
                    );
                    u.building.saved = true;
                    u.disabled = true;
                } else if t % HZ == 0 && target.hp > 0. {
                    let amount = 5.
                        * (1. + 0.2 * w(52))
                        * u.building.effect
                        * if target.hp < target.max_hp as f32 * 0.4 {
                            1. + w(54)
                        } else {
                            1.
                        };
                    let gain = combat::heal(&mut target.hp, target.max_hp as f32, amount);
                    u.building.work += gain / 100.;
                    self.journal
                        .credit_heal(id, u.id, target.id, "player", "station", gain);
                    if t % (3 * HZ) == 0 && w(55) > 0. {
                        target.replenish(
                            Source::Station,
                            10. * w(55) * u.building.effect * target.shield(),
                        );
                    }
                }
            }
            let d = &mut target.deploy;
            if let Some(i) = best[4] {
                let u = &units[i];
                d.pool = if w(63) > 0. {
                    u.building.supply.clone()
                } else {
                    None
                };
                d.armor += 10. * w(62) * received;
                d.accel = w(64) > 0.;
                if t + (3. * HZ as f32 / (1. + 0.2 * w(59))) as u32 == u.building.pulse
                    && target.hp > 0.
                {
                    target.replenish(
                        Source::Generator,
                        20. * (1. + 0.2 * w(58)) * u.building.effect * target.shield(),
                    );
                }
            } else {
                d.pool = None;
            }
            let d = &mut target.deploy;
            if let Some(i) = best[6] {
                let strength = units[i].building.effect * (1. + 0.2 * w(71)) * (1. + w(76));
                d.damage = 0.1 * strength * received;
                d.haste = 0.15 * w(74) * strength * received;
                d.haste_charge = 0.15 * w(75) * strength * received;
            }
        }
        if generator && t % (3 * HZ) == 0 {
            let n = units
                .iter()
                .filter(|u| {
                    u.turret
                        && u.profile == 4
                        && !u.disabled
                        && units
                            .iter()
                            .any(|a| a.id != u.id && a.component == u.component)
                })
                .count()
                .min(6);
            for o in self
                .objectives
                .iter_mut()
                .filter(|o| o.critical && o.hp > 0.)
            {
                o.protection.shield = o.protection.shield.max(o.max_hp * 0.05 * n as f32);
            }
        }
        for j in 0..units.len() {
            if !units[j].turret || units[j].hp <= 0. {
                continue;
            }
            let u = &units[j];
            let mut heal = 0.;
            let mut station = None;
            let mut shield = 0f32;
            let mut supply = None;
            let mut best = 0.;
            for (i, s) in units
                .iter()
                .enumerate()
                .filter(|(_, s)| s.turret && !s.disabled)
            {
                let dist = s.dist(u.x, u.y);
                if s.profile == 3
                    && t % HZ == 0
                    && (dist <= 240. * (1. + 0.25 * w(53)).sqrt()
                        || w(32) > 0. && s.component == u.component)
                {
                    let amount = 0.02
                        * u.max_hp
                        * (1. + 0.2 * w(52))
                        * s.building.effect
                        * if u.hp < 0.4 * u.max_hp {
                            1. + w(54)
                        } else {
                            1.
                        };
                    if amount > heal {
                        heal = amount;
                        station = Some(i);
                    }
                }
                if s.profile == 4 && w(61) > 0. && dist <= 260. * (1. + 0.25 * w(60)).sqrt() {
                    if s.building.effect > best && w(63) > 0. {
                        best = s.building.effect;
                        supply = s.building.supply.clone();
                    }
                    if s.building.pulse == t + (3. * HZ as f32 / (1. + 0.2 * w(59))) as u32 {
                        shield = shield.max(20. * s.building.effect * (1. + 0.2 * w(58)));
                    }
                }
            }
            let b = &mut units[j];
            b.building.pool = supply;
            b.barriers.refresh(&mut b.shield, Source::Generator, shield);
            if let Some(i) = station {
                let amount = combat::heal(&mut b.hp, b.max_hp, heal);
                if amount > 0. && b.hp == b.max_hp && w(57) > 0. {
                    b.building.boost = t + 4 * HZ;
                }
                let recipient = b.id;
                self.journal
                    .credit_heal(id, units[i].id, recipient, "unit", "station", amount);
                units[i].building.work += amount / 100.;
            }
        }
        let mut interceptions = Interceptions::default();
        for j in 0..units.len() {
            let u = &units[j];
            if !u.turret || u.disabled {
                continue;
            }
            if u.profile == 5 && u.building.pulse <= t {
                let mut count = 0;
                let range = 210. * (1. + 0.25 * w(66)).sqrt();
                interceptions.retain(&mut self.bullets, |b| {
                    if count <= skills[67]
                        && b.kind == "hostile"
                        && (u.dist(b.x, b.y) <= range
                            || w(69) > 0.
                                && units
                                    .iter()
                                    .any(|s| s.component == u.component && s.dist(b.x, b.y) < 100.))
                    {
                        count += 1;
                        false
                    } else {
                        true
                    }
                });
                if count > 0 {
                    let (x, y) = (u.x, u.y);
                    let interceptor = u.id;
                    let delay =
                        (HZ as f32 / (2. * (1. + 0.2 * w(65)) * u.building.effect)).ceil() as u32;
                    units[j].building.work += count as f32 / 5.;
                    units[j].building.pulse = t + delay;
                    for s in units
                        .iter_mut()
                        .filter(|u| u.hp > 0. && u.dist(x, y) <= range)
                    {
                        if w(70) > 0. && s.turret && s.profile <= 2 {
                            s.building.boost = t + HZ;
                        }
                        let gain = combat::heal(&mut s.hp, s.max_hp, 4. * w(68));
                        self.journal.credit_heal(
                            id,
                            interceptor,
                            s.id,
                            "unit",
                            "interceptor",
                            gain,
                        );
                    }
                    for ally in self
                        .players
                        .values_mut()
                        .filter(|a| a.hp > 0. && (a.x - x).hypot(a.y - y) < range)
                    {
                        let before = ally.hp;
                        ally.restore(4. * w(68));
                        self.journal.credit_heal(
                            id,
                            interceptor,
                            ally.id,
                            "player",
                            "interceptor",
                            ally.hp - before,
                        );
                    }
                }
            }
        }
        let p = &self.players[&id];
        for i in 0..units.len() {
            let u = &units[i];
            if !u.turret || u.disabled || u.hp <= 0. {
                continue;
            }
            if u.profile == 7 {
                let d = u.length / 2.;
                let (sin, cos) = u.angle.sin_cos();
                self.field.lines.push(Line {
                    source: Some(u.id),
                    wall_partner: None,
                    start: [u.x - d * sin, u.y + d * cos],
                    end: [u.x + d * sin, u.y - d * cos],
                    width: 24.,
                    kind: "wall",
                    until: t + 1,
                });
            }
            for v in units[..i]
                .iter()
                .filter(|v| v.turret && !v.disabled && v.hp > 0. && v.profile == u.profile)
            {
                let dist = u.dist(v.x, v.y);
                let kind = if u.profile == 2 && w(51) > 0. && dist <= 550. {
                    "laser_link"
                } else if u.profile == 7 && w(82) > 0. && dist <= u.length * 2. {
                    "wall"
                } else {
                    continue;
                };
                self.field.lines.push(Line {
                    source: (kind == "wall").then_some(u.id),
                    wall_partner: (kind == "wall").then_some(v.id),
                    start: [u.x, u.y],
                    end: [v.x, v.y],
                    width: if kind == "wall" { 24. } else { 4. },
                    kind,
                    until: t + 1,
                });
            }
        }
        for l in self
            .field
            .lines
            .iter()
            .filter(|l| matches!(l.kind, "link" | "laser_link" | "wall"))
        {
            let wall = l.kind == "wall";
            if wall && l.wall_owner(units, l.start).is_none() {
                continue;
            }
            let dmg = match l.kind {
                "wall" => 20. * w(80),
                "link" => 12. * w(27),
                _ => 25.,
            };
            if dmg > 0. && t % HZ == 0 {
                for e in self.enemies.iter_mut().filter(|e| {
                    e.hp > 0. && contact(l.start, l.end, [e.x, e.y], e.r + l.width / 2.).is_some()
                }) {
                    e.impact(t, id, dmg, &mut self.journal);
                }
            }
            if wall && w(81) + w(83) > 0. || l.kind == "link" && w(28) > 0. {
                interceptions.retain(&mut self.bullets, |b| {
                    if b.kind != "hostile"
                        || contact(l.start, l.end, [b.x, b.y], b.r + l.width / 2. + 2.).is_none()
                    {
                        return true;
                    }
                    if !wall {
                        return self.rng.random_range(0..100) >= 25 * skills[28];
                    }
                    if l.wall_owner(units, [b.x, b.y]).is_none() {
                        return true;
                    }
                    if w(83) > 0. && self.rng.random_bool(0.5) {
                        b.owner = id;
                        b.kind = "missile";
                        b.vx *= -1.;
                        b.vy *= -1.;
                        return true;
                    }
                    let wall_id = l.wall_owner(units, [b.x, b.y]);
                    let Some(a) = wall_id.and_then(|id| units.iter_mut().find(|u| u.id == id))
                    else {
                        return true;
                    };
                    a.hit(12., t, b.id, &mut self.journal);
                    false
                });
            }
        }
        interceptions.finish(&mut self.bullets);
        self.field.strikes.retain(|s| {
            if t < s.until {
                return true;
            }
            for e in self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0. && (s.pos[0] - e.x).hypot(s.pos[1] - e.y) <= s.radius + e.r)
            {
                let old = e.hp;
                self.journal.note_offline_building(s.id, id, 1);
                // The old impact wrapper used the same damage and armor,
                // but attributed delayed shots to the player instead of the battery.
                e.armored_hit_local(
                    t,
                    p,
                    s.damage * if e.boss { 1. + w(43) } else { 1. },
                    0.,
                    (0., "building", s.id),
                    s.aura_damage,
                    s.tonic_damage,
                    &mut self.journal,
                );
                if let Some(u) = units.iter_mut().find(|u| u.id == s.id) {
                    credit(u, p, old, e);
                }
            }
            false
        });
        for u in units
            .iter_mut()
            .filter(|u| u.turret && !u.disabled && u.profile <= 2 && u.hp > 0.)
        {
            shoot(
                u,
                p,
                &mut self.enemies,
                t,
                &self.map,
                &mut self.journal,
                &mut self.field.lines,
                &mut self.field.strikes,
            );
        }
    }
    pub(in crate::game) fn station_rescue(&mut self) {
        let Some(owner) = self.players.values().find(|p| p.class == Some(5)) else {
            return;
        };
        if owner.skill(56) == 0 || owner.kit.offline > self.tick {
            return;
        }
        let radius = 240. * (1. + 0.25 * owner.skill(53) as f32).sqrt();
        for p in self
            .players
            .values_mut()
            .filter(|p| p.hp <= 0. && p.downed_until > self.tick)
        {
            if let Some(u) = self.field.units.iter_mut().find(|u| {
                u.turret && u.profile == 3 && u.hp > 0. && !u.disabled && u.dist(p.x, p.y) <= radius
            }) {
                u.building.saved = true;
                u.disabled = true;
                p.revive(self.tick, 0.3);
                self.journal
                    .record(self.tick, "revived", u.id, p.id, [p.x, p.y], p.hp);
            }
        }
    }
    pub(in crate::game) fn building_deaths(&mut self) {
        let units = &mut self.field.units;
        let mut hits = vec![];
        for u in units
            .iter_mut()
            .filter(|u| u.turret && u.building.debt > 0.)
        {
            hits.push((u.component, std::mem::take(&mut u.building.debt)));
        }
        for (net, dmg) in hits {
            let n = units
                .iter()
                .filter(|u| u.component == net && u.hp > 0.)
                .count()
                .max(1);
            for u in units.iter_mut().filter(|u| u.component == net && u.hp > 0.) {
                u.direct(dmg / n as f32, self.tick, 0, &mut self.journal);
            }
        }
        for u in units.iter().filter(|u| u.turret && u.hp <= 0.) {
            let p = self.players.get_mut(&u.owner).unwrap();
            if u.profile == 8 {
                p.kit.offline = self.tick + 30 * HZ;
            }
            let recycle = p.skill(10);
            if recycle > 0
                && let Some(c) = p.charges.first_mut()
            {
                *c = c.saturating_sub(2 * HZ * recycle);
            }
            if p.legend(5) > 0 {
                p.deploy.plans.push((u.x, u.y, u.profile, u.level));
            }
        }
    }
}
fn credit(u: &mut Unit, p: &Player, old: f32, e: &Enemy) {
    if e.hp == 0. && old > 0. {
        u.building.work += 1.;
    }
    if p.legend(2) > 0 {
        combat::heal(&mut u.hp, u.max_hp, (old - e.hp).max(0.) * 0.05);
    }
}
fn shoot(
    u: &mut Unit,
    p: &Player,
    enemies: &mut [Enemy],
    t: u32,
    map: &Map,
    log: &mut Journal,
    lines: &mut Vec<Line>,
    strikes: &mut Vec<Strike>,
) {
    let w = |k| p.skill(k) as f32;
    let (range, freq, base) = match u.profile {
        1 => (750., 0.4, 80. * (1. + 0.3 * w(39))),
        2 => (550., 5., 5. * (1. + 0.3 * w(46))),
        _ => (650., 1.5, 12. * (1. + 0.3 * w(33))),
    };
    let range = range * (1. + p.bonus("deployer.range"));
    let rate = freq * u.building.rate * p.rate_for(u.aura.rate, u.clinic.tonic.rate);
    if !rate.is_finite() || rate <= 0. {
        return;
    }
    u.cooldown = (u.cooldown - rate / HZ as f32).max(-rate / HZ as f32);
    if u.cooldown > 0. {
        return;
    }
    let volleys = (-u.cooldown).ceil().max(1.) as u32;
    for _ in 0..volleys {
        if !shoot_volley(
            u, p, enemies, t, map, log, lines, strikes, range, rate, base,
        ) {
            break;
        }
    }
}

fn shoot_volley(
    u: &mut Unit,
    p: &Player,
    enemies: &mut [Enemy],
    t: u32,
    map: &Map,
    log: &mut Journal,
    lines: &mut Vec<Line>,
    strikes: &mut Vec<Strike>,
    range: f32,
    rate: f32,
    base: f32,
) -> bool {
    let w = |k| p.skill(k) as f32;
    let mut targets: Vec<_> = enemies
        .iter()
        .enumerate()
        .filter(|(_, e)| e.hp > 0. && u.dist(e.x, e.y) <= range)
        .map(|(i, e)| (u.dist(e.x, e.y), i))
        .collect();
    targets.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let n = match u.profile {
        1 => (1 + p.skill(41)) * (1 + 2 * p.legend(7)),
        2 => 1 + p.skill(47),
        _ => u.barrels,
    };
    let split = match u.profile {
        1 => p.legend(7) > 0 || w(45) > 0.,
        2 => true,
        _ => w(37) > 0.,
    };
    let targets: Vec<_> = targets
        .into_iter()
        .filter(|&(d, i)| {
            let e = &enemies[i];
            u.profile == 1 && w(42) > 0.
                || map.distance([u.x, u.y], (e.y - u.y).atan2(e.x - u.x), d, 1.) >= d
        })
        .take(if split { n as usize } else { 1 })
        .map(|(_, i)| i)
        .collect();
    if targets.is_empty() {
        u.building.chain = u.building.chain.saturating_sub(2);
        return false;
    }
    u.cooldown += 1.;
    if u.building.last_shot != 0 && t - u.building.last_shot <= (HZ as f32 / rate).ceil() as u32 + 1
    {
        u.building.chain += t - u.building.last_shot;
    }
    u.barrel_angles.clear();
    u.building.last_shot = t;
    let damage = base
        * u.building.effect
        * (1. + 0.02 * p.legend(8) as f32 * u.building.chain as f32 / HZ as f32);
    for j in 0..n {
        if u.profile == 2 && j as usize >= targets.len()
            || u.profile == 1 && p.legend(7) > 0 && j as usize % 3 >= targets.len()
        {
            continue;
        }
        let i = targets[j as usize % targets.len()];
        let e = &enemies[i];
        let end = [e.x, e.y];
        u.angle = (e.y - u.y).atan2(e.x - u.x);
        if u.profile == 0 {
            u.barrel_angles.push(u.angle);
        }
        let (sin, cos) = u.angle.sin_cos();
        if u.profile == 1 {
            let radius = 90. * (1. + 0.25 * w(40)).sqrt();
            for k in 0..=3 * p.skill(44) {
                let a = k as f32 * std::f32::consts::TAU / 3.;
                let d = if k == 0 { 0. } else { radius * 1.35 };
                strikes.push(Strike {
                    pos: [end[0] + a.cos() * d, end[1] + a.sin() * d],
                    radius,
                    until: t + HZ / 2,
                    damage,
                    id: u.id,
                    aura_damage: u.aura.damage,
                    tonic_damage: u.clinic.tonic.damage,
                });
            }
            continue;
        }
        let laser = u.profile == 2;
        let end = if laser && w(48) > 0. {
            let len = map.distance([u.x, u.y], u.angle, range, 1.);
            [u.x + cos * len, u.y + sin * len]
        } else {
            end
        };
        for beam in 0..=if laser { p.skill(50) } else { 0 } {
            let off = if laser {
                4. * beam as f32
            } else {
                (j as f32 - (n - 1) as f32 * 0.5) * 4.
            };
            lines.push(Line {
                source: None,
                wall_partner: None,
                start: [u.x - sin * off, u.y + cos * off],
                end,
                width: 3.,
                kind: if laser { "laser_link_shot" } else { "turret" },
                until: t + if laser { HZ / 5 } else { 5 },
            });
            if laser && w(48) > 0. {
                for (index, e) in enemies.iter_mut().enumerate() {
                    if index == i || contact([u.x, u.y], end, [e.x, e.y], e.r + 2.).is_some() {
                        shoot_hit(u, p, e, t, damage, laser, log);
                    }
                }
            } else {
                // A direct barrel already chose the target. No second walk
                // over the entire enemy roster for every visible tracer.
                shoot_hit(u, p, &mut enemies[i], t, damage, laser, log);
            }
        }
    }
    true
}

fn shoot_hit(
    u: &mut Unit,
    p: &Player,
    e: &mut Enemy,
    tick: u32,
    damage: f32,
    laser: bool,
    log: &mut Journal,
) {
    if e.hp <= 0. {
        return;
    }
    let old = e.hp;
    if laser {
        e.condition.laser += 0.2 * p.skill(49) as f32;
    } else if p.skill(38) > 0 {
        e.status.slow = 0.2;
        e.status.slow_until = tick + HZ;
    }
    let bonus = if laser { 0. } else { 0.25 * p.skill(36) as f32 };
    log.note_offline_building(u.id, p.id, u.profile);
    e.armored_hit_local(
        tick,
        p,
        damage,
        bonus.min(1.),
        (bonus, "building", u.id),
        u.aura.damage,
        u.clinic.tonic.damage,
        log,
    );
    credit(u, p, old, e);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deployer_shop_slots_hold_real_buildings_and_replace_only_the_oldest() {
        for (rarity, extra) in [1, 2, 3, 4].into_iter().enumerate() {
            for rank in [0, 1, 7] {
                let mut g = crate::game::tests::room("campus", Mode::Sandbox, 6);
                g.enemies.clear();
                g.map.rects.clear();
                g.objectives.clear();
                if rank > 0 {
                    let key = format!("deployer.shop.{:03}", rarity + 1);
                    g.lab_level(1, 6, &key, rank, false).unwrap();
                }
                let cap = 8 + extra * rank as usize;
                let spots: Vec<_> = (-3..=3)
                    .flat_map(|x| (-3..=3).map(move |y| [110. * x as f32, 110. * y as f32]))
                    .filter(|[x, y]| x.hypot(*y) <= 460.)
                    .take(cap + 1)
                    .collect();
                assert_eq!(spots.len(), cap + 1);
                let mut first = 0;
                for (i, [dx, dy]) in spots.into_iter().enumerate() {
                    let p = g.players.get_mut(&6).unwrap();
                    p.x = 1800.;
                    p.y = 2050.;
                    p.control.cursor = dx.hypot(dy);
                    p.angle = dy.atan2(dx);
                    p.control.press = true;
                    g.tick = 1 + i as u32 * 20 * HZ;
                    g.buildings();
                    assert_eq!(g.players[&6].kit.slots, cap);
                    assert_eq!(g.field.units.len(), (i + 1).min(cap));
                    if i == 0 {
                        first = g.field.units[0].id;
                    }
                    assert_eq!(g.field.units.iter().any(|u| u.id == first), i < cap);
                }
            }
        }
    }

    #[test]
    fn deployer_shop_health_armor_and_range_change_actual_combat() {
        for group in 0..3 {
            for rarity in 0..4 {
                for rank in [0, 1, 3] {
                    let mut g = crate::game::tests::room("campus", Mode::Sandbox, 6);
                    g.enemies.clear();
                    g.map.rects.clear();
                    g.objectives.clear();
                    if rank > 0 {
                        let key = format!("deployer.shop.{:03}", 5 + group * 4 + rarity);
                        g.lab_level(1, 6, &key, rank, false).unwrap();
                    }
                    let p = g.players.get_mut(&6).unwrap();
                    p.x = 1000.;
                    p.y = 2050.;
                    p.angle = 0.;
                    p.control.cursor = 100.;
                    p.control.press = true;
                    g.tick = 1;
                    g.buildings();
                    g.players.get_mut(&6).unwrap().control.press = false;
                    let u = &mut g.field.units[0];
                    let bonus_hp = if group == 0 {
                        [0.15, 0.30, 0.50, 0.85][rarity] * rank as f32
                    } else {
                        0.
                    };
                    let armor = if group == 1 {
                        [4., 8., 14., 24.][rarity] * rank as f32
                    } else {
                        0.
                    };
                    let max = 150. * (1. + bonus_hp);
                    assert!((u.hp - max).abs() < 0.001);
                    assert!((u.max_hp - max).abs() < 0.001);
                    u.hit(100., 2, 10000, &mut g.journal);
                    let lost = 10000. / (100. + armor);
                    assert!((max - u.hp - lost).abs() < 0.001);
                    if group == 2 {
                        let range = 650. * (1. + [0.1, 0.2, 0.35, 0.6][rarity] * rank as f32);
                        g.spawn("reptiloid", [1100. + range + 1., 2050.]).unwrap();
                        g.enemies[0].hp = 10000.;
                        g.tick = 3;
                        g.buildings();
                        assert_eq!(g.enemies[0].hp, 10000.);
                        g.enemies[0].x -= 2.;
                        g.tick = 4;
                        g.buildings();
                        assert_eq!(g.enemies[0].hp, 9988.);
                    }
                }
            }
        }
    }

    #[test]
    fn deployer_shop_recharge_and_acceleration_expire_at_real_ticks() {
        for group in 0..2 {
            for rarity in 0..4 {
                for rank in [0, 1, 7] {
                    let mut g = crate::game::tests::room("campus", Mode::Sandbox, 6);
                    g.enemies.clear();
                    g.map.rects.clear();
                    g.objectives.clear();
                    if rank > 0 {
                        let key = format!("deployer.shop.{:03}", 17 + group * 4 + rarity);
                        g.lab_level(1, 6, &key, rank, false).unwrap();
                    }
                    let p = g.players.get_mut(&6).unwrap();
                    p.x = 1800.;
                    p.y = 2050.;
                    p.angle = 0.;
                    p.control.cursor = 100.;
                    p.control.press = true;
                    p.secondary = true;
                    g.tick = 1;
                    g.buildings();
                    let p = g.players.get_mut(&6).unwrap();
                    p.control.press = false;
                    let haste = if group == 0 {
                        [0.1, 0.2, 0.35, 0.6][rarity] * rank as f32
                    } else {
                        0.
                    };
                    let due = 1 + (20. * HZ as f32 / (1. + haste)).ceil() as u32;
                    let duration = if group == 1 {
                        8 + [1, 2, 3, 5][rarity] * rank
                    } else {
                        8
                    };
                    let end = 1 + duration * HZ;
                    assert_eq!(p.charges, vec![due]);
                    assert_eq!(p.kit.active, end);
                    assert_eq!(p.kit.stock, 2);
                    let mut events = [(due - 1, 0), (due, 1), (end - 1, 2), (end, 3)];
                    events.sort_unstable();
                    for (t, event) in events {
                        g.tick = t;
                        if event == 2 {
                            g.spawn("reptiloid", [2000., 2050.]).unwrap();
                            g.enemies[0].hp = 10000.;
                        }
                        if event >= 2 {
                            g.field.units[0].cooldown = 0.;
                        }
                        g.buildings();
                        match event {
                            0 => assert_eq!(g.players[&6].kit.stock, 2),
                            1 => assert_eq!(g.players[&6].kit.stock, 3),
                            2 => assert_eq!(g.enemies[0].hp, 9976.),
                            _ => {
                                assert_eq!(g.enemies[0].hp, 9964.);
                                g.enemies.clear();
                            }
                        }
                    }
                }
            }
        }
    }

    fn deployer_fixture() -> Game {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 6);
        g.enemies.clear();
        g.map.rects.clear();
        g.objectives.clear();
        let p = g.players.get_mut(&6).unwrap();
        p.x = 1800.;
        p.y = 2050.;
        p.angle = 0.;
        p.control.cursor = 100.;
        g
    }

    fn deployer_card(g: &mut Game, id: u32, rank: u32) {
        if rank > 0 {
            let key = format!("deployer.wave.{id:03}");
            g.lab_level(1, 6, &key, rank, false).unwrap();
        }
    }

    fn place_at(g: &mut Game, x: f32, y: f32, tick: u32) {
        let p = g.players.get_mut(&6).unwrap();
        let (dx, dy) = (x - p.x, y - p.y);
        p.angle = dy.atan2(dx);
        p.control.cursor = dx.hypot(dy);
        p.control.press = true;
        g.tick = tick;
        g.buildings();
        g.players.get_mut(&6).unwrap().control.press = false;
    }

    #[test]
    fn actual_server_destruction_disables_old_and_new_guns_for_full_thirty_seconds() {
        let mut g = deployer_fixture();
        deployer_card(&mut g, 8, 3);
        for card in [5, 14] {
            g.lab_level(1, 6, &format!("deployer.boss.{card:03}"), 1, false)
                .unwrap();
        }
        place_at(&mut g, 1900., 2050., 1);
        let old = g.field.units[0].id;
        g.players.get_mut(&6).unwrap().kit.profile = 8;
        place_at(&mut g, 2050., 2050., 2);
        let server = g.field.units[1].id;
        g.field.units[1].level = 3;
        g.tick = 3;
        g.field.units[1].hit(100000., g.tick, 1, &mut g.journal);
        g.building_deaths();
        g.field.units.retain(|u| u.hp > 0.);
        let deadline = 3 + 30 * HZ;
        assert_eq!(g.players[&6].kit.offline, deadline);
        assert_eq!(g.field.units.len(), 1);
        // Rebuild using the real blueprint; the remaining gun and the new
        // gun must not become functional merely because a server exists.
        g.players.get_mut(&6).unwrap().kit.profile = 0;
        place_at(&mut g, 2050., 2050., 4);
        let rebuilt = &g.field.units[1];
        assert_ne!(rebuilt.id, server);
        assert_eq!((rebuilt.profile, rebuilt.level), (8, 3));
        place_at(&mut g, 1900., 2170., 5);
        let new = g.field.units[2].id;
        assert_eq!(g.field.units[2].profile, 0);
        assert!(g.field.units.iter().all(|u| u.disabled));
        g.spawn("reptiloid", [2100., 2110.]).unwrap();
        g.enemies[0].hp = 10000.;
        g.enemies[0].max_hp = 10000.;
        g.enemies[0].motion.armor = Some(0.);
        g.journal.trace = Some(Default::default());
        g.players.get_mut(&6).unwrap().shift = true;
        for t in 6..deadline {
            g.tick = t;
            g.buildings();
            assert_eq!(g.players[&6].kit.offline, deadline);
            assert_eq!(g.enemies[0].hp, 10000.);
            assert!(g.field.units.iter().all(|u| u.disabled));
            assert!(g.field.units.iter().all(|u| u.component == 0));
        }
        g.tick = deadline;
        g.buildings();
        assert!(g.field.units.iter().all(|u| !u.disabled));
        let hits: Vec<_> = g
            .journal
            .trace
            .as_ref()
            .unwrap()
            .iter()
            .filter(|r| r["kind"] == "impact" && r["attack"] == "building")
            .collect();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0]["executor"], old);
        assert_eq!(hits[1]["executor"], new);
        for hit in hits {
            assert_eq!(hit["tick"], deadline);
            assert!((hit["hp"].as_f64().unwrap() - 26.4).abs() < 0.002);
        }
        assert!((10000. - g.enemies[0].hp - 52.8).abs() < 0.002);
    }

    #[test]
    fn deployer_wave_profiles_unlock_through_selection_and_real_placement() {
        for profile in 1..=7 {
            let mut g = deployer_fixture();
            let p = g.players.get_mut(&6).unwrap();
            p.control.action = Some(Action::Profile);
            g.tick = 1;
            g.buildings();
            assert_eq!(g.players[&6].kit.profile, 0);
            deployer_card(&mut g, profile, 1);
            g.tick = 2;
            g.buildings();
            let p = g.players.get_mut(&6).unwrap();
            assert_eq!(p.kit.profile, profile);
            p.control.action = None;
            place_at(&mut g, 1900., 2050., 3);
            assert_eq!(g.field.units.len(), 1);
            assert_eq!(g.field.units[0].profile, profile);
            assert_eq!(g.field.units[0].hp, BASE[profile as usize]);
            assert_eq!(g.players[&6].kit.stock, 2);
        }
    }

    #[test]
    fn deployer_wave_stock_free_placement_and_death_refunds_are_actual() {
        for rank in [0, 1, 3, 5] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 8, rank);
            place_at(&mut g, 1900., 2050., 1);
            assert_eq!(g.players[&6].kit.stock, 2 + rank as usize);
            g.tick = 1 + 20 * HZ;
            g.buildings();
            assert_eq!(g.players[&6].kit.stock, 3 + rank as usize);
        }
        for rank in [0, 1, 3, 5] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 9, rank);
            let mut free = 0;
            for i in 0..1000 {
                g.field.units.clear();
                place_at(&mut g, 1900., 2050., 1 + i * 20 * HZ);
                assert_eq!(g.field.units.len(), 1);
                free += usize::from(g.players[&6].charges.is_empty());
            }
            if rank == 0 {
                assert_eq!(free, 0);
            } else {
                assert!((free as f32 / 1000. - 0.1 * rank as f32).abs() < 0.05);
            }
        }
        for (rank, destroyed) in [(0, true), (1, true), (3, true), (5, true), (5, false)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 10, rank);
            place_at(&mut g, 1900., 2050., 1);
            place_at(&mut g, 2020., 2050., 2);
            let old = g.players[&6].charges.clone();
            g.tick = 3;
            if destroyed {
                g.field.units[1].hit(1000., 3, 10000, &mut g.journal);
                g.building_deaths();
                g.field.units.retain(|u| u.hp > 0.);
            } else {
                g.players.get_mut(&6).unwrap().control.action = Some(Action::Remove);
                g.buildings();
            }
            assert_eq!(g.field.units.len(), 1);
            let expected = old[0] - if destroyed { 2 * HZ * rank } else { 0 };
            assert_eq!(g.players[&6].charges, vec![expected, old[1]]);
            assert_eq!(g.players[&6].kit.stock, 1);
        }
    }

    #[test]
    fn deployer_wave_spacing_and_multiple_construction_respect_real_geometry() {
        for rank in [0, 1, 2, 4] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 11, rank);
            let distance = 100. * (1. - 0.15 * rank as f32);
            place_at(&mut g, 1900., 2050., 1);
            place_at(&mut g, 1900. + distance - 1., 2050., 2);
            assert_eq!(g.field.units.len(), 1);
            assert_eq!(g.players[&6].kit.stock, 2);
            place_at(&mut g, 1900. + distance + 1., 2050., 3);
            assert_eq!(g.field.units.len(), 2);
            assert_eq!(g.players[&6].kit.stock, 1);
        }
        for (double, complex) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 12, u32::from(double));
            deployer_card(&mut g, 13, u32::from(complex));
            place_at(&mut g, 1900., 2050., 1);
            let n = 1 + usize::from(double) + 2 * usize::from(complex);
            assert_eq!(g.field.units.len(), n);
            assert_eq!(g.players[&6].charges.len(), 1);
            for (i, a) in g.field.units.iter().enumerate() {
                for b in &g.field.units[..i] {
                    assert!(a.dist(b.x, b.y) >= 100.);
                }
            }
        }
    }

    #[test]
    fn deployer_wave_move_and_quality_keep_identity_health_and_upgrade_level() {
        for learned in [false, true] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 14, u32::from(learned));
            deployer_card(&mut g, 19, 1);
            place_at(&mut g, 1900., 2050., 1);
            let u = &mut g.field.units[0];
            assert_eq!(u.level, 2);
            let id = u.id;
            u.hp = u.max_hp * 0.5;
            deployer_card(&mut g, 20, 1);
            g.tick = 2;
            g.buildings();
            assert_eq!(g.field.units[0].level, 3);
            let fraction = g.field.units[0].hp / g.field.units[0].max_hp;
            let p = g.players.get_mut(&6).unwrap();
            p.control.action = Some(Action::Cycle);
            g.tick = 3;
            g.buildings();
            let p = g.players.get_mut(&6).unwrap();
            assert_eq!(p.kit.moving, learned.then_some(id));
            p.control.action = None;
            place_at(&mut g, 2120., 2050., 4);
            let u = &g.field.units[0];
            assert_eq!(u.id, id);
            assert_eq!(u.x, if learned { 2120. } else { 1900. });
            assert_eq!(u.level, 3);
            assert_eq!(u.hp / u.max_hp, fraction);
            assert_eq!(g.field.units.len(), if learned { 1 } else { 2 });
            assert_eq!(g.players[&6].charges.len(), 2);
            if !learned {
                assert_eq!(g.field.units[1].level, 3);
            }
        }
    }

    #[test]
    fn deployer_wave_upgrade_caps_and_remote_range_affect_real_hp_and_damage() {
        for (cap, upgrade, hp_rank, dmg_rank, remote) in [
            (0, false, 0, 0, false),
            (1, false, 1, 1, false),
            (3, true, 3, 7, false),
            (0, true, 1, 1, true),
        ] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 15, cap);
            deployer_card(&mut g, 16, hp_rank);
            deployer_card(&mut g, 17, dmg_rank);
            deployer_card(&mut g, 18, u32::from(upgrade));
            deployer_card(&mut g, 21, u32::from(remote));
            let x = if remote { 2100. } else { 1900. };
            place_at(&mut g, x, 2050., 1);
            g.players.get_mut(&6).unwrap().interact = true;
            let limit = 4 + cap;
            let step = 1 + u32::from(upgrade);
            let mut level = 0;
            let mut t = 2;
            while level < limit {
                for tick in t..t + 3 * HZ {
                    g.tick = tick;
                    g.buildings();
                }
                level = (level + step).min(limit);
                assert_eq!(g.field.units[0].level, level);
                let factor = 1. + (0.2 + 0.1 * hp_rank as f32) * level as f32;
                let hp = 150. * factor;
                assert!((g.field.units[0].hp - hp).abs() < 0.002);
                t += 20 * HZ;
            }
            for tick in t..t + 3 * HZ {
                g.tick = tick;
                g.buildings();
            }
            assert_eq!(g.field.units[0].level, limit);
            g.players.get_mut(&6).unwrap().interact = false;
            g.spawn("reptiloid", [x + 100., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.field.units[0].cooldown = 0.;
            g.tick += 1;
            g.buildings();
            let factor = 1. + (0.15 + 0.1 * dmg_rank as f32) * level as f32;
            let wanted = 12. * factor;
            assert!((10000. - g.enemies[0].hp - wanted).abs() < 0.002);
        }

        let mut g = deployer_fixture();
        place_at(&mut g, 2100., 2050., 1);
        g.players.get_mut(&6).unwrap().interact = true;
        for t in 2..=3 * HZ + 1 {
            g.tick = t;
            g.buildings();
        }
        assert_eq!(g.field.units[0].level, 0);
        assert_eq!(g.players[&6].kit.stock, 2);
    }

    #[test]
    fn deployer_wave_network_hp_effect_link_range_and_regeneration_are_actual() {
        for (linked, rank, fire_bonus) in [
            (false, 0, false),
            (true, 0, false),
            (true, 1, false),
            (true, 5, true),
        ] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 22, u32::from(linked));
            deployer_card(&mut g, 23, rank);
            deployer_card(&mut g, 24, rank);
            deployer_card(&mut g, 26, rank);
            deployer_card(&mut g, 30, u32::from(fire_bonus));
            place_at(&mut g, 1900., 2050., 1);
            place_at(&mut g, 2120., 2050., 2);
            let hp_bonus = 0.15 * (1. + 0.15 * rank as f32) * f32::from(linked);
            let max = 150. * (1. + hp_bonus);
            for u in &mut g.field.units {
                assert!((u.hp - max).abs() < 0.002);
                u.hp -= 40.;
            }
            assert_eq!(
                g.field.units[0].component == g.field.units[1].component,
                linked
            );
            g.spawn("reptiloid", [2000., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.field.lines.clear();
            g.tick = HZ;
            g.buildings();
            let hp = max - 40. + max * 0.02 * rank as f32;
            assert!(g.field.units.iter().all(|u| (u.hp - hp).abs() < 0.002));
            let mult = 1. + 0.1 * (1. + 0.15 * rank as f32) * f32::from(linked);
            let damage = 24. * mult * if fire_bonus { 1.5 } else { 1. };
            assert!((10000. - g.enemies[0].hp - damage).abs() < 0.002);
        }

        for rank in [0, 1, 3, 5] {
            let mut g = deployer_fixture();
            g.players.get_mut(&6).unwrap().x = 2100.;
            deployer_card(&mut g, 22, 1);
            deployer_card(&mut g, 25, rank);
            let reach = 280. * (1. + 0.25 * rank as f32);
            place_at(&mut g, 1800., 2050., 1);
            place_at(&mut g, 1800. + reach - 1., 2050., 2);
            assert_eq!(g.field.units.len(), 2);
            assert_eq!(g.field.units[0].component, g.field.units[1].component);
            g.field.units[1].x += 2.;
            g.field.lines.clear();
            g.tick = 3;
            g.buildings();
            assert_ne!(g.field.units[0].component, g.field.units[1].component);
            assert!(g.field.lines.iter().all(|l| l.kind != "link"));
        }
    }

    #[test]
    fn deployer_wave_network_contact_intercepts_and_shares_actual_damage() {
        for (damage, rank, share) in [
            (false, 0, false),
            (true, 0, true),
            (true, 1, true),
            (false, 3, true),
        ] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 6, 1);
            deployer_card(&mut g, 22, 1);
            deployer_card(&mut g, 27, u32::from(damage));
            deployer_card(&mut g, 28, rank);
            deployer_card(&mut g, 29, u32::from(share));
            g.players.get_mut(&6).unwrap().kit.profile = 6;
            place_at(&mut g, 1900., 2050., 1);
            place_at(&mut g, 2120., 2050., 2);
            let max = g.field.units[0].max_hp;
            g.field.units[0].hit(60., 3, 10000, &mut g.journal);
            g.tick = 3;
            g.building_deaths();
            let first = if share { 30. } else { 60. };
            let second = if share { 30. } else { 0. };
            assert!((max - g.field.units[0].hp - first).abs() < 0.001);
            assert!((max - g.field.units[1].hp - second).abs() < 0.001);
            g.building_deaths();
            assert!((max - g.field.units[0].hp - first).abs() < 0.001);
            g.spawn("reptiloid", [2010., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            for i in 0..1000 {
                g.bullets.push(Bullet {
                    id: 10000 + i,
                    owner: 999,
                    kind: "hostile",
                    x: 2010.,
                    y: 2050.,
                    r: 4.,
                    vx: 0.,
                    vy: 128.,
                    expires: 2 * HZ,
                    flight: Default::default(),
                    ignore: None,
                });
            }
            g.field.lines.clear();
            g.tick = HZ;
            g.buildings();
            assert_eq!(10000. - g.enemies[0].hp, if damage { 12. } else { 0. });
            let removed = 1000 - g.bullets.len();
            assert!((removed as f32 / 1000. - 0.25 * rank as f32).abs() < 0.05);
            if rank == 0 {
                assert_eq!(removed, 0);
            }
        }
    }

    #[test]
    fn deployer_wave_network_support_reaches_far_connected_building() {
        for (station, learned) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut g = deployer_fixture();
            g.players.get_mut(&6).unwrap().x = 2100.;
            deployer_card(&mut g, 22, 1);
            deployer_card(&mut g, 4, 1);
            deployer_card(&mut g, if station { 3 } else { 6 }, 1);
            deployer_card(&mut g, if station { 32 } else { 31 }, u32::from(learned));
            g.players.get_mut(&6).unwrap().kit.profile = if station { 3 } else { 6 };
            place_at(&mut g, 1900., 2050., 1);
            g.players.get_mut(&6).unwrap().kit.profile = 4;
            place_at(&mut g, 2120., 2050., 2);
            g.players.get_mut(&6).unwrap().kit.profile = 0;
            place_at(&mut g, 2340., 2050., 3);
            assert_eq!(g.field.units.len(), 3);
            assert_eq!(g.field.units[0].component, g.field.units[2].component);
            let u = &mut g.field.units[2];
            let hp = u.max_hp;
            u.hp -= 30.;
            g.spawn("reptiloid", [2440., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.field.lines.clear();
            g.tick = HZ;
            g.buildings();
            if station {
                let heal = if learned { hp * 0.02 * 1.1 } else { 0. };
                assert!((g.field.units[2].hp - hp + 30. - heal).abs() < 0.001);
            } else {
                let damage = 12. * 1.1 * if learned { 1.15 } else { 1. };
                assert!((10000. - g.enemies[0].hp - damage).abs() < 0.002);
            }
        }
    }

    #[test]
    fn deployer_wave_turret_damage_penetration_and_suppression_hit_real_targets() {
        for rank in [0, 1, 3, 5] {
            for shield in [false, true] {
                let mut g = deployer_fixture();
                deployer_card(&mut g, 33, rank);
                deployer_card(&mut g, 36, rank);
                place_at(&mut g, 1900., 2050., 1);
                g.spawn("reptiloid", [2100., 2050.]).unwrap();
                let e = &mut g.enemies[0];
                e.hp = 10000.;
                e.motion.armor = Some(100.);
                e.protection.shield = if shield { 10000. } else { 0. };
                g.tick = 2;
                g.buildings();
                let penetration = (0.25 * rank as f32).min(1.);
                let armor = 100. * (1. - penetration);
                let base = 12. * (1. + 0.3 * rank as f32);
                let wanted = base * 100. / (100. + armor);
                let e = &g.enemies[0];
                if shield {
                    assert_eq!(e.hp, 10000.);
                    let lost = 10000. - e.protection.shield;
                    assert!((lost - wanted * (1. + 0.25 * rank as f32)).abs() < 0.002);
                } else {
                    assert!((10000. - e.hp - wanted).abs() < 0.002);
                }
            }
        }
        let mut steps = vec![];
        for learned in [false, true] {
            let mut g = crate::game::tests::room("campus", Mode::Sandbox, 6);
            g.enemies.clear();
            g.map.rects.clear();
            let p = g.players.get_mut(&6).unwrap();
            p.x = 1800.;
            p.y = 2050.;
            p.angle = 0.;
            deployer_card(&mut g, 38, u32::from(learned));
            place_at(&mut g, 1900., 2050., 1);
            let idx = campaign::roster()
                .iter()
                .position(|t| t.key == "reptiloid")
                .unwrap();
            g.spawn_profile(idx, [2100., 2050.]);
            g.enemies[0].hp = 10000.;
            g.tick = 2;
            g.buildings();
            assert_eq!(
                g.enemies[0].status.slow_until,
                if learned { 2 + HZ } else { 0 }
            );
            let pos = [g.enemies[0].x, g.enemies[0].y];
            g.tick = 3;
            g.act_mobs();
            steps.push((g.enemies[0].x - pos[0]).hypot(g.enemies[0].y - pos[1]));
        }
        assert!(steps[0] > 0.);
        assert!((steps[1] / steps[0] - 0.8).abs() < 0.001);
    }

    fn artillery_fixture() -> Game {
        let mut g = deployer_fixture();
        deployer_card(&mut g, 1, 1);
        g.players.get_mut(&6).unwrap().kit.profile = 1;
        place_at(&mut g, 1900., 2050., 1);
        g
    }

    fn shoot_and_resolve_strikes(g: &mut Game, expected: usize) {
        g.tick = 2;
        g.buildings();
        assert_eq!(g.field.strikes.len(), expected);
        if expected > 0 {
            let until = g.field.strikes[0].until;
            assert_eq!(until, 2 + HZ / 2);
            g.tick = until - 1;
            g.buildings();
            assert_eq!(g.field.strikes.len(), expected);
            g.tick = until;
            g.buildings();
            assert!(g.field.strikes.is_empty());
        }
    }

    #[test]
    fn deployer_wave_artillery_rank_area_and_extra_rounds_affect_actual_impact() {
        for rank in [0, 1, 3, 7] {
            let mut g = artillery_fixture();
            for card in [39, 40, 41] {
                deployer_card(&mut g, card, rank);
            }
            g.spawn("reptiloid", [2100., 2050.]).unwrap();
            let radius = 90. * (1. + 0.25 * rank as f32).sqrt();
            g.spawn("reptiloid", [2100., 2050. + radius + 18.]).unwrap();
            g.spawn("reptiloid", [2100., 2050. + radius + 20.]).unwrap();
            for e in &mut g.enemies {
                e.hp = 10000.;
            }
            shoot_and_resolve_strikes(&mut g, 1 + rank as usize);
            let wanted = 80. * (1. + 0.3 * rank as f32) * (1. + rank as f32);
            assert!((10000. - g.enemies[0].hp - wanted).abs() < 0.002);
            assert!((10000. - g.enemies[1].hp - wanted).abs() < 0.002);
            assert_eq!(g.enemies[2].hp, 10000.);
        }
    }

    #[test]
    fn deployer_wave_artillery_wall_boss_carpet_and_split_have_real_damage() {
        for learned in [false, true] {
            let mut g = artillery_fixture();
            deployer_card(&mut g, 42, u32::from(learned));
            let c = g.map.cell;
            g.map.rects.push([2000. / c, 1800. / c, 20. / c, 500. / c]);
            g.spawn("reptiloid", [2100., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            shoot_and_resolve_strikes(&mut g, usize::from(learned));
            assert_eq!(10000. - g.enemies[0].hp, if learned { 80. } else { 0. });
        }
        for learned in [false, true] {
            let mut g = artillery_fixture();
            deployer_card(&mut g, 43, u32::from(learned));
            g.spawn("shizik", [2100., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            shoot_and_resolve_strikes(&mut g, 1);
            assert_eq!(10000. - g.enemies[0].hp, if learned { 160. } else { 80. });
        }
        for learned in [false, true] {
            let mut g = artillery_fixture();
            deployer_card(&mut g, 44, u32::from(learned));
            g.spawn("reptiloid", [2100., 2050.]).unwrap();
            g.spawn("reptiloid", [2221.5, 2050.]).unwrap();
            for e in &mut g.enemies {
                e.hp = 10000.;
            }
            shoot_and_resolve_strikes(&mut g, if learned { 4 } else { 1 });
            assert_eq!(10000. - g.enemies[0].hp, 80.);
            assert_eq!(10000. - g.enemies[1].hp, if learned { 80. } else { 0. });
        }
        for learned in [false, true] {
            let mut g = artillery_fixture();
            deployer_card(&mut g, 41, 1);
            deployer_card(&mut g, 45, u32::from(learned));
            g.spawn("reptiloid", [2100., 2050.]).unwrap();
            g.spawn("reptiloid", [2350., 2050.]).unwrap();
            for e in &mut g.enemies {
                e.hp = 10000.;
            }
            shoot_and_resolve_strikes(&mut g, 2);
            assert_eq!(10000. - g.enemies[0].hp, if learned { 80. } else { 160. });
            assert_eq!(10000. - g.enemies[1].hp, if learned { 80. } else { 0. });
        }
    }

    fn laser_fixture() -> Game {
        let mut g = deployer_fixture();
        deployer_card(&mut g, 2, 1);
        g.players.get_mut(&6).unwrap().kit.profile = 2;
        place_at(&mut g, 1900., 2050., 1);
        g
    }

    #[test]
    fn deployer_wave_laser_rank_targets_piercing_and_twin_beams_hit_real_targets() {
        for rank in [0, 1, 3, 7] {
            let mut g = laser_fixture();
            deployer_card(&mut g, 46, rank);
            deployer_card(&mut g, 47, rank);
            for i in 0..8 {
                g.spawn("reptiloid", [2100. + 30. * i as f32, 2050.])
                    .unwrap();
                g.enemies.last_mut().unwrap().hp = 10000.;
            }
            g.tick = 2;
            g.buildings();
            let wanted = 5. * (1. + 0.3 * rank as f32);
            for (i, e) in g.enemies.iter().enumerate() {
                let damage = if i <= rank as usize { wanted } else { 0. };
                assert!((10000. - e.hp - damage).abs() < 0.001);
            }
        }
        for pierce in [false, true] {
            for double in [false, true] {
                let mut g = laser_fixture();
                deployer_card(&mut g, 48, u32::from(pierce));
                deployer_card(&mut g, 50, u32::from(double));
                for x in [2100., 2200., 2350.] {
                    g.spawn("reptiloid", [x, 2050.]).unwrap();
                    g.enemies.last_mut().unwrap().hp = 10000.;
                }
                g.tick = 2;
                g.buildings();
                let damage = if double { 10. } else { 5. };
                for (i, e) in g.enemies.iter().enumerate() {
                    let wanted = if i == 0 || pierce { damage } else { 0. };
                    assert_eq!(10000. - e.hp, wanted);
                }
            }
        }
    }

    #[test]
    fn deployer_wave_laser_heat_and_grid_modify_real_damage() {
        for rank in [0, 1, 3, 5] {
            let mut g = laser_fixture();
            deployer_card(&mut g, 49, rank);
            g.spawn("reptiloid", [2100., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.enemies[0].motion.armor = Some(100.);
            for tick in [2, 16, 30, 44] {
                let before = g.enemies[0].hp;
                g.field.units[0].cooldown = 0.;
                g.tick = tick;
                g.buildings();
                let hits = 1 + (tick - 2) / 14;
                let reduction = 0.2 * rank as f32 * hits as f32;
                assert!((g.enemies[0].condition.laser - reduction).abs() < 0.001);
                let expected = 500. / (200. - reduction);
                assert!((before - g.enemies[0].hp - expected).abs() < 0.001);
            }
        }
        for learned in [false, true] {
            let mut g = laser_fixture();
            deployer_card(&mut g, 51, u32::from(learned));
            place_at(&mut g, 2120., 2050., 2);
            for u in &mut g.field.units {
                u.cooldown = 100.;
            }
            g.spawn("reptiloid", [2010., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.field.lines.clear();
            g.tick = HZ;
            g.buildings();
            assert_eq!(10000. - g.enemies[0].hp, if learned { 25. } else { 0. });
            assert_eq!(
                g.field
                    .lines
                    .iter()
                    .filter(|l| l.kind == "laser_link")
                    .count(),
                usize::from(learned)
            );
        }
    }

    #[test]
    fn deployer_wave_station_radius_heal_emergency_and_barrier_change_actual_recipients() {
        for rank in [0, 1, 3, 5] {
            for emergency in [false, true] {
                let mut g = deployer_fixture();
                deployer_card(&mut g, 3, 1);
                deployer_card(&mut g, 52, rank);
                deployer_card(&mut g, 53, rank);
                deployer_card(&mut g, 54, u32::from(emergency));
                deployer_card(&mut g, 55, rank);
                g.players.get_mut(&6).unwrap().kit.profile = 3;
                place_at(&mut g, 1900., 2050., 1);
                let radius = 240. * (1. + 0.25 * rank as f32).sqrt();
                let p = g.players.get_mut(&1).unwrap();
                p.x = 1900. + radius - 1.;
                p.y = 2050.;
                p.hp = 20.;
                let p = g.players.get_mut(&2).unwrap();
                p.x = 1900. + radius + 1.;
                p.y = 2050.;
                p.hp = 20.;
                g.players.get_mut(&6).unwrap().kit.profile = 0;
                place_at(&mut g, 2120., 2050., 2);
                g.field.units[1].hp = 20.;
                g.tick = 3 * HZ;
                g.buildings();
                let mult = (1. + 0.2 * rank as f32) * if emergency { 2. } else { 1. };
                assert!((g.players[&1].hp - 20. - 5. * mult).abs() < 0.001);
                assert_eq!(g.players[&2].hp, 20.);
                assert!((g.players[&1].protection.shield - 10. * rank as f32).abs() < 0.001);
                assert_eq!(g.players[&2].protection.shield, 0.);
                assert!((g.field.units[1].hp - 20. - 3. * mult).abs() < 0.001);
            }
        }
    }

    #[test]
    fn deployer_wave_station_rescue_and_completed_repair_have_real_effect() {
        for learned in [false, true] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 3, 1);
            deployer_card(&mut g, 56, u32::from(learned));
            g.players.get_mut(&6).unwrap().kit.profile = 3;
            place_at(&mut g, 1900., 2050., 1);
            for (id, x) in [(1, 1900.), (2, 2000.)] {
                let p = g.players.get_mut(&id).unwrap();
                p.x = x;
                p.y = 2050.;
                p.hit(2, 10000.);
            }
            g.tick = 2;
            g.station_rescue();
            let alive = [1, 2].iter().filter(|&&id| g.players[&id].hp > 0.).count();
            assert_eq!(alive, usize::from(learned));
            assert_eq!(g.field.units[0].disabled, learned);
            g.tick = 3;
            g.station_rescue();
            let alive = [1, 2].iter().filter(|&&id| g.players[&id].hp > 0.).count();
            assert_eq!(alive, usize::from(learned));
        }

        for learned in [false, true] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 3, 1);
            deployer_card(&mut g, 57, u32::from(learned));
            g.players.get_mut(&6).unwrap().kit.profile = 3;
            place_at(&mut g, 1900., 2050., 1);
            g.players.get_mut(&6).unwrap().kit.profile = 0;
            place_at(&mut g, 2120., 2050., 2);
            g.field.units[1].hp = 149.;
            g.tick = HZ;
            g.buildings();
            assert_eq!(g.field.units[1].hp, 150.);
            g.spawn("reptiloid", [2300., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = HZ + 1;
            g.buildings();
            assert_eq!(10000. - g.enemies[0].hp, if learned { 24. } else { 12. });
            g.field.units[1].cooldown = 0.;
            g.tick = 5 * HZ;
            let before = g.enemies[0].hp;
            g.buildings();
            assert_eq!(before - g.enemies[0].hp, 12.);
        }
    }

    #[test]
    fn deployer_wave_generator_power_area_and_frequency_change_actual_shield() {
        for rank in [0, 1, 3, 7] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 4, 1);
            for card in 58..=60 {
                deployer_card(&mut g, card, rank);
            }
            let radius = 260. * (1. + 0.25 * rank as f32).sqrt();
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1900. + radius - 1.;
            p.y = 2050.;
            p.max_hp = 10000;
            p.hp = 10000.;
            let p = g.players.get_mut(&2).unwrap();
            p.x = 1900. + radius + 1.;
            p.y = 2050.;
            g.players.get_mut(&6).unwrap().kit.profile = 4;
            place_at(&mut g, 1900., 2050., 1);
            let expected = 20. * (1. + 0.2 * rank as f32);
            assert!((g.players[&1].protection.shield - expected).abs() < 0.001);
            assert_eq!(g.players[&2].protection.shield, 0.);
            let p = g.players.get_mut(&1).unwrap();
            let raw = expected * (1. + p.armor() / 100.) + 1.;
            p.hit(2, raw);
            assert_eq!(p.protection.shield, 0.);
            let due = 1 + (3. * HZ as f32 / (1. + 0.2 * rank as f32)) as u32;
            g.tick = due - 1;
            g.buildings();
            assert_eq!(g.players[&1].protection.shield, 0.);
            g.tick = due;
            g.buildings();
            assert!((g.players[&1].protection.shield - expected).abs() < 0.001);
        }
    }

    #[test]
    fn deployer_wave_generator_infrastructure_armor_pool_and_break_speed_are_actual() {
        for (armor, buildings, pool, speed) in [
            (0, false, false, false),
            (1, true, true, false),
            (3, true, false, true),
            (5, true, true, true),
        ] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 4, 1);
            deployer_card(&mut g, 61, u32::from(buildings));
            deployer_card(&mut g, 62, armor);
            deployer_card(&mut g, 63, u32::from(pool));
            deployer_card(&mut g, 64, u32::from(speed));
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1900.;
            p.y = 2200.;
            let base_armor = p.armor();
            let p = g.players.get_mut(&2).unwrap();
            p.x = 1900.;
            p.y = 2300.;
            place_at(&mut g, 2020., 2050., 1);
            g.players.get_mut(&6).unwrap().kit.profile = 4;
            place_at(&mut g, 1900., 2050., 2);
            assert_eq!(g.field.units[0].shield, if buildings { 20. } else { 0. });
            let p = g.players.get_mut(&1).unwrap();
            assert_eq!(p.armor(), base_armor + 10. * armor as f32);
            // Deplete the finite shared pool from a different recipient.
            if pool {
                let p = g.players.get_mut(&2).unwrap();
                p.hit(3, 20.);
                assert_eq!(p.protection.shield, 20.);
            }
            let p = g.players.get_mut(&1).unwrap();
            let before = p.hp;
            let raw = 40.;
            let expected = raw * 100. / (100. + base_armor + 10. * armor as f32);
            p.hit(3, raw);
            assert_eq!(p.protection.shield, 0.);
            assert!((before - p.hp - (expected - 20.)).abs() < 0.001);
            assert_eq!(p.stats.adrenaline, if speed { 3 + 2 * HZ } else { 0 });
            p.dir = [1., 0.];
            p.last_input = 4;
            let x = p.x;
            g.tick = 4;
            g.abilities();
            let stride = SPEED[0] / HZ as f32 * if speed { 1. + 0.6 / 2.3 } else { 1. };
            assert!((g.players[&1].x - x - stride).abs() < 0.001);
        }
    }

    fn incoming_round(g: &mut Game, id: u32, x: f32, y: f32) {
        g.bullets.push(Bullet {
            id,
            owner: 999,
            kind: "hostile",
            x,
            y,
            r: 4.,
            vx: 0.,
            vy: 128.,
            expires: 10 * HZ,
            flight: Default::default(),
            ignore: None,
        });
    }

    #[test]
    fn deployer_wave_interceptor_frequency_radius_and_channels_remove_actual_rounds() {
        for rank in [0, 1, 3, 5] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 5, 1);
            for card in 65..=67 {
                deployer_card(&mut g, card, rank);
            }
            g.players.get_mut(&6).unwrap().kit.profile = 5;
            place_at(&mut g, 1900., 2050., 1);
            let radius = 210. * (1. + 0.25 * rank as f32).sqrt();
            for i in 0..=rank + 1 {
                incoming_round(&mut g, 10000 + i, 1900. + radius - 1., 2050.);
            }
            incoming_round(&mut g, 20000, 1900. + radius + 1., 2050.);
            g.tick = 2;
            g.buildings();
            assert_eq!(g.bullets.len(), 2);
            assert!(g.bullets.iter().any(|b| b.id == 20000));
            let due = 2 + (HZ as f32 / (2. * (1. + 0.2 * rank as f32))).ceil() as u32;
            g.tick = due - 1;
            g.buildings();
            assert_eq!(g.bullets.len(), 2);
            g.tick = due;
            g.buildings();
            assert_eq!(g.bullets.len(), 1);
            assert_eq!(g.bullets[0].id, 20000);
        }
    }

    #[test]
    fn actual_interceptor_prevents_a_round_that_would_hit_the_objective() {
        for enabled in [false, true] {
            let mut g = deployer_fixture();
            g.setup_objectives();
            let (x, y) = (g.objectives[0].x, g.objectives[0].y);
            for p in g.players.values_mut() {
                p.spawn([x + 450., y + 450.]);
            }
            if enabled {
                let p = g.players.get_mut(&6).unwrap();
                p.spawn([x - 220., y + 100.]);
                deployer_card(&mut g, 5, 1);
                g.players.get_mut(&6).unwrap().kit.profile = 5;
                place_at(&mut g, x - 120., y + 100., 1);
                assert_eq!(g.field.units.len(), 1);
                assert_eq!(g.field.units[0].profile, 5);
            }
            let hp = g.objectives[0].hp;
            g.objectives[0].protection.shield = 2.;
            incoming_round(&mut g, 10000, x - 150., y);
            let shot = g.bullets.last_mut().unwrap();
            shot.vx = 220. * HZ as f32;
            shot.vy = 0.;
            g.tick = 2;
            g.buildings();
            assert_eq!(g.bullets.is_empty(), enabled);
            g.projectiles();
            assert!(g.bullets.is_empty());
            assert_eq!(g.objectives[0].hp < hp, !enabled);
            assert_eq!(
                g.objectives[0].protection.shield,
                if enabled { 2. } else { 0. }
            );
        }
    }

    #[test]
    fn deployer_wave_interception_heals_and_boosts_real_turret_damage() {
        for (rank, boost) in [(0, false), (1, false), (3, true), (5, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 5, 1);
            deployer_card(&mut g, 68, rank);
            deployer_card(&mut g, 70, u32::from(boost));
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1900.;
            p.y = 2150.;
            p.hp = 50.;
            g.players.get_mut(&6).unwrap().kit.profile = 5;
            place_at(&mut g, 1900., 2050., 1);
            g.players.get_mut(&6).unwrap().kit.profile = 0;
            place_at(&mut g, 2020., 2050., 2);
            g.field.units[1].hp = 100.;
            incoming_round(&mut g, 10000, 1900., 2050.);
            g.tick = 3;
            g.buildings();
            assert!(g.bullets.is_empty());
            assert_eq!(g.players[&1].hp, 50. + 4. * rank as f32);
            assert_eq!(g.field.units[1].hp, 100. + 4. * rank as f32);
            g.spawn("reptiloid", [2150., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 4;
            g.buildings();
            assert_eq!(10000. - g.enemies[0].hp, if boost { 24. } else { 12. });
            let before = g.enemies[0].hp;
            g.field.units[1].cooldown = 0.;
            g.tick = 3 + HZ;
            g.buildings();
            assert_eq!(before - g.enemies[0].hp, 12.);
        }
    }

    #[test]
    fn deployer_wave_network_interceptor_protects_remote_connected_building() {
        for learned in [false, true] {
            let mut g = deployer_fixture();
            g.players.get_mut(&6).unwrap().x = 2100.;
            deployer_card(&mut g, 5, 1);
            deployer_card(&mut g, 4, 1);
            deployer_card(&mut g, 22, 1);
            deployer_card(&mut g, 69, u32::from(learned));
            g.players.get_mut(&6).unwrap().kit.profile = 5;
            place_at(&mut g, 1900., 2050., 1);
            g.players.get_mut(&6).unwrap().kit.profile = 4;
            place_at(&mut g, 2120., 2050., 2);
            g.players.get_mut(&6).unwrap().kit.profile = 0;
            place_at(&mut g, 2340., 2050., 3);
            incoming_round(&mut g, 10000, 2340., 2050.);
            g.tick = 4;
            g.buildings();
            assert_eq!(g.bullets.is_empty(), learned);
        }
    }

    #[test]
    fn deployer_wave_node_rank_radius_double_effect_and_ability_recharge_are_actual() {
        for (rank, doubled) in [(0, false), (1, false), (3, true), (5, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 6, 1);
            for card in [71, 72, 74, 75] {
                deployer_card(&mut g, card, rank);
            }
            deployer_card(&mut g, 76, u32::from(doubled));
            let radius = 300. * (1. + 0.25 * rank as f32).sqrt();
            let p = g.players.get_mut(&1).unwrap();
            p.x = 1900. + radius - 1.;
            p.y = 2050.;
            let p = g.players.get_mut(&2).unwrap();
            p.x = 1900. + radius + 1.;
            p.y = 2050.;
            g.players.get_mut(&6).unwrap().kit.profile = 6;
            place_at(&mut g, 1900., 2050., 1);
            let boost = (1. + 0.2 * rank as f32) * if doubled { 2. } else { 1. };
            let strength = boost * (1. + 0.15 * boost);
            g.spawn("reptiloid", [2100., 2200.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.before_combat();
            g.enemies[0].impact(1, 1, 10., &mut g.journal);
            assert!((10000. - g.enemies[0].hp - 10. * (1. + 0.1 * strength)).abs() < 0.001);
            let before = g.enemies[0].hp;
            g.enemies[0].impact(1, 2, 10., &mut g.journal);
            assert_eq!(before - g.enemies[0].hp, 10.);
            let haste = 1. + 0.15 * rank as f32 * strength;
            let p = g.players.get_mut(&1).unwrap();
            p.secondary = true;
            p.last_input = 2;
            g.tick = 2;
            g.abilities();
            let due = 2 + (10. * HZ as f32 / haste).ceil() as u32;
            assert_eq!(g.players[&1].secondary_until, due);
            g.players.get_mut(&6).unwrap().kit.profile = 0;
            place_at(&mut g, 2020., 2050., 3);
            let due = 3 + (20. * HZ as f32 / haste).ceil() as u32;
            let mut deadlines = vec![due, 1 + 20 * HZ];
            deadlines.sort_unstable();
            assert_eq!(g.players[&6].charges, deadlines);
            assert_eq!(g.players[&6].kit.next_charge, deadlines[0]);
            g.tick = deadlines[0] - 1;
            g.buildings();
            assert_eq!(g.players[&6].kit.stock, 1);
            g.tick = deadlines[0];
            g.buildings();
            assert_eq!(g.players[&6].kit.stock, 2);
            assert_eq!(g.players[&6].kit.next_charge, deadlines[1]);
        }
    }

    #[test]
    fn deployer_wave_node_attack_cadence_changes_actual_second_hit() {
        for rank in [0, 1, 3, 5] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 6, 1);
            deployer_card(&mut g, 73, rank);
            g.players.get_mut(&6).unwrap().kit.profile = 6;
            place_at(&mut g, 1900., 2050., 1);
            g.players.get_mut(&6).unwrap().kit.profile = 0;
            place_at(&mut g, 2020., 2050., 2);
            g.spawn("reptiloid", [2150., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 3;
            g.buildings();
            let before = g.enemies[0].hp;
            let rate = 1.5 * (1. + 0.15 * rank as f32);
            let next = 3 + (g.field.units[1].cooldown * HZ as f32 / rate).ceil() as u32;
            for t in 4..next {
                g.tick = t;
                g.buildings();
                assert_eq!(g.enemies[0].hp, before);
            }
            g.tick = next;
            g.buildings();
            assert!(g.enemies[0].hp < before);
        }
    }

    #[test]
    fn deployer_wave_wall_health_length_regeneration_and_contact_are_actual() {
        for rank in [0, 1, 3, 5] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 7, 1);
            for card in 77..=80 {
                deployer_card(&mut g, card, rank);
            }
            g.players.get_mut(&6).unwrap().kit.profile = 7;
            place_at(&mut g, 1900., 2050., 1);
            let max = 400. * (1. + 0.3 * rank as f32);
            assert!((g.field.units[0].hp - max).abs() < 0.001);
            g.field.units[0].hit(max * 0.5, 2, 999, &mut g.journal);
            g.spawn("reptiloid", [1900., 2080.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.field.lines.clear();
            g.tick = HZ;
            g.buildings();
            let line = g.field.lines.iter().find(|l| l.kind == "wall").unwrap();
            assert!(
                ((line.end[1] - line.start[1]).abs() - 100. * (1. + 0.25 * rank as f32)).abs()
                    < 0.001
            );
            assert!((g.field.units[0].hp - max * (0.5 + 0.02 * rank as f32)).abs() < 0.001);
            assert_eq!(10000. - g.enemies[0].hp, 20. * rank as f32);
        }
    }

    #[test]
    fn actual_wall_breach_reopens_each_map_without_damaging_neighbor() {
        for map in ["campus", "complex", "twin"] {
            let mut g = crate::game::tests::room(map, Mode::Sandbox, 6);
            g.enemies.clear();
            let at = [g.objectives[0].x, g.objectives[0].y];
            let angle = (0..32)
                .map(|j| j as f32 * std::f32::consts::TAU / 32.)
                .find(|&a| g.map.beam_length(at, a, 210., 30.) >= 210.)
                .unwrap_or_else(|| panic!("{map}: no clear objective corridor"));
            let (sin, cos) = angle.sin_cos();
            let wall = [at[0] + 110. * cos, at[1] + 110. * sin];
            let enemy_pos = [at[0] + 165. * cos, at[1] + 165. * sin];
            let builder = [at[0] + 210. * cos, at[1] + 210. * sin];
            g.players.get_mut(&6).unwrap().spawn(builder);
            deployer_card(&mut g, 7, 1);
            deployer_card(&mut g, 78, 4);
            g.players.get_mut(&6).unwrap().kit.profile = 7;
            place_at(&mut g, wall[0], wall[1], 1);
            assert_eq!(g.field.units.len(), 1, "{map}");
            let wall_id = g.field.units[0].id;
            assert_eq!(g.field.units[0].length, 200.);
            let max_hp = g.field.units[0].max_hp;
            g.field.units[0].hp = 1.;
            // The neighboring structure is deliberately outside this
            // collision. Its HP must not be used for the wall's line.
            let mut neighbor =
                Unit::new(700, 6, true, [wall[0] + 105. * sin, wall[1] - 105. * cos]);
            neighbor.profile = 7;
            neighbor.angle = angle + std::f32::consts::FRAC_PI_2;
            neighbor.length = 100.;
            neighbor.hp = max_hp;
            neighbor.max_hp = max_hp;
            let neighbor_hp = neighbor.hp;
            g.field.units.push(neighbor);
            let index = campaign::roster()
                .iter()
                .position(|t| t.key == "reptiloid")
                .unwrap();
            g.spawn_profile(index, enemy_pos);
            let enemy_id = g.enemies[0].id;
            for p in g.players.values_mut() {
                p.hp = 0.;
            }
            let mut breached = false;
            for t in 2..30 * HZ {
                g.tick = t;
                g.field.lines.clear();
                g.buildings();
                g.act_mobs();
                assert!(
                    g.map.free(g.enemies[0].x, g.enemies[0].y, g.enemies[0].r),
                    "{map}"
                );
                if g.field.units[0].hp == 0. {
                    breached = true;
                }
                if breached
                    && g.journal
                        .events
                        .iter()
                        .any(|e| e.kind == "objective_hit" && e.actor == enemy_id)
                {
                    break;
                }
            }
            assert!(breached, "{map}: wall never breached");
            assert_eq!(g.field.units[0].id, wall_id);
            assert_eq!(g.field.units[1].hp, neighbor_hp, "{map}");
            assert!(
                g.journal
                    .events
                    .iter()
                    .any(|e| e.kind == "unit_hit" && e.target == wall_id)
            );
            assert!(
                g.journal
                    .events
                    .iter()
                    .any(|e| e.kind == "objective_hit" && e.actor == enemy_id),
                "{map}: enemy failed to resume its route"
            );
        }
    }

    #[test]
    fn deployer_wave_wall_absorbs_connects_and_reflects_real_rounds() {
        for (absorb, connect) in [(false, false), (true, false), (true, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 7, 1);
            deployer_card(&mut g, 81, u32::from(absorb));
            deployer_card(&mut g, 82, u32::from(connect));
            g.players.get_mut(&6).unwrap().kit.profile = 7;
            place_at(&mut g, 1900., 2050., 1);
            place_at(&mut g, 2080., 2050., 2);
            incoming_round(&mut g, 10000, 1900., 2080.);
            incoming_round(&mut g, 10001, 1990., 2050.);
            g.field.lines.clear();
            g.tick = 3;
            g.buildings();
            g.field.cleanup(&g.enemies);
            assert_eq!(
                g.field.lines.iter().filter(|l| l.kind == "wall").count(),
                if connect { 3 } else { 2 }
            );
            if connect {
                let partner = g
                    .field
                    .lines
                    .iter()
                    .find(|l| l.wall_partner.is_some())
                    .unwrap();
                let left = g.field.units[0].id;
                let right = g.field.units[1].id;
                assert_eq!(
                    partner.wall_owner(&g.field.units, [1910., 2050.]),
                    Some(left)
                );
                assert_eq!(
                    partner.wall_owner(&g.field.units, [2070., 2050.]),
                    Some(right)
                );
                let hp = g.field.units[1].hp;
                g.field.units[1].hp = 0.;
                assert!(partner.wall_owner(&g.field.units, [1990., 2050.]).is_none());
                g.field.units[1].hp = hp;
            }
            assert_eq!(g.bullets.iter().any(|b| b.id == 10000), !absorb);
            assert_eq!(g.bullets.iter().any(|b| b.id == 10001), !connect);
            let hp: f32 = g.field.units.iter().map(|u| u.hp).sum();
            assert_eq!(
                hp,
                800. - 12. * (u32::from(absorb) + u32::from(connect)) as f32
            );
        }
        let mut g = deployer_fixture();
        deployer_card(&mut g, 7, 1);
        deployer_card(&mut g, 81, 1);
        deployer_card(&mut g, 83, 1);
        g.players.get_mut(&6).unwrap().kit.profile = 7;
        place_at(&mut g, 1900., 2050., 1);
        let mut reflected = 0;
        for t in 2..258 {
            g.bullets.clear();
            g.field.lines.clear();
            g.field.units[0].hp = 400.;
            incoming_round(&mut g, 10000 + t, 1900., 2080.);
            g.tick = t;
            g.buildings();
            if let Some(b) = g.bullets.first() {
                reflected += 1;
                assert_eq!((b.owner, b.kind, b.vy), (6, "missile", -128.));
                assert_eq!(g.field.units[0].hp, 400.);
            } else {
                assert_eq!(g.field.units[0].hp, 388.);
            }
        }
        assert!((90..=166).contains(&reflected), "{reflected}");
    }

    #[test]
    fn deployer_wave_repair_regeneration_and_reserve_use_actual_hp() {
        for rank in [0, 1, 3, 5] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 84, rank);
            place_at(&mut g, 1900., 2050., 1);
            g.field.units[0].hp = 50.;
            g.players.get_mut(&6).unwrap().interact = true;
            for t in 2..=HZ + 1 {
                g.tick = t;
                g.buildings();
            }
            let expected = 50. + 150. * 0.25 * (1. + 0.25 * rank as f32);
            assert!((g.field.units[0].hp - expected).abs() < 0.002);
        }
        for (rank, doubled) in [(0, false), (1, false), (3, true), (5, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 85, rank);
            deployer_card(&mut g, 86, u32::from(doubled));
            place_at(&mut g, 1900., 2050., 1);
            g.field.units[0].hit(75., 2, 999, &mut g.journal);
            g.tick = 4 * HZ;
            g.buildings();
            let healing = 1.5 * rank as f32;
            assert_eq!(g.field.units[0].hp, 75. + healing);
            g.tick = 5 * HZ;
            g.buildings();
            assert_eq!(
                g.field.units[0].hp,
                75. + healing * if doubled { 3. } else { 2. }
            );
        }
        let mut g = deployer_fixture();
        deployer_card(&mut g, 87, 1);
        deployer_card(&mut g, 88, 1);
        place_at(&mut g, 1900., 2050., 1);
        g.field.units[0].hit(160., 2, 999, &mut g.journal);
        assert_eq!((g.field.units[0].hp, g.field.units[0].shield), (1., 30.));
        g.spawn("reptiloid", [2050., 2050.]).unwrap();
        g.enemies[0].hp = 10000.;
        for second in 1..=8 {
            g.tick = second * HZ;
            g.buildings();
            assert!(g.field.units[0].disabled);
            assert_eq!(g.enemies[0].hp, 10000.);
            assert_eq!(g.field.units[0].hp, 1. + 7.5 * second as f32);
        }
        g.tick += 1;
        g.buildings();
        assert!(!g.field.units[0].disabled);
        assert!(g.enemies[0].hp < 10000.);
        g.field.units[0].hit(999., g.tick, 999, &mut g.journal);
        assert_eq!(g.field.units[0].hp, 0.);
    }

    #[test]
    fn deployer_wave_boost_damage_repair_and_construction_refill_are_actual() {
        for (rank, doubled) in [(0, false), (1, false), (3, true), (5, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 89, rank);
            deployer_card(&mut g, 90, rank);
            deployer_card(&mut g, 91, u32::from(doubled));
            deployer_card(&mut g, 93, u32::from(doubled));
            place_at(&mut g, 1900., 2050., 1);
            g.field.units[0].hp = 75.;
            g.players.get_mut(&6).unwrap().secondary = true;
            g.spawn("reptiloid", [2050., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = HZ;
            g.buildings();
            let boost = (1. + 0.25 * rank as f32) * if doubled { 2. } else { 1. };
            assert!((10000. - g.enemies[0].hp - 12. * (1. + boost)).abs() < 0.002);
            assert_eq!(g.field.units[0].hp, 75. + 7.5 * rank as f32);
            assert_eq!(g.players[&6].kit.stock, if doubled { 3 } else { 2 });
            g.field.units[0].cooldown = 0.;
            g.tick = 9 * HZ;
            let before = g.enemies[0].hp;
            let hp = g.field.units[0].hp;
            g.buildings();
            assert_eq!(before - g.enemies[0].hp, 12.);
            assert_eq!(g.field.units[0].hp, hp);
        }
    }

    #[test]
    fn deployer_wave_recharge_reserves_match_real_casts_and_hud() {
        for rank in 0..=3 {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 92, rank);
            deployer_card(&mut g, 99, rank);
            let (alt, shift) = (20 * HZ, 12 * HZ);
            for t in 1..=rank + 2 {
                let p = g.players.get_mut(&6).unwrap();
                p.secondary = true;
                p.shift = true;
                g.tick = t;
                g.buildings();
                let p = g.players.get_mut(&6).unwrap();
                let cast = t.min(rank + 1);
                assert_eq!(p.kit.active, cast + 8 * HZ);
                assert_eq!(p.boost_until, cast + 4 * HZ);
                p.read_gauges(t);
                if rank > 0 {
                    let stock = [rank + 1 - cast, rank + 1];
                    assert_eq!(p.gauges.alt_stock, Some(stock));
                    assert_eq!(p.gauges.shift_stock, Some(stock));
                    assert_eq!(p.gauges.alt[1], 1 + alt);
                    assert_eq!(p.gauges.shift[1], 1 + shift);
                    for (cd, bars) in [(alt, &p.gauges.alt_bars), (shift, &p.gauges.shift_bars)] {
                        assert_eq!(bars.len(), cast as usize);
                        for (i, bar) in bars.iter().enumerate() {
                            let start = 1 + i as u32;
                            assert_eq!(*bar, [start, start + cd]);
                        }
                    }
                }
            }
            g.tick = 1 + shift;
            g.players.get_mut(&6).unwrap().shift = true;
            g.buildings();
            assert_eq!(g.players[&6].boost_until, 1 + shift + 4 * HZ);
            g.tick = 1 + alt;
            g.players.get_mut(&6).unwrap().secondary = true;
            g.buildings();
            assert_eq!(g.players[&6].kit.active, 1 + alt + 8 * HZ);
        }
    }

    #[test]
    fn deployer_wave_shift_barriers_armor_and_recovery_follow_real_sources() {
        for (rank, learned) in [(0, false), (1, true), (3, true), (5, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 94, rank);
            deployer_card(&mut g, 95, rank);
            for card in 96..=98 {
                deployer_card(&mut g, card, u32::from(learned));
            }
            place_at(&mut g, 1900., 2050., 1);
            let ally = g.players.get_mut(&1).unwrap();
            ally.x = 1900.;
            ally.y = 2150.;
            let ally_speed = ally.speed(2);
            let ally = g.players.get_mut(&2).unwrap();
            ally.x = 2400.;
            ally.y = 2050.;
            let p = g.players.get_mut(&6).unwrap();
            let armor = p.armor();
            let regen = p.recovery();
            p.shift = true;
            g.tick = 2;
            g.buildings();
            let barrier = 30. * (1. + 0.25 * rank as f32);
            let p = &g.players[&6];
            assert_eq!(p.protection.shield, barrier);
            assert_eq!(p.armor(), armor + 10. * rank as f32);
            assert_eq!(g.field.units[0].shield, if learned { barrier } else { 0. });
            assert_eq!(
                g.players[&1].protection.shield,
                if learned { barrier } else { 0. }
            );
            assert_eq!(g.players[&2].protection.shield, 0.);
            assert_eq!(g.players[&1].speed(2), ally_speed);
            let p = g.players.get_mut(&6).unwrap();
            p.hp = 50.;
            p.restore(p.recovery());
            assert_eq!(p.hp, 50. + regen * if learned { 3. } else { 1. });
            // The barrier can outlast the four-second acceleration.
            g.tick = 2 + 4 * HZ;
            g.buildings();
            let p = g.players.get_mut(&6).unwrap();
            assert_eq!(p.armor(), armor);
            assert_eq!(p.recovery(), regen * if learned { 3. } else { 1. });
            p.replenish(Source::Reserve, 100.);
            p.hit(g.tick, barrier * (100. + armor) / 100.);
            assert_eq!(p.protection.shield, 100.);
            assert_eq!(p.recovery(), regen);
        }
    }

    fn deployer_legend(g: &mut Game, id: u32) {
        g.lab_level(1, 6, &format!("deployer.boss.{id:03}"), 1, true)
            .unwrap();
    }

    #[test]
    fn deployer_legend_repair_uses_real_hp_loss_and_local_level_scales_damage() {
        for (double, dominance) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 19, 1);
            deployer_legend(&mut g, 2);
            if double {
                deployer_legend(&mut g, 6);
            }
            if dominance {
                deployer_legend(&mut g, 9);
            }
            place_at(&mut g, 1900., 2050., 1);
            let lv = if double { 4. } else { 2. };
            let max = 150. * (1. + 0.2 * lv);
            assert!((g.field.units[0].hp - max).abs() < 0.001);
            g.field.units[0].hp = 100.;
            g.spawn("reptiloid", [2050., 2050.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 2;
            g.buildings();
            let want = 12. * (1. + 0.15 * lv) * if dominance { 1.5 } else { 1. };
            let dealt = 10000. - g.enemies[0].hp;
            assert!((dealt - want).abs() < 0.002);
            assert!((g.field.units[0].hp - 100. - dealt * 0.05).abs() < 0.001);
            let hp = g.field.units[0].hp;
            g.enemies[0].hp = 4.;
            g.field.units[0].cooldown = 0.;
            g.tick = 3;
            g.buildings();
            assert_eq!(g.enemies[0].hp, 0.);
            assert!((g.field.units[0].hp - hp - 0.2).abs() < 0.001);
        }
    }

    #[test]
    fn deployer_legend_siege_complex_hits_three_independent_targets() {
        let mut g = deployer_fixture();
        deployer_legend(&mut g, 7);
        g.players.get_mut(&6).unwrap().kit.profile = 1;
        place_at(&mut g, 1900., 2050., 1);
        for y in [1800., 2050., 2300.] {
            g.spawn("reptiloid", [2150., y]).unwrap();
        }
        for e in &mut g.enemies {
            e.hp = 10000.;
        }
        shoot_and_resolve_strikes(&mut g, 3);
        assert!(g.enemies.iter().all(|e| e.hp == 9920.));
    }

    #[test]
    fn deployer_legend_continuous_fire_ramps_then_decays_during_idle() {
        let mut g = deployer_fixture();
        deployer_legend(&mut g, 8);
        place_at(&mut g, 1900., 2050., 1);
        g.spawn("reptiloid", [2050., 2050.]).unwrap();
        g.enemies[0].hp = 10000.;
        let mut first = None;
        let mut previous = 10000.;
        for t in 2..=8 * HZ {
            g.tick = t;
            g.buildings();
            if g.enemies[0].hp != previous {
                let origin = *first.get_or_insert(t);
                let damage = 12. * (1. + 0.02 * (t - origin) as f32 / HZ as f32);
                assert!((previous - g.enemies[0].hp - damage).abs() < 0.002);
                previous = g.enemies[0].hp;
            }
        }
        assert!(g.field.units[0].building.chain > 6 * HZ);
        g.enemies.clear();
        for t in 8 * HZ + 1..=16 * HZ {
            g.tick = t;
            g.buildings();
        }
        assert_eq!(g.field.units[0].building.chain, 0);
        g.spawn("reptiloid", [2050., 2050.]).unwrap();
        g.enemies[0].hp = 10000.;
        g.tick += 1;
        g.buildings();
        assert_eq!(g.enemies[0].hp, 9988.);
    }

    #[test]
    fn deployer_legend_network_shares_remote_support_and_cover_once() {
        for learned in [false, true] {
            let mut g = deployer_fixture();
            deployer_card(&mut g, 3, 1);
            deployer_card(&mut g, 4, 1);
            deployer_card(&mut g, 22, 1);
            if learned {
                deployer_legend(&mut g, 11);
                deployer_legend(&mut g, 12);
            }
            g.players.get_mut(&6).unwrap().x = 2100.;
            let p = g.players.get_mut(&1).unwrap();
            p.x = 2510.;
            p.y = 2050.;
            p.hp = 50.;
            g.players.get_mut(&6).unwrap().kit.profile = 4;
            place_at(&mut g, 1900., 2050., 1);
            g.players.get_mut(&6).unwrap().kit.profile = 3;
            place_at(&mut g, 2120., 2050., 2);
            g.players.get_mut(&6).unwrap().kit.profile = 0;
            place_at(&mut g, 2340., 2050., 3);
            // Align one actual generator pulse with the station's healing tick.
            g.field.units[0].building.pulse = HZ;
            g.tick = HZ;
            g.buildings();
            let p = g.players.get_mut(&1).unwrap();
            let heal = if learned { 5.5 } else { 0. };
            assert_eq!(p.hp, 50. + heal);
            assert_eq!(p.protection.shield, if learned { 22. } else { 0. });
            let before = p.hp;
            let armor = p.armor();
            let expected = if learned {
                4000. / (100. + armor) - 22.
            } else {
                (8000. / (100. + armor)).min(before)
            };
            p.hit(HZ + 1, 80.);
            assert!((before - p.hp - expected).abs() < 0.001);
            assert_eq!(p.protection.shield, 0.);
        }
    }

    #[test]
    fn deployer_legend_revolution_counts_past_bosses_real_slots_and_recharge() {
        for completed in [0, 3, 4, 20, 36] {
            let mut g = deployer_fixture();
            g.players.get_mut(&6).unwrap().stats.completed = completed;
            deployer_legend(&mut g, 13);
            let bosses = completed / 4;
            let tick = (20. * HZ as f32 / (1. + 0.15 * bosses as f32)).ceil() as u32;
            for j in 0..9 {
                let t = 1 + j * 20 * HZ;
                place_at(
                    &mut g,
                    1900. + 140. * (j % 3) as f32,
                    1910. + 140. * (j / 3) as f32,
                    t,
                );
                assert_eq!(g.players[&6].charges, vec![t + tick]);
                assert_eq!(g.players[&6].kit.slots, (8 + 2 * bosses) as usize);
            }
            assert_eq!(g.field.units.len(), if bosses == 0 { 8 } else { 9 });
        }
    }

    #[test]
    fn deployer_legend_aegis_requires_link_and_caps_real_objective_barrier() {
        let mut g = deployer_fixture();
        g.setup_objectives();
        for o in &mut g.objectives {
            o.x = 1000.;
            o.y = 1000.;
        }
        deployer_legend(&mut g, 15);
        deployer_card(&mut g, 8, 5);
        g.players.get_mut(&6).unwrap().kit.profile = 4;
        for j in 0..7 {
            let t = 1 + j * 3 * HZ;
            place_at(
                &mut g,
                1900. + 130. * (j % 3) as f32,
                1920. + 130. * (j / 3) as f32,
                t,
            );
            g.tick = t + 3 * HZ - 1;
            g.buildings();
            let o = g.objectives.iter().find(|o| o.critical).unwrap();
            let n = if j == 0 { 0 } else { (j + 1).min(6) };
            assert!((o.protection.shield - o.max_hp * 0.05 * n as f32).abs() < 0.001);
        }
        let o = g.objectives.iter_mut().find(|o| o.critical).unwrap();
        let hp = o.hp;
        o.damage(g.tick, o.protection.shield * 0.5);
        assert_eq!(o.hp, hp);
        assert!(o.protection.shield < o.max_hp * 0.3);
        g.tick += 3 * HZ;
        g.buildings();
        let o = g.objectives.iter().find(|o| o.critical).unwrap();
        assert!((o.protection.shield - o.max_hp * 0.3).abs() < 0.001);
    }

    #[test]
    fn deployer_legend_support_evolution_uses_actual_healing_not_idle_ticks() {
        let mut g = deployer_fixture();
        deployer_card(&mut g, 3, 1);
        deployer_legend(&mut g, 4);
        g.players.get_mut(&6).unwrap().kit.profile = 3;
        place_at(&mut g, 1900., 2050., 1);
        for p in g.players.values_mut() {
            p.x = 1900.;
            p.y = 2150.;
        }
        let mut total = 0.;
        for second in 1..=200 {
            for p in g.players.values_mut() {
                p.hp = 50.;
            }
            g.tick = second * HZ;
            g.buildings();
            let healing: f32 = g.players.values().map(|p| p.hp - 50.).sum();
            assert!(healing > 0.);
            total += healing;
            if total < 5000. {
                assert_eq!(g.field.units[0].level, 0);
            } else {
                g.tick += 1;
                g.buildings();
                assert_eq!(g.field.units[0].level, 1);
                break;
            }
        }
        assert!(total >= 5000.);
        let work = g.field.units[0].building.work;
        for p in g.players.values_mut() {
            p.hp = p.max_hp as f32;
        }
        g.tick += HZ - 1;
        g.buildings();
        assert_eq!(g.field.units[0].building.work, work);
    }

    #[test]
    fn deployer_legend_defensive_complex_counts_five_distinct_support_profiles() {
        fn damage(learned: bool) -> (f32, f32) {
            let mut g = deployer_fixture();
            if learned {
                deployer_legend(&mut g, 10);
            }
            for card in 3..=7 {
                deployer_card(&mut g, card, 1);
            }
            deployer_card(&mut g, 8, 5);
            g.players.get_mut(&6).unwrap().x = 2050.;
            place_at(&mut g, 2050., 2050., 1);
            for (j, point) in [
                [1900., 2050.],
                [2050., 1900.],
                [2200., 2050.],
                [2050., 2200.],
                [1900., 1900.],
            ]
            .into_iter()
            .enumerate()
            {
                g.players.get_mut(&6).unwrap().kit.profile = j as u32 + 3;
                place_at(&mut g, point[0], point[1], j as u32 + 2);
            }
            assert_eq!(g.field.units.len(), 6);
            g.spawn("reptiloid", [2350., 2200.]).unwrap();
            g.enemies[0].hp = 10000.;
            g.tick = 7;
            g.buildings();
            let first = 10000. - g.enemies[0].hp;
            g.field.units.retain(|u| u.profile == 0);
            g.field.units[0].cooldown = 0.;
            g.tick = 8;
            let hp = g.enemies[0].hp;
            g.buildings();
            (first, hp - g.enemies[0].hp)
        }
        let plain = damage(false);
        let boosted = damage(true);
        assert!(plain.0 > 0.);
        assert!((boosted.0 / plain.0 - 3.5).abs() < 0.001);
        assert_eq!(plain.1, 12.);
        assert_eq!(boosted.1, 12.);
    }

    #[test]
    fn deployer_legend_server_is_unique_and_ordinary_blueprint_restores_local_level() {
        let mut g = deployer_fixture();
        deployer_legend(&mut g, 5);
        deployer_legend(&mut g, 14);
        deployer_card(&mut g, 19, 1);
        g.players.get_mut(&6).unwrap().kit.profile = 8;
        place_at(&mut g, 1900., 2050., 1);
        assert_eq!(g.field.units.len(), 1);
        let stock = g.players[&6].kit.stock;
        place_at(&mut g, 2050., 2050., 2);
        assert_eq!(g.field.units.len(), 1);
        assert_eq!(g.players[&6].kit.stock, stock);
        assert!(!g.players[&6].kit.preview.unwrap().2);
        g.players.get_mut(&6).unwrap().kit.profile = 0;
        place_at(&mut g, 2050., 2050., 3);
        assert_eq!(g.field.units[1].level, 2);
        g.field.units[1].level = 3;
        let old = g.field.units[1].id;
        g.field.units[1].hit(10000., 4, 999, &mut g.journal);
        g.tick = 4;
        g.building_deaths();
        g.field.units.retain(|u| u.hp > 0.);
        place_at(&mut g, 2050., 2050., 5);
        assert_eq!(g.field.units.len(), 2);
        assert_eq!(g.field.units[1].level, 3);
        assert_ne!(g.field.units[1].id, old);
        assert_eq!(g.players[&6].kit.stock, 0);
    }

    #[test]
    fn megastructure_counts_full_sets_and_one_server_in_the_linked_component() {
        fn measure(sets: usize, server: bool, connected: bool, mega: bool) -> (f32, f32) {
            let mut p = Player {
                class: Some(5),
                ..Default::default()
            };
            for key in ["deployer.wave.022", "deployer.boss.014"] {
                p.levels.insert(key.into(), 1);
            }
            if mega {
                p.levels.insert("deployer.boss.001".into(), 1);
            }
            p.refresh_build();
            let mut units: Vec<_> = (0..sets * 8)
                .map(|i| {
                    let x = 1700. + 44. * (i % 6) as f32;
                    let y = 2060. + 44. * (i / 6) as f32;
                    let mut u = Unit::new(i as u32 + 1, 1, true, [x, y]);
                    u.profile = (i % 8) as u32;
                    u
                })
                .collect();
            let mut cache = Network::default();
            let mut lines = vec![];
            graph(&mut units, &p, 1, &mut lines, &mut cache);
            if server {
                let mut u = Unit::new(100, 1, true, [1700., 2016.]);
                u.profile = 8;
                units.push(u);
                lines.clear();
                graph(&mut units, &p, 2, &mut lines, &mut cache);
                assert_eq!(units[0].component, units.last().unwrap().component);
                if !connected {
                    units.last_mut().unwrap().x += 900.;
                    lines.clear();
                    graph(&mut units, &p, 3, &mut lines, &mut cache);
                    assert_ne!(units[0].component, units.last().unwrap().component);
                }
            }
            (units[0].max_hp, units[0].building.effect)
        }
        let close = |value: f32, expected: f32| {
            assert!((value - expected).abs() < 0.00001, "{value} != {expected}")
        };
        for (sets, mult) in [(1, 2.4), (2, 3.8), (3, 5.2)] {
            let base = measure(sets, false, false, false);
            let standalone = measure(sets, false, false, true);
            let server = measure(sets, true, true, true);
            let severed = measure(sets, true, false, true);
            close(standalone.0 / base.0, mult);
            close(standalone.1 / base.1, mult);
            close(server.0 / base.0, mult + 0.2);
            close(server.1 / base.1, (mult + 0.2) * 2.);
            close(severed.0 / base.0, mult);
            close(severed.1 / base.1, mult);
        }
    }
}
