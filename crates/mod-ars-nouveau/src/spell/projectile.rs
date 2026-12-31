use super::Modifiers;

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
        if self.age >= self.lifetime {
            return None;
        };
        let next = self.next_position();
        self.pos = next;
        if !self.no_gravity {
            self.velocity[0] *= 0.96;
            self.velocity[1] = if self.velocity[1] > 0.0 {
                self.velocity[1] * 0.97
            } else {
                self.velocity[1]
            } - 0.03;
            self.velocity[2] *= 0.96;
        }
        self.age += 1;
        Some(next)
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
