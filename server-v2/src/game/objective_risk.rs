//! Current, already-visible warning footprints intersecting a critical goal.
//! This is not a damage forecast: a following zone, a dead source or an
//! intervening effect may change its position or cancel it before activation.
use super::*;

#[derive(Serialize)]
pub(super) struct ObjectiveRisk {
    target: u32,
    zones: usize,
    at: u32,
    threat: u32,
    source: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    art: Option<&'static str>,
}

impl Game {
    pub(super) fn objective_risks(&self) -> Vec<ObjectiveRisk> {
        if self.threats.is_empty() || matches!(self.phase, "lobby" | "won" | "lost") {
            return Vec::new();
        }
        self.objectives
            .iter()
            .filter(|o| o.critical && o.hp > 0.)
            .filter_map(|o| {
                let mut zones = 0;
                let mut nearest: Option<&Threat> = None;
                for t in &self.threats {
                    if !t.hits_objectives
                        || self.tick >= t.active
                        || t.damage <= 0.
                        || t.objective_multiplier <= 0.
                        || (o.x - t.x).hypot(o.y - t.y) > t.r + o.r
                    {
                        continue;
                    }
                    zones += 1;
                    if nearest.is_none_or(|n| (t.active, t.id) < (n.active, n.id)) {
                        nearest = Some(t);
                    }
                }
                nearest.map(|t| ObjectiveRisk {
                    target: o.id,
                    zones,
                    at: t.active,
                    threat: t.id,
                    source: t.source,
                    art: self.journal.objective_sources.get(&t.source).copied(),
                })
            })
            .collect()
    }
}
