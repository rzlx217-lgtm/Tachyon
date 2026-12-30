//! Flood-fill contraption scanner (`simulated:physics_assembler`) converting world blocks into a `RigidContraption`.

use std::collections::{HashSet, VecDeque};

use crate::body::RigidContraption;
use crate::catalog::{self, TireKind};
use crate::mass::BlockCell;
use crate::math::{Facing, Pos};

/// World block snapshot returned by the caller during BFS contraption assembly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldBlockSample {
    pub id: String,
    pub facing: Facing,
    pub powered: bool,
    pub heat: u8,
    pub tire: Option<TireKind>,
}

/// Reasons a contraption assembly scan may refuse to lift off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssemblyError {
    /// No movable blocks were found at or connected to `origin`.
    Empty,
    /// Exceeded `max_blocks` limit while flood-filling connected hull blocks.
    TooLarge { limit: usize },
    /// Encountered an unmovable anchor block (e.g. obsidian/bedrock) directly on the assembler.
    BlockedByUnmovable { pos: Pos, id: String },
}

/// Scans 6-connected movable blocks starting at `origin` up to `max_blocks` and builds a `RigidContraption`.
pub fn assemble_from_world(
    id: u64,
    origin: Pos,
    max_blocks: usize,
    read_block: impl Fn(Pos) -> Option<WorldBlockSample>,
) -> Result<RigidContraption, AssemblyError> {
    assemble_connected(id, origin, max_blocks, read_block, |_, _| true)
}

/// Follow only connections supplied by the assembler (e.g. glue shared by the two cells).
pub fn assemble_connected(
    id: u64,
    origin: Pos,
    max_blocks: usize,
    read_block: impl Fn(Pos) -> Option<WorldBlockSample>,
    connected: impl Fn(Pos, Pos) -> bool,
) -> Result<RigidContraption, AssemblyError> {
    let cells = scan_connected(origin, max_blocks, read_block, connected)?;
    Ok(RigidContraption::from_blocks(
        id,
        origin.map(f64::from),
        cells,
    ))
}

/// Read connected movable cells without creating a rigid body or its runtime systems.
pub fn scan_connected(
    origin: Pos,
    max_blocks: usize,
    read_block: impl Fn(Pos) -> Option<WorldBlockSample>,
    connected: impl Fn(Pos, Pos) -> bool,
) -> Result<Vec<BlockCell>, AssemblyError> {
    let limit = max_blocks.max(1);
    let Some(root) = read_block(origin) else {
        return Err(AssemblyError::Empty);
    };
    if catalog::is_unmovable(&root.id) {
        return Err(AssemblyError::BlockedByUnmovable {
            pos: origin,
            id: root.id,
        });
    }

    let mut visited: HashSet<Pos> = HashSet::new();
    let mut queue = VecDeque::new();
    let mut cells: Vec<BlockCell> = Vec::new();

    visited.insert(origin);
    queue.push_back((origin, root));

    while let Some((pos, sample)) = queue.pop_front() {
        if cells.len() >= limit {
            return Err(AssemblyError::TooLarge { limit });
        }

        let local = [pos[0] - origin[0], pos[1] - origin[1], pos[2] - origin[2]];
        cells.push(BlockCell {
            machine: None,
            local,
            id: sample.id,
            payload_kg: 0,
            facing: sample.facing,
            powered: sample.powered,
            dock: None,
            comparator_conductor: false,
            heat: sample.heat,
            tire: sample.tire,
            shape: None,
            suspension_stiffness: 0.0,
            steering_limit_deg: 0.0,
            throttle_level: 0.0,
            altitude_min: 0.0,
            altitude_min_set: false,
            altitude_max: 0.0,
            altitude_max_set: false,
            velocity_max: 0.0,
            typewriter_frequencies: Vec::new(),
            typewriter_pressed: Vec::new(),
        });

        for delta in [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ] {
            let np = [pos[0] + delta[0], pos[1] + delta[1], pos[2] + delta[2]];
            if visited.contains(&np) || !connected(pos, np) {
                continue;
            }
            if let Some(next_sample) = read_block(np)
                && !catalog::is_unmovable(&next_sample.id)
            {
                visited.insert(np);
                queue.push_back((np, next_sample));
            }
        }
    }

    Ok(cells)
}
