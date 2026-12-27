//! Host-only sandbox. Reuse campaign profiles and combat.
use super::*;
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub map: String,
    pub enemy: String,
    pub count: u32,
    pub wave: u32,
    pub difficulty: u8,
    pub seed: u32,
    pub point: Option<[f32; 2]>,
    pub hp: Option<f32>,
    pub armor: Option<f32>,
    pub shield: Option<f32>,
    #[serde(default)]
    pub phase: u32,
    pub attack: Option<u32>,
    #[serde(default)]
    pub trace: bool,
    #[serde(default)]
    pub stationary: bool,
}
impl Game {
    /// Remaining wave counters for offline calibration. Pending enemies are
    /// intentionally absent from packets sent to players.
    pub fn offline_enemy_census(&self) -> (usize, usize, u32) {
        (
            self.enemies.len(),
            self.run.pending.len(),
            self.run.remaining,
        )
    }

    /// Set a campaign seed for the offline survey. The game protocol has no
    /// command for this; a normal server always retains its standard seed.
    pub fn set_offline_campaign_seed(&mut self, seed: u64) -> Result<()> {
        if self.phase != "lobby" {
            return Err("in_progress");
        }
        self.offline_seed = seed;
        self.offline_calibration = true;
        Ok(())
    }

    /// Reproduce the current network-server campaign rules with an explicit
    /// deterministic seed. Older calibration controls remain available.
    pub fn set_offline_beta_rules(&mut self, enabled: bool) -> Result<()> {
        if !self.offline_calibration || self.phase != "lobby" {
            return Err("not_offline_lobby");
        }
        self.offline_beta_rules = enabled;
        Ok(())
    }

    /// Offline small-party comparison: space the first three ordinary
    /// deployments without changing the planned roster, health or rewards.
    /// The network server never sets the offline calibration flag.
    pub fn set_offline_opening_spawn_period(&mut self, ticks: u32) -> Result<()> {
        if !self.offline_calibration || self.phase != "lobby" {
            return Err("not_offline_lobby");
        }
        if ![HZ, HZ * 3 / 2, HZ * 2].contains(&ticks) {
            return Err("invalid_period");
        }
        self.offline_opening_spawn_period = ticks;
        Ok(())
    }

    /// Comparison only; the live campaign keeps its current roster until
    /// small-party pressure and full-run cadence have been measured.
    pub fn set_offline_opening_party_count(&mut self, enabled: bool) -> Result<()> {
        if !self.offline_calibration || self.phase != "lobby" {
            return Err("not_offline_lobby");
        }
        self.offline_opening_party_count = enabled;
        Ok(())
    }

    /// Compare the same fixed party-size count factor on later ordinary
    /// stages. The network server never sets this experimental flag.
    pub fn set_offline_party_count_all(&mut self, enabled: bool) -> Result<()> {
        if !self.offline_calibration || self.phase != "lobby" {
            return Err("not_offline_lobby");
        }
        self.offline_party_count_all = enabled;
        Ok(())
    }

    /// Optional fixed Twin solo lane pacing, never exposed by the protocol.
    pub fn set_offline_twin_solo_lane(&mut self, variant: u8) -> Result<()> {
        if !self.offline_calibration || self.phase != "lobby" {
            return Err("not_offline_lobby");
        }
        if variant > 3 {
            return Err("invalid_variant");
        }
        self.offline_twin_solo_lane = variant;
        Ok(())
    }

    /// Optional exact objective-hit accounting for the offline campaign survey.
    /// Sources are recorded at creation, not reconstructed from sampled frames.
    pub fn start_offline_objective_trace(&mut self) {
        self.journal.offline_objectives = Some(ObjectiveJournal {
            actors: self.enemies.iter().map(|e| (e.id, e.art)).collect(),
            rows: Vec::new(),
        });
    }

    pub fn drain_offline_objective_trace(&mut self) -> Vec<Value> {
        self.journal
            .offline_objectives
            .as_mut()
            .map_or_else(Vec::new, |trace| std::mem::take(&mut trace.rows))
    }

    /// Engine-only diagnostics for the offline campaign example; not a network command.
    pub fn start_offline_combat_trace(&mut self) {
        self.journal.trace = Some(Default::default());
        self.journal.offline_buildings = Some(Default::default());
        self.journal.dropped = 0;
    }

    /// Drain the private trace without changing snapshots, RNG, or combat state.
    pub fn drain_offline_combat_trace(&mut self) -> (u64, Vec<Value>) {
        let dropped = std::mem::take(&mut self.journal.dropped);
        let rows = self
            .journal
            .trace
            .as_mut()
            .map_or_else(Vec::new, |rows| rows.drain(..).collect());
        (dropped, rows)
    }

    pub fn offline_talent_levels(&self) -> Value {
        json!(
            self.players
                .values()
                .map(|p| json!({"id":p.id,"levels":p.levels}))
                .collect::<Vec<_>>()
        )
    }
    /// Test a fixed starting HP candidate in the offline campaign example.
    /// No client command exposes this method, and a live server has no
    /// explicit offline calibration flag. Only the untouched examiner can
    /// be changed; the experiment does not adapt to damage or player builds.
    pub fn offline_exam_fixed_health(&mut self, multiplier: u32) -> Option<Value> {
        if !self.offline_calibration
            || self.mode != Mode::Campaign
            || self.phase != "practice"
            || self.wave != 36
            || self.tick != self.wave_start
            || ![1, 4, 8, 16, 32].contains(&multiplier)
        {
            return None;
        }
        let e = self
            .enemies
            .iter_mut()
            .find(|e| e.art == "chistoe_zlo" && e.hp > 0. && e.hp == e.max_hp)?;
        let original = e.max_hp;
        e.max_hp *= multiplier as f32;
        e.hp = e.max_hp;
        Some(json!({
            "multiplier": multiplier, "boss": e.id, "tick": self.tick,
            "original_hp": original, "candidate_hp": e.max_hp,
        }))
    }

    /// Remove only the naturally learned mutation broadening legend at
    /// exam opening, for a paired offline comparison. No network command.
    pub fn offline_exam_disable_mutation_broadening(&mut self) -> Option<Value> {
        if !self.offline_calibration
            || self.mode != Mode::Campaign
            || self.phase != "practice"
            || self.wave != 36
            || self.tick != self.wave_start
        {
            return None;
        }
        let p = self.players.values_mut().find(|p| p.class == Some(7))?;
        let key = "patcher.boss.014";
        let natural = p.level(key);
        p.levels.remove(key);
        p.refresh_build();
        Some(json!({"player":p.id,"key":key,"natural_level":natural,"active_level":0}))
    }

    /// Diagnostic only: isolate the offensive contribution of positive
    /// mutations already earned before IX. Subsequent mutations remain real.
    /// No client command exposes this method; preserve the other contributions.
    pub fn offline_exam_positive_mutation_offense(&mut self, mode: &str) -> Option<Value> {
        if !self.offline_calibration
            || self.mode != Mode::Campaign
            || self.phase != "practice"
            || self.wave != 36
            || self.tick != self.wave_start
            || !self
                .enemies
                .iter()
                .any(|e| e.art == "chistoe_zlo" && e.hp > 0. && e.hp == e.max_hp)
        {
            return None;
        }
        let (damage, cadence) = match mode {
            "natural" => (false, false),
            "without-prior-damage" => (true, false),
            "without-prior-cadence" => (false, true),
            "without-both" => (true, true),
            _ => return None,
        };
        let rows: Vec<_> = self
            .players
            .values_mut()
            .map(|p| {
                let before = [
                    p.kit.mutation_damage,
                    p.kit.mutation_rate,
                    p.kit.mutation_haste,
                ];
                if damage {
                    p.kit.mutation_damage = 0.;
                }
                if cadence {
                    p.kit.mutation_rate = 0.;
                    p.kit.mutation_haste = 0.;
                }
                json!({"id":p.id,"class":p.class,"mutations":p.kit.mutations,"before":before,
                "after":[p.kit.mutation_damage,p.kit.mutation_rate,p.kit.mutation_haste],
                "other":[p.kit.mutation_hp,p.kit.armor,p.kit.regen,p.kit.speed]})
            })
            .collect();
        Some(json!({"mode":mode,"tick":self.tick,"players":rows}))
    }

    /// Sample hidden damage factors for the offline audit without affecting
    /// the world, RNG or packet format.
    pub fn offline_exam_conditions(&self) -> Option<Value> {
        if !self.offline_calibration || self.wave != 36 {
            return None;
        }
        let e = self.enemies.iter().find(|e| e.art == "chistoe_zlo")?;
        Some(json!({
            "tick":self.tick,"hp":e.hp,"mutations":e.condition.mutations,
            "mutation_losses":e.condition.mutation_losses(),"incoming":e.condition.incoming(self.tick),
            "mutation_damage_factor":e.condition.mutation_damage(),
            "armor_factor":e.condition.armor(self.tick),
            "exposed":e.status.exposed,"resonance":e.status.resonance,
        }))
    }

    /// Change one effect for a counterfactual at the beginning of the offline
    /// final exam. This is never decoded as a client command.
    pub fn offline_exam_army_experience(&mut self, mode: &str) -> Option<Value> {
        if !self.offline_calibration
            || self.phase != "practice"
            || self.wave != 36
            || !self
                .enemies
                .iter()
                .any(|e| e.art == "chistoe_zlo" && e.hp > 0.)
        {
            return None;
        }
        let p = self.players.values_mut().find(|p| p.class == Some(3))?;
        let key = "orchestrator.boss.007";
        let level = p.level(key);
        let kills = p.army.kills;
        let active_level = match mode {
            "disabled" => 0,
            "injected" => 1,
            _ => level,
        };
        if active_level != level {
            if active_level == 0 {
                p.levels.remove(key);
            } else {
                p.levels.insert(key.into(), active_level);
            }
            p.refresh_build();
        }
        Some(json!({
            "player": p.id,
            "kills_at_opening": kills,
            "experience_level": level,
            "active_level": active_level,
            "mode": mode,
            "strength_multiplier": 1. + 0.05 * (kills / 30 * active_level) as f32,
        }))
    }

    pub(super) fn check_lab(&self, id: u32) -> Result<()> {
        if id != self.host {
            return Err("host_only");
        }
        if self.mode != Mode::Sandbox || self.phase != "practice" {
            return Err("not_sandbox");
        }
        Ok(())
    }
    pub(super) fn experiment(&mut self, host: u32, case: Scenario) -> Result<()> {
        self.check_lab(host)?;
        let map = maps().remove(&case.map).ok_or("unknown_map")?;
        let idx = campaign::roster()
            .iter()
            .position(|t| t.key == case.enemy)
            .ok_or("unknown_enemy")?;
        // The final exam has eight distinct movement cycles, not three.
        let last_phase = if idx == 8 { 7 } else { 2 };
        if case.count > 4000
            || (idx < 9 && case.count > 9)
            || case.difficulty > 3
            || !(1..=3600).contains(&case.wave)
            || case.phase > last_phase
            || case.attack.is_some_and(|k| {
                k >= if idx == 8 {
                    20
                } else if idx == 4 {
                    4
                } else if idx < 8 {
                    3
                } else {
                    1
                }
            })
            || case.hp.is_some_and(|h| !(1. ..=1e9).contains(&h))
            || [case.armor, case.shield]
                .into_iter()
                .flatten()
                .any(|x| !(0. ..=1e9).contains(&x))
        {
            return Err("invalid_scenario");
        }
        let [x, y] = case.point.unwrap_or_else(|| {
            let (_, cx, cy) = map.devs[0];
            [if case.map == "twin" { map.w / 2. } else { cx }, cy - 224.]
        });
        let r = campaign::roster()[idx].radius();
        if case.count > 0 && !map.free(x, y, r) {
            return Err("blocked");
        }
        self.map = map;
        self.map_id = case.map.clone();
        self.run.difficulty = case.difficulty;
        self.reset(true);
        self.enemies.clear();
        self.journal.objective_sources.clear();
        self.rng = StdRng::seed_from_u64(case.seed as u64);
        self.discharge_rng = StdRng::seed_from_u64(case.seed as u64);
        self.wave = case.wave;
        self.journal.trace = case.trace.then(Default::default);
        for j in 0..case.count {
            let a = j as f32 * 2.399963;
            let d = (j as f32).sqrt() * r * 2.;
            let pos = if self.map.free(x + d * a.cos(), y + d * a.sin(), r) {
                [x + d * a.cos(), y + d * a.sin()]
            } else {
                [x, y]
            };
            let root = self.enemies.len();
            self.spawn_profile(idx, pos);
            let e = &mut self.enemies[root];
            if let Some(v) = case.hp {
                e.hp = v;
                e.max_hp = v;
            }
            if let Some(v) = case.shield {
                e.protection.shield = v;
            }
            e.motion.armor = case.armor.or(e.motion.armor);
        }
        self.scenario = Some(case);
        Ok(())
    }
    pub fn lab_report(&self, id: u32, session: u32) -> Result<Value> {
        if self.session != session {
            return Err("stale_session");
        }
        if self.mode != Mode::Sandbox || self.host != id {
            return Err("host_only");
        }
        Ok(
            json!({"op":"lab_report","build":BUILD,"session":session,"tick":self.tick,"hz":HZ,"scenario":self.scenario,
     "levels":self.players.values().map(|p|json!({"id":p.id,"class":p.class,"levels":p.levels})).collect::<Vec<_>>(),
     "host":self.host,"inputs":self.journal.inputs,"incomplete":self.journal.incomplete || self.journal.trace.is_none() || self.players.values().any(|p|!p.online),
     "events":self.journal.trace,"dropped":self.journal.dropped}),
        )
    }
    pub(super) fn lab_level(
        &mut self,
        id: u32,
        player: u32,
        key: &str,
        level: u32,
        prepare: bool,
    ) -> Result<()> {
        self.check_lab(id)?;
        let p = self.players.get(&player).ok_or("unknown_player")?;
        if level == 0 || level > 10000 || p.level(key) >= level {
            return Err("invalid_level");
        }
        let mut levels = p.levels.clone();
        self.catalog.plan(
            CLASSES[p.class.unwrap()],
            self.players.len(),
            &mut levels,
            key,
            level,
            prepare,
            0,
        )?;
        let p = self.players.get_mut(&player).unwrap();
        p.levels = levels;
        p.recalculate(&self.catalog);
        Ok(())
    }
}
impl Journal {
    pub(super) fn note_offline_building(&mut self, executor: u32, owner: u32, profile: u32) {
        if self
            .offline_buildings
            .as_mut()
            .is_some_and(|seen| seen.insert(executor))
        {
            self.detail(json!({"kind":"offline_building","executor":executor,"owner":owner,"profile":profile}));
        }
    }

    pub(super) fn detail(&mut self, entry: Value) {
        if let Some(rows) = &mut self.trace {
            if rows.len() == 8192 {
                rows.pop_front();
                self.dropped += 1;
            }
            rows.push_back(entry);
        }
    }
}
