//! 6-DOF rigid-body vessel state, step integration, terrain collision, and snapped disassembly.

use std::collections::HashSet;

use crate::aero::PilotInput;
use crate::buoyancy::{self, BalloonPocket};
use crate::mass::{self, BlockCell, MassProperties};
use crate::math::{
    IDENTITY_QUAT, Pos, Quat, Vec3, quat_rotate, quat_rotate_inv, quat_to_yaw_pitch_roll, v_add,
    v_sub,
};
use crate::wheels::WheelVisualState;

/// Live HUD/instrument readout returned after each physics step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepTelemetry {
    pub altitude: f64,
    pub speed_mps: f64,
    pub vertical_speed: f64,
    pub lift_ratio: f64,
    pub throttle: f32,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub roll_deg: f64,
    pub grounded: bool,
}

/// A live assembled Create Aeronautics / Simulated / Offroad contraption.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RigidContraption {
    pub id: u64,
    /// World position of local `[0, 0, 0]` corner origin.
    pub position: Vec3,
    pub velocity: Vec3,
    pub orientation: Quat,
    pub angular_velocity: Vec3,
    pub throttle: f32,
    pub burner_heat: u8,
    pub engine_rpm: f32,
    pub blocks: Vec<BlockCell>,
    pub mass: MassProperties,
    pub balloons: Vec<BalloonPocket>,
    #[serde(skip)]
    pub(crate) envelope_skin: Vec<Pos>,
    /// Short-lived leaks do not respawn when a vessel is loaded again.
    #[serde(skip)]
    pub gusts: Vec<crate::gust::Gust>,
    pub grounded: bool,
    /// Indices of outer/partial-shape blocks used for terrain & vessel contact tests.
    #[serde(skip)]
    pub surface_indices: Vec<usize>,
    /// Merged convex box colliders `(offset_from_com, half_extents)` cached across ticks.
    #[serde(skip)]
    pub cached_colliders: Vec<(Vec3, Vec3)>,
    /// Blade boxes pivot independently from the rest of the hull.
    #[serde(skip)]
    pub(crate) rotor_colliders: Vec<RotorColliders>,
    /// Fingerprint of positions, shapes and cutting-face membership inputs.
    #[serde(skip)]
    pub(crate) cached_collider_hash: u64,
    /// Integrated propeller blade phase in radians `[0, TAU)`.
    #[serde(skip)]
    pub propeller_angle: f32,
    /// Last authoritative solve, also used to tick cargo after the physics step.
    #[serde(skip)]
    pub onboard: crate::onboard::OnboardNetworkState,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rotor_angles: Vec<(Pos, f32)>,
    /// Signed blade speeds, separate from instantaneous shaft speeds. Sorted by socket.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blade_rpms: Vec<(Pos, f32)>,
    /// Runtime mirror of the server's saved borehead drives, sorted by socket.
    /// The physics shaft solver advances independently of the reduced cutter speed.
    #[serde(skip)]
    cutter_drives: Vec<(Pos, f32, f32, bool)>,
    /// Hull-local gyro normals, ordered by socket. Old saves start centred.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gyro_axes: Vec<(Pos, Vec3)>,
    /// Per-wheel visual telemetry (compression, steer, spin, grounded).
    #[serde(skip)]
    pub wheel_visuals: Vec<WheelVisualState>,
    /// Server-only terrain intersections and wheel spin rates.
    #[serde(skip)]
    pub wheel_motion: Vec<crate::wheels::WheelMotion>,
    /// Cached static check for whether this hull has any redstone/kinetic sources.
    #[serde(skip)]
    pub(crate) has_onboard_sources: Option<bool>,
}

fn compute_surface_indices(blocks: &[BlockCell]) -> Vec<usize> {
    let full_cubes: HashSet<Pos> = blocks
        .iter()
        .filter(|b| b.shape.is_none())
        .map(|b| b.local)
        .collect();
    blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            if b.shape.is_some()
                || [
                    [1, 0, 0],
                    [-1, 0, 0],
                    [0, 1, 0],
                    [0, -1, 0],
                    [0, 0, 1],
                    [0, 0, -1],
                ]
                .iter()
                .any(|d| {
                    !full_cubes.contains(&[b.local[0] + d[0], b.local[1] + d[1], b.local[2] + d[2]])
                })
            {
                Some(i)
            } else {
                None
            }
        })
        .collect()
}

pub(crate) fn greedy_merge_full_blocks(coords: &[Pos]) -> Vec<[i32; 6]> {
    let mut sorted = coords.to_vec();
    sorted.sort_unstable();
    let mut remaining: HashSet<Pos> = sorted.iter().copied().collect();
    let mut boxes = Vec::new();
    for start in sorted {
        if !remaining.contains(&start) {
            continue;
        }
        let [x0, y0, z0] = start;
        let mut x1 = x0 + 1;
        while remaining.contains(&[x1, y0, z0]) {
            x1 += 1;
        }
        let mut z1 = z0 + 1;
        'z_loop: loop {
            for x in x0..x1 {
                if !remaining.contains(&[x, y0, z1]) {
                    break 'z_loop;
                }
            }
            z1 += 1;
        }
        let mut y1 = y0 + 1;
        'y_loop: loop {
            for x in x0..x1 {
                for z in z0..z1 {
                    if !remaining.contains(&[x, y1, z]) {
                        break 'y_loop;
                    }
                }
            }
            y1 += 1;
        }
        for x in x0..x1 {
            for y in y0..y1 {
                for z in z0..z1 {
                    remaining.remove(&[x, y, z]);
                }
            }
        }
        boxes.push([x0, y0, z0, x1, y1, z1]);
    }
    boxes
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RotorColliders {
    pub socket: Pos,
    pub pivot: Vec3,
    pub axis: Vec3,
    pub bounds: (Vec3, Vec3),
    /// Rest-frame box centres relative to the socket, with half extents.
    pub boxes: Vec<(Vec3, Vec3)>,
}

impl RotorColliders {
    pub fn transformed(&self, body: &RigidContraption, mut visit: impl FnMut(Vec3, Vec3, Quat)) {
        let angle = body
            .rotor_angles
            .binary_search_by_key(&self.socket, |(p, _)| *p)
            .map_or(body.propeller_angle, |i| body.rotor_angles[i].1);
        let orientation = crate::gyro::rotation(self.axis, angle, body.gyro_axis(self.socket));
        let pivot = v_sub(self.pivot, body.mass.center_of_mass);
        for &(relative, half) in &self.boxes {
            visit(
                v_add(pivot, quat_rotate(orientation, relative)),
                half,
                orientation,
            );
        }
    }
}

fn compute_cached_colliders(
    blocks: &[BlockCell],
    com: Vec3,
) -> (Vec<(Vec3, Vec3)>, Vec<RotorColliders>) {
    let mut full_coords = Vec::new();
    let mut out = Vec::new();
    let mut rotors = Vec::new();
    let mut rotating = HashSet::new();
    let grid = blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (i, b.local, b.id.as_str(), b.facing));
    // Sable excludes the moving borehead face from rigid contact. Keeping
    // its rest-pose colliders would stop the cutter at the first rock.
    for (_, members) in crate::aero::borehead::cutting_faces(grid.clone()) {
        rotating.extend(members);
    }
    for (index, members) in crate::aero::sail_rotors(grid) {
        let socket = blocks[index].local;
        let pivot = socket.map(|n| f64::from(n) + 0.5);
        let axis = blocks[index].facing.unit();
        let mut boxes = Vec::new();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for i in members {
            rotating.insert(i);
            let cell = &blocks[i];
            for b in cell.shape.as_deref().unwrap_or(&[[0., 0., 0., 1., 1., 1.]]) {
                let half = [0, 1, 2].map(|k| f64::from(b[k + 3] - b[k]) * 0.5);
                if !half.iter().all(|x| x.is_finite() && *x > 1e-6) {
                    continue;
                }
                let center =
                    [0, 1, 2].map(|k| f64::from(cell.local[k]) + f64::from(b[k] + b[k + 3]) * 0.5);
                for k in 0..3 {
                    lo[k] = lo[k].min(center[k] - half[k]);
                    hi[k] = hi[k].max(center[k] + half[k]);
                }
                boxes.push((v_sub(center, pivot), half));
            }
        }
        if !boxes.is_empty() {
            let bounds = crate::gyro::bounds(
                pivot,
                axis,
                lo,
                hi,
                blocks[index].id == crate::gyro::BEARING,
            );
            rotors.push(RotorColliders {
                socket,
                pivot,
                axis,
                bounds,
                boxes,
            });
        }
    }
    for (index, cell) in blocks.iter().enumerate() {
        if !rotating.is_empty() && rotating.contains(&index) {
            continue;
        }
        match &cell.shape {
            None => full_coords.push(cell.local),
            Some(boxes) => {
                for b in boxes {
                    let hx = f64::from(b[3] - b[0]) * 0.5;
                    let hy = f64::from(b[4] - b[1]) * 0.5;
                    let hz = f64::from(b[5] - b[2]) * 0.5;
                    if !hx.is_finite()
                        || !hy.is_finite()
                        || !hz.is_finite()
                        || hx <= 1e-6
                        || hy <= 1e-6
                        || hz <= 1e-6
                    {
                        continue;
                    }
                    let cx = f64::from(cell.local[0]) + f64::from(b[0] + b[3]) * 0.5 - com[0];
                    let cy = f64::from(cell.local[1]) + f64::from(b[1] + b[4]) * 0.5 - com[1];
                    let cz = f64::from(cell.local[2]) + f64::from(b[2] + b[5]) * 0.5 - com[2];
                    if cx.is_finite() && cy.is_finite() && cz.is_finite() {
                        out.push(([cx, cy, cz], [hx, hy, hz]));
                    }
                }
            }
        }
    }

    for [x0, y0, z0, x1, y1, z1] in greedy_merge_full_blocks(&full_coords) {
        let hx = f64::from(x1 - x0) * 0.5;
        let hy = f64::from(y1 - y0) * 0.5;
        let hz = f64::from(z1 - z0) * 0.5;
        let cx = f64::from(x0 + x1) * 0.5 - com[0];
        let cy = f64::from(y0 + y1) * 0.5 - com[1];
        let cz = f64::from(z0 + z1) * 0.5 - com[2];
        out.push(([cx, cy, cz], [hx, hy, hz]));
    }

    // Never let a vessel made purely of empty-shape decor blocks fall through the world.
    if out.is_empty()
        && let Some(first) = blocks.first()
    {
        out.push((
            [
                f64::from(first.local[0]) + 0.5 - com[0],
                f64::from(first.local[1]) + 0.25 - com[1],
                f64::from(first.local[2]) + 0.5 - com[2],
            ],
            [0.3, 0.25, 0.3],
        ));
    }

    (out, rotors)
}

pub(crate) fn compute_collider_hash(blocks: &[BlockCell]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0000_0100_0000_01B3);
    };
    mix(&mut h, blocks.len() as u64);
    for b in blocks {
        mix(&mut h, b.local[0] as u64);
        mix(&mut h, b.local[1] as u64);
        mix(&mut h, b.local[2] as u64);
        use crate::aero::borehead;
        match b.id.as_str() {
            borehead::BEARING => mix(&mut h, 8 + b.facing as u64),
            borehead::WHEEL => mix(&mut h, 16 + b.facing as u64),
            id if borehead::storage(id) => mix(&mut h, 24),
            _ => {}
        }
        match &b.shape {
            None => mix(&mut h, u64::MAX),
            Some(boxes) => {
                mix(&mut h, boxes.len() as u64);
                for bx in boxes {
                    for &c in bx {
                        mix(&mut h, u64::from(c.to_bits()));
                    }
                }
            }
        }
    }
    h
}

impl RigidContraption {
    /// Constructs a rigid body at `position` from a non-empty list of local blocks.
    pub fn from_blocks(id: u64, position: Vec3, blocks: Vec<BlockCell>) -> Self {
        let mass = mass::compute_mass_properties(&blocks);
        let balloons = buoyancy::detect_balloons(&blocks);
        let max_heat = blocks.iter().map(|b| b.heat).max().unwrap_or(0);
        let surface_indices = compute_surface_indices(&blocks);
        let (cached_colliders, rotor_colliders) =
            compute_cached_colliders(&blocks, mass.center_of_mass);
        let cached_collider_hash = compute_collider_hash(&blocks);
        let has_onboard_sources = Some(crate::onboard::has_onboard_sources(&blocks));
        Self {
            id,
            position,
            velocity: [0.0; 3],
            orientation: IDENTITY_QUAT,
            angular_velocity: [0.0; 3],
            throttle: 0.0,
            burner_heat: max_heat,
            engine_rpm: 0.0,
            envelope_skin: crate::gust::skin(&blocks),
            gusts: Vec::new(),
            blocks,
            mass,
            balloons,
            grounded: false,
            surface_indices,
            cached_colliders,
            rotor_colliders,
            cached_collider_hash,
            propeller_angle: 0.0,
            onboard: Default::default(),
            rotor_angles: Vec::new(),
            blade_rpms: Vec::new(),
            cutter_drives: Vec::new(),
            gyro_axes: Vec::new(),
            wheel_visuals: Vec::new(),
            wheel_motion: Vec::new(),
            has_onboard_sources,
        }
    }

    pub fn gyro_axis(&self, pos: Pos) -> Option<Vec3> {
        crate::gyro::lookup(&self.gyro_axes, pos)
    }

    pub fn blade_rpm(&self, pos: Pos) -> Option<f32> {
        self.blade_rpms
            .binary_search_by_key(&pos, |(p, _)| *p)
            .ok()
            .map(|i| self.blade_rpms[i].1)
    }

    /// Actual cutter speed in RPM, phase in radians, and storage stall state.
    pub fn cutter_drive(&self, pos: Pos) -> Option<(f32, f32, bool)> {
        let i = self
            .cutter_drives
            .binary_search_by_key(&pos, |d| d.0)
            .ok()?;
        let (_, rpm, angle, stalled) = self.cutter_drives[i];
        Some((rpm, angle, stalled))
    }

    /// Phase alone advances predictably on the client. Changes to a socket,
    /// RPM or stall state require a fresh authoritative reading.
    pub fn set_cutter_drives(&mut self, mut drives: Vec<(Pos, f32, f32, bool)>) -> bool {
        drives.sort_unstable_by_key(|d| d.0);
        let changed = self.cutter_drives.len() != drives.len()
            || self
                .cutter_drives
                .iter()
                .zip(&drives)
                .any(|(a, b)| a.0 != b.0 || a.1 != b.1 || a.3 != b.3);
        self.cutter_drives = drives;
        changed
    }

    /// Populates skipped or stale runtime caches (surface indices and merged colliders).
    pub fn ensure_caches(&mut self) {
        if self.blocks.is_empty() {
            return;
        }
        if self.surface_indices.is_empty() {
            // Old saves contain only the diagonal. Restore the principal axes
            // before the first spring or tether solve, without changing gas.
            self.mass = mass::compute_mass_properties(&self.blocks);
            self.surface_indices = compute_surface_indices(&self.blocks);
            self.envelope_skin = crate::gust::skin(&self.blocks);
            if self.balloons.iter().any(|b| b.providers.is_empty()) {
                self.refresh_balloons();
            }
        }
        let hash = compute_collider_hash(&self.blocks);
        if self.cached_colliders.is_empty() || self.cached_collider_hash != hash {
            (self.cached_colliders, self.rotor_colliders) =
                compute_cached_colliders(&self.blocks, self.mass.center_of_mass);
            self.cached_collider_hash = hash;
            self.has_onboard_sources = Some(crate::onboard::has_onboard_sources(&self.blocks));
        } else if self.has_onboard_sources.is_none() {
            self.has_onboard_sources = Some(crate::onboard::has_onboard_sources(&self.blocks));
        }
    }

    fn refresh_balloons(&mut self) {
        // Attaching or removing a spring must not refill an envelope. Preserve
        // the amount of gas through edits and vent any excess after shrinking.
        let mut pockets = buoyancy::detect_balloons(&self.blocks);
        let mut owners = std::collections::HashMap::new();
        for (i, p) in pockets.iter().enumerate() {
            owners.insert(p.burner_pos, i);
            for &pos in &p.providers {
                owners.insert(pos, i);
            }
        }
        let mut stored = vec![None; pockets.len()];
        let mut parts = Vec::new();
        for old in &self.balloons {
            // A split may leave providers on both sides. Divide the old gas
            // by the new volumes. A merge adds both amounts before clamping.
            parts.clear();
            for pos in std::iter::once(&old.burner_pos).chain(old.providers.iter()) {
                if let Some(&i) = owners.get(pos)
                    && pockets[i].gas_type.lift_multiplier() == old.gas_type.lift_multiplier()
                {
                    parts.push(i);
                }
            }
            parts.sort_unstable();
            parts.dedup();
            let volume: f64 = parts.iter().map(|&i| f64::from(pockets[i].volume)).sum();
            for &i in &parts {
                *stored[i].get_or_insert(0.) +=
                    old.gas_fill.clamp(0., 1.) * f64::from(old.volume) / volume;
            }
        }
        for (p, fill) in pockets.iter_mut().zip(stored) {
            if let Some(fill) = fill {
                p.gas_fill = fill.clamp(0., 1.);
            }
        }
        self.balloons = pockets;
    }

    /// Recomputes mass properties, hot-air cavities, and colliders after blocks change.
    pub fn refresh_structure(&mut self) {
        crate::gust::refresh(self);
        self.mass = mass::compute_mass_properties(&self.blocks);
        self.refresh_balloons();
        if !self.gyro_axes.is_empty() {
            let grid = self
                .blocks
                .iter()
                .enumerate()
                .map(|(i, b)| (i, b.local, b.id.as_str(), b.facing));
            let sockets: HashSet<_> = crate::aero::sail_rotors(grid)
                .into_iter()
                .filter_map(|(i, _)| {
                    (self.blocks[i].id == crate::gyro::BEARING).then_some(self.blocks[i].local)
                })
                .collect();
            self.gyro_axes.retain(|(pos, _)| sockets.contains(pos));
        }
        self.surface_indices = compute_surface_indices(&self.blocks);
        (self.cached_colliders, self.rotor_colliders) =
            compute_cached_colliders(&self.blocks, self.mass.center_of_mass);
        self.cached_collider_hash = compute_collider_hash(&self.blocks);
        self.has_onboard_sources = Some(crate::onboard::has_onboard_sources(&self.blocks));
    }

    /// Transforms a point in contraption-local coordinates into world coordinates.
    pub fn local_to_world(&self, local: Vec3) -> Vec3 {
        let rel = v_sub(local, self.mass.center_of_mass);
        let cm_world = v_add(self.position, self.mass.center_of_mass);
        v_add(cm_world, quat_rotate(self.orientation, rel))
    }

    /// Transforms a world coordinate into contraption-local coordinates.
    pub fn world_to_local(&self, world: Vec3) -> Vec3 {
        let cm_world = v_add(self.position, self.mass.center_of_mass);
        let rel = quat_rotate_inv(self.orientation, v_sub(world, cm_world));
        v_add(rel, self.mass.center_of_mass)
    }

    /// Advances the 6-DOF rigid body by `dt` seconds given pilot controls and a world solid query.
    pub fn step(
        &mut self,
        dt: f64,
        input: PilotInput,
        is_solid: impl Fn(Pos) -> bool,
    ) -> StepTelemetry {
        self.step_with_shapes(dt, input, |pos| -> &[[f64; 6]] {
            if is_solid(pos) {
                &[[0., 0., 0., 1., 1., 1.]]
            } else {
                &[]
            }
        })
    }

    /// Like `step`, querying the actual local collision boxes (slabs, stairs, etc.).
    pub fn step_with_shapes<S: AsRef<[[f64; 6]]>>(
        &mut self,
        dt: f64,
        input: PilotInput,
        shapes: impl Fn(Pos) -> S,
    ) -> StepTelemetry {
        crate::rapier_world::step_vessels(&mut [self], &[input], dt, &shapes)
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    /// Snaps every contraption block back to unique world grid positions with nearest 90° yaw steps.
    /// Returns `(world_pos, cell_with_rotated_facing, cw_90_steps)`.
    pub fn snap_disassembly(&self) -> Vec<(Pos, BlockCell, i32)> {
        let (yaw_deg, _, _) = quat_to_yaw_pitch_roll(self.orientation);
        // Positive yaw turns counter-clockwise in Y-up; clockwise 90° steps = round(-yaw / 90).
        let cw_steps = ((-yaw_deg / 90.0).round() as i32).rem_euclid(4);
        let anchor_world = self.landing_anchor(cw_steps);
        let mut out = Vec::with_capacity(self.blocks.len());

        for cell in &self.blocks {
            let rotated = rotate_grid(cell.local, cw_steps);
            let target = [0, 1, 2].map(|i| anchor_world[i] + rotated[i]);
            let mut placed = cell.clone();
            placed.facing = cell.facing.rotate_cw(cw_steps);
            out.push((target, placed, cw_steps));
        }
        out
    }

    /// World cell of the local origin after snapping to `steps` clockwise quarter turns.
    pub fn landing_anchor(&self, steps: i32) -> Pos {
        let center = self.mass.center_of_mass;
        let [x, y, z] = v_sub([0.5; 3], center);
        let rotated = match steps {
            1 => [-z, y, x],
            2 => [-x, y, -z],
            3 => [z, y, -x],
            _ => [x, y, z],
        };
        v_add(v_add(self.position, center), rotated).map(|v| v.floor() as i32)
    }
}

fn rotate_grid([x, y, z]: Pos, steps: i32) -> Pos {
    match steps {
        1 => [-z, y, x],
        2 => [-x, y, -z],
        3 => [z, y, -x],
        _ => [x, y, z],
    }
}
