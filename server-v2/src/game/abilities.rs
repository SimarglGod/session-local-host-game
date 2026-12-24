use super::*;

// Conservative tile mask for large projectile volleys. Cells touching
// expanded walls always fall back to the exact circle/rectangle test.
// Rebuild once per pass so changes to the map cannot leave stale cells.
pub(super) struct WallMask {
    rows: [u128; 128],
}
impl WallMask {
    const PAD: f32 = 16.;
    const TILE: f32 = 64.;
    pub(super) fn new(map: &Map) -> Self {
        let mut rows = [0; 128];
        let tile = |v: f32| ((v / Self::TILE) as usize).min(127);
        for &[x, y, w, h] in &map.rects {
            let left = tile(x * map.cell - Self::PAD);
            let right = tile((x + w) * map.cell + Self::PAD);
            let mask = (!0u128 << left) & (!0u128 >> (127 - right));
            for row in
                &mut rows[tile(y * map.cell - Self::PAD)..=tile((y + h) * map.cell + Self::PAD)]
            {
                *row |= mask;
            }
        }
        Self { rows }
    }
    #[inline]
    pub(super) fn free(&self, map: &Map, x: f32, y: f32, r: f32) -> bool {
        if !(x >= r && y >= r && x <= map.w - r && y <= map.h - r) {
            return false;
        }
        let (ix, iy) = ((x / Self::TILE) as usize, (y / Self::TILE) as usize);
        r <= Self::PAD && ix < 128 && iy < 128 && self.rows[iy] & (1u128 << ix) == 0
            || map.free(x, y, r)
    }
}
#[cfg(test)]
#[test]
fn wall_mask_matches_all_maps_edges_and_corners() {
    for map in maps().into_values() {
        let mask = WallMask::new(&map);
        for r in [1., 3., 7., 16., 20.] {
            for &[x, y, w, h] in &map.rects {
                for a in [x, x + w] {
                    for b in [y, y + h] {
                        for dx in [-r - 0.01, -r, -r + 0.01, 0., r - 0.01, r, r + 0.01] {
                            for dy in [-r, -r * 0.5, 0., r * 0.5, r] {
                                let (u, v) = (a * map.cell + dx, b * map.cell + dy);
                                assert_eq!(mask.free(&map, u, v, r), map.free(u, v, r));
                            }
                        }
                    }
                }
            }
            for i in 0..11000 {
                let x = (i * 41 % 7300) as f32 - 1.;
                let y = (i * 109 % 6000) as f32 - 1.;
                assert_eq!(mask.free(&map, x, y, r), map.free(x, y, r));
            }
        }
    }
}

use std::f32::consts::TAU;

#[derive(Serialize)]
pub(super) struct Sweep {
    x: f32,
    y: f32,
    angle: f32,
    length: f32,
    half_width: f32,
    start: u32,
    end: u32,
}
impl Sweep {
    fn contains(&self, x: f32, y: f32, r: f32) -> bool {
        let (sin, cos) = self.angle.sin_cos();
        let dx = x - self.x;
        let dy = y - self.y;
        let along = dx * cos + dy * sin;
        let across = (dy * cos - dx * sin).abs();
        // length is the circular radius and half_width the outer chord's
        // half-width. A body intersects the sector if it meets radial arc
        // or either finite edge, not the old rectangular footprint.
        let edge_sin = (self.half_width / self.length).clamp(0., 1.);
        let edge_cos = (1. - edge_sin * edge_sin).sqrt();
        let distance = if along >= 0. && across * edge_cos <= along * edge_sin {
            (along.hypot(across) - self.length).max(0.)
        } else {
            let on_edge = (along * edge_cos + across * edge_sin).clamp(0., self.length);
            (along - on_edge * edge_cos).hypot(across - on_edge * edge_sin)
        };
        distance <= r
    }
}
impl Enemy {
    pub(super) fn impact(&mut self, now: u32, owner: u32, damage: f32, log: &mut Journal) {
        self.armored_hit(now, owner, damage, 0., (0., "impact", owner), log)
    }
    pub(super) fn armored_hit(
        &mut self,
        now: u32,
        owner: u32,
        damage: f32,
        penetration: f32,
        origin: (f32, &str, u32),
        log: &mut Journal,
    ) {
        self.armored_hit_shared(now, owner, damage, penetration, origin, 1., log);
    }
    pub(super) fn armored_hit_shared(
        &mut self,
        now: u32,
        owner: u32,
        damage: f32,
        penetration: f32,
        origin: (f32, &str, u32),
        inherited_offense: f32,
        log: &mut Journal,
    ) {
        self.armored_hit_power(
            now,
            owner,
            damage,
            penetration,
            origin,
            inherited_offense,
            None,
            log,
        );
    }
    // A unit's local support substitutes the corresponding modifiers of its
    // owner. Other common and class bonuses retain the normal owner rules.
    pub(super) fn armored_hit_local(
        &mut self,
        now: u32,
        p: &Player,
        damage: f32,
        penetration: f32,
        origin: (f32, &str, u32),
        aura: f32,
        tonic: f32,
        log: &mut Journal,
    ) {
        let power = log
            .power
            .contains_key(&p.id)
            .then(|| p.offense_for(log.early, aura, tonic));
        // Isolated mechanics tests may intentionally bypass before_combat.
        let damage = if power.is_some() {
            damage
        } else {
            damage * (1. + aura) * (1. + tonic)
        };
        self.armored_hit_power(now, p.id, damage, penetration, origin, 1., power, log);
    }
    pub(super) fn armored_hit_controlled(
        &mut self,
        now: u32,
        p: &Player,
        damage: f32,
        origin: (f32, &str, u32),
        local: (f32, f32),
        log: &mut Journal,
    ) {
        let (aura, tonic) = local;
        let inherited = 0.5 * p.skill(52) as f32;
        let power = ((aura > 0. || tonic > 0.) && log.power.contains_key(&p.id)).then(|| {
            p.offense_for(
                log.early,
                if aura > 0. { 0. } else { p.stats.aura.damage },
                if tonic > 0. { 0. } else { p.stats.tonic.damage },
            )
        });
        self.armored_hit_power(
            now,
            p.id,
            damage * (1. + aura) * (1. + tonic),
            0.,
            origin,
            inherited,
            power,
            log,
        );
    }

    fn armored_hit_power(
        &mut self,
        now: u32,
        owner: u32,
        damage: f32,
        penetration: f32,
        (shield_factor, attack, executor): (f32, &str, u32),
        inherited_offense: f32,
        local_power: Option<stats::Offense>,
        log: &mut Journal,
    ) {
        let armor = if self.elite {
            20.
        } else if self.boss && self.weight == 0 && self.speed > 0. {
            10.
        } else {
            0.
        };
        let armor = self.motion.armor.unwrap_or(armor);
        let raw = damage;
        let damage = if let Some(power) = local_power.or_else(|| log.power.get(&owner).copied()) {
            let mult = if self.boss {
                power.boss
            } else if self.elite {
                power.elite
            } else {
                power.ordinary
            };
            let crit = power.critical
                && rand::Rng::random_bool(
                    log.crit_rng
                        .get_or_insert_with(|| StdRng::seed_from_u64(912)),
                    0.1,
                );
            let critical = if crit { 3. } else { 1. };
            if inherited_offense == 1. {
                damage * mult * critical
            } else {
                // Inherit only the allowed share of the actual attack bonus.
                // Keep the same critical roll stream as a normal impact.
                damage * (1. + inherited_offense * (mult * critical - 1.))
            }
        } else {
            damage
        };
        let support_armor = if infection::controlled(self, now) {
            self.signal
                .support
                .as_ref()
                .map_or(0., |s| s.aura.armor + s.clinic.armor(now))
        } else {
            0.
        };
        let armor = (armor + support_armor - self.condition.plasma_armor - self.condition.laser)
            .max(0.)
            * (1. - self.condition.heat_armor.clamp(0., 1.))
            * (1. - penetration.clamp(0., 1.))
            * self.condition.armor(now);
        let before = self.protection.total_shield();
        let local_before = self.protection.ally_shield;
        let hp = self.hp;
        let resistance = match self.art {
            "resistor" => profiles::resistor().2,
            "imaginary" if self.motion.brain.imaginary_phased(now) => {
                profiles::imaginary_resistance()
            }
            "phantom" if self.motion.brain.phantom_phased(now) => profiles::phantom_resistance(),
            "matrix" if self.motion.brain.matrix_links > 0 => profiles::matrix_resistance(),
            _ => 0.,
        };
        let resistance = resistance.max(self.motion.brain.network_resistance(now));
        let base = damage
            * (1. - resistance)
            * self.condition.incoming(now)
            * (1. + self.status.exposed + self.status.resonance);
        // Only the part spent on the shield receives the multiplier.
        let bonus = self.condition.shield(now) * (1. + shield_factor);
        let effective = base
            + (base * (bonus - 1.))
                .max(0.)
                .min((before * (1. + armor / 100.) - base).max(0.));
        let amount = self.protection.damage(&mut self.hp, now, effective, armor);
        let spent = local_before - self.protection.ally_shield;
        if spent > 0.
            && let Some(s) = &mut self.signal.support
        {
            s.barriers.spend(&mut self.protection.ally_shield, spent);
            for (source, amount) in s.barriers.take_spent() {
                log.credit_shield(source, self.signal.owner, self.id, "controlled", amount);
            }
            if self.protection.ally_shield == 0. {
                s.clinic.shield_broken(now);
            }
        }
        if log.trace.is_some() {
            log.detail(json!({"tick":now,"owner":owner,"attack":attack,"executor":executor,"target":self.id,"kind":"impact","raw":raw,"modified":base,"resistance":resistance,"shield_before":before,"armor":armor,"penetration":penetration,"shield_bonus":bonus,"shield":before-self.protection.total_shield(),"hp":hp-self.hp}));
        }
        if amount <= 0. {
            return;
        }
        let ally = infection::controlled(self, now);
        log.record(
            now,
            if ally { "ally_hit" } else { "enemy_hit" },
            owner,
            self.id,
            [self.x, self.y],
            amount,
        );
        if self.hp == 0. {
            if self.art == "matrixelem" {
                self.motion.brain.matrix_breaker = owner;
            }
            // Friendly hazard damage must not grant enemy score, lifesteal,
            // ammunition or kill-triggered cooldown refunds.
            log.record(
                now,
                if ally {
                    "ally_defeated"
                } else {
                    "enemy_defeated"
                },
                owner,
                self.id,
                [self.x, self.y],
                0.,
            );
        }
    }
}
impl Player {
    fn travel(&mut self, map: &Map, tick: u32) {
        let origin = [self.x, self.y];
        let class = self.class.unwrap();
        if self.shift && tick >= self.shift_until {
            let len = self.dir[0].hypot(self.dir[1]);
            let [vx, vy] = if len > 0. {
                [self.dir[0] / len, self.dir[1] / len]
            } else {
                [self.angle.cos(), self.angle.sin()]
            };
            match class {
                0 => {
                    self.dash = [vx, vy];
                    self.dash_ticks = (HZ as f32 * 0.18).round() as u32;
                    self.spam.dashes.retain(|&t| t > tick);
                    self.spam.dashes.push(tick + self.ability_ticks(true));
                    self.shift_until = if self.spam.dashes.len() > self.skill(26) as usize {
                        self.spam.dashes[0]
                    } else {
                        tick + 1
                    };
                    self.ammo = (self.ammo
                        + (self.magazine() as f32 * 0.15 * self.skill(25) as f32).round() as u32)
                        .min(self.magazine());
                }
                1 => {
                    for distance in
                        (1..=(280. * (1. + self.bonus("autocomplete.skip_range"))) as u32).rev()
                    {
                        let x = self.x + vx * distance as f32;
                        let y = self.y + vy * distance as f32;
                        if map.free(x, y, R) {
                            self.computer.skip = Some([self.x, self.y]);
                            self.x = x;
                            self.y = y;
                            self.computer.skips.retain(|&t| t > tick);
                            self.computer.skips.push(tick + self.ability_ticks(true));
                            self.shift_until =
                                if self.computer.skips.len() > self.skill(36) as usize {
                                    self.computer.skips[0]
                                } else {
                                    tick + 1
                                };
                            break;
                        }
                    }
                }
                2 => {
                    self.boost_until = tick + 2 * HZ + self.skill(72) * HZ / 2;
                    self.aura_state.shifts.retain(|&t| t > tick);
                    self.aura_state.shifts.push(tick + self.ability_ticks(true));
                    self.shift_until = if self.aura_state.shifts.len() > self.skill(78) as usize {
                        self.aura_state.shifts[0]
                    } else {
                        tick + 1
                    };
                    self.replenish(Source::Shift, 30. * self.skill(74) as f32 * self.shield());
                    if self.skill(76) > 0 {
                        self.stats.slow_until = 0;
                        self.stats.dough_until = 0;
                        self.stats.rooted_until = 0;
                    }
                    let heal = self.max_hp as f32 * 0.1 * self.skill(75) as f32 * self.healing();
                    self.restore(heal);
                    if self.level("context.boss.012") > 0 {
                        self.secondary_until = self.secondary_until.saturating_sub(3 * HZ);
                    }
                }
                _ => {}
            }
        }
        if class < 3 {
            self.shift = false;
        }
        let speed = SPEED[class] / HZ as f32 * self.speed(tick) * self.mobility(tick);
        let (mut vx, mut vy) = if self.dash_ticks > 0 {
            self.dash_ticks -= 1;
            let stride = 220. * (1. + 0.25 * self.level("spammer.wave.023") as f32)
                / (0.18 * HZ as f32).round();
            (self.dash[0] * stride, self.dash[1] * stride)
        } else {
            (self.dir[0] * speed, self.dir[1] * speed)
        };
        if class == 6 && self.boost_until > tick {
            vx += self.control.kick[0];
            vy += self.control.kick[1];
            let factor = (speed * 3. / vx.hypot(vy)).min(1.);
            vx *= factor;
            vy *= factor;
            if self.skill(64) == 0 {
                self.control.kick = self.control.kick.map(|v| v * 0.96);
            }
        } else {
            self.control.kick = [0.; 2];
        }
        if self.enemy_drift != [0.; 2] {
            vx += self.enemy_drift[0] / HZ as f32;
            vy += self.enemy_drift[1] / HZ as f32;
            let decay = 0.8_f32.powf(30. / HZ as f32);
            self.enemy_drift = self.enemy_drift.map(|v| v * decay);
            if self.enemy_drift.iter().all(|v| v.abs() < 2.) {
                self.enemy_drift = [0.; 2];
            }
        }
        if tick < self.stats.rooted_until {
            (vx, vy) = (0., 0.);
        } else {
            self.stats.rooted_until = 0;
        }
        let steps = (vx.hypot(vy) / 8.).ceil().max(1.);
        for _ in 0..steps as u32 {
            if map.free(self.x + vx / steps, self.y, R) {
                self.x += vx / steps;
            }
            if map.free(self.x, self.y + vy / steps, R) {
                self.y += vy / steps;
            }
        }
        self.walk_velocity = [
            (self.x - origin[0]) * HZ as f32,
            (self.y - origin[1]) * HZ as f32,
        ];
    }
}
impl Game {
    pub(super) fn abilities(&mut self) {
        let now = self.tick;
        self.sweeps.retain(|s| s.end > now);
        for p in self.players.values_mut().filter(|p| p.hp > 0.) {
            if now - p.last_input > HZ / 2 {
                p.stop_input();
            }
            if now < p.stats.suppressed_until {
                p.secondary = false;
                // Do not turn a physically held Patcher RMB into LMB
                // during suppression. patcher() blocks its experimental
                // emission until suppression ends; input still owns mode.
                p.shift = false;
            } else {
                p.stats.suppressed_until = 0;
            }
            p.prepare(now);
            p.travel(&self.map, now);
            if p.class.unwrap() >= 3 {
                continue;
            }
            let alt = std::mem::take(&mut p.secondary) && now >= p.secondary_until;
            match p.class.unwrap() {
                0 => {
                    if p.sweep_due(now, alt) {
                        let scale = 1. + 0.25 * p.level("spammer.wave.033") as f32;
                        let first = self.sweeps.len();
                        for direction in 0..if p.level("spammer.boss.008") > 0 {
                            4
                        } else {
                            1
                        } {
                            self.sweeps.push(Sweep {
                                x: p.x,
                                y: p.y,
                                angle: p.angle + direction as f32 * TAU / 4.,
                                length: 250. * scale,
                                half_width: 100. * scale,
                                start: now,
                                // Python's 0.42 s cone effect: only the
                                // cast causes damage; the fading wave is
                                // a readable visual trace of the sweep.
                                end: now + (0.42 * HZ as f32).ceil() as u32,
                            });
                        }
                        // A cross is one cast with four visible arms. Evaluate the union
                        // so overlap neither repeats damage nor reprocesses a projectile.
                        let areas = &self.sweeps[first..];
                        let inside = |x, y, r| areas.iter().any(|area| area.contains(x, y, r));
                        self.bullets.retain_mut(|b| {
                            if b.kind != "hostile" || !inside(b.x, b.y, b.r) {
                                return true;
                            }
                            p.ammo = (p.ammo + p.skill(34)).min(p.magazine());
                            if p.legend(9) == 0 {
                                return false;
                            }
                            b.owner = p.id;
                            b.kind = "bullet";
                            b.vx *= -1.;
                            b.vy *= -1.;
                            b.flight.changed = now;
                            b.flight.start = now;
                            true
                        });
                        for e in &mut self.enemies {
                            if inside(e.x, e.y, e.r) {
                                e.impact(
                                    now,
                                    p.id,
                                    40. * (1. + p.bonus("spammer.secondary_damage")),
                                    &mut self.journal,
                                );
                            }
                        }
                    }
                    p.fire_spam(now, &mut self.next, &mut self.bullets, &mut self.rng);
                }
                1 => {
                    p.launch(now, alt, &mut self.next, &mut self.bullets, &mut self.rng);
                }
                2 => p.pulse(
                    &self.map,
                    now,
                    alt,
                    &mut self.enemies,
                    &mut self.field,
                    &mut self.journal,
                ),
                _ => {}
            }
        }
        if self.scenario.is_none() && !self.mode.campaign() && now % (HZ * 2) == 0 {
            for e in self.enemies.iter().filter(|e| {
                (e.art == "ufo" || matches!(e.role, "ranged" | "special" | "elite"))
                    && e.hp > 0.
                    && now >= e.status.stun
                    && now >= e.signal.until
                    && now / 128 % 10 >= e.status.attack_penalty(now)
            }) {
                if let Some(p) = self
                    .players
                    .values()
                    .filter(|p| p.hp > 0. && p.online)
                    .min_by(|a, b| {
                        ((a.x - e.x).hypot(a.y - e.y)).total_cmp(&(b.x - e.x).hypot(b.y - e.y))
                    })
                {
                    let angle = (p.y - e.y).atan2(p.x - e.x);
                    self.next += 1;
                    self.bullets.push(Bullet {
                        flight: Default::default(),
                        ignore: None,
                        id: self.next,
                        owner: e.id,
                        kind: "hostile",
                        r: if e.role == "special" { 7. } else { 6. },
                        x: e.x,
                        y: e.y,
                        vx: angle.cos() * 210.,
                        vy: angle.sin() * 210.,
                        expires: now + 6 * HZ,
                    });
                }
            }
        }
    }

    pub(super) fn projectiles(&mut self) {
        self.projectiles_with_miss_cache(
            cfg!(test) && std::env::var("PROFILE_MISS_CACHE").as_deref() == Ok("1"),
        );
    }

    pub(super) fn projectiles_with_miss_cache(&mut self, movement_only: bool) {
        let now = self.tick;
        let scale = self.intensity();
        let mut spawned = vec![];
        let mut reserved: BTreeMap<u32, f32> = BTreeMap::new();
        // Impacts cannot add enemies during this pass. Once a field has cleared
        // the room, trajectories, wall collisions and expiration still run.
        let mut first_live = 0;
        // A hit can only shrink this set. Skip dead prefixes once per step.
        // Cache empty swept segments only for unfiltered, straight shots.
        let mut empty = [(0u32, [0u32; 5]); 256];
        let mut epoch = 1u32;
        let mask = (self.bullets.len() >= 512).then(|| WallMask::new(&self.map));
        self.bullets.retain_mut(|b| {
            if b.expires <= now {
                if let Some(p) = self
                    .players
                    .get(&b.owner)
                    .filter(|p| p.class == Some(0) && b.kind != "hostile")
                {
                    if b.spam_active(p) && p.skill(8) > 0 && !b.flight.returned {
                        let dir = (p.y - b.y).atan2(p.x - b.x);
                        let speed = b.vx.hypot(b.vy);
                        b.vx = speed * dir.cos();
                        b.vy = speed * dir.sin();
                        b.flight.returned = true;
                        b.flight.changed = now;
                        b.expires = now + now.saturating_sub(b.flight.start).max(1);
                        b.flight.passed.clear();
                    } else {
                        b.end_path(p, &mut self.next, &mut spawned, now);
                        return false;
                    }
                } else {
                    return false;
                }
            }
            if b.flight.hostile_turn_at > 0 && b.kind == "hostile" {
                let turn = b.flight.hostile_turn_at;
                if now >= turn {
                    (b.vx, b.vy) = (-b.vy, b.vx);
                    b.flight.changed = now;
                    b.flight.hostile_turn_at = 0;
                } else if turn - now <= 23 {
                    let start = [b.x, b.y];
                    let speed = b.vx.hypot(b.vy);
                    let runway = speed * (turn - now) as f32 / HZ as f32;
                    let heading = b.vy.atan2(b.vx);
                    if self.map.distance(start, heading, runway, b.r) >= runway {
                        let corner = [
                            b.x + b.vx * (turn - now) as f32 / HZ as f32,
                            b.y + b.vy * (turn - now) as f32 / HZ as f32,
                        ];
                        let exit = heading + std::f32::consts::FRAC_PI_2;
                        let lane = self.map.distance(corner, exit, 72., b.r);
                        self.field.lines.push(specialists::Line {
                            source: None,
                            wall_partner: None,
                            start,
                            end: corner,
                            width: 3.,
                            kind: "teacher_j_before",
                            until: now + 1,
                        });
                        self.field.lines.push(specialists::Line {
                            source: None,
                            wall_partner: None,
                            start: corner,
                            end: [corner[0] + lane * exit.cos(), corner[1] + lane * exit.sin()],
                            width: 5.,
                            kind: "teacher_j_after",
                            until: now + 1,
                        });
                    }
                }
            }
            if b.kind == "hostile" && b.flight.hostile_homing > 0. {
                let alive = |p: &&Player| p.online && p.hp > 0.;
                let target = self
                    .players
                    .get(&b.flight.hostile_target)
                    .filter(alive)
                    .or_else(|| {
                        self.players.values().filter(alive).min_by(|a, c| {
                            (a.x - b.x)
                                .hypot(a.y - b.y)
                                .total_cmp(&(c.x - b.x).hypot(c.y - b.y))
                                .then(a.id.cmp(&c.id))
                        })
                    });
                if let Some(target) = target {
                    b.flight.hostile_target = target.id;
                    let desired = (target.y - b.y).atan2(target.x - b.x);
                    let heading = b.vy.atan2(b.vx);
                    let delta = desired - heading;
                    let turn = delta.sin().atan2(delta.cos());
                    let limit = b.flight.hostile_homing / HZ as f32;
                    let angle = heading + turn.clamp(-limit, limit);
                    let speed = b.vx.hypot(b.vy);
                    (b.vx, b.vy) = (angle.cos() * speed, angle.sin() * speed);
                    b.flight.changed = now;
                }
            }
            while first_live < self.enemies.len() && self.enemies[first_live].hp <= 0. {
                first_live += 1;
            }
            let has_targets = first_live < self.enemies.len();
            let rocket = b.homing();
            if rocket && has_targets {
                let owner = &self.players[&b.owner];
                let distribute = owner.skill(5) + owner.skill(11) > 0;
                let target = self
                    .spatial
                    .nearby(b.x, b.y, 760.)
                    .filter_map(|i| {
                        let e = &self.enemies[i];
                        if e.hp <= 0. || (!e.boss && now < e.signal.until) {
                            return None;
                        }
                        let d = (e.x - b.x).hypot(e.y - b.y);
                        let taken = reserved.get(&e.id).copied().unwrap_or_default();
                        let penalty = if distribute
                            && (taken >= e.hp + e.protection.shield
                                || owner.skill(11) > 0 && taken > 0.)
                        {
                            1000.
                        } else {
                            0.
                        };
                        (d <= 760.).then_some((d + penalty, e))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
                if let Some((_, target)) = target {
                    if distribute {
                        // Use the same intrinsic warhead power as the impact,
                        // before target-dependent armor, shields and bonuses.
                        *reserved.entry(target.id).or_default() +=
                            b.strength(owner) * b.power_multiplier();
                    }
                    let direction = (target.y - b.y).atan2(target.x - b.x);
                    let angle = b.vy.atan2(b.vx);
                    let turn = (direction - angle).sin().atan2((direction - angle).cos());
                    let rate = 7. / HZ as f32;
                    let a = angle + turn.clamp(-rate, rate);
                    b.vx = a.cos() * 430.;
                    b.vy = a.sin() * 430.;
                }
            }
            let mut x = b.x + b.vx / HZ as f32;
            let mut y = b.y + b.vy / HZ as f32;
            if b.flight.ac {
                let lateral = profiles::ac_offset(now.saturating_sub(b.flight.start));
                x -= lateral * b.vy;
                y += lateral * b.vx;
                b.flight.changed = now;
            }
            if !rocket
                && b.kind != "hostile"
                && !mask.as_ref().map_or_else(
                    || self.map.free(x, y, b.r),
                    |mask| mask.free(&self.map, x, y, b.r),
                )
            {
                if let Some(p) = self.players.get(&b.owner).filter(|p| p.class == Some(0)) {
                    if b.wall(p, &self.map, x, now) {
                        return true;
                    }
                    b.end_path(p, &mut self.next, &mut spawned, now);
                }
                return false;
            }
            if rocket && (x < 0. || y < 0. || x > self.map.w || y > self.map.h) {
                return false;
            }
            if b.kind == "hostile" {
                let hit = self
                    .players
                    .values_mut()
                    .filter(|p| p.hp > 0.)
                    .filter_map(|p| {
                        contact([b.x, b.y], [x, y], [p.x, p.y], R + b.r).map(|t| (t, p))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                let unit = self
                    .field
                    .units
                    .iter_mut()
                    .filter(|u| u.hp > 0.)
                    .filter_map(|u| {
                        contact([b.x, b.y], [x, y], [u.x, u.y], 16. + b.r).map(|t| (t, u))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                let goal = self
                    .objectives
                    .iter_mut()
                    .filter(|o| o.hp > 0.)
                    .filter_map(|o| {
                        contact([b.x, b.y], [x, y], [o.x, o.y], o.r + b.r).map(|t| (t, o))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                let at = hit.as_ref().map_or(2., |v| v.0);
                let ut = unit.as_ref().map_or(2., |v| v.0);
                let ot = goal.as_ref().map_or(2., |v| v.0);
                let t = at.min(ut).min(ot).min(1.);
                let dist = (x - b.x).hypot(y - b.y) * t;
                if self
                    .map
                    .distance([b.x, b.y], (y - b.y).atan2(x - b.x), dist, b.r)
                    < dist
                {
                    return false;
                }
                let dmg = if t == 1. && at.min(ut).min(ot) > 1. {
                    0.
                } else {
                    (if b.flight.power > 0. {
                        b.flight.power
                    } else {
                        12.
                    }) * scale
                        * self
                            .enemies
                            .binary_search_by_key(&b.owner, |e| e.id)
                            .ok()
                            .map_or(1., |i| {
                                let e = &self.enemies[i];
                                e.condition.output(now)
                                    * e.motion.brain.parasite_factor(now)
                                    * (1. - e.status.suppressed)
                                    * e.status.disorientation(now)
                            })
                        * self.field.weakened.get(&b.owner).copied().unwrap_or(1.)
                };
                if let Some((_, o)) = goal
                    && ot < ut
                    && ot < at
                {
                    self.journal
                        .damage_objective(now, "projectile", b.id, b.owner, o, dmg * 0.6);
                    return false;
                }
                if let Some((t, u)) = unit
                    && t <= at
                {
                    u.hit(dmg * (1. - u.aura.projectile), now, b.id, &mut self.journal);
                    return false;
                }
                if let Some((_, p)) = hit {
                    let amount = p.hit(now, dmg * (1. - p.stats.aura.projectile));
                    if amount > 0. && self.mode.campaign() && b.r == 7. {
                        p.stats.slow_until = p
                            .stats
                            .slow_until
                            .max(now + p.control_duration(now, 2 * HZ));
                    }
                    if amount > 0. {
                        self.journal
                            .record(now, "player_hit", b.id, p.id, [p.x, p.y], amount);
                    }
                    if p.hp <= 0. {
                        self.journal.record(now, "down", b.id, p.id, [p.x, p.y], 0.);
                    }
                    return false;
                }
            } else if has_targets {
                let key = [
                    b.x.to_bits(),
                    b.y.to_bits(),
                    x.to_bits(),
                    y.to_bits(),
                    b.r.to_bits(),
                ];
                let slot = ((key[0] ^ key[1].rotate_left(11) ^ key[2].rotate_left(19) ^ key[3])
                    .wrapping_mul(2654435761)
                    >> 24) as usize;
                // All rockets and drone attacks pass allied controlled bodies.
                // Keep filtered trajectories out of the unfiltered miss cache.
                let avoids_allies = rocket || b.kind == "drone" || b.flight.controlled_missile;
                if !avoids_allies && empty[slot] == (epoch, key) {
                    b.x = x;
                    b.y = y;
                    return true;
                }
                let hit = self
                    .spatial
                    .nearby(b.x, b.y, b.r + b.vx.hypot(b.vy) / HZ as f32)
                    .filter(|&i| {
                        let e = &self.enemies[i];
                        e.hp > 0.
                            && Some(e.id) != b.ignore
                            && !b.flight.passed.contains(&e.id)
                            && (!avoids_allies || !infection::controlled(e, now))
                    })
                    .filter_map(|i| {
                        let e = &self.enemies[i];
                        contact([b.x, b.y], [x, y], [e.x, e.y], e.r + b.r).map(|t| (t, i))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                if let Some((_, i)) = hit {
                    let before = (self.enemies[i].x, self.enemies[i].y);
                    arsenal::Impacts {
                        now,
                        enemies: &mut self.enemies,
                        grid: &self.spatial,
                        log: &mut self.journal,
                        next: &mut self.next,
                        spawned: &mut spawned,
                        lines: &mut self.field.lines,
                        electric: &mut self.field.electric,
                        flames: &mut self.field.flames,
                        map: &self.map,
                        rng: &mut self.rng,
                    }
                    .hit(b, self.players.get_mut(&b.owner).unwrap(), i);
                    // An unfiltered empty segment stays empty as bodies die
                    // or change allegiance. Only actual displacement can
                    // create a new contact during this pass.
                    let e = &self.enemies[i];
                    if !movement_only || (e.x, e.y) != before {
                        epoch += 1;
                    }
                    let p = self.players.get_mut(&b.owner).unwrap();
                    if b.kind == "reflected" && p.legend(13) > 0 {
                        p.physics
                            .reflected
                            .push((self.enemies[i].id, b.flight.origin));
                    }
                    if p.class == Some(1) {
                        return false;
                    }
                    if p.level("spammer.boss.002") > 0 {
                        p.control.refunds += 1;
                        if p.control.refunds % 3 == 0 {
                            p.ammo = (p.ammo + 1).min(p.magazine());
                        }
                    }
                    if p.class == Some(0) {
                        if b.continue_after(p, &self.enemies, i, now) {
                            b.x = x;
                            b.y = y;
                            return true;
                        }
                        b.end_path(p, &mut self.next, &mut spawned, now);
                    }
                    return false;
                } else if !avoids_allies && b.ignore.is_none() && b.flight.passed.is_empty() {
                    empty[slot] = (epoch, key);
                }
            }
            b.x = x;
            b.y = y;
            if b.kind == "hostile"
                && b.flight.hostile_split_at != 0
                && now >= b.flight.hostile_split_at
                && b.flight.generation < 2
            {
                b.flight.hostile_split_at = 0;
                let angle = b.vy.atan2(b.vx);
                let speed = b.vx.hypot(b.vy) * 0.85;
                let generation = b.flight.generation + 1;
                for offset in [-0.35, 0.35] {
                    let heading = angle + offset;
                    self.next += 1;
                    spawned.push(Bullet {
                        id: self.next,
                        owner: b.owner,
                        kind: "hostile",
                        x,
                        y,
                        vx: speed * heading.cos(),
                        vy: speed * heading.sin(),
                        r: b.r,
                        expires: now + (1.2 * HZ as f32).ceil() as u32,
                        ignore: None,
                        flight: spam::Flight {
                            power: b.flight.power * 0.62,
                            start: now,
                            generation,
                            hostile_split_at: if generation < 2 {
                                now + (0.7 * HZ as f32).ceil() as u32
                            } else {
                                0
                            },
                            firewall_factor: b.flight.firewall_factor,
                            ..Default::default()
                        },
                    });
                }
            }
            true
        });
        self.bullets.extend(spawned);
    }
}
