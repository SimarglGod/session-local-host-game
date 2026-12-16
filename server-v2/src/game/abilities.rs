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
    fn impact(&mut self, now: u32, owner: u32, damage: f32, log: &mut Journal) {
        let amount = self.protection.damage(&mut self.hp, now, damage, 0.);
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
                    self.shift_until = tick + 4 * HZ;
                }
                1 => {
                    for distance in (1..=280).rev() {
                        let x = self.x + vx * distance as f32;
                        let y = self.y + vy * distance as f32;
                        if map.free(x, y, R) {
                            self.x = x;
                            self.y = y;
                            self.shift_until = tick + 5 * HZ;
                            break;
                        }
                    }
                }
                2 => {
                    self.boost_until = tick + 2 * HZ;
                    self.shift_until = tick + 6 * HZ;
                }
                _ => {}
            }
        }
        self.shift = false;
        let speed = SPEED[class] / HZ as f32 * if self.boost_until > tick { 1.8 } else { 1. };
        let (vx, vy) = if self.dash_ticks > 0 {
            self.dash_ticks -= 1;
            let stride = 220. / (0.18 * HZ as f32).round();
            (self.dash[0] * stride, self.dash[1] * stride)
        } else {
            (self.dir[0] * speed, self.dir[1] * speed)
        };
        if map.free(self.x + vx, self.y, R) {
            self.x += vx
        }
        if map.free(self.x, self.y + vy, R) {
            self.y += vy
        }
    }
}
impl Game {
    pub(super) fn abilities(&mut self) {
        let now = self.tick;
        self.sweeps.retain(|s| s.end > now);
        for p in self.players.values_mut().filter(|p| p.hp > 0.) {
            if now - p.last_input > HZ / 2 {
                p.dir = [0.; 2];
                p.fire = false;
                p.interact = false;
                p.shift = false;
                p.secondary = false;
            }
            p.travel(&self.map, now);
            let alt = std::mem::take(&mut p.secondary) && now >= p.secondary_until;
            match p.class.unwrap() {
                0 => {
                    if alt {
                        p.secondary_until = now + 10 * HZ;
                        let s = Sweep {
                            x: p.x,
                            y: p.y,
                            angle: p.angle,
                            length: 250.,
                            half_width: 100.,
                            end: now + 10,
                        };
                        self.bullets
                            .retain(|b| b.kind != "hostile" || !s.contains(b.x, b.y, b.r));
                        for e in &mut self.enemies {
                            if s.contains(e.x, e.y, e.r) {
                                e.impact(now, p.id, 40., &mut self.journal);
                            }
                        }
                        self.sweeps.push(s);
                    }
                    if p.reload > 0 {
                        p.reload -= 1;
                        if p.reload == 0 {
                            p.ammo = 40;
                        }
                    }
                    if p.fire && p.reload == 0 && now >= p.shot {
                        p.ammo -= 1;
                        p.shot = now + HZ / 8;
                        if p.ammo == 0 {
                            p.reload = 96;
                        }
                        self.next += 1;
                        self.bullets.push(Bullet {
                            id: self.next,
                            owner: p.id,
                            x: p.x,
                            y: p.y,
                            kind: "bullet",
                            expires: u32::MAX,
                            r: 3.,
                            vx: p.angle.cos() * 760.,
                            vy: p.angle.sin() * 760.,
                        });
                    }
                }
                1 => {
                    p.charges.retain(|&t| t > now);
                    let mut launch = |angle: f32| {
                        self.next += 1;
                        self.bullets.push(Bullet {
                            id: self.next,
                            owner: p.id,
                            x: p.x,
                            y: p.y,
                            kind: "missile",
                            r: 7.,
                            expires: now + (2.4 * HZ as f32).ceil() as u32,
                            vx: angle.cos() * 430.,
                            vy: angle.sin() * 430.,
                        });
                    };
                    if p.fire && p.charges.len() < 3 && now >= p.shot {
                        p.charges.push(now + 6 * HZ);
                        p.shot = now + HZ / 2;
                        launch(p.angle);
                    }
                    p.missiles = 3 - p.charges.len();
                    if alt {
                        p.secondary_until = now + 12 * HZ;
                        for i in 0..10 {
                            launch(p.angle + TAU * i as f32 / 10.)
                        }
                    }
                }
                2 => {
                    if p.fire && now >= p.primary_until {
                        p.primary_until = now + (3.2 * HZ as f32).round() as u32;
                    }
                    if alt {
                        p.secondary_until = now + 12 * HZ;
                        p.overload_until = now + (2.6 * HZ as f32).round() as u32;
                    }
                    let remaining = p.primary_until.saturating_sub(now) as f32 / HZ as f32;
                    let expansion = (1. - (remaining - 2.6).abs() / 0.6).clamp(0., 1.);
                    p.aura = if now < p.overload_until {
                        540.
                    } else {
                        180. * (1. + expansion)
                    };
                    if now % (HZ / 2) == 0 {
                        for i in self.spatial.nearby(p.x, p.y, p.aura) {
                            let e = &mut self.enemies[i];
                            if (p.x - e.x).hypot(p.y - e.y) <= p.aura + e.r {
                                e.impact(now, p.id, 16., &mut self.journal);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if now % (HZ * 2) == 0 {
            for e in self.enemies.iter().filter(|e| e.art == "ufo" && e.hp > 0.) {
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
                        id: self.next,
                        owner: e.id,
                        kind: "hostile",
                        r: 6.,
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
        self.bullets.retain_mut(|b| {
            if b.expires <= now {
                return false;
            }
            let rocket = b.kind == "missile";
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
                if let Some((_, p)) = hit {
                    let amount = p.hit(now, 12.);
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
                    .nearby(b.x, b.y, b.r + 760. / HZ as f32)
                    .filter(|&i| self.enemies[i].hp > 0.)
                    .filter_map(|i| {
                        let e = &self.enemies[i];
                        contact([b.x, b.y], [x, y], [e.x, e.y], e.r + b.r).map(|t| (t, i))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                if let Some((_, i)) = hit {
                    self.enemies[i].impact(
                        now,
                        b.owner,
                        if rocket { 120. } else { 10. },
                        &mut self.journal,
                    );
                    return false;
                }
            }
            b.x = x;
            b.y = y;
            true
        });
    }
}
