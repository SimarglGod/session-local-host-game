use super::*;
use std::collections::{BTreeSet, VecDeque};

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Cycle,
    Profile,
    Remove,
}

#[derive(Default)]
pub(super) struct Control {
    pub aim: f32,
    pub cursor: f32,
    pub press: bool,
    pub action: Option<Action>,
    pub kick: [f32; 2],
    pub channel: u32,
    pub cadence: f64,
    pub syringes: u32,
    pub peak: f32,
    pub contacts: BTreeMap<(u32, u32), u32>,
    pub aura_targets: BTreeMap<u32, u32>,
    pub refunds: u32,
    pub automatic: f64,
    pub drone_clock: f64,
    pub history: VecDeque<(u32, f32, f32, f32)>,
    pub upgrading: Option<u32>,
}
impl Control {
    pub fn clear(&mut self) {
        self.press = false;
        self.action = None;
        self.kick = [0.; 2];
        self.upgrading = None;
    }
}
fn zero_mutation(value: &f32) -> bool {
    *value == 0.
}
#[derive(Default, Serialize)]
pub(super) struct Kit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volley: Option<(u32, f32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<(u32, u32, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<u32>,
    pub offline: u32,
    pub moving: Option<u32>,
    pub confirm: u32,
    pub profile: u32,
    pub slots: usize,
    pub stock: usize,
    pub next_charge: u32,
    pub order: u8,
    pub power: f32,
    pub active: u32,
    pub preview: Option<(f32, f32, bool)>,
    pub progress: u32,
    pub anchor: Option<(f32, f32)>,
    pub hits: u32,
    pub mutations: u32,
    #[serde(skip_serializing_if = "zero_mutation")]
    pub mutation_hp: f32,
    #[serde(skip_serializing_if = "zero_mutation")]
    pub mutation_damage: f32,
    #[serde(skip_serializing_if = "zero_mutation")]
    pub mutation_rate: f32,
    #[serde(skip_serializing_if = "zero_mutation")]
    pub mutation_haste: f32,
    pub speed: f32,
    pub regen: f32,
    pub armor: f32,
}
#[derive(Serialize)]
pub(super) struct Line {
    #[serde(skip)]
    pub source: Option<u32>,
    // A connected wall exists only while both physical endpoints are alive.
    #[serde(skip)]
    pub wall_partner: Option<u32>,
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub width: f32,
    pub kind: &'static str,
    pub until: u32,
}
impl Line {
    pub(super) fn wall_owner(&self, units: &[squad::Unit], point: [f32; 2]) -> Option<u32> {
        if self.kind != "wall" {
            return None;
        }
        let live = |id| {
            units
                .iter()
                .find(|u| u.id == id && u.turret && u.profile == 7 && !u.disabled && u.hp > 0.)
        };
        let first = live(self.source?)?;
        let Some(id) = self.wall_partner else {
            return Some(first.id);
        };
        let second = live(id)?;
        let d = |u: &squad::Unit| (u.x - point[0]).hypot(u.y - point[1]);
        Some(if d(first) <= d(second) {
            first.id
        } else {
            second.id
        })
    }
}
#[derive(Default, Serialize)]
pub(super) struct Field {
    #[serde(skip)]
    pub rings: Vec<context::Ring>,
    #[serde(skip)]
    pub echoes: Vec<context::Echo>,
    pub electric: Vec<network::Field>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dough: Vec<profiles::Dough>,
    pub controlled: BTreeMap<u32, u32>,
    pub flames: Vec<spam::Flame>,
    #[serde(skip)]
    pub shapes: Vec<context::Shape>,
    pub units: Vec<squad::Unit>,
    pub drones: Vec<arsenal::Drone>,
    #[serde(skip)]
    pub lines: Vec<Line>,
    #[serde(skip)]
    pub enemy_links: Vec<profiles::EnemyLink>,
    pub blueprints: Vec<(f32, f32, u32, u32)>,
    pub strikes: Vec<squad::Strike>,
    pub plasma: BTreeMap<u32, u32>,
    pub heat: BTreeMap<u32, f32>,
    #[serde(skip)]
    pub outbreaks: Vec<infection::Outbreak>,
    pub infections: BTreeMap<u32, u32>,
    pub clouds: Vec<patcher::Cloud>,
    pub needles: Vec<patcher::Needle>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub agent_shots: Vec<squad::AgentShot>,
    pub weakened: BTreeMap<u32, f32>,
    #[serde(skip)]
    pub aftershocks: VecDeque<pusher::Aftershock>,
    pub critical: f32,
    #[serde(skip)]
    pub fronts: Vec<pusher::Front>,
    #[serde(skip)]
    pub pending_echoes: usize,
    pub pull: Option<pusher::Pull>,
    pub resonance: BTreeMap<u32, (u32, u32)>,
    pub rifts: Vec<pusher::Rift>,
}
// Consecutive shapes share parameters. Keep every endpoint at the
// server's precision, including both rotations and boosted orbits.
#[derive(Serialize)]
struct ShapeRun {
    center: Option<[f32; 2]>,
    r: f32,
    cancel: bool,
    xy: Vec<f32>,
}
#[derive(Serialize)]
pub(super) struct View<'a> {
    #[serde(flatten)]
    field: &'a Field,
    lines: &'a [Line],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    line_kinds: Vec<&'static str>,
    rings: context::RingView<'a>,
    shapes: &'a [context::Shape],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    shape_runs: Vec<ShapeRun>,
    echoes: Vec<&'a context::Echo>,
    pub(super) aftershocks: pusher::ActiveFields<'a>,
    fronts: Vec<&'a pusher::Front>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) front_table: Option<pusher::FrontTable>,
}
impl View<'_> {
    // Tag 11: exact public line rows, including duplicate geometries and
    // append order. Server-only ownership never enters the transport.
    pub(super) fn binary_lines(&mut self, data: &mut Vec<u8>) {
        let n = self.lines.len();
        if n < 32 || n > u32::MAX as usize {
            return;
        }
        let mut kinds = Vec::new();
        let mut indices = Vec::with_capacity(n);
        for line in self.lines {
            let i = match kinds.iter().position(|kind| *kind == line.kind) {
                Some(i) => i,
                None if kinds.len() < 256 => {
                    kinds.push(line.kind);
                    kinds.len() - 1
                }
                None => return,
            };
            indices.push(i as u8);
        }
        data.push(11);
        data.extend_from_slice(&(n as u32).to_le_bytes());
        let start = data.len();
        data.resize(start + 24 * n, 0);
        for (i, line) in self.lines.iter().enumerate() {
            for (j, word) in [
                line.start[0].to_bits(),
                line.start[1].to_bits(),
                line.end[0].to_bits(),
                line.end[1].to_bits(),
                line.width.to_bits(),
                line.until,
            ]
            .into_iter()
            .enumerate()
            {
                let at = start + 4 * (j * n + i);
                data[at..at + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
        data.extend_from_slice(&indices);
        self.lines = &[];
        self.line_kinds = kinds;
    }

    pub fn compact_geometry(&mut self) {
        if self.shapes.len() >= 64 {
            for s in self.shapes {
                let center = (!s.orb).then_some(s.a);
                if self.shape_runs.last().is_none_or(|run| {
                    run.center != center || run.r != s.r || run.cancel != s.cancel
                }) {
                    self.shape_runs.push(ShapeRun {
                        center,
                        r: s.r,
                        cancel: s.cancel,
                        xy: vec![],
                    });
                }
                self.shape_runs
                    .last_mut()
                    .unwrap()
                    .xy
                    .extend_from_slice(&s.b);
            }
            self.shapes = &[];
        }
        self.compact_fronts();
    }
    pub(super) fn compact_fronts(&mut self) {
        if self.fronts.len() >= 12 {
            self.front_table = Some(pusher::FrontTable::encode(&self.fronts));
            self.fronts.clear();
        }
    }
}
impl Field {
    pub fn front_count(&self) -> usize {
        self.fronts.len() + self.pending_echoes
    }
    pub fn view(&self, after: u32, now: u32) -> View<'_> {
        View {
            field: self,
            lines: &self.lines,
            line_kinds: vec![],
            shapes: &self.shapes,
            shape_runs: vec![],
            rings: context::RingView {
                rings: &self.rings,
                after,
            },
            front_table: None,
            aftershocks: pusher::Aftershock::since(&self.aftershocks, after),
            fronts: self
                .fronts
                .iter()
                .filter(|w| !w.coincident && w.start <= now)
                .collect(),
            echoes: self
                .echoes
                .iter()
                .filter(|e| after == 0 || e.born > after)
                .collect(),
        }
    }

    pub fn new_wave(&mut self) {
        self.units.retain(|u| u.until == 0);
        for u in &mut self.units {
            u.reset_station();
        }
        *self = Self {
            units: std::mem::take(&mut self.units),
            ..Default::default()
        };
    }
    pub fn cleanup(&mut self, enemies: &[Enemy]) {
        self.lines.retain(|line| {
            if line.kind == "wall" {
                return line.wall_owner(&self.units, line.start).is_some();
            }
            line.source
                .is_none_or(|id| enemies.binary_search_by_key(&id, |enemy| enemy.id).is_ok())
        });
        if self.heat.is_empty() && self.weakened.is_empty() && self.resonance.is_empty() {
            return;
        }
        let live: BTreeSet<_> = enemies.iter().map(|e| e.id).collect();
        self.heat.retain(|id, _| live.contains(id));
        self.weakened.retain(|id, _| live.contains(id));
        self.resonance.retain(|id, _| live.contains(id));
    }
}
impl Player {
    pub(super) fn ready_alt(&mut self, now: u32, cd: u32) -> bool {
        if std::mem::take(&mut self.secondary) && now >= self.secondary_until {
            self.secondary_until = now + self.cd(cd, false);
            true
        } else {
            false
        }
    }
    pub(super) fn cursor(&self) -> [f32; 2] {
        [
            self.x + self.control.cursor * self.angle.cos(),
            self.y + self.control.cursor * self.angle.sin(),
        ]
    }
    fn constraint(&self, now: u32, turn: bool) -> f32 {
        if self.legend(11) > 0 || self.boost_until > now && self.skill(57) > 0 {
            return 1.;
        }
        let (base, cap) = if self.kit.active > now {
            (0.10, 0.30)
        } else if self.fire && self.boost_until <= now {
            (0.25, 0.50)
        } else {
            return 1.;
        };
        let b = if turn {
            base * self.bonus("compiler.turn")
        } else {
            self.bonus("compiler.mobility")
                + 0.30 * self.skill(62) as f32
                + if self.kit.active > now {
                    0.10 * self.skill(47) as f32
                } else {
                    0.
                }
        };
        (base + (cap - base) * b / (cap - base + b))
            * if turn {
                1. - 0.2 * self.skill(61) as f32
            } else {
                1. - 0.5 * self.skill(63) as f32
            }
    }
    pub(super) fn mobility(&self, now: u32) -> f32 {
        match self.class {
            Some(4) => {
                self.constraint(now, false)
                    + if self.boost_until > now {
                        0.4 * self.legend(11) as f32 + 0.2 * self.skill(53) as f32
                    } else {
                        0.
                    }
            }
            Some(2) if self.boost_until > now => 1.8 + 0.2 * self.skill(73) as f32,
            Some(5) if self.boost_until > now => 1.1,
            _ => 1.,
        }
    }
    pub(super) fn prepare(&mut self, now: u32) {
        if self.class == Some(4) {
            self.compile_controls(now);
            let delta = self.control.aim - self.angle;
            let turn = delta.sin().atan2(delta.cos());
            let max = std::f32::consts::TAU * self.constraint(now, true) / HZ as f32;
            let a = self.angle + turn.clamp(-max, max);
            self.angle = a.sin().atan2(a.cos());
        }
    }
    pub(super) fn refresh(&mut self, now: u32, max: usize) {
        self.charges.retain(|&t| t > now);
        self.kit.stock = max.saturating_sub(self.charges.len());
        self.kit.next_charge = self.charges.first().copied().unwrap_or_default();
    }
    pub(super) fn queue_charge(&mut self, due: u32) {
        // Timed haste can make a later expenditure recover first. Keep
        // actual deadlines ordered for HUDs and next-charge refunds.
        let index = self.charges.partition_point(|&t| t <= due);
        self.charges.insert(index, due);
    }
    pub(super) fn spend(&mut self, now: u32, seconds: u32, max: usize) {
        self.queue_charge(now + self.charge_ticks(seconds));
        self.refresh(now, max);
    }
    // Preserve fractional cadence rather than rounding every cooldown to whole ticks.
    pub(super) fn due(&mut self, now: u32, rate: f32) -> bool {
        cadence_due(&mut self.control.cadence, now, rate, HZ)
    }
}
// Do not bank missed attacks across idle, disabled or out-of-ammo ticks.
pub(super) fn cadence_due(next: &mut f64, now: u32, rate: f32, hz: u32) -> bool {
    if !rate.is_finite() || rate <= 0. || *next > now as f64 {
        return false;
    }
    let from = next.max(now as f64 - 1. + 1e-6);
    *next = from + hz as f64 / rate as f64;
    *next > from
}
impl Map {
    pub(super) fn distance(&self, origin: [f32; 2], angle: f32, max: f32, r: f32) -> f32 {
        let (sin, cos) = angle.sin_cos();
        let mut d = 0.;
        while d < max {
            let next = (d + 4.0_f32).min(max);
            if !self.free(origin[0] + cos * next, origin[1] + sin * next, r) {
                break;
            }
            d = next;
        }
        d
    }
}
impl Game {
    pub(super) fn specialists(&mut self) {
        let now = self.tick;
        self.field.lines.retain(|l| l.until > now);
        #[cfg(test)]
        let at = std::time::Instant::now();
        self.squad();
        #[cfg(test)]
        {
            self.stage_times[2] = at.elapsed().as_nanos() as u64;
        }
        #[cfg(test)]
        let at = std::time::Instant::now();
        self.compiler();
        #[cfg(test)]
        {
            self.stage_times[3] = at.elapsed().as_nanos() as u64;
        }
        #[cfg(test)]
        let at = std::time::Instant::now();
        self.patcher();
        #[cfg(test)]
        {
            self.stage_times[4] = at.elapsed().as_nanos() as u64;
        }
        #[cfg(test)]
        let at = std::time::Instant::now();
        self.pusher();
        #[cfg(test)]
        {
            self.stage_times[5] = at.elapsed().as_nanos() as u64;
        }
        for p in self.players.values_mut() {
            p.control.press = false;
            p.control.action = None;
        }
    }
}
