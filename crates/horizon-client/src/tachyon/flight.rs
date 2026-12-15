//! Aether & Gears artwork in the launchers' atlas. The in-game HUD uses the
//! same scene coordinates with its own texture handles.
#[path = "../android/scenery.rs"]
mod scenery;

use super::brand::P;
use super::draw::{Canvas, Face, Image, Rect, Renderer, decode_png, hex};
use super::ui::Ui;

#[derive(Default)]
pub struct Flight {
    sky: Option<Image>,
    ship: Option<Image>,
    train: Option<Image>,
    pub title: Option<Image>,
    pub wing: Option<Image>,
    pub icons: Option<Image>,
}

impl Flight {
    pub fn load(renderer: &mut Renderer) -> Self {
        let mut image = |png: &[u8]| {
            let (pixels, w, h) = decode_png(png)?;
            renderer.image(&pixels, w, h)
        };
        Self {
            wing: image(include_bytes!("wing.png")),
            sky: image(scenery::SKY),
            ship: image(scenery::SHIP),
            train: image(scenery::TRAIN),
            title: image(scenery::TITLE),
            icons: image(include_bytes!("../android/menu.png")),
        }
    }

    pub fn draw(&self, c: &mut Canvas, seconds: f32) {
        let (w, h) = (c.width, c.height);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let scene = scenery::Scene::new(w, h, seconds);
        let rect = |[x, y, w, h]: [f32; 4]| Rect::new(x, y, w, h);
        for (image, area, alpha) in [
            (self.sky, scene.sky, 1.0),
            (self.train, scene.train, scene.train_alpha),
            (self.ship, scene.ship, 1.0),
        ] {
            if let Some(image) = image {
                c.image(image, rect(area), [0., 0., 1., 1.], [1., 1., 1., alpha]);
            }
        }
        if self.train.is_some() {
            for (area, alpha) in scene.steam {
                c.rect(rect(area), 0.0, hex(0xffdbc2, alpha));
            }
        }
        if w < h * 1.8 {
            c.gradient_across(
                Rect::new(0.0, 0.0, w, h),
                0.0,
                hex(P.page, 0.75),
                hex(P.page, 0.0),
            );
        }
    }

    pub fn icon(&self, c: &mut Canvas, index: usize, r: Rect) {
        if let Some(image) = self.icons {
            let u = index as f32 / 6.0;
            c.image(image, r, [u, 0.0, u + 1.0 / 6.0, 1.0], [1.; 4]);
        }
    }

    pub fn play_button(&self, ui: &mut Ui, play: Rect, label: &str, ready: bool, busy: bool) {
        let pressed = ui.pressed(play) && !busy;
        let hover = ui.hovered(play) && !busy;
        let mut face = play;
        if !pressed && !busy {
            ui.c.glow(
                play,
                10.0,
                hex(P.accent, if hover { 0.30 } else { 0.14 }),
                10.0,
            );
        }
        ui.c.rect(
            Rect {
                y: play.y + 4.0,
                ..play
            },
            9.0,
            hex(0x107979, 1.0),
        );
        if pressed {
            face.y += 3.0;
        }
        ui.c.gradient(face, 9.0, hex(0x87ffe0, 1.0), hex(0x43dac9, 1.0));
        ui.c.ring(face, 9.0, 1.0, hex(0xc4ffed, if hover { 1.0 } else { 0.7 }));
        if self.icons.is_some() && !busy && ready {
            let tw = ui.c.measure(label, Face::Medium, 19.0);
            let x = face.x + (face.w - tw) / 2.0 - 16.0;
            self.icon(
                ui.c,
                1,
                Rect::new(x, face.y + face.h / 2.0 - 12.0, 24.0, 24.0),
            );
            face.x += 12.0;
        }
        ui.centred(face, label, Face::Medium, 19.0, hex(0x062e36, 1.0));
    }
}
