use super::Modifiers;

/// A target reported by the authoritative clip performed by the game world.
///
/// The spell crate does not own entities or blocks, so callers provide the
/// target identity and the normalized distance along the current movement
/// segment. Keeping this result data-only makes the projectile rules usable by
/// both the desktop and Android backends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    Block([i32; 3]),
    Entity(u64),
}

/// A collision on the segment from [`Projectile::pos`] to
/// [`Projectile::next_position`]. `fraction` is clamped to the inclusive
/// range `0..=1` by [`Projectile::advance`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collision {
    pub target: HitTarget,
    pub fraction: f64,
    /// Entity hits can consume a pierce charge. Block hits normally stop a
    /// projectile unless the caller explicitly marks them as pierceable.
    pub pierceable: bool,
}

/// Result of one authoritative projectile step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Flying([f64; 3]),
    Impact {
        target: HitTarget,
        position: [f64; 3],
        /// `true` means the projectile remains alive after the impact.
        pierced: bool,
    },
    Expired,
}

/// Deterministic counterpart of Ars Nouveau's no-gravity spell projectile.
/// The game performs clipping between `pos` and `next_position` and resolves a hit.
#[derive(Clone, Debug, PartialEq)]
pub struct Projectile {
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub age: u32,
    pub lifetime: u32,
    pub no_gravity: bool,
    pub pierce_left: u8,
    pub sensitive: u8,
}
impl Projectile {
    pub fn new(start: [f64; 3], unit_direction: [f64; 3], modifiers: Modifiers) -> Self {
        let len = (unit_direction[0] * unit_direction[0]
            + unit_direction[1] * unit_direction[1]
            + unit_direction[2] * unit_direction[2])
            .sqrt();
        let d = if len > f64::EPSILON {
            [
                unit_direction[0] / len,
                unit_direction[1] / len,
                unit_direction[2] / len,
            ]
        } else {
            [0.0, 0.0, 1.0]
        };
        let speed = (0.75 + modifiers.acceleration as f64 / 2.0).max(0.1);
        Self {
            pos: start,
            velocity: [d[0] * speed, d[1] * speed, d[2] * speed],
            age: 0,
            lifetime: 60 * 20,
            no_gravity: true,
            pierce_left: modifiers.pierce,
            sensitive: modifiers.sensitive,
        }
    }
    pub fn next_position(&self) -> [f64; 3] {
        [
            self.pos[0] + self.velocity[0],
            self.pos[1] + self.velocity[1],
            self.pos[2] + self.velocity[2],
        ]
    }
    /// Advance one game tick. Returns the endpoint for the caller's ray cast, or None after expiry.
    pub fn tick(&mut self) -> Option<[f64; 3]> {
        match self.advance(None) {
            Step::Flying(position) | Step::Impact { position, .. } => Some(position),
            Step::Expired => None,
        }
    }

    /// Advances one tick and resolves an optional collision on the movement
    /// segment. The caller is responsible for clipping against world geometry
    /// and entity hit boxes before invoking this method.
    ///
    /// A collision position is interpolated from the projectile's old and new
    /// positions. Entity hits consume one pierce charge while a charge remains
    /// and the collision is marked `pierceable`. A non-piercing hit terminates
    /// the projectile by moving its age to its lifetime. Gravity and age are
    /// updated exactly once per call, matching [`Projectile::tick`].
    pub fn advance(&mut self, collision: Option<Collision>) -> Step {
        if self.age >= self.lifetime {
            return Step::Expired;
        }
        let from = self.pos;
        let to = self.next_position();
        self.age += 1;
        if let Some(hit) = collision {
            let fraction = hit.fraction.clamp(0.0, 1.0);
            let position = [
                from[0] + (to[0] - from[0]) * fraction,
                from[1] + (to[1] - from[1]) * fraction,
                from[2] + (to[2] - from[2]) * fraction,
            ];
            self.pos = position;
            let pierced = hit.pierceable && self.pierce_left > 0;
            if pierced {
                self.pierce_left -= 1;
            } else {
                self.age = self.lifetime;
            }
            self.apply_drag();
            return Step::Impact {
                target: hit.target,
                position,
                pierced,
            };
        }
        self.pos = to;
        self.apply_drag();
        Step::Flying(to)
    }

    fn apply_drag(&mut self) {
        if !self.no_gravity {
            self.velocity[0] *= 0.96;
            self.velocity[1] = if self.velocity[1] > 0.0 {
                self.velocity[1] * 0.97
            } else {
                self.velocity[1]
            } - 0.03;
            self.velocity[2] *= 0.96;
        }
    }
    pub fn volley(start: [f64; 3], direction: [f64; 3], modifiers: Modifiers) -> Vec<Self> {
        (0..=modifiers.split)
            .map(|i| {
                let mut d = direction;
                if i > 0 {
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    d[0] += side * 0.1745329252 * (i as f64 / 2.0);
                    d[2] += side * 0.1745329252 * (i as f64 / 2.0);
                };
                Self::new(start, d, modifiers)
            })
            .collect()
    }
    pub fn set_gravity(&mut self, gravity: bool) {
        self.no_gravity = !gravity;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_interpolates_impact_and_consumes_pierce() {
        let mut p = Projectile::new(
            [0.0, 64.0, 0.0],
            [1.0, 0.0, 0.0],
            Modifiers {
                pierce: 1,
                ..Modifiers::default()
            },
        );
        let out = p.advance(Some(Collision {
            target: HitTarget::Entity(42),
            fraction: 0.25,
            pierceable: true,
        }));
        assert_eq!(
            out,
            Step::Impact {
                target: HitTarget::Entity(42),
                position: [p.velocity[0] * 0.0 + 0.1875, 64.0, 0.0],
                pierced: true,
            }
        );
        assert_eq!(p.pierce_left, 0);
        assert_eq!(p.age, 1);
        assert!(p.age < p.lifetime);
    }

    #[test]
    fn non_piercing_impact_expires_and_clamps_fraction() {
        let mut p = Projectile::new([2.0, 3.0, 4.0], [0.0, 0.0, 1.0], Modifiers::default());
        let speed = p.velocity[2];
        let out = p.advance(Some(Collision {
            target: HitTarget::Block([2, 3, 5]),
            fraction: 3.0,
            pierceable: false,
        }));
        assert_eq!(
            out,
            Step::Impact {
                target: HitTarget::Block([2, 3, 5]),
                position: [2.0, 3.0, 4.0 + speed],
                pierced: false,
            }
        );
        assert_eq!(p.age, p.lifetime);
        assert_eq!(p.advance(None), Step::Expired);
    }

    #[test]
    fn advance_without_collision_matches_tick_position() {
        let mut p = Projectile::new([1.0, 2.0, 3.0], [0.0, 1.0, 0.0], Modifiers::default());
        let expected = p.next_position();
        assert_eq!(p.advance(None), Step::Flying(expected));
        assert_eq!(p.pos, expected);
        assert_eq!(p.age, 1);
    }
}
