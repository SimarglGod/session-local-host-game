use serde::Deserialize;
use std::collections::{HashMap, HashSet};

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
            Self::Learned(id) => b.levels.get(id.as_str()).copied().unwrap_or(0) > 0,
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
    requires_text: String,
}

#[derive(Deserialize)]
pub struct Modifier {
    pub stat: String,
    pub values: Vec<(f64, String)>,
}

pub struct Catalog {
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
        for c in doc.talents {
            assert_eq!(rules.contains_key(&c.id), !c.requires_text.is_empty());
            assert_eq!(shop.contains_key(&c.id), c.source == "shop");
            assert!(cards.insert(c.id.clone(), c).is_none());
        }
        Self { cards, rules, shop }
    }

    /// Design eligibility only. The live drop pool also needs a tested effect implementation.
    pub fn eligible(&self, id: &str, source: &str, b: &Build) -> bool {
        let Some(c) = self.cards.get(id) else {
            return false;
        };
        c.source == source
            && (c.scope == "common" || c.scope == b.class)
            && c.max_level
                .is_none_or(|n| b.levels.get(id).copied().unwrap_or(0) < n)
            && self.rules.get(id).is_none_or(|r| r.passes(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
