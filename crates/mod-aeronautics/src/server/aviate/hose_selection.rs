//! Pending hose endpoint on the held stack, shared by ground and vessel clicks.
use mod_api::{BlockPos, Compound, Identifier, ItemStack, Tag};

const CUSTOM: &str = "minecraft:custom_data";
const SELECTED: &str = "CreateAirframesHoseSelected";
const POSITION: &str = "CreateAirframesHosePosition";
const PORT: &str = "CreateAirframesHosePort";
const DIMENSION: &str = "TachyonHoseDimension";
const VESSEL: &str = "TachyonHoseVessel";
const FIELDS: [&str; 5] = [SELECTED, POSITION, PORT, DIMENSION, VESSEL];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Selection {
    pub dimension: String,
    pub vessel: Option<u64>,
    pub pos: [i32; 3],
    pub port: u8,
}

impl Selection {
    fn validate(&self) -> Result<(), ()> {
        // HoseConnectorBlockEntity.validPort allows eight engine ports.
        // The endpoint itself determines whether a particular port exists.
        if self.port >= 8
            || self.vessel == Some(0)
            || Identifier::parse_namespaced(&self.dimension).is_none()
        {
            return Err(());
        }
        Ok(())
    }
}

pub(crate) fn read(stack: &ItemStack) -> Result<Option<Selection>, ()> {
    let Some(patch) = stack.components().map(|c| c.as_nbt()) else {
        return Ok(None);
    };
    let Some(custom) = patch.get(&CUSTOM.into()) else {
        return Ok(None);
    };
    let Tag::Compound(data) = custom else {
        return Err(());
    };
    if patch.contains_key(&"!minecraft:custom_data".into()) {
        return Err(());
    }
    match data.get(&SELECTED.into()) {
        None | Some(Tag::Byte(0)) => {
            if [POSITION, PORT, DIMENSION, VESSEL]
                .iter()
                .any(|&key| data.contains_key(&key.into()))
            {
                return Err(());
            }
            return Ok(None);
        }
        Some(Tag::Byte(1)) => {}
        _ => return Err(()),
    }
    let Tag::Long(packed) = data.get(&POSITION.into()).ok_or(())? else {
        return Err(());
    };
    let Tag::Int(port) = data.get(&PORT.into()).ok_or(())? else {
        return Err(());
    };
    let Tag::String(dimension) = data.get(&DIMENSION.into()).ok_or(())? else {
        return Err(());
    };
    // As in dock addresses, the signed NBT long carries all 64 vessel id bits.
    let vessel = match data.get(&VESSEL.into()) {
        None => None,
        Some(Tag::Long(id)) => Some(*id as u64),
        _ => return Err(()),
    };
    let BlockPos { x, y, z } = BlockPos::unpack(*packed);
    let selection = Selection {
        dimension: dimension.to_string_lossy(),
        vessel,
        pos: [x, y, z],
        port: u8::try_from(*port).map_err(|_| ())?,
    };
    selection.validate()?;
    Ok(Some(selection))
}

pub(super) fn write(stack: &mut ItemStack, selection: Option<&Selection>) -> Result<(), ()> {
    let mut patch = stack.components().map(Compound::from).unwrap_or_default();
    let mut data = match patch.remove(&CUSTOM.into()) {
        Some(Tag::Compound(data)) => data,
        Some(_) => return Err(()),
        None if selection.is_none() => return Ok(()),
        None => Compound::new(),
    };
    if patch.contains_key(&"!minecraft:custom_data".into()) {
        return Err(());
    }
    let mut changed = false;
    for key in FIELDS {
        changed |= data.remove(&key.into()).is_some();
    }
    if let Some(selection) = selection {
        selection.validate()?;
        let [x, y, z] = selection.pos;
        let pos = BlockPos::new(x, y, z);
        let packed = pos.pack();
        // Vanilla truncates coordinates outside the signed 26/12/26-bit fields.
        if BlockPos::unpack(packed) != pos {
            return Err(());
        }
        data.insert(SELECTED.into(), Tag::Byte(1));
        data.insert(POSITION.into(), Tag::Long(packed));
        data.insert(PORT.into(), Tag::Int(i32::from(selection.port)));
        data.insert(
            DIMENSION.into(),
            Tag::String(selection.dimension.as_str().into()),
        );
        if let Some(id) = selection.vessel {
            data.insert(VESSEL.into(), Tag::Long(id as i64));
        }
    } else if !changed {
        return Ok(());
    }
    if !data.is_empty() {
        patch.insert(CUSTOM.into(), Tag::Compound(data));
    }
    stack.set_components(patch).map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::__private::parts_installation::item_key;

    fn endpoint() -> Selection {
        Selection {
            dimension: "minecraft:overworld".into(),
            vessel: Some(42),
            pos: [-1, -1, -2],
            port: 7,
        }
    }

    #[test]
    fn packed_endpoint_round_trips_and_ground_replaces_vessel() {
        let mut stack = ItemStack::of(item_key(1));
        assert_eq!(read(&stack), Ok(None));
        let mut selection = endpoint();
        write(&mut stack, Some(&selection)).unwrap();
        let expected = Compound::from([
            ("CreateAirframesHoseSelected".into(), Tag::Byte(1)),
            ("CreateAirframesHosePosition".into(), Tag::Long(-4097)),
            ("CreateAirframesHosePort".into(), Tag::Int(7)),
            (
                "TachyonHoseDimension".into(),
                Tag::String("minecraft:overworld".into()),
            ),
            ("TachyonHoseVessel".into(), Tag::Long(42)),
        ]);
        assert_eq!(
            stack.components().unwrap().as_nbt()[&"minecraft:custom_data".into()],
            Tag::Compound(expected)
        );
        assert_eq!(read(&stack), Ok(Some(selection.clone())));
        selection.vessel = None;
        selection.pos = [33_554_431, -2048, -33_554_432];
        selection.port = 0;
        write(&mut stack, Some(&selection)).unwrap();
        assert_eq!(read(&stack), Ok(Some(selection)));
        write(&mut stack, None).unwrap();
        assert!(stack.components().is_none());
    }

    #[test]
    fn clearing_preserves_stack_and_unrelated_custom_data() {
        let mut stack = ItemStack::new(item_key(1), 3).unwrap();
        let extra = Compound::from([("Owner".into(), Tag::String("pilot".into()))]);
        stack
            .set_components(Compound::from([
                (CUSTOM.into(), Tag::Compound(extra)),
                (
                    "minecraft:custom_name".into(),
                    Tag::String("Reserve".into()),
                ),
                ("!minecraft:lore".into(), Tag::Compound(Compound::new())),
            ]))
            .unwrap();
        let before = stack.clone();
        write(&mut stack, Some(&endpoint())).unwrap();
        write(&mut stack, None).unwrap();
        assert_eq!(stack, before);
        assert_eq!(read(&stack), Ok(None));
    }

    #[test]
    fn invalid_writes_leave_the_previous_endpoint_intact() {
        let mut stack = ItemStack::of(item_key(1));
        write(&mut stack, Some(&endpoint())).unwrap();
        let before = stack.clone();
        for bad in [
            Selection {
                pos: [33_554_432, 0, 0],
                ..endpoint()
            },
            Selection {
                pos: [0, -2049, 0],
                ..endpoint()
            },
            Selection {
                pos: [0, 0, -33_554_433],
                ..endpoint()
            },
            Selection {
                port: 8,
                ..endpoint()
            },
            Selection {
                vessel: Some(0),
                ..endpoint()
            },
            Selection {
                dimension: "bad dimension".into(),
                ..endpoint()
            },
        ] {
            assert_eq!(write(&mut stack, Some(&bad)), Err(()));
            assert_eq!(stack, before);
        }
    }

    #[test]
    fn corrupt_components_never_resolve_to_an_endpoint() {
        let mut stack = ItemStack::of(item_key(1));
        write(&mut stack, Some(&endpoint())).unwrap();
        let original = stack.components().unwrap().as_nbt().clone();
        for (key, value) in [
            (SELECTED, Tag::Byte(2)),
            (POSITION, Tag::Int(1)),
            (PORT, Tag::Int(-1)),
            (PORT, Tag::Int(8)),
            (PORT, Tag::Int(256)),
            (VESSEL, Tag::Long(0)),
            (VESSEL, Tag::Int(42)),
            (DIMENSION, Tag::String("minecraft:".into())),
        ] {
            let mut patch = original.clone();
            let Some(Tag::Compound(data)) = patch.get_mut(&CUSTOM.into()) else {
                unreachable!()
            };
            data.insert(key.into(), value);
            stack.set_components(patch).unwrap();
            assert_eq!(read(&stack), Err(()));
        }
        stack
            .set_components(Compound::from([(CUSTOM.into(), Tag::Int(1))]))
            .unwrap();
        let before = stack.clone();
        assert_eq!(read(&stack), Err(()));
        assert_eq!(write(&mut stack, None), Err(()));
        assert_eq!(stack, before);
    }
}
