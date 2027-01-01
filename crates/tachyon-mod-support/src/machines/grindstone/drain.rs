use super::{GrindTick, Grindstone, GrindstoneDrive, Output, Product, Recipes, Snapshot};
use crate::industry::valid_id;
use serde::{Deserialize, Serialize, Serializer};

const CAPACITY: u32 = 1_000;

/// One plain stack, a fixed-capacity tank and the stroke that owns their progress.
#[derive(Debug, Deserialize)]
#[serde(try_from = "SavedDrain")]
pub struct Drain {
    input: Option<Product>,
    tank: Output,
    machine: Grindstone,
    // Only populated between deserialization and the first tick with a registry.
    pending: Option<Snapshot>,
}

impl Default for Drain {
    fn default() -> Self {
        Self {
            input: None,
            tank: Output {
                capacity: CAPACITY,
                contents: None,
            },
            machine: Grindstone::default(),
            pending: None,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedDrain {
    // Empty slots are explicit nulls. A missing field means an incomplete save.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    input: Option<Product>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    fluid: Option<Product>,
    machine: Snapshot,
}

impl Serialize for Drain {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SavedDrain {
            input: self.input.clone(),
            fluid: self.fluid().cloned(),
            machine: self
                .pending
                .clone()
                .unwrap_or_else(|| self.machine.snapshot()),
        }
        .serialize(serializer)
    }
}

fn valid_stack(item: &Product) -> bool {
    (1..=64).contains(&item.amount) && valid_id(&item.id)
}

impl TryFrom<SavedDrain> for Drain {
    type Error = &'static str;

    fn try_from(saved: SavedDrain) -> Result<Self, Self::Error> {
        saved.machine.validate()?;
        if saved.input.as_ref().is_some_and(|item| !valid_stack(item)) {
            return Err("invalid grindstone input");
        }
        if let Some(fluid) = &saved.fluid
            && (!(1..=CAPACITY).contains(&fluid.amount) || !valid_id(&fluid.id))
        {
            return Err("invalid grindstone fluid");
        }
        if let Snapshot::Grinding {
            item,
            ingredient,
            tagged,
            result,
            ..
        } = &saved.machine
            && (saved.input.as_ref().is_none_or(|input| input.id != *item)
                || !valid_id(ingredient)
                || (!*tagged && ingredient != item)
                || !valid_id(&result.id))
        {
            return Err("invalid grindstone recipe or missing feed");
        }
        Ok(Self {
            input: saved.input,
            tank: Output {
                contents: saved.fluid,
                capacity: CAPACITY,
            },
            pending: Some(saved.machine),
            machine: Grindstone::default(),
        })
    }
}

impl Drain {
    pub fn input(&self) -> Option<&Product> {
        self.input.as_ref()
    }

    pub fn fluid(&self) -> Option<&Product> {
        self.tank.contents.as_ref()
    }

    pub fn insert(&mut self, item: Product) -> bool {
        if self.input.is_some() || !valid_stack(&item) {
            return false;
        }
        self.input = Some(item);
        true
    }

    /// Removing the feed cancels unpaid work, even before the first tick.
    pub fn take(&mut self) -> Option<Product> {
        self.machine.batch = None;
        if matches!(self.pending, Some(Snapshot::Grinding { .. })) {
            self.pending = None;
        }
        self.input.take()
    }

    pub fn drain(&mut self, id: &str, amount: u32) -> u32 {
        let Some(fluid) = self.tank.contents.as_mut().filter(|fluid| fluid.id == id) else {
            return 0;
        };
        let moved = amount.min(fluid.amount);
        fluid.amount -= moved;
        if fluid.amount == 0 {
            self.tank.contents = None;
        }
        moved
    }

    pub fn tick(
        &mut self,
        recipes: &Recipes,
        drive: GrindstoneDrive,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> GrindTick {
        if let Some(snapshot) = self.pending.take() {
            self.machine = Grindstone::restore(snapshot, recipes, self.input.as_ref(), &item_tag);
        }
        let outcome = self.machine.tick_slot(
            recipes,
            drive,
            self.input.as_mut(),
            &mut self.tank,
            item_tag,
        );
        if self.input.as_ref().is_some_and(|input| input.amount == 0) {
            self.input = None;
        }
        outcome
    }

    pub fn is_empty(&self) -> bool {
        self.input.is_none()
            && self.fluid().is_none()
            && self.machine.returning <= 0.0
            && !matches!(self.pending, Some(Snapshot::Returning { .. }))
    }
}
