use super::*;

pub(super) fn title(id: &str) -> String {
    id.split('_')
        .map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map(|c| format!("{}{rest}", c.to_ascii_uppercase(), rest = chars.as_str()))
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn stack_size(id: &str) -> Option<u8> {
    Some(match id {
        "aviator_cap" | "aviator_jacket" | "ballooneers_hat" | "headphones"
        | "leather_earmuffs" | "scarf" | "long_fall_boots" | "rangefinder" | "paint_brush"
        | "eyedropper" | "spray_can" | "ratchet_wrench" | "music_disc_lift"
        | "music_disc_takeoff" => 1,
        "flex_wire" | "mechanical_wire" | "piano_wire" => 32,
        "landing_gear"
        | "stiff_landing_gear"
        | "biplane_wheel"
        | "tailwheel"
        | "big_tailwheel"
        | "steerable_tailwheel"
        | "tailskid"
        | "control_column"
        | "floor_yoke"
        | "rudder_pedals"
        | "yoke"
        | "throttle_lever"
        | "gear_lever"
        | "cockpit_switch"
        | "brake_latch"
        | "airspeed_indicator"
        | "altimeter"
        | "angle_of_attack_indicator"
        | "artificial_horizon"
        | "cockpit_clock"
        | "compass"
        | "g_meter"
        | "tachometer"
        | "turn_and_slip_indicator"
        | "vertical_speed_indicator" => 16,
        _ if id.ends_with("_propeller_blade") || id.ends_with("_gauge") => 16,
        _ => return None,
    })
}

fn item(id: &str) -> Value {
    let mut entry = json!({"template":"minecraft:iron_ingot"});
    if let Some(size) = stack_size(id) {
        entry["max_stack_size"] = json!(size);
    }
    match id {
        "castor_beans" => entry["block"] = json!("create_aviate:castor_plant"),
        "redstone_starter" => entry["block"] = json!("create_aviate:redstone_motor"),
        "music_disc_lift" | "music_disc_takeoff" => {
            entry["template"] = json!("minecraft:music_disc_cat");
            entry["rarity"] = json!("rare");
            entry["components"]["minecraft:jukebox_playable"] = json!(format!(
                "create_aviate:{}",
                id.trim_start_matches("music_disc_")
            ));
        }
        "aviator_cap" | "ballooneers_hat" | "headphones" | "leather_earmuffs" | "scarf"
        | "aviator_jacket" | "long_fall_boots" => {
            let slot = match id {
                "long_fall_boots" => "feet",
                "aviator_jacket" | "scarf" => "chest",
                _ => "head",
            };
            entry["components"]["minecraft:equippable"] =
                json!({"slot":slot,"equip_sound":"minecraft:item.armor.equip_leather"});
        }
        _ => {}
    }
    entry
}

fn visible(id: &str) -> bool {
    !id.starts_with("aircraft_")
        && !id.ends_with("paper_envelope")
        && !matches!(
            id,
            "skywriter"
                | "skywriter_nozzle"
                | "cargo_parachute"
                | "tanker_saddle"
                | "universal_magazine"
        )
}

pub(super) fn declare(
    dir: &Path,
    blocks: &BTreeSet<String>,
    lang: &mut Value,
) -> Result<BTreeSet<String>, String> {
    let root = dir.join(DATA).join("horizon");
    let mut items = BTreeSet::new();
    lang["item.create_aviate.redstone_starter"] =
        lang["block.create_aviate.redstone_motor"].clone();
    for id in ids(&dir.join(ASSETS).join("models/item"))? {
        if !blocks.contains(&id) {
            if !lang[format!("item.create_aviate.{id}")].is_string() {
                continue;
            }
            if !id
                .strip_suffix("_bucket")
                .is_some_and(|fluid| FLUIDS.contains(&fluid))
            {
                write(&root.join(format!("item/{id}.json")), &item(&id))?;
            }
        }
        items.insert(id);
    }
    write(
        &root.join("mob_effect/frozen_solid.json"),
        &json!({"category":"harmful","color":11066608}),
    )?;
    let tab = items
        .iter()
        .filter(|id| visible(id))
        .map(|id| format!("create_aviate:{id}"))
        .collect::<Vec<_>>();
    write(
        &root.join("creative_tab/main.json"),
        &json!({"title":lang["itemGroup.create_aviate.main"],"icon":"create_aviate:pilot_seat","items":tab}),
    )?;
    Ok(items)
}
