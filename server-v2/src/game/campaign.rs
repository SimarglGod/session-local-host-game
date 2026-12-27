use super::*;
#[derive(Default)]
pub(super) struct Motion {
    pub(super) brain: profiles::Brain,
    pub(super) armor: Option<f32>,
    network_final: bool,
    velocity: [f32; 2],
    target: [f32; 2],
    contacts: Vec<u32>,
    roll_ready: bool,
    roll_remaining: f32,
    /// Spawn and phase state is authoritative, independent of snapshot arrival.
    pub(super) born_tick: u32,
    pub(super) born_pos: [f32; 2],
    pub(super) teacher_phase: u8,
    pub(super) teacher_phase_tick: u32,
    teacher_clock: TeacherClock,
}
/// Short public wind-up cues are the actual authoritative scheduler's
/// clocks, not a prediction of target, position, direction, or damage.
#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct TeacherCastCue {
    pub(super) kind: &'static str,
    pub(super) at: u32,
}
impl Motion {
    pub(super) fn teacher_cast_cues(&self, art: &str, now: u32) -> Vec<TeacherCastCue> {
        let clock = &self.teacher_clock;
        let final_exam = art == roster()[8].key;
        let ram = art == roster()[7].key;
        let complex = art == roster()[4].key;
        let mut out = Vec::new();
        let mut add = |kind, at: u32| {
            if at > now && at - now <= 2 * HZ {
                out.push(TeacherCastCue { kind, at });
            }
        };
        if final_exam {
            add("exam", clock.exam);
        } else {
            add("volley", clock.volley);
            // The ram already publishes its real lane and wind-up; no
            // speculative zone timer exists for its movement cycle.
            if !ram {
                add("zone", clock.zone);
            }
            add("formation", clock.formation);
            if complex {
                add("special", clock.special);
            }
        }
        out.sort_by_key(|cue| (cue.at, cue.kind));
        out
    }
}
#[derive(Default)]
struct TeacherClock {
    volley: u32,
    zone: u32,
    formation: u32,
    special: u32,
    exam: u32,
    exam_group: u32,
    exam_slot: u32,
    exam_warned: bool,
}
impl TeacherClock {
    fn due(at: &mut u32, now: u32, period: u32) -> bool {
        if now < *at {
            return false;
        }
        *at = now.saturating_add(period.max(1));
        true
    }
}
fn teacher_phase(hp: f32, max_hp: f32) -> u8 {
    let fraction = hp / max_hp.max(1.);
    if fraction <= 0.2 {
        4
    } else if fraction <= 0.45 {
        3
    } else if fraction <= 0.75 {
        2
    } else {
        1
    }
}
fn teacher_speed(phase: u8) -> f32 {
    [1.0, 1.12, 1.26, 1.42][usize::from(phase.saturating_sub(1).min(3))]
}
fn teacher_period(period: u32, phase: u8) -> u32 {
    ((period as f32 * [0.76, 0.66, 0.59, 0.52][usize::from(phase.saturating_sub(1).min(3))]).round()
        as u32)
        .max(1)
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
    beta_boss_hp: [f32; 9],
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
pub(super) fn weight(index: usize) -> u32 {
    (roster()[index].cost * 100.).round() as u32
}
impl Game {
    pub(super) fn beta_campaign_rules(&self) -> bool {
        !self.offline_calibration || self.offline_beta_rules
    }

    // Historical offline experiments and isolated F2 profiles retain their
    // exact authored clocks. Live and opted-in beta simulations share B4.
    pub(super) fn beta4_combat(&self) -> bool {
        self.beta_campaign_rules() && self.mode.campaign() && self.scenario.is_none()
    }
    pub(super) fn intensity(&self) -> f32 {
        if !self.mode.campaign() && self.scenario.is_none() {
            return 1.;
        }
        let age = self.wave.saturating_sub(1);
        if self.beta4_combat() {
            let age = age as f32;
            // Before any legendary or project investment the party has the
            // modest B3 damage coefficient; the next course begins the
            // stronger B4 curve without reducing later challenge.
            let per_extra_player = if self.wave <= 4 { 0.02 } else { 0.04 };
            let party = 1. + per_extra_player * self.players.len().saturating_sub(1) as f32;
            return balance().scale[self.run.difficulty as usize][2]
                * (1. + 0.024 * age + 0.00025 * age * age)
                * party;
        }
        let (stage, party) = if self.beta_campaign_rules() {
            (
                age as f32 / 4.,
                1. + 0.02 * self.players.len().saturating_sub(1) as f32,
            )
        } else {
            ((age / 4) as f32, 1.)
        };
        balance().scale[self.run.difficulty as usize][2] * (1. + 0.035 * stage) * party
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
            if !self.beta_campaign_rules() {
                self.offline_twin_solo_lane
            } else {
                // Both bases remain critical. All three original map
                // gates are used in order, not invented base-room spawns.
                4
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
            let scale_opening = if !self.beta_campaign_rules() {
                self.offline_opening_party_count
            } else {
                self.live_small_party_count()
            };
            let scale_later = if !self.beta_campaign_rules() {
                self.offline_party_count_all
            } else {
                self.live_small_party_count()
            };
            let count_scale =
                if self.mode == Mode::Campaign && (scale_later || scale_opening && stage == 0) {
                    let hp = balance().extra_player;
                    party / 8. * ((1. + 7. * hp) / (1. + (party - 1.) * hp)).sqrt()
                } else if self.beta_campaign_rules() {
                    let hp = balance().extra_player;
                    party / 8. * ((1. + 7. * hp) / (1. + (party - 1.) * hp)).sqrt()
                } else {
                    1.
                };
            // Normal and hard retain the approved small-party scale.
            // Live easy/nightmare/endless and 5–7 participants also scale,
            // rather than receiving the full eight-player enemy count.
            let count = self.ordinary_count(stage, slot, count_scale);
            if self.beta4_combat() {
                // The new course contributes about half of the wave rather
                // than being diluted among every older archetype. Every new
                // profile is guaranteed an early entrance when the roster has
                // room. Keep old families and their mechanics in the mix.
                let newest = stage.min(8);
                let recent: Vec<_> = pool
                    .iter()
                    .copied()
                    .filter(|&i| roster()[i].fam == newest)
                    .collect();
                let older: Vec<_> = pool
                    .iter()
                    .copied()
                    .filter(|&i| roster()[i].fam != newest)
                    .collect();
                let intro = count.min(recent.len());
                for _ in 0..count - intro {
                    let family = if older.is_empty() || self.rng.random_bool(0.52) {
                        &recent
                    } else {
                        &older
                    };
                    // Common bodies supply the swarm; specialists remain
                    // frequent enough to matter without turning every gate
                    // into hundreds of identical support links.
                    let chosen = if stage <= 1 {
                        // The opening is a swarm with recognisable specialist
                        // interruptions, not a uniform lottery of equal
                        // numbers of 26-HP bugs and 265-HP elites. This changes
                        // composition, never an individual profile's kit.
                        let weight = |i: usize| match roster()[i].role {
                            "swarm" => 10u32 - slot as u32,
                            "ranged" => 4,
                            "elite" => {
                                if stage == 0 && slot == 2 {
                                    2
                                } else {
                                    1
                                }
                            }
                            _ => 2,
                        };
                        let mut pick = self
                            .rng
                            .random_range(0..family.iter().map(|&i| weight(i)).sum::<u32>());
                        let mut selected = family[0];
                        for &i in family {
                            let w = weight(i);
                            if pick < w {
                                selected = i;
                                break;
                            }
                            pick -= w;
                        }
                        selected
                    } else {
                        let first = family[self.rng.random_range(0..family.len())];
                        let second = family[self.rng.random_range(0..family.len())];
                        let swarm = |i: usize| roster()[i].role == "swarm";
                        if !swarm(first) && swarm(second) && self.rng.random_bool(0.38) {
                            second
                        } else {
                            first
                        }
                    };
                    self.run.pending.push(chosen);
                }
                self.run
                    .pending
                    .extend(recent.into_iter().take(intro).rev());
            } else {
                for _ in 0..count {
                    self.run
                        .pending
                        .push(pool[self.rng.random_range(0..pool.len())]);
                }
            }
        }
        self.run.remaining = self.run.pending.len() as u32;
        let mut plan = progression::WavePlan {
            wave: self.wave,
            planned: self.run.remaining,
            ..Default::default()
        };
        let role_keys = ["swarm", "ranged", "special", "elite", "siege", "support"];
        let mut introduced = std::collections::BTreeSet::new();
        for &index in &self.run.pending {
            let profile = &roster()[index];
            if profile.boss {
                plan.bosses.push(index);
            } else {
                if let Some(role) = role_keys.iter().position(|&r| r == profile.role) {
                    plan.roles[role] += 1;
                }
                if self.mode == Mode::Campaign && profile.fam == stage {
                    introduced.insert(index);
                }
            }
        }
        plan.new_profiles.extend(introduced);
        self.run.plan = Some(plan);
        self.run.total = self.run.pending.iter().copied().map(weight).sum();
        self.prepare_kill_economy();
        let policy = self.twin_solo_lane_policy();
        self.run.solo_lane = (policy >= 3).then(|| {
            let side = if policy == 3 {
                (self.wave - (self.wave - 1) / 4) as usize % 2
            } else {
                (self.wave - 1 - (self.wave - 1) / 4) as usize % self.map.esp.len()
            };
            progression::SoloLaneCue {
                side,
                opens_at: self.wave_start + self.twin_solo_travel_ticks(),
                point: (policy == 4).then(|| self.map.esp[side]),
            }
        });
        if self.twin_solo_lane_policy() < 2 {
            self.deploy();
        }
    }
    fn ordinary_count(&self, stage: usize, slot: usize, party_scale: f32) -> usize {
        let scale = balance().scale[self.run.difficulty as usize][0] * party_scale;
        let raw = |s: usize, k: usize| {
            let live_growth = if self.beta4_combat() {
                1.25 + 0.14 * s.min(12) as f32 + 0.035 * k as f32
            } else {
                1.
            };
            (balance().counts[s.min(8)][k] as f32
                * live_growth
                * (if self.beta_campaign_rules() {
                    1. + 0.035 * s.saturating_sub(8) as f32
                } else {
                    1.
                })
                * scale)
                .round()
                .max(1.) as usize
        };
        // The published 2.1.3 table intentionally eases the first wave
        // after a teacher. Retain the shape, but ensure each new ordinary
        // wave in the campaign grows at least by one planned enemy.
        if !self.beta_campaign_rules() {
            return raw(stage, slot);
        }
        let mut count = 0;
        for s in 0..=stage {
            for k in 0..=if s == stage { slot } else { 2 } {
                count = raw(s, k).max(count + 1);
            }
        }
        count
    }

    /// The original Python maps and the owner's diagrams define these
    /// spawn centers. Never relocate a failed deployment to a base room.
    fn marked_spawn(&self, radius: f32, boss: bool) -> Option<[f32; 2]> {
        let points = &self.map.esp;
        let forced = self
            .run
            .solo_lane
            .filter(|cue| cue.point.is_some())
            .map(|cue| cue.side);
        let start =
            forced.unwrap_or((self.wave as usize - 1 + self.run.pending.len()) % points.len());
        // All three Twin gates lie on the exact middle axis. Alternate
        // small spawn offsets within each marked room; otherwise the
        // symmetric flow resolves every tie toward the first developer.
        let twin_target = (self.map_id == "twin" && !boss).then(|| {
            if forced.is_some() {
                (self.wave - (self.wave - 1) / 4) as usize % 2
            } else {
                (self.wave as usize + self.run.pending.len()) % 2
            }
        });
        let mut fallback = None;
        let mut best = -1.;
        for n in 0..if forced.is_some() { 1 } else { points.len() } {
            let [x, y] = points[(start + n) % points.len()];
            // Keep each spawn within a small, bounded distance of the mark,
            // including the entire boss body. The first candidate is exact.
            let offset_seed = if boss || !self.beta4_combat() {
                0
            } else {
                (self.next as usize + n * 11) % 49
            };
            for step in 0..49 {
                let j = (step + offset_seed) % 49;
                let angle = j as f32 * 2.399963;
                let d = if boss {
                    0.
                } else if twin_target.is_some() {
                    (j as f32).sqrt() * 8.
                } else {
                    (j as f32).sqrt() * 18.
                };
                let offset = twin_target.map_or(0., |side| if side == 0 { -64. } else { 64. });
                let point = [x + offset + angle.cos() * d, y + angle.sin() * d];
                if !self.map.free(point[0], point[1], radius.max(22.))
                    || self
                        .flow
                        .route(point)
                        .is_none_or(|(goal, _)| twin_target.is_some_and(|side| goal != side))
                    || self
                        .objectives
                        .iter()
                        .any(|o| (o.x - point[0]).hypot(o.y - point[1]) < radius + o.r + 260.)
                {
                    if boss {
                        break;
                    }
                    continue;
                }
                let clearance = self
                    .players
                    .values()
                    .filter(|p| p.online && p.hp > 0.)
                    .map(|p| (p.x - point[0]).hypot(p.y - point[1]))
                    .fold(f32::INFINITY, f32::min);
                // A spawn camper cannot block a wave forever. Prefer
                // a clear marked gate, otherwise use the safest valid point.
                if clearance > radius + if boss { 280. } else { 120. } {
                    return Some(point);
                }
                if clearance > best {
                    fallback = Some(point);
                    best = clearance;
                }
                if boss {
                    break;
                }
            }
        }
        fallback
    }

    fn deploy(&mut self) {
        let stage = (self.wave - 1) / 4;
        let easy = self.run.difficulty == 0;
        let batch = if self.wave % 4 == 0 {
            2
        } else if self.beta4_combat() {
            // Four deployment pulses per second. Increase pressure with the
            // curriculum: in late courses dozens can arrive every pulse.
            // In solo Twin preserve travel time and modest first packs.
            let n = self.players.len().clamp(1, 8);
            let stage = stage.min(24) as usize;
            let slot = ((self.wave - 1) % 4) as usize;
            // Opening cohorts have little equipment or area damage. Keep
            // deployment continuous, but don't dump their whole wave onto
            // the gates before they can respond. This grows sharply after
            // the first two teachers, where experienced players reported
            // that the old waves lost pressure.
            let pack = if stage == 0 {
                1 + usize::from(n >= 4)
                    + usize::from(self.map_id == "campus" && slot == 2 && n >= 7)
            } else if stage == 1 {
                1 + n.div_ceil(4) + slot
            } else {
                1 + n.div_ceil(2) + (stage * stage * (n + 3)).div_ceil(18) + slot
            };
            if self.twin_solo_lane_policy() >= 2 {
                pack.saturating_sub(1).max(1)
            } else if easy {
                (pack + 1) / 2
            } else {
                pack
            }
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
            if self.beta_campaign_rules() {
                if let Some(point) = self.marked_spawn(r, t.boss) {
                    self.spawn_profile(idx, point);
                } else {
                    // A malformed map cannot silently teleport enemies
                    // into the protected room or discard the pending roster.
                    self.run.pending.push(idx);
                    break;
                }
                continue;
            }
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
        let age = self.wave.saturating_sub(1) as f32;
        if self.beta4_combat() {
            return base
                * cfg.scale[self.run.difficulty as usize][1]
                * (1. + self.players.len().saturating_sub(1) as f32 * cfg.extra_player)
                * (1. + 0.035 * age + 0.0007 * age * age);
        }
        base * (cfg.scale[self.run.difficulty as usize][1]
            * (1. + self.players.len().saturating_sub(1) as f32 * cfg.extra_player))
            * (1.
                + 0.09
                    * if self.beta_campaign_rules() {
                        self.wave.saturating_sub(1) as f32 / 4.
                    } else {
                        (self.wave.saturating_sub(1) / 4) as f32
                    })
    }
    pub(super) fn spawn_profile(&mut self, idx: usize, point: [f32; 2]) {
        let t = &roster()[idx];
        let r = t.radius();
        let stage = (self.wave - 1) / 4;
        let party = self.players.len().clamp(1, 8) - 1;
        let scale = balance().scale[self.run.difficulty as usize][1];
        let hp = if t.boss {
            let table = if self.beta_campaign_rules() {
                &balance().beta_boss_hp
            } else {
                &balance().boss_hp
            };
            table[idx] * balance().boss_party_scale[party] * (1. + (stage / 9) as f32) * scale
        } else {
            self.mob_hp(t.hp)
        };
        self.next += 1;
        let live = self.beta4_combat();
        let mut motion = Motion {
            armor: profiles::armor(t.key),
            born_tick: self.tick,
            born_pos: point,
            teacher_phase: u8::from(t.boss),
            teacher_phase_tick: if t.boss { self.tick } else { 0 },
            ..Default::default()
        };
        if live {
            motion.brain.initialize_spawn(self.tick);
        }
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
            speed: if live {
                if t.boss {
                    t.spd * 1.18
                }
                // Firewall moves its defensive zone only when relocating.
                else if t.key == "nfirewall" {
                    68. * (1. + 0.025 * stage.min(12) as f32)
                } else {
                    t.spd * (0.90 + 0.025 * stage.min(12) as f32)
                }
            } else {
                t.spd * 0.72
            },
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
        if live && t.boss {
            self.journal
                .record(self.tick, "teacher_spawn", self.next, idx as u32, point, 1.);
        }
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
        let deployment_period = if self.beta4_combat() {
            let stage = (self.wave - 1) / 4;
            if stage == 0 && self.players.len() <= 2 || stage <= 1 && self.map_id != "campus" {
                // In the first two courses the two-sided and module-rich
                // maps need travel time between distinct fronts. Keep all
                // authored bodies; ramp to the same late density after II.
                HZ
            } else if stage <= 1 {
                HZ / 2
            } else {
                HZ / 4
            }
        } else if !self.beta_campaign_rules()
            && self.mode == Mode::Campaign
            && self.players.len() <= 4
            && self.wave <= 3
        {
            self.offline_opening_spawn_period
        } else if self.beta_campaign_rules() && self.live_small_party_count() && self.wave <= 3 {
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
            let live_limit = if self.beta4_combat() {
                let stage = ((self.wave - 1) / 4).min(12) as usize;
                // By late campaign support thousands concurrently without
                // discarding pending bodies or authored children. The cap,
                // never kills/despawns, is only a backpressure gate.
                256 + self.players.len().clamp(1, 8) * 72 + stage * 300
            } else {
                90 + self.players.len() * 30
            };
            if age >= approach && !self.run.pending.is_empty() && self.enemies.len() < live_limit {
                self.deploy();
            }
        }
        if age % HZ == 0 {
            let healers: Vec<_> = if self.enemies.iter().any(|e| e.hp > 0. && e.hp < e.max_hp) {
                self.enemies
                    .iter()
                    .filter(|e| e.role == "support")
                    .map(|e| (e.x, e.y))
                    .collect()
            } else {
                Vec::new()
            };
            let mut nearby = Spatial::default();
            if !healers.is_empty() {
                nearby.rebuild(&self.enemies);
            }
            for (x, y) in healers {
                let target = nearby
                    .nearby(x, y, 260.)
                    .filter(|&i| {
                        let e = &self.enemies[i];
                        e.hp < e.max_hp && (x - e.x).hypot(y - e.y) < 260.
                    })
                    .min_by(|&a, &b| {
                        let x = &self.enemies[a];
                        let y = &self.enemies[b];
                        (x.hp / x.max_hp)
                            .total_cmp(&(y.hp / y.max_hp))
                            .then(a.cmp(&b))
                    });
                if let Some(i) = target {
                    let e = &mut self.enemies[i];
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
        let live = self.beta4_combat();
        // Marked rooms may be separated from their targets by several
        // doors. Cache body-sized fields for travel between rooms only;
        // every teacher retains its own attack and close-combat movement.
        let route_teachers =
            self.beta_campaign_rules() && self.mode.campaign() && self.scenario.is_none();
        if route_teachers {
            let goals: Vec<_> = self
                .objectives
                .iter()
                .filter(|o| o.critical)
                .map(|o| [o.x, o.y])
                .collect();
            for e in self.enemies.iter().filter(|e| e.boss && e.hp > 0.) {
                self.teacher_flows
                    .entry(e.r.to_bits())
                    .or_insert_with(|| Flow::new(&self.map, e.r + 4., &goals));
            }
        }
        // act_mobs can kill a teacher (e.g. a Singularity detonation)
        // after the early combat cleanup. Leave accounting to the next
        // tick, but a dead actor must not execute another attack.
        for e in self.enemies.iter_mut().filter(|e| e.boss && e.hp > 0.) {
            let i = roster()[..9].iter().position(|t| t.key == e.art).unwrap();
            // Each teacher (including the second Endless teacher) has its
            // own spawn-relative clock and health-driven, irreversible phase.
            let age = if live {
                self.tick.saturating_sub(e.motion.born_tick).max(1)
            } else {
                age.max(1)
            };
            if live {
                let next = teacher_phase(e.hp, e.max_hp).max(e.motion.teacher_phase);
                if next > e.motion.teacher_phase {
                    e.motion.teacher_phase = next;
                    e.motion.teacher_phase_tick = self.tick;
                    self.journal.record(
                        self.tick,
                        "teacher_phase",
                        e.id,
                        i as u32,
                        [e.x, e.y],
                        next as f32,
                    );
                }
            }
            let level = e.motion.teacher_phase.max(1);
            let distance = |x: f32, y: f32| (e.x - x).hypot(e.y - y);
            let player = self
                .players
                .values()
                .filter(|p| {
                    p.online && p.hp > 0. && distance(p.x, p.y) < if live { 960. } else { 720. }
                })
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
            // The ram keeps a stable warning/dash cycle so that changing
            // phase can never shorten an already-visible telegraph.
            let movement_period = if live && i != 7 {
                2 * HZ + HZ / 2
            } else {
                3 * HZ
            };
            let phase = (age - 1) % movement_period;
            let cycle = (age - 1) / movement_period;
            // The profile can be selected in isolation, using the same cast
            // and world collision tests as the normal teacher rotation.
            let final_network = i == 6 && !e.motion.network_final && e.hp <= 0.2 * e.max_hp;
            let cast_family = match forced {
                Some(2) => self.tick == 1,
                Some(_) => false,
                None if live => {
                    if e.motion.teacher_clock.formation == 0 {
                        e.motion.teacher_clock.formation =
                            e.motion.born_tick.saturating_add(2 * HZ + 1);
                    }
                    let due = TeacherClock::due(
                        &mut e.motion.teacher_clock.formation,
                        self.tick,
                        teacher_period(12 * HZ, level),
                    );
                    if final_network {
                        e.motion.teacher_clock.formation =
                            self.tick + teacher_period(12 * HZ, level);
                    }
                    final_network || due
                }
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
                // In live play, the exam accelerates without compressing
                // an armed 0.5-second radial warning when a phase changes.
                // Historical F2 schedules remain the same.
                let cast = if live {
                    let clock = &mut e.motion.teacher_clock;
                    if clock.exam == 0 {
                        clock.exam = self.tick + HZ / 2;
                    }
                    let group = clock.exam_group;
                    let kind = (group * 3 + clock.exam_slot * 7) % 20;
                    if self.tick >= clock.exam.saturating_sub(HZ / 2)
                        && !clock.exam_warned
                        && exam::radial(kind)
                    {
                        // A discontinuous diagnostic jump is not a reason to
                        // launch a radial attack without a full warning.
                        clock.exam = self.tick + HZ / 2;
                        clock.exam_warned = true;
                        radial_warnings.push((e.id, e.x, e.y, e.r + R + 6.));
                    }
                    if self.tick >= clock.exam {
                        clock.exam_warned = false;
                        clock.exam_slot += 1;
                        let rest = if clock.exam_slot >= 5 + group % 3 {
                            clock.exam_group += 1;
                            clock.exam_slot = 0;
                            HZ / 3
                        } else {
                            0
                        };
                        clock.exam = self.tick + teacher_period(HZ, level).max(HZ / 2 + 4) + rest;
                        Some((kind, group))
                    } else {
                        None
                    }
                } else {
                    if forced.is_none()
                        && exam::schedule(age + HZ / 2).is_some_and(|(kind, _)| exam::radial(kind))
                    {
                        radial_warnings.push((e.id, e.x, e.y, e.r + R + 6.));
                    }
                    match forced {
                        Some(k) => (self.tick == 1).then_some((k, (age - 1) / (3 * HZ))),
                        None => exam::schedule(age),
                    }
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
            } else if (if live && i != 7 {
                let period = teacher_period(3 * HZ, level);
                TeacherClock::due(&mut e.motion.teacher_clock.zone, self.tick, period)
            } else {
                phase == 0
            }) && (forced.is_none() || forced == Some(0) && self.tick == 1)
            {
                e.motion.target = [tx, ty];
                e.motion.contacts.clear();
                if live {
                    self.journal.record(
                        self.tick,
                        "teacher_zone",
                        e.id,
                        i as u32,
                        [tx, ty],
                        level as f32,
                    );
                }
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
            let speed = e.speed
                * e.condition.mobility(self.tick)
                * if live { teacher_speed(level) } else { 1. };
            let mut travel = None;
            // Once the ram is warned, finish that fixed lane. A player
            // stepping behind a wall during the windup cannot cancel it or
            // send the teacher into a stop-start navigation loop.
            if route_teachers
                && !(live && i == 7 && phase > 0 && phase < 129 && e.motion.roll_ready)
            {
                let range = distance(tx, ty);
                // Test access to the target's stand-off ring, not the
                // player's center; a large body need not fit where the
                // much smaller hero is standing.
                let required = if live {
                    (range - e.r - 70.).max(0.)
                } else {
                    range
                };
                let blocked = self.map.beam_length([e.x, e.y], aim, range, e.r) + 1. < required;
                if blocked && range > e.r + 70. {
                    if let Some(flow) = self.teacher_flows.get(&e.r.to_bits()) {
                        travel = flow
                            .route([e.x, e.y])
                            .or_else(|| flow.rejoin([e.x, e.y]))
                            .map(|(_, p)| p)
                            .filter(|p| !live || distance(p[0], p[1]) > 0.5);
                    }
                }
            }
            if let Some([x, y]) = travel {
                if i == 7 {
                    e.motion.roll_ready = false;
                }
                let dx = x - e.x;
                let dy = y - e.y;
                let len = dx.hypot(dy);
                let v = speed.min(len * HZ as f32) / len.max(0.001);
                e.motion.velocity = [dx * v, dy * v];
            } else if i == 7 && !matches!(forced, Some(1 | 2)) {
                if phase == 0 {
                    e.motion.roll_ready = true;
                    if live {
                        let [x, y] = e.motion.target;
                        let a = (y - e.y).atan2(x - e.x);
                        let pos = [e.x, e.y];
                        if self.map.distance(pos, a, 350., e.r) < 160. {
                            // If the intended lane ends immediately in a
                            // wall, choose a real traversable lane BEFORE
                            // showing the next warning. Never turn during
                            // a damaging dash. The warning follows this lane.
                            let direction = if cycle % 2 == 0 { 1. } else { -1. };
                            let options = [1., -1., 2., -2., 3., -3., 4., -4., 5., -5., 6.];
                            let mut best = (a, 0.);
                            for k in options {
                                let angle = a + direction * k * std::f32::consts::PI / 6.;
                                let length = self.map.distance(pos, angle, 350., e.r);
                                if length > best.1 {
                                    best = (angle, length);
                                }
                                if length >= 240. {
                                    break;
                                }
                            }
                            if best.1 > 0. {
                                e.motion.target =
                                    [e.x + best.1 * best.0.cos(), e.y + best.1 * best.0.sin()];
                            }
                        }
                    }
                }
                let warned = !route_teachers || e.motion.roll_ready;
                if phase == 0 && forced.is_some() {
                    e.motion.target = [tx, ty];
                    e.motion.contacts.clear();
                }
                let windup = if live { 64 } else { 80 };
                if phase < windup && warned {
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
                if phase < windup || !warned {
                    e.motion.velocity = [0., 0.];
                }
                if phase == windup && warned {
                    let [x, y] = e.motion.target;
                    let a = (y - e.y).atan2(x - e.x);
                    let strike = if live {
                        600. * teacher_speed(level)
                    } else {
                        600.
                    };
                    e.motion.velocity = [a.cos() * strike, a.sin() * strike];
                    if live {
                        e.motion.roll_remaining = self.map.distance([e.x, e.y], a, 350., e.r);
                    }
                }
                if phase > windup + 36 {
                    for v in &mut e.motion.velocity {
                        *v *= 0.945;
                    }
                }
                // After its clearly warned ram, actively manoeuvre toward
                // the next target instead of spending the rest of a cycle
                // motionless. No additional ram damage in this recovery.
                if live && phase >= windup + 65 {
                    let turn = if cycle % 2 == 0 { 0.45 } else { -0.45 };
                    let a = aim + turn;
                    e.motion.velocity = [a.cos() * speed, a.sin() * speed];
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
                        3 => {
                            if live {
                                if cycle % 2 == 0 { 0.45 } else { -0.45 }
                            } else {
                                0.
                            }
                        }
                        4 => 2. * (age as f32 * 0.05).sin(),
                        5 => 0.25,
                        6 => -0.75,
                        _ => 1.5 * (age as f32 * 0.02).cos(),
                    }
                };
                let (approach, orbit) = if player.is_some() && cycle % 2 == 1 {
                    let f = phase as f32 / movement_period as f32;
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
            let [mut vx, mut vy] = e.motion.velocity;
            let active_ram = live
                && i == 7
                && travel.is_none()
                && e.motion.roll_ready
                && (64..129).contains(&phase);
            if active_ram {
                // Higher phase speed reaches the advertised endpoint sooner,
                // never makes a damaging overshoot outside the visible lane.
                let step = vx.hypot(vy) / HZ as f32;
                if step > 0. {
                    let factor = (e.motion.roll_remaining / step).clamp(0., 1.);
                    vx *= factor;
                    vy *= factor;
                }
            }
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
            if live && i == 7 && phase >= 129 && [e.x, e.y] == start {
                // Recovery is non-damaging manoeuvring. If its desired
                // vector hits a corner, take a legal tangent rather than
                // spend the entire preparation interval stuck in place.
                let step = speed / HZ as f32;
                let turn = if cycle % 2 == 0 { 1. } else { -1. };
                for k in [1., -1., 2., -2., 3., -3., 4.] {
                    let a = aim + turn * k * std::f32::consts::PI / 4.;
                    let nx = e.x + step * a.cos();
                    let ny = e.y + step * a.sin();
                    if self.map.free(nx, ny, e.r) {
                        e.x = nx;
                        e.y = ny;
                        break;
                    }
                }
            }
            let end = [e.x, e.y];
            if active_ram {
                e.motion.roll_remaining = (e.motion.roll_remaining
                    - (end[0] - start[0]).hypot(end[1] - start[1]))
                .max(0.);
            }
            if i == 7
                && travel.is_none()
                && (!route_teachers || e.motion.roll_ready)
                && (if live {
                    (64..129).contains(&phase)
                } else {
                    (80..145).contains(&phase)
                })
                && start != end
            {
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
                    None if live => {
                        if e.motion.teacher_clock.special == 0 {
                            e.motion.teacher_clock.special = e.motion.born_tick + 4 * HZ;
                        }
                        TeacherClock::due(
                            &mut e.motion.teacher_clock.special,
                            self.tick,
                            teacher_period(9 * HZ, level),
                        )
                    }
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
            let period = if live {
                teacher_period(balance().period[i], level).max(HZ / 2)
            } else {
                balance().period[i]
            };
            let period = e.condition.interval(self.tick, period);
            if matches!(forced, Some(0 | 2))
                || (if forced == Some(1) {
                    self.tick != 1
                } else if live {
                    !TeacherClock::due(&mut e.motion.teacher_clock.volley, self.tick, period)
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
            if live {
                self.journal.record(
                    self.tick,
                    "teacher_volley",
                    e.id,
                    i as u32,
                    [e.x, e.y],
                    count as f32,
                );
            }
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
                let speed = (140. + (i * 10 + j % 3 * 25) as f32)
                    * if live {
                        1. + 0.06 * f32::from(level - 1)
                    } else {
                        1.
                    };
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

#[cfg(test)]
mod beta4_tests {
    use super::*;
    use crate::game::tests::room;
    use std::collections::BTreeSet;

    fn evidence(name: &str, value: Value) {
        if let Some(dir) = std::env::var_os("FINISH_EVIDENCE") {
            let path = std::path::Path::new(&dir);
            std::fs::create_dir_all(path).unwrap();
            std::fs::write(
                path.join(name),
                serde_json::to_string_pretty(&value).unwrap() + "\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn beta4_population_growth_and_introductions_are_real() {
        let mut rows = vec![];
        for size in [1, 5, 8] {
            let mut g = room("campus", Mode::Campaign, size);
            g.run.difficulty = 1;
            let mut count = 0;
            for stage in 0..9 {
                for slot in 0..3 {
                    let wave = stage * 4 + slot + 1;
                    g.wave = wave as u32;
                    g.enemies.clear();
                    g.run.pending.clear();
                    g.plan_wave();
                    let roster_count =
                        g.run.pending.len() + g.enemies.iter().filter(|e| e.weight > 0).count();
                    assert!(roster_count > count, "{size}/{wave}");
                    count = roster_count;
                    let keys: BTreeSet<_> = g
                        .run
                        .pending
                        .iter()
                        .map(|&i| roster()[i].key)
                        .chain(g.enemies.iter().filter(|e| e.weight > 0).map(|e| e.art))
                        .collect();
                    for profile in roster().iter().filter(|t| !t.boss && t.fam == stage) {
                        assert!(
                            keys.contains(profile.key),
                            "profile {} missing in wave {wave}",
                            profile.key
                        );
                    }
                    rows.push(json!({"players":size,"wave":wave,"count":count,"distinct":keys.len(),"reptiloid_hp":g.mob_hp(26.),"damage_factor":g.intensity()}));
                }
            }
            assert!(count >= 900, "{size}: {count}");
            if size == 8 {
                assert!(count > 3000);
            }
        }
        evidence("beta4-wave-growth.json", json!(rows));
    }

    #[test]
    fn beta4_opening_spawns_are_continuous_without_dumping_whole_wave() {
        let mut g = room("campus", Mode::Campaign, 5);
        g.run.difficulty = 1;
        let mut rows = vec![];
        for wave in 1..=3 {
            g.wave = wave;
            g.tick = 0;
            g.wave_start = 0;
            g.enemies.clear();
            g.run.pending.clear();
            g.plan_wave();
            let total = g.run.remaining as usize;
            let initial = g.enemies.len();
            let mut roles = BTreeMap::new();
            for role in g
                .run
                .pending
                .iter()
                .map(|&i| roster()[i].role)
                .chain(g.enemies.iter().filter(|e| e.weight > 0).map(|e| e.role))
            {
                *roles.entry(role).or_insert(0usize) += 1;
            }
            assert!(roles["swarm"] * 3 > total, "wave {wave} roles {roles:?}");
            assert!(roles["elite"] * 5 < total, "wave {wave} roles {roles:?}");
            let mut pulses = 0;
            let mut previous = initial;
            for t in 1..=10 * HZ {
                g.tick = t;
                g.campaign_attacks();
                if g.enemies.len() != previous {
                    assert_eq!(t % (HZ / 2), 0);
                    assert!(g.enemies.len() - previous <= 3);
                    previous = g.enemies.len();
                    pulses += 1;
                }
            }
            assert_eq!(pulses, 20);
            assert_eq!(g.enemies.len(), 42);
            assert!(
                g.run.pending.len() >= 25,
                "wave {wave} dumped {total} bodies"
            );
            rows.push(json!({"wave":wave,"planned":total,"initial":initial,"after_10_seconds":g.enemies.len(),"pending":g.run.pending.len(),"pulses":pulses,"roles":roles}));
        }
        evidence("beta4-opening-pacing.json", json!(rows));
    }

    #[test]
    fn beta4_first_course_map_cadence_preserves_roster_and_gates() {
        let mut expected = None;
        let mut rows = vec![];
        for map in ["campus", "complex", "twin"] {
            let mut g = room(map, Mode::Campaign, 8);
            g.run.difficulty = 1;
            g.wave = 3;
            g.tick = 0;
            g.wave_start = 0;
            g.enemies.clear();
            g.run.pending.clear();
            g.plan_wave();
            let planned = g.run.remaining;
            if let Some(n) = expected {
                assert_eq!(planned, n);
            } else {
                expected = Some(planned);
            }
            for t in 1..=10 * HZ {
                g.tick = t;
                g.campaign_attacks();
            }
            let arrivals = g.enemies.iter().filter(|e| e.weight > 0).count();
            assert_eq!(arrivals + g.run.pending.len(), planned as usize);
            assert_eq!(arrivals, if map == "campus" { 63 } else { 22 });
            for e in &g.enemies {
                assert!(g.map.free(e.x, e.y, e.r));
                assert!(
                    g.map
                        .esp
                        .iter()
                        .any(|[x, y]| (x - e.x).hypot(y - e.y) <= 125.)
                );
            }
            rows.push(json!({"map":map,"planned":planned,"arrivals_10s":arrivals,"pending":g.run.pending.len()}));
        }
        evidence("beta4-opening-map-cadence.json", json!(rows));
    }

    #[test]
    fn beta4_fast_marked_gates_deploy_thousands_without_skipping_pending() {
        let mut g = room("campus", Mode::Campaign, 8);
        g.run.difficulty = 1;
        g.wave = 35;
        g.enemies.clear();
        g.run.pending.clear();
        g.plan_wave();
        let initial =
            (g.run.pending.len() + g.enemies.iter().filter(|e| e.weight > 0).count()) as u32;
        let mut samples = vec![];
        for tick in 1..=15 * HZ {
            g.tick = tick;
            g.campaign_attacks();
            if tick % HZ == 0 {
                samples.push(json!({"tick":tick,"live":g.enemies.len(),"pending":g.run.pending.len(),"remaining":g.run.remaining}));
            }
        }
        assert!(g.enemies.len() > 2000, "active {}", g.enemies.len());
        assert!(
            (g.enemies.iter().filter(|e| e.weight > 0).count() + g.run.pending.len()) as u32
                == initial
        );
        assert_eq!(
            g.run.remaining as usize,
            g.enemies.len() + g.run.pending.len()
        );
        for e in g.enemies.iter().filter(|e| e.weight > 0) {
            assert!(
                g.map
                    .esp
                    .iter()
                    .any(|[x, y]| (x - e.x).hypot(y - e.y) <= 125.)
            );
            assert!(
                g.objectives
                    .iter()
                    .all(|o| (o.x - e.x).hypot(o.y - e.y) >= o.r + e.r + 260.)
            );
            assert!(g.map.free(e.x, e.y, e.r));
            assert_eq!([e.x, e.y], e.motion.born_pos);
        }
        assert!(
            g.enemies
                .iter()
                .filter(|e| e.weight > 0)
                .map(|e| e.motion.born_tick)
                .collect::<BTreeSet<_>>()
                .len()
                >= 40
        );
        evidence(
            "beta4-deployment.json",
            json!({"initial_roster":initial,"samples":samples}),
        );
    }

    #[test]
    fn beta4_teacher_phases_accelerate_live_casts_and_keep_telegraphs() {
        let mut reports = vec![];
        let mut cue_reports = vec![];
        for i in 0..9 {
            let mut g = room("campus", Mode::Campaign, 5);
            g.run.difficulty = 1;
            g.wave = 4 * (i as u32 + 1);
            g.enemies.clear();
            g.run.pending.clear();
            g.plan_wave();
            let boss = &g.enemies[0];
            let id = boss.id;
            let hp = boss.max_hp;
            let spawn_point = [boss.x, boss.y];
            assert_eq!(boss.motion.teacher_phase, 1);
            assert!(
                g.journal
                    .events
                    .iter()
                    .any(|e| e.kind == "teacher_spawn" && e.actor == id)
            );
            let welcome = g.welcome(1);
            let player_points: Vec<_> = (0..64)
                .map(|j| {
                    let a = j as f32 * std::f32::consts::TAU / 64.;
                    [
                        spawn_point[0] + 300. * a.cos(),
                        spawn_point[1] + 300. * a.sin(),
                    ]
                })
                .filter(|p| g.map.free(p[0], p[1], R))
                .collect();
            assert!(!player_points.is_empty());
            for (j, p) in g.players.values_mut().enumerate() {
                p.spawn(player_points[j % player_points.len()]);
                p.max_hp = 100_000;
                p.hp = 100_000.;
            }
            let spawn = g.snapshot();
            let mut phases = vec![];
            let mut cast_counts = vec![];
            let mut previous = spawn_point;
            let mut warned_length = 0.;
            let mut dash_distance = 0.;
            let mut completed_rams = 0;
            let mut cue_checks = 0;
            let mut cue_kinds = BTreeSet::new();
            let mut cue_frame = None;
            let mut cue_examples = std::collections::BTreeMap::new();
            for (phase, ratio) in [1., 0.74, 0.44, 0.19].into_iter().enumerate() {
                let level = phase as u8 + 1;
                g.enemies.iter_mut().find(|e| e.id == id).unwrap().hp = hp * ratio;
                let mut distance = 0.;
                let mut casts = 0;
                let mut formations = 0;
                let mut zones = 0;
                let mut phase_frame = None;
                let mut action_frame = None;
                for k in 0..12 * HZ {
                    let due: Vec<_> = g
                        .boss_views()
                        .into_iter()
                        .find(|b| b.id == id)
                        .unwrap()
                        .casts
                        .into_iter()
                        .filter(|c| c.at == g.tick + 1)
                        .collect();
                    g.tick += 1;
                    g.journal.events.clear();
                    g.threats.retain(|t| t.end >= g.tick);
                    g.bullets.clear();
                    g.field.lines.clear();
                    g.campaign_attacks();
                    for cue in due {
                        let event = match cue.kind {
                            "volley" => "teacher_volley",
                            "zone" => "teacher_zone",
                            "formation" => "formation",
                            "special" => "teacher_j_cast",
                            "exam" => "exam_cast",
                            _ => panic!("unknown teacher cast cue"),
                        };
                        assert!(
                            g.journal
                                .events
                                .iter()
                                .any(|e| e.actor == id && e.tick == cue.at && e.kind == event),
                            "{} scheduled {} at {} missing",
                            roster()[i].key,
                            cue.kind,
                            cue.at
                        );
                        cue_checks += 1;
                        cue_kinds.insert(cue.kind);
                    }
                    if cue_frame.is_none()
                        && g.boss_views().iter().any(|b| {
                            b.id == id
                                && b.casts
                                    .iter()
                                    .any(|c| c.at - g.tick <= HZ && c.at - g.tick >= HZ / 4)
                        })
                    {
                        cue_frame = Some(g.snapshot());
                    }
                    if let Some(cue) = g
                        .boss_views()
                        .iter()
                        .find(|b| b.id == id)
                        .and_then(|b| b.casts.first())
                        .copied()
                    {
                        if cue.at - g.tick <= HZ
                            && cue.at - g.tick >= HZ / 4
                            && ((i == 0 && matches!(cue.kind, "zone" | "formation"))
                                || (i == 4 && cue.kind == "special"))
                            && !cue_examples.contains_key(cue.kind)
                        {
                            cue_examples.insert(cue.kind, g.snapshot());
                        }
                    }
                    let boss = g.enemies.iter().find(|e| e.id == id).unwrap();
                    assert!(g.map.free(boss.x, boss.y, boss.r));
                    assert_eq!(boss.motion.teacher_phase, level);
                    if k == 0 {
                        if level > 1 {
                            assert_eq!(boss.motion.teacher_phase_tick, g.tick);
                            assert!(g.journal.events.iter().any(|e| e.kind == "teacher_phase"
                                && e.actor == id
                                && e.amount == level as f32));
                        }
                        phase_frame = Some(g.snapshot());
                    }
                    let travelled = (previous[0] - boss.x).hypot(previous[1] - boss.y);
                    distance += travelled;
                    if i == 7 {
                        let lane =
                            (g.tick.saturating_sub(boss.motion.born_tick).max(1) - 1) % (3 * HZ);
                        if lane == 0 {
                            warned_length = 0.;
                            dash_distance = 0.;
                        }
                        if let Some(line) = g
                            .field
                            .lines
                            .iter()
                            .find(|l| l.kind == "roll" && l.source == Some(id))
                        {
                            warned_length =
                                (line.end[0] - line.start[0]).hypot(line.end[1] - line.start[1]);
                        }
                        if boss.motion.roll_ready && (64..129).contains(&lane) {
                            dash_distance += travelled;
                            assert!(
                                dash_distance <= warned_length + 0.2,
                                "ram exceeded warning: {dash_distance}/{warned_length}"
                            );
                        }
                        if lane == 128 && dash_distance > 100. {
                            completed_rams += 1;
                        }
                    }
                    previous = [boss.x, boss.y];
                    for e in g.journal.events.iter().filter(|e| e.actor == id) {
                        if e.kind == "teacher_volley" || e.kind == "exam_cast" {
                            casts += 1;
                            if e.kind == "exam_cast" && exam::radial(e.target) {
                                assert!(g.threats.iter().any(|t| t.source == id
                                    && t.follow_source
                                    && t.active == g.tick));
                            }
                        }
                        if e.kind == "formation" {
                            formations += 1;
                        }
                        if e.kind == "teacher_zone" {
                            zones += 1;
                        }
                    }
                    if action_frame.is_none() && g.bullets.iter().any(|b| b.owner == id) {
                        action_frame = Some(g.snapshot());
                    }
                    // Isolate scheduler/geometry from child DPS, never edit a
                    // teacher's movement or timer. Full live campaign tests
                    // cover actual combat alongside this targeted witness.
                    g.enemies.retain(|e| e.id == id);
                }
                assert!(casts >= 6, "{} phase {level}: {casts}", roster()[i].key);
                assert!(
                    distance > 100.,
                    "{} phase {level}: {distance}",
                    roster()[i].key
                );
                if i < 8 {
                    assert!(formations > 0);
                    assert!(zones > 0);
                }
                cast_counts.push(casts);
                phases.push(json!({"phase":level,"health_ratio":ratio,"casts":casts,"formations":formations,"zones":zones,"movement_distance":distance,"phase_frame":phase_frame,"action_frame":action_frame}));
            }
            if i == 7 {
                assert!(completed_rams > 0, "no real long ram completed");
            }
            assert!(
                cast_counts[3] > cast_counts[0],
                "{} counts {cast_counts:?}",
                roster()[i].key
            );
            assert!(cue_checks > 0);
            assert_eq!(cue_kinds.contains("exam"), i == 8);
            assert_eq!(cue_kinds.contains("volley"), i != 8);
            assert_eq!(cue_kinds.contains("zone"), i < 7);
            assert_eq!(cue_kinds.contains("formation"), i < 8);
            assert_eq!(cue_kinds.contains("special"), i == 4);
            if i == 0 {
                assert!(
                    cue_examples.contains_key("zone") && cue_examples.contains_key("formation")
                );
            }
            if i == 4 {
                assert!(cue_examples.contains_key("special"));
            }
            cue_reports.push(json!({"teacher":roster()[i].key,"welcome":welcome,"frame":cue_frame.unwrap(),"examples":cue_examples,"validated_due":cue_checks,"kinds":cue_kinds}));
            // Healing must not rewind an already-announced phase.
            g.enemies[0].hp = hp;
            g.tick += 1;
            g.campaign_attacks();
            assert_eq!(g.enemies[0].motion.teacher_phase, 4);
            g.enemies[0].hp = 0.;
            g.split_mobs();
            assert!(
                g.journal
                    .events
                    .iter()
                    .any(|e| e.kind == "teacher_defeat" && e.actor == id)
            );
            g.enemies.retain(|e| e.hp > 0.);
            g.threats.retain(|t| t.source != id);
            reports.push(json!({"teacher":roster()[i].key,"welcome":welcome,"spawn":spawn,"phases":phases,"defeat":g.snapshot()}));
        }
        evidence("live-teacher.json", json!({"teachers":reports}));
        evidence("live-teacher-cues.json", json!({"teachers":cue_reports}));
    }

    #[test]
    fn beta4_stranded_specialists_advance_instead_of_waiting_at_gates() {
        let mut g = room("campus", Mode::Campaign, 5);
        g.wave = 35;
        g.run.pending.clear();
        let start = g.map.esp[0];
        for key in ["scheduler", "admin", "nfirewall", "function", "singularity"] {
            g.enemies.clear();
            g.field.lines.clear();
            g.tick = 0;
            for p in g.players.values_mut() {
                p.online = false;
            }
            let i = roster().iter().position(|t| t.key == key).unwrap();
            g.spawn_profile(i, start);
            let id = g.enemies[0].id;
            for tick in 1..=5 * HZ {
                g.tick = tick;
                g.act_mobs();
                g.enemies.retain(|e| e.id == id);
                g.field.lines.clear();
            }
            let e = &g.enemies[0];
            assert!(g.map.free(e.x, e.y, e.r));
            assert!(
                (e.x - start[0]).hypot(e.y - start[1]) > 100.,
                "{key} stayed near gate: {},{}",
                e.x,
                e.y
            );
        }
    }

    /// The Campus eight-player survey reached wave 29 but two support-only
    /// clusters never left the upper gates. Reproduce observed coordinates
    /// and roles, not an invented empty map or forced attack profile.
    #[test]
    fn beta4_residual_support_clusters_leave_marked_gates() {
        let mut g = room("campus", Mode::Campaign, 8);
        g.wave = 29;
        g.wave_start = g.tick;
        g.run.pending.clear();
        g.enemies.clear();
        let sites = [
            ("admin", [694., 396.]),
            ("parasite", [697., 396.]),
            ("amplifier", [714., 561.]),
            ("homework", [703., 466.]),
            ("nfirewall", [745., 471.]),
            ("scheduler", [726., 525.]),
            ("admin", [730., 412.]),
            ("parasite", [730., 412.]),
            ("amplifier", [558., 417.]),
            ("amplifier", [535., 534.]),
            ("admin", [3005., 606.]),
            ("parasite", [3005., 606.]),
            ("amplifier", [3005., 606.]),
            ("homework", [3002., 575.]),
            ("nfirewall", [3005., 606.]),
            ("scheduler", [3072., 564.]),
            ("admin", [3005., 606.]),
            ("parasite", [3005., 606.]),
            ("amplifier", [2986., 449.]),
            ("amplifier", [3005., 606.]),
        ];
        let goal = g.center();
        let distance = |x: f32, y: f32| (x - goal[0]).hypot(y - goal[1]);
        let mut observed = std::collections::BTreeMap::new();
        let mut modules = Vec::new();
        for (key, point) in sites {
            let i = roster().iter().position(|t| t.key == key).unwrap();
            assert!(g.map.free(point[0], point[1], roster()[i].radius()));
            g.spawn_profile(i, point);
            let e = g.enemies.last().unwrap();
            observed.insert(e.id, (e.art, distance(e.x, e.y), distance(e.x, e.y)));
            if key == "admin" {
                modules.push(("dspmodule", e.id, point, 1));
            }
        }
        g.children(modules);
        g.run.remaining = g.enemies.len() as u32;
        for o in &mut g.objectives {
            o.max_hp = 100_000.;
            o.hp = o.max_hp;
        }
        // Idle durable players at the actual base, as in the old survey.
        // No talent, enemy route, speed, position or support effect is
        // altered after spawn. Whole normal game ticks, including heals,
        // modules, shield pulses, parasite feeding, deaths and accounting.
        let mut timeline = vec![];
        let mut effects = std::collections::BTreeSet::new();
        let mut shield_active = false;
        let mut parasite_feeds = 0;
        for _ in 1..=60 * HZ {
            for p in g.players.values_mut() {
                p.max_hp = 100_000;
                p.hp = p.max_hp as f32;
            }
            for o in &mut g.objectives {
                o.hp = o.max_hp;
            }
            g.step();
            effects.extend(g.field.lines.iter().map(|l| l.kind));
            shield_active |= g.enemies.iter().any(|e| e.protection.total_shield() > 0.);
            for e in g.journal.events.iter().filter(|e| {
                e.tick == g.tick
                    && e.kind == "enemy_hit"
                    && observed.get(&e.actor).is_some_and(|v| v.0 == "parasite")
            }) {
                if let Some(host) = observed.get(&e.target) {
                    assert_ne!(host.0, "parasite", "mutual parasite feeding cycle");
                    parasite_feeds += 1;
                }
            }
            for e in &g.enemies {
                assert!(g.map.free(e.x, e.y, e.r), "{} at {},{}", e.art, e.x, e.y);
                if let Some(row) = observed.get_mut(&e.id) {
                    row.2 = row.2.min(distance(e.x, e.y));
                }
            }
            if g.tick % (10 * HZ) == 0 {
                timeline.push(json!({"tick":g.tick,"alive":g.enemies.len(),"near_base":observed.values().filter(|r|r.2<=900.).count(),"progressed":observed.values().filter(|r|r.1-r.2>500.).count()}));
            }
            if g.phase != "practice" {
                break;
            }
        }
        let stranded:Vec<_>=g.enemies.iter().filter_map(|e|observed.get(&e.id).and_then(|r|(r.1-r.2<500.).then_some(json!({"id":e.id,"art":e.art,"pos":[e.x,e.y],"initial_distance":r.1,"closest":r.2})))).collect();
        let reached = observed.values().filter(|r| r.2 <= 900.).count();
        let result = json!({"wave":29,"initial_profiles":observed.len(),"reached_combat_radius":reached,"stranded":stranded,"timeline":timeline,"observed_effects":effects,"module_shield_active":shield_active,"parasite_feeds_on_other_supports":parasite_feeds});
        println!("{result}");
        evidence("beta4-residual-support.json", result);
        assert!(stranded.is_empty(), "stranded support bodies: {stranded:?}");
        assert_eq!(
            reached,
            observed.len(),
            "not every initial support moved within combat radius"
        );
        assert!(shield_active && parasite_feeds > 0);
        for kind in [
            "dsp_parasite",
            "dsp_amplifier_link",
            "homework_link",
            "scheduler_link",
            "network_firewall",
        ] {
            assert!(effects.contains(kind), "support effect {kind} disappeared");
        }
    }

    #[test]
    fn beta4_orphan_amplifiers_advance_and_parasite_still_feeds() {
        let mut g = room("campus", Mode::Campaign, 5);
        g.wave = 29;
        g.run.pending.clear();
        g.enemies.clear();
        let start = g.map.esp[1];
        let index = |key| roster().iter().position(|t| t.key == key).unwrap();
        for (key, offset) in [("amplifier", -20.), ("amplifier", 20.), ("parasite", 0.)] {
            g.spawn_profile(index(key), [start[0] + offset, start[1]]);
        }
        let parasite = g.enemies[2].id;
        let mut fed = false;
        for tick in 1..=30 * HZ {
            g.tick = tick;
            g.act_mobs();
            fed |= g
                .journal
                .events
                .iter()
                .any(|e| e.kind == "enemy_hit" && e.actor == parasite && e.amount > 0.);
            g.field.lines.clear();
            g.bullets.clear();
            if g.enemies.iter().any(|e| e.hp <= 0.) {
                break;
            }
        }
        // The two independent amplifiers move even with only their follower
        // nearby. The parasite still drains a real supportive ally.
        assert!(fed);
        assert!(
            g.enemies
                .iter()
                .all(|e| (e.x - start[0]).hypot(e.y - start[1]) > 500.),
            "orphan group remained at its gate"
        );
    }

    /// A separate release-only stress witness uses actual B4 planned mobs,
    /// every base class and normal movement/attacks. Durable endpoints are
    /// artificial only to keep the load observable; no enemy AI, spell or
    /// snapshot is removed. Not a physical performance claim or a DPS test.
    #[test]
    #[ignore = "mixed live campaign stress and packet measurement"]
    fn beta4_mixed_live_roster_stress() {
        use std::time::Instant;
        assert!(!cfg!(debug_assertions));
        let wave = std::env::var("SESSION_MIX_WAVE")
            .ok()
            .map(|v| v.parse::<u32>().unwrap())
            .unwrap_or(35);
        assert!(matches!(wave, 31 | 35));
        let seconds = std::env::var("SESSION_MIX_SECONDS")
            .ok()
            .map(|v| v.parse::<u32>().unwrap())
            .unwrap_or(30);
        assert!((18..=120).contains(&seconds));
        let mut g = room("campus", Mode::Campaign, 8);
        g.wave = wave;
        g.wave_start = g.tick;
        g.run.difficulty = 1;
        g.enemies.clear();
        g.run.pending.clear();
        g.plan_wave();
        let initial = g.run.remaining;
        let mut stream = crate::game::stream::Stream::default();
        stream.front_tables = true;
        stream.binary_front_rows = true;
        stream.binary_aftershocks = true;
        stream.binary_full_shots = true;
        stream.binary_full_fronts = true;
        stream.binary_moving = std::env::var("PROFILE_BINARY_MOVING").as_deref() != Ok("0");
        stream.binary_lines = std::env::var("PROFILE_BINARY_LINES").as_deref() != Ok("0");
        stream.binary_enemies = std::env::var("PROFILE_BINARY_ENEMIES").as_deref() != Ok("0");
        stream.binary_xor_moving = std::env::var("PROFILE_BINARY_XOR").as_deref() != Ok("0");
        stream.binary_events = std::env::var("PROFILE_BINARY_EVENTS").as_deref() != Ok("0");
        let mut last = None;
        let mut total_bytes = 0;
        let mut high_bytes = 0;
        let mut high_frames = 0;
        let mut steps = vec![];
        let mut complete = vec![];
        let mut high_steps = vec![];
        let mut high_complete = vec![];
        let mut timeline = vec![];
        let mut kinds = BTreeSet::new();
        let mut peak_enemies = 0;
        let mut peak_bullets = 0;
        let mut peak_lines = 0;
        let mut field_samples = vec![];
        // Optional inspection artifacts: exact authoritative full packets,
        // plus a small actual event/threat trajectory for audio analysis.
        // Sampling and serialization are outside all step timing.
        let capture = std::env::var_os("SESSION_CAPTURE_COMBAT_FRAME").is_some();
        let verify_warning_index = std::env::var_os("SESSION_VERIFY_WARNING_INDEX").is_some();
        let event_witness = std::env::var_os("SESSION_EVENT_WITNESS").is_some();
        let mut witness_plain = crate::game::stream::Stream::default();
        let mut witness_packed = crate::game::stream::Stream::default();
        witness_packed.binary_events = true;
        let mut witness_last = None;

        let mut warning_checks = 0u64;
        let mut linear_comparisons = 0u64;
        let mut indexed_comparisons = 0u64;
        let mut warning_lookup_batches = vec![];
        let mut best_hits = (0usize, Value::Null);
        let mut best_warnings = (0usize, Value::Null);
        let mut audio_frames = vec![];
        let wall = Instant::now();
        for tick in 1..=seconds * HZ {
            // The host would otherwise lose before the entire planned wave
            // reaches the field without a strong late build. Refill outside
            // timing, but let each hit and all unit interactions execute.
            for o in &mut g.objectives {
                o.max_hp = 100_000_000.;
                o.hp = o.max_hp;
            }
            for p in g.players.values_mut() {
                p.max_hp = 100_000;
                p.hp = p.max_hp as f32;
                p.fire = true;
                p.last_input = g.tick;
                let a = tick as f32 * 0.019 + p.id as f32 * 0.7;
                p.dir = [0.5 * a.cos(), 0.5 * a.sin()];
                p.control.aim = a;
                if p.class != Some(4) {
                    p.angle = a;
                }
                p.control.cursor = 170.;
                p.secondary = tick % (2 * HZ) == p.id;
                p.control.press = p.secondary;
                p.shift = tick % (5 * HZ) == p.id;
            }
            let clock = Instant::now();
            g.step();
            let step = clock.elapsed().as_secs_f64() * 1e6;
            let high = g.enemies.len() >= 2000;
            if g.snapshot_due() {
                let frame = stream.publish(&g, last.is_some());
                let packet = frame.wire(last, true);
                assert!(!packet.is_empty());
                let bytes = std::hint::black_box(packet).len();
                total_bytes += bytes;
                if high {
                    high_bytes += bytes;
                    high_frames += 1;
                }
                last = Some(frame.id);
            }
            let full = clock.elapsed().as_secs_f64() * 1e6;
            steps.push(step);
            complete.push(full);
            if high {
                high_steps.push(step);
                high_complete.push(full);
            }
            peak_enemies = peak_enemies.max(g.enemies.len());
            peak_bullets = peak_bullets.max(g.bullets.len());
            peak_lines = peak_lines.max(g.field.lines.len());
            if verify_warning_index && tick % (HZ / 4) == 0 {
                assert!(g.enemies.windows(2).all(|w| w[0].id < w[1].id));
                for t in &g.threats {
                    let linear = g.enemies.iter().any(|e| {
                        linear_comparisons += 1;
                        e.id == t.source && e.hp > 0.
                    });
                    let indexed = g
                        .enemies
                        .binary_search_by_key(&t.source, |e| {
                            indexed_comparisons += 1;
                            e.id
                        })
                        .is_ok_and(|i| g.enemies[i].hp > 0.);
                    assert_eq!(linear, indexed, "source {}", t.source);
                    warning_checks += 1;
                }
                if !g.threats.is_empty() {
                    let mut linear_us = vec![];
                    let mut indexed_us = vec![];
                    let mut found = None;
                    // Isolate the membership stage on each actual sampled
                    // game state, ABBA to reduce cache/order bias. Neither
                    // variant mutates the state or counts toward step timing.
                    for indexed in [false, true, true, false] {
                        let now = Instant::now();
                        let enemies = std::hint::black_box(&g.enemies);
                        let threats = std::hint::black_box(&g.threats);
                        let found_now = if indexed {
                            threats
                                .iter()
                                .filter(|t| {
                                    enemies
                                        .binary_search_by_key(&t.source, |e| e.id)
                                        .is_ok_and(|i| enemies[i].hp > 0.)
                                })
                                .count()
                        } else {
                            threats
                                .iter()
                                .filter(|t| enemies.iter().any(|e| e.id == t.source && e.hp > 0.))
                                .count()
                        };
                        std::hint::black_box(found_now);
                        let us = now.elapsed().as_secs_f64() * 1e6;
                        if let Some(before) = found {
                            assert_eq!(found_now, before);
                        }
                        found = Some(found_now);
                        if indexed {
                            indexed_us.push(us);
                        } else {
                            linear_us.push(us);
                        }
                    }
                    warning_lookup_batches.push(json!({"tick":tick,"enemies":g.enemies.len(),
                        "warnings":g.threats.len(),"linear_us":linear_us,"indexed_us":indexed_us}));
                }
            }
            if event_witness && (25 * HZ..=25 * HZ + 4).contains(&tick) && g.snapshot_due() {
                let plain = witness_plain.encode(&g);
                let packed = witness_packed.encode(&g);
                let raw_plain = plain.wire(witness_last, false);
                let raw_packed = packed.wire(witness_last, false);
                let dir = std::env::var_os("FINISH_EVIDENCE").expect("event evidence directory");
                let dir = std::path::Path::new(&dir);
                let kind = if witness_last.is_none() {
                    "full"
                } else {
                    "delta"
                };
                assert_eq!(raw_packed[0], 14, "dense event witness");
                assert_eq!(plain.id, packed.id);
                std::fs::write(
                    dir.join(format!("actual-event-{wave}-{kind}-plain.bin")),
                    raw_plain,
                )
                .unwrap();
                std::fs::write(
                    dir.join(format!("actual-event-{wave}-{kind}-packed.bin")),
                    raw_packed,
                )
                .unwrap();
                witness_last = Some(plain.id);
            }
            if capture && high && tick % (HZ / 4) == 0 {
                let events: Vec<_> = g
                    .journal
                    .events
                    .iter()
                    .filter(|e| g.tick - e.tick <= HZ / 2)
                    .collect();
                let warnings = events.iter().filter(|e| e.kind == "telegraph").count();
                // Pick an actual player with the largest visible cluster of
                // real positive enemy-hit events; never relocate the camera.
                let (viewer, hits) = g
                    .players
                    .values()
                    .map(|p| {
                        let n = events
                            .iter()
                            .filter(|e| {
                                e.kind == "enemy_hit"
                                    && e.amount > 0.
                                    && (e.x - p.x).abs() < 750.
                                    && (e.y - p.y).abs() < 450.
                            })
                            .count();
                        (p.id, n)
                    })
                    .max_by_key(|v| v.1)
                    .unwrap();
                if hits > best_hits.0 || warnings > best_warnings.0 {
                    let frame: Value = serde_json::from_slice(&g.full_packet(1)).unwrap();
                    if hits > best_hits.0 {
                        best_hits = (
                            hits,
                            json!({"viewer":viewer,"welcome":g.welcome(viewer),"frame":frame,"local_hits":hits,"telegraphs":warnings}),
                        );
                    }
                    if warnings > best_warnings.0 {
                        best_warnings = (
                            warnings,
                            json!({"viewer":1,"welcome":g.welcome(1),"frame":frame,"telegraphs":warnings}),
                        );
                    }
                }
                audio_frames.push(json!({"session":g.session,"tick":g.tick,"phase":g.phase,"events":events,
                    "threats":g.threats,"objectives":g.objectives,"objective_risks":g.objective_risks(),"pings":g.pings,"messages":g.messages,
                    "players":g.players.values().map(|p|json!({"id":p.id,"class":p.class,"x":p.x,"y":p.y,"hp":p.hp,"online":p.online})).collect::<Vec<_>>()}));
            }
            if tick % HZ == 0 {
                if std::env::var_os("SESSION_PROFILE_FIELDS").is_some() {
                    let full = g.full_packet_wire(1, true, true, true, false, false, false);
                    let lines = std::mem::take(&mut g.field.lines);
                    let without = g.full_packet_wire(1, true, true, true, false, false, false);
                    let row = json!({"tick":tick,"line_count":lines.len(),
                        "line_json":serde_json::to_vec(&lines).unwrap().len(),
                        "full_packed":lz4_flex::block::compress(&full).len(),
                        "without_lines_packed":lz4_flex::block::compress(&without).len()});
                    g.field.lines = lines;
                    field_samples.push(row);
                }
                kinds.extend(g.enemies.iter().map(|e| e.art));
                let row = json!({"tick":tick,"active":g.enemies.len(),"planned_pending":g.run.pending.len(),"bullets":g.bullets.len(),"lines":g.field.lines.len(),"kinds":kinds.len(),"phase":g.phase});
                println!("{row}");
                timeline.push(row);
            }
            assert_eq!(g.phase, "practice");
        }
        assert!(peak_enemies >= 2000, "peak {peak_enemies}");
        assert!(!high_steps.is_empty());
        assert!(kinds.len() >= 35, "only {} profiles", kinds.len());
        let stats = |mut x: Vec<f64>| {
            x.sort_by(f64::total_cmp);
            let n = x.len();
            let at = |p: usize| x[(n * p).div_ceil(100) - 1];
            json!({"samples":n,"mean_us":x.iter().sum::<f64>()/n as f64,"p50_us":at(50),"p95_us":at(95),"p99_us":at(99),"max_us":x[n-1],"above_tick_budget":x.iter().filter(|&&v|v>1e6/HZ as f64).count()})
        };
        let high_seconds = high_steps.len() as f64 / HZ as f64;
        let result = json!({"map":"campus","wave":wave,"difficulty":1,"players":8,"initial_roster_remaining_including_children":initial,"seconds_simulated":seconds,"seconds_wall":wall.elapsed().as_secs_f64(),"peak_enemies":peak_enemies,"peak_bullets":peak_bullets,"peak_lines":peak_lines,"distinct_profiles":kinds,"payload_bytes_per_client_simulated_second":total_bytes as f64/seconds as f64,"high_payload_bytes_per_simulated_second":high_bytes as f64/high_seconds,"high_frames":high_frames,"binary_moving":stream.binary_moving,"binary_lines":stream.binary_lines,"binary_enemies":stream.binary_enemies,"binary_xor_moving":stream.binary_xor_moving,"binary_events":stream.binary_events,"step":stats(steps),"step_plus_packet":stats(complete),"high_step":stats(high_steps),"high_step_plus_packet":stats(high_complete),"timeline":timeline,"field_samples":field_samples});
        println!("{}", serde_json::to_string(&result).unwrap());
        evidence(&format!("beta4-mixed-wave{wave}.json"), result);
        if verify_warning_index {
            assert!(warning_checks > 0 && indexed_comparisons < linear_comparisons);
            evidence(
                &format!("warning-index-wave{wave}.json"),
                json!({
                    "sample_period_ticks":HZ/4,"warning_checks":warning_checks,
                    "linear_comparisons":linear_comparisons,"indexed_comparisons":indexed_comparisons,
                    "lookup_batches":warning_lookup_batches,
                    "note":"actual seeded game state, comparison and isolated ABBA membership measurements outside step timing"
                }),
            );
        }
        if capture {
            assert!(best_hits.0 > 0 && best_warnings.0 > 0 && !audio_frames.is_empty());
            evidence(
                &format!("beta5-mixed-combat-wave{wave}.json"),
                json!({
                "note":"Actual seeded eight-class combat; durable objective/player HP artificially refilled; not normal survival or hardware benchmark",
                "wave":wave,"hits":best_hits.1,"warnings":best_warnings.1,"audio_projection":audio_frames}),
            );
        }
    }
}
