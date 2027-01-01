//! Analyse the actual face-connected structure. No build is matched to a
//! drawing. Removing the clamp blocks defines the independent flight bodies.
use super::*;
use aeronautics_physics::compute_mass_properties;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const CHAMBER_GAIN: usize = 4;
/// Keep a substantial launch reserve so the smallest engine cannot carry an
/// oversized hull at a barely-positive lift ratio. This is also the value used
/// by the ground validator, so the readout and the actual flight agree.
pub(super) const MIN_TWR: f64 = 2.1;
const HEAVY_GAIN: usize = 12;
const OUTLETS: [Pos; 4] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];

fn units(id: &str) -> usize {
    if id == b::HEAVY {
        HEAVY_GAIN
    } else {
        CHAMBER_GAIN
    }
}

pub(super) fn mass_limit(thrust: usize) -> f64 {
    let reserve = if thrust == 1 { 3.0 } else { MIN_TWR };
    thrust as f64 * ENGINE_NEWTONS / (aeronautics_physics::GRAVITY * reserve)
}

#[derive(Clone, Debug)]
pub(super) struct Stage {
    pub cells: Vec<usize>,
    pub offset: Pos,
}

#[derive(Debug)]
pub(super) struct Stack {
    pub base: Stage,
    pub top: Vec<usize>,
    pub cut: i32,
    pub lift_fee: i32,
}

#[derive(Debug)]
pub(super) struct Report {
    pub stack: Option<Stack>,
    pub stages: Vec<Stage>,
    pub main: Vec<usize>,
    pub thrust: usize,
    pub area: usize,
    pub drag_area: f64,
    pub margin_mm: i32,
    pub cost: i32,
}

fn neighbours(pos: Pos) -> impl Iterator<Item = Pos> {
    (0..3).flat_map(move |axis| {
        [-1, 1].map(|sign| {
            let mut p = pos;
            p[axis] += sign;
            p
        })
    })
}

fn component(start: Pos, rest: &mut BTreeSet<Pos>) -> Vec<Pos> {
    let mut pending = vec![start];
    let mut out = Vec::new();
    while let Some(p) = pending.pop() {
        if rest.remove(&p) {
            out.push(p);
            pending.extend(neighbours(p));
        }
    }
    out
}

pub(super) fn advanced(cells: &[BlockCell]) -> bool {
    cells.iter().any(|c| {
        b::structural(&c.id)
            || b::cladding(&c.id)
            || c.local[0].abs() > 1
            || c.local[2].abs() > 1
            || c.local[1] <= -10
            || c.local[1] > 0
    })
}

pub(super) fn power(cells: &[BlockCell]) -> usize {
    let low = cells.iter().map(|b| b.local[1]).min().unwrap_or(0);
    let count = cells
        .iter()
        .filter(|b| b::engine(&b.id) && b.local[1] == low)
        .count();
    if !cells.iter().any(|b| b.id == b::CHAMBER) {
        return count;
    }
    let chambers: HashSet<_> = cells
        .iter()
        .filter(|b| b.id == b::CHAMBER)
        .map(|b| b.local)
        .collect();
    cells
        .iter()
        .filter(|c| b::engine(&c.id) && c.local[1] == low)
        .map(|c| {
            if chambers.contains(&b::at(c.local, [0, 1, 0])) {
                units(&c.id)
            } else {
                1
            }
        })
        .sum()
}

/// The maximum gimbal correction grows with the distance from the nozzles
/// to the centre of mass. Excess thrust cannot compensate for poor balance.
fn balance(cells: &[BlockCell]) -> Result<(usize, i32), Text> {
    let mass = compute_mass_properties(cells);
    let mut centre = [0.; 3];
    let mut n = 0;
    let low = cells.iter().map(|c| c.local[1]).min().unwrap_or(0);
    for jet in cells
        .iter()
        .filter(|b| b::engine(&b.id) && b.local[1] == low)
    {
        let weight = units(&jet.id);
        n += weight;
        for (a, b) in centre.iter_mut().zip(jet.local) {
            *a += (f64::from(b) + 0.5) * weight as f64;
        }
    }
    if n == 0 {
        return Err(message("no_engine"));
    }
    let thrust = n;
    let capacity = mass_limit(thrust);
    if mass.total_mass > capacity {
        return Err(reading(
            "heavy",
            &[mass.total_mass.ceil() as i32, capacity as i32],
        ));
    }
    let [x, y, z] = v_sub(mass.center_of_mass, centre.map(|v| v / n as f64));
    let offset = x.hypot(z);
    let limit = (0.12 * y).clamp(0.3, 1.4);
    if offset > limit {
        return Err(reading(
            "balance",
            &[
                (x * 100.).round() as i32,
                (z * 100.).round() as i32,
                (limit * 100.) as i32,
            ],
        ));
    }
    Ok((thrust, ((limit - offset) * 1000.).round() as i32))
}

fn profile(cells: &[BlockCell]) -> Result<(usize, f64), Text> {
    let bounds = compute_mass_properties(cells);
    let [dx, dy, dz] = v_sub(bounds.bounds_max, bounds.bounds_min);
    // A tall payload need not be round. A wide flat plate is not a fairing.
    let mut sections = BTreeMap::<i32, usize>::new();
    let mut roof = BTreeMap::<_, &BlockCell>::new();
    for c in cells {
        let [x, y, z] = c.local;
        *sections.entry(y).or_default() += 1;
        let top = roof.entry((x, z)).or_insert(c);
        if top.local[1] < y {
            *top = c;
        }
    }
    let peak = sections.values().max().copied().unwrap_or_default();
    let nose = sections.last_key_value().map_or(0, |(_, n)| *n);
    if dy < dx.max(dz) * 1.25 || (peak > 3 && 2 * nose > peak) {
        return Err(message("profile"));
    }
    // Estimate axial Cd·A once per assembly. The highest face of each
    // projected column is exposed. Slopes and stepped shoulders shed more
    // air than a flat shelf. An extra antenna cannot streamline a flat deck.
    let drag_area = roof
        .iter()
        .map(|(&(x, z), c)| {
            if c.id == b::SLOPE {
                0.26
            } else if [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]
                .iter()
                .any(|p| roof.get(p).is_some_and(|n| n.local[1] > c.local[1]))
            {
                0.52
            } else {
                0.96
            }
        })
        .sum();
    Ok((roof.len(), drag_area))
}

#[cfg(test)]
#[test]
fn only_exposed_fairings_reduce_the_pressure_drag_of_the_same_footprint() {
    let mut hull: Vec<_> = (0..8)
        .map(|y| BlockCell::new([0, y, 0], b::PANEL, Facing::North))
        .collect();
    hull.push(BlockCell::new([1, 2, 0], b::PANEL, Facing::North));
    hull.push(BlockCell::new([1, 3, 0], b::PANEL, Facing::North));
    let flat = profile(&hull).unwrap();
    hull[8].id = b::SLOPE.into();
    let buried = profile(&hull).unwrap();
    hull[8].id = b::PANEL.into();
    hull[9].id = b::SLOPE.into();
    let smooth = profile(&hull).unwrap();
    assert_eq!(flat, buried);
    assert_eq!(flat.0, smooth.0);
    assert!(smooth.1 < flat.1);
}

fn subset(cells: &[BlockCell], indices: &[usize]) -> Vec<BlockCell> {
    indices.iter().map(|&i| cells[i].clone()).collect()
}

/// A horizontal seam must stand on its own as a return cradle. Its central
/// cell fixes the docking point. Every upper bell rests on a connector.
fn inline_stage(cells: &[BlockCell], main: &[usize], cut: i32) -> Result<(Stack, i32), Text> {
    let (base, top): (Vec<_>, Vec<_>) = main
        .iter()
        .copied()
        .partition(|&i| cells[i].local[1] <= cut);
    let lower = subset(cells, &base);
    let upper = subset(cells, &top);
    let mut rest: BTreeSet<_> = lower.iter().map(|c| c.local).collect();
    if !rest.contains(&[0, cut, 0])
        || upper
            .iter()
            .any(|c| b::engine(&c.id) && !rest.contains(&b::at(c.local, [0, -1, 0])))
    {
        return Err(message("ring"));
    }
    component([0, cut, 0], &mut rest);
    if !rest.is_empty() || upper.is_empty() || upper.iter().any(|c| c.id == b::JOINT) {
        return Err(message("ring"));
    }
    // A landing after the lower stage has gone is a complete, independent
    // flight. The same tests must pass with the same onboard inventory.
    let top_report = inspect(&upper)?;
    if top_report.main.len() != upper.len() || !top_report.stages.is_empty() {
        return Err(message("ring"));
    }
    balance(&lower)?;
    let offset = lower
        .iter()
        .find(|c| b::engine(&c.id))
        .ok_or_else(|| message("no_engine"))?
        .local;
    let lift_mass =
        compute_mass_properties(cells).total_mass - compute_mass_properties(&upper).total_mass;
    let lift_fee = (lift_mass / 6000.).ceil().max(1.) as i32 * q::CELL_QE;
    Ok((
        Stack {
            base: Stage {
                cells: base,
                offset,
            },
            top,
            cut,
            lift_fee,
        },
        top_report.cost,
    ))
}

pub(super) fn inspect(cells: &[BlockCell]) -> Result<Report, Text> {
    let grid: BTreeMap<_, _> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| (c.local, i))
        .collect();
    if grid.len() != cells.len()
        || grid.get(&[0; 3]).is_none_or(|&i| cells[i].id != COCKPIT)
        || cells.iter().filter(|c| c.id == COCKPIT).count() != 1
    {
        return Err(message("layout"));
    }
    // The eye of the seated pilot is two blocks above the seat base.
    if grid.contains_key(&[0, 1, 0]) || grid.contains_key(&[0, 2, 0]) {
        return Err(message("canopy"));
    }
    let low = cells.iter().map(|c| c.local[1]).min().unwrap_or(0);
    let high = cells.iter().map(|c| c.local[1]).max().unwrap_or(0);
    if high - low + 1 > q::MAX_HEIGHT
        || cells.iter().any(|c| {
            !flight_block(&c.id) || c.local[0].abs() > b::RADIUS || c.local[2].abs() > b::RADIUS
        })
    {
        return Err(message("size"));
    }
    let id = |p: &Pos| grid.get(p).map(|&i| cells[i].id.as_str());
    let cut = cells
        .iter()
        .find(|c| c.id == b::INTERSTAGE)
        .map(|c| c.local[1]);
    if let Some(y) = cut
        && (y < low + 3
            || y > -3
            || cells.iter().any(|c| {
                (c.local[1] == y) != (c.id == b::INTERSTAGE)
                    || (c.local[1] < y
                        && (c.id == CARGO
                            || c.id == b::SEAT
                            || c.id == b::RACK
                            || b::payload(&c.id)))
                    || (c.local[1] > y && c.id == b::JOINT)
            }))
    {
        return Err(message("ring"));
    }
    let lower = |c: &BlockCell| cut.is_none_or(|y| c.local[1] < y);
    let mut frame = BTreeSet::new();
    let mut fuel = BTreeSet::new();
    let mut clamps = Vec::new();
    for (i, c) in cells.iter().enumerate() {
        let p = c.local;
        if b::payload(&c.id) && id(&b::at(p, [0, -1, 0])) != Some(b::RACK) {
            return Err(message("rack"));
        }
        let deck = if lower(c) {
            low
        } else {
            cut.unwrap_or(low) + 1
        };
        if (c.id == b::HEAVY && OUTLETS.iter().any(|&d| id(&b::at(p, d)) != Some(b::BELL)))
            || (c.id == b::BELL
                && (p[1] != deck
                    || OUTLETS
                        .iter()
                        .filter(|&&d| id(&b::at(p, d)) == Some(b::HEAVY))
                        .count()
                        != 1))
        {
            return Err(reading("bells", &p));
        }
        if c.id == b::SEAT
            && (!lower(c) || cut.is_none())
            && (!grid.contains_key(&b::at(p, [0, -1, 0]))
                || [1, 2]
                    .iter()
                    .any(|&dy| grid.contains_key(&b::at(p, [0, dy, 0]))))
        {
            return Err(reading("seat_clearance", &p));
        }
        if b::engine(&c.id) && (p[1] != deck || id(&b::at(p, [0, 1, 0])) != Some(b::CHAMBER)) {
            return Err(reading("chamber", &[p[0], p[1], p[2]]));
        }
        if c.id == b::CHAMBER && !id(&b::at(p, [0, -1, 0])).is_some_and(b::engine) {
            return Err(reading("nozzle", &[p[0], p[1], p[2]]));
        }
        if c.id == b::JOINT {
            clamps.push(i);
        } else {
            frame.insert(p);
        }
        if lower(c) && matches!(c.id.as_str(), b::CHAMBER | b::FRAME | b::JOINT | TANK) {
            fuel.insert(p);
        }
    }
    let main: Vec<_> = component([0; 3], &mut frame)
        .into_iter()
        .map(|p| grid[&p])
        .collect();
    let Some(seed) = main
        .iter()
        .map(|&i| &cells[i])
        .find(|c| c.id == TANK && lower(c))
    else {
        return Err(message("main_tanks"));
    };
    component(seed.local, &mut fuel);
    if let Some(&p) = fuel
        .iter()
        .find(|p| matches!(id(p), Some(b::CHAMBER | TANK)))
    {
        return Err(reading("plumbing", &p));
    }
    let (area, drag_area) = profile(cells)?;
    let (thrust, margin_mm) = balance(cells)?;
    let main_cells = subset(cells, &main);
    balance(&main_cells)?;
    if !clamps.is_empty() {
        // Removing every joint may disconnect a fuel feed or expose a blunt
        // core. Refuse the launch here, while all parts are still on the pad.
        profile(&main_cells)?;
        let mut trunk: BTreeSet<_> = main_cells
            .iter()
            .filter(|c| lower(c) && matches!(c.id.as_str(), b::CHAMBER | b::FRAME | TANK))
            .map(|c| c.local)
            .collect();
        component(seed.local, &mut trunk);
        if let Some(&p) = trunk
            .iter()
            .find(|p| matches!(id(p), Some(b::CHAMBER | TANK)))
        {
            return Err(reading("plumbing", &p));
        }
    }
    let core_cols: HashSet<_> = main_cells
        .iter()
        .map(|c| (c.local[0], c.local[2]))
        .collect();
    let mut stages = Vec::new();
    let mut assigned = BTreeSet::new();
    let mut columns = core_cols.clone();
    while let Some(&start) = frame.first() {
        let group: BTreeSet<_> = component(start, &mut frame).into_iter().collect();
        let mut indices: Vec<_> = group.iter().map(|p| grid[p]).collect();
        // No container, crew or fuel cell can accidentally be jettisoned.
        if stages.len() >= 4
            || indices.iter().any(|&i| {
                matches!(
                    cells[i].id.as_str(),
                    TANK | CARGO
                        | COCKPIT
                        | b::SEAT
                        | b::HATCH
                        | b::COMPUTER
                        | b::RACK
                        | b::INTERSTAGE
                ) || b::payload(&cells[i].id)
                    || !lower(&cells[i])
            })
        {
            return Err(message("clamps"));
        }
        let first = indices.len();
        for &i in &clamps {
            if neighbours(cells[i].local).any(|p| group.contains(&p)) {
                if !assigned.insert(i) {
                    return Err(message("clamps"));
                }
                indices.push(i);
            }
        }
        if indices.len() == first {
            return Err(message("clamps"));
        }
        let side = subset(cells, &indices);
        let footprint: HashSet<_> = side.iter().map(|c| (c.local[0], c.local[2])).collect();
        if !footprint.is_disjoint(&columns) {
            return Err(message("clear_separation"));
        }
        columns.extend(footprint);
        balance(&side)?;
        let jet = side
            .iter()
            .find(|c| b::engine(&c.id))
            .ok_or_else(|| message("no_engine"))?;
        stages.push(Stage {
            cells: indices,
            offset: jet.local,
        });
    }
    if assigned.len() != clamps.len() {
        return Err(message("clamps"));
    }
    let (stack, cost) = if let Some(y) = cut {
        let (stack, fee) = inline_stage(cells, &main, y)?;
        (Some(stack), fee)
    } else {
        let mass = compute_mass_properties(cells).total_mass;
        (None, (mass / 6000.).ceil().max(1.) as i32 * q::CELL_QE)
    };
    Ok(Report {
        stack,
        stages,
        main,
        thrust,
        area,
        drag_area,
        margin_mm,
        cost,
    })
}
