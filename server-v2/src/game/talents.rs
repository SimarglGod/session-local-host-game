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
    "patcher.boss.003",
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
    pub(super) fn playable(&self) -> Vec<Value> {
        ACTIVE.iter().map(|&id|{
            let c=&self.catalog.cards[id];
            json!({"id":id,"name":c.name,"scope":c.scope,"effect":c.effect,"rarity":c.rarity,"requires":c.requires_text,"max":c.max_level})
        }).collect()
    }
    pub(super) fn grant(&mut self, host: u32, player: u32, key: String) -> Result<()> {
        if host != self.host {
            return Err("host_only");
        }
        if self.phase != "practice" || self.mode != Mode::Sandbox {
            return Err("not_sandbox");
        }
        if !ACTIVE.contains(&key.as_str()) {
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
        p.refresh_build();
        Ok(())
    }
}
