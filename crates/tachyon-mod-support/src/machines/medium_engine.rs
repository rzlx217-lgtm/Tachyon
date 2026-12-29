//! Petrochem 1.3.3 MediumEngineBlock mounted on a wall, floor or ceiling.
//! Resolve the orientation from live block state for each world operation.
use super::{MediumEngineData, PoweredShaft, Recipes};
use crate::industry::{Output, Product, valid_id};

/// Loaded Create shaft state. `engine_offset` is the saved enginePos vector
/// (shaft minus engine), not the absolute coordinates of its owner.
#[derive(Clone, Copy)]
pub struct ShaftState<'a> {
    pub block: &'a str,
    pub axis: &'a str,
    pub initial_ticks: i32,
    pub engine_offset: Option<[i32; 3]>,
    pub network: PoweredShaft,
}

pub struct MediumEngineMount<'a> {
    machine: &'a mut MediumEngineData,
    shaft: [i32; 3],
    offset: [i32; 3],
    inlet: [i32; 3],
    inlet_face: &'static str,
    axis: &'static str,
}

impl MediumEngineData {
    /// Read the block entity's own coordinates so a stale mount cannot be
    /// applied to a different machine. Both state properties are required.
    pub fn mount(
        &mut self,
        face: &str,
        facing: &str,
    ) -> Result<MediumEngineMount<'_>, &'static str> {
        if self.engine.id != "petrochem:medium_engine" {
            return Err("expected Petrochem medium engine");
        }
        let coordinate = |key: &str| {
            self.engine
                .extra
                .get(key)
                .and_then(|v| v.as_i64())
                .and_then(|n| i32::try_from(n).ok())
                .ok_or("invalid medium engine position")
        };
        let position = [coordinate("x")?, coordinate("y")?, coordinate("z")?];
        // FaceAttachedHorizontalDirectionalBlock.getConnectedDirection.
        let wall = match facing {
            "north" => (2, -1, "z", "south"),
            "south" => (2, 1, "z", "north"),
            "west" => (0, -1, "x", "east"),
            "east" => (0, 1, "x", "west"),
            _ => return Err("invalid medium engine facing"),
        };
        let (index, sign, axis, inlet_face) = match face {
            "wall" => wall,
            "floor" => (1, 1, "y", "down"),
            "ceiling" => (1, -1, "y", "up"),
            _ => return Err("invalid medium engine mount"),
        };
        let mut shaft = position;
        let mut inlet = position;
        let mut offset = [0; 3];
        offset[index] = sign * 2;
        shaft[index] = position[index]
            .checked_add(offset[index])
            .ok_or("invalid shaft position")?;
        inlet[index] = position[index]
            .checked_sub(sign)
            .ok_or("invalid inlet position")?;
        Ok(MediumEngineMount {
            machine: self,
            shaft,
            offset,
            inlet,
            inlet_face,
            axis,
        })
    }
}

impl MediumEngineMount<'_> {
    /// Adjacent pipe position and the side of the engine it must query.
    pub fn inlet(&self) -> ([i32; 3], &'static str) {
        (self.inlet, self.inlet_face)
    }

    /// The normal SmartFluidTankBehaviour has no fuel filter. Fuel recipes
    /// determine whether the tank's contents run the engine, not admission.
    pub fn fill_from(
        &mut self,
        pipe: [i32; 3],
        source: &mut Output,
        limit: u32,
    ) -> Result<u32, &'static str> {
        if pipe != self.inlet || limit == 0 {
            return Ok(0);
        }
        let Some(fluid) = source.contents.as_mut() else {
            return Ok(0);
        };
        if !valid_id(&fluid.id) || !(1..=source.capacity).contains(&fluid.amount) {
            return Err("invalid pipe fluid");
        }
        let tank = &mut self.machine.engine.tanks[0];
        let stored = match tank.checked(MediumEngineData::CAPACITY)? {
            Some(other) if other.id != fluid.id => return Ok(0),
            Some(same) => same.amount,
            None => 0,
        };
        let moved = limit
            .min(fluid.amount)
            .min(MediumEngineData::CAPACITY - stored);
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

    /// Look up only the loaded block at SteamEngineBlock.getShaftPos. The
    /// host handles converting an ordinary shaft on placement and generates
    /// rotation. `None` means the shaft is absent or the chunk is unloaded.
    pub fn tick_world<'s>(
        &mut self,
        recipes: &Recipes,
        powered: bool,
        lookup: impl FnOnce([i32; 3]) -> Option<ShaftState<'s>>,
        fluid_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<u32, &'static str> {
        let network = lookup(self.shaft)
            .filter(|shaft| {
                shaft.block == "create:powered_shaft"
                    && matches!(shaft.axis, "x" | "y" | "z")
                    && shaft.axis != self.axis
                    && shaft.initial_ticks == 0
                    && shaft
                        .engine_offset
                        .is_none_or(|offset| offset == self.offset)
            })
            .map(|shaft| shaft.network);
        self.machine.disabled = powered;
        self.machine.tick_block(recipes, network, fluid_tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn machine() -> MediumEngineData {
        serde_json::from_value(json!({
            "id":"petrochem:medium_engine", "x":-5, "y":20, "z":11,
            "Tanks":[{"TankContent":{},"Level":{"Value":0.7}}]
        }))
        .unwrap()
    }

    fn pipe(id: &str, amount: u32) -> Output {
        Output {
            capacity: 8000,
            contents: Some(Product {
                id: id.into(),
                amount,
            }),
        }
    }

    #[test]
    fn only_the_back_pipe_fills_the_tank_and_never_mixes_or_overdraws() {
        let mut engine = machine();
        let mut source = pipe("test:diesel", 4010);
        let mut mount = engine.mount("wall", "east").unwrap();
        assert_eq!(mount.inlet(), ([-6, 20, 11], "west"));
        assert_eq!(mount.fill_from([-4, 20, 11], &mut source, 4010), Ok(0));
        assert_eq!(mount.fill_from([-6, 20, 11], &mut source, 75), Ok(75));
        let mut other = pipe("test:gasoline", 100);
        assert_eq!(mount.fill_from([-6, 20, 11], &mut other, 100), Ok(0));
        assert_eq!(other, pipe("test:gasoline", 100));
        assert_eq!(mount.fill_from([-6, 20, 11], &mut source, 4010), Ok(3925));
        assert_eq!(source, pipe("test:diesel", 10));
        let saved = serde_json::to_value(engine).unwrap();
        assert_eq!(saved["Tanks"][0]["TankContent"]["Fluid"]["amount"], 4000);
        assert_eq!(saved["Tanks"][0]["Level"]["Value"], 0.7);
    }

    #[test]
    fn only_a_ready_transverse_shaft_at_the_mount_can_burn_piped_diesel() {
        let files = [(
            "recipe/petrochem:diesel_engine_fuel/diesel".into(),
            vec![
                br#"{
            "type":"petrochem:diesel_engine_fuel", "processing_time":5,
            "ingredients":[{"type":"neoforge:tag","tag":"c:diesel","amount":1}], "results":[]
        }"#
                .to_vec(),
            ],
        )];
        let (recipes, errors) = Recipes::from_resolved_files(&files, |_| true);
        assert!(errors.is_empty());
        let diesel = |tag: &str, id: &str| tag == "c:diesel" && id == "test:diesel";
        for (face, inlet, side, target, offset, parallel) in [
            ("floor", [-5, 19, 11], "down", [-5, 22, 11], [0, 2, 0], "y"),
            ("ceiling", [-5, 21, 11], "up", [-5, 18, 11], [0, -2, 0], "y"),
            ("wall", [-5, 20, 12], "south", [-5, 20, 9], [0, 0, -2], "z"),
        ] {
            let mut engine = machine();
            let mut mount = engine.mount(face, "north").unwrap();
            let mut source = pipe("test:diesel", 3);
            assert_eq!(mount.inlet(), (inlet, side));
            assert_eq!(mount.fill_from(inlet, &mut source, 20), Ok(3));
            assert!(source.contents.is_none());
            let shaft = ShaftState {
                block: "create:powered_shaft",
                axis: "x",
                initial_ticks: 0,
                engine_offset: Some(offset),
                network: PoweredShaft {
                    generated_rpm: -64.0,
                    stress: 8.0,
                    capacity: 8.0,
                },
            };
            for _ in 0..5 {
                assert_eq!(
                    mount.tick_world(&recipes, false, |p| (p == target).then_some(shaft), diesel),
                    Ok(0)
                );
            }
            for state in [
                None,
                Some(ShaftState {
                    block: "create:shaft",
                    ..shaft
                }),
                Some(ShaftState {
                    axis: parallel,
                    ..shaft
                }),
                Some(ShaftState {
                    initial_ticks: 1,
                    ..shaft
                }),
                Some(ShaftState {
                    engine_offset: Some([2, 0, 0]),
                    ..shaft
                }),
            ] {
                assert_eq!(mount.tick_world(&recipes, false, |_| state, diesel), Ok(0));
            }
            assert_eq!(
                mount.tick_world(&recipes, true, |_| Some(shaft), diesel),
                Ok(0)
            );
            assert_eq!(
                mount.tick_world(&recipes, false, |p| (p == target).then_some(shaft), diesel),
                Ok(1)
            );
            let saved = serde_json::to_value(engine).unwrap();
            assert_eq!(saved["Tanks"][0]["TankContent"]["Fluid"]["amount"], 2);
            assert_eq!(saved["disabled"], false);
        }
    }
}
