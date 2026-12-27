//! Authoritative end-of-session defense loss accounting. No extra combat
//! fields in live snapshots, no speculative attribution from visible bodies.
use super::*;

#[derive(Clone, Copy, Default, Serialize)]
struct Loss {
    hp: f64,
    shield: f64,
    hits: u64,
}
impl Loss {
    fn add(&mut self, hp: f64, shield: f64) {
        self.hp += hp;
        self.shield += shield;
        self.hits = self.hits.saturating_add(1);
    }
}
#[derive(Clone, Copy, Serialize)]
struct LastHit {
    tick: u32,
    art: Option<&'static str>,
    attack: &'static str,
    actor: u32,
    owner: u32,
    hp: f64,
    shield: f64,
    amount: f32,
}
#[derive(Default)]
pub(super) struct GoalLoss {
    total: Loss,
    sources: BTreeMap<(Option<&'static str>, &'static str), Loss>,
    last: Option<LastHit>,
}
impl GoalLoss {
    pub(super) fn record(
        &mut self,
        tick: u32,
        art: Option<&'static str>,
        attack: &'static str,
        actor: u32,
        owner: u32,
        hp: f64,
        shield: f64,
        amount: f32,
    ) {
        self.total.add(hp, shield);
        self.sources
            .entry((art, attack))
            .or_default()
            .add(hp, shield);
        self.last = Some(LastHit {
            tick,
            art,
            attack,
            actor,
            owner,
            hp,
            shield,
            amount,
        });
    }
    pub(super) fn summarize(&self, id: u32) -> Value {
        let mut sources: Vec<_> = self.sources.iter().collect();
        sources.sort_by(|(ka, a), (kb, b)| {
            (b.hp + b.shield)
                .total_cmp(&(a.hp + a.shield))
                .then_with(|| ka.cmp(kb))
        });
        json!({
            "id":id,
            "total":self.total,
            "sources":sources.into_iter().map(|(&(art,attack),loss)| json!({
                "art":art,"attack":attack,"hp":loss.hp,"shield":loss.shield,"hits":loss.hits
            })).collect::<Vec<_>>(),
            "last":self.last
        })
    }
}
impl Game {
    /// The end state is authoritative: the last recorded hit is not a guessed
    /// cause of defeat. Both destruction and a party wipe may be simultaneous.
    pub fn match_debrief(&self) -> Option<Value> {
        if !matches!(self.phase, "won" | "lost") {
            return None;
        }
        let destroyed: Vec<_> = self
            .objectives
            .iter()
            .filter(|o| o.critical && o.hp <= 0.)
            .map(|o| o.id)
            .collect();
        let all_fallen = !self.players.is_empty() && self.players.values().all(|p| p.hp <= 0.);
        let reason = if self.phase == "won" {
            "victory"
        } else {
            match (!destroyed.is_empty(), all_fallen) {
                (true, true) => "critical_and_party",
                (true, false) => "critical",
                (false, true) => "party",
                _ => "unknown",
            }
        };
        Some(json!({
            "reason":reason,"ticks":self.tick,"wave":self.wave,"destroyed":destroyed,
            "goals":self.objectives.iter().filter(|o| o.critical).map(|o|
                self.journal.objective_losses.get(&o.id).map_or_else(
                    || GoalLoss::default().summarize(o.id),
                    |loss| loss.summarize(o.id)
                )
            ).collect::<Vec<_>>()
        }))
    }
}
