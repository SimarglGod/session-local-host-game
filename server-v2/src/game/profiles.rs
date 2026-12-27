//! Campaign and F2 share profiles, hit periods, child lifetimes and targeting.
use super::*;
use std::collections::BTreeSet;
use std::f32::consts::TAU;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub(super) struct Profile {
    tmode: String,
    flags: u32,
    dmg: f32,
    dev_dmg: f32,
    armor: f32,
    hp: f32,
    r: f32,
    spd: f32,
    child: bool,
    params: BTreeMap<String, Value>,
}
impl Profile {
    fn n(&self, key: &str, d: f32) -> f32 {
        self.params
            .get(key)
            .and_then(Value::as_f64)
            .map_or(d, |v| v as f32)
    }
}
fn profiles() -> &'static BTreeMap<String, Profile> {
    static TABLE: OnceLock<BTreeMap<String, Profile>> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("../../data/behaviors.json")).unwrap())
}
pub(super) fn matrix_resistance() -> f32 {
    static DATA: OnceLock<f32> = OnceLock::new();
    *DATA.get_or_init(|| profiles()["matrix"].n("resist", 0.5))
}

pub(super) fn resistor() -> (f32, f32, f32) {
    static DATA: OnceLock<(f32, f32, f32)> = OnceLock::new();
    *DATA.get_or_init(|| {
        let t = &profiles()["resistor"];
        (t.n("shield", 26.), t.n("regen", 8.), t.n("resist", 0.25))
    })
}
// Lateral displacement per simulated step in units of forward velocity.
pub(super) fn ac_offset(age: u32) -> f32 {
    static DELTAS: OnceLock<Vec<f32>> = OnceLock::new();
    let deltas = DELTAS.get_or_init(|| {
        let t = &profiles()["acsource"];
        let scale = t.n("amp_w", 26.) / t.n("pspd", 250.);
        let w = TAU * t.n("freq", 0.55) / HZ as f32;
        (0..=3 * HZ)
            .map(|i| scale * ((i as f32 * w).sin() - (i.saturating_sub(1) as f32 * w).sin()))
            .collect()
    });
    deltas.get(age as usize).copied().unwrap_or(0.)
}
pub(super) fn children() -> Vec<&'static str> {
    profiles()
        .iter()
        .filter(|(_, t)| t.child)
        .map(|(k, _)| k.as_str())
        .collect()
}
#[derive(Default)]
pub(super) struct Brain {
    detour: bool,
    parent: u32,
    pub(super) teacher: u32,
    pub(super) matrix_links: u8,
    pub(super) matrix_breaker: u32,
    expire: u32,
    next_hit: u32,
    network_at: u32,
    network_echo_at: u32,
    network_echo_angle: f32,
    burst_left: u32,
    burst_at: u32,
    noise_speed: f32,
    network_buff: u32,
    network_power: f32,
    network_haste: f32,
    network_resist: f32,
    worm_host: u32,
    cast: u32,
    phase: f32,
    pulse: u32,
    fired: bool,
    dash: u32,
    rush: [f32; 2],
    fuse: u32,
    homework: Vec<HomeworkBuff>,
    parasite_host: u32,
    parasite_feed: u32,
    parasite_weak: Vec<(u32, u32, f32)>,
    attention: f64,
    observer_cool: u32,
    observer_ray: Option<ObserverRay>,
    mate: Option<[f32; 2]>,
    mate_at: u32,
    intercept: u32,
    grown: f32,
    tech_objective: u32,
    tech_shot_at: u32,
    tech_hits: u32,
    tech_cool: u32,
    singular_pull_until: u32,
    singular_field_until: u32,
    singular_boom: u32,
    singular_next_pull: f64,
    recursion_at: u32,
    leak_at: u32,
    leak_hp: f32,
    leak_puddles: u32,
    dough_at: u32,
    steer_at: u32,
    steer_angle: f32,
    grid_anchor: [f32; 2],
    velocity: [f32; 2],
    born: u32,
    imaginary_ground: [f32; 2],
    variance: Variance,
}
impl Brain {
    #[cfg(test)]
    pub(super) fn parent_id(&self) -> u32 {
        self.parent
    }
    pub(super) fn initialize_spawn(&mut self, now: u32) {
        self.born = now;
    }
    pub(super) fn parasite_factor(&self, now: u32) -> f32 {
        1. - self
            .parasite_weak
            .iter()
            .filter(|v| now < v.1)
            .map(|v| v.2)
            .fold(0., f32::max)
    }
    pub(super) fn network_resistance(&self, now: u32) -> f32 {
        if now < self.network_buff {
            self.network_resist
        } else {
            0.
        }
    }
    pub(super) fn initialize_twin(&mut self, now: u32) {
        self.born = now;
    }
    pub(super) fn initialize_imaginary(&mut self, now: u32, point: [f32; 2]) {
        self.born = now;
        self.imaginary_ground = point;
    }
    pub(super) fn imaginary_phased(&self, now: u32) -> bool {
        let config = &profiles()["imaginary"];
        now.saturating_sub(self.born).saturating_sub(1) / ticks(config.n("period", 2.4)) % 2 == 0
    }
    pub(super) fn phantom_phased(&self, now: u32) -> bool {
        let period = ticks(profiles()["phantom"].n("period", 2.6));
        now.saturating_sub(self.born).saturating_sub(1) / period % 2 == 0
    }
}
pub(super) fn imaginary_resistance() -> f32 {
    profiles()["imaginary"].n("resist", 0.5)
}
pub(super) fn phantom_resistance() -> f32 {
    profiles()["phantom"].n("resist", 0.3)
}
struct ObserverRay {
    from: [f32; 2],
    to: [f32; 2],
    next: f64,
    until: u32,
    damage: f32,
}
#[derive(Default)]
struct Variance {
    start: Option<u32>,
    cycle: u32,
    in_burst: u32,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkKind {
    Graph,
    Electric,
    ForeignKey,
    Ramus,
}
pub(super) struct EnemyLink {
    kind: LinkKind,
    source: u32,
    target: u32,
    period: f64,
    next: f64,
    until: u32,
    width: f32,
    damage: f32,
    started: bool,
}
#[derive(Serialize)]
pub(super) struct Dough {
    pos: [f32; 2],
    r: f32,
    until: u32,
    #[serde(skip)]
    next: f64,
}
impl Dough {
    fn new(pos: [f32; 2], r: f32, now: u32) -> Self {
        Self {
            pos,
            r,
            until: now + 7 * HZ,
            next: f64::from(now) + 0.4 * f64::from(HZ),
        }
    }
}
struct HomeworkBuff {
    source: u32,
    until: u32,
    power: f32,
    haste: f32,
    rate: f32,
}
fn ticks(t: f32) -> u32 {
    (t * HZ as f32).ceil().max(1.) as u32
}
fn series(art: &str) -> bool {
    matches!(art, "series" | "series2" | "series3")
}
fn recursion(art: &str) -> bool {
    matches!(art, "recursion" | "recursion2" | "recursion3")
}

type Spawn = (&'static str, u32, [f32; 2], usize);

// A movement anchor must make its own progress, rather than follow the
// follower. A parasite can attach to a mobile amplifier, but amplifiers
// cannot escort parasites (or each other). Escort supports only seek an
// independent offensive frontline, and support followers cannot use
// attached children as independent leaders. This is a live-campaign rule;
// the authored isolated-profile fixtures retain their exact old targets.
fn dependent_anchor(art: &str) -> bool {
    matches!(
        art,
        "parasite" | "amplifier" | "graphnode" | "matrixelem" | "dspmodule" | "dspsignal"
    )
}
fn independent_frontline(e: &Enemy, now: u32) -> bool {
    e.hp > 0.
        && !e.boss
        && e.role != "support"
        && e.speed > 0.
        && now >= e.signal.until
        && !dependent_anchor(e.art)
}

/// Immutable start-of-tick positions retain exactly the original target
/// ordering, but nearby queries don't scan every army unit for each support.
#[derive(Default)]
struct PositionIndex {
    buckets: std::collections::HashMap<(i32, i32), Vec<usize>>,
}
impl PositionIndex {
    const CELL: f32 = 200.;
    fn new(points: impl Iterator<Item = [f32; 2]>) -> Self {
        let mut this = Self::default();
        for (i, [x, y]) in points.enumerate() {
            this.buckets
                .entry((
                    (x / Self::CELL).floor() as i32,
                    (y / Self::CELL).floor() as i32,
                ))
                .or_default()
                .push(i);
        }
        this
    }
    fn insert(&mut self, i: usize, [x, y]: [f32; 2]) {
        self.buckets
            .entry((
                (x / Self::CELL).floor() as i32,
                (y / Self::CELL).floor() as i32,
            ))
            .or_default()
            .push(i);
    }
    fn within(&self, [x, y]: [f32; 2], radius: f32) -> impl Iterator<Item = usize> + '_ {
        let xs =
            ((x - radius) / Self::CELL).floor() as i32..=((x + radius) / Self::CELL).floor() as i32;
        let ys =
            ((y - radius) / Self::CELL).floor() as i32..=((y + radius) / Self::CELL).floor() as i32;
        ys.flat_map(move |cy| {
            xs.clone()
                .flat_map(move |cx| self.buckets.get(&(cx, cy)).into_iter().flatten().copied())
        })
    }
    fn ordered(&self, pos: [f32; 2], radius: f32) -> Vec<usize> {
        let mut ids: Vec<_> = self.within(pos, radius).collect();
        ids.sort_unstable();
        ids
    }
}
fn child_position(
    map: &Map,
    [x, y]: [f32; 2],
    r: f32,
    parent: u32,
    count: usize,
    j: usize,
) -> Option<[f32; 2]> {
    let a = TAU * j as f32 / count as f32 + parent as f32;
    let [nx, ny] = [x + a.cos() * (r + 18.), y + a.sin() * (r + 18.)];
    if map.free(nx, ny, r) {
        Some([nx, ny])
    } else {
        map.free(x, y, r).then_some([x, y])
    }
}
fn module_position(map: &Map, [x, y]: [f32; 2], parent: u32, now: u32) -> Option<[f32; 2]> {
    let a = (parent.wrapping_mul(37).wrapping_add(now.wrapping_mul(13)) % 997) as f32 * TAU / 997.;
    for i in 0..12 {
        let angle = a + i as f32 * TAU / 12.;
        let [nx, ny] = [x + 140. * angle.cos(), y + 140. * angle.sin()];
        if map.free(nx, ny, profiles()["dspmodule"].r) {
            return Some([nx, ny]);
        }
    }
    None
}
impl Game {
    pub(super) fn init_matrix(&mut self, index: usize) {
        let root = &self.enemies[index];
        let count = profiles()["matrix"].n("elements", 4.) as usize;
        let before = self.enemies.len();
        self.children(vec![("matrixelem", root.id, [root.x, root.y], count)]);
        self.enemies[index].motion.brain.matrix_links = (self.enemies.len() - before) as u8;
    }

    pub(super) fn children(&mut self, requests: Vec<Spawn>) {
        self.children_scaled(requests.into_iter().map(|spawn| (spawn, 1., 1.)));
    }
    fn children_scaled(&mut self, requests: impl IntoIterator<Item = (Spawn, f32, f32)>) {
        for ((art, parent, [x, y], count), health, radius) in requests {
            let t = &profiles()[art];
            let r = t.r * radius;
            let teacher = self
                .enemies
                .iter()
                .find(|e| e.id == parent)
                .map_or(0, |e| if e.boss { e.id } else { e.motion.brain.teacher });
            for j in 0..count {
                let angle = (TAU * j as f32 / count as f32 + parent as f32).rem_euclid(TAU);
                let admin_module = art == "dspmodule"
                    && self
                        .enemies
                        .iter()
                        .any(|e| e.id == parent && e.art == "admin");
                let at = if admin_module {
                    module_position(&self.map, [x, y], parent, self.tick)
                } else if art == "matrixelem" {
                    let orbit = t.n("orbit", 105.);
                    let at = [x + orbit * angle.cos(), y + orbit * angle.sin()];
                    if self.map.free(at[0], at[1], r) {
                        Some(at)
                    } else {
                        child_position(&self.map, [x, y], r, parent, count, j)
                    }
                } else if art == "dbtwin_pair" {
                    let at = [x + 48. * angle.cos(), y + 48. * angle.sin()];
                    if self.map.free(at[0], at[1], r) {
                        Some(at)
                    } else {
                        child_position(&self.map, [x, y], r, parent, count, j)
                    }
                } else if matches!(art, "graphnode" | "ramus_pair") {
                    let a = if art == "graphnode" {
                        rand::Rng::random_range(&mut self.rng, 0.0..TAU)
                    } else {
                        // A new placement must not consume the campaign's
                        // existing random draws for offers and other profiles.
                        let seed = self
                            .scenario
                            .as_ref()
                            .map_or(self.offline_seed, |s| u64::from(s.seed));
                        let mut rng = StdRng::seed_from_u64(
                            seed ^ ((parent as u64) << 32) ^ u64::from(self.tick),
                        );
                        rand::Rng::random_range(&mut rng, 0.0..TAU)
                    };
                    let distance = if art == "graphnode" { 150. } else { 110. };
                    let [nx, ny] = [x + a.cos() * distance, y + a.sin() * distance];
                    let mut at = self.map.free(nx, ny, r).then_some([nx, ny]);
                    for distance in [12., 24., 36., 48., 60., 72.] {
                        if at.is_some() {
                            break;
                        }
                        at = (0..12).find_map(|k| {
                            let a = TAU * k as f32 / 12.;
                            let [px, py] = [nx + distance * a.cos(), ny + distance * a.sin()];
                            self.map.free(px, py, r).then_some([px, py])
                        });
                    }
                    at
                } else {
                    child_position(&self.map, [x, y], r, parent, count, j)
                };
                let Some([x, y]) = at else { continue };
                self.next += 1;
                let hp = self.mob_hp(t.hp) * health;
                let mut motion = campaign::Motion::default();
                motion.born_tick = self.tick;
                motion.born_pos = [x, y];
                motion.brain.parent = parent;
                motion.brain.teacher = teacher;
                motion.brain.born = self.tick;
                let permanent = matches!(art, "graphnode" | "ramus_pair" | "dbtwin_pair");
                if art == "matrixelem" {
                    motion.brain.phase = angle;
                } else if !series(art) && !recursion(art) && !permanent {
                    motion.brain.expire = self.tick + ticks(t.n("life", 30.));
                }
                self.journal.note_enemy(self.next, art);
                self.enemies.push(Enemy {
                    spectral: false,
                    id: self.next,
                    art,
                    x,
                    y,
                    hp,
                    max_hp: hp,
                    r,
                    speed: t.spd
                        * if self.beta4_combat() {
                            0.90 + 0.025 * ((self.wave - 1) / 4).min(12) as f32
                        } else {
                            0.72
                        },
                    weight: 0,
                    boss: false,
                    elite: false,
                    role: "child",
                    signal: Default::default(),
                    status: Default::default(),
                    condition: Default::default(),
                    protection: Default::default(),
                    motion,
                });
                if self.mode.campaign() {
                    self.run.remaining += 1;
                }
                self.journal
                    .record(self.tick, "summon", parent, self.next, [x, y], 0.);
            }
        }
    }
    fn settle_matrix_links(&mut self) {
        let mut damaged: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
        let mut gone = BTreeSet::new();
        for e in self.enemies.iter_mut().filter(|e| e.hp <= 0.) {
            if e.art == "matrix" {
                gone.insert(e.id);
            } else if e.art == "matrixelem" {
                let b = &mut e.motion.brain;
                let source = std::mem::take(&mut b.parent);
                if source != 0 {
                    damaged
                        .entry(source)
                        .or_default()
                        .push((b.matrix_breaker, e.id));
                }
            }
        }
        if damaged.is_empty() && gone.is_empty() {
            return;
        }
        let watermark = self.journal.seq;
        for matrix in self.enemies.iter_mut().filter(|e| e.art == "matrix") {
            if let Some(children) = damaged.remove(&matrix.id) {
                let share = profiles()["matrix"].n("elem_share", 0.18);
                for (actor, child) in children {
                    if matrix.hp <= 0. || matrix.motion.brain.matrix_links == 0 {
                        break;
                    }
                    // Circuit feedback meets the protection that was active
                    // while the element was attached. Break it after the hit.
                    matrix.armored_hit(
                        self.tick,
                        actor,
                        matrix.max_hp * share,
                        0.,
                        (0., "matrix_link", child),
                        &mut self.journal,
                    );
                    matrix.motion.brain.matrix_links -= 1;
                    if matrix.motion.brain.matrix_links == 0 && matrix.hp > 0. {
                        matrix.armored_hit(
                            self.tick,
                            0,
                            matrix.max_hp * 0.45,
                            0.,
                            (0., "matrix_collapse", matrix.id),
                            &mut self.journal,
                        );
                    }
                }
            }
            if matrix.hp <= 0. {
                gone.insert(matrix.id);
            }
        }
        if !gone.is_empty() {
            for e in &mut self.enemies {
                if e.art == "matrixelem" && gone.contains(&e.motion.brain.parent) {
                    e.hp = 0.;
                }
            }
        }
        // The general post-combat pass already ran for the original hit.
        // Apply kill/heal triggers for new feedback events only.
        if self.journal.seq > watermark {
            self.after_combat_since(watermark);
        }
    }

    pub(super) fn split_mobs(&mut self) {
        self.settle_matrix_links();
        let mut births = vec![];
        // On a double exam, dismiss only the defeated teacher's formation.
        // Match descendants by root even if their direct parent died earlier.
        let mut gone: Vec<_> = self
            .enemies
            .iter()
            .filter(|e| e.boss && e.hp <= 0.)
            .map(|e| e.id)
            .collect();
        if self.beta4_combat() {
            for e in self.enemies.iter().filter(|e| gone.contains(&e.id)) {
                let i = campaign::roster()[..9]
                    .iter()
                    .position(|p| p.key == e.art)
                    .unwrap();
                self.journal.record(
                    self.tick,
                    "teacher_defeat",
                    e.id,
                    i as u32,
                    [e.x, e.y],
                    e.motion.teacher_phase.max(1) as f32,
                );
            }
        }
        if !gone.is_empty() {
            for e in &mut self.enemies {
                if e.motion.brain.teacher != 0 && gone.contains(&e.motion.brain.teacher) {
                    e.hp = 0.;
                    gone.push(e.id);
                }
            }
            self.bullets
                .retain(|b| b.kind != "hostile" || !gone.contains(&b.owner));
        }
        let expired_homework: Vec<_> = self
            .enemies
            .iter()
            .filter(|e| {
                e.hp <= 0. && matches!(e.art, "homework" | "amplifier" | "parasite" | "scheduler")
            })
            .map(|e| e.id)
            .collect();
        if !expired_homework.is_empty() {
            self.field.lines.retain(|line| {
                !matches!(
                    line.kind,
                    "homework_pulse"
                        | "homework_link"
                        | "dsp_amplifier"
                        | "dsp_amplifier_link"
                        | "dsp_parasite"
                        | "scheduler_link"
                ) || line.source.is_none_or(|id| !expired_homework.contains(&id))
            });
            for e in &mut self.enemies {
                e.motion
                    .brain
                    .homework
                    .retain(|b| !expired_homework.contains(&b.source));
                e.motion
                    .brain
                    .parasite_weak
                    .retain(|v| !expired_homework.contains(&v.0));
            }
        }
        for e in self.enemies.iter().filter(|e| e.hp <= 0.) {
            if gone.contains(&e.id) {
                continue;
            }
            if e.art == "much" {
                let r = profiles()["much"].n("dough_r", 78.);
                let offset = e.id as f32 * 0.618;
                for sector in 0..3 {
                    let a = offset + sector as f32 * TAU / 3.;
                    self.field.dough.push(Dough::new(
                        [e.x + 34. * a.cos(), e.y + 34. * a.sin()],
                        r,
                        self.tick,
                    ));
                }
            }
            let (key, n) = match e.art {
                "spacejunk" => ("debris", 3),
                "many" => ("many_little", 4),
                "series" => ("series2", 2),
                _ => continue,
            };
            let (health, radius) = match e.art {
                "many" => (0.5, 0.7),
                "series" => (0.6, 0.7),
                _ => (1., 1.),
            };
            births.push(((key, e.id, [e.x, e.y], n), health, radius));
        }
        self.children_scaled(births);
    }
    fn start_enemy_links(
        &mut self,
        source: u32,
        power: f32,
        positions: &mut PositionIndex,
        active: &mut BTreeSet<(u32, u32)>,
    ) {
        let Ok(i) = self.enemies.binary_search_by_key(&source, |e| e.id) else {
            return;
        };
        let e = &self.enemies[i];
        if e.hp <= 0. {
            return;
        }
        let pair = |a: u32, b: u32| (a.min(b), a.max(b));
        let t = &profiles()[e.art];
        let origin = [e.x, e.y];
        let kind = match e.art {
            "elecnode" => LinkKind::Electric,
            "dbfkey" => LinkKind::ForeignKey,
            "ramus" | "ramus_pair" => LinkKind::Ramus,
            _ => LinkKind::Graph,
        };
        let graph_root = e.art == "graph";
        let may_duplicate = kind == LinkKind::Ramus && t.n("dup", 0.) > 0.;
        let radius = match kind {
            LinkKind::Graph => t.n("rad", if graph_root { 420. } else { 380. }),
            LinkKind::Electric => t.n("link_r", 520.),
            LinkKind::ForeignKey => t.n("rad", 520.),
            LinkKind::Ramus => t.n("rad", 340.),
        };
        let available = positions
            .ordered(origin, radius)
            .into_iter()
            .filter_map(|i| {
                let o = &self.enemies[i];
                let d2 = (o.x - origin[0]).powi(2) + (o.y - origin[1]).powi(2);
                (o.id != source
                    && o.hp > 0.
                    && o.signal.until <= self.tick
                    && !self.field.controlled.contains_key(&o.id)
                    && d2 <= radius * radius
                    && (kind != LinkKind::ForeignKey || !o.boss)
                    && (kind != LinkKind::Ramus || matches!(o.art, "ramus" | "ramus_pair")))
                .then_some((o.id, d2))
            });
        let mut targets: Vec<_> = if kind == LinkKind::Electric {
            available
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
                .map(|(id, _)| id)
                .into_iter()
                .collect()
        } else {
            let max = if kind == LinkKind::ForeignKey {
                t.n("max_links", 2.) as usize
            } else {
                1
            };
            available
                .filter(|&(id, _)| !active.contains(&pair(source, id)))
                .take(max)
                .map(|(id, _)| id)
                .collect()
        };
        if targets.is_empty() {
            let child = if graph_root {
                Some("graphnode")
            } else if may_duplicate {
                let local = positions
                    .within(origin, 700.)
                    .map(|i| &self.enemies[i])
                    .filter(|o| {
                        o.art == "ramus_pair"
                            && o.hp > 0.
                            && (o.x - origin[0]).powi(2) + (o.y - origin[1]).powi(2)
                                <= 700_f32.powi(2)
                    })
                    .count();
                (local < t.n("max_dup", 3.) as usize).then_some("ramus_pair")
            } else {
                None
            };
            if let Some(art) = child {
                let count = self.enemies.len();
                self.children(vec![(art, source, origin, 1)]);
                if self.enemies.len() > count {
                    for i in count..self.enemies.len() {
                        let child = &self.enemies[i];
                        positions.insert(i, [child.x, child.y]);
                    }
                    targets.push(self.enemies.last().unwrap().id);
                }
            }
        }
        let (interval, life, width, multiplier) = match kind {
            LinkKind::Ramus => (
                t.n("iv", 0.4),
                t.n("life", 7.),
                t.n("w", 15.),
                t.n("power", 0.5),
            ),
            LinkKind::Electric => (0.35, t.n("link_life", 2.6), t.n("link_w", 9.), 0.7),
            LinkKind::Graph | LinkKind::ForeignKey => (
                t.n("iv", 0.4),
                t.n("life", 6.),
                t.n("w", 12.),
                t.n(
                    "power",
                    if kind == LinkKind::ForeignKey {
                        0.5
                    } else {
                        0.55
                    },
                ),
            ),
        };
        let period = f64::from(interval) * f64::from(HZ);
        for &target in &targets {
            active.insert(pair(source, target));
        }
        self.field
            .enemy_links
            .extend(targets.into_iter().map(|target| EnemyLink {
                kind,
                source,
                target,
                period,
                next: f64::from(self.tick) + period,
                until: self.tick + ticks(life),
                width,
                damage: power * multiplier,
                started: false,
            }));
    }

    fn advance_enemy_links(&mut self) {
        let now = self.tick;
        let endpoints = |id| {
            let i = self.enemies.binary_search_by_key(&id, |e| e.id).ok()?;
            let e = &self.enemies[i];
            (e.hp > 0. && e.signal.until <= now && !self.field.controlled.contains_key(&id))
                .then_some([e.x, e.y])
        };
        self.field.enemy_links.retain_mut(|l| {
            if l.until <= now {
                return false;
            }
            let (Some(a), Some(b)) = (endpoints(l.source), endpoints(l.target)) else {
                return false;
            };
            let due = l.next <= f64::from(now);
            self.field.lines.push(specialists::Line {
                source: None,
                wall_partner: None,
                start: a,
                end: b,
                width: l.width,
                kind: match (l.kind, due || l.started) {
                    (LinkKind::Electric, false) => "electric_link_warning",
                    (LinkKind::Electric, true) => "electric_link",
                    (LinkKind::Graph, false) => "graph_warning",
                    (LinkKind::Graph, true) => "graph_link",
                    (LinkKind::ForeignKey, false) => "foreign_key_warning",
                    (LinkKind::ForeignKey, true) => "foreign_key_link",
                    (LinkKind::Ramus, false) => "ramus_warning",
                    (LinkKind::Ramus, true) => "ramus_link",
                },
                until: now + 1,
            });
            if !due {
                return true;
            }
            l.started = true;
            l.next += l.period;
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let len = dx * dx + dy * dy;
            let touches = |x: f32, y: f32, r: f32| {
                let [x, y] = [x - a[0], y - a[1]];
                let t = if len > 0. {
                    ((x * dx + y * dy) / len).clamp(0., 1.)
                } else {
                    0.
                };
                (x - dx * t).powi(2) + (y - dy * t).powi(2) < (r + l.width).powi(2)
            };
            for p in self.players.values_mut() {
                if p.hp > 0. && p.online && touches(p.x, p.y, R) {
                    let lost = p.hit(now, l.damage);
                    self.journal
                        .record(now, "player_hit", l.source, p.id, [p.x, p.y], lost);
                    if p.hp <= 0. {
                        self.journal
                            .record(now, "down", l.source, p.id, [p.x, p.y], 0.);
                    }
                }
            }
            for u in &mut self.field.units {
                if u.hp > 0. && touches(u.x, u.y, 16.) {
                    u.hit(l.damage, now, l.source, &mut self.journal);
                }
            }
            true
        });
    }

    pub(super) fn apply_dough(&mut self) {
        let now = self.tick;
        self.field.dough.retain_mut(|a| {
            if now >= a.until {
                return false;
            }
            if f64::from(now) < a.next {
                return true;
            }
            a.next += 0.4 * f64::from(HZ);
            let inside =
                |x: f32, y: f32| (x - a.pos[0]).powi(2) + (y - a.pos[1]).powi(2) < a.r * a.r;
            for p in self.players.values_mut() {
                if p.hp > 0. && p.online && inside(p.x, p.y) {
                    p.stats.dough_until = p
                        .stats
                        .dough_until
                        .max(now + p.control_duration(now, ticks(0.9)));
                }
            }
            for u in &mut self.field.units {
                if u.hp > 0. && !u.turret && inside(u.x, u.y) {
                    u.dough_until = u.dough_until.max(now + u.control_duration(ticks(0.9)));
                }
            }
            true
        });
    }

    pub(super) fn act_mobs(&mut self) {
        let now = self.tick;
        let scale = self.intensity();
        let live = self.beta4_combat();
        let campaign_rate = if live {
            0.12 + 0.025 * ((self.wave - 1) / 4).min(12) as f32
        } else {
            0.
        };
        let mut zones = vec![];
        let mut following_zones = vec![];
        let mut observer_zones = vec![];
        let mut observer_pulses = vec![];
        let mut stomps = vec![];
        let mut suppression_zones = vec![];
        let mut ancient_zones = vec![];
        let mut elephant_stomps = vec![];
        let mut lock_zones = vec![];
        let mut calls = vec![];
        let mut divisions = vec![];
        let mut small_many = vec![];
        let mut duplicate_copies = vec![];
        let mut series_members = vec![];
        let mut recursion_members = vec![];
        let mut tech_slots = BTreeMap::<u32, u32>::new();
        let mut singular_pulls = Vec::new();
        let mut singular_explosions = Vec::new();
        let mut matrices = BTreeMap::new();
        let mut counts = BTreeMap::new();
        for e in &self.enemies {
            if e.art == "matrix" && e.hp > 0. {
                matrices.insert(e.id, [e.x, e.y]);
            }
            if e.art == "many_little" && e.hp > 0. {
                small_many.push([e.x, e.y]);
            }
            if e.art == "dbdup_copy" && e.hp > 0. && now < e.motion.brain.expire {
                duplicate_copies.push([e.x, e.y]);
            }
            if series(e.art) && e.hp > 0. {
                series_members.push([e.x, e.y]);
            }
            if recursion(e.art) && e.hp > 0. {
                recursion_members.push([e.x, e.y]);
            }
            if e.art == "techz" && e.hp > 0. && e.motion.brain.tech_objective != 0 {
                *tech_slots.entry(e.motion.brain.tech_objective).or_default() += 1;
            }
            if e.motion.brain.parent != 0 {
                *counts.entry(e.motion.brain.parent).or_insert(0usize) += 1;
            }
        }
        // Build a position snapshot only for ticks with a support unit that needs
        // a new escort target; other profiles keep the normal navigation path.
        let mates = if self.enemies.iter().any(|e| {
            e.art == "homework"
                && e.hp > 0.
                && now >= e.motion.brain.mate_at
                && now >= e.signal.until
                && now >= e.status.stun
        }) {
            self.enemies
                .iter()
                .filter(|e| {
                    if live {
                        independent_frontline(e, now)
                    } else {
                        !e.boss && e.role != "support" && e.hp > 0. && now >= e.signal.until
                    }
                })
                .map(|e| [e.x, e.y])
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mate_grid = PositionIndex::new(mates.iter().copied());
        let dsp_mates =
            if self.enemies.iter().any(|e| {
                e.hp > 0. && matches!(e.art, "amplifier" | "parasite" | "admin" | "scheduler")
            }) {
                self.enemies
                    .iter()
                    .filter(|e| e.hp > 0. && !e.boss)
                    .map(|e| {
                        (
                            e.id,
                            [e.x, e.y],
                            e.art,
                            e.speed > 0. && now >= e.signal.until,
                        )
                    })
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
        let dsp_grid = PositionIndex::new(dsp_mates.iter().map(|v| v.1));
        let dsp_ids: std::collections::HashMap<_, _> = dsp_mates
            .iter()
            .enumerate()
            .map(|(i, v)| (v.0, i))
            .collect();
        // These three support profiles previously could remain at the gate
        // indefinitely (a firewall even had zero nominal speed). Reposition
        // toward an active frontline, but keep their defensive/escort roles.
        // New target queries are staggered; no repeated full roster search per tick.
        let frontline = if live
            && self.enemies.iter().any(|e| {
                e.hp > 0.
                    && matches!(e.art, "scheduler" | "admin" | "nfirewall")
                    && now >= e.motion.brain.mate_at
            }) {
            self.enemies
                .iter()
                .filter(|e| independent_frontline(e, now))
                .map(|e| [e.x, e.y])
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let frontline_grid = PositionIndex::new(frontline.iter().copied());
        let mut modules: Vec<_> = dsp_mates
            .iter()
            .filter(|v| v.2 == "dspmodule")
            .map(|v| v.1)
            .collect();
        let module_parents = if self
            .enemies
            .iter()
            .any(|e| e.hp > 0. && e.art == "dspmodule")
        {
            self.enemies
                .iter()
                .filter(|e| e.hp > 0.)
                .map(|e| (e.id, [e.x, e.y]))
                .collect::<BTreeMap<_, _>>()
        } else {
            BTreeMap::new()
        };
        let mut module_pulses = Vec::new();
        let mut feeds = Vec::new();
        let mut homework_pulses = Vec::new();
        let mut scheduled_buffs = Vec::new();
        let mut dhcp_pulses = Vec::new();
        let mut link_casts = Vec::new();
        let forced = self.scenario.as_ref().is_some_and(|s| s.attack.is_some());
        // Only the solid deployed walls can stop movement. Hundreds of
        // support/charge/link lines are unrelated and must not be scanned
        // by every hostile body every tick. This pass only appends such cues;
        // the indices of actual walls stay valid until the next cleanup.
        let walls: Vec<_> = self
            .field
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind == "wall")
            .map(|(i, _)| i)
            .collect();
        for e in self.enemies.iter_mut().filter(|e| !e.boss && e.hp > 0.) {
            let Some(t) = profiles().get(e.art) else {
                continue;
            };
            let b = &mut e.motion.brain;
            let imaginary = e.art == "imaginary";
            let phantom = e.art == "phantom";
            let imaginary_phased =
                imaginary && b.imaginary_phased(now) || phantom && b.phantom_phased(now);
            if imaginary || phantom {
                if e.spectral != imaginary_phased {
                    b.detour = false;
                    b.velocity = [0.; 2];
                }
                e.spectral = imaginary_phased;
                if !e.spectral && !self.map.free(e.x, e.y, e.r) {
                    // Materializing inside a wall returns to the last legal point,
                    // not through the other side of a wall the ghost didn't clear.
                    (e.x, e.y) = (b.imaginary_ground[0], b.imaginary_ground[1]);
                }
            }
            let pos = [e.x, e.y];
            if e.art == "matrix" && b.matrix_links > 0 {
                // An outline marks resistance, not an extra pool of shield HP.
                self.field.lines.push(specialists::Line {
                    source: None,
                    wall_partner: None,
                    start: pos,
                    end: pos,
                    width: e.r * 1.65,
                    kind: "matrix_shell",
                    until: now + 1,
                });
            }
            if b.expire != 0 && now >= b.expire {
                e.hp = 0.;
                continue;
            }
            let age = now - b.born;
            b.homework.retain(|v| v.until > now);
            b.parasite_weak.retain(|v| v.1 > now);
            let rate = b.homework.iter().map(|v| v.rate).fold(0., f32::max);
            let faster =
                |period: u32| ((period as f32 / (1. + rate + campaign_rate)).ceil() as u32).max(1);
            if e.art == "much" && b.dough_at == 0 {
                b.dough_at = now + ticks(t.n("dough_cd", 2.1));
            }
            if e.art == "resistor" {
                let (cap, regen, _) = resistor();
                if e.protection.shield < cap {
                    e.protection.shield = (e.protection.shield
                        + regen * e.condition.mutation_regeneration() / HZ as f32)
                        .min(cap);
                }
            }
            // The armed charge and its warning share one release tick. Control
            // prevents starting a fresh charge; destroying the caster cancels both.
            if e.art == "ancient" && b.pulse != 0 {
                if now >= b.pulse {
                    b.pulse = 0;
                    b.cast = now + e.condition.interval(now, ticks(t.n("cd", 5.)));
                    for (ring, count, speed) in [(0, 8, 205.), (1, 9, 285.)] {
                        let phase = (e.id % 1009) as f32 * 2.399963
                            + (now % 1601) as f32 * 0.041
                            + ring as f32 * 0.35;
                        for j in 0..count {
                            let a = phase + TAU * j as f32 / count as f32;
                            let (dy, dx) = a.sin_cos();
                            let [x, y] = [e.x + dx * e.r, e.y + dy * e.r];
                            if !self.map.free(x, y, 7.) {
                                continue;
                            }
                            self.next += 1;
                            self.bullets.push(Bullet {
                                id: self.next,
                                owner: e.id,
                                kind: "hostile",
                                r: 7.,
                                x,
                                y,
                                vx: dx * speed,
                                vy: dy * speed,
                                expires: now + 3 * HZ,
                                ignore: None,
                                flight: spam::Flight {
                                    power: t.dmg * 0.8,
                                    start: now,
                                    ..Default::default()
                                },
                            });
                        }
                    }
                } else {
                    let pulse = ((now - b.steer_at) * 3 / HZ) as f32;
                    if pulse > b.phase {
                        b.phase = pulse;
                        self.field.lines.push(specialists::Line {
                            source: None,
                            wall_partner: None,
                            start: pos,
                            end: pos,
                            width: e.r * 3.2,
                            kind: "ancient_charge",
                            until: now + HZ / 4,
                        });
                    }
                }
                continue;
            }
            if e.art == "dbadmin" && b.pulse != 0 {
                let center = b.grid_anchor;
                let (uy, ux) = b.steer_angle.sin_cos();
                let n = t.n("n", 4.) as usize;
                let spacing = t.n("step", 66.);
                if now >= b.pulse {
                    b.pulse = 0;
                    b.cast = now + e.condition.interval(now, ticks(t.n("cd", 2.9)));
                    let middle = (n as f32 - 1.) * 0.5;
                    let speed = t.n("pspd", 250.);
                    for i in 0..n {
                        let a = (i as f32 - middle) * spacing;
                        for j in 0..n {
                            let b = (j as f32 - middle) * spacing;
                            let (x, y) = (center[0] + ux * a - uy * b, center[1] + uy * a + ux * b);
                            if !self.map.free(x, y, 5.) {
                                continue;
                            }
                            let (vx, vy) = if (i + j) & 1 == 0 {
                                (ux, uy)
                            } else {
                                (-uy, ux)
                            };
                            self.next += 1;
                            self.bullets.push(Bullet {
                                id: self.next,
                                owner: e.id,
                                kind: "hostile",
                                r: 5.,
                                x,
                                y,
                                vx: vx * speed,
                                vy: vy * speed,
                                expires: now + ticks(2.8),
                                ignore: None,
                                flight: spam::Flight {
                                    power: t.dmg * 0.5,
                                    start: now,
                                    ..Default::default()
                                },
                            });
                        }
                    }
                } else {
                    self.field.lines.push(specialists::Line {
                        source: None,
                        wall_partner: None,
                        start: center,
                        end: [center[0] + ux * n as f32, center[1] + uy * n as f32],
                        width: spacing,
                        kind: "pgadmin_grid",
                        until: now + 1,
                    });
                }
            }
            if let Some(ray) = b.observer_ray.as_mut() {
                if now >= ray.until {
                    b.observer_ray = None;
                } else {
                    self.field.lines.push(specialists::Line {
                        source: Some(e.id),
                        wall_partner: None,
                        start: ray.from,
                        end: ray.to,
                        width: 26.,
                        kind: "dsp_observer_ray",
                        until: now + 1,
                    });
                    if f64::from(now) >= ray.next {
                        ray.next += 0.15 * f64::from(HZ);
                        observer_pulses.push((e.id, ray.from, ray.to, ray.damage));
                    }
                }
            }
            if now < e.signal.until || now < e.status.stun {
                continue;
            }
            if e.art == "much" && now >= b.dough_at {
                self.field
                    .dough
                    .push(Dough::new(pos, t.n("dough_r", 78.), now));
                b.dough_at = now + ticks(t.n("dough_cd", 2.1));
            }
            let distance = |x: f32, y: f32| (x - e.x).hypot(y - e.y);
            let contact_clear = |x: f32, y: f32| {
                let (dx, dy) = (x - pos[0], y - pos[1]);
                let d = dx.hypot(dy);
                self.map.beam_length(pos, dy.atan2(dx), d, 1.) >= d
            };
            let nearest = self
                .objectives
                .iter()
                .enumerate()
                .filter(|(_, o)| o.hp > 0. && (o.critical || t.tmode == "dev"))
                .min_by(|(_, a), (_, b)| distance(a.x, a.y).total_cmp(&distance(b.x, b.y)));
            let Some((oi, o)) = nearest else { continue };
            let player = self
                .players
                .values()
                .filter(|p| p.hp > 0. && p.online)
                .min_by(|a, b| distance(a.x, a.y).total_cmp(&distance(b.x, b.y)));
            let nearest_player_pos = player.map(|p| [p.x, p.y]);
            let focus = player.filter(|p| {
                distance(p.x, p.y)
                    <= if t.tmode == "dev" {
                        if p.id == b.intercept {
                            t.n("intercept_release", 0.)
                        } else {
                            t.n("intercept_radius", 0.)
                        }
                    } else {
                        720.
                    }
            });
            b.intercept = focus.map_or(0, |p| p.id);
            let worm_host = if e.art == "nworm" {
                let host = self
                    .field
                    .units
                    .iter()
                    .position(|u| u.id == b.worm_host && u.hp > 0.)
                    .or_else(|| {
                        self.field
                            .units
                            .iter()
                            .enumerate()
                            .filter(|(_, u)| u.hp > 0.)
                            .min_by(|(_, a), (_, c)| {
                                distance(a.x, a.y).total_cmp(&distance(c.x, c.y))
                            })
                            .map(|(i, _)| i)
                    });
                let new_id = host.map_or(0, |i| self.field.units[i].id);
                if new_id != b.worm_host {
                    b.worm_host = new_id;
                    b.next_hit = now + ticks(t.n("bite_cd", 1.2));
                    b.detour = false;
                }
                host
            } else {
                None
            };
            let (x, y, r) = worm_host.map_or_else(
                || focus.map_or((o.x, o.y, o.r), |p| (p.x, p.y, R)),
                |i| {
                    let u = &self.field.units[i];
                    (u.x, u.y, 16.)
                },
            );
            let has_focus = focus.is_some();
            let player_velocity = focus.map(|p| p.walk_velocity);
            let much_velocity =
                (e.art == "much").then(|| focus.map(|p| p.walk_velocity).unwrap_or_default());
            let d = distance(x, y);
            let gap = d - r - e.r;
            let aim = (y - e.y).atan2(x - e.x);
            let ghost = t.flags & 8 != 0 || imaginary_phased;
            let network = if now < b.network_buff {
                (b.network_power, b.network_haste)
            } else {
                (0., 0.)
            };
            let (bonus, haste) = b.homework.iter().fold(network, |(power, speed), link| {
                (power.max(link.power), speed.max(link.haste))
            });
            let power = scale
                * e.condition.output(now)
                * (1. - e.status.suppressed)
                * self.field.weakened.get(&e.id).copied().unwrap_or(1.)
                * (1. + bonus)
                * b.parasite_factor(now);
            let phase_power = if imaginary_phased {
                t.n("dmg_mul", 0.6)
            } else {
                1.
            };
            let damage = (t.dmg + b.grown) * power * phase_power;
            let mut attached_parasite = false;
            let mut dsp_target = None;
            if e.art == "techz" {
                if b.tech_objective != 0 {
                    let host = self
                        .objectives
                        .iter_mut()
                        .find(|o| o.id == b.tech_objective && o.hp > 0.);
                    if let Some(host) = host {
                        if now >= b.tech_shot_at {
                            b.tech_hits += 1;
                            if b.tech_hits < t.n("burst", 4.) as u32 {
                                b.tech_shot_at = now
                                    + faster(e.condition.interval(now, ticks(t.n("shot_cd", 1.4))));
                                if let Some(p) =
                                    self.players.values().find(|p| p.online && p.hp > 0.)
                                {
                                    let angle = (p.y - e.y).atan2(p.x - e.x);
                                    let speed = t.n("pspd", 230.);
                                    self.next += 1;
                                    self.bullets.push(Bullet {
                                        id: self.next,
                                        owner: e.id,
                                        kind: "hostile",
                                        x: e.x,
                                        y: e.y,
                                        r: 5.,
                                        vx: speed * angle.cos(),
                                        vy: speed * angle.sin(),
                                        expires: now + ticks(2.6),
                                        ignore: None,
                                        flight: spam::Flight {
                                            power: t.dmg * 0.7 * (1. + bonus),
                                            start: now,
                                            ..Default::default()
                                        },
                                    });
                                }
                            }
                        }
                        if b.tech_hits < t.n("burst", 4.) as u32 {
                            if now >= b.next_hit {
                                self.journal.damage_objective(
                                    now,
                                    "attached",
                                    e.id,
                                    e.id,
                                    host,
                                    t.dev_dmg * power * e.status.disorientation(now),
                                );
                                b.next_hit = now
                                    + faster(e.condition.interval(now, ticks(t.n("dev_cd", 1.2))));
                            }
                            self.field.lines.push(specialists::Line {
                                source: Some(e.id),
                                wall_partner: None,
                                start: pos,
                                end: [host.x, host.y],
                                width: 4.,
                                kind: "techz_attached",
                                until: now + 1,
                            });
                            continue;
                        }
                    }
                    if let Some(count) = tech_slots.get_mut(&b.tech_objective) {
                        *count = count.saturating_sub(1);
                    }
                    b.tech_objective = 0;
                    b.tech_hits = 0;
                    b.tech_cool = now + ticks(t.n("cool", 4.));
                    b.detour = false;
                    continue;
                }
                if now >= b.tech_cool && distance(o.x, o.y) <= o.r + e.r + 1. {
                    let count = tech_slots.entry(o.id).or_default();
                    if *count < t.n("max_att", 2.) as u32 {
                        *count += 1;
                        b.tech_objective = o.id;
                        b.tech_hits = 0;
                        b.tech_shot_at =
                            now + faster(e.condition.interval(now, ticks(t.n("shot_cd", 1.4))));
                        b.next_hit =
                            now + faster(e.condition.interval(now, ticks(t.n("dev_cd", 1.2))));
                        b.detour = false;
                        self.field.lines.push(specialists::Line {
                            source: Some(e.id),
                            wall_partner: None,
                            start: pos,
                            end: [o.x, o.y],
                            width: 4.,
                            kind: "techz_attached",
                            until: now + 1,
                        });
                        continue;
                    }
                }
                if now < b.tech_cool {
                    dsp_target = nearest_player_pos.map(|point| (point, 0.));
                }
            }
            if e.art == "singularity" {
                let radius = t.n("pull_r", 270.);
                if b.singular_field_until > now {
                    self.field.lines.push(specialists::Line {
                        source: Some(e.id),
                        wall_partner: None,
                        start: pos,
                        end: pos,
                        width: radius,
                        kind: "singularity_pull",
                        until: now + 1,
                    });
                    if f64::from(now) >= b.singular_next_pull {
                        b.singular_next_pull += 0.1 * f64::from(HZ);
                        singular_pulls.push((pos, radius, t.n("pull_force", 175.)));
                    }
                }
                if b.singular_pull_until > 0 && now >= b.singular_pull_until {
                    b.singular_pull_until = 0;
                    let delay = ticks(t.n("tele", 0.85));
                    b.singular_boom = now + delay;
                    ancient_zones.push((e.id, pos, t.n("boom_r", 150.), delay, t.dmg * 1.1));
                }
                if b.singular_boom > 0 && now >= b.singular_boom {
                    b.singular_boom = 0;
                    singular_explosions.push((
                        e.id,
                        pos,
                        t.n("boom_r", 150.) * 0.8,
                        t.dmg * 0.7,
                        t.dmg * 0.5 * power,
                    ));
                    self.field.lines.push(specialists::Line {
                        source: Some(e.id),
                        wall_partner: None,
                        start: pos,
                        end: pos,
                        width: t.n("boom_r", 150.),
                        kind: "singularity_boom",
                        until: now + HZ / 2,
                    });
                    continue;
                }
                if b.singular_pull_until > now || b.singular_boom > now {
                    continue;
                }
            }
            if matches!(e.art, "amplifier" | "parasite") {
                let radius = if e.art == "amplifier" {
                    700.
                } else {
                    t.n("attach_r", 330.)
                };
                let allowed = |v: &&(u32, [f32; 2], &str, bool)| {
                    v.0 != e.id
                        && (!live
                            || (v.3
                                && (!dependent_anchor(v.2)
                                    || e.art == "parasite" && v.2 == "amplifier")))
                };
                let nearest = || {
                    dsp_grid
                        .within(pos, radius)
                        .map(|i| &dsp_mates[i])
                        .filter(|v| allowed(v) && distance(v.1[0], v.1[1]) <= radius)
                        .min_by(|a, c| {
                            distance(a.1[0], a.1[1])
                                .total_cmp(&distance(c.1[0], c.1[1]))
                                .then(a.0.cmp(&c.0))
                        })
                };
                if e.art == "parasite" {
                    let host = dsp_ids
                        .get(&b.parasite_host)
                        .map(|&i| &dsp_mates[i])
                        .filter(allowed)
                        .or_else(nearest);
                    let new_id = host.map_or(0, |v| v.0);
                    if new_id != b.parasite_host {
                        b.parasite_host = new_id;
                        b.parasite_feed = now + ticks(t.n("feed_cd", 1.));
                        b.detour = false;
                    }
                    if let Some(host) = host {
                        attached_parasite = true;
                        dsp_target = Some((host.1, 6.));
                        if now >= b.parasite_feed {
                            b.parasite_feed = now + ticks(t.n("feed_cd", 1.));
                            feeds.push((e.id, host.0));
                        }
                        self.field.lines.push(specialists::Line {
                            source: Some(e.id),
                            wall_partner: None,
                            start: pos,
                            end: host.1,
                            width: 3.,
                            kind: "dsp_parasite",
                            until: now + 1,
                        });
                    }
                } else if let Some(mate) = nearest() {
                    dsp_target = Some((mate.1, t.n("mate_keep", 260.)));
                }
            }
            if live && matches!(e.art, "scheduler" | "admin" | "nfirewall") {
                if now >= b.mate_at {
                    b.mate_at = now + HZ / 2 + e.id % 11;
                    b.mate = frontline_grid
                        .within(pos, 680.)
                        .filter(|&i| distance(frontline[i][0], frontline[i][1]) <= 680.)
                        .min_by(|&a, &c| {
                            distance(frontline[a][0], frontline[a][1])
                                .total_cmp(&distance(frontline[c][0], frontline[c][1]))
                                .then(a.cmp(&c))
                        })
                        .map(|i| frontline[i]);
                    if b.mate.is_some() {
                        b.detour = false;
                    }
                }
                let keep = if e.art == "nfirewall" { 135. } else { 205. };
                dsp_target = b.mate.map(|point| (point, keep));
            }
            if e.art == "dspmodule" {
                dsp_target = module_parents.get(&b.parent).map(|&point| (point, 70.));
                module_pulses.push((e.id, pos));
            }
            if e.art == "observer" {
                let threshold = f64::from(ticks(t.n("att_t", 6.)));
                let visible = focus.is_some()
                    && d < t.n("see", 560.)
                    && self.map.beam_length(pos, aim, d, 1.) >= d;
                b.attention = (b.attention + if visible { 1. } else { -0.4 }).clamp(0., threshold);
                if focus.is_some() && now % (HZ / 2) == e.id % (HZ / 2) {
                    self.field.lines.push(specialists::Line {
                        source: Some(e.id),
                        wall_partner: None,
                        start: pos,
                        end: pos,
                        width: 40. + 150. * (b.attention / threshold) as f32,
                        kind: "dsp_observer_attention",
                        until: now + HZ / 2,
                    });
                }
                if visible && b.attention >= threshold && now >= b.observer_cool {
                    b.attention = threshold * 0.45;
                    b.observer_cool =
                        now + faster(e.condition.interval(now, ticks(t.n("strike_cd", 4.))));
                    let ray = ObserverRay {
                        from: pos,
                        to: [x, y],
                        next: f64::from(now) + 0.15 * f64::from(HZ),
                        until: now + ticks(0.6),
                        damage: damage * 0.85,
                    };
                    observer_pulses.push((e.id, ray.from, ray.to, ray.damage));
                    self.field.lines.push(specialists::Line {
                        source: Some(e.id),
                        wall_partner: None,
                        start: ray.from,
                        end: ray.to,
                        width: 26.,
                        kind: "dsp_observer_ray",
                        until: now + 1,
                    });
                    b.observer_ray = Some(ray);
                    for i in 0..5 {
                        let angle = aim + (i as f32 - 2.) * 0.16;
                        let speed = t.n("pspd", 300.);
                        self.next += 1;
                        self.bullets.push(Bullet {
                            id: self.next,
                            owner: e.id,
                            kind: "hostile",
                            r: 8.,
                            x: e.x,
                            y: e.y,
                            vx: speed * angle.cos(),
                            vy: speed * angle.sin(),
                            expires: now + ticks(2.6),
                            ignore: None,
                            flight: spam::Flight {
                                power: t.dmg * 0.5 * (1. + bonus),
                                start: now,
                                ..Default::default()
                            },
                        });
                    }
                    let velocity = player_velocity.unwrap_or_default();
                    observer_zones.push((
                        e.id,
                        [x + 0.4 * velocity[0], y + 0.4 * velocity[1]],
                        t.dmg * 0.8 * (1. + bonus),
                    ));
                }
            }
            let row = series(e.art);
            let variable = e.art == "randomvar";
            let infinite = e.art == "infinity";
            let integral = e.art == "integral";
            let matrix = e.art == "matrix";
            let element = e.art == "matrixelem";
            let graph_node = e.art == "graphnode";
            let syserror = e.art == "syserror";
            let database_lock = e.art == "dblock";
            let pgadmin = e.art == "dbadmin";
            let graph = e.art == "graph" || graph_node;
            let keep = t.n("keep", 0.);
            let twin = matches!(e.art, "dbtwins" | "dbtwin_pair");
            let hold = row
                || variable
                || infinite
                || matrix
                || e.art == "graph"
                || twin
                || matches!(
                    e.art,
                    "impulse"
                        | "harmonic"
                        | "filter"
                        | "relay"
                        | "phantom"
                        | "amplifier"
                        | "parasite"
                        | "admin"
                        | "observer"
                        | "distribution"
                );
            let (near, far) = if e.art == "observer" {
                (keep - 70., keep + 150.)
            } else if twin {
                (t.n("rmin", 230.), t.n("rmax", 430.))
            } else if hold {
                let tolerance = if infinite || e.art == "impulse" || phantom {
                    70.
                } else if matrix {
                    110.
                } else if graph || e.art == "distribution" {
                    90.
                } else {
                    80.
                };
                (keep - tolerance, keep + tolerance)
            } else {
                (t.n("rmin", keep * 0.78), t.n("rmax", keep * 1.12))
            };
            let mut angle = aim;
            if !ghost
                && d < far
                && now % 16 == e.id % 16
                && self.map.beam_length(pos, aim, d, e.r) < d
            {
                b.detour = true;
            }
            let mut stride =
                e.speed * e.status.speed(now) * e.condition.mobility(now) * (1. + haste);
            if e.art == "techz" && now < b.tech_cool {
                stride *= 0.7;
            }
            if e.art == "singularity"
                && (d <= t.n("approach", 300.) && (!live || has_focus) || !live && !has_focus)
            {
                stride = 0.;
            }
            let attached =
                worm_host.is_some() && gap <= 8. && self.map.beam_length(pos, aim, d, 1.) >= d;
            if attached {
                stride = 0.;
                b.velocity = [0.; 2];
                b.detour = false;
            }
            if phantom && imaginary_phased {
                stride *= t.n("spd_mul", 1.3);
            }
            if integral {
                stride *= 0.75;
            }
            if graph_node || e.art == "dspmodule" && dsp_target.is_none() || e.art == "dspsignal" {
                stride = 0.;
                b.detour = false;
            }
            let side = if e.id % 2 == 0 { 1. } else { -1. };
            if dsp_target.is_some() {
                // Escort and host movement use their own distance, not player spacing.
            } else if phantom && imaginary_phased {
                // In the spectral phase it can traverse walls but cannot attack.
            } else if imaginary && !imaginary_phased {
                if d < 220. {
                    angle += TAU / 2.;
                } else {
                    stride *= 0.9;
                }
            } else if syserror {
                if player_velocity.is_some()
                    && d <= far
                    && self.map.beam_length(pos, aim, d, 1.) >= d
                {
                    if d < near {
                        angle += TAU / 2.;
                    } else {
                        let direction = if b.phase == 0. { side } else { -side };
                        angle += direction * TAU / 4.;
                        stride *= t.n("strafe", 0.6);
                    }
                }
            } else if pgadmin {
                if player_velocity.is_some()
                    && d <= far
                    && self.map.beam_length(pos, aim, d, 1.) >= d
                {
                    if d < near {
                        angle += TAU / 2.;
                    } else if live && b.pulse == 0 {
                        angle += side * TAU / 4.;
                        stride *= 0.35;
                    } else {
                        stride = 0.;
                    }
                }
            } else if database_lock {
                if player_velocity.is_some() {
                    if d < near {
                        angle += TAU / 2.;
                    } else if d <= far && !b.detour {
                        stride = 0.;
                    }
                }
            } else if matches!(e.art, "admin" | "scheduler")
                || e.art == "parasite" && !attached_parasite
            {
                if live && matches!(e.art, "admin" | "scheduler") {
                    // Without a living frontline do not wait alone outside
                    // the fight. Close to the player, then fight from cover.
                    if has_focus && d < 210. {
                        angle += side * TAU / 4.;
                        stride *= 0.45;
                    }
                } else if d < keep {
                    angle += TAU / 2.;
                } else if matches!(e.art, "admin" | "scheduler") {
                    stride = 0.;
                }
            } else if live && e.art == "amplifier" && !has_focus {
                // Without a valid escort, proceed toward an objective. The
                // support pulse still buffs any eligible ally in range.
            } else if hold {
                if d < near {
                    angle += TAU / 2.;
                } else if d <= far && !b.detour {
                    if live && has_focus && !matches!(e.art, "matrix" | "graph" | "observer") {
                        angle += side * TAU / 4.;
                        stride *= 0.35;
                    } else {
                        stride = 0.;
                    }
                }
            } else if matches!(e.art, "elecnode" | "dbfkey") {
                if d < keep {
                    angle += TAU / 2.;
                }
            } else if d < far && near > 0. {
                angle += side * if d < near { TAU / 2. } else { TAU / 4. };
                stride *= t.n("strafe", 0.6);
            }
            if ghost && !imaginary_phased {
                angle += side * 0.95;
            }
            let (route_aim, route_distance) = if let Some((point, keep)) = dsp_target {
                let range = distance(point[0], point[1]);
                angle = (point[1] - e.y).atan2(point[0] - e.x);
                if range <= keep {
                    stride = 0.;
                } else {
                    stride = stride.min((range - keep) * HZ as f32);
                }
                (angle, range)
            } else if e.art == "function" {
                if focus.is_some() {
                    b.phase += t.n("fspd", 1.) / HZ as f32;
                    let point = [
                        x + (b.phase * t.n("fa", 1.)).sin() * t.n("ax", 230.),
                        y + (b.phase * t.n("fb", 2.) + 1.1).sin() * t.n("ay", 150.),
                    ];
                    let range = distance(point[0], point[1]);
                    angle = (point[1] - e.y).atan2(point[0] - e.x);
                    stride = stride.min(range * HZ as f32);
                    (angle, range)
                } else {
                    if !live {
                        stride = 0.;
                    }
                    (aim, d)
                }
            } else if e.art == "homework" {
                if now >= b.mate_at {
                    b.mate_at = now + ticks(0.3);
                    let mut best = 700.;
                    b.mate = None;
                    for i in mate_grid.ordered(pos, 700.) {
                        let [mx, my] = mates[i];
                        let range = distance(mx, my);
                        if range < best {
                            let heading = (my - e.y).atan2(mx - e.x);
                            if self.map.beam_length(pos, heading, range, 1.) >= range {
                                best = range;
                                b.mate = Some([mx, my]);
                            }
                        }
                    }
                    // Route decisions refer to the current escort, not an old path.
                    if b.mate.is_some() {
                        b.detour = false;
                    }
                }
                if let Some([mx, my]) = b.mate {
                    let range = distance(mx, my);
                    angle = (my - e.y).atan2(mx - e.x);
                    if range <= t.n("mate_keep", 250.) {
                        stride = 0.;
                    }
                    (angle, range)
                } else {
                    stride *= 0.7;
                    (aim, d)
                }
            } else if element {
                let Some(&[mx, my]) = matrices.get(&b.parent) else {
                    e.hp = 0.;
                    continue;
                };
                let orbit = t.n("orbit", 105.);
                b.phase = (b.phase + t.n("spin", 1.1) / HZ as f32).rem_euclid(TAU);
                let delta = [
                    mx + orbit * b.phase.cos() - e.x,
                    my + orbit * b.phase.sin() - e.y,
                ];
                let range = delta[0].hypot(delta[1]);
                angle = delta[1].atan2(delta[0]);
                stride = stride.min(range * HZ as f32);
                b.detour = false;
                (angle, range)
            } else {
                (aim, d)
            };

            if e.art == "discharge" {
                if now >= b.steer_at {
                    b.steer_at = now + ticks(t.n("zig_t", 0.16));
                    let spread = t.n("zig", 1.05);
                    // Steering must replay from the scenario seed without consuming
                    // random draws for other profiles, shop offers or combat events.
                    b.steer_angle =
                        aim + rand::Rng::random_range(&mut self.discharge_rng, -spread..=spread);
                }
                angle = b.steer_angle;
            } else if e.art == "whitenoise" {
                if now >= b.steer_at {
                    let period = t.n("turn_t", 0.45);
                    b.steer_at = now
                        + ticks(rand::Rng::random_range(
                            &mut self.discharge_rng,
                            period..period * 1.9,
                        ));
                    b.steer_angle = rand::Rng::random_range(&mut self.discharge_rng, 0.0..TAU);
                    b.noise_speed = rand::Rng::random_range(&mut self.discharge_rng, 0.5..1.35);
                }
                angle = b.steer_angle;
                stride *= b.noise_speed;
            } else if matches!(e.art, "bug" | "dbrow") {
                angle += (age as f32 / 17.).sin() * 0.65;
            }
            if infinite {
                combat::heal(
                    &mut e.hp,
                    e.max_hp,
                    e.max_hp * t.n("regen", 0.035) * e.condition.healing(now) / HZ as f32,
                );
                b.grown = (b.grown + t.n("dmg_gain", 0.25) / HZ as f32)
                    .min(t.dmg * (t.n("dmg_max", 1.7) - 1.));
            }
            if e.art == "memleak" {
                let interval = t.n("grow_t", 3.);
                if b.leak_at == 0 {
                    b.leak_at = now + ticks(interval * 0.5);
                    b.leak_hp = e.max_hp;
                }
                if now >= b.leak_at {
                    b.leak_at = now + ticks(interval);
                    let max_radius = t.n("r_max", 34.);
                    if e.r < max_radius {
                        let radius = (e.r + t.n("grow", 1.5)).min(max_radius);
                        if self.map.free(e.x, e.y, radius) {
                            e.r = radius;
                        }
                        let gain = t.n("hp_gain", 4.);
                        e.max_hp = (e.max_hp + gain).min(b.leak_hp * 2.5);
                        e.hp = (e.hp + gain).min(e.max_hp);
                    }
                    b.grown = (b.grown + t.n("dmg_gain", 1.4)).min(t.dmg * 1.5);
                    e.speed = (e.speed + t.n("spd_gain", 3.5)).min(t.n("spd_max", 118.));
                    if b.leak_puddles < t.n("puddles", 6.) as u32 {
                        b.leak_puddles += 1;
                        ancient_zones.push((
                            e.id,
                            pos,
                            e.r + 24.,
                            ticks(0.95),
                            (t.dmg + b.grown) * 0.7,
                        ));
                    }
                }
            }
            if matches!(e.art, "recursion" | "recursion2") && has_focus {
                let interval = t.n("cd", 4.5);
                if b.recursion_at == 0 {
                    b.recursion_at = now + ticks(interval * 0.7);
                }
                if now >= b.recursion_at {
                    b.recursion_at = now + ticks(interval);
                    let count = recursion_members
                        .iter()
                        .filter(|&&[x, y]| distance(x, y) <= 430.)
                        .take(6)
                        .count();
                    if count < 6 {
                        let key = if e.art == "recursion" {
                            "recursion2"
                        } else {
                            "recursion3"
                        };
                        if let Some(at) =
                            child_position(&self.map, pos, profiles()[key].r * 0.68, e.id, 1, 0)
                        {
                            recursion_members.push(at);
                            divisions.push(((key, e.id, pos, 1), 0.55, 0.68));
                        }
                    }
                }
            }
            if b.fuse > 0 {
                if now > b.fuse {
                    e.hp = 0.;
                }
                continue;
            }
            if e.art == "antilev" && gap <= 28. {
                b.fuse = now + ticks(0.95);
                zones.push((e.id, e.x, e.y, 120., ticks(0.95), 26.));
                continue;
            }
            if e.art == "badlaunch" && gap <= 2. {
                b.fuse = now + 1;
                zones.push((e.id, e.x, e.y, 120., 1, 30.));
                continue;
            }
            if now >= b.next_hit
                && t.flags & 40 == 0
                && !imaginary_phased
                && !attached_parasite
                && !matches!(e.art, "techz" | "singularity")
            {
                let p = self
                    .players
                    .values_mut()
                    .filter(|p| {
                        p.online
                            && p.hp > 0.
                            && distance(p.x, p.y) <= e.r + R + 1.
                            && contact_clear(p.x, p.y)
                    })
                    .min_by(|a, b| distance(a.x, a.y).total_cmp(&distance(b.x, b.y)));
                let u = self
                    .field
                    .units
                    .iter_mut()
                    .filter(|u| {
                        u.hp > 0.
                            && !u.disabled
                            && distance(u.x, u.y) <= e.r + 17.
                            && contact_clear(u.x, u.y)
                    })
                    .min_by(|a, b| distance(a.x, a.y).total_cmp(&distance(b.x, b.y)));
                let mut period = 0;
                if let Some(i) = worm_host {
                    if attached {
                        self.field.units[i].hit(
                            damage * t.n("bite", 0.8),
                            now,
                            e.id,
                            &mut self.journal,
                        );
                        period = ticks(t.n("bite_cd", 1.2));
                    }
                } else if let Some(u) = u
                    && p.as_ref()
                        .is_none_or(|p| distance(p.x, p.y) > distance(u.x, u.y))
                {
                    u.hit(
                        damage * e.status.disorientation(now),
                        now,
                        e.id,
                        &mut self.journal,
                    );
                    period = ticks(0.8);
                } else if let Some(p) = p {
                    let bite = if e.art == "nworm" {
                        t.n("bite", 0.8)
                    } else {
                        1.
                    };
                    let amount = p.hit(now, damage * e.status.disorientation(now) * bite);
                    self.journal
                        .record(now, "player_hit", e.id, p.id, [p.x, p.y], amount);
                    if p.hp <= 0. {
                        self.journal.record(now, "down", e.id, p.id, [p.x, p.y], 0.);
                    }
                    period = ticks(if e.art == "nworm" {
                        t.n("bite_cd", 1.2)
                    } else {
                        0.8
                    });
                } else if distance(o.x, o.y) <= o.r + e.r + 1. && contact_clear(o.x, o.y) {
                    let o = &mut self.objectives[oi];
                    self.journal.damage_objective(
                        now,
                        "siege",
                        e.id,
                        e.id,
                        o,
                        power
                            * e.status.disorientation(now)
                            * if e.art == "nworm" {
                                t.dmg * t.n("bite", 0.8)
                            } else if t.dev_dmg > 0. {
                                0.6 * t.dev_dmg
                            } else {
                                4.
                            },
                    );
                    period = ticks(if e.art == "nworm" {
                        t.n("bite_cd", 1.2)
                    } else {
                        t.n("dev_cd", 1.)
                    });
                }
                if period > 0 {
                    b.next_hit = now
                        + e.status
                            .attack_interval(now, faster(e.condition.interval(now, period)));
                }
            }
            if e.art == "inductor"
                && (!forced || !b.fired)
                && (forced || age % ticks(t.n("iv", 0.2)) == 0)
            {
                let (s, c) = t.n("bend", 0.2).sin_cos();
                let radius = t.n("rad", 265.).powi(2);
                for shot in &mut self.bullets {
                    if shot.kind != "hostile"
                        && (shot.x - e.x).powi(2) + (shot.y - e.y).powi(2) < radius
                    {
                        (shot.vx, shot.vy) = (shot.vx * c - shot.vy * s, shot.vx * s + shot.vy * c);
                        shot.flight.changed = now;
                    }
                }
                b.fired = true;
            }
            if matches!(e.art, "nrouter" | "nfirewall") && now >= b.network_at {
                let router = e.art == "nrouter";
                let radius = t.n("rad", if router { 210. } else { 190. });
                let interval = t.n("iv", 0.15);
                b.network_at = now + ticks(interval);
                let mut redirected = 0;
                for shot in &mut self.bullets {
                    if router && redirected >= 6 {
                        break;
                    }
                    if (shot.x - e.x).powi(2) + (shot.y - e.y).powi(2) >= radius * radius {
                        continue;
                    }
                    if router && shot.kind == "hostile" && redirected < 6 {
                        if let Some(target) = self
                            .players
                            .values()
                            .filter(|p| p.online && p.hp > 0.)
                            .min_by(|a, c| {
                                (a.x - shot.x)
                                    .hypot(a.y - shot.y)
                                    .total_cmp(&(c.x - shot.x).hypot(c.y - shot.y))
                                    .then(a.id.cmp(&c.id))
                            })
                        {
                            let desired = (target.y - shot.y).atan2(target.x - shot.x);
                            let heading = shot.vy.atan2(shot.vx);
                            let delta = desired - heading;
                            let turn = delta.sin().atan2(delta.cos());
                            let limit = t.n("turn", 3.2) * interval;
                            let angle = heading + turn.clamp(-limit, limit);
                            let speed = shot.vx.hypot(shot.vy);
                            (shot.vx, shot.vy) = (angle.cos() * speed, angle.sin() * speed);
                            shot.flight.changed = now;
                            redirected += 1;
                        }
                    } else if !router && shot.kind != "hostile" {
                        // Entering another pulse cannot keep halving the same projectile.
                        let factor = t.n("weaken", 0.5);
                        let old = shot.flight.firewall_factor;
                        shot.flight.firewall_factor =
                            if old > 0. { old.min(factor) } else { factor };
                    }
                }
                self.field.lines.push(specialists::Line {
                    source: Some(e.id),
                    wall_partner: None,
                    start: pos,
                    end: pos,
                    width: radius,
                    kind: if router {
                        "network_router"
                    } else {
                        "network_firewall"
                    },
                    until: b.network_at,
                });
            }
            if e.art == "filter" && now >= b.network_at {
                let radius = t.n("rad", 165.);
                let factor = t.n("weaken", 0.6);
                b.network_at = now + ticks(t.n("iv", 0.25));
                let mut absorbed = Vec::new();
                for shot in self.bullets.iter_mut().rev().filter(|shot| {
                    shot.kind != "hostile"
                        && (shot.x - e.x).powi(2) + (shot.y - e.y).powi(2) < radius * radius
                }) {
                    let old = shot.flight.firewall_factor;
                    shot.flight.firewall_factor = if old > 0. { old.min(factor) } else { factor };
                    if absorbed.len() < t.n("absorb", 1.) as usize {
                        absorbed.push(shot.id);
                    }
                }
                if !absorbed.is_empty() {
                    self.bullets.retain(|shot| !absorbed.contains(&shot.id));
                }
                self.field.lines.push(specialists::Line {
                    source: Some(e.id),
                    wall_partner: None,
                    start: pos,
                    end: pos,
                    width: radius,
                    kind: "dsp_filter",
                    until: b.network_at,
                });
            }
            if e.art == "relay" && now >= b.network_at {
                b.network_at = now + ticks(t.n("iv", 0.45));
                let radius = t.n("rad", 230.);
                let stride = (self.bullets.len() / 300).max(1);
                let mut copies = Vec::new();
                for shot in self
                    .bullets
                    .iter()
                    .step_by(stride)
                    .filter(|shot| {
                        shot.kind == "hostile"
                            && shot.owner != e.id
                            && now < shot.expires
                            && (shot.x - e.x).powi(2) + (shot.y - e.y).powi(2) < radius * radius
                    })
                    .take(t.n("n", 2.) as usize)
                {
                    let sign = if shot.id % 2 == 1 { 1. } else { -1. };
                    let angle = shot.vy.atan2(shot.vx) + t.n("turn", 0.9) * sign;
                    let speed = shot.vx.hypot(shot.vy) * t.n("mul", 1.05);
                    let raw = if shot.flight.power > 0. {
                        shot.flight.power
                    } else {
                        12.
                    };
                    self.next += 1;
                    copies.push(Bullet {
                        id: self.next,
                        owner: e.id,
                        kind: "hostile",
                        x: shot.x,
                        y: shot.y,
                        r: shot.r,
                        vx: speed * angle.cos(),
                        vy: speed * angle.sin(),
                        expires: now + (((shot.expires - now) as f32 * 0.8) as u32).max(1),
                        ignore: None,
                        flight: spam::Flight {
                            power: raw * t.n("dmg_mul", 0.8),
                            start: now,
                            ..Default::default()
                        },
                    });
                }
                if !copies.is_empty() {
                    self.bullets.extend(copies);
                    self.field.lines.push(specialists::Line {
                        source: Some(e.id),
                        wall_partner: None,
                        start: pos,
                        end: pos,
                        width: radius,
                        kind: "dsp_relay",
                        until: now + HZ / 4,
                    });
                }
            }
            if variable {
                let elapsed = now - *b.variance.start.get_or_insert(now);
                let notice = ticks(t.n("tele", 0.9));
                let cycle = (elapsed + notice) / ticks(t.n("period", 3.4));
                let mode = cycle % 4;
                if cycle > b.variance.cycle {
                    b.variance.cycle = cycle;
                    b.variance.in_burst = 0;
                    if mode == 3 {
                        b.cast = now;
                    }
                    self.field.lines.push(specialists::Line {
                        source: None,
                        wall_partner: None,
                        start: pos,
                        end: pos,
                        width: e.r * 3.2,
                        kind: [
                            "random_spread",
                            "random_aimed",
                            "random_ring",
                            "random_burst",
                        ][mode as usize],
                        until: now + notice,
                    });
                }
                if b.cast == 0 {
                    b.cast = if forced {
                        now
                    } else {
                        now + HZ / 2 + e.id.wrapping_mul(13) % (HZ / 2)
                    };
                }
                if now >= b.cast
                    && (!forced || !b.fired)
                    && d < 760.
                    && self.map.beam_length(pos, aim, d, 2.) >= d
                {
                    let speed = t.n("pspd", 250.);
                    let n = t.n("n", 7.) as usize;
                    let (count, arc, heading, speed, damage, life, cd) = match mode {
                        1 => (3, 0.08, aim, speed * 1.15, 0.8, 2.6, t.n("cd", 1.6)),
                        2 => (
                            n + 4,
                            TAU,
                            rand::Rng::random_range(&mut self.rng, 0.0..TAU),
                            speed * 0.9,
                            0.5,
                            3.,
                            t.n("cd", 1.6),
                        ),
                        3 => {
                            b.variance.in_burst += 1;
                            let cd = if b.variance.in_burst >= t.n("burst_n", 4.) as u32 {
                                b.variance.in_burst = 0;
                                t.n("burst_rest", 1.5)
                            } else {
                                t.n("burst_gap", 0.13)
                            };
                            (
                                1,
                                0.,
                                aim + rand::Rng::random_range(&mut self.rng, -0.12..=0.12),
                                speed * 1.2,
                                0.6,
                                2.2,
                                cd,
                            )
                        }
                        _ => (n, 0.30, aim, speed, 0.55, 2.8, t.n("cd", 1.6)),
                    };
                    b.fired = true;
                    b.cast = now
                        + e.status
                            .attack_interval(now, faster(e.condition.interval(now, ticks(cd))));
                    for j in 0..count {
                        let angle = heading
                            + if mode == 2 {
                                TAU * j as f32 / count as f32
                            } else {
                                arc * (j as f32 - (count - 1) as f32 / 2.)
                            };
                        self.next += 1;
                        self.bullets.push(Bullet {
                            id: self.next,
                            owner: e.id,
                            kind: "hostile",
                            r: 5.,
                            x: e.x,
                            y: e.y,
                            vx: speed * angle.cos(),
                            vy: speed * angle.sin(),
                            expires: now + ticks(life),
                            ignore: None,
                            flight: spam::Flight {
                                power: (t.dmg + b.grown) * damage,
                                start: now,
                                ..Default::default()
                            },
                        });
                    }
                }
            }
            if b.cast == 0 {
                b.cast = match e.art {
                    _ if forced => now,
                    "capacitor" => now + ticks(t.n("charge_t", 3.)),
                    "integral" => {
                        b.steer_at = now;
                        now + e.condition.interval(now, ticks(t.n("charge_t", 3.4)))
                    }
                    "homework" => now + ticks(t.n("cd", 2.)),
                    "dbduplicate" => now + ticks(t.n("cd", 4.6)),
                    "dbfkey" | "ramus" | "ramus_pair" => now + ticks(t.n("cd", 3.)),
                    "much" => now + ticks(t.n("cd", 3.4)),
                    "syserror" => now + ticks(t.n("cd", 4.2)),
                    "ancient" => now + ticks(t.n("cd", 5.)),
                    "dbelephant" => now + ticks(t.n("cd", 3.4)),
                    "dblock" => now + ticks(t.n("cd", 4.)),
                    "dbadmin" => now + ticks(t.n("cd", 2.9)),
                    "many" => now + ticks(t.n("cd", 4.2)),
                    // Legacy starts after 0.5–1s, then uses the full period.
                    "series" | "series2" => now + HZ / 2 + e.id.wrapping_mul(13) % (HZ / 2),
                    "acsource" | "discharge" | "dbtwins" | "dbtwin_pair" | "impulse" => now,
                    _ if recursion(e.art) => now + ticks(t.n("shot_cd", 2.6) * 0.45),
                    _ => now + ticks(t.n("cd", 1.5) * 0.45),
                };
            }
            if integral && !forced {
                let duration = (b.cast - b.steer_at).max(1);
                let quarter = (4 * (now - b.steer_at).min(duration) / duration) as f32;
                if quarter > b.phase {
                    b.phase = quarter;
                    self.field.lines.push(specialists::Line {
                        source: None,
                        wall_partner: None,
                        start: pos,
                        end: pos,
                        width: e.r * 3.,
                        kind: "integral_charge",
                        until: now + HZ / 4,
                    });
                }
            }
            if e.art == "ancient"
                && now >= b.cast
                && (!forced || !b.fired)
                && d <= 760.
                && self.map.beam_length(pos, aim, d, 1.) >= d
            {
                b.steer_at = now;
                b.phase = 0.;
                b.fired = true;
                let delay = ticks(t.n("charge_t", 2.3));
                b.pulse = now + delay;
                let [vx, vy] = player_velocity.unwrap_or_default();
                let lead = [x + vx * 0.3, y + vy * 0.3];
                let lead_distance = distance(lead[0], lead[1]);
                let lead_heading = (lead[1] - e.y).atan2(lead[0] - e.x);
                let at = if self.map.free(lead[0], lead[1], 1.)
                    && self.map.beam_length(pos, lead_heading, lead_distance, 1.) >= lead_distance
                {
                    lead
                } else {
                    [x, y]
                };
                ancient_zones.push((e.id, at, t.n("rad", 120.), delay, t.dmg));
                self.field.lines.push(specialists::Line {
                    source: None,
                    wall_partner: None,
                    start: pos,
                    end: pos,
                    width: e.r * 3.2,
                    kind: "ancient_charge",
                    until: now + HZ / 4,
                });
                continue;
            }
            if pgadmin
                && b.pulse == 0
                && now >= b.cast
                && (!forced || !b.fired)
                && d <= 760.
                && self.map.beam_length(pos, aim, d, 1.) >= d
            {
                let [vx, vy] = player_velocity.unwrap_or_default();
                let lead = [x + vx * 0.3, y + vy * 0.3];
                let lead_distance = distance(lead[0], lead[1]);
                let lead_heading = (lead[1] - e.y).atan2(lead[0] - e.x);
                let center = if self.map.free(lead[0], lead[1], 1.)
                    && self.map.beam_length(pos, lead_heading, lead_distance, 1.) >= lead_distance
                {
                    lead
                } else {
                    [x, y]
                };
                b.steer_angle = (center[1] - e.y).atan2(center[0] - e.x);
                b.grid_anchor = center;
                b.fired = true;
                b.pulse = now + ticks(t.n("tele", 0.8));
                let (uy, ux) = b.steer_angle.sin_cos();
                let n = t.n("n", 4.);
                self.field.lines.push(specialists::Line {
                    source: None,
                    wall_partner: None,
                    start: center,
                    end: [center[0] + ux * n, center[1] + uy * n],
                    width: t.n("step", 66.),
                    kind: "pgadmin_grid",
                    until: now + 1,
                });
                self.journal.record(now, "pgadmin_grid", e.id, 0, center, n);
            }
            if b.pulse > now && !pgadmin {
                continue;
            }
            if e.art == "nswitch" && b.network_echo_at != 0 && now >= b.network_echo_at {
                b.network_echo_at = 0;
                let n = t.n("n", 4.) as usize;
                for j in 0..n {
                    let a = b.network_echo_angle
                        - t.n("spread", 0.2) * (j as f32 - (n - 1) as f32 / 2.);
                    let speed = t.n("pspd", 270.);
                    self.next += 1;
                    self.bullets.push(Bullet {
                        id: self.next,
                        owner: e.id,
                        kind: "hostile",
                        r: 7.,
                        x: e.x,
                        y: e.y,
                        vx: speed * a.cos(),
                        vy: speed * a.sin(),
                        expires: now + ticks(2.6),
                        ignore: None,
                        flight: spam::Flight {
                            power: t.dmg * 0.5 * (1. + bonus),
                            start: now,
                            ..Default::default()
                        },
                    });
                }
            }
            if e.art == "impulse" && b.burst_left > 0 && now >= b.burst_at {
                let angle = aim + rand::Rng::random_range(&mut self.discharge_rng, -0.05..0.05);
                let speed = t.n("pspd", 330.);
                self.next += 1;
                self.bullets.push(Bullet {
                    id: self.next,
                    owner: e.id,
                    kind: "hostile",
                    r: 7.,
                    x: e.x,
                    y: e.y,
                    vx: speed * angle.cos(),
                    vy: speed * angle.sin(),
                    expires: now + ticks(2.6),
                    ignore: None,
                    flight: spam::Flight {
                        power: t.dmg * 0.5 * (1. + bonus),
                        start: now,
                        ..Default::default()
                    },
                });
                b.burst_left -= 1;
                b.burst_at = now + ticks(t.n("gap", 0.11));
                if b.burst_left == 0 {
                    b.cast =
                        b.burst_at + faster(e.condition.interval(now, ticks(t.n("cycle", 1.5))));
                }
            }
            let twin_beat =
                !twin || forced || age.saturating_sub(1) % ticks(t.n("period", 2.8)) == 0;
            if !variable
                && !element
                && twin_beat
                && !matches!(
                    e.art,
                    "inductor"
                        | "ancient"
                        | "dbadmin"
                        | "filter"
                        | "relay"
                        | "dspmodule"
                        | "observer"
                        | "techz"
                )
                && !(phantom && imaginary_phased)
                && !attached_parasite
                && !(e.art == "impulse" && b.burst_left > 0)
                && (b.pulse != 0
                    || now >= b.cast
                        && (!forced || !b.fired)
                        && (e.art != "much"
                            || d <= t.n("reach", 265.)
                                && self.map.beam_length(pos, aim, d, 1.) >= d)
                        && (!(syserror || database_lock) || player_velocity.is_some())
                        && (!matches!(e.art, "function" | "distribution" | "singularity") && !recursion(e.art)
                            || has_focus
                                && self.map.beam_length(pos, aim, d, 1.) >= d
                                && (e.art != "distribution" || d <= t.n("keep", 380.) + 160.))
                        // A blocked attempt does not consume Discharge's armed pair.
                        && (e.art != "discharge" || self.map.beam_length(pos, aim, d, 1.) >= d)
                        && (!(infinite || matrix) || self.map.beam_length(pos, aim, d, 2.) >= d)
                        && (d < 760.
                            || forced
                            || ghost && !imaginary
                            || matches!(e.art, "homework" | "many" | "amplifier" | "admin")
                            || integral
                            || graph
                            || matches!(e.art, "elecnode" | "dbfkey" | "ramus" | "ramus_pair")
                            || row))
            {
                if e.art == "capacitor" && b.pulse == 0 {
                    let delay = ticks(t.n("tele", 0.85));
                    b.pulse = now + delay;
                    zones.push((e.id, e.x, e.y, t.n("rad", 155.), delay, t.dmg * 0.7));
                    continue;
                }
                b.fired = true;
                let cd = if recursion(e.art) {
                    t.n("shot_cd", 2.6)
                } else {
                    t.n(
                        "cd",
                        t.n(
                            "period",
                            t.n("hop_cd", t.n("dash_cd", t.n("shot_cd", t.n("cycle", 3.)))),
                        ),
                    )
                };
                if integral {
                    b.steer_at = now;
                    b.phase = 0.;
                    b.cast = now + e.condition.interval(now, ticks(t.n("charge_t", 3.4)));
                } else {
                    let stagger = if e.art == "much" {
                        (e.id % 7) as f32 * 0.12
                    } else {
                        0.
                    };
                    let period = faster(e.condition.interval(now, ticks(cd + stagger)));
                    b.cast = now + e.status.attack_interval(now, period);
                }
                if b.pulse != 0 {
                    b.pulse = 0;
                    let notice = ticks(t.n("tele", 0.85));
                    let rest = ticks(cd + t.n("charge_t", 3.) - t.n("tele", 0.85));
                    // Delay the next charge without lengthening an armed warning.
                    b.cast = now + (e.status.attack_interval(now, rest + notice) - notice);
                }
                let kids = counts.get(&e.id).copied().unwrap_or(0);
                let mut summon = |key, cap: usize, n: usize| {
                    if kids < cap {
                        calls.push((key, e.id, pos, n.min(cap - kids)));
                    }
                };
                let mark_angle = if matches!(e.art, "nping" | "dbindex") {
                    let chosen = self
                        .players
                        .values_mut()
                        .filter(|p| p.online && p.hp > 0. && p.stats.marked_until <= now)
                        .min_by(|a, c| {
                            distance(a.x, a.y)
                                .total_cmp(&distance(c.x, c.y))
                                .then(a.id.cmp(&c.id))
                        });
                    chosen.map(|p| {
                        p.stats.marked_until = now + ticks(t.n("mark_dur", 5.5));
                        p.stats.vulnerable_until = now + ticks(t.n("vuln_dur", 4.5));
                        p.stats.vulnerability = t.n("vuln", 0.25);
                        self.journal.record(
                            now,
                            "network_mark",
                            e.id,
                            p.id,
                            [p.x, p.y],
                            p.stats.vulnerability,
                        );
                        (p.y - e.y).atan2(p.x - e.x)
                    })
                } else {
                    None
                };
                let shot_aim = mark_angle.unwrap_or(aim);
                let first_shot = self.bullets.len();
                let mut volley = |n: usize, arc: f32, speed: f32, offset: f32| {
                    for j in 0..n {
                        let a = shot_aim
                            + offset
                            + if arc >= TAU {
                                TAU * j as f32 / n as f32
                            } else {
                                arc * (j as f32 - (n - 1) as f32 / 2.)
                            };
                        self.next += 1;
                        self.bullets.push(Bullet {
                            id: self.next,
                            owner: e.id,
                            kind: "hostile",
                            r: if e.art == "dblock" { 7. } else { 5. },
                            x: e.x,
                            y: e.y,
                            vx: speed * a.cos(),
                            vy: speed * a.sin(),
                            expires: now
                                + match e.art {
                                    "function" => ticks(2.8),
                                    "acsource" | "capacitor" | "distribution" => 3 * HZ,
                                    _ => 6 * HZ,
                                },
                            ignore: None,
                            flight: spam::Flight {
                                ac: e.art == "acsource",
                                power: (t.dmg + b.grown)
                                    * phase_power
                                    * (1. + bonus)
                                    * match e.art {
                                        "acsource" => 0.55,
                                        "capacitor" => 0.8,
                                        _ => 1.,
                                    },
                                start: now,
                                ..Default::default()
                            },
                        });
                    }
                };
                match e.art {
                    "ginger" | "cursor" | "pointer" | "dbrat" => {
                        if d <= t.n("range", t.n("hop_range", 600.)) || forced {
                            let delay = ticks(t.n("tele", 0.));
                            let duration = ticks(t.n("dash_t", t.n("hop_t", 0.4)));
                            b.dash = now + delay + duration;
                            b.rush = [aim, (now + delay) as f32];
                            if delay > 1 {
                                self.field.lines.push(specialists::Line {
                                    source: Some(e.id),
                                    wall_partner: None,
                                    start: pos,
                                    end: [x, y],
                                    width: e.r * 2.,
                                    kind: "roll",
                                    until: now + delay,
                                });
                            }
                        } else {
                            b.cast = now + 8;
                        }
                    }
                    "spacejunk" => summon("debris", 4, 1),
                    "many" => {
                        let floor = e.max_hp * 0.45;
                        if e.hp > floor {
                            let radius = profiles()["many_little"].r;
                            let nearby = small_many
                                .iter()
                                .filter(|&&[x, y]| (x - pos[0]).hypot(y - pos[1]) <= 520.)
                                .count();
                            let count =
                                (t.n("max_kids", 6.) as usize).saturating_sub(nearby).min(2);
                            if count > 0 {
                                divisions.push((("many_little", e.id, pos, count), 0.55, 1.));
                                // Reserve the expected children now so two parents
                                // in the same tick share this local population limit.
                                small_many.extend((0..count).filter_map(|j| {
                                    child_position(&self.map, pos, radius, e.id, count, j)
                                }));
                                e.hp = (e.hp - e.max_hp * 0.1).max(floor);
                            }
                        }
                    }
                    "tracemode" => summon("trace_inst", 3, 1),
                    "dbduplicate" => {
                        let local = duplicate_copies
                            .iter()
                            .filter(|&&[x, y]| (x - pos[0]).hypot(y - pos[1]) <= 460.)
                            .count();
                        if local < t.n("max_copies", 3.) as usize {
                            let radius = t.n("scale", 0.7);
                            let r = profiles()["dbdup_copy"].r * radius;
                            if let Some(at) = child_position(&self.map, pos, r, e.id, 1, 0) {
                                // A second parent casting this tick uses the same local cap.
                                duplicate_copies.push(at);
                                divisions.push((
                                    ("dbdup_copy", e.id, pos, 1),
                                    t.n("hp_mul", 0.55),
                                    radius,
                                ));
                            }
                        }
                    }
                    "dbtwins" | "dbtwin_pair" => volley(
                        t.n("n", 5.) as usize,
                        t.n("spread", 0.17) * if t.n("mirror", 0.) > 0. { -1. } else { 1. },
                        t.n("pspd", 270.),
                        0.,
                    ),
                    "recursion" | "recursion2" | "recursion3" => volley(1, 0., 220., 0.),
                    "series" | "series2" => {
                        let key = if e.art == "series" {
                            "series2"
                        } else {
                            "series3"
                        };
                        let limit = t.n("max_local", 8.) as usize;
                        let nearby = series_members
                            .iter()
                            .filter(|&&[x, y]| {
                                (x - pos[0]).powi(2) + (y - pos[1]).powi(2) <= 620. * 620.
                            })
                            .take(limit)
                            .count();
                        let radius = 0.85;
                        if nearby < limit
                            && let Some(point) = child_position(
                                &self.map,
                                pos,
                                profiles()[key].r * radius,
                                e.id,
                                1,
                                0,
                            )
                        {
                            series_members.push(point);
                            divisions.push(((key, e.id, pos, 1), t.n("hp_mul", 0.6), radius));
                            // Visual-only division cue: do not add a threat zone.
                            self.field.lines.push(specialists::Line {
                                source: None,
                                wall_partner: None,
                                start: pos,
                                end: pos,
                                width: e.r * 2.4,
                                kind: "series_division",
                                until: now + HZ / 2,
                            });
                            // Spending mass cannot heal HP already below the floor.
                            e.hp = e.hp.min((e.hp - e.max_hp * 0.12).max(e.max_hp * 0.4));
                        }
                    }
                    "admin" => {
                        let local = modules
                            .iter()
                            .filter(|&&[x, y]| distance(x, y) <= t.n("mod_r", 420.))
                            .count();
                        if local < t.n("max_mod", 3.) as usize {
                            if let Some(at) = module_position(&self.map, pos, e.id, now) {
                                modules.push(at);
                                calls.push(("dspmodule", e.id, pos, 1));
                            }
                        }
                    }
                    "amplifier" => homework_pulses.push((
                        e.id,
                        pos,
                        t.n("rad", 300.),
                        ticks(t.n("dur", 4.5)),
                        t.n("power", 0.35),
                        t.n("spd_mul", 0.15),
                        t.n("rate", 0.3),
                    )),
                    "parasite" => {
                        if self.map.beam_length(pos, aim, d, 2.) >= d {
                            volley(1, 0., t.n("pspd", 270.), 0.);
                        }
                    }
                    "graph" | "graphnode" | "elecnode" | "dbfkey" | "ramus" | "ramus_pair" => {
                        link_casts.push((e.id, damage))
                    }
                    "matrix" => volley(t.n("n", 5.) as usize, 0.22, t.n("pspd", 250.), 0.),
                    "homework" => homework_pulses.push((
                        e.id,
                        pos,
                        t.n("rad", 330.),
                        ticks(t.n("dur", 4.5)),
                        t.n("dmg_mul", 1.35) - 1.,
                        t.n("spd_mul", 1.14) - 1.,
                        0.,
                    )),
                    "ndhcp" => dhcp_pulses.push((
                        e.id,
                        pos,
                        t.n("rad", 330.),
                        ticks(t.n("dur", 5.)),
                        t.n("dmg_bonus", 0.25),
                        t.n("spd_bonus", 0.3),
                        t.n("resist", 0.3),
                    )),
                    "scheduler" => {
                        let radius = t.n("rad", 300.);
                        let mut candidates: Vec<_> = dsp_grid
                            .ordered(pos, radius)
                            .into_iter()
                            .map(|i| &dsp_mates[i])
                            .filter(|v| v.0 != e.id && distance(v.1[0], v.1[1]) <= radius)
                            .map(|v| v.0)
                            .collect();
                        for _ in 0..(t.n("n", 2.) as usize).min(candidates.len()) {
                            let index = rand::Rng::random_range(
                                &mut self.discharge_rng,
                                0..candidates.len(),
                            );
                            scheduled_buffs.push((
                                e.id,
                                candidates.swap_remove(index),
                                pos,
                                ticks(t.n("dur", 5.)),
                                t.n("power", 0.35),
                                t.n("spd_mul", 0.25),
                            ));
                        }
                    }
                    "nping" | "dbindex" => {
                        if mark_angle.is_some() {
                            volley(1, 0., t.n("pspd", 330.), 0.);
                        }
                    }
                    "ntcp" => volley(t.n("n", 2.) as usize, 0.22, t.n("pspd", 250.), 0.),
                    "nudp" => volley(
                        t.n("n", 5.) as usize,
                        t.n("spread", 0.12),
                        t.n("pspd", 520.),
                        0.,
                    ),
                    "nrouter" => {
                        if self.map.beam_length(pos, aim, d, 2.) >= d {
                            volley(1, 0., t.n("pspd", 230.), 0.);
                        }
                    }
                    "nfirewall" => {
                        if self.map.beam_length(pos, aim, d, 2.) >= d {
                            volley(t.n("n", 3.) as usize, 0.18, t.n("pspd", 240.), 0.);
                        }
                    }
                    "nswitch" => {
                        volley(
                            t.n("n", 4.) as usize,
                            t.n("spread", 0.2),
                            t.n("pspd", 270.),
                            0.,
                        );
                        let delay = ticks(t.n("dup_t", 0.35));
                        b.network_echo_at = now + delay;
                        b.network_echo_angle = aim;
                        b.cast += delay;
                    }
                    "acsource" => {
                        b.phase += 0.85;
                        volley(
                            t.n("n", 5.) as usize,
                            t.n("spread", 0.17),
                            t.n("pspd", 250.),
                            b.phase.sin() * t.n("amp", 0.75),
                        );
                    }
                    "discharge" => {
                        for _ in 0..2 {
                            volley(
                                1,
                                0.,
                                320.,
                                angle - aim + rand::Rng::random_range(&mut self.rng, -0.5..0.5),
                            );
                        }
                    }
                    "capacitor" => volley(
                        t.n("n", 18.) as usize,
                        TAU,
                        t.n("pspd", 300.),
                        rand::Rng::random_range(&mut self.rng, 0.0..TAU),
                    ),
                    "infinity" => {
                        let speed = t.n("pspd", 260.);
                        volley(3, 0.14, speed, 0.);
                        volley(6, 0.2, speed * 0.8, std::f32::consts::PI);
                    }
                    "integral" => volley(
                        t.n("n", 14.) as usize,
                        TAU,
                        t.n("pspd", 270.),
                        rand::Rng::random_range(&mut self.rng, 0.0..TAU),
                    ),
                    "function" => volley(3, 0.2, t.n("pspd", 250.), 0.),
                    "distribution" => {
                        let rng = &mut self.discharge_rng;
                        let cx = x + rand::Rng::random_range(rng, -120.0..120.0);
                        let cy = y + rand::Rng::random_range(rng, -120.0..120.0);
                        for _ in 0..t.n("zones", 4.) as u32 {
                            let a = rand::Rng::random_range(rng, 0.0..TAU);
                            let r = rand::Rng::random_range(rng, 40.0..t.n("reach", 260.));
                            let radius = rand::Rng::random_range(rng, 55.0..t.n("rad_max", 125.));
                            let delay = rand::Rng::random_range(rng, 0.85..t.n("tele_max", 1.9));
                            let power = t.dmg * rand::Rng::random_range(rng, 0.5..0.95);
                            ancient_zones.push((
                                e.id,
                                [cx + a.cos() * r, cy + a.sin() * r],
                                radius,
                                ticks(delay),
                                power,
                            ));
                        }
                        for _ in 0..t.n("n", 3.) as u32 {
                            let angle = rand::Rng::random_range(rng, 0.0..TAU);
                            let speed = rand::Rng::random_range(rng, 180.0..300.0);
                            volley(1, 0., speed, angle - shot_aim);
                        }
                    }
                    "much" => {
                        let mut at = [x, y];
                        if let Some([vx, vy]) = much_velocity {
                            let [px, py] = [x + vx * 0.25, y + vy * 0.25];
                            let range = distance(px, py);
                            let heading = (py - e.y).atan2(px - e.x);
                            if self.map.beam_length(pos, heading, range, 1.) >= range {
                                at = [px, py];
                            }
                        }
                        stomps.push((
                            e.id,
                            at,
                            t.n("rad", 130.),
                            ticks(t.n("tele", 1.)),
                            t.dmg * 1.2,
                        ));
                    }
                    "syserror" => {
                        b.phase = 1. - b.phase;
                        let [vx, vy] = player_velocity.unwrap();
                        let lead = [x + vx * 0.35, y + vy * 0.35];
                        let at = if self.map.free(lead[0], lead[1], 1.) {
                            lead
                        } else {
                            [x, y]
                        };
                        suppression_zones.push((
                            e.id,
                            at,
                            t.n("rad", 105.),
                            ticks(t.n("tele", 1.5)),
                            t.dmg * 0.5,
                            ticks(t.n("sup_dur", 3.2)),
                        ));
                    }
                    "dbelephant" => {
                        let [vx, vy] = player_velocity.unwrap_or_default();
                        let lead = [x + vx * 0.25, y + vy * 0.25];
                        let at = if self.map.free(lead[0], lead[1], 1.) {
                            lead
                        } else {
                            [x, y]
                        };
                        elephant_stomps.push((
                            e.id,
                            at,
                            t.n("rad", 135.),
                            ticks(t.n("tele", 1.05)),
                            t.dmg * 0.55,
                            t.n("dev_mult", 1.4),
                        ));
                    }
                    "dblock" => {
                        let [vx, vy] = player_velocity.unwrap();
                        let lead = [x + vx * 0.35, y + vy * 0.35];
                        let at = if self.map.free(lead[0], lead[1], 1.) {
                            lead
                        } else {
                            [x, y]
                        };
                        lock_zones.push((
                            e.id,
                            at,
                            t.n("rad", 108.),
                            ticks(t.n("tele", 1.35)),
                            t.dmg * 0.7,
                            ticks(t.n("root_dur", 1.15)),
                        ));
                    }
                    "singularity" => {
                        let pull = t.n("pull_t", 1.4);
                        b.singular_pull_until = now + ticks(pull);
                        b.singular_field_until = now + ticks(pull + 0.3);
                        b.singular_next_pull = f64::from(now) + 0.1 * f64::from(HZ);
                        self.field.lines.push(specialists::Line {
                            source: Some(e.id),
                            wall_partner: None,
                            start: pos,
                            end: pos,
                            width: t.n("pull_r", 270.),
                            kind: "singularity_pull",
                            until: now + 1,
                        });
                        continue;
                    }
                    "impulse" => {
                        volley(
                            1,
                            0.,
                            t.n("pspd", 330.),
                            rand::Rng::random_range(&mut self.discharge_rng, -0.05..0.05),
                        );
                        b.burst_left = t.n("n", 3.) as u32 - 1;
                        b.burst_at = now + ticks(t.n("gap", 0.11));
                    }
                    "harmonic" => {
                        if self.map.beam_length(pos, aim, d, 2.) >= d {
                            b.phase += t.n("phase", 0.7);
                            volley(
                                t.n("n", 4.) as usize,
                                t.n("spread", 0.16),
                                t.n("pspd", 250.),
                                b.phase.sin() * t.n("amp", 0.6),
                            );
                        }
                    }
                    "whitenoise" => {
                        let n = t.n("n", 6.) as usize;
                        let base = rand::Rng::random_range(&mut self.discharge_rng, 0.0..TAU);
                        let spread = t.n("spread", 0.9);
                        for j in 0..n {
                            let jitter =
                                rand::Rng::random_range(&mut self.discharge_rng, -spread..spread);
                            let angle = base + j as f32 * TAU / n as f32 + jitter;
                            let speed = t.n("pspd", 280.)
                                * rand::Rng::random_range(&mut self.discharge_rng, 0.7..1.3);
                            volley(1, 0., speed, angle - shot_aim);
                        }
                        let delay = t.n("cd", 1.25)
                            * rand::Rng::random_range(&mut self.discharge_rng, 0.8..1.25);
                        let period = e.condition.interval(now, ticks(delay));
                        b.cast = now + e.status.attack_interval(now, period);
                    }
                    "phantom" => {
                        if self.map.beam_length(pos, aim, d, 2.) >= d {
                            volley(3, 0.18, t.n("pspd", 300.), 0.);
                        }
                    }
                    "process" if age % ticks(3.9) > ticks(2.4) => {}
                    "reptiloid" | "badlaunch" | "antilev" | "resistor" | "debris"
                    | "many_little" | "memleak" | "dbrow" | "bug" | "dbdup_copy" | "nworm"
                    | "matrixelem" | "series3" => {}
                    _ => volley(
                        t.n("n", 1.) as usize,
                        if e.art == "dspsignal" {
                            TAU
                        } else {
                            t.n("spread", 0.18)
                        },
                        t.n("pspd", 260.),
                        if e.art == "harmonic" {
                            (age as f32 / 30.).sin() * 0.32
                        } else {
                            0.
                        },
                    ),
                }
                for shot in &mut self.bullets[first_shot..] {
                    let (radius, life, factor) = match e.art {
                        "ntcp" => (7., 4., 0.65),
                        "nudp" => (5., 1.8, 0.45),
                        "nrouter" => (8., 3., 0.5),
                        "nfirewall" => (7., 2.8, 0.45),
                        "nswitch" => (7., 2.6, 0.5),
                        "nping" => (7., 2.4, 0.5),
                        "dbindex" => (7., 2.6, 0.7),
                        "impulse" => (7., 2.6, 0.5),
                        "harmonic" => (7., 3., 0.55),
                        "phantom" => (8., 2.6, 0.6),
                        "parasite" => (8., 2.4, 0.6),
                        "function" => (5., 2.8, 0.6),
                        "distribution" => (5., 3., 0.45),
                        "recursion" | "recursion2" | "recursion3" => (6., 1.6, 0.8),
                        "whitenoise" => (
                            7.,
                            3.,
                            rand::Rng::random_range(&mut self.discharge_rng, 0.5..0.9),
                        ),
                        _ => continue,
                    };
                    shot.r = radius;
                    shot.expires = now + ticks(life);
                    shot.flight.power *= factor;
                    if recursion(e.art) {
                        shot.flight.hostile_split_at = now + ticks(0.7);
                    }
                    if e.art == "harmonic" {
                        // This profile uses the same authored lateral amplitude,
                        // frequency and forward speed as AC Source.
                        shot.flight.ac = true;
                    }
                    if e.art == "ntcp" {
                        shot.flight.hostile_homing = t.n("turn", 3.4);
                        shot.flight.hostile_target = b.intercept;
                    }
                }
                if integral {
                    for shot in &mut self.bullets[first_shot..] {
                        shot.flight.power *= 0.7;
                        shot.expires = now + ticks(3.2);
                    }
                    following_zones.push((
                        e.id,
                        e.x,
                        e.y,
                        t.n("rad", 130.),
                        ticks(0.85),
                        t.dmg * 0.9,
                    ));
                }
                if twin {
                    for shot in &mut self.bullets[first_shot..] {
                        shot.flight.power *= 0.6;
                        shot.expires = now + ticks(2.4);
                    }
                }
                if matrix {
                    for shot in &mut self.bullets[first_shot..] {
                        shot.flight.power *= 0.55;
                        shot.expires = now + 3 * HZ;
                    }
                }
                if infinite {
                    for (i, shot) in self.bullets[first_shot..].iter_mut().enumerate() {
                        let (damage, life) = if i < 3 { (0.6, 3.) } else { (0.4, 3.4) };
                        shot.flight.power *= damage;
                        shot.expires = now + ticks(life);
                    }
                }
            }
            if now < b.dash {
                if now < (b.rush[1] as u32) {
                    continue;
                }
                angle = b.rush[0];
                stride = t.n("hop_spd", t.n("dash_spd", stride * t.n("dash_mul", 2.3)));
            } else if gap <= 1.
                && near == 0.
                && contact_clear(x, y)
                && !ghost
                && !element
                && !imaginary
                && !matches!(e.art, "whitenoise" | "function")
                && !(e.art == "techz" && now < b.tech_cool)
            {
                continue;
            }
            // A failed straight step must not alternate with a successful step back
            // towards the same wall. Follow the flow until the route is clear again.
            if b.detour
                && now % 8 == e.id % 8
                && self.map.beam_length(pos, route_aim, route_distance, e.r) >= route_distance
            {
                b.detour = false;
            }
            let step = stride / HZ as f32;
            let mut delta = [step * angle.cos(), step * angle.sin()];
            if hold || syserror || database_lock || pgadmin || e.art == "discharge" {
                let factor = if (database_lock || pgadmin) && step == 0. {
                    0.1
                } else if syserror || database_lock || pgadmin {
                    0.3
                } else if e.art == "discharge" {
                    0.45
                } else if step == 0. {
                    0.1
                } else {
                    0.3
                };
                for (offset, prior) in delta.iter_mut().zip(&mut b.velocity) {
                    *prior += (*offset - *prior) * factor;
                    *offset = *prior;
                }
            }
            let (mut nx, mut ny) = (e.x + delta[0], e.y + delta[1]);
            if element {
                if !self.map.free(nx, e.y, e.r) {
                    nx = e.x;
                }
                if !self.map.free(nx, ny, e.r) {
                    ny = e.y;
                }
            } else if !ghost && (b.detour || !self.map.free(nx, ny, e.r)) {
                b.detour = true;
                if let Some((_, [a, b])) = self.flow.route(pos).or_else(|| self.flow.rejoin(pos)) {
                    let a = (b - e.y).atan2(a - e.x);
                    let distance = if e.art == "discharge" {
                        delta[0].hypot(delta[1])
                    } else {
                        step
                    };
                    nx = e.x + distance * a.cos();
                    ny = e.y + distance * a.sin();
                }
            }
            if !ghost
                && let Some(wall) = walls.iter().find_map(|&i| {
                    let l = &self.field.lines[i];
                    if contact(l.start, l.end, [nx, ny], e.r + 12.).is_none() {
                        return None;
                    }
                    l.wall_owner(&self.field.units, [e.x, e.y])
                })
            {
                if now >= b.next_hit
                    && let Some(u) = self.field.units.iter_mut().find(|u| u.id == wall)
                {
                    u.hit(
                        damage * e.status.disorientation(now),
                        now,
                        e.id,
                        &mut self.journal,
                    );
                    b.next_hit = now + HZ;
                }
                continue;
            }
            if ghost || self.map.free(nx, ny, e.r) {
                e.x = nx.clamp(e.r, self.map.w - e.r);
                e.y = ny.clamp(e.r, self.map.h - e.r);
                if (imaginary || phantom) && (!imaginary_phased || self.map.free(e.x, e.y, e.r)) {
                    b.imaginary_ground = [e.x, e.y];
                }
            }
        }
        for ([x, y], radius, force) in singular_pulls {
            for p in self.players.values_mut().filter(|p| p.online && p.hp > 0.) {
                let [dx, dy] = [x - p.x, y - p.y];
                let d = dx.hypot(dy);
                if d > 1. && d < radius {
                    let value = force * (1. - d / radius) / d;
                    p.enemy_drift[0] += dx * value;
                    p.enemy_drift[1] += dy * value;
                }
            }
        }
        for (source, [x, y], radius, enemy_damage, player_damage) in singular_explosions {
            for e in self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0. && (e.x - x).hypot(e.y - y) < radius + e.r)
            {
                e.impact(now, source, enemy_damage, &mut self.journal);
            }
            for p in self
                .players
                .values_mut()
                .filter(|p| p.hp > 0. && (p.x - x).hypot(p.y - y) < radius + R)
            {
                let amount = p.hit(now, player_damage);
                self.journal
                    .record(now, "player_hit", source, p.id, [p.x, p.y], amount);
                if p.hp <= 0. {
                    self.journal
                        .record(now, "down", source, p.id, [p.x, p.y], 0.);
                }
            }
        }
        let support_grid =
            if dhcp_pulses.is_empty() && homework_pulses.is_empty() && module_pulses.is_empty() {
                PositionIndex::default()
            } else {
                PositionIndex::new(self.enemies.iter().map(|e| [e.x, e.y]))
            };
        for (source, [x, y], radius, duration, power, haste, resist) in dhcp_pulses {
            for i in support_grid.within([x, y], radius) {
                let e = &mut self.enemies[i];
                if e.id == source
                    || e.hp <= 0.
                    || e.boss
                    || now < e.signal.until
                    || (e.x - x).hypot(e.y - y) > radius
                {
                    continue;
                }
                let b = &mut e.motion.brain;
                b.network_buff = now + duration;
                b.network_power = power;
                b.network_haste = haste;
                b.network_resist = resist;
            }
            self.field.lines.push(specialists::Line {
                source: Some(source),
                wall_partner: None,
                start: [x, y],
                end: [x, y],
                width: radius,
                kind: "network_dhcp",
                until: now + HZ / 2,
            });
        }
        for (source, recipient, pos, duration, power, haste) in scheduled_buffs {
            if let Some(e) = self
                .enemies
                .iter_mut()
                .find(|e| e.id == recipient && e.hp > 0.)
            {
                let links = &mut e.motion.brain.homework;
                links.retain(|link| link.source != source);
                links.push(HomeworkBuff {
                    source,
                    until: now + duration,
                    power,
                    haste,
                    rate: 0.,
                });
                self.field.lines.push(specialists::Line {
                    source: Some(source),
                    wall_partner: None,
                    start: pos,
                    end: [e.x, e.y],
                    width: 3.,
                    kind: "scheduler_link",
                    until: now + HZ / 2,
                });
            }
        }
        // Remove previous recipients of each pulsing aura, including allies
        // now outside its radius. Index the old links once rather than scan
        // the whole army (and every aura per actor) again for each source.
        let mut old_recipients = BTreeMap::<u32, Vec<usize>>::new();
        if !homework_pulses.is_empty() {
            let sources: BTreeSet<u32> = homework_pulses.iter().map(|v| v.0).collect();
            for (i, e) in self.enemies.iter().enumerate() {
                for b in &e.motion.brain.homework {
                    if sources.contains(&b.source) {
                        old_recipients.entry(b.source).or_default().push(i);
                    }
                }
            }
        }
        for (source, [x, y], radius, duration, power, haste, rate) in homework_pulses {
            let mut shown = 0;
            if let Some(indices) = old_recipients.remove(&source) {
                for i in indices {
                    self.enemies[i]
                        .motion
                        .brain
                        .homework
                        .retain(|b| b.source != source);
                }
            }
            for i in support_grid.ordered([x, y], radius) {
                let recipient = &mut self.enemies[i];
                let links = &mut recipient.motion.brain.homework;
                if recipient.id != source
                    && recipient.hp > 0.
                    && !recipient.boss
                    && now >= recipient.signal.until
                    && (recipient.x - x).hypot(recipient.y - y) <= radius
                {
                    // Handles a duplicate source pulse in one tick identically.
                    links.retain(|link| link.source != source);
                    links.push(HomeworkBuff {
                        source,
                        until: now + duration,
                        power,
                        haste,
                        rate,
                    });
                    // Bound the transient display cost, not the number of buffs.
                    if shown < 8 {
                        self.field.lines.push(specialists::Line {
                            source: Some(source),
                            wall_partner: None,
                            start: [x, y],
                            end: [recipient.x, recipient.y],
                            width: 3.,
                            kind: if rate > 0. {
                                "dsp_amplifier_link"
                            } else {
                                "homework_link"
                            },
                            until: now + HZ / 4,
                        });
                        shown += 1;
                    }
                }
            }
            if shown > 0 {
                self.field.lines.push(specialists::Line {
                    source: Some(source),
                    wall_partner: None,
                    start: [x, y],
                    end: [x, y],
                    width: radius,
                    kind: if rate > 0. {
                        "dsp_amplifier"
                    } else {
                        "homework_pulse"
                    },
                    until: now + HZ / 2,
                });
            }
        }
        let module = &profiles()["dspmodule"];
        let radius = module.n("rad", 240.);
        for (source, [x, y]) in module_pulses {
            for i in support_grid.within([x, y], radius) {
                let e = &mut self.enemies[i];
                if e.id == source || e.hp <= 0. || (e.x - x).hypot(e.y - y) > radius {
                    continue;
                }
                let (cap, rate) = if e.boss {
                    (module.n("boss_cap", 300.), module.n("boss_rate", 26.))
                } else {
                    (module.n("cap", 60.), module.n("rate", 16.))
                };
                if e.protection.shield < cap {
                    e.protection.shield = (e.protection.shield + rate / HZ as f32).min(cap);
                }
            }
        }
        for (source, host) in feeds {
            let config = &profiles()["parasite"];
            let Some(i) = self.enemies.iter().position(|e| e.id == host && e.hp > 0.) else {
                continue;
            };
            let drain = config
                .n("drain", 4.)
                .max(self.enemies[i].max_hp * config.n("drain_share", 0.015));
            self.enemies[i].impact(now, source, drain, &mut self.journal);
            let links = &mut self.enemies[i].motion.brain.parasite_weak;
            links.retain(|v| v.0 != source);
            links.push((
                source,
                now + ticks(config.n("weaken_dur", 3.)),
                config.n("weaken", 0.25),
            ));
            if let Some(e) = self
                .enemies
                .iter_mut()
                .find(|e| e.id == source && e.hp > 0.)
            {
                e.hp = (e.hp + drain * 0.6).min(e.max_hp);
            }
        }
        for (source, a, b, damage) in observer_pulses {
            for p in self.players.values_mut().filter(|p| p.online && p.hp > 0.) {
                if contact(a, b, [p.x, p.y], R + 13.).is_some() {
                    let lost = p.hit(now, damage);
                    self.journal
                        .record(now, "player_hit", source, p.id, [p.x, p.y], lost);
                    if p.hp <= 0. {
                        self.journal
                            .record(now, "down", source, p.id, [p.x, p.y], 0.);
                    }
                }
            }
            for u in self.field.units.iter_mut().filter(|u| u.hp > 0.) {
                if contact(a, b, [u.x, u.y], 16. + 13.).is_some() {
                    u.hit(damage, now, source, &mut self.journal);
                }
            }
        }
        for (source, [x, y], damage) in observer_zones {
            self.warn_from(source, x, y, 105., HZ);
            let area = self.threats.last_mut().unwrap();
            area.damage = damage;
            area.hits_objectives = false;
            area.fade = area.active + 1;
        }
        for (id, x, y, r, delay, damage) in zones {
            self.warn_from(id, x, y, r, delay);
            self.threats.last_mut().unwrap().damage = damage;
        }
        for (id, [x, y], r, delay, damage, multiplier) in elephant_stomps {
            self.warn_from(id, x, y, r, delay);
            let area = self.threats.last_mut().unwrap();
            area.damage = damage;
            area.objective_multiplier = multiplier;
            area.fade = area.active + 1;
        }
        for (id, [x, y], r, delay, damage) in ancient_zones {
            self.warn_from(id, x, y, r, delay);
            let area = self.threats.last_mut().unwrap();
            area.damage = damage;
            area.hits_objectives = false;
            area.fade = area.active + 1;
        }
        for (id, [x, y], r, delay, damage, duration) in lock_zones {
            self.warn_from(id, x, y, r, delay);
            let area = self.threats.last_mut().unwrap();
            area.damage = damage;
            area.player_root = duration;
            area.fade = area.active + 1;
            area.hits_objectives = false;
        }
        for (id, [x, y], r, delay, damage, duration) in suppression_zones {
            self.warn_from(id, x, y, r, delay);
            let area = self.threats.last_mut().unwrap();
            area.damage = damage;
            area.player_suppress = duration;
            area.hits_objectives = false;
        }
        for (id, x, y, r, delay, damage) in following_zones {
            self.warn_from(id, x, y, r, delay);
            let zone = self.threats.last_mut().unwrap();
            zone.follow_source = true;
            zone.damage = damage;
            // Keep the afterglow without allowing a late entry to take the strike.
            zone.fade = zone.active + 1;
        }
        for (id, [x, y], r, delay, damage) in stomps {
            self.warn_from(id, x, y, r, delay);
            let area = self.threats.last_mut().unwrap();
            area.damage = damage;
            area.player_slow = ticks(1.2);
            // The original enemy zone targets players and units; only
            // expressly siege-tagged zones may also strike a developer.
            area.hits_objectives = false;
            area.fade = area.active + 1;
        }
        self.children(calls);
        self.children_scaled(divisions);
        if !link_casts.is_empty() {
            let mut positions = PositionIndex::new(self.enemies.iter().map(|e| [e.x, e.y]));
            let mut active: BTreeSet<_> = self
                .field
                .enemy_links
                .iter()
                .filter(|l| l.until > now)
                .map(|l| (l.source.min(l.target), l.source.max(l.target)))
                .collect();
            for (source, damage) in link_casts {
                self.start_enemy_links(source, damage, &mut positions, &mut active);
            }
        }
        if !self.field.enemy_links.is_empty() {
            self.advance_enemy_links();
        }
    }
}
pub(super) fn can_mutate_attack(key: &str) -> bool {
    profiles().get(key).is_some_and(|t| t.dmg > 0.)
}
pub(super) fn has_regeneration(key: &str) -> bool {
    profiles().get(key).is_some_and(|t| t.n("regen", 0.) > 0.)
}
pub(super) fn armor(key: &str) -> Option<f32> {
    profiles()
        .get(key)
        .filter(|p| p.armor > 0.)
        .map(|p| p.armor)
}

#[cfg(test)]
mod late_death_tests {
    use super::*;
    #[test]
    fn a_teacher_killed_by_a_real_singularity_detonation_cannot_cast_or_land_an_armed_zone() {
        let mut g = crate::game::tests::room("campus", Mode::Campaign, 1);
        g.wave = 4;
        g.tick = 10;
        g.enemies.clear();
        g.run.pending.clear();
        g.threats.clear();
        g.bullets.clear();
        g.map.rects.clear();
        let at = [1800., 2050.];
        let player_at = [2350., 2050.];
        let p = g.players.get_mut(&1).unwrap();
        p.spawn(player_at);
        p.max_hp = 1000;
        p.hp = 1000.;
        let singular = campaign::roster()
            .iter()
            .position(|e| e.key == "singularity")
            .unwrap();
        g.spawn_profile(singular, at);
        let source = g.enemies[0].id;
        g.enemies[0].hp = 1000.;
        g.enemies[0].max_hp = 1000.;
        // Arrange the already armed, real detonation to land during act_mobs.
        g.enemies[0].motion.brain.singular_boom = g.tick + 1;
        g.spawn_profile(0, [at[0] + 50., at[1]]);
        let teacher = g.enemies[1].id;
        let weight = g.enemies[1].weight;
        g.enemies[1].hp = 1.;
        g.enemies[1].motion.armor = Some(0.);
        g.enemies[1].protection = Default::default();
        g.warn_from(teacher, player_at[0], player_at[1], 85., 1);
        let armed = g.threats.last().unwrap().id;
        let hp = g.players[&1].hp;
        let wallet = g.players[&1].wallet;
        let killed = g.run.killed;
        g.step();
        assert!(g.enemies.iter().any(|e| e.id == teacher && e.hp <= 0.));
        assert!(g.journal.events.iter().any(|e| e.kind == "enemy_defeated"
            && e.actor == source
            && e.target == teacher
            && e.tick == g.tick));
        assert!(!g.journal.events.iter().any(|e| e.actor == teacher
            && matches!(
                e.kind,
                "teacher_volley" | "teacher_zone" | "formation" | "teacher_phase"
            )
            && e.tick == g.tick));
        assert!(g.bullets.iter().all(|b| b.owner != teacher));
        assert!(g.threats.iter().all(|t| t.source != teacher));
        assert_eq!(
            g.journal
                .events
                .iter()
                .filter(|e| e.kind == "cancel" && e.actor == armed)
                .count(),
            1
        );
        assert_eq!(g.players[&1].hp, hp);
        g.step();
        assert!(g.enemies.iter().all(|e| e.id != teacher));
        assert_eq!(g.run.killed, killed + weight);
        assert_eq!(
            g.players[&1].wallet, wallet,
            "enemy friendly-fire kill is not player income"
        );
        assert_eq!(
            g.journal
                .events
                .iter()
                .filter(|e| e.kind == "teacher_defeat" && e.actor == teacher)
                .count(),
            1
        );
    }
}
