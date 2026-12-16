//! Small, server-owned Campus exercise. All timers are expressed in simulation ticks.
use crate::{CLASSES, PROTOCOL, catalog::Catalog};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const HZ: u32 = 64;
pub const LIMIT: u32 = 30 * HZ;
const R: f32 = 16.;
const DEV_MAX: f32 = 500.;
const CARD: &str = "common.shop.005";
const HP: [u32; 8] = [100, 100, 140, 90, 110, 140, 96, 118];
const SPEED: [f32; 8] = [240., 245., 252., 272., 210., 218., 232., 238.];
const ARMOR: [f32; 8] = [10., 8., 14., 6., 14., 20., 8., 8.];
pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize, Serialize)]
pub struct Map {
    w: f32,
    h: f32,
    cell: f32,
    rects: Vec<[f32; 4]>,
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

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Select {
        class: String,
    },
    Release,
    Ready {
        value: bool,
    },
    Start,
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
        fire: bool,
        reload: bool,
    },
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
    angle: f32,
    ammo: u32,
    reload: u32,
    ack: u32,
    #[serde(skip)]
    dir: [f32; 2],
    #[serde(skip)]
    fire: bool,
    #[serde(skip)]
    shot: u32,
    #[serde(skip)]
    last_input: u32,
}
impl Player {
    fn spawn(&mut self, point: [f32; 2]) {
        *self = Self {
            id: self.id,
            online: self.online,
            class: self.class,
            x: point[0],
            y: point[1],
            max_hp: self.class.map_or(0, |i| HP[i]),
            ammo: if self.class == Some(0) { 40 } else { 0 },
            ..Default::default()
        };
        self.hp = self.max_hp as f32;
    }
    fn hit(&mut self, amount: f32) {
        self.hp = (self.hp - amount * 100. / (100. + ARMOR[self.class.unwrap()])).max(0.);
    }
}

#[derive(Serialize)]
struct Enemy {
    id: u32,
    art: &'static str,
    x: f32,
    y: f32,
    r: f32,
    hp: f32,
    max_hp: f32,
}
#[derive(Serialize)]
struct Bullet {
    id: u32,
    owner: u32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}
#[derive(Serialize)]
struct Threat {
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
struct Journal {
    seq: u64,
    events: std::collections::VecDeque<Event>,
}
impl Journal {
    fn record(
        &mut self,
        tick: u32,
        kind: &'static str,
        actor: u32,
        target: u32,
        point: [f32; 2],
        amount: f32,
    ) {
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

pub struct Game {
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
    dev_hp: f32,
    journal: Journal,
}

impl Default for Game {
    fn default() -> Self {
        let mut maps: BTreeMap<String, Map> =
            serde_json::from_str(include_str!("../data/maps.json")).unwrap();
        Self {
            map: maps.remove("campus").unwrap(),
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
            dev_hp: DEV_MAX,
            journal: Journal::default(),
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
        if let Some(p) = self.players.get_mut(&id) {
            p.online = false;
            p.ready = false;
            p.dir = [0.; 2];
            p.fire = false;
        }
    }
    pub fn command(&mut self, id: u32, session: u32, cmd: Command) -> Result<()> {
        if session != self.session {
            return Err("stale_session");
        }
        if !self.players.get(&id).is_some_and(|p| p.online) {
            return Err("offline");
        }
        match cmd {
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
            Command::Input {
                seq,
                dx,
                dy,
                angle,
                fire,
                reload,
            } => {
                let p = self.players.get_mut(&id).unwrap();
                if self.phase != "practice"
                    || seq <= p.ack
                    || !angle.is_finite()
                    || !(dx.abs() <= 1. && dy.abs() <= 1. && angle.abs() <= std::f32::consts::TAU)
                {
                    return Err("invalid_input");
                }
                let norm = dx.hypot(dy).max(1.);
                p.dir = [dx / norm, dy / norm];
                p.ack = seq;
                p.angle = angle;
                p.fire = fire;
                p.last_input = self.tick;
                if reload && p.class == Some(0) && p.ammo < 40 && p.reload == 0 {
                    p.reload = 96;
                }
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
        self.journal = Journal::default();
        self.dev_hp = DEV_MAX;
        self.enemies.clear();
        self.bullets.clear();
        self.threats.clear();
        self.phase = if start { "practice" } else { "lobby" };
        for (i, p) in self.players.values_mut().enumerate() {
            p.spawn(self.map.spawns[i]);
        }
        if start {
            let (_, x, y) = self.map.devs[0];
            for (art, dx, dy, r, hp) in [
                ("shizik", 0., -256., 48., 800.),
                ("reptiloid", -260., -85., 19., 60.),
                ("ufo", 330., -200., 21., 75.),
                ("antilev", 161., -242., 20., 60.),
                ("reptiloid", -142., -263., 19., 60.),
            ] {
                self.next += 1;
                self.enemies.push(Enemy {
                    id: self.next,
                    art,
                    x: x + dx,
                    y: y + dy,
                    r,
                    hp,
                    max_hp: hp,
                });
            }
        }
    }
    pub fn step(&mut self) {
        if self.phase != "practice" || !self.players.values().any(|p| p.online) {
            return;
        }
        self.tick += 1;
        while self
            .journal
            .events
            .front()
            .is_some_and(|e| self.tick - e.tick >= HZ * 2)
        {
            self.journal.events.pop_front();
        }
        for p in self.players.values_mut().filter(|p| p.hp > 0.) {
            if self.tick - p.last_input > HZ / 2 {
                p.dir = [0.; 2];
                p.fire = false;
            }
            let speed = SPEED[p.class.unwrap()] / HZ as f32;
            let x = p.x + p.dir[0] * speed;
            let y = p.y + p.dir[1] * speed;
            if self.map.free(x, p.y, R) {
                p.x = x
            }
            if self.map.free(p.x, y, R) {
                p.y = y
            }
            if p.class != Some(0) {
                continue;
            }
            if p.reload > 0 {
                p.reload -= 1;
                if p.reload == 0 {
                    p.ammo = 40;
                }
            }
            if p.fire && p.reload == 0 && self.tick >= p.shot {
                p.ammo -= 1;
                p.shot = self.tick + HZ / 8;
                if p.ammo == 0 {
                    p.reload = 96;
                }
                self.next += 1;
                self.bullets.push(Bullet {
                    id: self.next,
                    owner: p.id,
                    x: p.x,
                    y: p.y,
                    vx: p.angle.cos() * 760.,
                    vy: p.angle.sin() * 760.,
                });
            }
        }
        self.bullets.retain_mut(|b| {
            let x = b.x + b.vx / HZ as f32;
            let y = b.y + b.vy / HZ as f32;
            if !self.map.free(x, y, 3.) {
                return false;
            }
            let hit = self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0.)
                .filter_map(|e| contact([b.x, b.y], [x, y], [e.x, e.y], e.r + 3.).map(|t| (t, e)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, e)) = hit {
                let amount = e.hp.min(10.);
                e.hp -= amount;
                self.journal
                    .record(self.tick, "enemy_hit", b.owner, e.id, [e.x, e.y], amount);
                if e.hp == 0. {
                    self.journal
                        .record(self.tick, "enemy_defeated", b.owner, e.id, [e.x, e.y], 0.);
                }
                return false;
            }
            b.x = x;
            b.y = y;
            true
        });
        self.enemies.retain(|e| e.hp > 0.);
        let (_, dx, dy) = self.map.devs[0];
        let boss = self.enemies.iter().any(|e| e.art == "shizik");
        if !boss {
            for t in &self.threats {
                self.journal
                    .record(self.tick, "cancel", t.id, 0, [t.x, t.y], 0.);
            }
            self.threats.clear();
        }
        for e in self.enemies.iter_mut().filter(|e| e.art != "shizik") {
            let (x, y) = (dx - e.x, dy - e.y);
            let d = x.hypot(y);
            if d > e.r + 42. {
                e.x += x / d * 45. / HZ as f32;
                e.y += y / d * 45. / HZ as f32;
            } else if self.tick % HZ == 0 {
                self.dev_hp = (self.dev_hp - 4.).max(0.);
            }
        }
        if boss && (self.tick - 1) % (HZ * 3) == 0 {
            let mut targets: Vec<_> = self
                .players
                .values()
                .filter(|p| p.hp > 0. && (p.x - dx).hypot(p.y - dy) < 650.)
                .map(|p| (p.x, p.y))
                .collect();
            if targets.is_empty() {
                targets.push((dx, dy));
            }
            for (x, y) in targets {
                self.next += 1;
                self.journal
                    .record(self.tick, "telegraph", self.next, 0, [x, y], 0.);
                self.threats.push(Threat {
                    id: self.next,
                    x,
                    y,
                    r: 85.,
                    active: self.tick + 80,
                    fade: self.tick + 96,
                    end: self.tick + 120,
                    hit: vec![],
                });
            }
        }
        self.threats.retain(|t| self.tick < t.end);
        for t in self
            .threats
            .iter_mut()
            .filter(|t| self.tick >= t.active && self.tick < t.fade)
        {
            if self.tick == t.active && (dx - t.x).hypot(dy - t.y) <= t.r + 42. {
                self.dev_hp = (self.dev_hp - 24.).max(0.);
            }
            for p in self.players.values_mut().filter(|p| p.hp > 0.) {
                if !t.hit.contains(&p.id) && (p.x - t.x).hypot(p.y - t.y) <= t.r + R {
                    t.hit.push(p.id);
                    let before = p.hp;
                    p.hit(24.);
                    self.journal.record(
                        self.tick,
                        "player_hit",
                        t.id,
                        p.id,
                        [p.x, p.y],
                        before - p.hp,
                    );
                }
            }
        }
        if self.dev_hp <= 0. || self.players.values().all(|p| p.hp <= 0.) {
            self.phase = "lost"
        } else if self.tick >= LIMIT || self.enemies.is_empty() {
            self.phase = "won"
        }
    }
    pub fn welcome(&self, id: u32) -> Value {
        let card = &self.catalog.cards[CARD];
        let (amount, unit) = &self.catalog.shop[CARD].values[0];
        json!({"op":"welcome","v":PROTOCOL,"id":id,"hz":HZ,"limit":LIMIT,"dev_max":DEV_MAX,"map":self.map,
            "classes":CLASSES,"hp":HP,"card":{"id":CARD,"name":card.name,"effect":card.effect,
                "rarity":card.rarity,"before":HP[0],"after":HP[0] as f64 + amount,"unit":unit}})
    }
    pub fn snapshot(&self) -> Value {
        json!({"op":"full","v":PROTOCOL,"session":self.session,"tick":self.tick,"phase":self.phase,
            "host":self.host,"players":self.players.values().collect::<Vec<_>>(),
            "dev_hp":self.dev_hp,"enemies":self.enemies,"bullets":self.bullets,"threats":self.threats,
            "events":self.journal.events})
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
