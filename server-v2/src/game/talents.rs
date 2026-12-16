//! Explicit live allowlist. Design metadata alone never enables a grant.
use super::*;
pub(super) const ACTIVE: &[&str] = &[
    "spammer.wave.001",
    "spammer.wave.005",
    "spammer.wave.023",
    "spammer.wave.027",
    "spammer.wave.028",
    "spammer.wave.031",
    "spammer.wave.033",
    "spammer.wave.040",
    "autocomplete.wave.001",
    "autocomplete.wave.003",
    "autocomplete.wave.014",
    "autocomplete.wave.015",
    "autocomplete.wave.016",
    "autocomplete.wave.017",
    "autocomplete.wave.019",
    "autocomplete.wave.020",
    "autocomplete.wave.021",
    "autocomplete.wave.022",
    "autocomplete.wave.023",
    "autocomplete.wave.031",
    "autocomplete.wave.034",
    "autocomplete.wave.053",
    "autocomplete.wave.056",
    "context.wave.001",
    "context.wave.002",
    "context.wave.004",
    "context.wave.005",
    "context.wave.006",
    "context.wave.007",
    "context.wave.008",
    "context.wave.009",
    "context.wave.011",
    "context.wave.012",
    "context.wave.015",
    "context.wave.016",
    "context.wave.017",
    "context.wave.018",
    "context.wave.019",
    "context.wave.020",
    "context.wave.021",
    "context.wave.022",
    "context.wave.023",
    "context.wave.024",
    "context.wave.025",
    "context.wave.026",
    "context.wave.029",
    "context.wave.047",
    "context.wave.048",
    "context.wave.049",
    "context.wave.050",
    "context.wave.051",
    "context.wave.052",
    "context.wave.053",
    "context.wave.054",
    "context.wave.055",
    "orchestrator.wave.001",
    "orchestrator.wave.002",
    "orchestrator.wave.004",
    "orchestrator.wave.017",
    "compiler.wave.001",
    "deployer.wave.008",
    "deployer.wave.034",
    "deployer.wave.035",
    "pusher.wave.015",
    "patcher.wave.049",
    "patcher.wave.050",
    "spammer.boss.002",
    "spammer.boss.005",
    "spammer.boss.008",
    "spammer.boss.014",
    "autocomplete.boss.002",
    "autocomplete.boss.003",
    "autocomplete.boss.007",
    "autocomplete.boss.015",
    "compiler.boss.005",
    "compiler.boss.011",
    "compiler.boss.012",
    "compiler.boss.015",
    "orchestrator.boss.002",
    "orchestrator.boss.003",
    "orchestrator.boss.006",
    "deployer.boss.002",
    "deployer.boss.006",
    "deployer.boss.013",
    "context.boss.003",
    "context.boss.008",
    "context.boss.012",
    "context.boss.015",
    "pusher.boss.001",
    "pusher.boss.005",
    "pusher.boss.010",
    "pusher.boss.014",
    "patcher.boss.003",
    "patcher.wave.001",
    "patcher.wave.002",
    "patcher.wave.003",
    "patcher.wave.004",
    "patcher.wave.005",
    "patcher.wave.006",
    "patcher.wave.007",
    "patcher.wave.009",
    "patcher.wave.010",
    "patcher.wave.011",
    "patcher.wave.012",
    "patcher.wave.014",
    "patcher.wave.015",
    "patcher.wave.017",
    "patcher.wave.018",
    "patcher.wave.019",
    "patcher.wave.020",
    "patcher.wave.021",
    "patcher.wave.022",
    "patcher.wave.023",
    "patcher.wave.024",
    "patcher.wave.025",
    "patcher.wave.027",
    "patcher.wave.032",
    "patcher.wave.053",
    "patcher.wave.054",
    "patcher.wave.055",
    "patcher.wave.057",
    "patcher.wave.058",
    "patcher.wave.059",
    "patcher.wave.060",
    "patcher.wave.061",
    "patcher.wave.062",
    "patcher.wave.064",
    "patcher.wave.065",
    "patcher.wave.067",
    "patcher.wave.076",
    "patcher.boss.004",
    "patcher.boss.008",
    "patcher.boss.011",
    "patcher.boss.012",
];

impl Player {
    pub(super) fn refresh_build(&mut self) {
        match self.class {
            Some(0) => {
                let count = self.shots();
                let spread = if self.level("spammer.wave.040") > 0 {
                    1.25
                } else if self.level("spammer.wave.005") > 0 {
                    0.72
                } else {
                    (count - 1) as f32 * 0.08
                };
                self.kit.volley = Some((count, spread));
            }
            Some(1) => self.kit.volley = Some((self.rockets(), (self.rockets() - 1) as f32 * 0.14)),
            Some(6) => self.kit.threshold = Some(8 - self.level("pusher.wave.015")),
            Some(7) => {
                self.kit.formula = Some((
                    self.dosage(100),
                    self.dosage(0),
                    20 * self.level("patcher.wave.049"),
                ))
            }
            _ => {}
        }
    }
    pub(super) fn level(&self, key: &str) -> u32 {
        self.levels.get(key).copied().unwrap_or_default()
    }
    pub(super) fn barrels(&self) -> u32 {
        1 + self.level("deployer.wave.034") + 4 * self.level("deployer.wave.035")
    }
    pub(super) fn shots(&self) -> u32 {
        1 + self.level("spammer.wave.001")
            + 3 * self.level("spammer.wave.005")
            + 5 * self.level("spammer.wave.040")
    }
    pub(super) fn rockets(&self) -> u32 {
        1 + self.level("autocomplete.wave.001") + 3 * self.level("autocomplete.wave.003")
    }
    pub(super) fn dosage(&self, roll: u32) -> u32 {
        (1 + u32::from(roll < 20 * self.level("patcher.wave.049")))
            * (1 + self.level("patcher.wave.050"))
            * (1 + 2 * self.level("patcher.boss.003"))
    }
}
impl Game {
    pub(super) fn supported(&self, key: &str) -> bool {
        ACTIVE.contains(&key)
            || stats::WAVE.contains(&key)
            || stats::BOSS.contains(&key)
            || self.catalog.shop.contains_key(key)
    }
    pub(super) fn playable(&self) -> Vec<Value> {
        let mut keys: Vec<_> = self
            .catalog
            .cards
            .keys()
            .map(String::as_str)
            .filter(|k| self.supported(k))
            .collect();
        keys.sort();
        keys.into_iter().map(|id|{
            let c=&self.catalog.cards[id];
            json!({"id":id,"name":c.name,"scope":c.scope,"source":c.source,"effect":c.effect,"rarity":c.rarity,"requires":c.requires_text,"max":c.max_level})
        }).collect()
    }
    pub(super) fn grant(&mut self, host: u32, player: u32, key: String) -> Result<()> {
        if host != self.host {
            return Err("host_only");
        }
        if self.phase != "practice" || self.mode != Mode::Sandbox {
            return Err("not_sandbox");
        }
        self.apply_card(player, key)
    }
    pub(super) fn apply_card(&mut self, player: u32, key: String) -> Result<()> {
        if !self.supported(&key) {
            return Err("unavailable");
        }
        let n = self.players.len();
        let p = self.players.get_mut(&player).ok_or("unknown_player")?;
        let build = self.catalog.build(
            CLASSES[p.class.unwrap()],
            n,
            p.levels.iter().map(|(k, &v)| (k.as_str(), v)).collect(),
        );
        if !self
            .catalog
            .eligible(&key, &self.catalog.cards[&key].source, &build)
        {
            return Err("ineligible");
        }
        *p.levels.entry(key).or_default() += 1;
        p.recalculate(&self.catalog);
        Ok(())
    }
}
