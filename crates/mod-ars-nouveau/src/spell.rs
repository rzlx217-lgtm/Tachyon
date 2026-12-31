//! Ars Nouveau compatible spell recipes, books, and deterministic cast plans.
//!
//! This is a clean-room Rust implementation of the public gameplay contract.  A
//! recipe is a sequence of glyph ids (`projectile`, `harm`, `amplify`, ...), with
//! each augment applying to the action immediately before it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

mod projectile;
pub use projectile::Projectile;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Modifiers {
    pub aoe: u8,
    pub pierce: u8,
    pub sensitive: u8,
    pub split: u8,
    pub amp: i8,
    pub duration: i8,
    pub fortune: u8,
    pub extract: bool,
    pub randomize: u8,
    pub acceleration: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Form {
    SelfCast,
    Touch,
    Projectile,
    Underfoot,
    Pantomime,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    Harm(f32),
    Heal(f32),
    Break {
        harvest_level: i8,
        radius: u8,
        depth: u8,
        silk_touch: bool,
        fortune: u8,
        sensitive: bool,
    },
    Ignite {
        ticks: u32,
        radius: u8,
        sensitive: bool,
    },
    Light {
        level: u8,
        temporary_ticks: Option<u32>,
    },
    Launch(f32),
    Leap(f32),
    Gust(f32),
    Pull(f32),
    Blink(f32),
    Gravity(f32),
    Cut(f32),
    Dispel,
    ConjureWater {
        radius: u8,
    },
    Evaporate {
        radius: u8,
        depth: u8,
    },
    Grow {
        radius: u8,
        depth: u8,
    },
    Harvest {
        radius: u8,
        depth: u8,
        fortune: u8,
    },
    Pickup {
        radius: u8,
    },
    Explosion {
        radius: f32,
        damage: f32,
        destructive: bool,
    },
    Lightning {
        damage: f32,
        extra_ticks: u8,
    },
    /// Applies the vanilla or Ars status effect for the requested duration.
    /// The id remains namespaced so the world executor can route custom effects
    /// such as `ars_nouveau:snare` without adding a second wire format.
    Potion {
        id: String,
        ticks: u32,
        amplifier: u8,
    },
    /// Converts nearby smeltable blocks or item entities. `sensitive` selects
    /// item-only behaviour, matching Ars Nouveau's Sensitive augment.
    Smelt {
        radius: u8,
        depth: u8,
        max_items: u16,
        sensitive: bool,
        blasting: bool,
        smoking: bool,
    },
    /// A registered Ars glyph whose world-side executor is not implemented yet.
    /// Keeping the id explicit prevents unsupported actions from masquerading as Dispel.
    Unsupported(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cast {
    pub form: Form,
    pub effects: Vec<Effect>,
    pub effect_modifiers: Vec<Modifiers>,
    pub form_modifiers: Modifiers,
    pub cost: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SpellError {
    Empty,
    UnknownGlyph(String),
    GlyphNotKnown(String),
    TierTooLow {
        glyph: String,
        required: u8,
        book: u8,
    },
    MissingForm,
    FormNotFirst,
    DuplicateForm,
    AugmentWithoutAction(String),
    Incompatible {
        augment: String,
        glyph: String,
    },
    TooMany {
        glyph: String,
        limit: u8,
    },
    NoMana {
        required: u32,
        available: f64,
    },
    InvalidSlot,
}
impl fmt::Display for SpellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "spell recipe is empty"),
            Self::UnknownGlyph(g) => write!(f, "unknown glyph {g}"),
            Self::GlyphNotKnown(g) => write!(f, "glyph {g} is not learned"),
            Self::TierTooLow {
                glyph,
                required,
                book,
            } => write!(f, "{glyph} requires tier {required}, book is tier {book}"),
            Self::MissingForm => write!(f, "spell must start with a cast form"),
            Self::FormNotFirst => write!(f, "cast form must be first"),
            Self::DuplicateForm => write!(f, "a spell can only have one cast form"),
            Self::AugmentWithoutAction(g) => write!(f, "augment {g} has no action"),
            Self::Incompatible { augment, glyph } => write!(f, "{augment} cannot modify {glyph}"),
            Self::TooMany { glyph, limit } => write!(f, "{glyph} may only occur {limit} times"),
            Self::NoMana {
                required,
                available,
            } => write!(
                f,
                "spell costs {required} mana, only {available} is available"
            ),
            Self::InvalidSlot => write!(f, "invalid spellbook slot"),
        }
    }
}
impl std::error::Error for SpellError {}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpellBook {
    pub tier: u8,
    pub mana: f64,
    pub selected: usize,
    pub slots: [Vec<String>; 10],
    pub known: BTreeSet<String>,
}
impl Default for SpellBook {
    fn default() -> Self {
        Self {
            tier: 1,
            mana: 100.0,
            selected: 0,
            slots: std::array::from_fn(|_| Vec::new()),
            known: BTreeSet::new(),
        }
    }
}
impl SpellBook {
    pub fn new(tier: u8) -> Self {
        Self {
            tier,
            ..Self::default()
        }
    }
    pub fn max_mana(&self) -> u32 {
        100 + self.tier as u32 * 50 + self.known.len() as u32 * 15
    }
    pub fn mana_regen_per_second(&self) -> f64 {
        5.0 + self.tier as f64 + self.known.len() as f64 * 0.33
    }
    pub fn regen(&mut self, elapsed_ticks: u64) {
        self.mana = (self.mana + self.mana_regen_per_second() * elapsed_ticks as f64 / 20.0)
            .min(self.max_mana() as f64);
    }
    pub fn learn(&mut self, id: &str) -> bool {
        let id = canonical(id);
        let Some(g) = glyph(&id) else { return false };
        if g.tier > self.tier || !is_known_glyph(&id) {
            return false;
        }
        self.known.insert(id)
    }
    pub fn knows(&self, id: &str) -> bool {
        let id = canonical(id);
        starter(&id) || self.tier >= 99 || self.known.contains(&id)
    }
    pub fn select(&mut self, slot: usize) -> Result<(), SpellError> {
        if slot >= 10 {
            Err(SpellError::InvalidSlot)
        } else {
            self.selected = slot;
            Ok(())
        }
    }
    pub fn write(&mut self, slot: usize, recipe: &[&str]) -> Result<(), SpellError> {
        if slot >= 10 {
            return Err(SpellError::InvalidSlot);
        }
        let ids: Vec<String> = recipe.iter().map(|x| canonical(x)).collect();
        validate(&ids, self.tier, |g| self.knows(g))?;
        self.slots[slot] = ids;
        Ok(())
    }
    pub fn compile(&self) -> Result<Cast, SpellError> {
        let recipe = self
            .slots
            .get(self.selected)
            .ok_or(SpellError::InvalidSlot)?;
        compile_recipe(recipe, self.tier, |g| self.knows(g))
    }
    pub fn cast(&mut self, creative: bool) -> Result<Cast, SpellError> {
        let cast = self.compile()?;
        if !creative && self.tier < 99 && self.mana + f64::EPSILON < cast.cost as f64 {
            return Err(SpellError::NoMana {
                required: cast.cost,
                available: self.mana,
            });
        }
        if !creative && self.tier < 99 {
            self.mana -= cast.cost as f64;
        }
        Ok(cast)
    }
}

pub fn usable_glyphs(tier: u8) -> Vec<&'static str> {
    GLYPHS
        .iter()
        .filter(|(_, _, t, _)| *t <= tier)
        .map(|(id, _, _, _)| *id)
        .collect()
}

#[derive(Clone, Copy)]
struct Glyph {
    cost: u32,
    tier: u8,
    kind: Kind,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Form,
    Action,
    Augment,
}
const GLYPHS: &[(&str, u32, u8, Kind)] = &[
    ("self", 10, 1, Kind::Form),
    ("touch", 5, 1, Kind::Form),
    ("projectile", 10, 1, Kind::Form),
    ("underfoot", 5, 1, Kind::Form),
    ("pantomime", 5, 1, Kind::Form),
    ("break", 10, 1, Kind::Action),
    ("harm", 15, 1, Kind::Action),
    ("heal", 50, 2, Kind::Action),
    ("ignite", 15, 1, Kind::Action),
    ("light", 25, 1, Kind::Action),
    ("launch", 30, 1, Kind::Action),
    ("leap", 25, 1, Kind::Action),
    ("gust", 15, 1, Kind::Action),
    ("pull", 15, 1, Kind::Action),
    ("blink", 50, 3, Kind::Action),
    ("gravity", 15, 2, Kind::Action),
    ("cut", 0, 1, Kind::Action),
    ("dispel", 30, 1, Kind::Action),
    ("conjure_water", 80, 2, Kind::Action),
    ("evaporate", 50, 1, Kind::Action),
    ("grow", 70, 2, Kind::Action),
    ("harvest", 10, 1, Kind::Action),
    ("pickup", 10, 2, Kind::Action),
    ("explosion", 200, 2, Kind::Action),
    ("lightning", 100, 3, Kind::Action),
    ("freeze", 15, 1, Kind::Action),
    ("slowfall", 30, 2, Kind::Action),
    ("snare", 100, 1, Kind::Action),
    ("smelt", 100, 2, Kind::Action),
    ("wither", 100, 3, Kind::Action),
    ("rune", 30, 1, Kind::Action),
    ("phantom_block", 5, 1, Kind::Action),
    ("bubble", 20, 1, Kind::Action),
    ("name", 25, 2, Kind::Action),
    ("animate_block", 200, 2, Kind::Action),
    ("fangs", 35, 3, Kind::Action),
    ("summon_vex", 150, 3, Kind::Action),
    ("prestidigitation", 0, 1, Kind::Action),
    ("ender_inventory", 50, 2, Kind::Action),
    ("interact", 10, 1, Kind::Action),
    ("place_block", 10, 1, Kind::Action),
    ("delay", 0, 1, Kind::Action),
    ("redstone_signal", 0, 1, Kind::Action),
    ("intangible", 30, 3, Kind::Action),
    ("fell", 150, 1, Kind::Action),
    ("invisibility", 30, 2, Kind::Action),
    ("exchange", 50, 2, Kind::Action),
    ("craft", 50, 1, Kind::Action),
    ("cold_snap", 30, 2, Kind::Action),
    ("flare", 40, 2, Kind::Action),
    ("crush", 30, 2, Kind::Action),
    ("summon_wolves", 100, 1, Kind::Action),
    ("summon_undead", 150, 3, Kind::Action),
    ("summon_steed", 100, 1, Kind::Action),
    ("summon_decoy", 200, 3, Kind::Action),
    ("hex", 100, 3, Kind::Action),
    ("glide", 100, 3, Kind::Action),
    ("orbit", 50, 3, Kind::Action),
    ("firework", 50, 2, Kind::Action),
    ("toss", 10, 1, Kind::Action),
    ("wind_shear", 50, 2, Kind::Action),
    ("earthshake", 50, 2, Kind::Action),
    ("bounce", 50, 1, Kind::Action),
    ("linger", 500, 3, Kind::Action),
    ("sense_magic", 50, 2, Kind::Action),
    ("infuse", 30, 2, Kind::Action),
    ("rotate", 10, 1, Kind::Action),
    ("wall", 500, 3, Kind::Action),
    ("burst", 500, 3, Kind::Action),
    ("wind_burst", 30, 1, Kind::Action),
    ("amplify", 20, 1, Kind::Augment),
    ("dampen", 0, 2, Kind::Augment),
    ("extend_time", 10, 2, Kind::Augment),
    ("duration_down", 15, 2, Kind::Augment),
    ("aoe", 35, 2, Kind::Augment),
    ("pierce", 40, 2, Kind::Augment),
    ("fortune", 80, 2, Kind::Augment),
    ("extract", 30, 2, Kind::Augment),
    ("sensitive", 10, 1, Kind::Augment),
    ("randomize", 0, 1, Kind::Augment),
    ("split", 20, 3, Kind::Augment),
    ("accelerate", 10, 2, Kind::Augment),
    ("decelerate", 5, 2, Kind::Augment),
];
fn canonical(id: &str) -> String {
    let id = id.trim().to_ascii_lowercase();
    let id = id.strip_prefix("ars_nouveau:").unwrap_or(&id);
    id.strip_prefix("glyph_").unwrap_or(id).to_string()
}
fn glyph(id: &str) -> Option<Glyph> {
    GLYPHS.iter().find(|x| x.0 == id).map(|(_, c, t, k)| Glyph {
        cost: *c,
        tier: *t,
        kind: *k,
    })
}
fn is_known_glyph(id: &str) -> bool {
    glyph(id).is_some()
}
fn starter(id: &str) -> bool {
    matches!(
        id,
        "self" | "touch" | "projectile" | "break" | "harm" | "amplify"
    )
}
fn is_augment(id: &str) -> bool {
    glyph(id).map(|x| x.kind == Kind::Augment).unwrap_or(false)
}
fn compatible(action: &str, aug: &str) -> bool {
    match aug {
        "amplify" | "dampen" => matches!(
            action,
            "harm"
                | "heal"
                | "break"
                | "light"
                | "launch"
                | "leap"
                | "gust"
                | "pull"
                | "blink"
                | "gravity"
                | "cut"
                | "explosion"
                | "lightning"
                | "wither"
                | "smelt"
        ),
        "aoe" => !matches!(
            action,
            "harm" | "heal" | "blink" | "cut" | "slowfall" | "snare" | "wither"
        ),
        "pierce" => matches!(
            action,
            "break"
                | "ignite"
                | "gust"
                | "pull"
                | "gravity"
                | "harvest"
                | "evaporate"
                | "freeze"
                | "smelt"
        ),
        "fortune" => matches!(action, "break" | "harvest"),
        "extract" => matches!(action, "break" | "harvest"),
        "sensitive" => !matches!(
            action,
            "harm" | "heal" | "blink" | "slowfall" | "snare" | "wither"
        ),
        "extend_time" | "duration_down" => matches!(
            action,
            "ignite"
                | "light"
                | "gravity"
                | "harm"
                | "heal"
                | "freeze"
                | "slowfall"
                | "snare"
                | "wither"
        ),
        "randomize" => matches!(action, "harm"),
        "split" => matches!(action, "projectile"),
        "accelerate" | "decelerate" => matches!(action, "projectile"),
        _ => false,
    }
}
fn augment_limit(action: &str, aug: &str) -> u8 {
    match (action, aug) {
        ("break", "fortune") => 4,
        ("break", "sensitive") => 1,
        ("light", "amplify") => 1,
        ("light", "sensitive") => 1,
        _ => u8::MAX,
    }
}
fn validate(recipe: &[String], tier: u8, knows: impl Fn(&str) -> bool) -> Result<(), SpellError> {
    if recipe.is_empty() {
        return Err(SpellError::Empty);
    };
    let mut action = "";
    let mut form = false;
    let mut count = std::collections::HashMap::<&str, u8>::new();
    for (i, id) in recipe.iter().enumerate() {
        let g = glyph(id).ok_or_else(|| SpellError::UnknownGlyph(id.clone()))?;
        if g.tier > tier && tier < 99 {
            return Err(SpellError::TierTooLow {
                glyph: id.clone(),
                required: g.tier,
                book: tier,
            });
        };
        if !knows(id) {
            return Err(SpellError::GlyphNotKnown(id.clone()));
        };
        *count.entry(id).or_default() += 1;
        if g.kind == Kind::Form {
            if i != 0 {
                return Err(SpellError::FormNotFirst);
            }
            if form {
                return Err(SpellError::DuplicateForm);
            }
            form = true;
            // The first augment group modifies the cast form itself. This is
            // how projectile split/acceleration are represented in Ars.
            action = id;
        } else if g.kind == Kind::Augment {
            if action.is_empty() {
                return Err(SpellError::AugmentWithoutAction(id.clone()));
            }
            if !compatible(action, id) {
                return Err(SpellError::Incompatible {
                    augment: id.clone(),
                    glyph: action.to_string(),
                });
            }
            if count[id.as_str()] > augment_limit(action, id) {
                return Err(SpellError::TooMany {
                    glyph: id.clone(),
                    limit: augment_limit(action, id),
                });
            }
        } else {
            action = id;
            count.insert(id, 1);
        }
    }
    if !form {
        return Err(SpellError::MissingForm);
    }
    Ok(())
}
fn modifiers(ids: &[String]) -> Modifiers {
    let mut m = Modifiers::default();
    for id in ids {
        match id.as_str() {
            "aoe" => m.aoe += 1,
            "pierce" => m.pierce += 1,
            "sensitive" => m.sensitive += 1,
            "split" => m.split += 1,
            "amplify" => m.amp += 1,
            "dampen" => m.amp -= 1,
            "extend_time" => m.duration += 1,
            "duration_down" => m.duration -= 1,
            "fortune" => m.fortune += 1,
            "extract" => m.extract = true,
            "randomize" => m.randomize += 1,
            "accelerate" => m.acceleration += 1.0,
            "decelerate" => m.acceleration -= 0.5,
            _ => {}
        }
    }
    m
}
fn compile_recipe(
    recipe: &[String],
    tier: u8,
    knows: impl Fn(&str) -> bool,
) -> Result<Cast, SpellError> {
    validate(recipe, tier, knows)?;
    let form = match recipe[0].as_str() {
        "self" => Form::SelfCast,
        "touch" => Form::Touch,
        "projectile" => Form::Projectile,
        "underfoot" => Form::Underfoot,
        "pantomime" => Form::Pantomime,
        _ => return Err(SpellError::MissingForm),
    };
    let mut cost = 0;
    for x in recipe {
        cost += glyph(x).unwrap().cost
    }
    let mut effects = Vec::new();
    let mut mods = Vec::new();
    let mut i = 1;
    let form_start = i;
    while i < recipe.len() && is_augment(&recipe[i]) {
        i += 1;
    }
    let form_mod = recipe[form_start..i].to_vec();
    while i < recipe.len() {
        let action = &recipe[i];
        i += 1;
        let start = i;
        while i < recipe.len() && is_augment(&recipe[i]) {
            i += 1;
        }
        let m = modifiers(&recipe[start..i]);
        effects.push(effect(action, &m));
        mods.push(m);
    }
    let fm = modifiers(&form_mod);
    Ok(Cast {
        form,
        effects,
        effect_modifiers: mods,
        form_modifiers: fm,
        cost,
    })
}
fn effect(id: &str, m: &Modifiers) -> Effect {
    let a = m.amp as f32;
    match id {
        "harm" => Effect::Harm(5.0 + 2.0 * a),
        "heal" => Effect::Heal((3.0 + 3.0 * a).max(0.0)),
        "break" => Effect::Break {
            harvest_level: (3 + m.amp).clamp(1, 5),
            radius: m.aoe,
            depth: 1 + m.pierce,
            silk_touch: m.extract,
            fortune: m.fortune,
            sensitive: m.sensitive > 0,
        },
        "ignite" => Effect::Ignite {
            ticks: (3.0 + 2.0 * m.duration as f32).max(0.0) as u32 * 20,
            radius: m.aoe,
            sensitive: m.sensitive > 0,
        },
        "light" => Effect::Light {
            level: (14 + m.amp).clamp(0, 15) as u8,
            temporary_ticks: if m.duration != 0 {
                Some((30.0 + 8.0 * m.duration as f32).max(0.0) as u32 * 20)
            } else {
                None
            },
        },
        "launch" => Effect::Launch((0.8 + 0.25 * a).max(0.0)),
        "leap" => Effect::Leap((1.5 + 1.0 * a).max(0.0)),
        "gust" => Effect::Gust((1.5 + 1.0 * a).max(0.0)),
        "pull" => Effect::Pull((1.0 + 0.5 * a).max(0.0)),
        "blink" => Effect::Blink((8.0 + 3.0 * a).max(0.0)),
        "gravity" => Effect::Gravity(-1.0 - a),
        "cut" => Effect::Cut((1.0 + a).max(0.0)),
        "dispel" => Effect::Dispel,
        "conjure_water" => Effect::ConjureWater { radius: m.aoe },
        "evaporate" => Effect::Evaporate {
            radius: m.aoe,
            depth: 1 + m.pierce,
        },
        "grow" => Effect::Grow {
            radius: m.aoe,
            depth: 1 + m.pierce,
        },
        "harvest" => Effect::Harvest {
            radius: m.aoe,
            depth: 1 + m.pierce,
            fortune: m.fortune,
        },
        "pickup" => Effect::Pickup { radius: m.aoe },
        "explosion" => Effect::Explosion {
            radius: (0.75 + 0.5 * a + 1.5 * m.aoe as f32).max(0.0),
            damage: (6.0 + 2.5 * a).max(0.0),
            destructive: !m.extract,
        },
        "lightning" => Effect::Lightning {
            damage: (5.0 + 3.0 * a).max(0.0),
            extra_ticks: m.duration.max(0) as u8,
        },
        "freeze" => Effect::Potion {
            id: "minecraft:slowness".to_owned(),
            ticks: (30.0 + 8.0 * m.duration as f32).max(0.0) as u32 * 20,
            amplifier: 0,
        },
        "slowfall" => Effect::Potion {
            id: "minecraft:slow_falling".to_owned(),
            ticks: (30.0 + 8.0 * m.duration as f32).max(0.0) as u32 * 20,
            amplifier: 0,
        },
        "snare" => Effect::Potion {
            id: "ars_nouveau:snare".to_owned(),
            ticks: (8.0 + 1.0 * m.duration as f32).max(0.0) as u32 * 20,
            amplifier: 0,
        },
        "smelt" => Effect::Smelt {
            radius: m.aoe,
            depth: 1 + m.pierce,
            max_items: (4 * (1 + m.aoe as u16 + m.pierce as u16)),
            sensitive: m.sensitive > 0,
            blasting: m.amp > 0,
            smoking: m.amp < 0,
        },
        "wither" => Effect::Potion {
            id: "minecraft:wither".to_owned(),
            ticks: (30.0 + 8.0 * m.duration as f32).max(0.0) as u32 * 20,
            amplifier: m.amp.max(0) as u8,
        },
        other => Effect::Unsupported(other.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starter_cast_and_cost() {
        let mut b = SpellBook::default();
        b.write(0, &["projectile", "harm", "amplify"]).unwrap();
        assert_eq!(b.compile().unwrap().cost, 45);
        assert_eq!(b.cast(false).unwrap().effects, vec![Effect::Harm(7.0)]);
    }
    #[test]
    fn learns_and_tiers() {
        let mut b = SpellBook::default();
        assert!(!b.learn("blink"));
        b.tier = 3;
        assert!(b.learn("blink"));
        b.write(0, &["projectile", "blink"]).unwrap();
    }
    #[test]
    fn mana_and_validation() {
        let mut b = SpellBook::default();
        b.write(0, &["self", "harm"]).unwrap();
        b.mana = 0.0;
        assert!(matches!(b.cast(false), Err(SpellError::NoMana { .. })));
        assert!(b.write(0, &["self", "harm", "aoe"]).is_err());
    }
    #[test]
    fn projectile_form_augments_compile_into_form_modifiers() {
        let mut b = SpellBook::new(3);
        assert!(b.learn("split"));
        assert!(b.learn("accelerate"));
        b.write(0, &["projectile", "split", "accelerate", "harm"])
            .unwrap();
        let cast = b.compile().unwrap();
        assert_eq!(cast.form_modifiers.split, 1);
        assert_eq!(cast.form_modifiers.acceleration, 1.0);
        assert_eq!(cast.effects.len(), 1);
    }

    #[test]
    fn glyph_catalog_matches_upstream_count() {
        assert_eq!(usable_glyphs(99).len(), 83);
        assert!(usable_glyphs(99).contains(&"earthshake"));
        assert!(usable_glyphs(99).contains(&"wind_burst"));
    }

    #[test]
    fn extended_effect_glyphs_compile_to_typed_effects() {
        let mut book = SpellBook::new(99);
        book.write(0, &["projectile", "freeze", "extend_time"])
            .unwrap();
        assert!(
            matches!(book.compile().unwrap().effects[0], Effect::Potion { ref id, ticks: 760, .. } if id == "minecraft:slowness")
        );
        book.write(0, &["projectile", "smelt", "sensitive"])
            .unwrap();
        assert!(matches!(
            book.compile().unwrap().effects[0],
            Effect::Smelt {
                sensitive: true,
                ..
            }
        ));
        book.write(0, &["projectile", "wither", "amplify"]).unwrap();
        assert!(
            matches!(book.compile().unwrap().effects[0], Effect::Potion { ref id, amplifier: 1, .. } if id == "minecraft:wither")
        );
        book.write(0, &["projectile", "phantom_block"]).unwrap();
        assert!(
            matches!(book.compile().unwrap().effects[0], Effect::Unsupported(ref id) if id == "phantom_block")
        );
    }
}
