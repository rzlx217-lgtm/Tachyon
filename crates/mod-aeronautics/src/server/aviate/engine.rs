//! One 1,000 mB tank per piston engine. Both world and vessel paths project
//! the same block entity, so moving the engine cannot refill or restart it.
use super::*;
use create_kinetics::{Dir, Kind, Node, generators};
mod cooling;
mod exhaust;
mod mouths;
pub(in crate::server) use exhaust::Burst;
mod radiators;
pub(in crate::server) use radiators::CoolingGrid;

const BUCKET: &str = "create_aviate:octanated_lava_bucket";
const FILTER: &str = "create_aviate:oil_filter";
const RATCHET: &str = "create_aviate:ratchet_wrench";
const PISTON: &str = "create_aviate:engine_piston";
const DIESEL_PISTON: &str = "createdieselgenerators:engine_piston";
const PISTON_SOURCE: &str = "EnginePistonItem";
const PISTON_HISTORY: &str = "TachyonPistonHistory";
// First fitted part wins when using the ratchet. The filter comes last.
const ACCESSORIES: [(&str, &str); 3] = [
    ("create_aviate:redstone_starter", "EngineStarter"),
    ("create_aviate:engine_muffler", "EngineMuffler"),
    ("create_aviate:cooling_manifold", "EngineManifold"),
];
const FUEL: &str = "create_aviate:octanated_lava";
const CAPACITY: i32 = 1000;

fn refund_key(
    item: &str,
    key: impl Fn(&str) -> Option<mod_api::ItemKey>,
) -> Option<mod_api::ItemKey> {
    match (key(item), item) {
        (None, DIESEL_PISTON) => key(PISTON),
        (key, _) => key,
    }
}

// Unwind the same steps as the Survival ratchet on the event's owned snapshot.
// Invalid cylinder metadata must not prevent recovery of unrelated parts.
fn installed_drops(id: &str, mut data: Compound) -> Vec<(&'static str, u32)> {
    let mut parts = Vec::new();
    while number(&data, "EnginePistons").unwrap_or(0) > 0 && !needs_filter(id) {
        let Some(part) = detach(id, &mut data, false) else {
            break;
        };
        parts.push(part);
    }
    data.remove(&"EnginePistons".into());
    while let Some(part) = detach(id, &mut data, false) {
        parts.push(part);
    }
    parts
}

fn append_parts(
    drops: &mut Vec<mod_api::ItemDrop>,
    position: [f64; 3],
    parts: Vec<(&str, u32)>,
    key: impl Fn(&str) -> Option<mod_api::ItemKey>,
) {
    // Two piston families may resolve to the same item in a smaller pack.
    let mut totals = Vec::new();
    for (item, count) in parts {
        let Some(item) = refund_key(item, &key) else {
            continue;
        };
        if let Some((_, total)) = totals.iter_mut().find(|(k, _)| *k == item) {
            *total += count;
        } else {
            totals.push((item, count));
        }
    }
    for (item, count) in totals {
        let remaining = drops
            .iter()
            .filter(|d| d.stack.item() == item)
            .fold(count, |left, d| left.saturating_sub(d.stack.count()));
        if remaining == 0 {
            continue;
        }
        let Some(stack) = ItemStack::new(item, remaining) else {
            continue;
        };
        let drop = match drops.first() {
            Some(template) => {
                let mut drop = template.clone();
                drop.stack = stack;
                drop
            }
            None => mod_api::ItemDrop::new(stack, position, [0.; 3], 10),
        };
        drops.push(drop);
    }
}

pub(super) fn block_drops(
    level: &dyn mod_api::LevelHost,
    event: &mut mod_api::BlockDropsEvent<'_>,
) {
    let Some(entity) = event.block_entity else {
        return;
    };
    let Some(id) = level
        .state_block(event.state)
        .filter(|id| aircraft::cylinders(id).is_some())
    else {
        return;
    };
    let Some(data) = level.block_entity_data(entity) else {
        return;
    };
    let position = [event.pos.x, event.pos.y, event.pos.z].map(|v| f64::from(v) + 0.5);
    append_parts(
        event.drops,
        position,
        installed_drops(id, data),
        mod_api::__private::item_key,
    );
}

fn amount(data: &Compound) -> Result<i32, Text> {
    let Some(tank) = data.get(&"EngineFuel".into()) else {
        return Ok(0);
    };
    let Tag::Compound(tank) = tank else {
        return Err(error("cargo"));
    };
    if tank.is_empty() {
        return Ok(0);
    }
    let Some(Tag::String(id)) = tank.get(&"id".into()) else {
        return Err(error("cargo"));
    };
    if id.to_string_lossy() != FUEL || tank.len() != 2 {
        return Err(error("cargo"));
    }
    number(tank, "amount")
        .filter(|n| (0..=CAPACITY).contains(n))
        .ok_or_else(|| error("cargo"))
}
fn store(data: &mut Compound, n: i32) {
    if n == 0 {
        data.remove(&"EngineFuel".into());
        return;
    }
    data.insert(
        "EngineFuel".into(),
        Tag::Compound(Compound::from([
            ("id".into(), Tag::String(FUEL.into())),
            ("amount".into(), Tag::Int(n)),
        ])),
    );
}
fn cylinders(id: &str, data: &Compound) -> Result<u8, Text> {
    let variants = aircraft::cylinders(id).ok_or_else(|| error("cargo"))?;
    match number(data, "EngineCylinders") {
        None | Some(0) => Ok(variants[0]),
        Some(n) => u8::try_from(n)
            .ok()
            .filter(|c| variants.contains(c))
            .ok_or_else(|| error("cargo")),
    }
}
fn manual(id: &str) -> bool {
    matches!(
        id,
        "create_aviate:radial_engine" | "create_aviate:rotary_engine"
    )
}
fn needs_filter(id: &str) -> bool {
    matches!(
        id,
        "create_aviate:inline_engine"
            | "create_aviate:a_bank_engine"
            | "create_aviate:v_bank_engine"
            | "create_aviate:boxer_engine"
    )
}

fn missing_filter(id: &str, data: &Compound) -> bool {
    // Aviate reads engines predating the filter tag as factory equipped.
    needs_filter(id) && number(data, "EngineOilFilter") == Some(0)
}

fn set_filter(data: &mut Compound, installed: bool) {
    data.insert("EngineOilFilter".into(), Tag::Byte(i8::from(installed)));
    data.insert("EngineOilFilterGiven".into(), Tag::Byte(0));
    reset_start(data);
}

fn reset_start(data: &mut Compound) {
    // A refit before the next tick must not revive the last shaft request.
    data.remove(&"TachyonRPM".into());
    data.remove(&"TachyonStart".into());
}

fn duration(id: &str) -> i32 {
    match id {
        "create_aviate:a_bank_engine" => 114,
        "create_aviate:boxer_engine" => 81,
        _ => 77,
    }
}
fn output(data: &Compound) -> i32 {
    let rpm = number(data, "TachyonRPM").unwrap_or(0).clamp(0, 256);
    if number(data, "ScrollValue") == Some(1) {
        -rpm
    } else {
        rpm
    }
}

pub(super) fn project(id: &str, m: &mut Machine, data: &Compound) -> Result<(), Text> {
    m.target = Some(i32::from(cylinders(id, data)?));
    m.engine_power = Some(cooling::power_left(data));
    m.generated = if amount(data)? > 0 && !missing_filter(id, data) && cooling::allows_running(data)
    {
        output(data) as f32
    } else {
        0.
    };
    Ok(())
}

/// Linear interpolation of the starter's keyframes in normalized time.
fn start_speed(rpm: i32, elapsed: i32, total: i32) -> i32 {
    if elapsed >= total {
        return rpm;
    }
    let t = elapsed as f64 / total as f64 * 3.81;
    let mut last = (0., 0.);
    for (at, fraction) in [
        (0.45, 0.025),
        (1.15, 0.07),
        (2.1, 0.18),
        (3.05, 0.43),
        (3.81, 0.78),
    ] {
        if t <= at {
            let f = last.1 + (fraction - last.1) * (t - last.0) / (at - last.0);
            return (f * f64::from(rpm)).round() as i32;
        }
        last = (at, fraction);
    }
    rpm
}

fn advance(id: &str, data: &mut Compound, signal: u8, overloaded: bool) -> Result<bool, Text> {
    let mut fuel = amount(data)?;
    let n = i32::from(cylinders(id, data)?);
    let signal = signal.min(15);
    let hand = manual(id) && number(data, "EngineStarter").unwrap_or(0) == 0;
    let ready = !hand || number(data, "EngineCaught").unwrap_or(0) != 0;
    let total = duration(id);
    let mut elapsed = number(data, "TachyonStart").unwrap_or(0).clamp(0, total);
    let mut remainder = number(data, "TachyonBurn20").unwrap_or(0).clamp(0, 19);
    let mut changed = false;
    if signal == 0
        || fuel == 0
        || !ready
        || missing_filter(id, data)
        || !cooling::allows_running(data)
    {
        elapsed = 0;
    } else if !overloaded {
        elapsed = (elapsed + 1).min(total);
        // 0.75 mB per cylinder times the redstone fraction (level / 15).
        remainder += n * i32::from(signal);
        let used = (remainder / 20).min(fuel);
        remainder %= 20;
        if used > 0 {
            fuel -= used;
            store(data, fuel);
            changed = true;
        }
        if fuel == 0 {
            remainder = 0;
            elapsed = 0;
        }
    }
    // Overstress stalls the shaft, not the throttle. Recompute the request at
    // the frozen starter phase so a lower load can clear the next solve.
    let rpm = start_speed(aircraft::engine_rpm(signal), elapsed, total);
    if (fuel == 0 || signal == 0) && data.remove(&"EngineCaught".into()).is_some() {
        changed = true;
    }
    for (key, value) in [
        ("TachyonStart", elapsed),
        ("TachyonRPM", rpm),
        ("TachyonBurn20", remainder),
        ("AnalogSignal", i32::from(signal)),
    ] {
        if number(data, key).unwrap_or_default() != value {
            data.insert(key.into(), Tag::Int(value));
            changed = true;
        }
    }
    Ok(changed)
}

fn simulate(
    id: &str,
    data: &mut Compound,
    signal: u8,
    overloaded: bool,
    mut input: cooling::Inputs,
) -> Result<bool, Text> {
    let fuel = amount(data)?;
    let n = cylinders(id, data)?;
    let signal = signal.min(15);
    input.rpm = output(data) as f32;
    input.throttle = f32::from(signal) / 15.;
    input.fuel_burn = f32::from(n) * f32::from(signal) / 20.;
    input.running = !overloaded
        && input.rpm != 0.
        && signal > 0
        && fuel > 0
        && !missing_filter(id, data)
        && cooling::allows_running(data)
        && (!manual(id)
            || number(data, "EngineStarter").unwrap_or(0) != 0
            || number(data, "EngineCaught").unwrap_or(0) != 0);
    let changed = cooling::tick(id, data, input);
    Ok(advance(id, data, signal, overloaded)? || changed)
}

fn run(
    id: &str,
    data: &mut Compound,
    signal: u8,
    overloaded: bool,
    input: cooling::Inputs,
    seed: i64,
) -> Result<(bool, Burst), Text> {
    let before = number(data, "TachyonStart").unwrap_or_default();
    let changed = simulate(id, data, signal, overloaded, input)?;
    let running = !overloaded && output(data) != 0;
    let caught = before == duration(id) - 1 && number(data, "TachyonStart") == Some(duration(id));
    let (updated, mut burst) = exhaust::step(data, running, caught, seed);
    if let Some(engine) = aircraft::ENGINES.into_iter().find(|&engine| engine == id) {
        burst.fit(engine, cylinders(id, data)?);
    }
    Ok((changed || updated, burst))
}

pub(in crate::server) fn tick_vessel(
    host: &dyn ServerHost,
    level: Option<LevelRef>,
    grid: &mut Option<CoolingGrid>,
    hoses: &HashMap<Pos, (hose::Kind, CargoBlock)>,
    body: &RigidContraption,
    cell: &BlockCell,
    cargo: &mut CargoBlock,
) -> Result<(bool, Burst), Text> {
    let signal = body.onboard.signals.get(&cell.local).copied().unwrap_or(0);
    let solution = &body.onboard.solution;
    let overloaded = solution
        .network_of
        .get(&cell.local)
        .and_then(|i| solution.networks.get(*i))
        .is_some_and(|n| n.overstressed);
    let mut data = cargo.data()?.unwrap_or_default();
    let input = radiators::vessel(host, level, grid, hoses, body, cell, &data);
    let (changed, burst) = run(
        &cell.id,
        &mut data,
        signal,
        overloaded,
        input,
        exhaust::seed(host, level, cell.local),
    )?;
    if !changed {
        return Ok((false, burst));
    }
    cargo.replace_data(&data)?;
    Ok((true, burst))
}

pub(in crate::server) fn tick_world(
    host: &mut dyn ServerHost,
    pos: Pos,
    data: &mut Compound,
) -> Option<bool> {
    let dim = host.dimension();
    let level = host.level(dim)?;
    let state = host.block_state_string(level.block_state(host, pos)?)?;
    let (id, facing, _, _) = parse_state_props(&state);
    let mut cell = BlockCell::new(pos, &id, facing);
    let mut m = Machine::default();
    super::project(&mut cell, &mut m, data).ok()?;
    let face = Dir::from_name(cell.facing.as_str())?;
    let mut changed = false;
    let node = if id == MOTOR {
        let signal = level.best_neighbor_signal(host, pos)?.clamp(0, 15) as usize;
        let rpm = i32::from(m.motor_curve?[signal]);
        Node {
            generated: generators::motor_speed(rpm, face),
            capacity: 256.,
            ..Node::passive(Kind::Motor(face))
        }
    } else if aircraft::hub_limit(&id).is_some() {
        Node {
            impact: m.rotor?.stress,
            ..Node::passive(Kind::shafts(&[face.opposite()]))
        }
    } else {
        let signal = level.best_neighbor_signal(host, pos)?.clamp(0, 15) as u8;
        let overloaded = mod_create::kinetic_overstressed(dim, pos);
        let input = radiators::ground(host, level, pos, face, data);
        let (updated, burst) = run(
            &id,
            data,
            signal,
            overloaded,
            input,
            exhaust::seed(host, Some(level), pos),
        )
        .ok()?;
        changed = updated;
        burst.emit(
            host,
            level,
            pos.map(|x| f64::from(x) + 0.5),
            cell.facing.unit(),
            |v| v,
        );
        aircraft::engine_node(
            face,
            output(data),
            cylinders(&id, data).ok()?,
            cooling::power_left(data),
        )
    };
    mod_create::report_kinetic_node(dim, pos, node);
    Some(changed)
}

pub(super) fn handles(id: &str, held: &str) -> bool {
    matches!(held, BUCKET | RATCHET | "create:wrench" | "")
        || (held == FILTER && needs_filter(id))
        || (matches!(held, PISTON | DIESEL_PISTON) && !needs_filter(id))
        || ACCESSORIES.iter().any(|&(item, _)| item == held)
}

// Aviate's EngineModelTable groups variants by rows, not by total cylinder
// count. A piston step changes every row by two, never the row count.
fn piston_step(
    id: &str,
    data: &mut Compound,
    available: Option<u32>,
    source: Option<&str>,
) -> Option<u32> {
    let current = cylinders(id, data).ok()?;
    let (blocks, variants): (i32, &[u8]) = match current {
        3 | 5 | 7 | 9 => (1, &[3, 5, 7, 9]),
        10 | 14 | 18 => (1, &[10, 14, 18]),
        15 | 21 | 27 => (2, &[15, 21, 27]),
        20 | 28 | 36 => (2, &[20, 28, 36]),
        _ => return None,
    };
    if needs_filter(id) || number(data, "EngineBlocks").unwrap_or(blocks) != blocks {
        return None;
    }
    let installed = number(data, "EnginePistons").unwrap_or(0);
    let index = variants.iter().position(|&n| n == current)?;
    let next = if available.is_some() {
        *variants.get(index + 1)?
    } else {
        variants[index.checked_sub(1)?]
    };
    if installed < 0 || installed > i32::from(current) || !aircraft::cylinders(id)?.contains(&next)
    {
        return None;
    }
    let paid = (i32::from(next) - i32::from(current)).max(-installed);
    if paid == 0 || available.is_some_and(|stock| stock < paid.unsigned_abs()) {
        return None;
    }
    data.insert("EngineCylinders".into(), Tag::Int(next.into()));
    data.insert("EnginePistons".into(), Tag::Int(installed + paid));
    // At most three upgrades fit. Keep earlier families as bits (1 = Aviate),
    // newest first. Older saves only know the top family.
    if let Some(source) = source {
        if installed > 0 {
            let current_aviate = matches!(data.get(&PISTON_SOURCE.into()),
                Some(Tag::String(id)) if id.to_string_lossy() == PISTON);
            let history = number(data, PISTON_HISTORY).unwrap_or(0) & 3;
            let bits = ((history << 1) & 3) | i32::from(current_aviate);
            data.insert(PISTON_HISTORY.into(), Tag::Int(bits));
        }
        data.insert(PISTON_SOURCE.into(), Tag::String(source.into()));
    } else if installed + paid == 0 {
        data.remove(&PISTON_SOURCE.into());
        data.remove(&PISTON_HISTORY.into());
    }
    Some(paid.unsigned_abs())
}

fn detach(id: &str, data: &mut Compound, creative: bool) -> Option<(&'static str, u32)> {
    if !needs_filter(id) && number(data, "EnginePistons").unwrap_or(0) > 0 {
        let item = data
            .get(&PISTON_SOURCE.into())
            .and_then(|tag| match tag {
                Tag::String(value) => Some(value.to_string_lossy()),
                _ => None,
            })
            .unwrap_or_else(|| DIESEL_PISTON.to_owned());
        return piston_step(id, data, None, None).map(|count| {
            let history = number(data, PISTON_HISTORY).unwrap_or(0) & 3;
            if history == 0 {
                data.remove(&PISTON_SOURCE.into());
                data.remove(&PISTON_HISTORY.into());
            } else {
                let previous = if history & 1 == 1 {
                    PISTON
                } else {
                    DIESEL_PISTON
                };
                data.insert(PISTON_SOURCE.into(), Tag::String(previous.into()));
                data.insert(PISTON_HISTORY.into(), Tag::Int(history >> 1));
            }
            (
                if item == DIESEL_PISTON {
                    DIESEL_PISTON
                } else {
                    PISTON
                },
                count,
            )
        });
    }
    for (item, key) in ACCESSORIES {
        if matches!(data.get(&key.into()), Some(Tag::Byte(1) | Tag::Int(1))) {
            data.insert(key.into(), Tag::Byte(0));
            if key == "EngineManifold" {
                data.remove(&"EngineFrozen".into());
                data.remove(&"EngineRadiators".into());
                data.remove(&"TachyonThawing".into());
                data.remove(&"TachyonSlush".into());
            }
            if key == "EngineStarter"
                && manual(id)
                && number(data, "EngineCaught").unwrap_or(0) == 0
            {
                reset_start(data);
            }
            return Some((item, 1));
        }
    }
    if !needs_filter(id) || missing_filter(id, data) {
        return None;
    }
    // Legacy engines lack a paid part and the pack has no filter recipe.
    if !creative
        && (!matches!(
            data.get(&"EngineOilFilter".into()),
            Some(Tag::Byte(1) | Tag::Int(1))
        ) || !matches!(
            data.get(&"EngineOilFilterGiven".into()),
            None | Some(Tag::Int(0) | Tag::Byte(0))
        ))
    {
        return None;
    }
    set_filter(data, false);
    Some((FILTER, 1))
}

pub(super) fn interact(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    data: &mut Compound,
    id: &str,
    held: &str,
    slot: u32,
    stack: Option<ItemStack>,
) -> Result<bool, Text> {
    let fuel = amount(data)?;
    let creative = player
        .has_infinite_materials(host)
        .ok_or_else(|| error("write"))?;
    let mut cost = 1;
    match held {
        BUCKET if fuel == 0 => store(data, CAPACITY),
        FILTER if missing_filter(id, data) => set_filter(data, true),
        PISTON | DIESEL_PISTON => {
            let stock = if creative {
                u32::MAX
            } else {
                stack.as_ref().ok_or_else(|| error("write"))?.count()
            };
            let Some(count) = piston_step(id, data, Some(stock), Some(held)) else {
                return Ok(false);
            };
            cost = count;
        }
        RATCHET => {
            let Some((item, count)) = detach(id, data, creative) else {
                return Ok(false);
            };
            if !creative {
                let item = refund_key(item, |name| {
                    host.item_key(&mod_api::Identifier::parse(name).ok()?)
                })
                .ok_or_else(|| error("cargo"))?;
                let stack = ItemStack::new(item, count).ok_or_else(|| error("cargo"))?;
                player.give_stack(host, stack).map_err(|_| error("write"))?;
            }
            return Ok(true);
        }
        "" if manual(id) && fuel > 0 => {
            data.insert("EngineCaught".into(), Tag::Byte(1));
            return Ok(true);
        }
        "create:wrench" => {
            let reverse = number(data, "ScrollValue") != Some(1);
            data.insert("ScrollValue".into(), Tag::Int(i32::from(reverse)));
            return Ok(true);
        }
        _ => {
            let Some((_, key)) = ACCESSORIES.into_iter().find(|&(item, _)| item == held) else {
                return Ok(false);
            };
            if number(data, key).unwrap_or(0) != 0 {
                return Ok(false);
            }
            data.insert(key.into(), Tag::Byte(1));
            if key == "EngineManifold" {
                data.remove(&"EngineRadiators".into());
            }
        }
    }
    if creative {
        return Ok(true);
    }
    let stack = stack.ok_or_else(|| error("write"))?;
    player
        .set_inventory_slot(host, slot, stack.shrink(cost))
        .map_err(|_| error("write"))?;
    if held == BUCKET {
        let bucket = mod_api::Identifier::parse("minecraft:bucket").map_err(|_| error("cargo"))?;
        let empty = ItemStack::of(host.item_key(&bucket).ok_or_else(|| error("cargo"))?);
        player.give_stack(host, empty).map_err(|_| error("write"))?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    const INLINE: &str = "create_aviate:inline_engine";

    #[test]
    fn muffler_changes_only_exhaust_on_the_tick_the_starter_catches() {
        let mut bare = Compound::from([
            ("TachyonStart".into(), Tag::Int(76)),
            ("TachyonRPM".into(), Tag::Int(190)),
        ]);
        store(&mut bare, 500);
        let mut muffled = bare.clone();
        muffled.insert("EngineMuffler".into(), Tag::Byte(1));
        let air = cooling::Inputs {
            ambient: 20.,
            ..Default::default()
        };
        let (_, loud) = run(INLINE, &mut bare, 15, false, air, 42).unwrap();
        let (_, quiet) = run(INLINE, &mut muffled, 15, false, air, 42).unwrap();
        assert!(loud.active());
        assert!(!quiet.active());
        assert_eq!(output(&bare), 256);
        assert_eq!(output(&bare), output(&muffled));
        assert_eq!(amount(&bare), amount(&muffled));
        assert_eq!(bare[&"EngineHeat".into()], muffled[&"EngineHeat".into()]);
    }

    #[test]
    fn last_drop_stops_a_hot_engine_before_it_can_burn_more_fuel() {
        let mut data = Compound::from([
            (
                "EngineOil".into(),
                Tag::Compound(Compound::from([
                    ("id".into(), Tag::String("create_aviate:castor_oil".into())),
                    ("amount".into(), Tag::Int(1)),
                ])),
            ),
            ("TachyonOilDebt".into(), Tag::Float(0.999_f32.to_bits())),
            ("EngineHeat".into(), Tag::Float(145_f32.to_bits())),
            ("TachyonRPM".into(), Tag::Int(256)),
            ("TachyonStart".into(), Tag::Int(77)),
        ]);
        store(&mut data, 100);
        let mut m = Machine::default();
        project(INLINE, &mut m, &data).unwrap();
        assert_eq!(m.generated, 256.);
        assert_eq!(m.engine_power, Some(0.5));
        let air = cooling::Inputs {
            ambient: 20.,
            ..Default::default()
        };
        assert!(simulate(INLINE, &mut data, 15, false, air).unwrap());
        assert_eq!(output(&data), 0);
        assert_eq!(amount(&data).unwrap(), 100);
        assert_eq!(data[&"EngineOil".into()], Tag::Compound(Compound::new()));
        simulate(INLINE, &mut data, 15, false, air).unwrap();
        project(INLINE, &mut m, &data).unwrap();
        assert_eq!(m.generated, 0.);
        assert_eq!(amount(&data).unwrap(), 100);
    }

    #[test]
    fn frozen_jacket_blocks_fuel_until_the_manifold_is_removed() {
        let mut data = Compound::from([
            ("EngineManifold".into(), Tag::Byte(1)),
            (
                "EngineCoolant".into(),
                Tag::Compound(Compound::from([
                    ("id".into(), Tag::String("minecraft:water".into())),
                    ("amount".into(), Tag::Int(500)),
                ])),
            ),
        ]);
        store(&mut data, 100);
        let air = cooling::Inputs {
            ambient: -12.,
            radiators: 2,
            ..Default::default()
        };
        simulate(INLINE, &mut data, 15, false, air).unwrap();
        assert_eq!(number(&data, "EngineFrozen"), Some(1));
        assert_eq!(amount(&data).unwrap(), 100);
        assert_eq!(
            detach(INLINE, &mut data, false),
            Some(("create_aviate:cooling_manifold", 1))
        );
        assert!(cooling::allows_running(&data));
        assert!(data.contains_key(&"EngineCoolant".into()));
        simulate(INLINE, &mut data, 15, false, air).unwrap();
        assert_eq!(number(&data, "EngineRadiators"), Some(0));
        assert_eq!(amount(&data).unwrap(), 97);
    }

    #[test]
    fn piston_steps_stay_in_the_same_row_and_block_configuration() {
        for (family, blocks, start, end, cost) in [
            ("rotary", 1, 7, 9, 2),
            ("radial", 1, 14, 18, 4),
            ("rotary", 2, 21, 27, 6),
            ("large_radial", 2, 28, 36, 8),
        ] {
            let id = format!("create_aviate:{family}_engine");
            let mut data = Compound::from([
                ("EngineBlocks".into(), Tag::Int(blocks)),
                ("EngineCylinders".into(), Tag::Int(start)),
            ]);
            assert_eq!(
                piston_step(&id, &mut data, Some(cost), Some(PISTON)),
                Some(cost)
            );
            assert_eq!(number(&data, "EngineCylinders"), Some(end));
            let full = data.clone();
            assert_eq!(piston_step(&id, &mut data, Some(64), Some(PISTON)), None);
            assert_eq!(data, full);
            data.insert("EnginePistons".into(), Tag::Int(1));
            assert_eq!(piston_step(&id, &mut data, None, None), Some(1));
            assert_eq!(number(&data, "EngineCylinders"), Some(start));
            assert_eq!(piston_step(&id, &mut data, None, None), None);
        }
        let mut data = Compound::from([("EngineCylinders".into(), Tag::Int(28))]);
        assert_eq!(
            piston_step(
                "create_aviate:radial_engine",
                &mut data,
                Some(8),
                Some(PISTON)
            ),
            None
        );
        data.insert("EngineBlocks".into(), Tag::Int(1));
        assert_eq!(
            piston_step(
                "create_aviate:large_radial_engine",
                &mut data,
                Some(8),
                Some(PISTON),
            ),
            None
        );
    }

    #[test]
    fn installed_parts_are_restored_in_refit_order() {
        let data = Compound::from([
            ("EngineStarter".into(), Tag::Byte(1)),
            ("EngineMuffler".into(), Tag::Byte(1)),
            ("EngineManifold".into(), Tag::Byte(1)),
            ("EngineOilFilter".into(), Tag::Byte(1)),
        ]);
        assert_eq!(
            installed_drops(INLINE, data),
            vec![
                ("create_aviate:redstone_starter", 1),
                ("create_aviate:engine_muffler", 1),
                ("create_aviate:cooling_manifold", 1),
                ("create_aviate:oil_filter", 1),
            ]
        );
    }

    #[test]
    fn installed_parts_ignore_unfitted_and_malformed_values() {
        let data = Compound::from([
            ("EngineStarter".into(), Tag::Float(1.5f32.to_bits())),
            ("EngineMuffler".into(), Tag::Byte(0)),
            ("EngineManifold".into(), Tag::String("yes".into())),
            ("EngineOilFilter".into(), Tag::Byte(1)),
        ]);
        assert_eq!(
            installed_drops(INLINE, data),
            vec![("create_aviate:oil_filter", 1)]
        );
    }

    #[test]
    fn breaking_an_engine_never_refunds_a_factory_or_inapplicable_filter() {
        let mut data = Compound::from([
            ("EngineOilFilter".into(), Tag::Byte(1)),
            ("EngineOilFilterGiven".into(), Tag::Byte(1)),
        ]);
        assert!(installed_drops(INLINE, data.clone()).is_empty());
        data.insert("EngineOilFilterGiven".into(), Tag::Byte(0));
        assert!(installed_drops("create_aviate:radial_engine", data).is_empty());
    }

    #[test]
    fn mixed_break_refunds_preserve_existing_loot_and_merge_missing_diesel() {
        use mod_api::__private::parts_installation::item_key;
        let id = "create_aviate:radial_engine";
        let mut data = Compound::new();
        for item in [PISTON, DIESEL_PISTON, PISTON] {
            assert_eq!(piston_step(id, &mut data, Some(2), Some(item)), Some(2));
        }
        let parts = installed_drops(id, data);
        assert_eq!(parts, [(PISTON, 2), (DIESEL_PISTON, 2), (PISTON, 2)]);
        let original = mod_api::ItemDrop::new(ItemStack::of(item_key(5)), [2.; 3], [0.2; 3], 15)
            .with_target(Some(7));
        let mut drops = vec![original.clone()];
        let resolve = |id: &str| (id == PISTON).then(|| item_key(6));
        for _ in 0..2 {
            append_parts(&mut drops, [0.; 3], parts.clone(), resolve);
        }
        let mut expected = original.clone();
        expected.stack = ItemStack::new(item_key(6), 6).unwrap();
        assert_eq!(drops, [original, expected]);
    }

    #[test]
    fn only_spoked_engines_run_without_an_oil_filter() {
        for id in aircraft::ENGINES {
            let spoked = matches!(
                id,
                "create_aviate:radial_engine"
                    | "create_aviate:rotary_engine"
                    | "create_aviate:large_radial_engine"
            );
            let mut data = Compound::from([
                ("EngineStarter".into(), Tag::Byte(1)),
                ("EngineOilFilter".into(), Tag::Byte(0)),
                ("TachyonStart".into(), Tag::Int(114)),
                ("TachyonRPM".into(), Tag::Int(256)),
                ("TachyonBurn20".into(), Tag::Int(7)),
            ]);
            store(&mut data, 1000);
            let mut machine = Machine::default();
            project(id, &mut machine, &data).unwrap();
            assert_eq!(machine.generated, if spoked { 256. } else { 0. }, "{id}");
            advance(id, &mut data, 15, false).unwrap();
            assert_eq!(output(&data), if spoked { 256 } else { 0 }, "{id}");
            assert_eq!(amount(&data).unwrap() < 1000, spoked, "{id}");
            if !spoked {
                assert_eq!(number(&data, "TachyonStart"), Some(0));
                assert_eq!(number(&data, "TachyonBurn20"), Some(7));
            }
        }
    }

    #[test]
    fn every_variant_obeys_the_starter_curve_and_stops_on_loss_of_signal() {
        let mut count = 0;
        for id in aircraft::ENGINES {
            for &n in aircraft::cylinders(id).unwrap() {
                count += 1;
                let mut data = Compound::from([
                    ("EngineCylinders".into(), Tag::Int(n.into())),
                    ("EngineStarter".into(), Tag::Byte(1)),
                ]);
                store(&mut data, CAPACITY);
                let mut old = 0;
                for _ in 0..duration(id) {
                    advance(id, &mut data, 4, false).unwrap();
                    assert!(output(&data) >= old);
                    old = output(&data);
                }
                assert_eq!(output(&data), 64);
                let fuel = amount(&data).unwrap();
                assert_eq!(fuel, 1000 - i32::from(n) * 4 * duration(id) / 20);
                advance(id, &mut data, 0, false).unwrap();
                assert_eq!(output(&data), 0);
                assert_eq!(amount(&data).unwrap(), fuel);
            }
        }
        assert_eq!(count, 45);
    }

    #[test]
    fn preserves_requested_speed_without_fuel_loss_during_overload() {
        let mut data = Compound::new();
        store(&mut data, CAPACITY);
        for _ in 0..duration(INLINE) {
            advance(INLINE, &mut data, 15, false).unwrap();
        }
        let fuel = amount(&data).unwrap();
        assert_eq!(output(&data), 256);
        advance(INLINE, &mut data, 15, true).unwrap();
        assert_eq!(output(&data), 256);
        assert_eq!(amount(&data).unwrap(), fuel);
        advance(INLINE, &mut data, 15, false).unwrap();
        assert_eq!(output(&data), 256);
        assert!(amount(&data).unwrap() < fuel);
    }

    #[test]
    fn stalled_starter_tracks_throttle_without_advancing_or_burning() {
        let mut data = Compound::new();
        store(&mut data, CAPACITY);
        for _ in 0..50 {
            advance(INLINE, &mut data, 15, false).unwrap();
        }
        let before = data.clone();
        advance(INLINE, &mut data, 4, true).unwrap();
        assert_eq!(output(&data), 18);
        assert!(!advance(INLINE, &mut data, 4, true).unwrap());
        advance(INLINE, &mut data, 15, true).unwrap();
        assert_eq!(data, before);
    }

    #[test]
    fn an_overloaded_aviate_engine_keeps_its_source_load_until_the_rotor_unloads() {
        let mut data = Compound::from([
            ("ScrollValue".into(), Tag::Int(1)),
            ("EngineStarter".into(), Tag::Byte(1)),
        ]);
        store(&mut data, CAPACITY);
        for _ in 0..duration(INLINE) {
            advance(INLINE, &mut data, 15, false).unwrap();
        }
        let fuel = amount(&data).unwrap();
        let hub = [1, 0, 0];
        let mut blocks = [
            BlockCell::new([0; 3], INLINE, Facing::East),
            BlockCell::new(hub, HUB, Facing::East),
            BlockCell::new([0, 1, 0], "minecraft:redstone_block", Facing::Up),
        ];

        for blades in [&[4, 4, 4][..], &[4, 4, 4], &[4]] {
            let mut motor = Machine::default();
            super::super::project(&mut blocks[0], &mut motor, &data).unwrap();
            blocks[0].machine = Some(Box::new(motor));
            blocks[1].machine = Some(Box::new(Machine {
                rotor: Some(Rotor::from_blades(blades, 45)),
                ..Default::default()
            }));

            let network = aeronautics_physics::evaluate_onboard(&blocks, 64., 0.);
            let index = network.solution.network_of[&[0; 3]];
            let overloaded = network.solution.networks[index].overstressed;
            assert_eq!(overloaded, blades.len() == 3);
            assert_eq!(network.drives[&hub], if overloaded { 0. } else { -256. });
            advance(INLINE, &mut data, network.signals[&[0; 3]], overloaded).unwrap();
            assert_eq!(output(&data), -256);
            assert_eq!(
                amount(&data).unwrap(),
                if overloaded { fuel } else { fuel - 3 }
            );
        }
    }

    #[test]
    fn hand_started_radial_waits_for_a_flick_and_ignores_ordinary_lava() {
        let id = "create_aviate:radial_engine";
        let mut data = Compound::new();
        store(&mut data, 1000);
        advance(id, &mut data, 15, false).unwrap();
        assert_eq!(amount(&data).unwrap(), 1000);
        data.insert("EngineCaught".into(), Tag::Byte(1));
        for _ in 0..duration(id) {
            advance(id, &mut data, 15, false).unwrap();
        }
        assert_eq!(output(&data), 256);
        data.insert("ScrollValue".into(), Tag::Int(1));
        assert_eq!(output(&data), -256);
        let Tag::Compound(tank) = data.get_mut(&"EngineFuel".into()).unwrap() else {
            panic!()
        };
        tank.insert("id".into(), Tag::String("minecraft:lava".into()));
        let old = data.clone();
        assert!(advance(id, &mut data, 15, false).is_err());
        assert_eq!(data, old);
    }
}
