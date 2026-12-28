//! CuttingBoardBlockEntity has one slot. Its item handler accepts whole stacks,
//! including items without a processing recipe, and only extracts one per cut.
use super::{Change, RECIPES, Stack, tool};
use serde::{Deserialize, Serialize};

pub const DEFAULT_FORTUNE_BONUS: f64 = 0.1;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Board {
    id: String,
    count: u32,
    /// Snapshot of one unit, independent of the remaining count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<String>,
    #[serde(default)]
    carved: bool,
}

pub(super) fn read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Board, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Current(Board),
        Legacy(String),
    }
    match Saved::deserialize(d)? {
        Saved::Current(board)
            if board.count <= 64
                && (board.count == 0) == board.id.is_empty()
                && (!board.carved || board.count == 1) =>
        {
            Ok(board)
        }
        Saved::Legacy(id) => Ok(Board {
            count: u32::from(!id.is_empty()),
            id,
            ..Board::default()
        }),
        _ => Err(serde::de::Error::custom("invalid cutting board slot")),
    }
}

impl Board {
    pub fn carved(&self) -> bool {
        self.carved
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    /// CuttingBoardBlock.getAnalogOutputSignal reads the smaller of the
    /// handler's slot limit and the stored stack's component-aware limit.
    pub fn signal(&self, stack_limit: u32) -> i32 {
        if self.count == 0 {
            return 0;
        }
        let capacity = stack_limit.clamp(1, 64);
        let fraction = self.count.min(capacity) as f32 / capacity as f32;
        (fraction * 14.0).floor() as i32 + 1
    }

    pub fn stored(&self) -> Option<(&str, u32, Option<&str>)> {
        (self.count > 0).then_some((&self.id, self.count, self.input.as_deref()))
    }

    /// The caller compares actual item components before topping up. Two
    /// equivalent stacks need not serialize their components in the same order.
    pub fn insert(
        &mut self,
        id: &str,
        count: u32,
        input: Option<String>,
        limit: u32,
        carve: bool,
    ) -> u32 {
        if self.carved || id.is_empty() || (self.count > 0 && (self.id != id || carve)) {
            return 0;
        }
        let accepted = count.min(limit.min(64).saturating_sub(self.count));
        if accepted == 0 || (carve && (accepted != 1 || count != 1)) {
            return 0;
        }
        if self.count == 0 {
            self.id = id.to_owned();
            self.input = input;
            self.carved = carve;
        }
        self.count += accepted;
        accepted
    }

    /// Remove up to the requested number of units, keeping the original
    /// component snapshot on a partial extraction.
    pub fn extract(&mut self, most: u32) -> u32 {
        let taken = self.count.min(most);
        self.count -= taken;
        if self.count == 0 {
            *self = Self::default();
        }
        taken
    }

    pub fn cut(&mut self, hand: &str, fortune: u32, roll: impl FnMut() -> f32) -> Option<Change> {
        self.cut_with_bonus(hand, fortune, DEFAULT_FORTUNE_BONUS, roll)
    }

    /// ChanceResult.rollOutput draws for each unit, including certain outputs.
    /// The base chance is a float, the configured Fortune bonus a double.
    pub fn cut_with_bonus(
        &mut self,
        hand: &str,
        fortune: u32,
        bonus_per_level: f64,
        mut roll: impl FnMut() -> f32,
    ) -> Option<Change> {
        if self.carved || self.count == 0 {
            return None;
        }
        let kind = tool(hand)?;
        let recipe = RECIPES
            .cuts
            .iter()
            .find(|c| c.1 == kind && c.0.contains(&self.id))?;
        let mut change = Change {
            wear: true,
            sound: recipe.3.as_deref(),
            ..Change::default()
        };
        for (item, count, chance) in &recipe.2 {
            let threshold = f64::from(*chance) + bonus_per_level * f64::from(fortune);
            let kept = (0..*count)
                .filter(|_| f64::from(roll()) <= threshold)
                .count() as u32;
            if kept > 0 {
                change.output.push(Stack(item.clone(), kept));
            }
        }
        self.extract(1);
        Some(change)
    }
}
