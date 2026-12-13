//! Tachyon: the name and the look of its launchers, in one place so a new
//! name or palette is one change. The game underneath is Horizon
//! (horizon-rust/horizon, MIT); its crates keep their names so Horizon's
//! changes keep merging in.
use horizon_theme::Palette;

pub const NAME: &str = "Tachyon";
/// Under the wordmark.
pub const TAGLINE: &str = "Minecraft: Java Edition, native on Android. Built on Horizon, in Rust.";
pub const SOURCE: &str = "github.com/barkfart34-netizen/Tachyon";
/// The folder in the resources holding the content mods Tachyon carries
/// built in (the modpack's, from `tachyon/content`).
pub const CONTENT: &str = "tachyon-mods";

/// Deep space and Cherenkov blue: the launcher's palette, in the design
/// system's roles (`horizon_theme::Palette`).
#[cfg(not(target_os = "android"))]
pub const P: Palette = Palette {
    page: 0x070a14,
    plate_soft: 0x0f1526,
    plate: 0x172038,
    surface: 0x0e1424,
    rule: 0x1b2440,
    ink: 0xeaf2ff,
    ink_soft: 0xbdd0ec,
    muted: 0x7b88a6,
    accent: 0x38d6ff,
    on_accent: 0x03111b,
    danger: 0xff6b6b,
    success: 0x3ddc97,
    dark: true,
};

#[cfg(target_os = "android")]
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

/// The streak behind the wordmark: from the accent to violet.
pub const STREAK: [u32; 2] = [0x38d6ff, 0x7c5cff];

/// Secondary arcane violet and luminous ice-cyan tokens shared across launchers.
pub const VIOLET: u32 = 0x7c5cff;
pub const CYAN_GLOW: u32 = 0x7fe6ff;
pub const SPECULAR: u32 = if cfg!(target_os = "android") {
    0x41647a
} else {
    0x253358
};
