//! One reserve per ability and recipient. Repeating pulses replenish rather
//! than stack. Only conversion effects and explicit grants accumulate.
use super::*;

// Order is also the spend order: renewable barriers before earned reserves.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Source {
    Aura,
    Generator,
    Station,
    Module,
    Injection,
    Serum,
    Buffer,
    Shift,
    SharedShift,
    Overload,
    Reserve,
    HealthReserve,
    MedicalSurplus,
    ProtectiveSurplus,
    Beam,
    Resonance,
    Sandbox,
}

#[derive(Default, Serialize)]
pub(super) struct Barriers(BTreeMap<Source, f32>);

impl Barriers {
    pub(super) fn contains(&self, source: Source) -> bool {
        self.0.get(&source).is_some_and(|&amount| amount > 0.)
    }

    pub fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn refresh(&mut self, total: &mut f32, source: Source, amount: f32) {
        if amount <= 0. {
            return;
        }
        let current = self.0.entry(source).or_default();
        if *current < amount {
            *current = amount;
            *total = self.0.values().sum();
        }
    }

    pub fn spend(&mut self, total: &mut f32, mut amount: f32) {
        if self.empty() || amount <= 0. {
            return;
        }
        if *total <= 0. {
            self.0.clear();
            return;
        }
        self.0.retain(|_, remaining| {
            let spent = amount.min(*remaining);
            *remaining -= spent;
            amount -= spent;
            *remaining > 0.
        });
        *total = self.0.values().sum();
    }
}

impl Player {
    pub(super) fn replenish(&mut self, source: Source, amount: f32) {
        self.barriers
            .refresh(&mut self.protection.shield, source, amount);
    }
    pub(super) fn bank(&mut self, source: Source, amount: f32, limit: f32) {
        if amount <= 0. {
            return;
        }
        let previous = self.barriers.0.get(&source).copied().unwrap_or_default();
        self.replenish(source, (previous + amount).min(limit));
    }
    // Local to the converting talent. Never limits the player's total shield.
    pub(super) fn convert(&mut self, source: Source, amount: f32) {
        self.bank(
            source,
            amount * self.shield(),
            0.5 * self.max_hp as f32 * self.shield(),
        );
    }
}
