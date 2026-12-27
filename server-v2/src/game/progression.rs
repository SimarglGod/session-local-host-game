//! Shop windows advance on the same live simulation clock as combat. Decisions never block the field.
use super::*;
use rand::{Rng, seq::SliceRandom};
/// Independently useful mechanics. Only eligible, previously unlearned cards
/// from this subset can fill the introductory slot.
pub(super) fn opening(class: usize, key: &str) -> bool {
    const IDS: [&[usize]; 8] = [
        &[2, 5, 8, 27],
        &[41, 53],
        &[1, 4, 61],
        &[1, 2, 3, 22, 49],
        &[2, 9, 21],
        &[1, 2, 3, 4, 5, 6, 7],
        &[4, 6, 7, 10],
        &[9, 10, 11, 17, 24, 25, 53],
    ];
    key.rsplit_once('.')
        .and_then(|(_, n)| n.parse().ok())
        .is_some_and(|n: usize| IDS[class].contains(&n))
}
/// Class mechanics present before the first talent, plus routes actually
/// learned. A legendary with a new explicit grant opens a direction even
/// when its attack route is already known (e.g. reflection on a beam).
pub(super) fn legend_fit(
    catalog: &Catalog,
    build: &crate::catalog::Build,
    key: &str,
) -> (bool, bool) {
    let base: &[&str] = match build.class {
        "spammer" => &["bullet", "ammo", "antispam"],
        "autocomplete" => &["missile"],
        "context" => &["aura", "expand", "overload"],
        "orchestrator" => &["agent", "agent_fire", "escort", "swap"],
        "compiler" => &["beam", "energy"],
        "deployer" => &["building", "turret", "repair", "upgrade", "overdrive"],
        "pusher" => &["wave", "resonance", "inertia", "rift"],
        "patcher" => &["syringe", "heal", "dose", "rollback"],
        _ => &[],
    };
    let effect = &catalog.effects[key];
    let new = effect.grants.iter().any(|grant| {
        !build.capabilities.contains(grant.as_str())
            && build.levels.get(grant.as_str()).copied().unwrap_or(0) == 0
    });
    let known = base.contains(&effect.route.as_str())
        || build.levels.iter().any(|(id, &level)| {
            level > 0
                && catalog.cards[*id].scope == build.class
                && catalog.effects[*id].route == effect.route
        })
        || (!effect.grants.is_empty() && !new);
    (known && !new, new)
}

#[derive(Serialize, Clone, Copy)]
pub struct SoloLaneCue {
    pub side: usize,
    pub opens_at: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<[f32; 2]>,
}

/// Immutable public briefing of the actual scheduled roster. It contains
/// counts only, never the RNG order, attack deadlines, or hidden targets.
#[derive(Default, Serialize, Clone, Debug, PartialEq, Eq)]
pub(super) struct WavePlan {
    pub wave: u32,
    pub planned: u32,
    // swarm, ranged, special, elite, siege, support
    pub roles: [u32; 6],
    pub new_profiles: Vec<usize>,
    pub bosses: Vec<usize>,
}
#[derive(Serialize, Default)]
pub struct Run {
    pub difficulty: u8,
    pub left: u32,
    pub ballot: Vec<u8>,
    #[serde(skip_serializing_if = "is_zero")]
    pub vote_wave: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub vote_left: u32,
    #[serde(skip)]
    pub(super) reward_sources: BTreeMap<u32, std::collections::VecDeque<(u32, &'static str)>>,
    pub projects: Vec<u8>,
    pub emergency_used: bool,
    pub budget: u32,
    pub credited: u32,
    pub remaining: u32,
    #[serde(skip)]
    pub(super) plan: Option<WavePlan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solo_lane: Option<SoloLaneCue>,
    #[serde(skip)]
    pub(super) pending: Vec<usize>,
    #[serde(skip)]
    pub(super) introduced: std::collections::BTreeSet<u32>,
    #[serde(skip)]
    pub(super) total: u32,
    #[serde(skip)]
    pub(super) killed: u32,
    /// Fractional personal kill currency in ten-thousandths of a coin.
    #[serde(skip)]
    pub(super) income_carry: u64,
    #[serde(skip)]
    pub(super) accounted_deaths: std::collections::BTreeSet<u32>,
}
fn is_zero(v: &u32) -> bool {
    *v == 0
}

#[derive(Serialize)]
pub(super) struct Offer {
    pub id: u32,
    pub choices: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wave: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u32>,
    #[serde(skip_serializing_if = "is_zero")]
    pub queued: u32,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub preview: BTreeMap<String, Vec<(&'static str, f32, f32)>>,
}

impl Player {
    // Only the permanent build is copied. No consumption of combat RNG,
    // timers, temporary support, current HP, or randomized triggers.
    pub(super) fn preview(&self, catalog: &Catalog, key: &str) -> Vec<(&'static str, f32, f32)> {
        let mut sample = Player {
            class: self.class,
            levels: self.levels.clone(),
            ..Default::default()
        };
        sample.stats.projects.clone_from(&self.stats.projects);
        sample.stats.completed = self.stats.completed;
        sample.recalculate(catalog);
        let before = sample.metrics();
        *sample.levels.entry(key.into()).or_default() += 1;
        sample.recalculate(catalog);
        before
            .into_iter()
            .zip(sample.metrics())
            .filter_map(|((name, a), (_, b))| (a != b).then_some((name, a, b)))
            .collect()
    }
    fn metrics(&self) -> Vec<(&'static str, f32)> {
        let dmg = self.offense(false);
        let mut m = vec![
            ("Здоровье", self.max_hp as f32),
            ("Броня", self.armor()),
            ("HP/с", self.recovery()),
            ("Скорость ×", self.speed(0)),
            (
                "Темп ×",
                if self.class == Some(0) {
                    self.spam_rate()
                } else {
                    self.rate()
                },
            ),
            ("Обычные ×", dmg.ordinary),
            ("Элита ×", dmg.elite),
            ("Боссы ×", dmg.boss),
            ("Лечение ×", self.healing()),
            ("Барьер ×", self.shield()),
            ("ПКМ, с", self.ability_ticks(false) as f32 / HZ as f32),
            ("Shift, с", self.ability_ticks(true) as f32 / HZ as f32),
            (
                "Замедление, с",
                self.projectile_slow_ticks() as f32 / HZ as f32,
            ),
        ];
        if matches!(self.class, Some(0 | 7)) {
            m.push(("Магазин", self.magazine() as f32));
            m.push(("Перезарядка, с", self.reload_ticks() as f32 / HZ as f32));
        }
        if matches!(self.class, Some(1 | 3 | 5 | 6)) {
            let ticks = match self.class {
                Some(1) => self.rocket_delay(),
                Some(6) => self.charge_ticks(3),
                _ => self.charge_ticks(20),
            };
            m.push(("Заряд, с", ticks as f32 / HZ as f32));
        }
        m
    }
}
impl Game {
    /// Preserve the deterministic historical intermission schedule only in the
    /// explicit offline calibration path. A live campaign never waits for a
    /// talent or a ballot before entering the next battle.
    pub(super) fn live_decisions(&self) -> bool {
        self.mode.campaign() && self.beta_campaign_rules()
    }
    pub fn intermission(&self) -> bool {
        matches!(self.phase, "reward" | "shop" | "vote" | "countdown")
    }
    /// The live campaign continues simulating between waves. The older
    /// explicit offline calibration mode alone retains its frozen breaks.
    pub fn simulation_active(&self) -> bool {
        !self.paused && (self.phase == "practice" || self.live_decisions() && self.intermission())
    }
    fn change(&mut self, phase: &'static str, seconds: u32) {
        self.phase = phase;
        self.run.left = seconds * HZ;
    }
    fn pay(&mut self, n: u32) {
        for p in self.players.values_mut() {
            p.wallet = p.wallet.saturating_add(n);
        }
        self.run.credited = self.run.credited.saturating_add(n);
    }
    /// Authored base currency: one for a basic threat, two for a complex
    /// threat. The ranged UFO, siege Dbrat and phasing Phantom have
    /// cost 1.7 and are already complex threats. Bosses have their legendary
    /// reward, and derivative entities
    /// (splits, summoned children, temporary copies) have zero weight.
    fn base_kill_coins(weight: u32) -> u64 {
        match weight {
            0 => 0,
            1..=160 => 1,
            _ => 2,
        }
    }
    /// A shared team kill is equally valuable to each class, including
    /// support players. Normalize the *personal* share for the larger group
    /// and the density escalation; do not normalize to actual wave clear,
    /// damage, player health or available wallet. The resulting fraction
    /// carries until the next kill, across waves. 10000 = one whole coin.
    fn kill_income_rate(&self) -> u64 {
        const PARTY: [u64; 8] = [190, 117, 91, 76, 66, 60, 55, 51];
        const DIFFICULTY: [u64; 4] = [500, 100, 90, 80];
        let party = PARTY[self.players.len().clamp(1, 8) - 1];
        let difficulty = DIFFICULTY[self.run.difficulty as usize];
        let stage = u64::from(self.wave.saturating_sub(1) / 4);
        (party * difficulty * 100 / (100 + 40 * stage)).max(1)
    }
    /// Projected maximum for the existing scoreboard field; never a grant.
    /// Capture before the first enemy is deployed from the authored roster.
    pub(super) fn prepare_kill_economy(&mut self) {
        self.run.accounted_deaths.clear();
        if !self.live_decisions() {
            return;
        }
        let coins: u64 = self
            .run
            .pending
            .iter()
            .copied()
            .map(|i| Self::base_kill_coins(campaign::weight(i)))
            .sum();
        self.run.budget =
            ((self.run.income_carry + coins * self.kill_income_rate()) / 10_000) as u32;
    }
    pub(super) fn credit(&mut self) {
        let live = self.live_decisions();
        let mut removed = 0u32;
        let mut earned = 0u64;
        // The authoritative hit path records enemy_defeated only once for
        // lethal hostile damage (not friendly damage or expiring/fused mobs).
        // A death after the prior tick's combat credit is picked up here too.
        let defeated: std::collections::BTreeSet<_> = if live
            && self.enemies.iter().any(|e| e.hp <= 0. && e.weight > 0)
        {
            self.journal
                .events
                .iter()
                .rev()
                .take_while(|ev| ev.tick >= self.tick.saturating_sub(1))
                .filter(|ev| ev.kind == "enemy_defeated" && self.players.contains_key(&ev.actor))
                .map(|ev| ev.target)
                .collect()
        } else {
            Default::default()
        };
        for e in self.enemies.iter().filter(|e| e.hp <= 0.) {
            if !self.run.accounted_deaths.insert(e.id) {
                continue;
            }
            self.run.killed = self.run.killed.saturating_add(e.weight);
            removed += 1;
            if live && defeated.contains(&e.id) {
                earned += Self::base_kill_coins(e.weight);
            }
        }
        self.run.remaining = self.run.remaining.saturating_sub(removed);
        if live {
            let value = self.run.income_carry + earned * self.kill_income_rate();
            self.run.income_carry = value % 10_000;
            if value >= 10_000 {
                self.pay((value / 10_000) as u32);
            }
        } else if self.run.total > 0 {
            let paid = (self.run.budget as u64 * 7 * self.run.killed as u64
                / (10 * self.run.total as u64)) as u32;
            self.pay(paid.saturating_sub(self.run.credited));
        }
    }
    fn module_alive(&self, kind: &str) -> bool {
        self.objectives
            .iter()
            .any(|o| o.kind == kind && !o.critical && o.hp > 0.)
    }
    pub(super) fn offer_weights(&self, p: &Player, source: &str, price: u32) -> Result<[u32; 5]> {
        let mut weights: [u32; 5] = match price {
            150 => [70, 25, 5, 0, 0],
            300 => [0, 50, 40, 10, 0],
            500 => [0, 0, 40, 60, 0],
            0 if source == "boss" => [0, 0, 0, 0, 100],
            0 if self.module_alive("compute") => [20, 35, 33, 12, 0],
            0 => [25, 35, 28, 12, 0],
            _ => return Err("price"),
        };
        if price != 0 && p.project(11) > 0. {
            let lo = weights.iter().position(|&n| n > 0).unwrap();
            let hi = weights.iter().rposition(|&n| n > 0).unwrap();
            let shift = weights[lo].min(10 * p.project(11) as u32);
            weights[lo] -= shift;
            weights[hi] += shift;
        }
        Ok(weights)
    }
    pub(super) fn draw(
        &mut self,
        id: u32,
        source: &'static str,
        price: u32,
        focus: &str,
    ) -> Result<()> {
        self.draw_at(id, source, price, focus, self.wave)
    }
    fn draw_at(
        &mut self,
        id: u32,
        source: &'static str,
        price: u32,
        focus: &str,
        wave: u32,
    ) -> Result<()> {
        let p = &self.players[&id];
        let build = self.catalog.build(
            CLASSES[p.class.unwrap()],
            self.players.len(),
            p.levels.iter().map(|(k, &v)| (k.as_str(), v)).collect(),
        );
        let weights = self.offer_weights(p, source, price)?;
        let count = match source {
            "boss" => 5,
            "wave" if p.w(9) > 0. => 4,
            _ => 3,
        };
        let mut pool = vec![];
        for c in self.catalog.cards.values() {
            if !self.catalog.eligible(&c.id, source, &build) || !self.supported(&c.id) {
                continue;
            }
            let rank = ["C", "U", "R", "E", "L"]
                .iter()
                .position(|&r| r == c.rarity)
                .unwrap();
            if weights[rank] == 0 {
                continue;
            }
            let family = if source == "shop" {
                let stat = self.catalog.shop[&c.id].stat.as_str();
                let group = match stat {
                    "common.primary_rate" | "common.damage" | "common.secondary_haste" => "attack",
                    s if s.starts_with("common.") => "defense",
                    _ => "special",
                };
                if focus != "any" && focus != group {
                    continue;
                }
                stat
            } else {
                c.id.as_str()
            };
            pool.push((c.id.as_str(), family, rank, c.scope != "common"));
        }
        pool.sort_unstable();
        let mut choices = vec![];
        let quota = if source == "boss" {
            self.rng.random_range(3..=4)
        } else {
            0
        };
        for slot in 0..count {
            let prefer = (source == "wave" && wave <= 3 && slot == 0
                || source == "boss" && slot < quota)
                && pool.iter().any(|c| c.3);
            let intro = |c: &(&str, &str, usize, bool)| {
                c.3 && p.level(c.0) == 0 && opening(p.class.unwrap(), c.0)
            };
            let fresh = source == "wave"
                && wave <= 3
                && slot == 0
                && !self.run.introduced.contains(&id)
                && pool.iter().any(intro)
                && (wave == 3 || self.rng.clone().random_ratio(1, 4 - wave));
            // The first two class slots favor directions already played;
            // the third reserves a new capability if one is still eligible.
            // If either group is exhausted, use the ordinary class quota.
            let fit = |c: &(&str, &str, usize, bool)| legend_fit(&self.catalog, &build, c.0);
            let bias = if source == "boss" && slot < quota {
                if slot < 2 && pool.iter().any(|c| c.3 && fit(c).0) {
                    1
                } else if slot == 2 && pool.iter().any(|c| c.3 && fit(c).1) {
                    2
                } else {
                    0
                }
            } else {
                0
            };
            let mut buckets: [Vec<usize>; 5] = Default::default();
            for (i, c) in pool.iter().enumerate() {
                let common = source == "boss" && slot >= quota && pool.iter().any(|entry| !entry.3);
                if (!fresh || intro(c))
                    && (!prefer || c.3)
                    && (!common || !c.3)
                    && (bias == 0 || bias == 1 && fit(c).0 || bias == 2 && fit(c).1)
                {
                    buckets[c.2].push(i)
                }
            }
            let total: u32 = (0..5)
                .filter(|&i| !buckets[i].is_empty())
                .map(|i| weights[i])
                .sum();
            if total == 0 {
                break;
            }
            let mut roll = self.rng.random_range(0..total);
            for (i, bucket) in buckets.iter().enumerate() {
                if bucket.is_empty() {
                    continue;
                }
                if roll < weights[i] {
                    let (key, family, ..) = pool[bucket[self.rng.random_range(0..bucket.len())]];
                    if source == "wave" && wave <= 3 && pool.iter().any(|c| c.0 == key && intro(c))
                    {
                        self.run.introduced.insert(id);
                    }
                    choices.push(key.to_owned());
                    pool.retain(|c| c.1 != family);
                    break;
                }
                roll -= weights[i];
            }
        }
        if price != 0 && choices.len() != 3 {
            return Err("pool");
        }
        if choices.is_empty() {
            if source == "boss" {
                return self.draw_at(id, "wave", 0, "any", wave);
            }
            return Err("pool");
        }
        self.next += 1;
        let preview = choices
            .iter()
            .filter_map(|k| {
                let rows = p.preview(&self.catalog, k);
                (!rows.is_empty()).then(|| (k.clone(), rows))
            })
            .collect();
        let live = self.live_decisions();
        let queued = self
            .run
            .reward_sources
            .get(&id)
            .map_or(0, |q| q.len() as u32);
        self.players.get_mut(&id).unwrap().offer = Some(Offer {
            preview,
            id: self.next,
            choices,
            source: live.then_some(source),
            wave: live.then_some(wave),
            expires_at: (live && price == 0).then_some(self.tick.saturating_add(45 * HZ)),
            queued,
        });
        Ok(())
    }
    pub(super) fn rewards(&mut self) {
        let live = self.live_decisions();
        if !live {
            self.pay(self.run.budget.saturating_sub(self.run.credited));
        }
        let final_wave = self.mode == Mode::Campaign && self.wave == 36;
        self.change(
            if live && !final_wave {
                "shop"
            } else {
                "reward"
            },
            45,
        );
        if live {
            // Defeated enemies cannot leave damaging projectiles in the shop,
            // but friendly abilities and movement naturally continue.
            self.bullets.retain(|b| b.kind != "hostile");
            self.retire_wave_effects();
        } else {
            self.bullets.clear();
            self.sweeps.clear();
        }
        self.threats.clear();
        // Hostile shots and threats are now retired. Retain only the finite
        // per-profile damage totals, never an Endless history of entity IDs.
        self.journal.objective_sources.clear();
        let source = if self.wave % 4 == 0 { "boss" } else { "wave" };
        for id in self.players.keys().copied().collect::<Vec<_>>() {
            let p = self.players.get_mut(&id).unwrap();
            p.stats.completed = self.wave;
            p.confirmed = false;
            if !live {
                p.stop_input();
                p.vote = None;
            }
            p.recalculate(&self.catalog);
            if live {
                // A short next wave must not discard an unclaimed reward.
                // Draw queued cards after earlier choices so eligibility and
                // previews reflect the permanent build at the time of choice.
                self.run
                    .reward_sources
                    .entry(id)
                    .or_default()
                    .push_back((self.wave, source));
                self.open_next_reward(id);
                let queued = self
                    .run
                    .reward_sources
                    .get(&id)
                    .map_or(0, |q| q.len() as u32);
                if let Some(offer) = self.players.get_mut(&id).unwrap().offer.as_mut() {
                    offer.queued = queued;
                }
            } else {
                let _ = self.draw(id, source, 0, "any");
            }
        }
        if live && self.wave % 4 == 3 {
            self.ballot();
        }
        if self.run.projects.contains(&7) {
            for o in self.objectives.iter_mut().filter(|o| o.critical) {
                combat::heal(&mut o.hp, o.max_hp, o.max_hp * 0.15);
            }
            for u in &mut self.field.units {
                combat::heal(&mut u.hp, u.max_hp, u.max_hp * 0.25);
            }
        }
    }
    fn open_next_reward(&mut self, id: u32) {
        while self.players[&id].offer.is_none() {
            let Some((wave, source)) = self
                .run
                .reward_sources
                .get_mut(&id)
                .and_then(|q| q.pop_front())
            else {
                return;
            };
            // A fully exhausted pool is the same no-eligible-card outcome
            // as in the original progression path.
            if self.draw_at(id, source, 0, "any", wave).is_ok() {
                return;
            }
        }
    }

    pub(super) fn choose(&mut self, id: u32, offer: u32, talent: String) -> Result<()> {
        if !(matches!(self.phase, "reward" | "shop")
            || self.live_decisions() && (self.phase == "practice" || self.intermission()))
            || !self.players[&id]
                .offer
                .as_ref()
                .is_some_and(|o| o.id == offer && o.choices.contains(&talent))
        {
            return Err("invalid_offer");
        }
        self.apply_card(id, talent)?;
        self.players.get_mut(&id).unwrap().offer = None;
        if self.live_decisions() {
            self.open_next_reward(id);
        }
        Ok(())
    }
    fn shopping(&self, id: u32, wave: u32) -> Result<()> {
        let p = &self.players[&id];
        if self.phase != "shop" || wave != self.wave || p.offer.is_some() || p.confirmed {
            return Err("shop_closed");
        }
        Ok(())
    }
    pub(super) fn buy(
        &mut self,
        id: u32,
        wave: u32,
        tx: u32,
        price: u32,
        focus: &str,
    ) -> Result<()> {
        self.shopping(id, wave)?;
        let p = &self.players[&id];
        if tx != p.last_tx + 1 || !matches!(price, 150 | 300 | 500) {
            return Err("invalid_tx");
        }
        let cost = if p.project(10) > 0. {
            price * 9 / 10
        } else {
            price
        };
        if p.wallet < cost {
            return Err("funds");
        }
        self.draw(id, "shop", price, focus)?;
        let p = self.players.get_mut(&id).unwrap();
        p.last_tx = tx;
        p.wallet -= cost;
        Ok(())
    }
    pub(super) fn transfer(
        &mut self,
        id: u32,
        wave: u32,
        tx: u32,
        to: u32,
        amount: u32,
    ) -> Result<()> {
        self.shopping(id, wave)?;
        let p = &self.players[&id];
        if tx != p.last_tx + 1 || id == to || amount == 0 || amount > p.wallet {
            return Err("invalid_tx");
        }
        let recipient = self.players.get_mut(&to).ok_or("unknown_player")?;
        if !recipient.online {
            return Err("recipient_offline");
        }
        recipient.wallet = recipient.wallet.checked_add(amount).ok_or("invalid_tx")?;
        let p = self.players.get_mut(&id).unwrap();
        p.wallet -= amount;
        p.last_tx = tx;
        Ok(())
    }
    pub(super) fn proceed(&mut self, id: u32, wave: u32) -> Result<()> {
        if self.live_decisions() {
            let p = &self.players[&id];
            if self.phase != "shop" || wave != self.wave || p.confirmed {
                return Err("shop_closed");
            }
        } else {
            self.shopping(id, wave)?;
        }
        self.players.get_mut(&id).unwrap().confirmed = true;
        Ok(())
    }
    pub(super) fn vote(&mut self, id: u32, wave: u32, project: u8) -> Result<()> {
        let valid_window = if self.live_decisions() && self.run.vote_wave != 0 {
            matches!(self.phase, "shop" | "countdown" | "practice" | "reward")
                && wave == self.run.vote_wave
        } else {
            self.phase == "vote" && wave == self.wave
        };
        if !valid_window || !self.run.ballot.contains(&project) || self.players[&id].vote.is_some()
        {
            return Err("invalid_vote");
        }
        self.players.get_mut(&id).unwrap().vote = Some(project);
        Ok(())
    }
    fn ballot(&mut self) {
        // Never overwrite an earlier unresolved ballot.
        if !self.run.ballot.is_empty() {
            self.elect();
        }
        for p in self.players.values_mut() {
            p.vote = None;
        }
        let has = |list: &[usize]| {
            self.players
                .values()
                .any(|p| list.contains(&p.class.unwrap()))
        };
        let mut pool: Vec<u8> = (0..15)
            .filter(|i| match i {
                5 => has(&[3, 5]),
                9 => self.players.len() > 1,
                13 => has(&[0, 1, 3, 5, 6, 7]),
                _ => true,
            })
            .filter(|i| !self.run.projects.contains(i) || matches!(i, 0..=3 | 5 | 6 | 11 | 13 | 14))
            .collect();
        pool.shuffle(&mut self.rng);
        pool.sort_by_key(|i| self.run.projects.iter().filter(|j| j == &i).count());
        pool.truncate(3);
        self.run.ballot = pool;
        if self.live_decisions() {
            self.run.vote_wave = self.wave;
            self.run.vote_left = 20 * HZ;
        } else {
            self.change("vote", 20);
        }
    }
    fn elect(&mut self) {
        let mut votes: Vec<_> = self
            .run
            .ballot
            .drain(..)
            .map(|key| {
                (
                    self.players
                        .values()
                        .filter(|p| p.online && p.vote == Some(key))
                        .count(),
                    key,
                )
            })
            .collect();
        votes.shuffle(&mut self.rng);
        let winner = votes.iter().max_by_key(|v| v.0).unwrap().1;
        self.install(winner);
        self.run.vote_wave = 0;
        self.run.vote_left = 0;
        if self.phase == "vote" {
            self.change(
                "countdown",
                if self.module_alive("storage") { 2 } else { 3 },
            );
        }
    }
    pub(super) fn install(&mut self, key: u8) {
        self.run.projects.push(key);
        for p in self.players.values_mut() {
            p.stats.projects.push(key);
            if key == 10 {
                p.wallet = p.wallet.saturating_add(300)
            }
            p.recalculate(&self.catalog);
        }
        for o in self
            .objectives
            .iter_mut()
            .filter(|o| o.critical && o.hp > 0.)
        {
            match key {
                6 => {
                    o.armor += 30.;
                    o.max_hp += DEV_MAX * 0.4;
                    o.hp += DEV_MAX * 0.4;
                    o.protection.shield += o.max_hp * 0.15;
                }
                8 => o.reduction = 0.2,
                12 => o.armor += 20.,
                _ => {}
            }
        }
    }
    pub(super) fn emergency(&mut self) {
        if !self.run.emergency_used
            && self.run.projects.contains(&8)
            && let Some(o) = self
                .objectives
                .iter_mut()
                .find(|o| o.critical && o.hp <= 0.)
        {
            o.hp = o.max_hp * 0.2;
            self.run.emergency_used = true;
        }
    }
    /// Advance decision deadlines without affecting phase, movement or ability clocks.
    pub(super) fn decision_tick(&mut self) {
        if !self.live_decisions() {
            return;
        }
        self.advance_live_vote(true);
        let expired: Vec<_> = self
            .players
            .values()
            .filter_map(|p| {
                let o = p.offer.as_ref()?;
                o.expires_at.filter(|&t| t <= self.tick).map(|_| p.id)
            })
            .collect();
        for id in expired {
            self.default_choice(id);
        }
    }
    fn default_choice(&mut self, id: u32) {
        let Some(o) = self.players[&id].offer.as_ref() else {
            return;
        };
        let (offer, keys) = (o.id, o.choices.clone());
        // A live build may evolve between draw and timeout; choose the first
        // still-eligible card rather than silently losing a valid choice.
        for key in keys {
            if self.choose(id, offer, key).is_ok() {
                return;
            }
        }
    }
    // No decision quorum is satisfied by an empty set of online players.
    // step() already freezes when everyone is offline; this additional
    // invariant keeps standalone decision/transition calls safe as well.
    fn everyone_online_has(&self, predicate: impl Fn(&Player) -> bool) -> bool {
        let mut online = self.players.values().filter(|p| p.online);
        online.next().is_some_and(&predicate) && online.all(predicate)
    }
    fn advance_live_vote(&mut self, combat: bool) {
        if self.run.vote_wave == 0 || self.run.ballot.is_empty() {
            return;
        }
        if combat {
            self.run.vote_left = self.run.vote_left.saturating_sub(1);
        }
        if self.run.vote_left == 0 || self.everyone_online_has(|p| p.vote.is_some()) {
            self.elect();
        }
    }
    fn advance_live_intermission(&mut self) {
        self.run.left = self.run.left.saturating_sub(1);
        let expired = self.run.left == 0;
        match self.phase {
            "shop" if expired || self.everyone_online_has(|p| p.confirmed) => {
                // A paid package remains the exact live offer until the
                // player chooses it, including during the next battle.
                let storage = self.wave % 4 == 3 && self.module_alive("storage");
                self.change("countdown", if storage { 2 } else { 3 });
            }
            "reward" if expired || self.everyone_online_has(|p| p.offer.is_none()) => {
                // The very last wave has no next battle. Resolve remaining
                // selections (including disconnected players) before the result.
                let ids: Vec<_> = self.players.keys().copied().collect();
                for id in ids {
                    while let Some(before) = self.players[&id].offer.as_ref().map(|o| o.id) {
                        self.default_choice(id);
                        if self.players[&id]
                            .offer
                            .as_ref()
                            .is_some_and(|o| o.id == before)
                        {
                            break;
                        }
                    }
                }
                if !self.run.ballot.is_empty() {
                    self.elect();
                }
                self.change("won", 0);
            }
            "countdown" if expired => {
                self.wave += 1;
                self.wave_start = self.tick;
                self.phase = "practice";
                self.spawn_wave_after_live_break();
            }
            _ => {}
        }
    }
    pub(super) fn advance_intermission(&mut self) {
        if self.live_decisions() && self.phase != "vote" {
            self.advance_live_intermission();
            return;
        }
        self.run.left = self.run.left.saturating_sub(1);
        let expired = self.run.left == 0;
        match self.phase {
            "reward" | "shop"
                if expired
                    || self.everyone_online_has(|p| {
                        if self.phase == "reward" {
                            p.offer.is_none()
                        } else {
                            p.confirmed
                        }
                    }) =>
            {
                let pending: Vec<_> = self
                    .players
                    .values()
                    .filter_map(|p| p.offer.as_ref().map(|o| (p.id, o.id, o.choices[0].clone())))
                    .collect();
                for (id, o, k) in pending {
                    let _ = self.choose(id, o, k);
                }
                if self.phase == "reward" {
                    if self.mode == Mode::Campaign && self.wave == 36 {
                        self.change("won", 0)
                    } else {
                        self.change("shop", 45)
                    }
                } else if self.wave % 4 == 3 {
                    self.ballot()
                } else {
                    self.change("countdown", 3)
                }
            }
            "vote" if expired || self.everyone_online_has(|p| p.vote.is_some()) => self.elect(),
            "countdown" if expired => {
                self.wave += 1;
                self.wave_start = self.tick;
                self.phase = "practice";
                self.spawn_wave();
            }
            _ => {}
        }
    }
}
