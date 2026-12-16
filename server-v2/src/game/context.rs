//! Contact geometry is shared by damage, projectile removal and the client.
use super::*;
use std::f32::consts::TAU;

#[derive(Default, Clone, Copy, Serialize)]
pub(super) struct Support {
    pub damage: f32,
    pub speed: f32,
    pub armor: f32,
    pub regen: f32,
    pub rate: f32,
    pub haste: f32,
    pub shield: f32,
    pub resistance: f32,
    pub projectile: f32,
}
impl Support {
    fn amplified(mut self, f: f32) -> Self {
        self.damage *= f;
        self.speed *= f;
        self.armor *= f;
        self.regen *= f;
        self.rate *= f;
        self.haste *= f;
        self.shield *= f;
        self.resistance = (self.resistance * f).min(1.);
        self.projectile = (self.projectile * f).min(1.);
        self
    }
}
#[derive(Serialize)]
pub(super) struct Shape {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub r: f32,
    pub orb: bool,
    pub cancel: bool,
    #[serde(skip)]
    key: u32,
    #[serde(skip)]
    damage: f32,
    #[serde(skip)]
    period: u32,
}
impl Shape {
    fn contains(&self, x: f32, y: f32, r: f32) -> bool {
        contact(self.a, self.b, [x, y], self.r + r).is_some()
    }
}
impl Game {
    pub(super) fn support(&mut self) {
        let now = self.tick;
        let Some(c) = self.players.values().find(|p| p.class == Some(2)) else {
            return;
        };
        let (x, y, r) = (c.x, c.y, if c.hp > 0. { c.aura.max(180.) } else { -1. });
        let boost = Support {
            damage: 0.1 * c.level("context.wave.047") as f32,
            speed: 0.08 * c.level("context.wave.048") as f32,
            armor: 5. * c.level("context.wave.049") as f32,
            regen: c.level("context.wave.050") as f32,
            rate: 0.12 * c.level("context.wave.051") as f32,
            haste: 0.15 * c.level("context.wave.052") as f32,
            shield: 20. * c.level("context.wave.053") as f32,
            resistance: 0.2 * c.level("context.wave.054") as f32,
            projectile: 0.25 * c.level("context.wave.055") as f32,
        };
        let inside = |px: f32, py: f32| {
            if (px - x).hypot(py - y) <= r {
                boost
            } else {
                Support::default()
            }
        };
        for p in self.players.values_mut() {
            p.stats.aura = inside(p.x, p.y).amplified(1. + 0.5 * p.l(4));
            if now % (3 * HZ) == 0 && p.hp > 0. {
                p.protection.shield += p.stats.aura.shield * p.shield();
            }
        }
        for u in &mut self.field.units {
            u.aura = inside(u.x, u.y);
            if now % HZ == 0 {
                combat::heal(&mut u.hp, u.max_hp, u.aura.regen);
            }
            if now % (3 * HZ) == 0 {
                u.shield += u.aura.shield;
            }
        }
    }
    pub(super) fn geometry(&mut self) {
        let now = self.tick;
        let f = &mut self.field;
        f.shapes.clear();
        let Some(p) = self
            .players
            .values_mut()
            .find(|p| p.class == Some(2) && p.hp > 0.)
        else {
            return;
        };
        let alt = now < p.overload_until;
        let mult = (if p.boost_until > now {
            1. + p.level("context.wave.029") as f32
        } else {
            1.
        }) * if alt {
            (1. + p.level("context.boss.015") as f32) * (1. + p.bonus("context.secondary_damage"))
        } else {
            1.
        };
        let center = [p.x, p.y];
        for orb in [true, false] {
            let (count, reverse, r, power, frequency, cancel) = if orb {
                (
                    p.level("context.wave.004")
                        + p.level("context.wave.005")
                        + 2 * p.level("context.wave.006"),
                    p.level("context.wave.012"),
                    18. * (1. + 0.2 * p.level("context.wave.008") as f32),
                    20. * (1.
                        + 0.2 * p.level("context.wave.007") as f32
                        + 0.15 * p.level("context.wave.008") as f32),
                    1. + 0.25 * p.level("context.wave.009") as f32,
                    p.level("context.wave.011") > 0,
                )
            } else {
                (
                    (p.level("context.wave.015")
                        + p.level("context.wave.018")
                        + 2 * p.level("context.wave.019"))
                        * if alt {
                            1 + p.level("context.wave.025")
                        } else {
                            1
                        },
                    p.level("context.wave.023"),
                    12. * (1. + 0.25 * p.level("context.wave.017") as f32),
                    35. * (1. + 0.2 * p.level("context.wave.016") as f32)
                        * (1. + p.level("context.wave.024") as f32),
                    1. + 0.3 * p.level("context.wave.020") as f32,
                    p.level("context.wave.022") > 0,
                )
            };
            for side in 0..=reverse {
                for j in 0..count {
                    let phase = now as f32 * frequency / (4. * HZ as f32);
                    let angle =
                        TAU * (j as f32 / count as f32 + if side == 0 { phase } else { -phase });
                    let range = p.aura
                        * if orb {
                            if side == 0 { 0.78 } else { 0.52 }
                        } else {
                            1.
                        };
                    let b = [p.x + range * angle.cos(), p.y + range * angle.sin()];
                    f.shapes.push(Shape {
                        a: if orb { b } else { center },
                        b,
                        r,
                        orb,
                        cancel,
                        key: j * 4 + side * 2 + u32::from(orb),
                        damage: power * mult,
                        period: (0.5 * HZ as f32 / frequency).ceil() as u32,
                    });
                }
            }
        }
        p.control.contacts.retain(|_, until| *until > now);
        for shape in &f.shapes {
            for e in self.enemies.iter_mut().filter(|e| e.hp > 0.) {
                if !shape.contains(e.x, e.y, e.r)
                    || p.control.contacts.contains_key(&(shape.key, e.id))
                {
                    continue;
                }
                p.control
                    .contacts
                    .insert((shape.key, e.id), now + shape.period);
                let shield = if shape.orb {
                    0.
                } else {
                    (e.protection.shield - shape.damage)
                        .clamp(0., shape.damage * 0.5 * p.level("context.wave.021") as f32)
                };
                e.impact(now, p.id, shape.damage + shield, &mut self.journal);
                if !shape.orb && e.hp == 0. && p.level("context.wave.026") > 0 {
                    combat::heal(&mut p.hp, p.max_hp as f32, 5.);
                }
            }
        }
        self.bullets.retain(|b| {
            b.kind != "hostile"
                || !f
                    .shapes
                    .iter()
                    .any(|s| s.cancel && s.contains(b.x, b.y, b.r))
        });
    }
}
