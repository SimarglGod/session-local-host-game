use super::*;
use rand::Rng;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Practice,
    Drill,
    Sandbox,
    Campaign,
    Endless,
}
impl Mode {
    pub fn campaign(self) -> bool {
        matches!(self, Self::Campaign | Self::Endless)
    }
}

#[derive(Serialize)]
pub(super) struct Objective {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub critical: bool,
    pub(super) kind: String,
    pub hp: f32,
    pub max_hp: f32,
    pub armor: f32,
    pub reduction: f32,
    pub(super) protection: Protection,
}
impl Objective {
    pub fn damage(&mut self, now: u32, raw: f32) -> f32 {
        self.protection
            .damage(&mut self.hp, now, raw * (1. - self.reduction), self.armor)
    }
}

impl Journal {
    pub(super) fn note_enemy(&mut self, id: u32, art: &'static str) {
        self.objective_sources.insert(id, art);
        if let Some(trace) = &mut self.offline_objectives {
            trace.actors.insert(id, art);
        }
    }

    /// The damage and ordinary event are unchanged. Critical losses are
    /// aggregated in the session debrief and offline surveys retain raw rows.
    pub(super) fn damage_objective(
        &mut self,
        tick: u32,
        attack: &'static str,
        executor: u32,
        owner: u32,
        target: &mut Objective,
        raw: f32,
    ) {
        let before_hp = f64::from(target.hp);
        let before_shield =
            f64::from(target.protection.shield) + f64::from(target.protection.ally_shield);
        let amount = target.damage(tick, raw);
        let hp_lost = before_hp - f64::from(target.hp);
        let shield_lost = before_shield
            - f64::from(target.protection.shield)
            - f64::from(target.protection.ally_shield);
        let art = if attack == "rift" {
            Some("pusher")
        } else {
            self.objective_sources.get(&owner).copied()
        };
        if target.critical && amount > 0. {
            self.objective_losses.entry(target.id).or_default().record(
                tick,
                art,
                attack,
                executor,
                owner,
                hp_lost,
                shield_lost,
                amount,
            );
        }
        // Friendly critical rifts used to remove real HP without a visible
        // damage event. Keep their provenance distinct from enemy pressure.
        let recorded = attack != "rift" || amount > 0.;
        if recorded {
            self.record(
                tick,
                if attack == "rift" {
                    "objective_friendly_hit"
                } else {
                    "objective_hit"
                },
                executor,
                target.id,
                [target.x, target.y],
                amount,
            );
        }
        if let Some(trace) = &mut self.offline_objectives {
            let art = if attack == "rift" {
                Some("pusher")
            } else {
                trace.actors.get(&owner).copied().or(art)
            };
            let source = art.map(|art| {
                if attack == "projectile" {
                    format!("projectile:{art}")
                } else {
                    art.to_string()
                }
            });
            trace.rows.push(json!({
                "event":recorded.then_some(self.seq),"tick":tick,
                "actor":executor,"owner":owner,
                "source":source,"art":art,"attack":attack,"target":target.id,
                "raw":raw,"armor":target.armor,"reduction":target.reduction,
                "amount":amount,"hp_lost":hp_lost,
                "shield_lost":shield_lost
            }));
        }
    }
}

impl Game {
    // Keep the prototype's power and service rates until campaign calibration.
    pub(super) fn auxiliary_effects(&mut self) {
        let Some((main, modules)) = self.objectives.split_first_mut() else {
            return;
        };
        for module in modules.iter().filter(|o| !o.critical && o.hp > 0.) {
            match module.kind.as_str() {
                "power" if self.tick % (2 * HZ) == 0 && main.hp > 0. => {
                    let cap = main.max_hp * 0.15;
                    let value = (cap - main.protection.shield).max(0.).min(cap * 0.04);
                    if value > 0. {
                        main.protection.shield += value;
                        self.journal.record(
                            self.tick,
                            "objective_barrier",
                            module.id,
                            main.id,
                            [main.x, main.y],
                            value,
                        );
                    }
                }
                "service" => {
                    for p in self
                        .players
                        .values_mut()
                        .filter(|p| p.online && (p.x - module.x).hypot(p.y - module.y) < 320.)
                    {
                        let max = p.max_hp as f32;
                        let value = combat::heal(&mut p.hp, max, max * 0.03);
                        if value > 0. {
                            self.journal.record(
                                self.tick,
                                "service_heal",
                                module.id,
                                p.id,
                                [p.x, p.y],
                                value,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    pub(super) fn center(&self) -> [f32; 2] {
        if self.map_id == "twin" {
            [self.map.w / 2., self.map.devs[0].2]
        } else {
            [self.map.devs[0].1, self.map.devs[0].2]
        }
    }
    pub(super) fn setup_objectives(&mut self) {
        let mut goals = vec![];
        for (i, (kind, x, y)) in self.map.devs.iter().enumerate() {
            let critical = kind == "dev";
            if critical {
                goals.push([*x, *y]);
            }
            let hp = if critical { DEV_MAX } else { DEV_MAX * 0.5 };
            self.objectives.push(Objective {
                id: i as u32 + 1,
                x: *x,
                y: *y,
                r: if critical { 42. } else { 32. },
                kind: kind.clone(),
                critical,
                hp,
                max_hp: hp,
                armor: 0.,
                reduction: 0.,
                protection: Protection::default(),
            });
        }
        // The largest ordinary campaign enemy has a radius of 30.
        let clearance = if self.mode.campaign() { 30. } else { 21. };
        self.flow = Flow::new(&self.map, clearance, &goals);
        self.teacher_flows.clear();
    }
    pub(super) fn spawn(&mut self, art: &'static str, [x, y]: [f32; 2]) -> Result<()> {
        let (r, hp) = match art {
            "shizik" => (48., 800.),
            "reptiloid" => (19., 60.),
            "ufo" => (21., 75.),
            "antilev" => (20., 60.),
            _ => return Err("unknown_enemy"),
        };
        if !self.map.free(x, y, r) {
            return Err("blocked");
        }
        self.next += 1;
        self.journal.note_enemy(self.next, art);
        let mut motion = campaign::Motion::default();
        motion.born_tick = self.tick;
        motion.born_pos = [x, y];
        motion.teacher_phase = u8::from(art == "shizik");
        motion.teacher_phase_tick = if art == "shizik" { self.tick } else { 0 };
        self.enemies.push(Enemy {
            spectral: false,
            signal: Default::default(),
            status: Default::default(),
            motion,
            condition: Default::default(),
            id: self.next,
            boss: art == "shizik",
            elite: false,
            weight: 0,
            speed: 0.,
            role: "training",
            art,
            x,
            y,
            r,
            hp,
            max_hp: hp,
            protection: Protection::default(),
        });
        Ok(())
    }
    /// Retire completed-wave transient objects once, before a live break.
    /// Newly cast abilities in the break are not retired again at the next
    /// wave's entrance. Historical training keeps its original reset point.
    pub(super) fn retire_wave_effects(&mut self) {
        self.field.new_wave();
        for p in self.players.values_mut() {
            p.optics.lingering.clear();
            p.optics.bursts.clear();
            p.optics.main = None;
            p.optics.reflected.clear();
            p.optics.memory.clear();
            p.optics.last = None;
            p.spam.clear_pending();
            p.physics.new_wave();
            p.computer.repeat.clear();
        }
    }
    fn reset_wave_passives(&mut self) {
        for p in self.players.values_mut() {
            p.stats.last_chance = false;
            p.aura_state.rescued = false;
        }
    }
    pub(super) fn spawn_wave_after_live_break(&mut self) {
        self.reset_wave_passives();
        self.plan_wave();
    }
    pub(super) fn spawn_wave(&mut self) {
        self.retire_wave_effects();
        self.reset_wave_passives();
        if self.mode.campaign() {
            self.plan_wave();
            return;
        }
        let [x, y] = self.center();
        for (art, dx, dy) in [
            ("shizik", 0., -224.),
            ("reptiloid", -260., -85.),
            ("ufo", 330., -200.),
            ("antilev", 161., -242.),
            ("reptiloid", -142., -263.),
        ] {
            self.spawn(art, [x + dx, y + dy])
                .expect("checked spawn in original room");
        }
        if self.mode == Mode::Drill {
            for _ in 0..self.wave * 3 {
                let i = self.rng.random_range(0..self.map.esp.len());
                let art = ["ufo", "antilev", "reptiloid"][self.rng.random_range(0..3)];
                self.spawn(art, self.map.esp[i]).expect("original spawn");
            }
        }
    }
    pub(super) fn advance_mobs(&mut self) {
        let power = self.intensity();
        for e in self.enemies.iter_mut().filter(|e| !e.boss) {
            let Some((goal, point)) = self
                .flow
                .route([e.x, e.y])
                .or_else(|| self.flow.rejoin([e.x, e.y]))
            else {
                continue;
            };
            let o = &mut self.objectives[goal];
            let dist = (o.x - e.x).hypot(o.y - e.y);
            if self.tick < e.signal.until || self.tick < e.status.stun {
                continue;
            }
            if dist <= e.r + o.r
                && self
                    .map
                    .beam_length([e.x, e.y], (o.y - e.y).atan2(o.x - e.x), dist, 1.)
                    >= dist
            {
                if self.tick % e.condition.interval(self.tick, HZ) == 0 {
                    self.journal.damage_objective(
                        self.tick,
                        "contact",
                        e.id,
                        e.id,
                        o,
                        (if e.role == "siege" { 7. } else { 4. })
                            * power
                            * e.condition.output(self.tick)
                            * (1. - e.status.suppressed)
                            * self.field.weakened.get(&e.id).copied().unwrap_or(1.),
                    );
                }
                continue;
            }
            let [x, y] = if dist < 120. { [o.x, o.y] } else { point };
            let d = (x - e.x).hypot(y - e.y);
            let stride = if e.speed > 0. {
                e.speed
            } else if self.map_id == "twin" {
                90.
            } else {
                45.
            } / HZ as f32;
            let fraction =
                (stride * e.status.speed(self.tick) * e.condition.mobility(self.tick) / d).min(1.);
            let (nx, ny) = (e.x + (x - e.x) * fraction, e.y + (y - e.y) * fraction);
            if let Some(wall) = self.field.lines.iter().find_map(|line| {
                if line.kind != "wall"
                    || contact(line.start, line.end, [nx, ny], e.r + 12.).is_none()
                {
                    return None;
                }
                line.wall_owner(&self.field.units, [e.x, e.y])
            }) {
                if self.tick % HZ == 0
                    && let Some(u) = self.field.units.iter_mut().find(|u| u.id == wall)
                {
                    u.hit(10. * power, self.tick, e.id, &mut self.journal);
                }
                continue;
            }
            if self.map.free(nx, ny, e.r) {
                e.x = nx;
                e.y = ny;
            }
        }
    }
    pub(super) fn finish_wave(&mut self) {
        for (i, p) in self.players.values_mut().enumerate() {
            if p.hp <= 0. {
                p.revive(self.tick, 1.);
                [p.x, p.y] = self.map.spawns[i];
                self.journal
                    .record(self.tick, "respawn", p.id, p.id, [p.x, p.y], p.hp);
            }
        }
        if self.mode.campaign() {
            self.rewards();
            return;
        }
        if self.mode != Mode::Drill || self.wave >= 3 {
            self.phase = "won";
            return;
        }
        self.wave += 1;
        self.wave_start = self.tick;
        self.threats.clear();
        self.sweeps.clear();
        self.enemies.clear();
        self.bullets.clear();
        self.journal.objective_sources.clear();
        self.spawn_wave();
    }
    pub(super) fn sandbox(&mut self, id: u32, action: &str) -> Result<()> {
        match action {
            "wave" => {
                self.scenario = None;
                self.journal.trace = None;
                self.enemies.clear();
                self.threats.clear();
                self.bullets.clear();
                self.sweeps.clear();
                self.journal.objective_sources.clear();
                self.wave += 1;
                self.wave_start = self.tick;
                self.spawn_wave();
            }
            "strike" => {
                if !self.enemies.iter().any(|e| e.art == "shizik") {
                    return Err("no_boss");
                }
                let p = &self.players[&id];
                self.warn_circle(p.x, p.y);
            }
            "spawn" => {
                let [x, y] = self.center();
                let offset = self.rng.random_range(-310..=310) as f32;
                self.spawn("reptiloid", [x + offset, y - 160.])?;
            }
            "heal" => {
                for p in self.players.values_mut() {
                    let value = combat::heal(&mut p.hp, p.max_hp as f32, 100.);
                    self.journal
                        .record(self.tick, "heal", id, p.id, [p.x, p.y], value);
                }
            }
            "barrier" => {
                for p in self.players.values_mut().filter(|p| p.hp > 0.) {
                    p.bank(Source::Sandbox, 100., f32::MAX);
                    self.journal
                        .record(self.tick, "barrier", id, p.id, [p.x, p.y], 100.);
                }
            }
            "reset" => self.reset(true),
            _ => return Err("unknown_action"),
        }
        Ok(())
    }
}
