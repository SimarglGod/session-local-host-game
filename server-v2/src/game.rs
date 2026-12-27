//! Small, server-owned training room. All timers are expressed in simulation ticks.
use crate::{CLASSES, PROTOCOL, catalog::Catalog};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod abilities;
mod arsenal;
mod barrier;
use barrier::{Barriers, Source};
mod campaign;
mod combat;
mod context;
mod debrief;
mod exam;
mod gauges;
mod infection;
pub mod lab;
pub const BUILD: &str = "2.1.3 • Бета 5";
mod nav;
mod network;
mod objective_risk;
mod optics;
mod patcher;
mod profiles;
mod progression;
mod pusher;
mod spam;
mod specialists;
mod squad;
mod stats;
pub mod stream;
mod talents;
#[cfg(test)]
mod tests;
mod waves;
use combat::Protection;
use nav::{Flow, Spatial};
use rand::{SeedableRng, rngs::StdRng};
use waves::{Mode, Objective};

fn maps() -> BTreeMap<String, Map> {
    serde_json::from_str(include_str!("../data/maps.json")).unwrap()
}

pub const HZ: u32 = 64;
pub const LIMIT: u32 = 30 * HZ;
const R: f32 = 16.;
const DEV_MAX: f32 = 500.;
const CARD: &str = "common.shop.005";
const HP: [u32; 8] = [100, 100, 140, 90, 110, 140, 96, 118];
const SPEED: [f32; 8] = [240., 245., 252., 272., 210., 218., 232., 238.];
const REGEN: [f32; 8] = [0.5, 0.6, 1.2, 0.9, 0.5, 1.2, 0.6, 1.];
const ARMOR: [f32; 8] = [10., 8., 14., 6., 14., 20., 8., 8.];
pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize, Serialize)]
pub struct Map {
    w: f32,
    h: f32,
    cell: f32,
    rects: Vec<[f32; 4]>,
    esp: Vec<[f32; 2]>,
    spawns: Vec<[f32; 2]>,
    devs: Vec<(String, f32, f32)>,
    title: String,
}

impl Map {
    fn free(&self, x: f32, y: f32, r: f32) -> bool {
        x >= r
            && y >= r
            && x <= self.w - r
            && y <= self.h - r
            && self.rects.iter().all(|[a, b, w, h]| {
                let dx = x - x.clamp(a * self.cell, (a + w) * self.cell);
                let dy = y - y.clamp(b * self.cell, (b + h) * self.cell);
                dx * dx + dy * dy >= r * r
            })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Talk {
        body: String,
        #[serde(default)]
        help: bool,
    },
    Ping {
        point: [f32; 2],
    },
    Select {
        class: String,
    },
    Release,
    Ready {
        value: bool,
    },
    Start,
    Configure {
        map: String,
        mode: Mode,
    },
    Pause {
        value: bool,
    },
    Difficulty {
        value: u8,
    },
    Buy {
        wave: u32,
        tx: u32,
        price: u32,
        focus: String,
    },
    Transfer {
        wave: u32,
        tx: u32,
        to: u32,
        amount: u32,
    },
    Choose {
        offer: u32,
        talent: String,
    },
    Vote {
        wave: u32,
        project: u8,
    },
    Continue {
        wave: u32,
    },
    Grant {
        player: u32,
        talent: String,
    },
    Scenario {
        case: lab::Scenario,
    },
    Level {
        player: u32,
        talent: String,
        level: u32,
        #[serde(default)]
        prepare: bool,
    },
    Report,
    Sandbox {
        action: String,
    },
    Restart {
        confirm: bool,
    },
    Lobby {
        confirm: bool,
    },
    Input {
        seq: u32,
        dx: f32,
        dy: f32,
        angle: f32,
        #[serde(default)]
        cursor: f32,
        #[serde(default)]
        action: Option<specialists::Action>,
        fire: bool,
        reload: bool,
        #[serde(default)]
        interact: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        secondary: bool,
    },
}

struct Loadout {
    wave: [u32; 128],
    boss: [u32; 16],
}
impl Default for Loadout {
    fn default() -> Self {
        Self {
            wave: [0; 128],
            boss: [0; 16],
        }
    }
}
#[derive(Default, Serialize)]
pub struct Player {
    pub id: u32,
    pub online: bool,
    pub class: Option<usize>,
    pub ready: bool,
    pub x: f32,
    pub y: f32,
    pub hp: f32,
    max_hp: u32,
    pub protection: Protection,
    #[serde(skip_serializing_if = "Barriers::empty")]
    barriers: Barriers,
    #[serde(skip)]
    pool_absorbed: f32,
    downed_until: u32,
    dead: bool,
    rescue: u32,
    #[serde(skip_serializing_if = "no_rescue_progress")]
    rescue_progress: f32,
    helper: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent_rescue: Option<combat::AgentRescue>,
    #[serde(skip)]
    interact: bool,
    #[serde(skip)]
    shift: bool,
    #[serde(skip)]
    secondary: bool,
    shift_until: u32,
    secondary_until: u32,
    #[serde(skip)]
    charges: Vec<u32>,
    missiles: usize,
    aura: f32,
    primary_until: u32,
    boost_until: u32,
    #[serde(skip)]
    dash: [f32; 2],
    dash_ticks: u32,
    #[serde(skip)]
    overload_until: u32,
    angle: f32,
    wallet: u32,
    offer: Option<progression::Offer>,
    confirmed: bool,
    vote: Option<u8>,
    last_tx: u32,
    #[serde(skip)]
    loadout: Loadout,
    spam: spam::State,
    computer: network::Computer,
    #[serde(skip)]
    physics: pusher::Physics,
    #[serde(skip)]
    optics: optics::Optics,
    #[serde(skip)]
    aura_state: context::State,
    stats: stats::Stats,
    levels: BTreeMap<String, u32>,
    kit: specialists::Kit,
    gauges: gauges::Gauges,
    #[serde(skip)]
    control: specialists::Control,
    #[serde(skip)]
    clinic: patcher::Clinic,
    #[serde(skip)]
    army: squad::Army,
    #[serde(skip)]
    deploy: squad::Deployment,
    ammo: u32,
    reload: u32,
    ack: u32,
    #[serde(skip)]
    dir: [f32; 2],
    #[serde(skip)]
    walk_velocity: [f32; 2],
    #[serde(skip)]
    enemy_drift: [f32; 2],
    #[serde(skip)]
    fire: bool,
    #[serde(skip)]
    shot: u32,
    #[serde(skip)]
    last_input: u32,
}
fn no_rescue_progress(value: &f32) -> bool {
    *value == 0.
}
impl Player {
    fn spawn(&mut self, point: [f32; 2]) {
        *self = Self {
            id: self.id,
            online: self.online,
            class: self.class,
            x: point[0],
            y: point[1],
            missiles: if self.class == Some(1) { 3 } else { 0 },
            max_hp: self.class.map_or(0, |i| HP[i]),
            ammo: match self.class {
                Some(0) => 40,
                Some(7) => 30,
                _ => 0,
            },
            ..Default::default()
        };
        self.hp = self.max_hp as f32;
        self.refresh_build();
    }
    fn stop_input(&mut self) {
        self.spam.held = false;
        self.spam.manual = false;
        self.control.clear();
        self.dir = [0.; 2];
        self.fire = false;
        self.shift = false;
        self.interact = false;
        self.secondary = false;
        self.clinic.alt_held = false;
    }
    fn hit(&mut self, now: u32, amount: f32) -> f32 {
        if self.hp <= 0. || now < self.protection.immune_until {
            return 0.;
        }
        let armor = self.armor();
        let amount = if self.class == Some(2) {
            amount
                * if self.boost_until > now && self.skill(79) > 0 {
                    0.5
                } else {
                    1.
                }
                * if self.overload_until > now && self.skill(71) > 0 {
                    0.5
                } else {
                    1.
                }
        } else {
            amount
        };
        let amount = amount
            * if now < self.stats.vulnerable_until {
                1. + self.stats.vulnerability
            } else {
                1.
            };
        let amount = amount
            * (1. + 0.5 * self.w(21))
            * (1. - 0.30 * self.l(9))
            * (1. - 0.10 * self.project(4));
        let amount = if self.class == Some(7) && self.kit.active > now {
            amount * (1. - 0.1 * self.skill(81) as f32).max(0.)
        } else {
            amount
        };
        let amount = if self.army.guard.is_some() {
            self.army.redirect += amount * 0.25;
            amount * 0.75
        } else {
            amount
        };
        let amount = if self.deploy.cover {
            amount * 0.5
        } else {
            amount
        };
        let absorbed = if now >= self.protection.immune_until && self.hp > 0. {
            self.deploy
                .pool
                .as_ref()
                .map_or(0., |pool| pool.absorb(amount))
        } else {
            0.
        };
        self.pool_absorbed += absorbed;
        let amount = amount - absorbed;
        let barrier = self.protection.shield;
        let lost = self.protection.damage(&mut self.hp, now, amount, armor);
        let blocked = barrier - self.protection.shield;
        self.barriers.spend(&mut self.protection.shield, blocked);
        if barrier > 0. && self.protection.shield <= 0. && self.deploy.accel {
            self.stats.adrenaline = now + 2 * HZ;
        }
        if barrier > 0. && self.protection.shield <= 0. {
            self.shield_broken(now);
        }
        if self.hp == 0. && self.class == Some(7) && self.legend(5) > 0 {
            self.rewind(now);
        }
        if lost > 0. {
            if self.class == Some(2) && self.legend(9) > 0 {
                if self.aura_state.armor.len() >= 10 {
                    self.aura_state.armor.pop_front();
                }
                self.aura_state.armor.push_back(now + 5 * HZ);
            }
            if self.class == Some(1) {
                self.computer.hit = now;
            }
            if self.w(7) > 0. {
                self.stats.adrenaline = now + 2 * HZ;
            }
            let limit = self.w(5) as usize * 5;
            if limit > 0 {
                if self.stats.armor_buffs.len() >= limit {
                    self.stats.armor_buffs.pop_front();
                }
                self.stats.armor_buffs.push_back(now + 4 * HZ);
            }
            if self.hp == 0. && self.l(1) > 0. && !self.stats.last_chance {
                self.stats.last_chance = true;
                self.hp = self.max_hp as f32 * 0.3;
                self.protection.immune_until = now + 2 * HZ;
            }
        }
        if lost > 0. && self.hp == 0. && self.aura_state.covered && !self.aura_state.rescued {
            self.aura_state.rescued = true;
            self.hp = self.max_hp as f32 * 0.3;
            self.protection.immune_until = now + 2 * HZ;
        }
        if lost > 0. && self.hp == 0. {
            self.downed_until = now + HZ * 30;
            self.rescue = 0;
            self.rescue_progress = 0.;
            self.helper = None;
            self.stop_input();
            self.dash_ticks = 0;
            self.enemy_drift = [0.; 2];
            self.control.history.clear();
            self.kit.anchor = None;
            self.kit.progress = 0;
            self.control.channel = 0;
            self.kit.power = 0.;
            self.kit.active = 0;
        }
        lost
    }
}

#[derive(Serialize)]
struct Enemy {
    id: u32,
    protection: Protection,
    boss: bool,
    elite: bool,
    #[serde(skip)]
    signal: network::Signal,
    #[serde(skip)]
    status: spam::Status,
    #[serde(skip)]
    motion: campaign::Motion,
    #[serde(skip)]
    condition: patcher::Condition,
    #[serde(skip)]
    role: &'static str,
    #[serde(skip)]
    speed: f32,
    #[serde(skip)]
    weight: u32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    spectral: bool,
    art: &'static str,
    x: f32,
    y: f32,
    r: f32,
    hp: f32,
    max_hp: f32,
}
#[derive(Serialize)]
struct EnemyView<'a> {
    #[serde(flatten)]
    enemy: &'a Enemy,
    spawn_tick: u32,
    spawn_pos: [f32; 2],
}
impl<'a> From<&'a Enemy> for EnemyView<'a> {
    fn from(enemy: &'a Enemy) -> Self {
        Self {
            enemy,
            spawn_tick: enemy.motion.born_tick,
            spawn_pos: enemy.motion.born_pos,
        }
    }
}
#[derive(Serialize)]
struct BossView {
    id: u32,
    kind: &'static str,
    hp: f32,
    max_hp: f32,
    shield: f32,
    phase: u8,
    phases: u8,
    phase_tick: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    casts: Vec<campaign::TeacherCastCue>,
    x: f32,
    y: f32,
}
impl Game {
    fn boss_views(&self) -> Vec<BossView> {
        self.enemies
            .iter()
            .filter(|e| e.boss && e.hp > 0.)
            .map(|e| BossView {
                id: e.id,
                kind: e.art,
                hp: e.hp,
                max_hp: e.max_hp,
                shield: e.protection.total_shield(),
                phase: if self.beta4_combat() {
                    e.motion.teacher_phase.max(1)
                } else {
                    0
                },
                phases: if self.beta4_combat() { 4 } else { 0 },
                phase_tick: if self.beta4_combat() {
                    e.motion.teacher_phase_tick
                } else {
                    0
                },
                casts: if self.beta4_combat() && self.phase == "practice" {
                    e.motion.teacher_cast_cues(e.art, self.tick)
                } else {
                    Vec::new()
                },
                x: e.x,
                y: e.y,
            })
            .collect()
    }
}
#[derive(Serialize)]
struct Bullet {
    #[serde(skip)]
    flight: spam::Flight,
    #[serde(skip)]
    ignore: Option<u32>,
    id: u32,
    owner: u32,
    kind: &'static str,
    expires: u32,
    r: f32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}
#[derive(Serialize)]
struct Threat {
    #[serde(skip)]
    damage: f32,
    #[serde(skip)]
    follow_source: bool,
    #[serde(skip)]
    player_slow: u32,
    #[serde(skip)]
    player_suppress: u32,
    #[serde(skip)]
    player_root: u32,
    #[serde(skip)]
    hits_objectives: bool,
    #[serde(skip)]
    objective_multiplier: f32,
    source: u32,
    id: u32,
    x: f32,
    y: f32,
    r: f32,
    active: u32,
    fade: u32,
    end: u32,
    #[serde(skip)]
    hit: Vec<u32>,
}

#[derive(Serialize)]
struct Event {
    id: u64,
    tick: u32,
    kind: &'static str,
    actor: u32,
    target: u32,
    x: f32,
    y: f32,
    amount: f32,
}

#[derive(Default)]
struct ObjectiveJournal {
    actors: BTreeMap<u32, &'static str>,
    rows: Vec<Value>,
}

struct HealCredit {
    owner: u32,
    executor: u32,
    recipient: u32,
    recipient_kind: &'static str,
    source: &'static str,
    amount: f32,
}
struct ShieldCredit {
    source: Source,
    recipient_owner: u32,
    recipient: u32,
    recipient_kind: &'static str,
    amount: f32,
}

#[derive(Default)]
struct Journal {
    trace: Option<std::collections::VecDeque<Value>>,
    offline_objectives: Option<ObjectiveJournal>,
    objective_sources: BTreeMap<u32, &'static str>,
    objective_losses: BTreeMap<u32, debrief::GoalLoss>,
    offline_buildings: Option<std::collections::BTreeSet<u32>>,
    healing: Vec<HealCredit>,
    absorption: Vec<ShieldCredit>,
    dropped: u64,
    inputs: Vec<Value>,
    incomplete: bool,
    crit_rng: Option<StdRng>,
    power: BTreeMap<u32, stats::Offense>,
    early: bool,
    seq: u64,
    events: std::collections::VecDeque<Event>,
}
impl Journal {
    fn credit_heal(
        &mut self,
        owner: u32,
        executor: u32,
        recipient: u32,
        recipient_kind: &'static str,
        source: &'static str,
        amount: f32,
    ) {
        if amount > 0. {
            self.healing.push(HealCredit {
                owner,
                executor,
                recipient,
                recipient_kind,
                source,
                amount,
            });
        }
    }

    fn credit_shield(
        &mut self,
        source: Source,
        recipient_owner: u32,
        recipient: u32,
        recipient_kind: &'static str,
        amount: f32,
    ) {
        if amount > 0. {
            self.absorption.push(ShieldCredit {
                source,
                recipient_owner,
                recipient,
                recipient_kind,
                amount,
            });
        }
    }

    fn record(
        &mut self,
        tick: u32,
        kind: &'static str,
        actor: u32,
        target: u32,
        point: [f32; 2],
        amount: f32,
    ) {
        if self.trace.is_some() {
            self.detail(json!({"tick":tick,"kind":kind,"actor":actor,"target":target,"point":point,"amount":amount}));
        }
        self.seq += 1;
        self.events.push_back(Event {
            id: self.seq,
            tick,
            kind,
            actor,
            target,
            x: point[0],
            y: point[1],
            amount,
        });
    }
}

#[derive(Serialize, Clone, Copy)]
pub struct Diagnostics {
    pub tick_p95_us: u64,
    pub tick_p99_us: u64,
    pub tick_interval_p95_us: u64,
    pub tick_interval_max_us: u64,
    pub tick_late_p95_us: u64,
    pub tick_late_max_us: u64,
    pub over_budget: u32,
    pub queue_peak: usize,
    pub snapshots: u32,
    pub extra_snapshots: u32,
}
/// One expiring map mark per slot. It is communication, not a target
/// lock or a combat action. The game clock controls lifetime and cooldown.
#[derive(Serialize, Clone, Copy)]
struct TacticalPing {
    actor: u32,
    point: [f32; 2],
    tick: u32,
    until: u32,
}

pub struct Game {
    #[cfg(test)]
    stage_times: [u64; 8],
    #[cfg(test)]
    bench_pusher: Option<[u64; 6]>,
    messages: Vec<Value>,
    message_id: u64,
    pings: BTreeMap<u32, TacticalPing>,
    ping_revision: u64,
    scenario: Option<lab::Scenario>,
    pub diagnostics: Option<Diagnostics>,
    pub map: Map,
    pub catalog: Catalog,
    pub session: u32,
    pub tick: u32,
    pub phase: &'static str,
    pub players: BTreeMap<u32, Player>,
    pub host: u32,
    next: u32,
    enemies: Vec<Enemy>,
    bullets: Vec<Bullet>,
    threats: Vec<Threat>,
    pub map_id: String,
    pub mode: Mode,
    pub wave: u32,
    pub run: progression::Run,
    pub paused: bool,
    wave_start: u32,
    objectives: Vec<Objective>,
    flow: Flow,
    teacher_flows: BTreeMap<u32, Flow>,
    spatial: Spatial,
    offline_seed: u64,
    offline_calibration: bool,
    offline_beta_rules: bool,
    offline_opening_spawn_period: u32,
    offline_opening_party_count: bool,
    offline_party_count_all: bool,
    offline_twin_solo_lane: u8,
    rng: StdRng,
    discharge_rng: StdRng,
    journal: Journal,
    sweeps: Vec<abilities::Sweep>,
    field: specialists::Field,
}

impl Default for Game {
    fn default() -> Self {
        let map = maps().remove("campus").unwrap();
        let flow = Flow::new(&map, 21., &[[1840., 2200.]]);
        Self {
            map,
            #[cfg(test)]
            stage_times: [0; 8],
            #[cfg(test)]
            bench_pusher: None,
            scenario: None,
            messages: vec![],
            message_id: 0,
            pings: BTreeMap::new(),
            ping_revision: 0,
            map_id: "campus".into(),
            flow,
            teacher_flows: BTreeMap::new(),
            mode: Mode::Practice,
            wave: 0,
            run: Default::default(),
            paused: false,
            wave_start: 0,
            objectives: vec![],
            spatial: Spatial::default(),
            offline_seed: 211,
            offline_calibration: false,
            offline_beta_rules: false,
            offline_opening_spawn_period: HZ,
            offline_opening_party_count: false,
            offline_party_count_all: false,
            offline_twin_solo_lane: 0,
            rng: StdRng::seed_from_u64(211),
            discharge_rng: StdRng::seed_from_u64(211),
            catalog: Catalog::load(),
            session: 1,
            tick: 0,
            phase: "lobby",
            players: BTreeMap::new(),
            host: 0,
            next: 0,
            enemies: vec![],
            bullets: vec![],
            threats: vec![],

            journal: Journal::default(),
            diagnostics: None,
            sweeps: vec![],
            field: Default::default(),
        }
    }
}

impl Game {
    pub fn join(&mut self, id: u32) -> Result<()> {
        if self.phase != "lobby" {
            return Err("in_progress");
        }
        if self.players.len() >= 8 {
            return Err("full");
        }
        if self.players.contains_key(&id) {
            return Err("duplicate");
        }
        if self.players.is_empty() {
            self.host = id;
        }
        self.players.insert(
            id,
            Player {
                id,
                online: true,
                ..Default::default()
            },
        );
        Ok(())
    }
    pub fn disconnect(&mut self, id: u32) {
        if self.journal.trace.is_some() {
            self.journal.incomplete = true;
        }
        if let Some(p) = self.players.get_mut(&id) {
            p.online = false;
            p.stop_input();
            p.ready = false;
        }
    }
    pub fn command(&mut self, id: u32, session: u32, cmd: Command) -> Result<()> {
        let recording = self.journal.trace.is_some()
            && matches!(
                cmd,
                Command::Input { .. }
                    | Command::Sandbox { .. }
                    | Command::Pause { .. }
                    | Command::Grant { .. }
                    | Command::Level { .. }
            );
        let row = recording.then(|| json!({"tick":self.tick,"player":id,"command":cmd}));
        self.apply_command(id, session, cmd)?;
        if let Some(data) = row
            && self.journal.trace.is_some()
        {
            if self.journal.inputs.len() < 32768 {
                self.journal.inputs.push(data);
            } else {
                self.journal.incomplete = true;
            }
        }
        Ok(())
    }
    fn apply_command(&mut self, id: u32, session: u32, cmd: Command) -> Result<()> {
        if session != self.session {
            return Err("stale_session");
        }
        if !self.players.get(&id).is_some_and(|p| p.online) {
            return Err("offline");
        }
        match cmd {
            Command::Talk { body, help } => {
                let text = body.trim();
                if text.chars().count() > 140
                    || text.chars().any(char::is_control)
                    || (!help && text.is_empty())
                {
                    return Err("invalid_text");
                }
                if help && !self.simulation_active() {
                    return Err("in_progress");
                }
                let p = &self.players[&id];
                self.message_id += 1;
                if self.messages.len() >= 8 {
                    self.messages.remove(0);
                }
                self.messages.push(json!({"seq":self.message_id,"actor":id,"body":text,"tick":self.tick,"point":help.then_some([p.x.round(),p.y.round()])}));
            }
            Command::Ping { point } => {
                if !self.simulation_active() {
                    return Err("ping_unavailable");
                }
                let [x, y] = point;
                if !x.is_finite()
                    || !y.is_finite()
                    || x < 0.
                    || y < 0.
                    || x > self.map.w
                    || y > self.map.h
                {
                    return Err("invalid_ping");
                }
                if self
                    .pings
                    .get(&id)
                    .is_some_and(|p| self.tick.saturating_sub(p.tick) < HZ)
                {
                    return Err("ping_cooldown");
                }
                self.pings.insert(
                    id,
                    TacticalPing {
                        actor: id,
                        point: [x.round().min(self.map.w), y.round().min(self.map.h)],
                        tick: self.tick,
                        until: self.tick.saturating_add(6 * HZ),
                    },
                );
                self.ping_revision = self.ping_revision.wrapping_add(1);
            }
            Command::Start | Command::Restart { .. } | Command::Lobby { .. } => {
                if id != self.host {
                    return Err("host_only");
                }
                match cmd {
                    Command::Start
                        if self.phase == "lobby"
                            && self
                                .players
                                .values()
                                .all(|p| p.online && p.class.is_some() && p.ready) =>
                    {
                        self.reset(true)
                    }
                    Command::Restart { confirm: true } if self.phase != "lobby" => self.reset(true),
                    Command::Lobby { confirm: true } => self.reset(false),
                    _ => return Err("not_ready"),
                }
            }
            Command::Configure { map, mode } => {
                if id != self.host {
                    return Err("host_only");
                }
                if self.phase != "lobby" {
                    return Err("in_progress");
                }
                self.map = maps().remove(&map).ok_or("unknown_map")?;
                self.map_id = map;
                self.mode = mode;
                for p in self.players.values_mut() {
                    p.ready = false;
                }
                self.objectives.clear();
            }
            Command::Pause { value } => {
                if self.players.len() != 1 || self.phase != "practice" {
                    return Err("solo_only");
                }
                self.paused = value;
                self.players.get_mut(&id).unwrap().stop_input();
            }
            Command::Difficulty { value } => {
                if id != self.host {
                    return Err("host_only");
                }
                if self.phase != "lobby" || value > 3 {
                    return Err("invalid_difficulty");
                }
                self.run.difficulty = value;
                for p in self.players.values_mut() {
                    p.ready = false;
                }
            }
            Command::Buy {
                wave,
                tx,
                price,
                focus,
            } => return self.buy(id, wave, tx, price, &focus),
            Command::Transfer {
                wave,
                tx,
                to,
                amount,
            } => return self.transfer(id, wave, tx, to, amount),
            Command::Choose { offer, talent } => return self.choose(id, offer, talent),
            Command::Vote { wave, project } => return self.vote(id, wave, project),
            Command::Continue { wave } => return self.proceed(id, wave),
            Command::Grant { player, talent } => return self.grant(id, player, talent),
            Command::Scenario { case } => return self.experiment(id, case),
            Command::Level {
                player,
                talent,
                level,
                prepare,
            } => return self.lab_level(id, player, &talent, level, prepare),
            Command::Report => return self.check_lab(id),
            Command::Sandbox { action } => {
                if id != self.host {
                    return Err("host_only");
                }
                if self.mode != Mode::Sandbox || self.phase != "practice" {
                    return Err("not_sandbox");
                }
                return self.sandbox(id, &action);
            }
            Command::Input {
                seq,
                dx,
                dy,
                angle,
                cursor,
                action,
                fire,
                reload,
                interact,
                shift,
                secondary,
            } => {
                if self.paused {
                    return Err("paused");
                }
                let active = self.simulation_active();
                let p = self.players.get_mut(&id).unwrap();
                if !active
                    || seq <= p.ack
                    || !angle.is_finite()
                    || !(0.0..=10000.).contains(&cursor)
                    || !(dx.abs() <= 1. && dy.abs() <= 1. && angle.abs() <= std::f32::consts::TAU)
                {
                    return Err("invalid_input");
                }
                let norm = dx.hypot(dy).max(1.);
                p.dir = [dx / norm, dy / norm];
                p.ack = seq;
                p.control.aim = angle;
                if p.class != Some(4) {
                    p.angle = angle;
                }
                p.control.cursor = cursor;
                if p.hp == 0.
                    && p.class == Some(3)
                    && p.legend(14) > 0
                    && action == Some(specialists::Action::Remove)
                {
                    p.control.action = action;
                }
                if p.hp > 0. {
                    p.control.press |= fire && !p.fire;
                    if let Some(key) = action {
                        p.control.action = Some(key);
                    }
                }
                p.fire = fire && p.hp > 0.;
                p.interact = interact && p.hp > 0.;
                p.shift |= shift && p.hp > 0.;
                if p.class == Some(7) {
                    // For Patcher this existing wire flag is a held trigger.
                    p.secondary |= secondary && !p.clinic.alt_held && p.hp > 0.;
                    p.clinic.alt_held = secondary && p.hp > 0.;
                } else {
                    p.secondary |= secondary && p.hp > 0.;
                }
                p.last_input = self.tick;
                if reload
                    && !p.spam.held
                    && p.hp > 0.
                    && matches!(p.class, Some(0 | 7))
                    && p.ammo < p.magazine()
                    && p.reload == 0
                {
                    if p.class == Some(0) {
                        p.spam.manual = true;
                    } else {
                        p.start_patcher_reload(self.tick);
                    }
                }
                p.spam.held = reload;
            }
            _ if self.phase != "lobby" => return Err("in_progress"),
            Command::Select { class } => {
                let index = CLASSES
                    .iter()
                    .position(|v| *v == class)
                    .ok_or("unknown_class")?;
                if self
                    .players
                    .values()
                    .any(|p| p.id != id && p.class == Some(index))
                {
                    return Err("occupied");
                }
                let p = self.players.get_mut(&id).unwrap();
                p.class = Some(index);
                p.ready = false;
            }
            Command::Release => {
                let p = self.players.get_mut(&id).unwrap();
                p.class = None;
                p.ready = false;
            }
            Command::Ready { value } => {
                let p = self.players.get_mut(&id).unwrap();
                if p.class.is_none() {
                    return Err("select_class");
                }
                p.ready = value;
            }
        }
        Ok(())
    }
    fn reset(&mut self, start: bool) {
        self.session += 1;
        self.tick = 0;
        self.next = 100;
        self.run = progression::Run {
            difficulty: self.run.difficulty,
            ..Default::default()
        };
        self.scenario = None;
        self.messages.clear();
        self.message_id = 0;
        self.pings.clear();
        self.ping_revision = 0;
        self.journal = Journal::default();
        self.diagnostics = None;
        self.sweeps.clear();
        self.field = Default::default();
        self.wave = if start { 1 } else { 0 };
        self.paused = false;
        self.wave_start = 0;
        self.objectives.clear();
        self.rng = StdRng::seed_from_u64(self.offline_seed);
        self.discharge_rng = StdRng::seed_from_u64(self.offline_seed);
        self.enemies.clear();
        self.bullets.clear();
        self.threats.clear();
        self.phase = if start { "practice" } else { "lobby" };
        for (i, p) in self.players.values_mut().enumerate() {
            p.spawn(self.map.spawns[i]);
        }
        if start {
            self.setup_objectives();
            self.spawn_wave();
            // The first practice snapshot is published before the first step.
            for player in self.players.values_mut() {
                if player.class.is_some() {
                    player.read_gauges(self.tick);
                }
            }
        }
    }
    fn warn_circle(&mut self, x: f32, y: f32) {
        let source = self
            .enemies
            .iter()
            .find(|e| e.boss && e.hp > 0.)
            .map_or(0, |e| e.id);
        self.warn_from(source, x, y, 85., 80);
    }
    fn warn_from(&mut self, source: u32, x: f32, y: f32, r: f32, delay: u32) {
        self.next += 1;
        self.journal
            .record(self.tick, "telegraph", self.next, 0, [x, y], 0.);
        self.threats.push(Threat {
            damage: 24.,
            follow_source: false,
            player_slow: 0,
            player_suppress: 0,
            player_root: 0,
            hits_objectives: true,
            objective_multiplier: 1.,
            id: self.next,
            x,
            y,
            source,
            r,
            active: self.tick + delay,
            fade: self.tick + delay + 16,
            end: self.tick + delay + 40,
            hit: vec![],
        });
    }
    pub fn step(&mut self) {
        if self.paused || !self.players.values().any(|p| p.online) {
            return;
        }
        let break_tick = self.intermission();
        if break_tick && !self.live_decisions() {
            self.advance_intermission();
            return;
        }
        if !self.simulation_active() {
            return;
        }
        self.tick += 1;
        if !self.pings.is_empty() {
            let count = self.pings.len();
            self.pings.retain(|_, p| p.until > self.tick);
            if count != self.pings.len() {
                self.ping_revision = self.ping_revision.wrapping_add(1);
            }
        }
        self.decision_tick();
        for p in self.players.values_mut() {
            p.expire_drugs(self.tick);
        }
        self.unit_clinic_step();
        while self
            .journal
            .events
            .front()
            .is_some_and(|e| self.tick - e.tick >= HZ * 2)
        {
            self.journal.events.pop_front();
        }
        self.support();
        self.army_support();
        if self.tick % HZ == 0 {
            self.auxiliary_effects();
            let context = self
                .players
                .values()
                .find(|p| p.class == Some(2))
                .map(|p| p.id);
            for p in self.players.values_mut() {
                let regen = p.recovery();
                let before = p.hp;
                let aura = p.recovery_part(p.stats.aura.regen);
                p.restore(regen);
                if let Some(owner) = context
                    && regen > 0.
                {
                    // Simultaneous additive regeneration is clipped once.
                    // Allocate actual gain proportionally to the aura part.
                    self.journal.credit_heal(
                        owner,
                        owner,
                        p.id,
                        "player",
                        "aura_regen",
                        (p.hp - before) * (aura / regen).clamp(0., 1.),
                    );
                }
            }
        }
        self.before_combat();
        #[cfg(test)]
        let clock = std::time::Instant::now();
        self.spatial.rebuild(&self.enemies);
        #[cfg(test)]
        {
            self.stage_times[0] = clock.elapsed().as_nanos() as u64;
        }
        self.abilities();
        self.geometry();
        self.automation();
        #[cfg(test)]
        {
            self.stage_times[1] = clock.elapsed().as_nanos() as u64 - self.stage_times[0];
        }
        self.specialists();
        #[cfg(test)]
        let projectiles = std::time::Instant::now();
        self.projectiles();
        #[cfg(test)]
        {
            self.stage_times[6] = projectiles.elapsed().as_nanos() as u64;
        }
        self.fire_effects();
        self.after_combat();
        // Controlled attacks, plasma and infection can deal damage after the
        // main combat pass. Resolve their generic on-hit/on-kill effects too,
        // without applying the earlier events twice.
        let watermark = self.journal.seq;
        self.commands();
        self.plasma();
        self.spread();
        self.transfer_mutations();
        if self.journal.seq > watermark {
            self.after_combat_since(watermark);
        }
        if self.mode.campaign() || self.scenario.is_some() {
            self.split_mobs();
        }
        if self.mode.campaign() && !break_tick {
            self.credit();
        }
        self.enemies.retain(|e| e.hp > 0.);
        self.field.cleanup(&self.enemies);
        let [dx, dy] = self.center();
        let boss = self.enemies.iter().any(|e| e.boss && e.hp > 0.);
        let power = self.intensity();
        if !self.threats.is_empty() {
            // Enemy IDs are monotonically allocated at spawn; retaining dead
            // bodies preserves order. The same index is already used below
            // for following zones, damage intensity and late source death.
            debug_assert!(self.enemies.windows(2).all(|w| w[0].id < w[1].id));
            self.threats.retain(|t| {
                if self
                    .enemies
                    .binary_search_by_key(&t.source, |e| e.id)
                    .is_ok_and(|i| self.enemies[i].hp > 0.)
                {
                    return true;
                }
                self.journal
                    .record(self.tick, "cancel", t.id, 0, [t.x, t.y], 0.);
                false
            });
        }
        if !self.scenario.as_ref().is_some_and(|s| s.stationary) {
            if self.mode.campaign() || self.scenario.is_some() {
                self.act_mobs();
            } else {
                self.advance_mobs();
            }
        }
        if !break_tick
            && (self.mode.campaign() || self.scenario.as_ref().is_some_and(|s| !s.stationary))
        {
            self.campaign_attacks();
        }
        if !self.field.dough.is_empty() {
            self.apply_dough();
        }
        if self.scenario.is_none()
            && !self.mode.campaign()
            && boss
            && (self.tick - self.wave_start - 1) % (HZ * 3) == 0
        {
            let mut targets: Vec<_> = self
                .players
                .values()
                .filter(|p| p.hp > 0. && (p.x - dx).hypot(p.y - dy) < 650.)
                .map(|p| (p.x, p.y))
                .collect();
            if targets.is_empty() {
                let o = &self.objectives[0];
                targets.push((o.x, o.y));
            }
            for (x, y) in targets {
                self.warn_circle(x, y);
            }
        }
        // A late death must invalidate its already-armed zones before
        // resolving their damage this tick. Corpses still remain for the
        // established split/credit/defeat pass on the next tick.
        if !self.threats.is_empty() && self.enemies.iter().any(|e| e.hp <= 0.) {
            self.threats.retain(|t| {
                let source_died = self
                    .enemies
                    .binary_search_by_key(&t.source, |e| e.id)
                    .is_ok_and(|i| self.enemies[i].hp <= 0.);
                if source_died {
                    self.journal
                        .record(self.tick, "cancel", t.id, 0, [t.x, t.y], 0.);
                }
                !source_died
            });
        }
        self.threats.retain(|t| self.tick < t.end);
        for t in self
            .threats
            .iter_mut()
            .filter(|t| t.follow_source && self.tick <= t.active)
        {
            if let Ok(i) = self.enemies.binary_search_by_key(&t.source, |e| e.id) {
                let source = &self.enemies[i];
                (t.x, t.y) = (source.x, source.y);
            }
        }
        let mut struck = std::collections::BTreeSet::new();
        for t in self
            .threats
            .iter_mut()
            .filter(|t| self.tick >= t.active && self.tick < t.fade)
        {
            let intensity = power
                * self.field.weakened.get(&t.source).copied().unwrap_or(1.)
                * self
                    .enemies
                    .binary_search_by_key(&t.source, |e| e.id)
                    .ok()
                    .map_or(1., |i| {
                        let e = &self.enemies[i];
                        let signal = if e.signal.until > self.tick { 0.7 } else { 1. };
                        signal * e.status.disorientation(self.tick) * e.condition.output(self.tick)
                    });
            if self.tick == t.active {
                for u in &mut self.field.units {
                    if (u.x - t.x).hypot(u.y - t.y) <= t.r + 16. {
                        u.hit(t.damage * intensity, self.tick, t.id, &mut self.journal);
                        if t.player_slow > 0 && !u.turret && u.hp > 0. {
                            u.stomp_until = u
                                .stomp_until
                                .max(self.tick + u.control_duration(t.player_slow));
                        }
                    }
                }
                for o in &mut self.objectives {
                    if t.hits_objectives
                        && (o.x - t.x).hypot(o.y - t.y) <= t.r + o.r
                        && (!self.mode.campaign() || struck.insert((o.id, t.source)))
                    {
                        self.journal.damage_objective(
                            self.tick,
                            "telegraph",
                            t.id,
                            t.source,
                            o,
                            t.damage * intensity * t.objective_multiplier,
                        );
                    }
                }
            }
            for p in self.players.values_mut().filter(|p| p.hp > 0.) {
                if !t.hit.contains(&p.id) && (p.x - t.x).hypot(p.y - t.y) <= t.r + R {
                    t.hit.push(p.id);
                    let amount = p.hit(self.tick, t.damage * intensity);
                    if t.player_slow > 0 && p.hp > 0. {
                        p.stats.slow_until = p
                            .stats
                            .slow_until
                            .max(self.tick + p.control_duration(self.tick, t.player_slow));
                    }
                    if t.player_root > 0 && p.hp > 0. {
                        p.stats.rooted_until = p
                            .stats
                            .rooted_until
                            .max(self.tick + p.control_duration(self.tick, t.player_root));
                    }
                    if t.player_suppress > 0 && p.hp > 0. {
                        p.stats.suppressed_until = p
                            .stats
                            .suppressed_until
                            .max(self.tick + p.control_duration(self.tick, t.player_suppress));
                    }
                    if amount > 0. {
                        self.journal.record(
                            self.tick,
                            "player_hit",
                            t.id,
                            p.id,
                            [p.x, p.y],
                            amount,
                        );
                        if p.hp <= 0. {
                            self.journal
                                .record(self.tick, "down", t.id, p.id, [p.x, p.y], 0.);
                        }
                    }
                }
            }
        }
        self.building_deaths();
        self.unit_deaths();
        self.field.units.retain(|u| u.hp > 0.);
        self.station_rescue();
        self.rescue_step();
        self.emergency();
        let pending_rescue = self.refresh_agent_rescues();
        self.scoreboard();
        for p in self.players.values_mut() {
            p.read_gauges(self.tick);
        }
        let all_fallen = self.players.values().all(|p| p.hp <= 0.);
        if self.objectives.iter().any(|o| o.critical && o.hp <= 0.) || all_fallen && !pending_rescue
        {
            self.phase = "lost";
        } else if all_fallen {
            // An already available reserve life or nearby medical agent may
            // still resolve. Keep the battlefield moving, without granting a
            // free next-wave resurrection or postponing objective loss.
        } else if break_tick {
            // Complete the entire last break tick before deploying the next
            // wave. This avoids age-zero spawns, double advancing the clock,
            // or immediately finishing the already-cleared wave again.
            self.advance_intermission();
        } else if self.mode != Mode::Sandbox
            && ((!self.mode.campaign() && self.tick - self.wave_start >= LIMIT)
                || (self.enemies.is_empty() && self.run.pending.is_empty()))
        {
            self.finish_wave();
        }
    }
    pub fn welcome(&self, id: u32) -> Value {
        let card = &self.catalog.cards[CARD];
        let (amount, unit) = &self.catalog.shop[CARD].values[0];
        json!({"op":"welcome","build":BUILD,"children":profiles::children(),"roster":campaign::roster(),"projects":serde_json::from_str::<BTreeMap<String,Value>>(include_str!("../data/projects.json")).unwrap().into_values().collect::<Vec<_>>(),"playable":self.playable(),"v":PROTOCOL,"id":id,"hz":HZ,"limit":LIMIT,"dev_max":DEV_MAX,"maps":maps(),"reach":combat::REACH,"revive":combat::REVIVE,
            "classes":CLASSES,"hp":HP,"card":{"id":CARD,"name":card.name,"effect":card.effect,
                "rarity":card.rarity,"before":HP[0],"after":HP[0] as f64 + amount,"unit":unit}})
    }
    /// Explicit local LAN measurement; this does not serialize the battlefield
    /// or personal identity. Journal rows are actual server events, not guesses.
    pub fn telemetry_summary(&self, after_event: u64) -> (Value, u64) {
        let teacher_events: Vec<_> = self
            .journal
            .events
            .iter()
            .filter(|e| e.id > after_event && e.kind.starts_with("teacher_"))
            .collect();
        (
            json!({"session":self.session,"tick":self.tick,"wave":self.wave,"phase":self.phase,"mode":self.mode,"map":self.map_id,
                "paused":self.paused,"online":self.players.values().filter(|p|p.online).count(),"enemies":self.enemies.len(),
                "bullets":self.bullets.len(),"diagnostics":self.diagnostics,"bosses":self.boss_views(),"teacher_events":teacher_events,
                "players":self.players.values().map(|p|json!({"slot":p.id,"class":p.class,"online":p.online,"hp":p.hp,
                    "shield":p.protection.total_shield(),"wallet":p.wallet,"levels":p.levels})).collect::<Vec<_>>(),
                "objectives":self.objectives.iter().map(|o|json!({"id":o.id,"kind":o.kind,"hp":o.hp,"shield":o.protection.total_shield()})).collect::<Vec<_>>()
            }),
            self.journal.seq,
        )
    }
    /// Serialize borrowed entities once, then share the encoded packet between sockets.
    /// Keep simulation frequency independent of rendering and network load.
    pub fn snapshot_due(&self) -> bool {
        let load = self.bullets.len()
            + self.field.echoes.len()
            + self.field.shapes.len()
            + self.field.lines.len()
            + self.field.rings.len()
            + self.field.front_count()
            + self.enemies.len() * 2;
        let rate = if load >= 4000 {
            16
        } else if load >= 1400 {
            20
        } else {
            32
        };
        let phase = self.tick % HZ;
        phase == 0 || phase * rate / HZ != (phase - 1) * rate / HZ
    }
    pub fn packet(&self) -> Vec<u8> {
        self.full_packet(0)
    }
    fn full_packet(&self, snapshot_id: u64) -> Vec<u8> {
        self.full_packet_wire(snapshot_id, false, false, false, false, false, false)
    }
    fn full_packet_wire(
        &self,
        snapshot_id: u64,
        binary_aftershocks: bool,
        binary_full_shots: bool,
        binary_full_fronts: bool,
        binary_lines: bool,
        binary_enemies: bool,
        binary_events: bool,
    ) -> Vec<u8> {
        #[derive(Serialize)]
        struct Full<'a> {
            #[serde(skip_serializing_if = "Vec::is_empty")]
            messages: &'a Vec<Value>,
            pings: &'a BTreeMap<u32, TacticalPing>,
            snapshot_id: u64,
            op: &'static str,
            v: u8,
            session: u32,
            tick: u32,
            phase: &'static str,
            host: u32,
            players: Vec<&'a Player>,
            map_id: &'a str,
            mode: Mode,
            wave: u32,
            paused: bool,
            #[serde(skip_serializing_if = "Option::is_none")]
            diagnostics: Option<Diagnostics>,
            wave_start: u32,
            objectives: &'a [Objective],
            enemies: Vec<EnemyView<'a>>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            enemy_arts: Vec<&'static str>,
            bosses: Vec<BossView>,
            bullets: &'a [Bullet],
            #[serde(skip_serializing_if = "Vec::is_empty")]
            bursts: Vec<stream::Burst>,
            threats: &'a [Threat],
            #[serde(skip_serializing_if = "Vec::is_empty")]
            objective_risks: Vec<objective_risk::ObjectiveRisk>,
            sweeps: &'a [abilities::Sweep],
            run: &'a progression::Run,
            #[serde(skip_serializing_if = "Option::is_none")]
            wave_plan: Option<&'a progression::WavePlan>,
            #[serde(skip_serializing_if = "Option::is_none")]
            debrief: Option<Value>,
            reinforcements: usize,
            field: specialists::View<'a>,
            #[serde(skip_serializing_if = "Vec::is_empty")]
            event_kinds: Vec<&'static str>,
            events: Vec<&'a Event>,
        }
        let mut field = self.field.view(0, self.tick);
        let mut data = Vec::new();
        let mut events: Vec<_> = self
            .journal
            .events
            .iter()
            .filter(|e| snapshot_id == 0 || self.tick - e.tick <= HZ / 2)
            .collect();
        let event_kinds = if binary_events {
            stream::event_columns(&mut events, &mut data)
        } else {
            vec![]
        };
        if binary_lines {
            field.binary_lines(&mut data);
        }
        let mut enemies = self.enemies.iter().map(EnemyView::from).collect();
        let enemy_arts = if binary_enemies {
            stream::enemy_columns(&mut enemies, &mut data)
        } else {
            vec![]
        };
        if binary_aftershocks {
            field.aftershocks.binary_prefix(&mut data);
        }
        if binary_full_fronts {
            field.compact_fronts();
            if let Some(table) = field.front_table.as_mut() {
                let rows = std::mem::take(&mut table.rows);
                // Tag 9 wraps an authoritative full frame (JSON or tag 8)
                // with exactly the same ordered index columns as tag 6.
                data.push(9);
                data.extend_from_slice(&(rows.len() as u32).to_le_bytes());
                let start = data.len();
                let n = rows.len();
                data.resize(start + 12 * n, 0);
                for (i, row) in rows.iter().enumerate() {
                    for (j, value) in [row.0, row.1, row.2].into_iter().enumerate() {
                        let offset = start + 4 * (j * n + i);
                        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
                    }
                }
            }
        }
        let bursts = if binary_full_shots && self.bullets.len() >= 32 {
            let start = data.len();
            stream::shot_columns(self.bullets.iter(), &mut data, start, 8)
        } else {
            Vec::new()
        };
        let bullets = if bursts.is_empty() {
            self.bullets.as_slice()
        } else {
            &[]
        };
        serde_json::to_writer(
            &mut data,
            &Full {
                messages: &self.messages,
                pings: &self.pings,
                snapshot_id,
                op: "full",
                v: PROTOCOL,
                session: self.session,
                tick: self.tick,
                phase: self.phase,
                host: self.host,
                players: self.players.values().collect(),
                map_id: &self.map_id,
                mode: self.mode,
                wave: self.wave,
                paused: self.paused,
                diagnostics: self.diagnostics,
                wave_start: self.wave_start,
                objectives: &self.objectives,
                enemies,
                enemy_arts,
                bosses: self.boss_views(),
                bullets,
                bursts,
                threats: &self.threats,
                objective_risks: self.objective_risks(),
                sweeps: &self.sweeps,
                run: &self.run,
                wave_plan: self.run.plan.as_ref(),
                debrief: self.match_debrief(),
                reinforcements: self.run.pending.len(),
                field,
                event_kinds,
                events,
            },
        )
        .unwrap();
        data
    }
    pub fn snapshot(&self) -> Value {
        serde_json::from_slice(&self.packet()).unwrap()
    }
}

/// First contact of a swept point with a circle, expressed as a fraction of the step.
pub fn contact(a: [f32; 2], b: [f32; 2], center: [f32; 2], r: f32) -> Option<f32> {
    let (x, y) = (a[0] - center[0], a[1] - center[1]);
    let (u, v) = (b[0] - a[0], b[1] - a[1]);
    let c = x * x + y * y - r * r;
    if c <= 0. {
        return Some(0.);
    }
    let d = u * u + v * v;
    let dot = x * u + y * v;
    let disc = dot * dot - d * c;
    if d == 0. || dot >= 0. || disc < 0. {
        return None;
    }
    let t = (-dot - disc.sqrt()) / d;
    (t <= 1.).then_some(t)
}
