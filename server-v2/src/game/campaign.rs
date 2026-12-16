use super::*;
#[derive(Default)]
pub(super) struct Motion {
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
pub(super) fn roster() -> &'static [Template<'static>] {
    static ALL: OnceLock<Vec<Template<'static>>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../data/enemies.json")).unwrap())
}
const COUNTS: [[usize; 3]; 9] = [
    [78, 105, 140],
    [140, 180, 215],
    [170, 225, 280],
    [250, 320, 420],
    [300, 410, 525],
    [450, 560, 690],
    [520, 670, 850],
    [700, 910, 1150],
    [850, 1120, 1420],
];
// Spawn count, health, damage. All scaling uses the initial team, never measured DPS.
const SCALE: [[f32; 3]; 4] = [
    [0.18, 0.42, 0.5],
    [1., 1., 1.],
    [1.2, 1.3, 1.15],
    [1.5, 1.6, 1.35],
];
fn weight(index: usize) -> u32 {
    (roster()[index].cost * 100.).round() as u32
}
impl Game {
    pub(super) fn intensity(&self) -> f32 {
        if !self.mode.campaign() {
            return 1.;
        }
        SCALE[self.run.difficulty as usize][2] * (1. + 0.035 * ((self.wave - 1) / 4) as f32)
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
            let count = (COUNTS[stage.min(8)][slot] as f32 * SCALE[self.run.difficulty as usize][0])
                .round() as usize;
            for _ in 0..count {
                self.run
                    .pending
                    .push(pool[self.rng.random_range(0..pool.len())]);
            }
        }
        self.run.remaining = self.run.pending.len() as u32;
        self.run.total = self.run.pending.iter().copied().map(weight).sum();
        self.deploy();
    }
    fn deploy(&mut self) {
        let stage = (self.wave - 1) / 4;
        let easy = self.run.difficulty == 0;
        let batch = if self.wave % 4 == 0 {
            2
        } else if easy {
            3 + stage as usize
        } else {
            7 + stage as usize * 3
        };
        for _ in 0..batch {
            let Some(idx) = self.run.pending.pop() else {
                break;
            };
            let t = &roster()[idx];
            let r = if idx == 7 { 112. } else { t.r };
            let [cx, cy] = self.center();
            let (x, y) = if t.boss {
                let offset = if self.enemies.is_empty() { 0. } else { 220. };
                (cx + offset, cy - 224.)
            } else {
                let i = self
                    .rng
                    .random_range(0..self.objectives.iter().filter(|o| o.critical).count());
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
            let scale = SCALE[self.run.difficulty as usize][1]
                * (1. + (self.players.len() - 1) as f32 * 0.52);
            let hp = if t.boss {
                [
                    1100., 1550., 2000., 3200., 3800., 4400., 5800., 9200., 7900.,
                ][idx]
                    * (1. + (stage / 9) as f32)
                    * scale
            } else {
                t.hp * scale * (1. + stage as f32 * 0.09)
            };
            self.next += 1;
            self.enemies.push(Enemy {
                signal: Default::default(),
                status: Default::default(),
                motion: Default::default(),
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
                protection: Default::default(),
            });
        }
    }
    pub(super) fn campaign_attacks(&mut self) {
        let age = self.tick - self.wave_start;
        if age % HZ == 0 {
            if !self.run.pending.is_empty() && self.enemies.len() < 90 + self.players.len() * 30 {
                self.deploy();
            }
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
        if self.wave % 4 != 0 {
            return;
        }
        let mut warnings = vec![];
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
            if phase == 0 {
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
                    6 | 8 => {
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
            let speed = e.speed * e.condition.mobility(self.tick);
            if i == 7 {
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
                if (80..145).contains(&phase) {
                    for p in self.players.values_mut().filter(|p| p.hp > 0.) {
                        if distance(p.x, p.y) <= e.r + R && !e.motion.contacts.contains(&p.id) {
                            e.motion.contacts.push(p.id);
                            let amount = p.hit(self.tick, 32. * intensity);
                            self.journal.record(
                                self.tick,
                                "player_hit",
                                e.id,
                                p.id,
                                [p.x, p.y],
                                amount,
                            );
                        }
                    }
                }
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
                e.motion.velocity = [
                    speed * (sx * approach - sy * orbit),
                    speed * (sy * approach + sx * orbit),
                ];
            }
            let [vx, vy] = e.motion.velocity;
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
            let period = [130, 118, 104, 96, 88, 84, 76, 72, 64][i];
            let period = e.condition.interval(self.tick, period);
            if age % period != 0 {
                continue;
            }
            let count = [8, 10, 6, 12, 16, 15, 20, 18, 24][i];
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
                    8 if cycle % 2 == 1 => aim + (fraction - 0.5) * 2.,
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
        for (x, y) in warnings {
            self.warn_circle(x, y);
        }
    }
}
