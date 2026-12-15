//! Tachyon: the name and the look of its launchers, in one place so a new
//! name or palette is one change. The game underneath is Horizon
//! (horizon-rust/horizon, MIT); its crates keep their names so Horizon's
//! changes keep merging in.
use horizon_theme::Palette;

pub const NAME: &str = "Tachyon";
/// Under the wordmark.
pub const TAGLINE: &str = "Minecraft: Java Edition, powered by Horizon.";
pub const SOURCE: &str = "github.com/barkfart34-netizen/Tachyon";
/// The folder in the resources holding the content mods Tachyon carries
/// built in (the modpack's, from `tachyon/content`).
pub const CONTENT: &str = "tachyon-mods";

/// Aether & Gears, shared by both launchers.
pub const P: Palette = Palette {
    page: 0x071625,
    plate_soft: 0x173246,
    plate: 0x224359,
    surface: 0x102638,
    rule: 0x2b4659,
    ink: 0xeffaf8,
    ink_soft: 0xc6d6d9,
    muted: 0xb3c9d9,
    accent: 0x62efda,
    on_accent: 0x0c2426,
    danger: 0xff9186,
    success: 0x87d5a7,
    dark: true,
};

pub const BRASS: u32 = 0xffd68e;
pub const SPECULAR: u32 = 0x41647a;

#[derive(Clone, Copy)]
pub struct Language(pub bool);

impl Language {
    pub fn text(self, en: &'static str, id: &'static str) -> &'static str {
        if self.0 { id } else { en }
    }
}
