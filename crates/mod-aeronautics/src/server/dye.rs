//! SymmetricSailBlock.applyDye shares Create's centre, nearest neighbour and
//! bounded plane fill. Adapt the axis to a positive facing only for that rule.
use super::*;
use crate::placement::sail_color;
use create_kinetics::rules::windmill;
use mod_api::LevelRef;

fn targets(
    pos: Pos,
    point: Vec3,
    colour: &str,
    read: impl Fn(Pos) -> Option<CreateState>,
) -> Vec<(Pos, String)> {
    let sail = |p| {
        let state = read(p)?;
        let color = sail_color(&state.name)?;
        let facing = match state.get("axis")? {
            "x" => Dir::East,
            "y" => Dir::Up,
            "z" => Dir::South,
            _ => return None,
        };
        Some(CreateState::new(&windmill::dyed_sail(color)).with("facing", facing.name()))
    };
    let offset = v_sub(point, pos.map(|n| f64::from(n) + 0.5));
    windmill::apply_dye(&sail, pos, offset, Some(colour))
        .into_iter()
        .filter_map(|(p, s)| {
            let axis = s.dir("facing")?.axis().name();
            Some((p, format!("simulated:{colour}_symmetric_sail[axis={axis}]")))
        })
        .collect()
}

pub(super) fn colour(block: &str, held: &str) -> Option<&'static str> {
    sail_color(block)?;
    windmill::dye_colour(held)
}

pub(super) fn ground(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: Pos,
    point: Vec3,
    colour: &str,
) -> Result<(), Text> {
    if player.may_build(host) != Some(true) {
        return Err(error("write"));
    }
    let changes = targets(pos, point, colour, |p| {
        let state = level.block_state(host, p)?;
        Some(CreateState::parse(&host.block_state_string(state)?))
    });
    let mut edits = Vec::new();
    for (pos, text) in changes {
        let before = Cell::capture(host, level, pos)?;
        let after = Cell::empty(host.block_state_id(&text).ok_or_else(|| error("state"))?);
        edits.push(Edit { pos, before, after });
    }
    transfer::apply(host, level, &edits, |_| Ok(()))?;
    let _ = level.play_sound(
        host,
        "minecraft:item.dye.use",
        point,
        SoundSource::Blocks,
        1.,
        1.,
    );
    Ok(())
}

pub(super) fn onboard(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    hit: &crate::interact::VesselHit,
    colour: &str,
) -> Result<(), Text> {
    if player.may_build(host) != Some(true) || player_dim(host, player) != dim {
        return Err(error("write"));
    }
    let id = hit.vessel_id;
    let mut next = lock().clone();
    if !next.loaded {
        return Err(error("save"));
    }
    let v = next
        .vessels
        .get_mut(&id)
        .filter(|v| v.dimension == dim)
        .ok_or_else(|| error("missing"))?;
    let indices: HashMap<_, _> = v
        .body
        .blocks
        .iter()
        .enumerate()
        .map(|(i, c)| (c.local, i))
        .collect();
    if indices.get(&hit.local) != Some(&hit.block_index)
        || v.body.blocks[hit.block_index].id != hit.block_id
    {
        return Err(error("missing"));
    }
    let changes = targets(hit.local, hit.local_point, colour, |p| {
        Some(CreateState::parse(&v.cargo.get(*indices.get(&p)?)?.state))
    });
    let point = v.body.local_to_world(crate::solid::rotor_point(
        crate::interact::body_rotors(&v.body)
            .get(&hit.block_index)
            .copied(),
        hit.local_point,
    ));
    if !changes.is_empty() {
        for (pos, text) in changes {
            let i = indices[&pos];
            let state = host.block_state_id(&text).ok_or_else(|| error("state"))?;
            v.cargo[i] = Cell::empty(state).pack(host)?;
            v.body.blocks[i].id = format!("simulated:{colour}_symmetric_sail");
            sublevel::project(&mut v.body.blocks[i], &v.cargo[i])?;
        }
        // Colour changes neither inertia nor rotor membership. Preserve phase and RPM.
        let snap = v.snapshot(grabber_of(&next.grabs, id));
        persist(host, &next)?;
        *lock() = next;
        broadcast_msg(host, &ServerMsg::Snapshot(snap));
    }
    if let Some(level) = host.level(dim) {
        let _ = level.play_sound(
            host,
            "minecraft:item.dye.use",
            point,
            SoundSource::Blocks,
            1.,
            1.,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_spread_keeps_the_axis_skips_gaps_and_other_planes() {
        for (n, axis) in ["x", "y", "z"].into_iter().enumerate() {
            let p = |d| {
                let mut v = [0; 3];
                v[(n + 1) % 3] = d;
                v
            };
            let hit = p(1).map(|x| 0.5 + 0.4 * f64::from(x));
            let id = |c: &str| format!("simulated:{c}_symmetric_sail[axis={axis}]");
            let mut grid: HashMap<_, _> = [-1, 0, 1, 2, 4]
                .into_iter()
                .map(|d| (p(d), id("white")))
                .collect();
            grid.insert(
                p(3),
                format!(
                    "simulated:white_symmetric_sail[axis={}]",
                    ["y", "z", "x"][n]
                ),
            );
            let mut other_plane = [0; 3];
            other_plane[n] = 1;
            grid.insert(other_plane, id("white"));
            for dest in [0, 1, -1, 2] {
                let changes = targets(p(0), hit, "red", |q| {
                    grid.get(&q).map(|s| CreateState::parse(s))
                });
                assert_eq!(changes, vec![(p(dest), id("red"))]);
                grid.extend(changes);
            }
            assert!(
                targets(p(0), hit, "red", |q| grid
                    .get(&q)
                    .map(|s| CreateState::parse(s)))
                .is_empty()
            );
        }
    }
}
