use super::*;
use std::collections::{BTreeSet, VecDeque};

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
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
    pub cadence: f32,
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
#[derive(Default, Serialize)]
pub(super) struct Kit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volley: Option<(u32, f32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<(u32, u32, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<u32>,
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
    pub speed: f32,
    pub regen: f32,
    pub armor: f32,
}
#[derive(Serialize)]
pub(super) struct Line {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub width: f32,
    pub kind: &'static str,
    pub until: u32,
}
#[derive(Default, Serialize)]
pub(super) struct Field {
    pub rings: Vec<context::Ring>,
    pub echoes: Vec<context::Echo>,
    pub electric: Vec<network::Field>,
    pub controlled: BTreeMap<u32, u32>,
    pub flames: Vec<spam::Flame>,
    pub shapes: Vec<context::Shape>,
    pub units: Vec<squad::Unit>,
    pub drones: Vec<arsenal::Drone>,
    pub lines: Vec<Line>,
    pub heat: BTreeMap<u32, f32>,
    #[serde(skip)]
    pub outbreaks: Vec<infection::Outbreak>,
    pub infections: BTreeMap<u32, u32>,
    pub needles: Vec<patcher::Needle>,
    pub weakened: BTreeMap<u32, f32>,
    pub fronts: Vec<pusher::Front>,
    pub pull: Option<pusher::Pull>,
    pub resonance: BTreeMap<u32, (u32, u32)>,
    pub rifts: Vec<pusher::Rift>,
}
impl Field {
    pub fn new_wave(&mut self) {
        self.units.retain(|u| u.until == 0);
        *self = Self {
            units: std::mem::take(&mut self.units),
            ..Default::default()
        };
    }
    pub fn cleanup(&mut self, enemies: &[Enemy]) {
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
        if self.level("compiler.boss.011") > 0 {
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
        };
        base + (cap - base) * b / (cap - base + b)
    }
    pub(super) fn mobility(&self, now: u32) -> f32 {
        match self.class {
            Some(4) => {
                self.constraint(now, false)
                    + if self.boost_until > now {
                        0.4 * self.level("compiler.boss.011") as f32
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
            if self.ready_alt(now, 12) {
                self.kit.active = now + self.duration(1.5, "compiler.secondary_duration");
                self.shot = now;
            }
            if std::mem::take(&mut self.shift) && now >= self.shift_until {
                self.boost_until = now + 4 * HZ;
                self.shift_until = now + self.cd(10, true);
            }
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
    pub(super) fn spend(&mut self, now: u32, seconds: u32, max: usize) {
        self.charges.push(now + self.charge_ticks(seconds));
        self.refresh(now, max);
    }
    // Preserve fractional cadence rather than rounding every cooldown to whole ticks.
    pub(super) fn due(&mut self, now: u32, rate: f32) -> bool {
        if self.control.cadence > now as f32 {
            return false;
        }
        self.control.cadence = self.control.cadence.max(now as f32 - 0.999) + HZ as f32 / rate;
        true
    }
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
        self.squad();
        self.compiler();
        self.patcher();
        self.pusher();
        for p in self.players.values_mut() {
            p.control.press = false;
            p.control.action = None;
        }
    }
    fn compiler(&mut self) {
        let now = self.tick;
        let mut focus = BTreeSet::new();
        if let Some(p) = self.players.values_mut().find(|p| p.class == Some(4)) {
            let alt = p.kit.active > now;
            let firing = p.hp > 0. && p.online && (alt || p.fire);
            if (!firing || alt) && p.level("compiler.boss.005") == 0 {
                p.control.channel = 0;
                p.kit.power = 0.;
            }
            if firing {
                let ready = if alt {
                    true
                } else {
                    p.control.channel += 1;
                    p.kit.power = (p.control.channel.saturating_sub(30) as f32
                        * (1. + p.bonus("compiler.energy_haste"))
                        / (2 * HZ) as f32)
                        .min(1.);
                    p.control.channel >= 30
                };
                let (sin, cos) = p.angle.sin_cos();
                let start = [p.x, p.y];
                let width = 16. * (1. + p.bonus("compiler.width"));
                let length = self.map.distance(
                    start,
                    p.angle,
                    760. * (1. + p.bonus("compiler.range")),
                    width / 2.,
                );
                let mut end = [p.x + cos * length, p.y + sin * length];
                let mut hits: Vec<_> = self
                    .enemies
                    .iter_mut()
                    .filter(|e| e.hp > 0.)
                    .filter_map(|e| {
                        contact(start, end, [e.x, e.y], e.r + width / 2.).map(|t| (t, e))
                    })
                    .collect();
                hits.sort_by(|a, b| a.0.total_cmp(&b.0));
                let pierce = p.level("compiler.wave.001") > 0;
                if !pierce {
                    hits.truncate(1);
                }
                for (t, e) in hits {
                    if !pierce {
                        end = [p.x + t * length * cos, p.y + t * length * sin];
                    }
                    if ready {
                        if !alt {
                            focus.insert(e.id);
                            let heat = self.field.heat.entry(e.id).or_default();
                            *heat = (*heat + 20. / HZ as f32).min(100.);
                        }
                        if now >= p.shot {
                            let damage = if alt {
                                50. * (1. + p.bonus("compiler.secondary_damage"))
                            } else {
                                10. * (1. + p.kit.power) * p.rate()
                            };
                            let hot =
                                self.field.heat.get(&e.id).copied().unwrap_or_default() >= 100.;
                            e.impact(
                                now,
                                p.id,
                                damage
                                    * (1. + 0.2 * p.per_boss("compiler.boss.015"))
                                    * if p.dir == [0., 0.] && p.level("compiler.boss.012") > 0 {
                                        2.
                                    } else {
                                        1.
                                    }
                                    * if hot { 1.25 } else { 1. },
                                &mut self.journal,
                            );
                        }
                    }
                }
                if ready && now >= p.shot {
                    p.shot = now + HZ / 8;
                }
                self.field.lines.push(Line {
                    width,
                    start,
                    end,
                    kind: if alt {
                        "overdrive"
                    } else if ready {
                        "beam"
                    } else {
                        "aim"
                    },
                    until: now + 1,
                });
            }
        }
        self.field.heat.retain(|&id, h| {
            if !focus.contains(&id) {
                *h -= 25. / HZ as f32;
            }
            *h > 0.
        });
    }
}
