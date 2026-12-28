//! Direct ignition uses the main hand and starts active growth. Adjacent heat
//! still uses the slower dormant countdown driven by scheduled fluid updates.
use super::*;
use mod_api::Identifier;

fn tagged(host: &dyn ServerHost, item: mod_api::ItemKey, tag: &str) -> bool {
    Identifier::parse(tag)
        .ok()
        .and_then(|id| host.tags().key(&id))
        .and_then(|key| host.tags().is_in_tag(item, key))
        == Some(true)
}

fn catalyst(host: &dyn ServerHost, stack: &ItemStack, id: &str) -> Option<(Kind, bool)> {
    let tagged = |tag| tagged(host, stack.item(), tag);
    let kind = if matches!(id, "minecraft:soul_torch" | "minecraft:soul_campfire")
        || tagged("aeronautics:levitite_soul_catalyzer")
    {
        Kind::Soul
    } else if matches!(
        id,
        "minecraft:torch"
            | "minecraft:campfire"
            | "minecraft:fire_charge"
            | "minecraft:flint_and_steel"
    ) || tagged("aeronautics:levitite_catalyzer")
    {
        Kind::Standard
    } else {
        return None;
    };
    let reusable = matches!(
        id,
        "minecraft:torch"
            | "minecraft:campfire"
            | "minecraft:soul_torch"
            | "minecraft:soul_campfire"
    ) || tagged("aeronautics:levitite_catalyzer_no_consume");
    Some((kind, reusable))
}

pub(crate) fn catalyze(host: &mut dyn ServerHost, player: PlayerRef, id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(stack) = living
        .equipment(host, EquipmentSlot::MainHand)
        .filter(|st| st.item().id(host) == id)
    else {
        return false;
    };
    let Some((kind, reusable)) = catalyst(host, &stack, id) else {
        return false;
    };
    let dim = player_dim(host, player);
    let Some(level) = host.level(&dim).filter(|level| level.in_place(host)) else {
        return false;
    };
    let Some((eye, look)) = pilot::eye_and_look(host, player) else {
        return false;
    };
    let Some(creative) = player.has_infinite_materials(host) else {
        return false;
    };
    let reach = if creative { 5. } else { 4.5 };
    let Some((pos, point)) =
        optics::first_source(host, level, eye, v_add(eye, v_scale(look, reach)))
    else {
        return false;
    };
    let Some((bottom, height)) = level.height(host) else {
        return false;
    };
    let mut scene = Scene {
        host,
        level,
        height: bottom..bottom.saturating_add(height),
        cache: HashMap::new(),
    };
    if !scene.sample(pos).is_some_and(|s| s.source) {
        return false;
    }
    let key = (dim.clone(), pos);
    {
        let s = lock();
        let ships: Vec<_> = s
            .vessels
            .values()
            .filter(|v| v.dimension == dim)
            .map(|v| (v.body.id, &v.body))
            .collect();
        if crate::interact::raycast_vessel_blocks(&ships, eye, look, v_len(v_sub(point, eye)))
            .is_some()
        {
            return false;
        }
        // Block and item hooks can both report one press. Do not spend a
        // second charge or reset an already active timer.
        if !s.loaded || s.blend_crystals.get(&key).is_some_and(|c| c.0.is_some()) {
            return true;
        }
    }
    if player.may_build(scene.host) != Some(true) || !scene.ticking(pos) {
        return true;
    }
    let mut weights = [0; 2];
    for p in around(pos) {
        let Some(sample) = scene.sample(p) else {
            return true;
        };
        weights[0] += sample.weight[0];
        weights[1] += sample.weight[1];
    }
    let Some(growth) = scene.random(|rng| Growth::new(kind.spread(weights, rng), false, rng))
    else {
        return true;
    };
    let mut next = lock().clone();
    next.blend_crystals.insert(key, Crystal(Some(growth)));
    let result = scene.host.transaction(|host, _| {
        if living.equipment(host, EquipmentSlot::MainHand).as_ref() != Some(&stack) {
            return Err(error("write"));
        }
        let spend = !creative && !reusable;
        let wear = spend && host.max_damage(stack.item()).is_some_and(|max| max > 0);
        if spend && !wear && host.max_stack_size(stack.item()).is_some_and(|n| n > 1) {
            let slot = player.selected_slot(host).ok_or_else(|| error("write"))?;
            player
                .set_inventory_slot(host, slot as u32, stack.shrink(1))
                .map_err(|_| error("write"))?;
        }
        // Breaking a tool can immediately emit an event and award a stat.
        persist(host, &next)?;
        if wear {
            let _ = living.hurt_and_break(host, EquipmentSlot::MainHand, 1);
        }
        Ok(())
    });
    if let Err(msg) = result {
        tell_error(scene.host, player.uuid(), msg);
        return true;
    }
    *lock() = next;
    scene.effect(pos, Effect::Start(growth.kind, false));
    true
}
