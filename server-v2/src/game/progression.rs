//! Intermissions have their own clock. Combat time and cooldowns stand still.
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
}

#[derive(Serialize, Default)]
pub struct Run {
    pub difficulty: u8,
    pub left: u32,
    pub ballot: Vec<u8>,
    pub projects: Vec<u8>,
    pub emergency_used: bool,
    pub budget: u32,
    pub credited: u32,
    pub remaining: u32,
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
}
#[derive(Serialize)]
pub(super) struct Offer {
    pub id: u32,
    pub choices: Vec<String>,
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
    pub fn intermission(&self) -> bool {
        matches!(self.phase, "reward" | "shop" | "vote" | "countdown")
    }
    fn change(&mut self, phase: &'static str, seconds: u32) {
        self.phase = phase;
        self.run.left = seconds * HZ;
    }
    fn pay(&mut self, n: u32) {
        for p in self.players.values_mut() {
            p.wallet = p.wallet.saturating_add(n)
        }
        self.run.credited += n;
    }
    pub(super) fn credit(&mut self) {
        let mut removed = 0;
        for e in self.enemies.iter().filter(|e| e.hp <= 0.) {
            self.run.killed += e.weight;
            removed += 1;
        }
        self.run.remaining = self.run.remaining.saturating_sub(removed);
        if self.run.total > 0 {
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
    pub(super) fn draw(&mut self, id: u32, source: &str, price: u32, focus: &str) -> Result<()> {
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
            let prefer = (source == "wave" && self.wave <= 3 && slot == 0
                || source == "boss" && slot < quota)
                && pool.iter().any(|c| c.3);
            let intro = |c: &(&str, &str, usize, bool)| {
                c.3 && p.level(c.0) == 0 && opening(p.class.unwrap(), c.0)
            };
            let fresh = source == "wave"
                && self.wave <= 3
                && slot == 0
                && !self.run.introduced.contains(&id)
                && pool.iter().any(intro)
                && (self.wave == 3 || self.rng.clone().random_ratio(1, 4 - self.wave));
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
                    if source == "wave"
                        && self.wave <= 3
                        && pool.iter().any(|c| c.0 == key && intro(c))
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
                return self.draw(id, "wave", 0, "any");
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
        self.players.get_mut(&id).unwrap().offer = Some(Offer {
            preview,
            id: self.next,
            choices,
        });
        Ok(())
    }
    pub(super) fn rewards(&mut self) {
        self.pay(self.run.budget - self.run.credited);
        self.change("reward", 45);
        self.bullets.clear();
        self.threats.clear();
        self.sweeps.clear();
        let source = if self.wave % 4 == 0 { "boss" } else { "wave" };
        for id in self.players.keys().copied().collect::<Vec<_>>() {
            let p = self.players.get_mut(&id).unwrap();
            p.stats.completed = self.wave;
            p.stop_input();
            p.confirmed = false;
            p.vote = None;
            p.recalculate(&self.catalog);
            let _ = self.draw(id, source, 0, "any");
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
    pub(super) fn choose(&mut self, id: u32, offer: u32, talent: String) -> Result<()> {
        if !matches!(self.phase, "reward" | "shop")
            || !self.players[&id]
                .offer
                .as_ref()
                .is_some_and(|o| o.id == offer && o.choices.contains(&talent))
        {
            return Err("invalid_offer");
        }
        self.apply_card(id, talent)?;
        self.players.get_mut(&id).unwrap().offer = None;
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
        recipient.wallet = recipient.wallet.checked_add(amount).ok_or("invalid_tx")?;
        let p = self.players.get_mut(&id).unwrap();
        p.wallet -= amount;
        p.last_tx = tx;
        Ok(())
    }
    pub(super) fn proceed(&mut self, id: u32, wave: u32) -> Result<()> {
        self.shopping(id, wave)?;
        self.players.get_mut(&id).unwrap().confirmed = true;
        Ok(())
    }
    pub(super) fn vote(&mut self, id: u32, wave: u32, project: u8) -> Result<()> {
        if self.phase != "vote"
            || wave != self.wave
            || !self.run.ballot.contains(&project)
            || self.players[&id].vote.is_some()
        {
            return Err("invalid_vote");
        }
        self.players.get_mut(&id).unwrap().vote = Some(project);
        Ok(())
    }
    fn ballot(&mut self) {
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
        self.change("vote", 20);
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
        self.change(
            "countdown",
            if self.module_alive("storage") { 2 } else { 3 },
        );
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
    pub(super) fn advance_intermission(&mut self) {
        self.run.left = self.run.left.saturating_sub(1);
        let expired = self.run.left == 0;
        let connected = || self.players.values().filter(|p| p.online);
        match self.phase {
            "reward" | "shop"
                if expired
                    || connected().all(|p| {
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
            "vote" if expired || connected().all(|p| p.vote.is_some()) => self.elect(),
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
