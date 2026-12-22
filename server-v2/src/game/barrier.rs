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
    // Damage removed by a generator's shared pool, not a local reserve.
    GeneratorPool,
}
impl Source {
    pub(super) const ALL: [Self; 18] = [
        Self::Aura,
        Self::Generator,
        Self::Station,
        Self::Module,
        Self::Injection,
        Self::Serum,
        Self::Buffer,
        Self::Shift,
        Self::SharedShift,
        Self::Overload,
        Self::Reserve,
        Self::HealthReserve,
        Self::MedicalSurplus,
        Self::ProtectiveSurplus,
        Self::Beam,
        Self::Resonance,
        Self::Sandbox,
        Self::GeneratorPool,
    ];
    // Classes are unique in a room. Personal reserves belong to their
    // recipient/structure owner; shared sources belong to the provider.
    pub(super) fn provider_class(self) -> Option<usize> {
        match self {
            Self::Aura | Self::Overload | Self::ProtectiveSurplus => Some(2),
            Self::Generator | Self::Station | Self::SharedShift | Self::GeneratorPool => Some(5),
            Self::Module | Self::MedicalSurplus => Some(3),
            Self::Injection | Self::Serum | Self::HealthReserve => Some(7),
            _ => None,
        }
    }
}

#[derive(Default, Serialize)]
#[serde(transparent)]
pub(super) struct Barriers(BTreeMap<Source, f32>, #[serde(skip)] [f32; 18]);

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

    pub(super) fn bank(&mut self, total: &mut f32, source: Source, amount: f32, limit: f32) {
        if amount > 0. {
            let previous = self.0.get(&source).copied().unwrap_or_default();
            self.refresh(total, source, (previous + amount).min(limit));
        }
    }

    pub fn spend(&mut self, total: &mut f32, mut amount: f32) {
        if self.empty() || amount <= 0. {
            return;
        }
        let exhausted = *total <= 0.;
        let credited = &mut self.1;
        self.0.retain(|source, remaining| {
            let spent = amount.min(*remaining);
            credited[*source as usize] += spent;
            *remaining -= spent;
            amount -= spent;
            *remaining > 0.
        });
        if exhausted {
            self.0.clear();
        } else {
            *total = self.0.values().sum();
        }
    }
    pub(super) fn take_spent(&mut self) -> impl Iterator<Item = (Source, f32)> {
        Source::ALL
            .into_iter()
            .zip(std::mem::take(&mut self.1))
            .filter(|&(_, amount)| amount > 0.)
    }
}

impl Player {
    pub(super) fn replenish(&mut self, source: Source, amount: f32) {
        self.barriers
            .refresh(&mut self.protection.shield, source, amount);
    }
    pub(super) fn bank(&mut self, source: Source, amount: f32, limit: f32) {
        self.barriers
            .bank(&mut self.protection.shield, source, amount, limit);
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
