//! Small authoritative runtime for an Ars Nouveau spellbook.
//!
//! The client game keeps one of these per player/save. It owns mana and spell
//! slots while the world layer decides how a returned `Cast` changes blocks or
//! entities. Keeping this boundary data-only makes LAN and dedicated-server
//! integration deterministic.
use crate::spell::{Cast, SpellBook, SpellError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SpellbookRuntime {
    pub book: SpellBook,
    pub creative: bool,
}

impl Default for SpellbookRuntime {
    fn default() -> Self {
        Self {
            book: SpellBook::default(),
            creative: false,
        }
    }
}

impl SpellbookRuntime {
    pub fn new(tier: u8, creative: bool) -> Self {
        Self {
            book: SpellBook::new(tier),
            creative,
        }
    }

    /// Writes the selected slot and returns the same validation errors the
    /// spellbook UI should show. The recipe is copied so the runtime is safe to
    /// persist between clicks.
    pub fn write_slot(&mut self, slot: usize, recipe: &[&str]) -> Result<(), SpellError> {
        self.book.write(slot, recipe)
    }

    pub fn select(&mut self, slot: usize) -> Result<(), SpellError> {
        self.book.select(slot)
    }

    pub fn tick(&mut self, elapsed_ticks: u64) {
        self.book.regen(elapsed_ticks);
    }

    /// Compiles and, when needed, atomically charges the book's mana.
    pub fn cast(&mut self) -> Result<Cast, SpellError> {
        self.book.cast(self.creative)
    }

    pub fn mana(&self) -> f64 {
        self.book.mana
    }

    pub fn max_mana(&self) -> u32 {
        self.book.max_mana()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spell::{Effect, Form, SpellError};

    #[test]
    fn runtime_cast_charges_mana_and_returns_typed_effect() {
        let mut runtime = SpellbookRuntime::default();
        runtime
            .write_slot(0, &["projectile", "harm", "amplify"])
            .unwrap();
        let before = runtime.mana();
        let cast = runtime.cast().unwrap();
        assert_eq!(cast.form, Form::Projectile);
        assert_eq!(cast.effects, vec![Effect::Harm(7.0)]);
        assert_eq!(runtime.mana(), before - 45.0);
    }

    #[test]
    fn runtime_does_not_charge_a_failed_cast() {
        let mut runtime = SpellbookRuntime::default();
        runtime.write_slot(0, &["self", "harm"]).unwrap();
        runtime.book.mana = 0.0;
        assert!(matches!(runtime.cast(), Err(SpellError::NoMana { .. })));
        assert_eq!(runtime.mana(), 0.0);
    }

    #[test]
    fn creative_runtime_casts_without_mana() {
        let mut runtime = SpellbookRuntime::new(99, true);
        runtime.write_slot(0, &["self", "harm"]).unwrap();
        runtime.book.mana = 0.0;
        assert_eq!(runtime.cast().unwrap().effects, vec![Effect::Harm(5.0)]);
    }
}
