use super::*;

fn is_zero(v: &u32) -> bool {
    *v == 0
}
pub(super) const WAVE: [&str; 21] = [
    "common.wave.001",
    "common.wave.002",
    "common.wave.003",
    "common.wave.004",
    "common.wave.005",
    "common.wave.006",
    "common.wave.007",
    "common.wave.008",
    "common.wave.009",
    "common.wave.010",
    "common.wave.011",
    "common.wave.012",
    "common.wave.013",
    "common.wave.014",
    "common.wave.015",
    "common.wave.016",
    "common.wave.017",
    "common.wave.018",
    "common.wave.019",
    "common.wave.020",
    "common.wave.021",
];
pub(super) const BOSS: [&str; 15] = [
    "common.boss.001",
    "common.boss.002",
    "common.boss.003",
    "common.boss.004",
    "common.boss.005",
    "common.boss.006",
    "common.boss.007",
    "common.boss.008",
    "common.boss.009",
    "common.boss.010",
    "common.boss.011",
    "common.boss.012",
    "common.boss.013",
    "common.boss.014",
    "common.boss.015",
];
use std::collections::VecDeque;

#[derive(Default, Serialize)]
pub(super) struct Score {
    pub dealt: f64,
    pub received: f64,
    pub defeated: u32,
    pub rescues: u32,
    pub placed: u32,
    #[serde(skip_serializing_if = "zero_score")]
    pub healed: f64,
    #[serde(skip_serializing_if = "zero_score")]
    pub absorbed: f64,
}
fn zero_score(value: &f64) -> bool {
    *value == 0.
}
#[derive(Serialize)]
pub(super) struct Sheet {
    armor: f32,
    regen: f32,
    rate: f32,
    speed: f32,
    ordinary: f32,
    boss: f32,
    elite: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    needle: Option<[f32; 2]>,
}
#[derive(Default, Serialize)]
pub(super) struct Stats {
    pub score: Score,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Sheet>,
    pub aura: context::Support,
    pub tonic: patcher::Tonic,
    pub bonuses: BTreeMap<String, f32>,
    pub projects: Vec<u8>,
    pub completed: u32,
    pub slow_until: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub marked_until: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub vulnerable_until: u32,
    #[serde(skip)]
    pub vulnerability: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub suppressed_until: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub rooted_until: u32,
    #[serde(skip)]
    pub dough_until: u32,
    pub adrenaline: u32,
    pub last_chance: bool,
    #[serde(skip)]
    pub armor_buffs: VecDeque<u32>,
    #[serde(skip)]
    pub kills: VecDeque<u32>,
}
#[derive(Default, Clone, Copy)]
pub(super) struct Offense {
    pub ordinary: f32,
    pub elite: f32,
    pub boss: f32,
    pub critical: bool,
}
impl Player {
    pub(super) fn per_boss(&self, key: &str) -> f32 {
        (self.stats.completed / 4 * self.level(key)) as f32
    }
    pub(super) fn bonus(&self, key: &str) -> f32 {
        self.stats.bonuses.get(key).copied().unwrap_or_default()
    }
    /// Strength of a numeric timed buff applied to this player, not to the source.
    pub(super) fn received_buff_factor(&self) -> f32 {
        1. + 0.5 * self.l(4)
    }
    pub(super) fn project(&self, id: u8) -> f32 {
        self.stats.projects.iter().filter(|&&i| i == id).count() as f32
    }
    pub(super) fn w(&self, n: usize) -> f32 {
        self.level(WAVE[n - 1]) as f32
    }
    pub(super) fn l(&self, n: usize) -> f32 {
        self.level(BOSS[n - 1]) as f32
    }
    pub(super) fn recalculate(&mut self, catalog: &Catalog) {
        self.stats.bonuses.clear();
        for (id, level) in &self.levels {
            if let Some(m) = catalog.shop.get(id) {
                for (raw, unit) in &m.values {
                    let pct = matches!(
                        unit.as_str(),
                        "percent" | "haste_percent" | "percentage_points"
                    );
                    let key = if pct && m.stat == "spammer.magazine" {
                        "spammer.magazine_pct"
                    } else {
                        &m.stat
                    };
                    *self.stats.bonuses.entry(key.into()).or_default() +=
                        // Round the combined percent once. Multiplication by
                        // 0.01f32 can add a spurious tick at an exact boundary.
                        (*raw as f64 * f64::from(*level) / if pct { 100. } else { 1. }) as f32;
                }
            }
        }
        self.refresh_max_hp();
        self.refresh_build();
    }
    pub(super) fn refresh_max_hp(&mut self) {
        let bosses = self.stats.completed / 4;
        let progress = self.l(14) * (40 * self.stats.completed + 60 * bosses) as f32;
        let base = HP[self.class.unwrap()] as f32
            + self.bonus("common.hp")
            + 250. * self.project(0)
            + 150. * self.project(14)
            + progress;
        let total = base
            * (1. + self.w(14) + 2. * self.w(20) + 0.3 * self.project(4))
            * (1. - 0.3 * self.w(11))
            * (1. - 0.2 * self.w(13))
            * (1. - 0.4 * self.w(19))
            * (1. + self.l(3))
            * (1. + self.kit.mutation_hp);
        let max = total.round().max(1.) as u32;
        if self.hp > 0. {
            self.hp = (self.hp + max.saturating_sub(self.max_hp) as f32).min(max as f32);
        }
        self.max_hp = max;
    }
    pub(super) fn offense(&self, early: bool) -> Offense {
        self.offense_for(early, self.stats.aura.damage, self.stats.tonic.damage)
    }
    pub(super) fn offense_for(&self, early: bool, aura: f32, tonic: f32) -> Offense {
        let progress = (self.stats.completed + self.stats.completed / 4) as f32;
        let base = 1.
            + 0.10 * self.per_boss("spammer.boss.014")
            + tonic
            + self.bonus("common.damage")
            + 0.75 * self.w(11)
            + 2. * self.w(21)
            + self.l(13) * 0.03 * progress
            + self.stats.kills.len() as f32 * 0.02
            + 0.2 * self.project(1)
            + 0.15 * (self.project(11) + self.project(14))
            + if early { 0.25 * self.w(6) } else { 0. };
        let factor = (1. + self.aura_state.fury)
            * (1. - 0.3 * self.level("context.wave.090") as f32)
            * (1. + aura + self.army.buff.damage + self.deploy.damage)
            * (1. - 0.05 * self.w(10))
            * (1. + 0.5 * self.l(5))
            * (1. + self.kit.mutation_damage);
        let ordinary =
            (base + 0.15 * self.w(3) + 0.75 * self.w(18)) * (1. - 0.25 * self.w(17)) * factor;
        let elite = (base + 0.2 * self.w(4)) * factor;
        let boss = (base + 0.2 * self.w(4) + 1.25 * self.w(17) + 0.1 * self.project(1))
            * (1. - 0.25 * self.w(18))
            * factor;
        Offense {
            ordinary,
            elite,
            boss,
            critical: self.l(6) > 0.,
        }
    }
    pub(super) fn armor(&self) -> f32 {
        (ARMOR[self.class.unwrap()]
            + self.stats.aura.armor
            + self.army.buff.armor
            + self.deploy.armor
            + self.aura_state.armor.len() as f32 * 5.
            + self.aura_state.shell
            + self.stats.tonic.armor
            + self.clinic.reaction
            + self.bonus("common.armor")
            + 12. * self.project(0)
            + 40. * self.w(12)
            + 4. * self.received_buff_factor() * self.stats.armor_buffs.len() as f32)
            * (1. + self.kit.armor)
            * (1. + self.l(11))
    }
    pub(super) fn speed(&self, now: u32) -> f32 {
        let b = self.bonus("common.move")
            + 0.03 * self.per_boss("spammer.boss.014")
            + 0.25 * self.w(10)
            + 0.15 * self.project(3)
            + 0.08 * self.project(14)
            + self.l(15) * 0.01 * (self.stats.completed + self.stats.completed / 4) as f32
            + self.kit.speed
            + self.stats.aura.speed
            + if self.class == Some(5) && now < self.boost_until {
                0.1 * self.received_buff_factor()
            } else {
                0.
            }
            + self.army.buff.speed
            + self.stats.tonic.speed
            + if now < self.stats.adrenaline {
                0.3 * self.received_buff_factor()
            } else {
                0.
            };
        (1. + 2. * b / (2. + b))
            * (1. - 0.15 * self.w(12))
            * (1. - 0.25 * self.w(20))
            * if now < self.stats.dough_until {
                0.66
            } else if now < self.stats.slow_until {
                0.7
            } else {
                1.
            }
    }
    pub(super) fn recovery(&self) -> f32 {
        self.recovery_part(
            REGEN[self.class.unwrap()]
                + self.stats.aura.regen
                + self.stats.tonic.regen
                + self.bonus("common.regen")
                + 5. * self.project(0),
        )
    }
    pub(super) fn recovery_part(&self, base: f32) -> f32 {
        base * if self.dir != [0., 0.] {
            1. + self.stats.tonic.moving
        } else {
            1.
        } * if self.deploy.triple && self.barriers.contains(Source::Shift) {
            3.
        } else {
            1.
        } * (1. + self.kit.regen + self.w(13))
            * (1. - 0.3 * self.w(14))
            * (1. + self.l(10))
    }
    pub(super) fn healing(&self) -> f32 {
        (1. + self.bonus("common.healing")) * (1. + self.l(10))
    }
    pub(super) fn shield(&self) -> f32 {
        1. + self.bonus("common.barrier") + 2. * self.w(19) + 0.5 * self.project(4)
    }
    pub(super) fn rate(&self) -> f32 {
        self.rate_for(self.stats.aura.rate, self.stats.tonic.rate)
    }
    pub(super) fn rate_for(&self, aura: f32, tonic: f32) -> f32 {
        (1. + 0.1 * self.per_boss("spammer.boss.014")
            + aura
            + self.army.buff.rate
            + tonic
            + self.bonus("common.primary_rate")
            + 0.15 * self.project(1))
            * (1. + self.kit.mutation_rate)
    }
    pub(super) fn cd(&self, seconds: u32, shift: bool) -> u32 {
        let (key, fast, slow) = if shift {
            ("common.shift_haste", 16, 15)
        } else {
            ("common.secondary_haste", 15, 16)
        };
        let haste = 1.
            + self.stats.aura.haste
            + self.army.buff.haste
            + self.deploy.haste
            + self.stats.tonic.haste
            + self.bonus(key)
            + self.w(fast)
            + 0.35 * self.project(2)
            + 0.15 * self.project(14);
        ((seconds * HZ) as f32
            / (haste
                * (1. - 0.25 * self.w(slow))
                * (1. + self.l(8))
                * (1. + self.kit.mutation_haste)))
            .ceil()
            .max(1.) as u32
    }
    // Final recovery of a consumed charge before temporary resets.
    pub(super) fn ability_ticks(&self, shift: bool) -> u32 {
        let class = self.class.unwrap();
        if shift {
            return self.cd([4, 5, 6, 6, 10, 12, 6, 8][class], true);
        }
        let base = self.cd([10, 12, 12, 18, 12, 20, 12, 12][class], false);
        match class {
            2 => (base as f32 * (1. + 0.5 * self.skill(91) as f32)) as u32,
            4 => base * (1 + self.skill(67)),
            6 => (base as f32 * (1. + 0.5 * self.skill(77) as f32)) as u32,
            7 => base / (1 + self.skill(106)),
            _ => base,
        }
    }
    pub(super) fn duration(&self, base: f32, key: &str) -> u32 {
        ((base + self.bonus(key)) * HZ as f32).round() as u32
    }
    pub(super) fn magazine(&self) -> u32 {
        let size = match self.class {
            Some(0) => {
                (40. + self.bonus("spammer.magazine")) * (1. + self.bonus("spammer.magazine_pct"))
            }
            Some(7) => (30. + self.bonus("patcher.magazine")) * (1. - 0.5 * self.skill(102) as f32),
            _ => 0.,
        };
        (size
            * (1. + 0.25 * self.project(13))
            * if self.class == Some(0) {
                (1. + 0.75 * self.skill(38) as f32) * (1. - 0.5 * self.skill(41) as f32)
            } else {
                1.
            })
        .round() as u32
    }
    pub(super) fn reload_ticks(&self) -> u32 {
        (96. / (1. - 0.25 * self.level("spammer.wave.038") as f32)
            / (1.
                + self.stats.tonic.reload
                + self.bonus(if self.class == Some(7) {
                    "patcher.reload"
                } else {
                    "spammer.reload"
                })
                + 0.2 * self.project(2)))
        .ceil()
        .max(1.) as u32
    }
    fn status_ticks(&self, base: u32) -> u32 {
        (base as f32 * (1. - 0.75 * self.l(12)) * (1. - self.stats.aura.resistance)
            / (1. + self.bonus("common.resistance") + 0.20 * self.project(3))) as u32
    }
    pub(super) fn control_duration(&self, now: u32, base: u32) -> u32 {
        self.slow_duration(now, self.status_ticks(base))
    }
    pub(super) fn projectile_slow_ticks(&self) -> u32 {
        self.status_ticks(2 * HZ)
    }
    pub(super) fn charge_ticks(&self, seconds: u32) -> u32 {
        let key = match self.class {
            Some(1) => "autocomplete.charge_haste",
            Some(3) => "orchestrator.charge_haste",
            Some(5) => "deployer.charge_haste",
            _ => "pusher.charge_haste",
        };
        ((HZ * seconds) as f32
            / (1. + 2. * self.level("orchestrator.wave.084") as f32)
            / (1. - 0.25 * self.level("orchestrator.wave.079") as f32)
            / (1. + 2. * self.level("deployer.wave.106") as f32)
            / (1. - 0.25 * self.level("deployer.wave.101") as f32)
            / (1. + self.deploy.haste_charge)
            / (1. - 0.25 * self.level("pusher.wave.073") as f32)
            / (1.
                + self.stats.tonic.reload
                + 0.15 * self.per_boss("deployer.boss.013")
                + self.bonus(key)
                + 0.2 * (self.project(2) + self.project(13))))
        .ceil()
        .max(1.) as u32
    }
}
impl Game {
    pub(super) fn scoreboard(&mut self) {
        // Do not infer absorption from shield grants or snapshots. The actual
        // spend path supplies the source and consumed value even on depletion.
        for p in self.players.values_mut() {
            for (source, amount) in p.barriers.take_spent() {
                self.journal
                    .credit_shield(source, p.id, p.id, "player", amount);
            }
            self.journal.credit_shield(
                Source::GeneratorPool,
                p.id,
                p.id,
                "player",
                std::mem::take(&mut p.pool_absorbed),
            );
        }
        let providers: [Option<u32>; 8] = std::array::from_fn(|class| {
            self.players
                .values()
                .find(|p| p.class == Some(class))
                .map(|p| p.id)
        });
        let mut healing = std::mem::take(&mut self.journal.healing);
        for row in healing.drain(..) {
            if let Some(p) = self.players.get_mut(&row.owner) {
                p.stats.score.healed += f64::from(row.amount);
            }
            if self.journal.trace.is_some() {
                self.journal.detail(
                    json!({"tick":self.tick,"kind":"support_heal","owner":row.owner,
                    "executor":row.executor,"target":row.recipient,"target_kind":row.recipient_kind,
                    "source":row.source,"amount":row.amount}),
                );
            }
        }
        self.journal.healing = healing;
        let mut absorption = std::mem::take(&mut self.journal.absorption);
        for row in absorption.drain(..) {
            let provider = if row.source == Source::Sandbox {
                None
            } else if let Some(class) = row.source.provider_class() {
                providers[class]
            } else {
                Some(row.recipient_owner)
            };
            if let Some(id) = provider
                && let Some(p) = self.players.get_mut(&id)
            {
                p.stats.score.absorbed += f64::from(row.amount);
            }
            if self.journal.trace.is_some() {
                self.journal.detail(
                    json!({"tick":self.tick,"kind":"support_absorbed","owner":provider,
                    "target":row.recipient,"target_kind":row.recipient_kind,"source":row.source,
                    "amount":row.amount}),
                );
            }
        }
        self.journal.absorption = absorption;
        for e in self
            .journal
            .events
            .iter()
            .rev()
            .take_while(|e| e.tick == self.tick)
        {
            let owner = if matches!(e.kind, "player_hit" | "friendly_player_hit") {
                e.target
            } else if e.kind == "revived" {
                self.field
                    .units
                    .iter()
                    .find(|u| u.id == e.actor)
                    .map_or(e.actor, |u| u.owner)
            } else {
                e.actor
            };
            let Some(p) = self.players.get_mut(&owner) else {
                continue;
            };
            let s = &mut p.stats.score;
            match e.kind {
                "enemy_hit" => s.dealt += e.amount as f64,
                "enemy_defeated" => s.defeated += 1,
                "player_hit" | "friendly_player_hit" => s.received += e.amount as f64,
                "placed" => s.placed += 1,
                "revived" => s.rescues += 1,
                _ => {}
            }
        }
        for p in self.players.values_mut() {
            if self.tick % 8 != 0 && p.stats.sheet.is_some() {
                continue;
            }
            let power = p.offense(self.tick - self.wave_start <= 15 * HZ);
            p.stats.sheet = Some(Sheet {
                armor: p.armor(),
                regen: p.recovery(),
                rate: p.rate(),
                speed: p.speed(self.tick),
                ordinary: power.ordinary,
                boss: power.boss,
                elite: power.elite,
                needle: if p.class == Some(7) {
                    Some(p.needle_values())
                } else {
                    None
                },
            });
        }
    }
    pub(super) fn before_combat(&mut self) {
        self.journal.early = self.tick - self.wave_start <= 15 * HZ;
        for p in self.players.values_mut() {
            while p.stats.armor_buffs.front().is_some_and(|&t| t <= self.tick) {
                p.stats.armor_buffs.pop_front();
            }
            while p.stats.kills.front().is_some_and(|&t| t <= self.tick) {
                p.stats.kills.pop_front();
            }
            if p.hp > 0. && self.tick % (8 * HZ) == 0 && p.l(7) > 0. {
                p.replenish(Source::Buffer, p.max_hp as f32 * 0.2 * p.shield());
            }
            self.journal
                .power
                .insert(p.id, p.offense(self.journal.early));
        }
    }
    pub(super) fn after_combat(&mut self) {
        self.after_combat_since(0);
    }
    pub(super) fn after_combat_since(&mut self, watermark: u64) {
        for ev in self
            .journal
            .events
            .iter()
            .rev()
            .take_while(|e| e.tick == self.tick && e.id > watermark)
        {
            let Some(p) = self.players.get_mut(&ev.actor) else {
                continue;
            };
            if ev.kind == "enemy_hit" && p.w(1) > 0. {
                let gain = ev.amount * 0.01 * p.w(1) * p.healing();
                p.restore(gain);
            }
            if ev.kind == "enemy_defeated" {
                if p.class == Some(6) && p.skill(46) > 0 {
                    p.physics.kills += 1;
                    if p.physics.kills % 10 == 0 {
                        for _ in 0..p.skill(46).min(p.charges.len() as u32) {
                            p.charges.remove(0);
                        }
                    }
                }
                if p.class == Some(0) {
                    p.ammo = (p.ammo + 2 * p.skill(10)).min(p.magazine());
                }
                let refund = (p.w(8) * HZ as f32 * 0.1).round() as u32;
                if refund > 0 {
                    if p.class == Some(6) {
                        p.refund_pusher_ability(self.tick, true, refund);
                        p.refund_pusher_ability(self.tick, false, refund);
                    } else if p.class == Some(5) {
                        p.refund_deploy_ability(self.tick, true, refund);
                        p.refund_deploy_ability(self.tick, false, refund);
                    } else if p.class == Some(7) {
                        p.refund_clinic_ability(self.tick, true, refund);
                        p.refund_clinic_ability(self.tick, false, refund);
                    } else {
                        p.shift_until = p.shift_until.saturating_sub(refund);
                        p.secondary_until = p.secondary_until.saturating_sub(refund);
                    }
                }
                if p.l(2) > 0. {
                    p.stats.kills.push_back(self.tick + 6 * HZ);
                }
            }
        }
    }
}
