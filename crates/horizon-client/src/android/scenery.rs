//! One camera and flight path for both the Android launcher and the game HUD.
//! Positions are in the original panorama's 800 by 400 pixel grid.
pub const SKY: &[u8] = include_bytes!("horizon.png");
pub const SHIP: &[u8] = include_bytes!("airship.png");
pub const TRAIN: &[u8] = include_bytes!("rail.png");
pub const TITLE: &[u8] = include_bytes!("wordmark.png");

pub struct Scene {
    pub sky: [f32; 4],
    pub ship: [f32; 4],
    pub train: [f32; 4],
    pub train_alpha: f32,
    pub steam: [([f32; 4], f32); 12],
}

impl Scene {
    pub fn new(w: f32, h: f32, t: f32) -> Self {
        // A small overscan lets the camera drift without exposing the edges.
        let s = (w / 800.0).max(h / 400.0) * 1.025;
        let x = (w - 800.0 * s) * 0.64 + 6.0 * s * (t * 0.12).sin();
        let y = (h - 400.0 * s) * 0.41 + 2.0 * s * (t * 0.19).sin();
        let rect = |u, v, a, b| [x + u * s, y + v * s, a * s, b * s];
        // A shorter viewport narrows the gap between the wordmark and the ship.
        let size = (w / (800.0 * s) * 1.25).clamp(0.58, 1.0);
        let ship_x = 554.0 - 128.0 * size + 9.0 * (t * 0.24).sin();
        let ship_y = 167.0 - 76.0 * size + 4.0 * (t * 0.81).sin();
        // The train disappears into the trees at each end of the bridge.
        let travel = (t * 6.5 + 59.0).rem_euclid(126.0);
        let train_alpha = (travel.min(126.0 - travel) / 18.0).min(1.0);
        let train_x = 348.0 + travel;
        let steam = std::array::from_fn(|i| {
            let age = (t * 0.38 + i as f32 / 12.0).fract();
            let size = 2.0 + (age * 5.0).floor();
            let u = train_x + 79.0 - age * 62.0;
            let v = 263.0 - age.sqrt() * 17.0 + (i as f32 * 4.0).sin() * 2.0;
            (
                rect(u, v, size * 1.6, size),
                (1.0 - age) * train_alpha * 0.78,
            )
        });
        Self {
            sky: rect(0.0, 0.0, 800.0, 400.0),
            ship: rect(ship_x, ship_y, 256.0 * size, 152.0 * size),
            train: rect(train_x, 264.0, 88.0, 16.0),
            train_alpha,
            steam,
        }
    }
}
