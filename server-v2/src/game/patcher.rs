use super::*;
use rand::Rng;

#[derive(Serialize)]
pub(super) struct Needle {
    id: u32,
    owner: u32,
    pub x: f32,
    pub y: f32,
    angle: f32,
    #[serde(skip)]
    remaining: f32,
    dose: u32,
    experimental: bool,
    #[serde(skip)]
    healed: Vec<u32>,
}
fn treat(
    p: &mut Player,
    now: u32,
    owner: u32,
    experimental: bool,
    dose: u32,
    rng: &mut StdRng,
    log: &mut Journal,
) {
    let gain = combat::heal(&mut p.hp, p.max_hp as f32, 4. * dose as f32);
    if gain > 0. {
        log.record(now, "heal", owner, p.id, [p.x, p.y], gain);
    }
    if experimental {
        match rng.random_range(0..3) {
            0 => p.kit.speed += 0.001,
            1 => p.kit.armor += 0.002,
            _ => p.kit.regen += 0.002,
        }
        p.kit.mutations += 1;
        log.record(now, "mutation", owner, p.id, [p.x, p.y], 1.);
    }
}
impl Game {
    pub(super) fn patcher(&mut self) {
        let now = self.tick;
        if let Some(p) = self.players.values_mut().find(|p| p.class == Some(7)) {
            if p.hp <= 0. {
                p.control.history.clear();
                p.kit.anchor = None;
            } else {
                let history = &mut p.control.history;
                history.push_back((now, p.x, p.y, p.hp));
                while history.front().is_some_and(|s| s.0 + 4 * HZ < now) {
                    history.pop_front();
                }
                let past = history
                    .front()
                    .copied()
                    .filter(|s| s.0 + 4 * HZ == now && self.map.free(s.1, s.2, R));
                p.kit.anchor = past.map(|s| (s.1, s.2));
                if std::mem::take(&mut p.shift)
                    && now >= p.shift_until
                    && let Some((_, x, y, hp)) = past
                {
                    p.x = x;
                    p.y = y;
                    let restore = (hp - p.hp).max(0.) * 0.6;
                    let gain = combat::heal(&mut p.hp, p.max_hp as f32, restore);
                    p.shift_until = now + 8 * HZ;
                    self.journal.record(now, "rewind", p.id, p.id, [x, y], gain);
                }
                if p.ready_alt(now, 12) {
                    p.kit.active = now + 6 * HZ;
                }
                if p.reload > 0 {
                    p.reload -= 1;
                    if p.reload == 0 {
                        p.ammo = 30;
                    }
                }
                if (p.fire || p.control.press) && p.reload == 0 && p.due(now, 5.) {
                    p.ammo -= 1;
                    if p.ammo == 0 {
                        p.reload = HZ * 3 / 2;
                    }
                    self.next += 1;
                    self.field.needles.push(Needle {
                        id: self.next,
                        owner: p.id,
                        x: p.x,
                        y: p.y,
                        angle: p.angle,
                        remaining: 648.,
                        dose: p.dosage(self.rng.random_range(0..100)),
                        experimental: p.kit.active > now,
                        healed: vec![],
                    });
                }
            }
        }
        self.field.needles.retain_mut(|s| {
            let d = s.remaining.min(720. / HZ as f32);
            let start = [s.x, s.y];
            let length = self.map.distance(start, s.angle, d, 3.);
            let end = [s.x + s.angle.cos() * length, s.y + s.angle.sin() * length];
            let hit = self
                .enemies
                .iter_mut()
                .filter(|e| e.hp > 0.)
                .filter_map(|e| contact(start, end, [e.x, e.y], e.r + 3.).map(|t| (t, e)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let stop = hit.as_ref().map_or(1., |h| h.0);
            for p in self
                .players
                .values_mut()
                .filter(|p| p.id != s.owner && p.hp > 0.)
            {
                if !s.healed.contains(&p.id)
                    && contact(start, end, [p.x, p.y], R + 3.).is_some_and(|t| t <= stop)
                {
                    s.healed.push(p.id);
                    treat(
                        p,
                        now,
                        s.owner,
                        s.experimental,
                        s.dose,
                        &mut self.rng,
                        &mut self.journal,
                    );
                }
            }
            if let Some((_, e)) = hit {
                e.impact(now, s.owner, 9., &mut self.journal);
                if s.experimental && e.hp > 0. {
                    *self.field.weakened.entry(e.id).or_insert(1.) *= 0.99;
                    self.journal
                        .record(now, "weakened", s.owner, e.id, [e.x, e.y], 1.);
                }
                if let Some(owner) = self.players.get_mut(&s.owner)
                    && owner.hp > 0.
                {
                    owner.kit.hits += 1;
                    if owner.kit.hits == 5 {
                        owner.kit.hits = 0;
                        treat(
                            owner,
                            now,
                            s.owner,
                            owner.kit.active > now,
                            owner.dosage(self.rng.random_range(0..100)),
                            &mut self.rng,
                            &mut self.journal,
                        );
                    }
                }
                return false;
            }
            [s.x, s.y] = end;
            s.remaining -= d;
            length >= d && s.remaining > 0.
        });
    }
}
