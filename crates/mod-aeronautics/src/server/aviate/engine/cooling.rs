//! Aviate 0.1.0-beta EngineCooling, one server tick per call. The cargo
//! compound carries even the Java instance's transient counters so moving
//! between a vessel and the world doesn't reset a partially accrued debt.
use super::{Compound, Tag, number};

const OIL: &str = "EngineOil";
const COOLANT: &str = "EngineCoolant";

#[derive(Clone, Copy, Default)]
pub(super) struct Inputs {
    /// Sampled ambient temperature in degrees Celsius.
    pub ambient: f32,
    /// Magnitude of point velocity at the engine, in blocks per second.
    pub speed: f64,
    /// Total connected radiators, before the six-radiator cooling cap.
    pub radiators: u8,
    /// canRun() && !isOverStressed() && getSpeed() != 0 before cooling.
    pub running: bool,
    /// Actual signed shaft speed, including startup.
    pub rpm: f32,
    /// Analog signal / 15, even when stopped (cranking thaws the jacket).
    pub throttle: f32,
    /// Fractional fuelBurnPerTick() in mB, before whole-unit draining.
    pub fuel_burn: f32,
}

pub(super) fn float(data: &Compound, key: &str, fallback: f32) -> f32 {
    match data.get(&key.into()) {
        Some(Tag::Float(bits)) if f32::from_bits(*bits).is_finite() => f32::from_bits(*bits),
        Some(Tag::Int(n)) => *n as f32,
        _ => fallback,
    }
}

fn count(data: &Compound, key: &str) -> i32 {
    number(data, key).unwrap_or_default().max(0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fluid {
    Oil,
    Water,
    Antifreeze,
    Profreeze,
}

fn tank(data: &Compound, key: &str) -> Option<(Fluid, i32)> {
    let Tag::Compound(tank) = data.get(&key.into())? else {
        return None;
    };
    let Tag::String(id) = tank.get(&"id".into())? else {
        return None;
    };
    let Tag::Int(amount) = *tank.get(&"amount".into())? else {
        return None;
    };
    if tank.len() != 2 || amount > if key == COOLANT { 500 } else { 1000 } {
        return None;
    }
    let fluid = match (key, id.to_string_lossy().as_str()) {
        (OIL, "create_aviate:castor_oil" | "create_aviate:flowing_castor_oil") => Fluid::Oil,
        (COOLANT, "minecraft:water" | "minecraft:flowing_water") => Fluid::Water,
        (COOLANT, "create_aviate:antifreeze" | "create_aviate:flowing_antifreeze") => {
            Fluid::Antifreeze
        }
        (COOLANT, "create_aviate:profreeze" | "create_aviate:flowing_profreeze") => {
            Fluid::Profreeze
        }
        // The service port validates datapack tags at fill time. Preserve the
        // fluid's actual ID so a different liquid cannot be mixed into it.
        (OIL, _) if data.get(&"TachyonTaggedOil".into()) == tank.get(&"id".into()) => Fluid::Oil,
        (COOLANT, _) if data.get(&"TachyonTaggedCoolant".into()) == tank.get(&"id".into()) => {
            Fluid::Water
        }
        _ => return None,
    };
    (amount > 0).then_some((fluid, amount))
}

/// None is the legacy unlimited sump. An explicit empty tank stays empty.
fn oil(data: &Compound) -> Option<i32> {
    data.contains_key(&OIL.into())
        .then(|| tank(data, OIL).map_or(0, |(_, n)| n))
}

pub(super) fn allows_running(data: &Compound) -> bool {
    oil(data) != Some(0)
        && count(data, "EngineSeized") == 0
        && (count(data, "EngineManifold") == 0 || count(data, "EngineFrozen") == 0)
}

/// Multiply stress capacity by this fraction before ticking cooling.
pub(super) fn power_left(data: &Compound) -> f32 {
    let heat = float(data, "EngineHeat", 20.);
    let power = (1. - (heat - 120.) / 50.).clamp(0.25, 1.);
    (power * 4.).round() / 4.
}

fn drain(data: &mut Compound, key: &str, amount: i32, debt: &mut f32) -> i32 {
    let used = (*debt as i32).min(amount);
    if used <= 0 {
        return amount;
    }
    let remaining = amount - used;
    if let Some(Tag::Compound(tank)) = data.get_mut(&key.into()) {
        if remaining == 0 {
            tank.clear();
        } else {
            tank.insert("amount".into(), Tag::Int(remaining));
        }
        *debt -= used as f32;
    }
    remaining
}

fn exhaust(pipe: f32) -> f32 {
    const CURVE: [(f32, f32); 5] = [
        (0., 20.),
        (0.12, 300.),
        (0.5, 600.),
        (1., 950.),
        (1.4, 1250.),
    ];
    if pipe <= 0. {
        return 20.;
    }
    for [(lo, a), (hi, b)] in CURVE.array_windows() {
        if pipe <= *hi {
            return a + (b - a) * ((pipe - lo) / (hi - lo));
        }
    }
    1250. + (pipe - 1.4) * 300. / (1.4 - 1.)
}

fn next_pipe(pipe: f32, input: Inputs) -> f32 {
    // Java uses doubles for the target and decay, rounding the delta to float.
    let target = if input.running {
        let load = input.throttle.clamp(1. / 15., 1.);
        0.12 + (1.4 - 0.12) * f64::from(load).powf(1.5)
    } else {
        0.
    };
    let delta = target - f64::from(pipe);
    // 1 - exp(-1 / (20 * seconds)), 45 s heating and 50 s cooling.
    let rate = if delta > 0. {
        0.0011104940557207232
    } else {
        0.000999500166624978
    };
    pipe + (delta * rate) as f32
}

fn advance_counter(n: i32, active: bool, loss: i32) -> i32 {
    if active {
        n.saturating_add(1)
    } else {
        (n - loss).max(0)
    }
}

/// Advance even when stopped. Returns whether the compound changed, including
/// fractional debts. Recheck allows_running before committing fuel consumption.
pub(super) fn tick(id: &str, data: &mut Compound, input: Inputs) -> bool {
    let rotary = id == "create_aviate:rotary_engine";
    let liquid = count(data, "EngineManifold") != 0;
    let radiators = if liquid { input.radiators } else { 0 };
    let oil = oil(data);
    let dry = oil == Some(0);
    let coolant = tank(data, COOLANT).filter(|_| liquid);
    let empty = liquid && coolant.is_none();
    let pro = matches!(coolant, Some((Fluid::Profreeze, _)));
    let anti = matches!(coolant, Some((Fluid::Antifreeze, _)));

    let rpm = (input.rpm.abs() / 256.).min(1.);
    let air = 0.35
        + 0.35 * if input.running { rpm } else { 0. }
        + 0.3 * (input.speed / 30.).clamp(0., 1.) as f32;
    let mut heat = if input.running {
        0.5 * input.throttle.max(0.15)
    } else {
        0.
    };
    if input.running && dry {
        heat += 0.6;
    }
    let shed = if empty {
        heat *= 1.5;
        0.0008
    } else if liquid {
        (0.0015 + 0.0025 * f32::from(radiators.min(6))) * air * if pro { 1.25 } else { 1. }
    } else {
        0.006 * air
    };
    let sink = if pro {
        input.ambient - 45.
    } else {
        input.ambient
    };
    let pipe = next_pipe(float(data, "EnginePipes", 0.), input);
    let jacket = input.ambient + (exhaust(pipe) - input.ambient).max(0.) * 0.1;
    let mut temp = float(data, "EngineHeat", input.ambient);
    temp += heat - shed * (temp - sink) + 0.0015 * (jacket - temp);
    temp = temp.clamp(-40., 400.);

    let mut oil_debt = float(data, "TachyonOilDebt", 0.);
    let mut remaining = oil;
    if input.running
        && let Some(amount) = oil
    {
        oil_debt += input.fuel_burn * if rotary { 0.03 } else { 0.002 };
        remaining = Some(drain(data, OIL, amount, &mut oil_debt));
    }

    let mut frozen = liquid && count(data, "EngineFrozen") != 0;
    let mut thawing = count(data, "TachyonThawing");
    if matches!(coolant, Some((Fluid::Water, _))) && temp < -5. {
        frozen = true;
    }
    let mut slush = advance_counter(count(data, "TachyonSlush"), pro && temp < -5., 2);
    if slush > 100 && !frozen {
        frozen = true;
        slush = 0;
    }
    let thaw_above = if pro { -1. } else { 2. };
    if frozen && (empty || anti || temp > thaw_above) {
        frozen = false;
    }
    if frozen {
        thawing = advance_counter(thawing, input.throttle > 0.05, 1);
        if thawing >= 600 {
            frozen = false;
            temp = temp.max(3.);
        }
    }
    if !frozen {
        thawing = 0;
    }
    let mut changed = oil != remaining;
    let mut coolant_debt = float(data, "TachyonCoolantDebt", 0.);
    if temp > 110.
        && let Some((_, amount)) = coolant
    {
        coolant_debt += 0.1;
        changed |= drain(data, COOLANT, amount, &mut coolant_debt) != amount;
    }

    let mut hot = advance_counter(
        count(data, "TachyonPushedHot"),
        input.running && temp > 150. && input.throttle >= 0.5,
        2,
    );
    let mut run_dry = if input.running && dry {
        count(data, "TachyonRunDry").saturating_add(1)
    } else {
        0
    };
    let mut seized = count(data, "EngineSeized") != 0;
    if !seized && (hot > 100 || run_dry > 200) {
        seized = true;
        hot = 0;
        run_dry = 0;
    } else if temp < 40. {
        seized = false;
    }

    // Dry heat uses the pre-drain sample, pressure uses the remaining oil.
    let pressure = if input.running && !dry {
        let viscosity = (1. - (temp - 100.) / 150.).clamp(0.2, 1.);
        let capacity = if rotary { 1000. } else { 250. };
        let supply = remaining.map_or(1., |n| (n as f32 / (capacity * 0.1)).min(1.));
        (20. + 55. * rpm) * viscosity * supply
    } else {
        0.
    };

    for (key, value) in [
        ("TachyonAmbient", Tag::Float(input.ambient.to_bits())),
        ("EngineHeat", Tag::Float(temp.to_bits())),
        ("EnginePipes", Tag::Float(pipe.to_bits())),
        ("EngineOilPressure", Tag::Float(pressure.to_bits())),
        ("EngineRadiators", Tag::Int(i32::from(radiators))),
        ("EngineSeized", Tag::Byte(i8::from(seized))),
        ("EngineFrozen", Tag::Byte(i8::from(frozen))),
        ("TachyonOilDebt", Tag::Float(oil_debt.to_bits())),
        ("TachyonCoolantDebt", Tag::Float(coolant_debt.to_bits())),
        ("TachyonPushedHot", Tag::Int(hot)),
        ("TachyonRunDry", Tag::Int(run_dry)),
        ("TachyonSlush", Tag::Int(slush)),
        ("TachyonThawing", Tag::Int(thawing)),
    ] {
        if key != "TachyonAmbient"
            && key.starts_with("Tachyon")
            && matches!(value, Tag::Int(0) | Tag::Float(0))
        {
            changed |= data.remove(&key.into()).is_some();
            continue;
        }
        let key = key.into();
        if data.get(&key) != Some(&value) {
            data.insert(key, value);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    const INLINE: &str = "create_aviate:inline_engine";
    const ROTARY: &str = "create_aviate:rotary_engine";
    const FULL: Inputs = Inputs {
        ambient: 20.,
        speed: 0.,
        radiators: 0,
        running: true,
        rpm: -256.,
        throttle: 1.,
        fuel_burn: 10.,
    };

    fn fluid(id: &str, amount: i32) -> Tag {
        Tag::Compound(Compound::from([
            ("id".into(), Tag::String(id.into())),
            ("amount".into(), Tag::Int(amount)),
        ]))
    }

    fn jacket(id: &str) -> Compound {
        Compound::from([
            ("EngineManifold".into(), Tag::Byte(1)),
            (COOLANT.into(), fluid(id, 1)),
        ])
    }

    fn heat(data: &mut Compound, temp: f32) {
        data.insert("EngineHeat".into(), Tag::Float(temp.to_bits()));
    }

    fn near(data: &Compound, key: &str, expected: f32) {
        let actual = float(data, key, f32::NAN);
        assert!(
            (actual - expected).abs() < 0.00002,
            "{key} = {actual}, expected {expected}"
        );
    }

    #[test]
    fn legacy_sump_stays_implicit_but_last_explicit_drop_stops_engine() {
        let mut data = Compound::new();
        for _ in 0..5 {
            tick(ROTARY, &mut data, FULL);
        }
        assert!(allows_running(&data));
        assert!(!data.contains_key(&OIL.into()));
        near(&data, "EngineOilPressure", 75.);
        data.insert(OIL.into(), fluid("create_aviate:castor_oil", 1));
        for _ in 0..3 {
            tick(ROTARY, &mut data, FULL);
        }
        near(&data, "EngineOilPressure", 0.75);
        tick(ROTARY, &mut data, FULL);
        assert_eq!(data.get(&OIL.into()), Some(&Tag::Compound(Compound::new())));
        assert!(!allows_running(&data));
        near(&data, "EngineOilPressure", 0.);
        near(&data, "TachyonOilDebt", 0.2);
    }

    #[test]
    fn ordinary_sump_charges_fractional_burn_and_pressure_uses_remaining_amount() {
        let mut data = Compound::from([(OIL.into(), fluid("create_aviate:castor_oil", 11))]);
        let input = Inputs {
            fuel_burn: 12.5,
            rpm: 128.,
            ..FULL
        };
        for _ in 0..41 {
            tick(INLINE, &mut data, input);
        }
        assert_eq!(oil(&data), Some(10));
        near(&data, "TachyonOilDebt", 0.025);
        near(&data, "EngineOilPressure", 19.);
        heat(&mut data, 250.);
        tick(INLINE, &mut data, input);
        near(&data, "EngineOilPressure", 3.8);
    }

    #[test]
    fn heat_transfer_includes_exhaust_motion_and_six_radiator_cap() {
        let input = Inputs {
            speed: 15.,
            rpm: 128.,
            radiators: 8,
            ..FULL
        };
        for (mut data, expected) in [
            (Compound::new(), 100.05654),
            (
                Compound::from([("EngineManifold".into(), Tag::Byte(1))]),
                100.56654,
            ),
            (jacket("minecraft:water"), 99.48954),
            (jacket("create_aviate:profreeze"), 98.64031),
        ] {
            heat(&mut data, 100.);
            tick(INLINE, &mut data, input);
            near(&data, "EngineHeat", expected);
            near(&data, "EnginePipes", 0.00155469);
        }
    }

    #[test]
    fn stopped_hot_engine_boils_off_coolant_and_loses_pressure() {
        let mut data = jacket("minecraft:water");
        heat(&mut data, 140.);
        data.insert("EnginePipes".into(), Tag::Float(1f32.to_bits()));
        let stopped = Inputs {
            running: false,
            ..FULL
        };
        for _ in 0..9 {
            tick(INLINE, &mut data, stopped);
        }
        assert_eq!(
            data.get(&COOLANT.into()),
            Some(&fluid("minecraft:water", 1))
        );
        tick(INLINE, &mut data, stopped);
        assert_eq!(
            data.get(&COOLANT.into()),
            Some(&Tag::Compound(Compound::new()))
        );
        near(&data, "EnginePipes", 0.99004984);
        near(&data, "EngineOilPressure", 0.);
    }

    #[test]
    fn load_seizes_after_100_hot_ticks_and_releases_below_40() {
        let mut data = Compound::new();
        let input = Inputs {
            ambient: 160.,
            throttle: 0.5,
            ..FULL
        };
        for _ in 0..100 {
            tick(INLINE, &mut data, input);
        }
        assert!(allows_running(&data));
        tick(INLINE, &mut data, input);
        assert!(!allows_running(&data));
        let stopped = Inputs {
            running: false,
            ambient: 40.,
            ..FULL
        };
        heat(&mut data, 40.);
        tick(INLINE, &mut data, stopped);
        assert!(!allows_running(&data));
        heat(&mut data, 39.);
        tick(INLINE, &mut data, stopped);
        assert!(allows_running(&data));
    }

    #[test]
    fn forced_dry_running_needs_201_consecutive_ticks() {
        let mut data = Compound::from([(OIL.into(), Tag::Compound(Compound::new()))]);
        let input = Inputs {
            throttle: 0.25,
            ..FULL
        };
        tick(INLINE, &mut data, input);
        tick(
            INLINE,
            &mut data,
            Inputs {
                running: false,
                ..input
            },
        );
        for _ in 0..200 {
            tick(INLINE, &mut data, input);
        }
        assert_eq!(count(&data, "EngineSeized"), 0);
        tick(INLINE, &mut data, input);
        assert_eq!(count(&data, "EngineSeized"), 1);
    }

    #[test]
    fn water_freezes_immediately_and_thaws_after_600_cranking_ticks() {
        let mut data = jacket("minecraft:water");
        let cold = Inputs {
            ambient: -10.,
            running: false,
            throttle: 1. / 15.,
            ..FULL
        };
        tick(INLINE, &mut data, cold);
        assert!(!allows_running(&data));
        for _ in 1..599 {
            tick(INLINE, &mut data, cold);
        }
        assert!(!allows_running(&data));
        tick(INLINE, &mut data, cold);
        assert!(allows_running(&data));
        near(&data, "EngineHeat", 3.);
    }

    #[test]
    fn profreeze_builds_slush_but_antifreeze_releases_frozen_engine() {
        let mut data = jacket("create_aviate:flowing_profreeze");
        let cold = Inputs {
            ambient: -10.,
            ..Inputs::default()
        };
        for _ in 0..100 {
            tick(INLINE, &mut data, cold);
        }
        assert!(allows_running(&data));
        tick(INLINE, &mut data, cold);
        assert!(!allows_running(&data));
        data.insert(COOLANT.into(), fluid("create_aviate:antifreeze", 1));
        tick(INLINE, &mut data, cold);
        assert!(allows_running(&data));
    }

    #[test]
    fn settled_engine_only_reports_changes_when_state_moves() {
        let mut data = Compound::new();
        let stopped = Inputs {
            ambient: 20.,
            ..Inputs::default()
        };
        assert!(tick(INLINE, &mut data, stopped));
        let settled = data.clone();
        assert!(!tick(INLINE, &mut data, stopped));
        assert_eq!(data, settled);
        assert!(tick(
            INLINE,
            &mut data,
            Inputs {
                ambient: 10.,
                ..stopped
            }
        ));
        near(&data, "EngineHeat", 19.9655);
    }

    #[test]
    fn backing_off_for_one_tick_removes_two_ticks_of_overheat() {
        let mut data = Compound::new();
        let hot = Inputs {
            ambient: 160.,
            ..FULL
        };
        for _ in 0..100 {
            tick(INLINE, &mut data, hot);
        }
        tick(
            INLINE,
            &mut data,
            Inputs {
                throttle: 0.49,
                ..hot
            },
        );
        for _ in 0..2 {
            tick(INLINE, &mut data, hot);
        }
        assert!(allows_running(&data));
        tick(INLINE, &mut data, hot);
        assert!(!allows_running(&data));
    }

    #[test]
    fn derating_rounds_to_nearest_quarter_and_keeps_a_quarter_at_extreme_heat() {
        let mut data = Compound::new();
        for (temp, factor) in [(126.25, 1.), (127., 0.75), (140., 0.5), (400., 0.25)] {
            heat(&mut data, temp);
            assert_eq!(power_left(&data), factor);
        }
    }
}
