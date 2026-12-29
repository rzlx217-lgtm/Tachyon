//! Petrochem 1.3.3 SmallEngineBlock server-side ports and generator output.
use super::{Mode, Output, Recipes, SmallEngineData};

pub struct SmallEngineMount<'a> {
    engine: &'a mut SmallEngineData,
    inlet: [i32; 3],
    shafts: [[i32; 3]; 2],
    sign: f32,
}

/// Feed this into the kinetic network before metering the actual shaft RPM.
#[derive(Debug, PartialEq)]
pub struct SmallEngineDrive {
    /// Adjacent blocks at the negative and positive ends of the shaft axis.
    pub shafts: [[i32; 3]; 2],
    pub generated_rpm: f32,
    pub capacity_per_rpm: f32,
}

impl SmallEngineData {
    pub fn mount(&mut self, facing: &str) -> Result<SmallEngineMount<'_>, &'static str> {
        if self.0.id != "petrochem:small_engine" {
            return Err("expected Petrochem small engine");
        }
        let (axis, sign) = match facing {
            "north" => (2, -1.0),
            "south" => (2, 1.0),
            "west" => (0, -1.0),
            "east" => (0, 1.0),
            _ => return Err("invalid small engine facing"),
        };
        let position = self.0.position()?;
        let mut shafts = [position; 2];
        shafts[0][axis] = position[axis]
            .checked_sub(1)
            .ok_or("invalid shaft position")?;
        shafts[1][axis] = position[axis]
            .checked_add(1)
            .ok_or("invalid shaft position")?;
        let mut inlet = position;
        inlet[1] = inlet[1].checked_sub(1).ok_or("invalid inlet position")?;
        Ok(SmallEngineMount {
            engine: self,
            inlet,
            shafts,
            sign,
        })
    }
}

impl SmallEngineMount<'_> {
    pub fn inlet(&self) -> ([i32; 3], &'static str) {
        (self.inlet, "down")
    }

    pub fn fill_from(
        &mut self,
        pipe: [i32; 3],
        source: &mut Output,
        limit: u32,
    ) -> Result<u32, &'static str> {
        if pipe != self.inlet || limit == 0 {
            return Ok(0);
        }
        self.engine.0.fill(source, limit, SmallEngineData::CAPACITY)
    }

    /// Pass getBestNeighborSignal when it changes. Otherwise keep the saved
    /// modulator. The host supplies Create's configured base stress capacity.
    pub fn drive(
        &mut self,
        recipes: &Recipes,
        signal: Option<u8>,
        base_capacity: f32,
        fluid_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<SmallEngineDrive, &'static str> {
        if !base_capacity.is_finite() || base_capacity < 0.0 {
            return Err("invalid base capacity");
        }
        let engine = &mut self.engine.0;
        let target = match engine.extra.get("ScrollValue") {
            None => 64,
            Some(v) => v
                .as_i64()
                .filter(|v| (-256..=256).contains(v))
                .ok_or("invalid small engine speed")?,
        };
        let modulator = match signal {
            Some(s) if s <= 15 => f32::from(15 - s) / 15.0,
            Some(_) => return Err("invalid redstone signal"),
            None => match engine.extra.get("modulator") {
                Some(value) => value
                    .as_f64()
                    .filter(|m| (0.0..=1.0).contains(m))
                    .ok_or("invalid engine modulator")? as f32,
                None => 1.0,
            },
        };
        let fueled = engine.tanks[0]
            .checked(SmallEngineData::CAPACITY)?
            .is_some_and(|fluid| {
                recipes
                    .selected_machine(Mode::GasolineFuel, &fluid.id, fluid_tag)
                    .is_some_and(|recipe| recipe.input_amount() <= fluid.amount)
            });
        let generated_rpm = if fueled {
            target as f32 * modulator * self.sign
        } else {
            0.0
        };
        let capacity_per_rpm = if generated_rpm == 0.0 {
            0.0
        } else {
            base_capacity * 256.0 / generated_rpm.abs()
        };
        if !capacity_per_rpm.is_finite() {
            return Err("invalid generated capacity");
        }
        if signal.is_some() {
            engine.extra.insert("modulator".into(), modulator.into());
        }
        Ok(SmallEngineDrive {
            shafts: self.shafts,
            generated_rpm,
            capacity_per_rpm,
        })
    }
}
