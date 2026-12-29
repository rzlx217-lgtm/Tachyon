//! Petrochem 1.3.3 SmallEngineBlockEntity. Keep one instance per loaded
//! block. The fractional debit survives network changes but not chunk load.
use super::{Recipes, tank::Segment};
use crate::industry::Mode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Deserialize, Serialize)]
pub struct SmallEngineData {
    id: String,
    #[serde(rename = "Tanks")]
    tanks: [Segment; 1],
    #[serde(default)]
    load: f32,
    #[serde(default)]
    consumption: f32,
    #[serde(skip)]
    counter: f32,
    // The host owns the speed setting, modulator and kinetic network state.
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl SmallEngineData {
    /// Tick with actual shaft RPM, including zero when overstressed. Supply
    /// stress / capacity when the network updates, otherwise keep saved load.
    /// Returns the millibuckets drained this tick. The persisted consumption
    /// field reports a rate and must never be treated as outstanding payment.
    pub fn tick_block(
        &mut self,
        recipes: &Recipes,
        rpm: f32,
        network_load: Option<f32>,
        fluid_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<u32, &'static str> {
        if self.id != "petrochem:small_engine" {
            return Err("expected Petrochem small engine");
        }
        let load = network_load.unwrap_or(self.load);
        if !rpm.is_finite() || !load.is_finite() || load < 0.0 {
            return Err("invalid small engine speed or load");
        }
        let tank = &mut self.tanks[0];
        let rate = tank
            .checked(2000)?
            .and_then(|fluid| {
                recipes
                    .selected_machine(Mode::GasolineFuel, &fluid.id, fluid_tag)
                    .filter(|recipe| recipe.input_amount() <= fluid.amount)
            })
            .map_or(0.0, |recipe| {
                let duration = recipe.ticks().expect("fuel requires a duration");
                (recipe.input_amount() as f32 / duration as f32) * load.max(0.3)
            });
        if !rate.is_finite() {
            return Err("invalid small engine consumption");
        }
        self.load = load;
        self.consumption = rate;
        if rpm == 0.0 || rate == 0.0 {
            return Ok(0);
        }
        self.counter += rate;
        // Petrochem tests strictly greater than one, then drains the entire
        // integer portion. Exactly one mB stays pending until another tick.
        if self.counter <= 1.0 {
            return Ok(0);
        }
        let fuel = tank.content.fluid.as_mut().expect("rate requires fuel");
        let drained = (self.counter.floor() as u32).min(fuel.amount);
        self.counter = self.counter.fract();
        fuel.amount -= drained;
        if fuel.amount == 0 {
            tank.content.fluid = None;
            self.consumption = 0.0;
        }
        Ok(drained)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn recipes(duration: u32) -> Recipes {
        let recipe = json!({
            "type":"petrochem:gasoline_engine_fuel", "processing_time":duration,
            "ingredients":[{"type":"neoforge:tag","tag":"c:gasoline","amount":1}],
            "results":[]
        });
        let files = [(
            "recipe/petrochem:gasoline_engine_fuel/gasoline".into(),
            vec![serde_json::to_vec(&recipe).unwrap()],
        )];
        let (recipes, errors) = Recipes::from_resolved_files(&files, |_| true);
        assert!(errors.is_empty());
        recipes
    }

    fn gasoline(tag: &str, id: &str) -> bool {
        tag == "c:gasoline" && id == "test:petrol"
    }

    fn block(amount: u32) -> Value {
        json!({
            "id":"petrochem:small_engine", "ScrollValue":-64, "modulator":1.0,
            "load":0.0,"consumption":0.0,
            "Tanks":[{"TankContent":{"Fluid":{"id":"test:petrol","amount":amount}},
                "Level":{"Value":0.7}}]
        })
    }

    #[test]
    fn low_load_uses_the_minimum_rate_and_stalled_ticks_do_not_advance_it() {
        let recipes = recipes(12);
        let mut engine: SmallEngineData = serde_json::from_value(block(2)).unwrap();
        for _ in 0..39 {
            assert_eq!(
                engine.tick_block(&recipes, -64.0, Some(0.1), gasoline),
                Ok(0)
            );
        }
        for _ in 0..20 {
            assert_eq!(engine.tick_block(&recipes, 0.0, Some(1.0), gasoline), Ok(0));
        }
        assert_eq!(engine.tick_block(&recipes, 64.0, None, gasoline), Ok(1));
        // The fractional remainder from the low-load ticks carries over.
        for _ in 0..11 {
            assert_eq!(engine.tick_block(&recipes, 64.0, None, gasoline), Ok(0));
        }
        assert_eq!(engine.tick_block(&recipes, 64.0, None, gasoline), Ok(1));
        let mut expected = block(2);
        expected["load"] = json!(1.0);
        expected["Tanks"][0]["TankContent"] = json!({});
        assert_eq!(serde_json::to_value(engine).unwrap(), expected);
    }

    #[test]
    fn reload_keeps_load_but_discards_pending_fraction_and_recomputes_the_rate() {
        let recipes = recipes(1);
        let mut engine: SmallEngineData = serde_json::from_value(block(3)).unwrap();
        assert_eq!(
            engine.tick_block(&recipes, -64.0, Some(0.5), gasoline),
            Ok(0)
        );
        let mut saved = serde_json::to_value(&engine).unwrap();
        let mut expected = block(3);
        expected["load"] = json!(0.5);
        expected["consumption"] = json!(0.5);
        assert_eq!(saved, expected);
        saved["consumption"] = json!(99.0);
        let mut restored: SmallEngineData = serde_json::from_value(saved).unwrap();
        for _ in 0..2 {
            assert_eq!(restored.tick_block(&recipes, -64.0, None, gasoline), Ok(0));
        }
        assert_eq!(serde_json::to_value(&restored).unwrap(), expected);
        // Exactly one mB is still pending. Another full-load tick drains two.
        assert_eq!(
            restored.tick_block(&recipes, -64.0, Some(1.0), gasoline),
            Ok(2)
        );
        let saved = serde_json::to_value(restored).unwrap();
        assert_eq!(saved["Tanks"][0]["TankContent"]["Fluid"]["amount"], 1);
    }

    #[test]
    fn invalid_tank_or_network_and_missing_fuel_cannot_drain_the_block() {
        let recipes = recipes(1);
        for (amount, rpm, load) in [(2001, 64.0, 1.0), (1, f32::NAN, 1.0), (1, 64.0, -1.0)] {
            let original = block(amount);
            let mut engine: SmallEngineData = serde_json::from_value(original.clone()).unwrap();
            assert!(
                engine
                    .tick_block(&recipes, rpm, Some(load), gasoline)
                    .is_err()
            );
            assert_eq!(serde_json::to_value(engine).unwrap(), original);
        }
        let mut engine: SmallEngineData = serde_json::from_value(block(1)).unwrap();
        for _ in 0..10 {
            assert_eq!(engine.tick_block(&recipes, 64.0, None, |_, _| false), Ok(0));
        }
        assert_eq!(serde_json::to_value(engine).unwrap(), block(1));
    }
}
