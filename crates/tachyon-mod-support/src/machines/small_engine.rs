//! Petrochem 1.3.3 small and medium engines. Keep one instance per loaded
//! block. The fractional debit survives network changes but not chunk load.
use super::{Recipes, tank::Segment};
use crate::industry::{Mode, Output, Product, valid_id};
mod mount;
pub use mount::{SmallEngineDrive, SmallEngineMount};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Deserialize, Serialize)]
#[serde(transparent)]
pub struct SmallEngineData(EngineData);

#[derive(Deserialize, Serialize)]
pub struct MediumEngineData {
    /// Set on a redstone change, retained when reloading a powered block.
    #[serde(default)]
    pub disabled: bool,
    #[serde(flatten)]
    pub(super) engine: EngineData,
}

/// MediumEngineBlockEntity reads the attached powered shaft each server tick.
/// Its generated speed can differ from the speed of the kinetic network.
#[derive(Clone, Copy)]
pub struct PoweredShaft {
    pub generated_rpm: f32,
    pub stress: f32,
    pub capacity: f32,
}

#[derive(Deserialize, Serialize)]
pub(super) struct EngineData {
    pub(super) id: String,
    #[serde(rename = "Tanks")]
    tanks: [Segment; 1],
    #[serde(default)]
    load: f32,
    #[serde(default)]
    consumption: f32,
    #[serde(skip)]
    counter: f32,
    // Retain the speed setting, signal modulator and kinetic network state.
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl SmallEngineData {
    const CAPACITY: u32 = 2000;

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
        if self.0.id != "petrochem:small_engine" {
            return Err("expected Petrochem small engine");
        }
        self.0.meter(
            recipes,
            Mode::GasolineFuel,
            rpm,
            network_load.unwrap_or(self.0.load),
            fluid_tag,
        )
    }
}

impl MediumEngineData {
    pub(super) const CAPACITY: u32 = 4000;

    /// Pass None for a disconnected shaft. Redstone cuts generated rotation
    /// without erasing the current load or the fractional fuel debit.
    pub fn tick_block(
        &mut self,
        recipes: &Recipes,
        shaft: Option<PoweredShaft>,
        fluid_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<u32, &'static str> {
        if self.engine.id != "petrochem:medium_engine" {
            return Err("expected Petrochem medium engine");
        }
        let Some(shaft) = shaft else { return Ok(0) };
        if !shaft.stress.is_finite()
            || shaft.stress < 0.0
            || !shaft.capacity.is_finite()
            || shaft.capacity < 0.0
            || !shaft.generated_rpm.is_finite()
        {
            return Err("invalid powered shaft");
        }
        // The reference converts NaN from zero stress and capacity to zero.
        let load = if shaft.stress == 0.0 {
            0.0
        } else {
            shaft.stress / shaft.capacity
        };
        let rpm = if self.disabled {
            0.0
        } else {
            shaft.generated_rpm
        };
        self.engine
            .meter(recipes, Mode::DieselFuel, rpm, load, fluid_tag)
    }
}

impl EngineData {
    pub(super) fn position(&self) -> Result<[i32; 3], &'static str> {
        let coordinate = |key: &str| {
            self.extra
                .get(key)
                .and_then(|v| v.as_i64())
                .and_then(|n| i32::try_from(n).ok())
                .ok_or("invalid engine position")
        };
        Ok([coordinate("x")?, coordinate("y")?, coordinate("z")?])
    }

    pub(super) fn fill(
        &mut self,
        source: &mut Output,
        limit: u32,
        capacity: u32,
    ) -> Result<u32, &'static str> {
        let Some(fluid) = source.contents.as_mut() else {
            return Ok(0);
        };
        if !valid_id(&fluid.id) || !(1..=source.capacity).contains(&fluid.amount) {
            return Err("invalid pipe fluid");
        }
        let tank = &mut self.tanks[0];
        let stored = match tank.checked(capacity)? {
            Some(other) if other.id != fluid.id => return Ok(0),
            Some(same) => same.amount,
            None => 0,
        };
        let moved = limit.min(fluid.amount).min(capacity - stored);
        if moved > 0 {
            tank.content
                .fluid
                .get_or_insert_with(|| Product {
                    id: fluid.id.clone(),
                    amount: 0,
                })
                .amount += moved;
            fluid.amount -= moved;
            if fluid.amount == 0 {
                source.contents = None;
            }
        }
        Ok(moved)
    }

    fn meter(
        &mut self,
        recipes: &Recipes,
        mode: Mode,
        rpm: f32,
        load: f32,
        fluid_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<u32, &'static str> {
        let (capacity, minimum) = match mode {
            Mode::GasolineFuel => (SmallEngineData::CAPACITY, 0.3),
            Mode::DieselFuel => (MediumEngineData::CAPACITY, 0.5),
            _ => return Err("unsupported kinetic engine fuel"),
        };
        if !rpm.is_finite() || !load.is_finite() || load < 0.0 {
            return Err("invalid engine speed or load");
        }
        let tank = &mut self.tanks[0];
        let rate = tank
            .checked(capacity)?
            .and_then(|fluid| {
                recipes
                    .selected_machine(mode, &fluid.id, fluid_tag)
                    .filter(|recipe| recipe.input_amount() <= fluid.amount)
            })
            .map_or(0.0, |recipe| {
                let duration = recipe.ticks().expect("fuel requires a duration");
                (recipe.input_amount() as f32 / duration as f32) * load.max(minimum)
            });
        if !rate.is_finite() {
            return Err("invalid engine consumption");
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

    fn placed_small() -> SmallEngineData {
        serde_json::from_value(json!({
            "id":"petrochem:small_engine", "x":7, "y":12, "z":-6, "ScrollValue":-120,
            "Tanks":[{"TankContent":{}}]
        }))
        .unwrap()
    }

    #[test]
    fn bottom_pipe_supplies_two_horizontal_shaft_ends_and_redstone_scales_the_drive() {
        let recipes = recipes(12);
        let mut engine = placed_small();
        let mut mount = engine.mount("west").unwrap();
        let mut source = Output {
            capacity: 8000,
            contents: Some(Product {
                id: "test:petrol".into(),
                amount: 2001,
            }),
        };
        assert_eq!(mount.inlet(), ([7, 11, -6], "down"));
        assert_eq!(mount.fill_from([6, 12, -6], &mut source, 2001), Ok(0));
        assert_eq!(
            mount
                .drive(&recipes, None, 10.0, gasoline)
                .unwrap()
                .generated_rpm,
            0.0
        );
        assert_eq!(mount.fill_from([7, 11, -6], &mut source, 2001), Ok(2000));
        assert_eq!(source.contents.unwrap().amount, 1);
        let drive = mount.drive(&recipes, Some(5), 10.0, gasoline).unwrap();
        assert_eq!(drive.shafts, [[6, 12, -6], [8, 12, -6]]);
        assert_eq!((drive.generated_rpm, drive.capacity_per_rpm), (80.0, 32.0));
        let saved = serde_json::to_value(engine).unwrap();
        let mut engine: SmallEngineData = serde_json::from_value(saved).unwrap();
        let mut mount = engine.mount("south").unwrap();
        let drive = mount.drive(&recipes, None, 10.0, gasoline).unwrap();
        assert_eq!(drive.shafts, [[7, 12, -7], [7, 12, -5]]);
        assert_eq!(drive.generated_rpm, -80.0);
        assert_eq!(
            mount
                .drive(&recipes, None, 10.0, |_, _| false)
                .unwrap()
                .generated_rpm,
            0.0
        );
    }

    #[test]
    fn stopped_generator_burns_only_when_the_network_turns_its_shaft() {
        let recipes = recipes(1);
        let mut engine = placed_small();
        let mut mount = engine.mount("north").unwrap();
        let mut source = Output {
            capacity: 8,
            contents: Some(Product {
                id: "test:petrol".into(),
                amount: 2,
            }),
        };
        assert_eq!(mount.fill_from([7, 11, -6], &mut source, 8), Ok(2));
        assert!(source.contents.is_none());
        let drive = mount.drive(&recipes, Some(15), 10.0, gasoline).unwrap();
        assert_eq!((drive.generated_rpm, drive.capacity_per_rpm), (0.0, 0.0));
        for _ in 0..4 {
            assert_eq!(engine.tick_block(&recipes, 0.0, Some(1.0), gasoline), Ok(0));
        }
        assert_eq!(engine.tick_block(&recipes, 64.0, None, gasoline), Ok(0));
        assert_eq!(engine.tick_block(&recipes, 64.0, None, gasoline), Ok(2));
        assert_eq!(
            engine
                .mount("north")
                .unwrap()
                .drive(&recipes, Some(0), 10.0, gasoline)
                .unwrap()
                .generated_rpm,
            0.0
        );
    }

    fn diesel_recipes() -> Recipes {
        let files = [(
            "recipe/petrochem:diesel_engine_fuel/diesel".into(),
            vec![
                br#"{
            "type":"petrochem:diesel_engine_fuel", "processing_time":5,
            "ingredients":[{"type":"neoforge:tag","tag":"c:diesel","amount":1}],
            "results":[]
        }"#
                .to_vec(),
            ],
        )];
        let (recipes, errors) = Recipes::from_resolved_files(&files, |_| true);
        assert!(errors.is_empty());
        recipes
    }

    fn diesel(tag: &str, id: &str) -> bool {
        tag == "c:diesel" && id == "test:diesel"
    }

    fn medium(amount: u32) -> Value {
        json!({
            "id":"petrochem:medium_engine", "ScrollValue":64,
            "load":0.0, "consumption":0.0, "disabled":false,
            "Tanks":[{"TankContent":{"Fluid":{"id":"test:diesel","amount":amount}},
                "Level":{"Value":0.25}}]
        })
    }

    #[test]
    fn medium_meter_uses_generated_speed_and_half_load_floor_across_interruptions() {
        let recipes = diesel_recipes();
        let mut engine: MediumEngineData = serde_json::from_value(medium(4000)).unwrap();
        let mut shaft = PoweredShaft {
            generated_rpm: -64.0,
            stress: 0.0,
            capacity: 0.0,
        };
        // Eight low-load ticks accumulate 0.8 mB, including a 0/0 network.
        for i in 0..8 {
            assert_eq!(engine.tick_block(&recipes, Some(shaft), diesel), Ok(0));
            if i == 0 {
                assert_eq!(serde_json::to_value(&engine).unwrap()["load"], 0.0);
                shaft.stress = 2.0;
                shaft.capacity = 8.0;
            }
        }
        let before = serde_json::to_value(&engine).unwrap();
        assert_eq!(before["load"], 0.25);
        assert_eq!(before["consumption"], json!(0.1_f32));
        for _ in 0..12 {
            assert_eq!(engine.tick_block(&recipes, None, diesel), Ok(0));
            assert_eq!(
                engine.tick_block(
                    &recipes,
                    Some(PoweredShaft {
                        generated_rpm: 0.0,
                        ..shaft
                    }),
                    diesel
                ),
                Ok(0)
            );
        }
        assert_eq!(serde_json::to_value(&engine).unwrap(), before);
        shaft.stress = 6.0;
        assert_eq!(engine.tick_block(&recipes, Some(shaft), diesel), Ok(0));
        assert_eq!(engine.tick_block(&recipes, Some(shaft), diesel), Ok(1));
        let mut expected = medium(3999);
        expected["load"] = json!(0.75);
        expected["consumption"] = json!(0.15_f32);
        assert_eq!(serde_json::to_value(engine).unwrap(), expected);
    }

    #[test]
    fn medium_reload_keeps_redstone_but_never_restores_fractional_consumption() {
        let recipes = diesel_recipes();
        let shaft = Some(PoweredShaft {
            generated_rpm: 128.0,
            stress: 8.0,
            capacity: 8.0,
        });
        let mut engine: MediumEngineData = serde_json::from_value(medium(1)).unwrap();
        for _ in 0..4 {
            assert_eq!(engine.tick_block(&recipes, shaft, diesel), Ok(0));
        }
        engine.disabled = true;
        let saved = serde_json::to_value(engine).unwrap();
        assert_eq!(saved["disabled"], true);
        let mut engine: MediumEngineData = serde_json::from_value(saved.clone()).unwrap();
        for _ in 0..8 {
            assert_eq!(engine.tick_block(&recipes, shaft, diesel), Ok(0));
        }
        assert_eq!(serde_json::to_value(&engine).unwrap(), saved);
        engine.disabled = false;
        for _ in 0..5 {
            assert_eq!(engine.tick_block(&recipes, shaft, diesel), Ok(0));
        }
        assert_eq!(engine.tick_block(&recipes, shaft, diesel), Ok(1));
        let empty = serde_json::to_value(engine).unwrap();
        assert_eq!(empty["Tanks"][0]["TankContent"], json!({}));
        assert_eq!(empty["consumption"], 0.0);
    }
}
