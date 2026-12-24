use serde::Deserialize;
use std::collections::{HashMap, HashSet};

// Beta 3 balance override, deliberately separate from the archived design.
// A 360-degree talent cannot have the same hit budget as an aimed front.
pub(crate) const PUSHER_RING_PERCENT: u32 = 20;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Rule {
    Learned(String),
    Cap(String),
    Absent(String),
    PlayersMin(usize),
    All(Vec<Rule>),
    Any(Vec<Rule>),
}

#[derive(Default)]
pub struct Build<'a> {
    pub class: &'a str,
    pub players: usize,
    pub levels: HashMap<&'a str, u32>,
    pub capabilities: HashSet<&'a str>,
}

impl Rule {
    fn passes(&self, b: &Build) -> bool {
        match self {
            Self::Learned(id) => {
                b.levels.get(id.as_str()).copied().unwrap_or(0) > 0
                    || b.capabilities.contains(id.as_str())
            }
            Self::Cap(key) => b.capabilities.contains(key.as_str()),
            Self::Absent(key) => !b.capabilities.contains(key.as_str()),
            Self::PlayersMin(n) => b.players >= *n,
            Self::All(rules) => rules.iter().all(|r| r.passes(b)),
            Self::Any(rules) => rules.iter().any(|r| r.passes(b)),
        }
    }
}

#[derive(Deserialize)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub effect: String,
    pub source: String,
    pub scope: String,
    pub rarity: String,
    pub max_level: Option<u32>,
    pub(crate) requires_text: String,
}

#[derive(Deserialize)]
pub struct Modifier {
    pub stat: String,
    pub values: Vec<(f64, String)>,
}

#[derive(Deserialize)]
pub struct Effect {
    pub route: String,
    pub shape: String,
    pub params: serde_json::Value,
    #[serde(default)]
    pub grants: Vec<String>,
}

pub struct Catalog {
    pub effects: HashMap<String, Effect>,
    pub cards: HashMap<String, Card>,
    rules: HashMap<String, Rule>,
    pub shop: HashMap<String, Modifier>,
}

impl Catalog {
    pub fn load() -> Self {
        #[derive(Deserialize)]
        struct Design {
            talents: Vec<Card>,
        }
        let doc: Design =
            serde_json::from_str(include_str!("../../docs/v2/spec/talents.json")).unwrap();
        let rules: HashMap<String, Rule> =
            serde_json::from_str(include_str!("../data/requirements.json")).unwrap();
        let shop: HashMap<String, Modifier> =
            serde_json::from_str(include_str!("../data/shop.json")).unwrap();
        let mut cards = HashMap::new();
        for mut c in doc.talents {
            if c.id == "pusher.wave.006" {
                c.effect = format!("Дополнительная круговая волна с {PUSHER_RING_PERCENT}% урона");
            }
            assert_eq!(rules.contains_key(&c.id), !c.requires_text.is_empty());
            assert_eq!(shop.contains_key(&c.id), c.source == "shop");
            assert!(cards.insert(c.id.clone(), c).is_none());
        }
        let mut effects: HashMap<String, Effect> =
            serde_json::from_str(include_str!("../data/effects.json")).unwrap();
        effects.get_mut("pusher.wave.006").unwrap().params =
            serde_json::json!([format!("{PUSHER_RING_PERCENT}%")]);
        assert_eq!(cards.len(), effects.len());
        assert!(cards.keys().all(|id| effects.contains_key(id)));
        Self {
            cards,
            rules,
            shop,
            effects,
        }
    }

    /// Rebuild from server-owned levels. Free unlocks count for dependencies, not purchased levels.
    pub fn build<'a>(
        &'a self,
        class: &'a str,
        players: usize,
        levels: HashMap<&'a str, u32>,
    ) -> Build<'a> {
        let mut capabilities = HashSet::new();
        if class == "deployer" {
            capabilities.insert("barrier");
        }
        for (&id, &n) in &levels {
            if n == 0
                || !self
                    .cards
                    .get(id)
                    .is_some_and(|c| c.scope == "common" || c.scope == class)
            {
                continue;
            }
            capabilities.extend(self.effects[id].grants.iter().map(String::as_str));
        }
        Build {
            class,
            players,
            capabilities,
            levels,
        }
    }

    /// Design eligibility only. The live drop pool also needs a tested effect implementation.
    pub fn eligible(&self, id: &str, source: &str, b: &Build) -> bool {
        let Some(c) = self.cards.get(id) else {
            return false;
        };
        crate::CLASSES.contains(&b.class)
            && (1..=8).contains(&b.players)
            && c.source == source
            && (c.scope == "common" || c.scope == b.class)
            && c.max_level
                .is_none_or(|n| b.levels.get(id).copied().unwrap_or(0) < n)
            && self.rules.get(id).is_none_or(|r| r.passes(b))
    }
}

// Resolve prerequisites into a temporary copy. Never leave a partial build on error.
impl Catalog {
    pub(crate) fn plan(
        &self,
        class: &str,
        n: usize,
        levels: &mut std::collections::BTreeMap<String, u32>,
        id: &str,
        level: u32,
        auto: bool,
        depth: u32,
    ) -> Result<(), &'static str> {
        let c = self.cards.get(id).ok_or("unavailable")?;
        if depth > 16
            || c.max_level.is_some_and(|cap| level > cap)
            || (c.scope != "common" && c.scope != class)
        {
            return Err("ineligible");
        }
        if auto && let Some(rule) = self.rules.get(id) {
            self.prepare(class, n, levels, rule, depth + 1)?;
        }
        let build = self.build(
            class,
            n,
            levels.iter().map(|(k, &v)| (k.as_str(), v)).collect(),
        );
        if !self.eligible(id, &c.source, &build) {
            return Err("ineligible");
        }
        levels.insert(id.to_owned(), level);
        Ok(())
    }
    fn prepare(
        &self,
        class: &str,
        n: usize,
        levels: &mut std::collections::BTreeMap<String, u32>,
        rule: &Rule,
        depth: u32,
    ) -> Result<(), &'static str> {
        let b = self.build(
            class,
            n,
            levels.iter().map(|(k, &v)| (k.as_str(), v)).collect(),
        );
        if rule.passes(&b) {
            return Ok(());
        }
        match rule {
            Rule::Learned(id) => self.plan(class, n, levels, id, 1, true, depth),
            Rule::Cap(key) => {
                let mut options: Vec<_> = self
                    .effects
                    .iter()
                    .filter(|(_, e)| e.grants.contains(key))
                    .map(|(k, _)| k)
                    .collect();
                options.sort_by_key(|k| (self.cards[*k].source == "boss", *k));
                for k in options {
                    if self.rules.contains_key(k) && depth > 4 {
                        continue;
                    }
                    let mut trial = levels.clone();
                    if self.plan(class, n, &mut trial, k, 1, true, depth).is_ok() {
                        *levels = trial;
                        return Ok(());
                    }
                }
                Err("ineligible")
            }
            Rule::All(rs) => rs
                .iter()
                .try_for_each(|r| self.prepare(class, n, levels, r, depth)),
            Rule::Any(rs) => {
                for r in rs {
                    let mut trial = levels.clone();
                    if self.prepare(class, n, &mut trial, r, depth).is_ok() {
                        *levels = trial;
                        return Ok(());
                    }
                }
                Err("ineligible")
            }
            _ => Err("ineligible"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn derived_unlocks() {
        let cat = Catalog::load();
        let b = cat.build("compiler", 1, HashMap::from([("compiler.boss.003", 1)]));
        assert!(cat.eligible("compiler.wave.022", "wave", &b));
        assert!(!b.levels.contains_key("compiler.wave.021"));
        let b = cat.build(
            "orchestrator",
            1,
            HashMap::from([("orchestrator.wave.053", 1)]),
        );
        assert!(!cat.eligible("orchestrator.wave.051", "wave", &b));
        assert!(cat.eligible("orchestrator.wave.052", "wave", &b));
        let b = cat.build("patcher", 1, HashMap::from([("patcher.wave.043", 1)]));
        assert!(cat.eligible("patcher.wave.056", "wave", &b));
        assert!(!cat.eligible("patcher.wave.057", "wave", &b));
    }

    #[test]
    fn every_design_card_reachable_and_routed() {
        let cat = Catalog::load();
        for class in crate::CLASSES {
            let mut levels = HashMap::new();
            loop {
                let b = cat.build(class, 2, levels.clone());
                let old = levels.len();
                for (id, c) in &cat.cards {
                    // Visit the capped plasma pool before selecting its irreversible unlock.
                    if id == "orchestrator.wave.053"
                        && !b.levels.contains_key("orchestrator.wave.051")
                    {
                        continue;
                    }
                    if cat.eligible(id, &c.source, &b) {
                        let route = &cat.effects[id];
                        assert!(!route.shape.is_empty() && !route.route.is_empty());
                        assert_eq!(route.params.is_object(), c.source == "shop");
                        levels.insert(id.as_str(), 1);
                    }
                }
                if levels.len() == old {
                    break;
                }
            }
            for c in cat
                .cards
                .values()
                .filter(|c| c.scope == "common" || c.scope == class)
            {
                assert!(levels.contains_key(c.id.as_str()), "unreachable {}", c.id);
            }
        }
    }
    #[test]
    fn pools_and_levels() {
        let cat = Catalog::load();
        assert_eq!(cat.cards.len(), 1044);
        for class in crate::CLASSES {
            let b = Build {
                class,
                players: 1,
                ..Default::default()
            };
            assert_eq!(
                cat.cards
                    .keys()
                    .filter(|id| cat.eligible(id, "boss", &b))
                    .count(),
                30
            );
        }
        for (id, c) in &cat.cards {
            let mut b = Build {
                class: &c.scope,
                players: 2,
                ..Default::default()
            };
            assert!(!cat.eligible(id, "wrong", &b));
            if let Some(max) = c.max_level {
                b.levels.insert(id, max);
                assert!(!cat.eligible(id, &c.source, &b));
            }
        }
        assert_eq!(cat.shop["spammer.shop.002"].values.len(), 2);
    }

    #[test]
    fn capability_and_flag_rules() {
        let cat = Catalog::load();
        let mut b = Build {
            class: "context",
            players: 1,
            ..Default::default()
        };
        assert!(!cat.eligible("common.wave.002", "wave", &b));
        b.players = 2;
        assert!(cat.eligible("common.wave.002", "wave", &b));
        b.capabilities.insert("orbs");
        assert!(cat.eligible("context.wave.005", "wave", &b));
        assert!(!cat.eligible("context.wave.027", "wave", &b));
        b.capabilities.insert("strips");
        assert!(cat.eligible("context.wave.027", "wave", &b));
        b.class = "orchestrator";
        b.capabilities.insert("plasma");
        assert!(cat.eligible("orchestrator.wave.051", "wave", &b));
        b.capabilities.insert("unlimited_plasma");
        assert!(!cat.eligible("orchestrator.wave.051", "wave", &b));
        b.class = "deployer";
        b.levels.insert("deployer.wave.022", 1);
        assert!(!cat.eligible("deployer.wave.031", "wave", &b));
        let node = cat
            .cards
            .values()
            .find(|c| c.name == "Вычислительный узел" && c.scope == "deployer")
            .unwrap();
        b.levels.insert(&node.id, 1);
        assert!(cat.eligible("deployer.wave.031", "wave", &b));
    }
}
