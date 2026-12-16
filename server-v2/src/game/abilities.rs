use super::*;
use std::f32::consts::TAU;

#[derive(Serialize)]
pub(super) struct Sweep {
    x: f32,
    y: f32,
    angle: f32,
    length: f32,
    half_width: f32,
    end: u32,
}
impl Sweep {
    fn contains(&self, x: f32, y: f32, r: f32) -> bool {
        let (sin, cos) = self.angle.sin_cos();
        let dx = x - self.x;
        let dy = y - self.y;
        let along = dx * cos + dy * sin;
        let across = dy * cos - dx * sin;
        (along - along.clamp(0., self.length)).hypot((across.abs() - self.half_width).max(0.)) <= r
    }
}
impl Enemy {
    pub(super) fn impact(&mut self, now: u32, owner: u32, damage: f32, log: &mut Journal) {
        let damage = if let Some(power) = log.power.get(&owner) {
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
            damage * mult * if crit { 3. } else { 1. }
        } else {
            damage
        };
        let amount =
            self.protection
                .damage(&mut self.hp, now, damage * self.condition.incoming(now), 0.);
        if amount <= 0. {
            return;
        }
        log.record(now, "enemy_hit", owner, self.id, [self.x, self.y], amount);
        if self.hp == 0. {
            log.record(now, "enemy_defeated", owner, self.id, [self.x, self.y], 0.);
        }
    }
}
impl Player {
    fn travel(&mut self, map: &Map, tick: u32) {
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
                    self.shift_until = tick + self.cd(4, true);
                }
                1 => {
                    for distance in
                        (1..=(280. * (1. + self.bonus("autocomplete.skip_range"))) as u32).rev()
                    {
                        let x = self.x + vx * distance as f32;
                        let y = self.y + vy * distance as f32;
                        if map.free(x, y, R) {
                            self.x = x;
                            self.y = y;
                            self.shift_until = tick + self.cd(5, true);
                            break;
                        }
                    }
                }
                2 => {
                    self.boost_until = tick + 2 * HZ;
                    self.shift_until = tick + self.cd(6, true);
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
            self.control.kick = self.control.kick.map(|v| v * 0.96);
        } else {
            self.control.kick = [0.; 2];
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
            p.prepare(now);
            p.travel(&self.map, now);
            if p.class.unwrap() >= 3 {
                continue;
            }
            let alt = std::mem::take(&mut p.secondary) && now >= p.secondary_until;
            match p.class.unwrap() {
                0 => {
                    if alt {
                        p.secondary_until = now + p.cd(10, false);
                        let scale = 1. + 0.25 * p.level("spammer.wave.033") as f32;
                        for direction in 0..if p.level("spammer.boss.008") > 0 {
                            4
                        } else {
                            1
                        } {
                            let s = Sweep {
                                x: p.x,
                                y: p.y,
                                angle: p.angle + direction as f32 * TAU / 4.,
                                length: 250. * scale,
                                half_width: 100. * scale,
                                end: now + 10,
                            };
                            self.bullets
                                .retain(|b| b.kind != "hostile" || !s.contains(b.x, b.y, b.r));
                            for e in &mut self.enemies {
                                if s.contains(e.x, e.y, e.r) {
                                    e.impact(
                                        now,
                                        p.id,
                                        40. * (1. + p.bonus("spammer.secondary_damage")),
                                        &mut self.journal,
                                    );
                                }
                            }
                            self.sweeps.push(s);
                        }
                    }
                    if p.reload > 0 {
                        p.reload -= 1;
                        if p.reload == 0 {
                            p.ammo = p.magazine();
                        }
                    }
                    if (p.fire || p.control.press) && p.reload == 0 && p.due(now, 8. * p.rate()) {
                        let (guns, spread) = p.kit.volley.unwrap();
                        let count = guns.min(p.ammo);
                        p.ammo -= count;
                        if p.ammo == 0 {
                            p.reload = p.reload_ticks();
                        }
                        for i in 0..count {
                            let angle = p.angle
                                + spread
                                    * (i as f32 / count.saturating_sub(1).max(1) as f32
                                        - if count > 1 { 0.5 } else { 0. });
                            let speed = 760. * (1. + p.bonus("spammer.speed"));
                            let range = 1140. * (1. + p.bonus("spammer.range"));
                            self.next += 1;
                            self.bullets.push(Bullet {
                                ignore: None,
                                id: self.next,
                                owner: p.id,
                                x: p.x,
                                y: p.y,
                                kind: "bullet",
                                expires: now + (range * HZ as f32 / speed).ceil() as u32 + 1,
                                r: 3. * (1. + p.bonus("spammer.size")),
                                vx: angle.cos() * speed,
                                vy: angle.sin() * speed,
                            });
                        }
                    }
                }
                1 => {
                    let max = 3 + p.bonus("autocomplete.charges") as usize + p.project(13) as usize;
                    p.charges.retain(|&t| t > now);
                    let fire = (p.fire || p.control.press)
                        && p.charges.len() < max
                        && p.due(now, 2. * p.rate());
                    let mut launch = |angle: f32, kind| {
                        self.next += 1;
                        self.bullets.push(Bullet {
                            ignore: None,
                            id: self.next,
                            owner: p.id,
                            x: p.x,
                            y: p.y,
                            kind,
                            r: 7.,
                            expires: now + (2.4 * HZ as f32).ceil() as u32,
                            vx: angle.cos() * 430.,
                            vy: angle.sin() * 430.,
                        });
                    };
                    if fire {
                        p.charges.push(now + p.charge_ticks(6));
                        let (count, _) = p.kit.volley.unwrap();
                        for i in 0..count {
                            launch(
                                p.angle + (i as f32 - (count - 1) as f32 * 0.5) * 0.14,
                                "missile",
                            );
                        }
                    }
                    p.missiles = max - p.charges.len();
                    if alt {
                        p.secondary_until = now + p.cd(12, false);
                        if p.level("autocomplete.wave.034") > 0 {
                            p.charges.clear();
                            p.missiles = max;
                        }
                        let count = 10 + 3 * p.level("autocomplete.wave.031");
                        for i in 0..count {
                            launch(p.angle + TAU * i as f32 / count as f32, "barrage")
                        }
                    }
                }
                2 => {
                    if (p.fire || p.control.press) && now >= p.primary_until {
                        p.primary_until = now
                            + (3.2 * HZ as f32 / (1. + p.bonus("context.primary_haste"))).ceil()
                                as u32;
                    }
                    if alt {
                        p.secondary_until = now + p.cd(12, false);
                        if p.level("context.boss.012") > 0 {
                            p.shift_until = p.shift_until.saturating_sub(3 * HZ);
                        }
                        p.overload_until = now + p.duration(2.6, "context.secondary_duration");
                    }
                    let remaining = p.primary_until.saturating_sub(now) as f32
                        * (1. + p.bonus("context.primary_haste"))
                        / HZ as f32;
                    let expansion = (1. - (remaining - 2.6).abs() / 0.6).clamp(0., 1.);
                    let prior = p.aura;
                    p.aura = if now < p.overload_until {
                        540. * (1. + p.bonus("context.area")).sqrt()
                    } else {
                        180. * ((1. + p.bonus("context.area"))
                            + (2. * expansion + expansion * expansion)
                                * (1. + p.bonus("context.primary_area")))
                        .sqrt()
                    };
                    p.control.peak = p.control.peak.max(prior);
                    if prior > p.aura && (expansion == 0. || p.overload_until == now) {
                        let prior = std::mem::take(&mut p.control.peak);
                        if p.level("context.boss.003") > 0 {
                            for e in &mut self.enemies {
                                if (p.x - e.x).hypot(p.y - e.y) <= prior + e.r {
                                    e.impact(now, p.id, 48., &mut self.journal);
                                }
                            }
                        }
                    }
                    if p.level("context.boss.008") > 0 {
                        let mut inside = BTreeMap::new();
                        for e in &self.enemies {
                            if (p.x - e.x).hypot(p.y - e.y) <= p.aura + e.r {
                                inside.insert(
                                    e.id,
                                    p.control.aura_targets.get(&e.id).copied().unwrap_or(0) + 1,
                                );
                            }
                        }
                        p.control.aura_targets = inside;
                    }
                    if now % (HZ / 2) == 0 {
                        for i in self.spatial.nearby(p.x, p.y, p.aura) {
                            let e = &mut self.enemies[i];
                            if (p.x - e.x).hypot(p.y - e.y) <= p.aura + e.r {
                                let core = if (p.x - e.x).hypot(p.y - e.y)
                                    <= 90. * (1. + 0.25 * p.level("context.wave.002") as f32).sqrt()
                                        + e.r
                                {
                                    p.level("context.wave.001")
                                } else {
                                    0
                                };
                                e.impact(
                                    now,
                                    p.id,
                                    (16. + 8.
                                        * core as f32
                                        * (1. + 0.2 * p.level("context.wave.002") as f32))
                                        * (1.
                                            + 0.1
                                                * (p.control
                                                    .aura_targets
                                                    .get(&e.id)
                                                    .copied()
                                                    .unwrap_or(0)
                                                    / HZ)
                                                    as f32)
                                        * p.rate()
                                        * if now < p.overload_until {
                                            (1. + p.bonus("context.secondary_damage"))
                                                * (1. + p.level("context.boss.015") as f32)
                                        } else {
                                            1.
                                        },
                                    &mut self.journal,
                                );
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if now % (HZ * 2) == 0 {
            for e in self.enemies.iter().filter(|e| {
                (e.art == "ufo" || matches!(e.role, "ranged" | "special" | "elite")) && e.hp > 0.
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
        let now = self.tick;
        let scale = self.intensity();
        let mut spawned = vec![];
        self.bullets.retain_mut(|b| {
            if b.expires <= now {
                return false;
            }
            let rocket = b.homing();
            if rocket {
                let target = self
                    .spatial
                    .nearby(b.x, b.y, 760.)
                    .filter_map(|i| {
                        let e = &self.enemies[i];
                        let d = (e.x - b.x).hypot(e.y - b.y);
                        (e.hp > 0. && d <= 760.).then_some((d, e))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
                if let Some((_, target)) = target {
                    let direction = (target.y - b.y).atan2(target.x - b.x);
                    let angle = b.vy.atan2(b.vx);
                    let turn = (direction - angle).sin().atan2((direction - angle).cos());
                    let rate = 7. / HZ as f32;
                    let a = angle + turn.clamp(-rate, rate);
                    b.vx = a.cos() * 430.;
                    b.vy = a.sin() * 430.;
                }
            }
            let x = b.x + b.vx / HZ as f32;
            let y = b.y + b.vy / HZ as f32;
            if !rocket && !self.map.free(x, y, b.r) {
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
                let dmg = 12.
                    * scale
                    * self
                        .enemies
                        .iter()
                        .find(|e| e.id == b.owner)
                        .map_or(1., |e| e.condition.output(now))
                    * self.field.weakened.get(&b.owner).copied().unwrap_or(1.);
                if let Some((t, u)) = unit
                    && hit.as_ref().is_none_or(|h| h.0 > t)
                {
                    u.hit(dmg * (1. - u.aura.projectile), now, b.id, &mut self.journal);
                    return false;
                }
                if let Some((_, p)) = hit {
                    let amount = p.hit(now, dmg * (1. - p.stats.aura.projectile));
                    if amount > 0. && self.mode.campaign() && b.r == 7. {
                        let duration = (2.
                            * HZ as f32
                            * (1. - 0.75 * p.l(12))
                            * (1. - p.stats.aura.resistance)
                            / (1. + p.bonus("common.resistance") + 0.20 * p.project(3)))
                            as u32;
                        p.stats.slow_until = p.stats.slow_until.max(now + duration);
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
            } else {
                let hit = self
                    .spatial
                    .nearby(b.x, b.y, b.r + b.vx.hypot(b.vy) / HZ as f32)
                    .filter(|&i| self.enemies[i].hp > 0. && Some(self.enemies[i].id) != b.ignore)
                    .filter_map(|i| {
                        let e = &self.enemies[i];
                        contact([b.x, b.y], [x, y], [e.x, e.y], e.r + b.r).map(|t| (t, i))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                if let Some((_, i)) = hit {
                    arsenal::Impacts {
                        now,
                        enemies: &mut self.enemies,
                        grid: &self.spatial,
                        log: &mut self.journal,
                        next: &mut self.next,
                        spawned: &mut spawned,
                        lines: &mut self.field.lines,
                    }
                    .hit(b, &self.players[&b.owner], i);
                    let p = self.players.get_mut(&b.owner).unwrap();
                    if p.level("spammer.boss.002") > 0 {
                        p.control.refunds += 1;
                        if p.control.refunds % 3 == 0 {
                            p.ammo = (p.ammo + 1).min(p.magazine());
                        }
                    }
                    return false;
                }
            }
            b.x = x;
            b.y = y;
            true
        });
        self.bullets.extend(spawned);
    }
}
