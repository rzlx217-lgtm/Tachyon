//! Frequency slots are filters. The item used to configure a slot stays with
//! the player, including in Survival, and the slot never drops inventory.
use super::{CreateState, Dir, FIRST, LAST, Pos, Vec3, is_receiver, v_len, v_sub};
use crate::server;
use create_kinetics::rules::redstone_link::horizontal_angle;
use mod_api::{Compound, ItemStack, LevelRef, PlayerRef, ServerHost, SoundSource, Tag};

const RADIUS: f64 = (0.5_f32 / 3.5) as f64;

fn center(face: Dir, first: bool) -> Vec3 {
    let offset = if first { 13. } else { 3. };
    let at = match face {
        Dir::South => [5., offset, 2.5],
        Dir::East => [2.5, offset, 11.],
        Dir::North => [11., offset, 13.5],
        Dir::West => [13.5, offset, 5.],
        Dir::Up => [11., 2.5, offset],
        Dir::Down => [11., 13.5, 16. - offset],
    };
    at.map(|n| n / 16.)
}

fn slot(face: Dir, pos: Pos, point: Vec3) -> Option<&'static str> {
    let local = v_sub(point, pos.map(f64::from));
    [FIRST, LAST]
        .into_iter()
        .find(|&key| v_len(v_sub(local, center(face, key == FIRST))) < RADIUS)
}

fn filter(host: &dyn ServerHost, player: PlayerRef, stack: Option<&ItemStack>) -> Option<Tag> {
    if player.may_build(host) != Some(true)
        || player.is_secondary_use_active(host) == Some(true)
        || player.game_mode(host).is_some_and(|m| m as i32 == 3)
    {
        return None;
    }
    let Some(stack) = stack else {
        return Some(Tag::Compound(Compound::new()));
    };
    if matches!(
        stack.item().id(host).as_str(),
        "create:wrench" | "create:linked_controller"
    ) {
        return None;
    }
    let mut item = stack.to_nbt(host)?;
    item.insert("count".into(), Tag::Int(1));
    Some(Tag::Compound(item))
}

fn feedback(host: &mut dyn ServerHost, level: LevelRef, point: Vec3) {
    let _ = level.play_sound(
        host,
        "minecraft:entity.item_frame.add_item",
        point,
        SoundSource::Blocks,
        0.25,
        0.1,
    );
}

pub(crate) fn interact_world(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
    event: &mod_api::RightClickBlockEvent<'_>,
) -> bool {
    let Some(block) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(text) = host.block_state_string(block) else {
        return false;
    };
    let state = CreateState::parse(&text);
    let Some(face) = state.dir("facing").filter(|_| is_receiver(&state.name)) else {
        return false;
    };
    let Some(key) = slot(face, pos, event.click.hit.point) else {
        return state.name == super::MODULATING
            && super::range::open(host, player, level, pos, event.click.stack);
    };
    let Some(item) = filter(host, player, event.click.stack) else {
        return false;
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(mut data) = entity.data(host) else {
        return false;
    };
    if data.get(&key.into()) != Some(&item) {
        data.insert(key.into(), item);
        if entity.replace_data(host, data) != Ok(true) {
            return true;
        }
        host.block_entity_sync(pos);
    }
    feedback(host, level, pos.map(|n| f64::from(n) + 0.5));
    true
}

pub(crate) fn onboard(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dim: &str,
    hit: &crate::interact::VesselHit,
) -> bool {
    if !is_receiver(&hit.block_id) {
        return false;
    }
    let Some(level) = host.level(dim) else {
        return false;
    };
    let Some(slot_index) = player.selected_slot(host) else {
        return false;
    };
    let Some(slots) = player.inventory_slots(host) else {
        return false;
    };
    let held = slots
        .iter()
        .find_map(|(s, item)| (*s == slot_index as u32).then_some(item));
    let (id, index) = (hit.vessel_id, hit.block_index);
    let mut state = server::lock();
    let Some(v) = state.vessels.get_mut(&id).filter(|v| v.dimension == dim) else {
        return false;
    };
    let Some(cell) = v
        .body
        .blocks
        .get(index)
        .filter(|c| c.id == hit.block_id && c.local == hit.local)
    else {
        return false;
    };
    let Some(face) = Dir::from_name(cell.facing.as_str()) else {
        return false;
    };
    let Some(key) = slot(face, hit.local, hit.local_point) else {
        if cell.id != super::MODULATING || !super::range::can_open(host, player, held) {
            return false;
        }
        let facing = cell.facing;
        let Some(msg) = super::vessel::open(&mut state, host, player, dim, hit, facing) else {
            return false;
        };
        drop(state);
        server::send_to_player(host, player.uuid(), &msg);
        return true;
    };
    let Some(item) = filter(host, player, held) else {
        return false;
    };
    let point = v.body.local_to_world(hit.local.map(|n| f64::from(n) + 0.5));
    let Some(cargo) = v.cargo.get_mut(index) else {
        return false;
    };
    let Ok(previous) = cargo.data() else {
        return false;
    };
    let mut data = previous.unwrap_or_default();
    if data.get(&key.into()) == Some(&item) {
        drop(state);
        feedback(host, level, point);
        return true;
    }
    data.insert(key.into(), item);
    if !super::vessel::save(&mut state, host, id, index, &data) {
        return true;
    }
    drop(state);
    feedback(host, level, point);
    super::sync_visual(host, id, hit.local, &hit.block_id, &data);
    true
}

fn pose(face: Dir, first: bool, block: bool) -> crate::net::FrequencyPose {
    let (yaw, pitch) = match face {
        Dir::Up => (0., 90.),
        Dir::Down => (0., 270.),
        _ => (horizontal_angle(face.normal()) as f32 + 180., 0.),
    };
    let size = if block { 1.0 } else { 0.5 };
    crate::net::FrequencyPose {
        center: center(face, first).map(|n| n as f32),
        yaw,
        pitch,
        scale: 0.5 * (size + 1. / 64.),
        depth: if block { 0. } else { -0.15 },
    }
}

impl crate::net::FrequencyPose {
    pub fn on_vessel(face: aeronautics_physics::Facing, first: bool, block: bool) -> Self {
        pose(Dir::from_name(face.as_str()).unwrap(), first, block)
    }
}

pub(super) fn draw(
    host: &dyn mod_api::ClientHost,
    face: Dir,
    event: &mut mod_api::BlockEntitySubmitEvent<'_>,
) {
    for key in [FIRST, LAST] {
        let Some(Tag::Compound(item)) = event.entity.nbt.get(&key.into()) else {
            continue;
        };
        let Some(stack) = ItemStack::from_nbt(host, item) else {
            continue;
        };
        let block = host.block_key(&stack.item().id(host)).is_some();
        let pose = pose(face, key == FIRST, block);
        event.draw.push();
        event.draw.translate(pose.center);
        event.draw.rotate_about([0., 1., 0.], pose.yaw, [0.; 3]);
        event.draw.rotate_about([1., 0., 0.], pose.pitch, [0.; 3]);
        event.draw.scale([pose.scale; 3]);
        event.draw.translate([0., 0., pose.depth]);
        let _ = event
            .draw
            .item(&stack, mod_api::ItemDisplayContext::Fixed, None, 0);
        event.draw.pop();
    }
}

#[test]
fn distinct_slot_centres_and_strict_dual_radius_on_every_mount() {
    let pos = [-5, 8, 20];
    for face in Dir::ALL {
        for key in [FIRST, LAST] {
            let offset = center(face, key == FIRST);
            let at = [0, 1, 2].map(|i| f64::from(pos[i]) + offset[i]);
            assert_eq!(slot(face, pos, at), Some(key));
            // Real clicks come from the outer face of the outline, half a
            // voxel in front of the item centre. Check both imported shapes.
            for id in [super::DIRECTIONAL, super::MODULATING] {
                let state = format!("facing={}", face.name());
                let bounds = crate::shapes::block_boxes(id, &state, false).unwrap()[0];
                let surface = [0, 1, 2].map(|i| {
                    f64::from(pos[i])
                        + match face.normal()[i] {
                            1 => f64::from(bounds[i + 3]),
                            -1 => f64::from(bounds[i]),
                            _ => offset[i],
                        }
                });
                assert_eq!(slot(face, pos, surface), Some(key));
            }
            let edge = |delta: f64| [0, 1, 2].map(|i| at[i] + delta * f64::from(face.normal()[i]));
            assert_eq!(slot(face, pos, edge(RADIUS - 1e-5)), Some(key));
            assert_eq!(slot(face, pos, edge(RADIUS + 1e-5)), None);
        }
        assert_eq!(slot(face, pos, [-4.5, 8.5, 20.5]), None);
    }
    assert_eq!(center(Dir::Up, true)[2], 13. / 16.);
    assert_eq!(center(Dir::Down, true)[2], 3. / 16.);
}
