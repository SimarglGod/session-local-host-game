use super::*;
#[derive(Default)]
pub(super) struct Motion {
    pub(super) brain: profiles::Brain,
    pub(super) armor: Option<f32>,
    network_final: bool,
    velocity: [f32; 2],
    target: [f32; 2],
    contacts: Vec<u32>,
}
use rand::Rng;
use std::sync::OnceLock;

#[derive(Serialize, Deserialize)]
pub(super) struct Template<'a> {
    pub(super) key: &'a str,
    name: &'a str,
    fam: usize,
    role: &'a str,
    hp: f32,
    r: f32,
    spd: f32,
    cost: f32,
    boss: bool,
}
impl Template<'_> {
    pub(super) fn radius(&self) -> f32 {
        if self.key == "samorodok" {
            128.
        } else {
            self.r
        }
    }
}
pub(super) fn roster() -> &'static [Template<'static>] {
    static ALL: OnceLock<Vec<Template<'static>>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../data/enemies.json")).unwrap())
}
#[derive(Deserialize)]
struct Balance {
    counts: [[usize; 3]; 9],
    scale: [[f32; 3]; 4],
    boss_hp: [f32; 9],
    boss_party_scale: [f32; 8],
    extra_player: f32,
    period: [u32; 9],
    volleys: [usize; 9],
}
fn balance() -> &'static Balance {
    static DATA: OnceLock<Balance> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/campaign.json")).expect("campaign balance")
    })
}
fn weight(index: usize) -> u32 {
    (roster()[index].cost * 100.).round() as u32
}
impl Game {
    pub(super) fn intensity(&self) -> f32 {
        if !self.mode.campaign() && self.scenario.is_none() {
            return 1.;
        }
        balance().scale[self.run.difficulty as usize][2]
            * (1. + 0.035 * ((self.wave - 1) / 4) as f32)
    }
    fn live_small_party_count(&self) -> bool {
        self.mode == Mode::Campaign
            && (1..=4).contains(&self.players.len())
            && matches!(self.run.difficulty, 1 | 2)
    }

    fn twin_solo_lane_policy(&self) -> u8 {
        if self.mode == Mode::Campaign
            && self.map_id == "twin"
            && self.players.len() == 1
            && matches!(self.run.difficulty, 1 | 2)
            && self.wave % 4 != 0
        {
            if self.offline_calibration {
                self.offline_twin_solo_lane
            } else {
                // Both bases remain critical. One player gets a fixed,
                // announced alternating side and time to cross the map.
                3
            }
        } else {
            0
        }
    }

    fn twin_solo_travel_ticks(&self) -> u32 {
        if self.wave == 1 { 8 * HZ } else { 16 * HZ }
    }

    pub(super) fn plan_wave(&mut self) {
        let stage = ((self.wave - 1) / 4) as usize;
        let slot = ((self.wave - 1) % 4) as usize;
        self.run.budget = [150, 150, 200, 0][slot];
        self.run.credited = 0;
        self.run.killed = 0;
        self.run.pending.clear();
        if slot == 3 {
            self.run.pending.push(stage % 9);
            if self.mode == Mode::Endless && stage >= 9 {
                self.run.pending.push((stage + 5) % 9);
            }
        } else {
            let pool: Vec<_> = roster()
                .iter()
                .enumerate()
                .filter(|(_, t)| !t.boss && (self.mode == Mode::Endless || t.fam <= stage))
                .map(|(i, _)| i)
                .collect();
            let party = self.players.len().clamp(1, 8) as f32;
            // Geometric mean between linear enemy count per player and
            // equal total enemy HP per player, using the existing HP scale.
            // No current DPS/health measurement or adaptive difficulty.
            let scale_opening = if self.offline_calibration {
                self.offline_opening_party_count
            } else {
                self.live_small_party_count()
            };
            let scale_later = if self.offline_calibration {
                self.offline_party_count_all
            } else {
                self.live_small_party_count()
            };
            let count_scale =
                if self.mode == Mode::Campaign && (scale_later || scale_opening && stage == 0) {
                    let hp = balance().extra_player;
                    party / 8. * ((1. + 7. * hp) / (1. + (party - 1.) * hp)).sqrt()
                } else {
                    1.
                };
            let count = (balance().counts[stage.min(8)][slot] as f32
                * balance().scale[self.run.difficulty as usize][0]
                * count_scale)
                .round()
                .max(1.) as usize;
            for _ in 0..count {
                self.run
                    .pending
                    .push(pool[self.rng.random_range(0..pool.len())]);
            }
        }
        self.run.remaining = self.run.pending.len() as u32;
        self.run.total = self.run.pending.iter().copied().map(weight).sum();
        self.run.solo_lane =
            (self.twin_solo_lane_policy() == 3).then(|| progression::SoloLaneCue {
                side: (self.wave - (self.wave - 1) / 4) as usize % 2,
                opens_at: self.wave_start + self.twin_solo_travel_ticks(),
            });
        if self.twin_solo_lane_policy() < 2 {
            self.deploy();
        }
    }
    fn deploy(&mut self) {
        let stage = (self.wave - 1) / 4;
        let easy = self.run.difficulty == 0;
        let batch = if self.wave % 4 == 0 {
            2
        } else if easy {
            3 + stage as usize
        } else {
            // Deploy old counts gradually. Start with one advance party per
            // second and increase pressure as more upgrades become available.
            let party = usize::from(self.players.len() >= 5 && self.map_id != "twin");
            1 + party + (stage as usize * stage as usize) / 5
        };
        for _ in 0..batch {
            let Some(idx) = self.run.pending.pop() else {
                break;
            };
            let t = &roster()[idx];
            let r = t.radius();
            let [cx, cy] = self.center();
            let (x, y) = if t.boss {
                let offset = if self.enemies.is_empty() { 0. } else { 220. };
                (cx + offset, cy - 224.)
            } else {
                let i = self
                    .rng
                    .random_range(0..self.objectives.iter().filter(|o| o.critical).count());
                // Preserve the RNG draw and actual planned enemy types.
                // The fixed solo schedule chooses the announced side for
                // this wave; the next ordinary wave uses the opposite side.
                let i = match self.twin_solo_lane_policy() {
                    3 => (self.wave - (self.wave - 1) / 4) as usize % 2,
                    1 | 2 => self.wave as usize % 2,
                    _ => i,
                };
                let o = &self.objectives[i];
                let angle = self.rng.random_range(0.0..std::f32::consts::TAU);
                let d = self.rng.random_range(340.0..540.0);
                (o.x + angle.cos() * d, o.y + angle.sin() * d)
            };
            let point = (0..128)
                .map(|i| {
                    let a = i as f32 * 2.4;
                    let d = (i as f32).sqrt() * 30.;
                    [x + a.cos() * d, y + a.sin() * d]
                })
                .find(|&[a, b]| {
                    self.map.free(a, b, r.max(22.))
                        && (t.boss || self.flow.route([a, b]).is_some())
                        && self
                            .players
                            .values()
                            .all(|p| (p.x - a).hypot(p.y - b) > 75.)
                })
                .unwrap_or([cx, cy - 224.]);
            self.spawn_profile(idx, point);
        }
    }
    pub(super) fn mob_hp(&self, base: f32) -> f32 {
        let cfg = balance();
        base * (cfg.scale[self.run.difficulty as usize][1]
            * (1. + self.players.len().saturating_sub(1) as f32 * cfg.extra_player))
            * (1. + (self.wave.saturating_sub(1) / 4) as f32 * 0.09)
    }
    pub(super) fn spawn_profile(&mut self, idx: usize, point: [f32; 2]) {
        let t = &roster()[idx];
        let r = t.radius();
        let stage = (self.wave - 1) / 4;
        let party = self.players.len() - 1;
        let scale = balance().scale[self.run.difficulty as usize][1];
        let hp = if t.boss {
            balance().boss_hp[idx]
                * balance().boss_party_scale[party]
                * (1. + (stage / 9) as f32)
                * scale
        } else {
            self.mob_hp(t.hp)
        };
        self.next += 1;
        let mut motion = Motion {
            armor: profiles::armor(t.key),
            ..Default::default()
        };
        if matches!(t.key, "imaginary" | "phantom") {
            motion.brain.initialize_imaginary(self.tick, point);
        } else if t.key == "dbtwins" {
            motion.brain.initialize_twin(self.tick);
        }
        self.journal.note_enemy(self.next, t.key);
        self.enemies.push(Enemy {
            spectral: matches!(t.key, "imaginary" | "phantom"),
            signal: Default::default(),
            status: Default::default(),
            motion,
            condition: Default::default(),
            id: self.next,
            art: t.key,
            boss: t.boss,
            elite: t.role == "elite",
            role: t.role,
            speed: t.spd * 0.72,
            weight: weight(idx),
            x: point[0],
            y: point[1],
            r,
            hp,
            max_hp: hp,
            protection: Protection {
                shield: if t.key == "resistor" {
                    profiles::resistor().0 * 0.5
                } else {
                    0.
                },
                ..Default::default()
            },
        });
        if t.key == "matrix" {
            self.init_matrix(self.enemies.len() - 1);
        } else if t.key == "dbtwins" {
            self.children(vec![("dbtwin_pair", self.next, point, 1)]);
        }
    }
    pub(super) fn campaign_attacks(&mut self) {
        let age = self.tick - self.wave_start;
        // The small-party opening is calibrated separately from all other
        // waves. Support and project clocks stay at their native intervals.
        // Offline replay can still select the exact historical period.
        let deployment_period = if self.offline_calibration
            && self.mode == Mode::Campaign
            && self.players.len() <= 4
            && self.wave <= 3
        {
            self.offline_opening_spawn_period
        } else if !self.offline_calibration && self.live_small_party_count() && self.wave <= 3 {
            2 * HZ
        } else {
            HZ
        };
        if age % deployment_period == 0 {
            let approach = if self.twin_solo_lane_policy() >= 2 {
                self.twin_solo_travel_ticks()
            } else if self.map_id == "twin" && self.wave == 1 && self.run.difficulty > 0 {
                6 * HZ
            } else {
                0
            };
            if age >= approach
                && !self.run.pending.is_empty()
                && self.enemies.len() < 90 + self.players.len() * 30
            {
                self.deploy();
            }
        }
        if age % HZ == 0 {
            let healers: Vec<_> = self
                .enemies
                .iter()
                .filter(|e| e.role == "support")
                .map(|e| (e.x, e.y))
                .collect();
            for (x, y) in healers {
                if let Some(e) = self
                    .enemies
                    .iter_mut()
                    .filter(|e| e.hp < e.max_hp && (x - e.x).hypot(y - e.y) < 260.)
                    .min_by(|a, b| (a.hp / a.max_hp).total_cmp(&(b.hp / b.max_hp)))
                {
                    let amount = combat::heal(
                        &mut e.hp,
                        e.max_hp,
                        e.max_hp * 0.1 * e.condition.healing(self.tick),
                    );
                    self.journal
                        .record(self.tick, "heal", e.id, e.id, [e.x, e.y], amount);
                }
            }
            let reinforce = self.run.projects.contains(&6);
            let security = self.run.projects.contains(&12);
            for o in self
                .objectives
                .iter_mut()
                .filter(|o| o.critical && o.hp > 0.)
            {
                if reinforce {
                    o.protection.shield = o.protection.shield.max(
                        (o.protection.shield + o.max_hp * if security { 0.015 } else { 0.01 })
                            .min(o.max_hp * 0.15),
                    );
                }
                if security && age % (6 * HZ) == 0 {
                    for e in self.enemies.iter_mut().filter(|e| !e.boss) {
                        let d = (e.x - o.x).hypot(e.y - o.y);
                        if d > 0. && d <= 180. {
                            let (nx, ny) =
                                (e.x + 90. * (e.x - o.x) / d, e.y + 90. * (e.y - o.y) / d);
                            if self.map.free(nx, ny, e.r) {
                                e.x = nx;
                                e.y = ny;
                            }
                        }
                    }
                }
            }
        }
        if self.wave % 4 != 0 && self.scenario.is_none() {
            return;
        }
        let mut warnings = vec![];
        let mut radial_warnings = vec![];
        let mut sources = vec![];
        let mut formations = vec![];
        let forced = self.scenario.as_ref().and_then(|s| s.attack);
        let age = age + self.scenario.as_ref().map_or(0, |s| s.phase * HZ * 3);
        let intensity = self.intensity();
        for e in self.enemies.iter_mut().filter(|e| e.boss) {
            let i = roster()[..9].iter().position(|t| t.key == e.art).unwrap();
            let distance = |x: f32, y: f32| (e.x - x).hypot(e.y - y);
            let player = self
                .players
                .values()
                .filter(|p| p.online && p.hp > 0. && distance(p.x, p.y) < 720.)
                .min_by(|a, b| distance(a.x, a.y).total_cmp(&distance(b.x, b.y)));
            let o = self
                .objectives
                .iter()
                .filter(|o| o.critical)
                .min_by(|a, b| distance(a.x, a.y).total_cmp(&distance(b.x, b.y)))
                .unwrap();
            let (tx, ty) = if let Some(p) = player
                && !(i == 6 && e.hp < 0.2 * e.max_hp)
            {
                (p.x, p.y)
            } else {
                (o.x, o.y)
            };
            let aim = (ty - e.y).atan2(tx - e.x);
            let (sy, sx) = aim.sin_cos();
            let phase = (age - 1) % (3 * HZ);
            let cycle = (age - 1) / (3 * HZ);
            // The profile can be selected in isolation, using the same cast
            // and world collision tests as the normal teacher rotation.
            let final_network = i == 6 && !e.motion.network_final && e.hp <= 0.2 * e.max_hp;
            let cast_family = match forced {
                Some(2) => self.tick == 1,
                Some(_) => false,
                None => final_network || phase == 0 && cycle % 4 == 1,
            };
            if i < 8 && cast_family {
                self.journal.record(
                    self.tick,
                    "formation",
                    e.id,
                    i as u32,
                    [tx, ty],
                    cycle as f32,
                );
                let mut spawn = |kind, pos, n| formations.push((kind, e.id, pos, n));
                let at = [e.x, e.y];
                match i {
                    0 => spawn("antilev", at, 1),
                    1 => {
                        spawn("many", at, 1);
                        spawn("much", [tx - aim.cos() * 240., ty - aim.sin() * 240.], 1);
                    }
                    2 => {
                        spawn("tracemode", at, 1);
                        // Recompute the final block from the current target.
                        // A new warning is independent of every older block.
                        warnings.push((tx + sy * 145., ty - sx * 145.));
                    }
                    3 => spawn("recursion", at, 1),
                    4 => {
                        let (ex, ey) = self
                            .players
                            .values()
                            .filter(|p| p.online && p.hp > 0.)
                            .max_by(|a, b| {
                                (a.x - tx)
                                    .hypot(a.y - ty)
                                    .total_cmp(&(b.x - tx).hypot(b.y - ty))
                            })
                            .filter(|p| (p.x - tx).hypot(p.y - ty) > 120.)
                            .map_or((e.x, e.y), |p| (p.x, p.y));
                        let steps = ((ex - tx).hypot(ey - ty) / 122.).ceil().max(1.) as u32;
                        for n in 0..=steps {
                            let f = n as f32 / steps as f32;
                            let (x, y) = (tx + (ex - tx) * f, ty + (ey - ty) * f);
                            if self.map.free(x, y, 1.) {
                                warnings.push((x, y));
                            }
                        }
                        spawn("elecnode", at, 1);
                    }
                    5 => {
                        spawn("dbrat", at, 2);
                        spawn("dbduplicate", at, 1);
                    }
                    6 => {
                        e.motion.network_final |= final_network;
                        let n = if final_network {
                            10
                        } else {
                            2 + self.players.len()
                        };
                        for j in 0..n {
                            let a = std::f32::consts::TAU * j as f32 / n as f32 + cycle as f32;
                            for r in [280., 225., 325., 170.] {
                                let (x, y) = (o.x + r * a.cos(), o.y + r * a.sin());
                                if self.map.free(x, y, 21.) {
                                    spawn("nnet", [x, y], 1);
                                    break;
                                }
                            }
                        }
                    }
                    _ => {
                        spawn("admin", at, 1);
                        spawn("dspmodule", at, 1);
                    }
                }
            }
            if i == 8 {
                // Warn about the body-centered burst before the unchanged
                // scheduled cast. Aim is still sampled only at launch.
                // Forced isolated attacks intentionally begin at tick one.
                if forced.is_none()
                    && exam::schedule(age + HZ / 2).is_some_and(|(kind, _)| exam::radial(kind))
                {
                    radial_warnings.push((e.id, e.x, e.y, e.r + R + 6.));
                }
                let cast = match forced {
                    Some(k) => (self.tick == 1).then_some((k, (age - 1) / (3 * HZ))),
                    None => exam::schedule(age),
                };
                if let Some((kind, group)) = cast {
                    let start = warnings.len();
                    exam::cast(
                        kind,
                        group,
                        e,
                        &self.map,
                        aim,
                        [tx, ty],
                        &mut warnings,
                        &mut self.bullets,
                        &mut self.next,
                        self.tick,
                    );
                    let mut j = start;
                    while j < warnings.len() {
                        let (x, y) = warnings[j];
                        if !self.map.free(x, y, 1.) {
                            warnings.swap_remove(j);
                        } else {
                            j += 1;
                        }
                    }
                    self.journal
                        .record(self.tick, "exam_cast", e.id, kind, [tx, ty], group as f32);
                }
            } else if phase == 0 && (forced.is_none() || forced == Some(0) && self.tick == 1) {
                e.motion.target = [tx, ty];
                e.motion.contacts.clear();
                let mut pattern = vec![(tx, ty)];
                match i {
                    1 => {
                        for sign in [-1., 1.] {
                            pattern.push((tx + sign * 190. * sy, ty - sign * 190. * sx));
                        }
                    }
                    2 => {
                        for j in 1..4 {
                            pattern.push((
                                e.x + (tx - e.x) * j as f32 / 4.,
                                e.y + (ty - e.y) * j as f32 / 4.,
                            ));
                        }
                    }
                    3 => {
                        for p in self
                            .players
                            .values()
                            .filter(|p| p.hp > 0. && p.online && (p.x - tx).hypot(p.y - ty) > 150.)
                        {
                            pattern.push((p.x, p.y));
                        }
                    }
                    4 => {
                        for j in -2..=2 {
                            if j != 0 {
                                pattern.push((
                                    tx + j as f32 * 168.,
                                    ty + if j % 2 == 0 { 60. } else { -60. },
                                ));
                            }
                        }
                    }
                    5 => pattern.push((tx + 160. * sx, ty + 160. * sy)),
                    6 => {
                        for j in 0..6 {
                            if j != cycle % 6 {
                                let a = j as f32 * std::f32::consts::TAU / 6.;
                                pattern.push((tx + 185. * a.cos(), ty + 185. * a.sin()));
                            }
                        }
                    }
                    _ => {}
                }
                warnings.extend(
                    pattern
                        .into_iter()
                        .filter(|&(x, y)| self.map.free(x, y, 1.)),
                );
            }
            sources.resize(warnings.len(), e.id);
            let speed = e.speed * e.condition.mobility(self.tick);
            if i == 7 && !matches!(forced, Some(1 | 2)) {
                if phase == 0 && forced.is_some() {
                    e.motion.target = [tx, ty];
                    e.motion.contacts.clear();
                }
                if phase < 80 {
                    let [x, y] = e.motion.target;
                    let a = (y - e.y).atan2(x - e.x);
                    let d = self.map.distance([e.x, e.y], a, 350., e.r);
                    self.field.lines.push(specialists::Line {
                        source: Some(e.id),
                        wall_partner: None,
                        start: [e.x, e.y],
                        end: [e.x + d * a.cos(), e.y + d * a.sin()],
                        width: e.r * 2.,
                        kind: "roll",
                        until: self.tick + 1,
                    });
                }
                if phase < 80 {
                    e.motion.velocity = [0., 0.];
                }
                if phase == 80 {
                    let [x, y] = e.motion.target;
                    let a = (y - e.y).atan2(x - e.x);
                    e.motion.velocity = [a.cos() * 600., a.sin() * 600.];
                }
                if phase > 116 {
                    for v in &mut e.motion.velocity {
                        *v *= 0.945;
                    }
                }
            } else if i == 7 {
                e.motion.velocity = [0., 0.];
            } else if i == 8 {
                e.motion.velocity = if player.is_some() {
                    exam::motion(age, distance(tx, ty), speed, aim)
                } else {
                    [sx * speed, sy * speed]
                };
            } else {
                let desired = [145., 255., 300., 200., 175., 165., 240., 0., 210.][i];
                let approach = ((distance(tx, ty) - desired) / 100.).clamp(-0.65, 1.);
                let orbit = if player.is_none() {
                    0.
                } else {
                    match i {
                        0 => 0.55,
                        1 => -0.65,
                        2 => {
                            if cycle % 2 == 0 {
                                1.
                            } else {
                                -1.
                            }
                        }
                        3 => 0.,
                        4 => 2. * (age as f32 * 0.05).sin(),
                        5 => 0.25,
                        6 => -0.75,
                        _ => 1.5 * (age as f32 * 0.02).cos(),
                    }
                };
                let (approach, orbit) = if player.is_some() && cycle % 2 == 1 {
                    let f = phase as f32 / (3 * HZ) as f32;
                    match i {
                        0 if f < 0.24 => (2.4, 0.),
                        1 => (-0.4, (f * std::f32::consts::TAU).cos() * 1.7),
                        2 if f < 0.5 => (1.4, 0.),
                        3 => (0., if phase < HZ { -1.6 } else { 0.8 }),
                        4 => ((f * std::f32::consts::TAU).sin() * 1.8, 0.),
                        5 => {
                            let a = (o.y - e.y).atan2(o.x - e.x) - aim;
                            (a.cos(), a.sin())
                        }
                        6 if f > 0.6 => (2.2, 0.8),
                        _ => (approach, orbit),
                    }
                } else {
                    (approach, orbit)
                };
                e.motion.velocity = [
                    speed * (sx * approach - sy * orbit),
                    speed * (sy * approach + sx * orbit),
                ];
            }
            let [vx, vy] = e.motion.velocity;
            let start = [e.x, e.y];
            let (nx, ny) = (e.x + vx / HZ as f32, e.y + vy / HZ as f32);
            if self.map.free(nx, e.y, e.r) {
                e.x = nx
            } else {
                e.motion.velocity[0] = 0.;
            }
            if self.map.free(e.x, ny, e.r) {
                e.y = ny
            } else {
                e.motion.velocity[1] = 0.;
            }
            let end = [e.x, e.y];
            if i == 7 && (80..145).contains(&phase) && start != end {
                // Use the step the teacher actually made. A warning that ends
                // at a wall must not turn into damage on the other side.
                let [dx, dy] = [end[0] - start[0], end[1] - start[1]];
                let heading = dy.atan2(dx);
                for p in self.players.values_mut().filter(|p| p.online && p.hp > 0.) {
                    if e.motion.contacts.contains(&p.id) {
                        continue;
                    }
                    let Some(t) = contact(start, end, [p.x, p.y], e.r + R) else {
                        continue;
                    };
                    let at = [start[0] + t * dx, start[1] + t * dy];
                    let (px, py) = (p.x - at[0], p.y - at[1]);
                    let range = px.hypot(py);
                    if self.map.beam_length(at, py.atan2(px), range, 2.) < range {
                        continue;
                    }
                    e.motion.contacts.push(p.id);
                    let amount = p.hit(
                        self.tick,
                        32. * intensity * e.status.disorientation(self.tick),
                    );
                    let d = self.map.distance([p.x, p.y], heading, 92., R);
                    p.x += heading.cos() * d;
                    p.y += heading.sin() * d;
                    self.journal
                        .record(self.tick, "player_hit", e.id, p.id, [p.x, p.y], amount);
                }
            }
            if i == 8 {
                continue;
            }
            let complex_turn = i == 4
                && match forced {
                    Some(3) => self.tick == 1,
                    Some(_) => false,
                    None => phase == 0 && cycle % 4 == 2,
                };
            if complex_turn {
                for j in 0..8 {
                    let a = aim + std::f32::consts::TAU * j as f32 / 8.;
                    let (ay, ax) = a.sin_cos();
                    let [x, y] = [e.x + e.r * ax, e.y + e.r * ay];
                    if !self.map.free(x, y, 6.) {
                        continue;
                    }
                    self.next += 1;
                    self.bullets.push(Bullet {
                        flight: spam::Flight {
                            start: self.tick,
                            hostile_turn_at: self.tick + 58,
                            power: 13.75,
                            ..Default::default()
                        },
                        ignore: None,
                        id: self.next,
                        owner: e.id,
                        kind: "hostile",
                        r: 6.,
                        x,
                        y,
                        vx: ax * 250.,
                        vy: ay * 250.,
                        expires: self.tick + 205,
                    });
                }
                self.journal
                    .record(self.tick, "teacher_j_cast", e.id, 0, [e.x, e.y], 8.);
            }
            if i == 4 && forced == Some(3) {
                continue;
            }
            let period = balance().period[i];
            let period = e.condition.interval(self.tick, period);
            if matches!(forced, Some(0 | 2))
                || (if forced == Some(1) {
                    self.tick != 1
                } else {
                    age % period != 0
                })
            {
                continue;
            }
            let count = balance().volleys[i];
            let twist = age as f32 / period as f32;
            let base = match i {
                0 | 3 | 5 => twist * 0.25,
                1 | 6 => twist.sin(),
                2 | 4 => std::f32::consts::FRAC_PI_4 * (twist % 2.),
                _ => twist * 0.61,
            };
            for j in 0..count {
                let fraction = j as f32 / count as f32;
                let a = match i {
                    1 | 3 => aim + (fraction - 0.5) * 1.6,
                    2 => {
                        aim + (j % 3) as f32 * 0.19 + if j < 3 { 0. } else { std::f32::consts::PI }
                    }
                    4 => aim + std::f32::consts::FRAC_PI_2 * (j % 4) as f32 + 0.12 * (j / 4) as f32,
                    5 => aim + std::f32::consts::TAU * (j % 3) as f32 / 3. + 0.08 * (j / 3) as f32,
                    _ => base + std::f32::consts::TAU * fraction,
                };
                let speed = 140. + (i * 10 + j % 3 * 25) as f32;
                self.next += 1;
                self.bullets.push(Bullet {
                    flight: Default::default(),
                    ignore: None,
                    id: self.next,
                    owner: e.id,
                    kind: "hostile",
                    r: if i % 2 == 1 { 7. } else { 6. },
                    x: e.x,
                    y: e.y,
                    vx: a.cos() * speed,
                    vy: a.sin() * speed,
                    expires: self.tick + HZ * 6,
                });
            }
        }
        self.children(formations);
        for (source, x, y, radius) in radial_warnings {
            self.warn_from(source, x, y, radius, HZ / 2);
            let area = self.threats.last_mut().unwrap();
            area.follow_source = true;
            area.damage = 0.;
            area.hits_objectives = false;
            // Pure warning: it disappears at the spawn tick. Projectiles
            // remain the sole damaging geometry, with their original clocks.
            area.fade = area.active;
            area.end = area.active;
        }
        for ((x, y), source) in warnings.into_iter().zip(sources) {
            self.warn_from(source, x, y, 85., 80);
        }
    }
}
