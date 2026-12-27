use super::{Game, HZ, Player};
use serde::{Serialize, Serializer, ser::SerializeStruct};

pub(super) const REVIVE: u32 = HZ * 5 / 2;
pub(super) const REACH: f32 = 70.;

#[derive(Serialize)]
pub(super) struct AgentRescue {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manual_at: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub medical_ticks: Option<u32>,
}

#[derive(Default)]
pub struct Protection {
    pub shield: f32,
    pub immune_until: u32,
    // Temporary allied reserve, separate from a creature's natural shield.
    pub(super) ally_shield: f32,
}
impl Serialize for Protection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("Protection", 2)?;
        state.serialize_field("shield", &self.total_shield())?;
        state.serialize_field("immune_until", &self.immune_until)?;
        state.end()
    }
}
impl Protection {
    pub(super) fn total_shield(&self) -> f32 {
        self.shield + self.ally_shield
    }

    /// Health and shields are reconciled on the server. Returns actual damage without overkill.
    pub fn damage(&mut self, hp: &mut f32, tick: u32, raw: f32, armor: f32) -> f32 {
        if tick < self.immune_until || *hp <= 0. {
            return 0.;
        }
        let amount = raw.max(0.) * 100. / (100. + armor.max(0.));
        let ally = self.ally_shield.min(amount);
        self.ally_shield -= ally;
        let remaining = amount - ally;
        let blocked = self.shield.min(remaining);
        self.shield -= blocked;
        let lost = (*hp).min(remaining - blocked);
        *hp -= lost;
        lost + blocked + ally
    }
}

pub(super) fn heal(hp: &mut f32, max: f32, amount: f32) -> f32 {
    if *hp <= 0. {
        return 0.;
    }
    let gain = (max - *hp).max(0.).min(amount.max(0.));
    *hp += gain;
    gain
}

impl Player {
    pub(super) fn revive(&mut self, tick: u32, ratio: f32) {
        self.hp = self.max_hp as f32 * ratio;
        self.downed_until = 0;
        self.dead = false;
        self.rescue = 0;
        self.rescue_progress = 0.;
        self.helper = None;
        self.agent_rescue = None;
        self.army.clear_medical_rescue();
        self.protection.immune_until = tick + 2 * HZ;
        self.stop_input();
        self.walk_velocity = [0.; 2];
        self.enemy_drift = [0.; 2];
    }
}

impl Game {
    pub(super) fn rescue_step(&mut self) {
        let now = self.tick;
        // A rescuer can help one target at a time. Ties resolve by stable player ID.
        let mut assisting = Vec::new();
        for p in self
            .players
            .values()
            .filter(|p| p.online && p.hp > 0. && p.interact)
        {
            let pick = self
                .players
                .values()
                .filter(|q| q.downed_until > now)
                .filter_map(|q| {
                    let d = (p.x - q.x).hypot(p.y - q.y);
                    let visible = (1..=7).all(|i| {
                        let t = i as f32 / 8.;
                        self.map
                            .free(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y), 1.)
                    });
                    (d <= REACH && visible).then_some((q.id, d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((id, _)) = pick {
                assisting.push((
                    id,
                    p.id,
                    1. + 0.3 * p.w(2) + 0.75 * p.project(9),
                    p.project(9) > 0.,
                ));
            }
        }
        for p in self.players.values_mut().filter(|p| p.downed_until != 0) {
            if now >= p.downed_until {
                p.dead = true;
                p.downed_until = 0;
                p.helper = None;
                p.rescue = 0;
                p.rescue_progress = 0.;
                self.journal
                    .record(now, "death", p.id, p.id, [p.x, p.y], 0.);
                continue;
            }
            let helper = assisting.iter().find(|item| item.0 == p.id);
            let (speed, program) = helper.map_or((1., false), |h| (h.2, h.3));
            let helper = helper.map(|h| h.1);
            if helper != p.helper {
                p.rescue = 0;
                p.rescue_progress = 0.;
                p.helper = helper;
            }
            if let Some(id) = helper {
                p.rescue += 1;
                let completed = p.rescue as f32 * speed;
                p.rescue_progress = (completed / REVIVE as f32).min(1.);
                if completed >= REVIVE as f32 {
                    p.revive(now, if program { 0.75 } else { 0.4 });
                    if program {
                        p.protection.immune_until = now + 4 * HZ;
                    }
                    self.journal
                        .record(now, "revived", id, p.id, [p.x, p.y], p.hp);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shields_and_actual_damage() {
        let mut hp = 100.;
        let mut defense = Protection {
            shield: 50000.,
            immune_until: 50,
            ..Default::default()
        };
        assert_eq!(defense.damage(&mut hp, 49, 100., 0.), 0.);
        assert_eq!(defense.damage(&mut hp, 50, 100000., 100.), 50000.);
        assert_eq!(hp, 100.);
        assert_eq!(defense.damage(&mut hp, 51, 60., 0.), 60.);
        assert_eq!(heal(&mut hp, 100., 200.), 60.);
        assert_eq!(defense.damage(&mut hp, 52, 500., -30.), 100.);
        assert_eq!(heal(&mut hp, 100., 20.), 0.);
    }
}
