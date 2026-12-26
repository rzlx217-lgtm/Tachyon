//! The borehead's cutting face shares its mounting grid with the ship, but has
//! its own signed phase and does not obstruct the terrain it is cutting.
use crate::{Facing, Pos};
use std::collections::{HashMap, VecDeque};

pub const BEARING: &str = "offroad:borehead_bearing";
pub const WHEEL: &str = "offroad:rockcutting_wheel";

/// These are the storage types handled by the server's mounted inventories.
pub fn storage(id: &str) -> bool {
    matches!(
        id,
        "minecraft:chest" | "minecraft:trapped_chest" | "minecraft:barrel"
    )
}

/// Multi-source breadth-first traversal assigns a wheel to its nearest front
/// socket. Input order breaks ties. Diagonal, rear and spare wheels stay fixed.
pub fn cutting_faces<'a>(
    blocks: impl Iterator<Item = (usize, Pos, &'a str, Facing)> + Clone,
) -> Vec<(usize, Vec<usize>)> {
    if !blocks.clone().any(|(_, _, id, _)| id == BEARING) {
        return Vec::new();
    }
    let mut wheels = HashMap::new();
    let mut faces = Vec::new();
    let mut queue = VecDeque::new();
    let mut has_storage = false;
    for (index, pos, id, facing) in blocks {
        match id {
            BEARING => {
                let axis = facing.unit();
                let front = [0, 1, 2].map(|a| pos[a].saturating_add(axis[a] as i32));
                queue.push_back((faces.len(), front, facing));
                faces.push((index, Vec::new()));
            }
            WHEEL => {
                wheels.insert(pos, (index, facing));
            }
            _ => has_storage |= storage(id),
        }
    }
    if !has_storage {
        return Vec::new();
    }
    while let Some((owner, pos, face)) = queue.pop_front() {
        let Some(&(index, normal)) = wheels.get(&pos) else {
            continue;
        };
        if normal != face {
            continue;
        }
        wheels.remove(&pos);
        faces[owner].1.push(index);
        for axis in 0..3 {
            if face.unit()[axis] != 0. {
                continue;
            }
            for d in [-1, 1] {
                let mut next = pos;
                next[axis] = next[axis].saturating_add(d);
                if wheels.contains_key(&next) {
                    queue.push_back((owner, next, face));
                }
            }
        }
    }
    faces.retain(|(_, members)| !members.is_empty());
    faces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockCell, RigidContraption};

    #[test]
    fn neighbouring_faces_share_neither_cutters_nor_spares() {
        let blocks = [
            (0, [0, 0, 0], BEARING, Facing::South),
            (1, [2, 0, 0], BEARING, Facing::South),
            (2, [0, 0, 1], WHEEL, Facing::South),
            (3, [1, 0, 1], WHEEL, Facing::South),
            (4, [2, 0, 1], WHEEL, Facing::South),
            (5, [3, 1, 1], WHEEL, Facing::South),
            (6, [0, 0, 2], WHEEL, Facing::South),
            (7, [0, 1, 1], WHEEL, Facing::North),
            (8, [0, 0, -1], "minecraft:barrel", Facing::Up),
        ];
        assert!(cutting_faces(blocks[..8].iter().copied()).is_empty());
        assert_eq!(
            cutting_faces(blocks.into_iter()),
            vec![(0, vec![2, 3]), (1, vec![4])]
        );
    }

    #[test]
    fn mounted_face_leaves_solid_hull_but_keeps_its_mass_and_spare() {
        let mut body = RigidContraption::from_blocks(
            1,
            [0.; 3],
            vec![
                BlockCell::new([0; 3], BEARING, Facing::Down),
                BlockCell::new([0, -1, 0], WHEEL, Facing::Down),
                BlockCell::new([1, -1, 0], WHEEL, Facing::Down),
                BlockCell::new([3, -1, 0], WHEEL, Facing::Down),
                BlockCell::new([0, 1, 0], "minecraft:trapped_chest", Facing::Up),
            ],
        );
        let solid = |body: &RigidContraption, index: usize| {
            let center = body.blocks[index].local.map(|n| f64::from(n) + 0.5);
            body.cached_colliders.iter().any(|&(p, h)| {
                (0..3).all(|i| (p[i] + body.mass.center_of_mass[i] - center[i]).abs() < h[i])
            })
        };
        assert!(solid(&body, 0) && solid(&body, 3));
        assert!(!solid(&body, 1) && !solid(&body, 2));
        assert!(body.rotor_colliders.is_empty());
        assert_eq!(
            body.mass,
            crate::mass::compute_mass_properties(&body.blocks)
        );
        body.blocks[1].facing = Facing::Up;
        body.ensure_caches();
        assert!(solid(&body, 1) && solid(&body, 2));
        body.blocks[1].facing = Facing::Down;
        body.blocks[4].id = "minecraft:stone".into();
        body.ensure_caches();
        assert!(solid(&body, 1));
        body.blocks[4].id = "minecraft:chest".into();
        body.ensure_caches();
        assert!(!solid(&body, 1));
    }
}
