//! Single-input processing for New Age, Diesel Generators, Petrochem,
//! Enchantment Industry and Dragons Plus.
//! The host controls timing, tank routing, heat selection and the tag registry.
//! A completed operation is one transaction on the server.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Mode {
    Energising,
    Grinding,
    Freezing,
    Ending,
    Heated,
    Superheated,
    Atmospheric,
    Flash,
    Vacuum,
    DieselFuel,
    GasolineFuel,
    TurbineFuel,
}

/// Plain items or millibuckets, depending on the operation. Grinding converts
/// one item to a fluid amount, while freezing and ending convert item to item.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub id: String,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub contents: Option<Product>,
    pub capacity: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProcessError {
    WrongMode,
    WrongInput,
    InsufficientInput,
    InsufficientEnergy,
    BlockedOutput,
}

#[derive(Debug, Serialize)]
pub struct Recipe {
    mode: Mode,
    input: String,
    tagged: bool,
    amount: u32,
    energy: u32,
    ticks: Option<u32>,
    products: Vec<Product>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Input {
    Item {
        item: String,
    },
    ItemTag {
        tag: String,
    },
    Fluid {
        #[serde(rename = "type")]
        kind: String,
        fluid: String,
        amount: u32,
    },
    FluidTag {
        #[serde(rename = "type")]
        kind: String,
        tag: String,
        amount: u32,
    },
    DieselTag {
        #[serde(rename = "type")]
        kind: String,
        fluid_tag: String,
        amount: u32,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Condition {
    #[serde(rename = "neoforge:mod_loaded")]
    Loaded { modid: String },
    #[serde(rename = "neoforge:not")]
    Not { value: ModLoaded },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModLoaded {
    #[serde(rename = "type")]
    kind: String,
    modid: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, rename = "neoforge:conditions")]
    conditions: Vec<Condition>,
    ingredients: [Input; 1],
    energy_needed: Option<u32>,
    heat_requirement: Option<String>,
    processing_time: Option<u32>,
    mode: Option<String>,
    results: Vec<serde_json::Value>,
}

fn part(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
}

pub(crate) fn valid_id(id: &str) -> bool {
    !matches!(id, "minecraft:air" | "minecraft:empty")
        && id
            .split_once(':')
            .is_some_and(|(ns, path)| part(ns) && path.split('/').all(part))
}

impl Recipe {
    /// `None` means an applicable NeoForge condition disabled this recipe.
    pub fn parse(bytes: &[u8], mod_loaded: impl Fn(&str) -> bool) -> Result<Option<Self>, String> {
        let raw: Raw = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        for condition in raw.conditions {
            let (id, required) = match condition {
                Condition::Loaded { modid } => (modid, true),
                Condition::Not { value } if value.kind == "neoforge:mod_loaded" => {
                    (value.modid, false)
                }
                _ => return Err("unsupported recipe condition".into()),
            };
            if !part(&id) {
                return Err("invalid mod id".into());
            }
            if mod_loaded(&id) != required {
                return Ok(None);
            }
        }
        let (mode, count) = match (
            raw.kind.as_str(),
            raw.heat_requirement.as_deref(),
            raw.mode.as_deref(),
        ) {
            ("create_new_age:energising", None, None) => (Mode::Energising, 1),
            ("create_enchantment_industry:grinding", None, None) => (Mode::Grinding, 1),
            ("create_dragons_plus:freezing", None, None) => (Mode::Freezing, 1),
            ("create_dragons_plus:ending", None, None) => (Mode::Ending, 1),
            ("createdieselgenerators:distillation", Some("heated"), None) => (Mode::Heated, 2),
            ("createdieselgenerators:distillation", Some("superheated"), None) => {
                (Mode::Superheated, 2)
            }
            ("petrochem:distilling", None, Some("DISTIL_ATMOSPHERIC")) => (Mode::Atmospheric, 4),
            ("petrochem:distilling", None, Some("DISTIL_FLASH")) => (Mode::Flash, 3),
            ("petrochem:distilling", None, Some("DISTIL_VACUUM")) => (Mode::Vacuum, 3),
            ("petrochem:diesel_engine_fuel", None, None) => (Mode::DieselFuel, 0),
            ("petrochem:gasoline_engine_fuel", None, None) => (Mode::GasolineFuel, 0),
            ("petrochem:turbine_fuel", None, None) => (Mode::TurbineFuel, 0),
            _ => return Err("unsupported machine or processing mode".into()),
        };
        let item_output = matches!(mode, Mode::Energising | Mode::Ending | Mode::Freezing);
        let item_input = item_output || mode == Mode::Grinding;
        let diesel = matches!(mode, Mode::Heated | Mode::Superheated);
        if raw.results.len() != count
            || raw.energy_needed.is_some() != (mode == Mode::Energising)
            || raw.energy_needed == Some(0)
            || (mode != Mode::Grinding && raw.processing_time == Some(0))
            || ((diesel || count == 0) && raw.processing_time.is_none())
        {
            return Err("invalid result count, energy or processing time".into());
        }
        let [ingredient] = raw.ingredients;
        let (input, tagged, amount) = match ingredient {
            Input::Item { item } if item_input => (item, false, 1),
            Input::ItemTag { tag } if item_input => (tag, true, 1),
            Input::DieselTag {
                kind,
                fluid_tag,
                amount,
            } if diesel && kind == "fluid_tag" => (fluid_tag, true, amount),
            Input::Fluid {
                kind,
                fluid,
                amount,
            } if !item_input && !diesel && kind == "neoforge:single" => (fluid, false, amount),
            Input::FluidTag { kind, tag, amount }
                if !item_input && !diesel && kind == "neoforge:tag" =>
            {
                (tag, true, amount)
            }
            _ => return Err("unsupported ingredient for machine".into()),
        };
        if !valid_id(&input) || amount == 0 {
            return Err("invalid ingredient or amount".into());
        }
        let mut products = Vec::with_capacity(count);
        for value in raw.results {
            let product = if item_output {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Item {
                    id: String,
                }
                let item: Item = serde_json::from_value(value).map_err(|e| e.to_string())?;
                Product {
                    id: item.id,
                    amount: 1,
                }
            } else {
                serde_json::from_value(value).map_err(|e| e.to_string())?
            };
            if !valid_id(&product.id) || product.amount == 0 {
                return Err("invalid product or amount".into());
            }
            products.push(product);
        }
        Ok(Some(Self {
            mode,
            input,
            tagged,
            amount,
            energy: raw.energy_needed.unwrap_or(0),
            ticks: raw.processing_time,
            products,
        }))
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }
    /// The recipe's input id and whether it names a tag instead of one id.
    pub fn input(&self) -> (&str, bool) {
        (&self.input, self.tagged)
    }
    pub fn energy(&self) -> u32 {
        self.energy
    }
    /// Processing time or fuel duration when specified by the pack.
    pub fn ticks(&self) -> Option<u32> {
        self.ticks
    }
    pub fn products(&self) -> &[Product] {
        &self.products
    }
    pub fn input_amount(&self) -> u32 {
        self.amount
    }

    pub fn matches_input(&self, id: &str, tag_matches: impl Fn(&str, &str) -> bool) -> bool {
        if self.tagged {
            valid_id(id) && tag_matches(&self.input, id)
        } else {
            self.input == id
        }
    }

    /// One output per fraction, in recipe order. The host supplies distinct
    /// slots/tanks and removes empty inputs. Fuel recipes consume one batch
    /// when ignited, after which the engine may run for `ticks()` ticks.
    pub fn process(
        &self,
        machine: Mode,
        input: &mut Product,
        energy: &mut u32,
        outputs: &mut [Output],
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> Result<(), ProcessError> {
        if self.mode != machine {
            return Err(ProcessError::WrongMode);
        }
        if !self.matches_input(&input.id, tag_matches) {
            return Err(ProcessError::WrongInput);
        }
        if input.amount < self.amount {
            return Err(ProcessError::InsufficientInput);
        }
        if *energy < self.energy {
            return Err(ProcessError::InsufficientEnergy);
        }
        if outputs.len() < self.products.len() {
            return Err(ProcessError::BlockedOutput);
        }
        for (out, product) in outputs.iter().zip(&self.products) {
            let stored = match &out.contents {
                None => 0,
                Some(old) if old.id == product.id => old.amount,
                _ => return Err(ProcessError::BlockedOutput),
            };
            if product.amount > out.capacity.saturating_sub(stored) {
                return Err(ProcessError::BlockedOutput);
            }
        }
        input.amount -= self.amount;
        *energy -= self.energy;
        for (out, product) in outputs.iter_mut().zip(&self.products) {
            if let Some(old) = &mut out.contents {
                old.amount += product.amount;
            } else {
                out.contents = Some(product.clone());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(id: &str, amount: u32) -> Product {
        Product {
            id: id.into(),
            amount,
        }
    }

    #[test]
    fn grinding_is_conditional_and_one_whole_item_must_fit_as_fluid() {
        let data = br#"{"type":"create_enchantment_industry:grinding",
            "neoforge:conditions":[{"type":"neoforge:mod_loaded","modid":"addon"}],
            "ingredients":[{"item":"addon:crystal"}],"results":[{"id":"test:xp","amount":9}]}"#;
        assert!(Recipe::parse(data, |_| false).unwrap().is_none());
        let r = Recipe::parse(data, |id| id == "addon").unwrap().unwrap();
        let mut feed = product("addon:crystal", 2);
        let mut energy = 0;
        let mut tank = [Output {
            contents: Some(product("test:xp", 2)),
            capacity: 10,
        }];
        assert_eq!(
            r.process(
                Mode::Grinding,
                &mut feed,
                &mut energy,
                &mut tank,
                |_, _| panic!()
            ),
            Err(ProcessError::BlockedOutput)
        );
        assert_eq!(feed.amount, 2);
        tank[0].capacity = 11;
        r.process(
            Mode::Grinding,
            &mut feed,
            &mut energy,
            &mut tank,
            |_, _| panic!(),
        )
        .unwrap();
        assert_eq!(feed.amount, 1);
        assert_eq!(tank[0].contents, Some(product("test:xp", 11)));
    }

    #[test]
    fn ending_and_freezing_transform_tagged_and_plain_items_in_their_own_modes() {
        let ending = br#"{"type":"create_dragons_plus:ending","ingredients":[{"tag":"test:fruit"}],"results":[{"id":"test:pearl"}]}"#;
        let freezing = br#"{"type":"create_dragons_plus:freezing","ingredients":[{"item":"test:pear"}],"results":[{"id":"test:ice"}]}"#;
        for (data, mode, result) in [
            (ending.as_slice(), Mode::Ending, "test:pearl"),
            (freezing.as_slice(), Mode::Freezing, "test:ice"),
        ] {
            let r = Recipe::parse(data, |_| false).unwrap().unwrap();
            let mut feed = product("test:pear", 1);
            let mut energy = 0;
            let mut slot = [Output {
                contents: None,
                capacity: 1,
            }];
            r.process(mode, &mut feed, &mut energy, &mut slot, |tag, id| {
                mode == Mode::Ending && tag == "test:fruit" && id == "test:pear"
            })
            .unwrap();
            assert_eq!(feed.amount, 0);
            assert_eq!(slot[0].contents, Some(product(result, 1)));
        }
    }

    #[test]
    fn energising_debits_one_tagged_item_and_exact_energy_only_on_success() {
        let data = br#"{"type":"create_new_age:energising","energy_needed":80,
            "ingredients":[{"tag":"test:metal"}],"results":[{"id":"test:charged"}]}"#;
        let recipe = Recipe::parse(data, |_| false).unwrap().unwrap();
        let mut feed = product("test:iron", 2);
        let mut energy = 79;
        let mut slot = [Output {
            contents: None,
            capacity: 64,
        }];
        let matches = |tag: &str, id: &str| tag == "test:metal" && id == "test:iron";
        assert_eq!(
            recipe.process(Mode::Energising, &mut feed, &mut energy, &mut slot, matches),
            Err(ProcessError::InsufficientEnergy)
        );
        assert_eq!(
            (feed.amount, energy, slot[0].contents.clone()),
            (2, 79, None)
        );
        energy = 82;
        recipe
            .process(Mode::Energising, &mut feed, &mut energy, &mut slot, matches)
            .unwrap();
        assert_eq!(
            (feed.amount, energy, slot[0].contents.clone()),
            (1, 2, Some(product("test:charged", 1)))
        );
    }

    #[test]
    fn distillation_preserves_feed_and_all_fractions_when_last_tank_would_overflow() {
        let data=br#"{"type":"createdieselgenerators:distillation","heat_requirement":"heated","processing_time":15,
          "ingredients":[{"type":"fluid_tag","fluid_tag":"test:oil","amount":50}],
          "results":[{"id":"test:fuel","amount":20},{"id":"test:residue","amount":30}]}"#;
        let r = Recipe::parse(data, |_| false).unwrap().unwrap();
        let mut feed = product("test:oil", 60);
        let mut energy = 0;
        let mut tanks = [
            Output {
                contents: None,
                capacity: 20,
            },
            Output {
                contents: Some(product("test:residue", u32::MAX - 29)),
                capacity: u32::MAX,
            },
        ];
        let saved = tanks.clone();
        assert_eq!(
            r.process(Mode::Heated, &mut feed, &mut energy, &mut tanks, |_, _| {
                true
            }),
            Err(ProcessError::BlockedOutput)
        );
        assert_eq!(tanks, saved);
        assert_eq!(feed.amount, 60);
        tanks[1].contents = None;
        r.process(Mode::Heated, &mut feed, &mut energy, &mut tanks, |_, _| {
            true
        })
        .unwrap();
        assert_eq!(feed.amount, 10);
        assert_eq!(tanks[0].contents, Some(product("test:fuel", 20)));
        assert_eq!(tanks[1].contents, Some(product("test:residue", 30)));
    }

    #[test]
    fn petrochem_uses_pack_amounts_without_assuming_equal_input_and_output_totals() {
        let data = br#"{"type":"petrochem:distilling","mode":"DISTIL_FLASH",
            "ingredients":[{"type":"neoforge:single","fluid":"test:raw","amount":90}],
            "results":[{"id":"test:a","amount":80},{"id":"test:b","amount":20},{"id":"test:c","amount":10}]}"#;
        let r = Recipe::parse(data, |_| false).unwrap().unwrap();
        let mut fluid = product("test:raw", 90);
        let mut tanks = vec![
            Output {
                contents: None,
                capacity: 80
            };
            3
        ];
        let mut energy = 0;
        r.process(
            Mode::Flash,
            &mut fluid,
            &mut energy,
            &mut tanks,
            |_, _| panic!(),
        )
        .unwrap();
        assert_eq!(fluid.amount, 0);
        let amounts: Vec<_> = tanks
            .into_iter()
            .map(|tank| tank.contents.unwrap().amount)
            .collect();
        assert_eq!(amounts, [80, 20, 10]);
        assert_eq!(r.ticks(), None);
    }

    #[test]
    fn fuel_respects_mod_condition_engine_type_and_nonzero_amounts() {
        let data = r#"{"type":"petrochem:turbine_fuel","processing_time":7,
            "neoforge:conditions":[{"type":"neoforge:not","value":{"type":"neoforge:mod_loaded","modid":"expert"}}],
            "ingredients":[{"type":"neoforge:single","fluid":"test:gas","amount":5}],"results":[]}"#;
        assert!(
            Recipe::parse(data.as_bytes(), |id| id == "expert")
                .unwrap()
                .is_none()
        );
        assert!(Recipe::parse(data.replace(":5", ":0").as_bytes(), |_| false).is_err());
        let recipe = Recipe::parse(data.as_bytes(), |_| false).unwrap().unwrap();
        let mut gas = product("test:gas", 6);
        let mut energy = 0;
        assert_eq!(
            recipe.process(Mode::DieselFuel, &mut gas, &mut energy, &mut [], |_, _| {
                false
            }),
            Err(ProcessError::WrongMode)
        );
        recipe
            .process(Mode::TurbineFuel, &mut gas, &mut energy, &mut [], |_, _| {
                false
            })
            .unwrap();
        assert_eq!((gas.amount, recipe.ticks()), (1, Some(7)));
    }
}
