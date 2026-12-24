//! SkilletItem stores one ingredient on the tool, including its full component patch.
//! Only the server moves stacks. Both views sample the same game-time timestamp.
use super::{ItemStack, Tag, item_from_nbt, item_to_nbt};

pub const ITEM: &str = "farmersdelight:skillet";
pub const FLIP_CHANNEL: &str = "farmersdelight:flip_skillet";
const INGREDIENT: &str = "farmersdelight:skillet_ingredient";
const TIME: &str = "farmersdelight:cooking_time_length";
const START: &str = "farmersdelight:skillet_flip_timestamp";
const TURNED: &str = "farmersdelight:skillet_flipped";
pub const COMPONENTS: [&str; 4] = [INGREDIENT, TIME, START, TURNED];

fn component<'a>(stack: &'a ItemStack, name: &str) -> Option<&'a Tag> {
    if stack.item.as_ref() != ITEM || stack.count != 1 {
        return None;
    }
    stack.data()?.other(name)
}

pub fn cooking_changed(old: &ItemStack, new: &ItemStack) -> bool {
    old.item == new.item
        && new.item.as_ref() == ITEM
        && [INGREDIENT, TIME, START]
            .iter()
            .any(|key| component(old, key) != component(new, key))
}

pub fn ingredient(stack: &ItemStack) -> Option<ItemStack> {
    let tag = component(stack, INGREDIENT)?;
    // The generic loader falls back to one on overflow. Check the wrapper first.
    if let Some(n) = tag.get("count").or_else(|| tag.get("Count"))
        && crate::save::number(Some(n)) != Some(1)
    {
        return None;
    }
    let raw = item_from_nbt(tag)?;
    (raw.count == 1).then_some(raw)
}

pub fn duration(stack: &ItemStack) -> Option<i32> {
    let Tag::Int(time) = component(stack, TIME)? else {
        return None;
    };
    Some(mod_farmers_delight::skillet_ticks(
        u32::try_from(*time).ok()?,
        stack.enchantment_level("minecraft:fire_aspect"),
    ) as i32)
}

pub fn bar(stack: &ItemStack, remaining: i32) -> Option<(i32, u32)> {
    let duration = duration(stack)?;
    let width = 13. - remaining.clamp(0, duration) as f32 * 13. / duration as f32;
    Some((width.round() as i32, 0xffff8b4f))
}

/// Returns the updated tool and remaining input together so the caller can
/// commit both only after the Start hook accepts the use.
pub fn load(pan: &ItemStack, raw: &ItemStack, time: u32) -> Option<(ItemStack, Option<ItemStack>)> {
    if pan.item.as_ref() != ITEM
        || pan.count != 1
        || component(pan, INGREDIENT).is_some()
        || raw.count == 0
    {
        return None;
    }
    let time = i32::try_from(time).ok()?;
    let mut pan = pan.clone();
    let mut unit = raw.clone();
    unit.count = 1;
    let data = pan.data_mut();
    data.set_other(INGREDIENT, Some(item_to_nbt(&unit)));
    data.set_other(TIME, Some(Tag::Int(time)));
    data.set_other(START, None);
    data.set_other(TURNED, None);
    let mut rest = raw.clone();
    rest.count -= 1;
    Some((pan, (rest.count > 0).then_some(rest)))
}

pub fn take(stack: &mut ItemStack) -> Option<ItemStack> {
    let raw = ingredient(stack)?;
    for key in COMPONENTS {
        stack.data_mut().set_other(key, None);
    }
    stack.tidy();
    Some(raw)
}

pub fn elapsed(stack: &ItemStack, now: i64) -> Option<i64> {
    let Tag::Long(start) = component(stack, START)? else {
        return None;
    };
    Some(now.saturating_sub(*start))
}

pub fn flipped(stack: &ItemStack) -> bool {
    matches!(component(stack, TURNED), Some(Tag::Byte(1)))
}

pub fn flip(stack: &mut ItemStack, now: i64) {
    if component(stack, START).is_none() && ingredient(stack).is_some() {
        stack.data_mut().set_other(START, Some(Tag::Long(now)));
    }
}

pub fn advance(stack: &mut ItemStack, now: i64) {
    if elapsed(stack, now).is_some_and(|ticks| ticks > mod_farmers_delight::FLIP_TICKS) {
        let turned = !flipped(stack);
        let data = stack.data_mut();
        data.set_other(START, None);
        data.set_other(TURNED, Some(Tag::Byte(i8::from(turned))));
    }
}

/// Keep an opaque, single-unit snapshot for non-default stacks. The station
/// count is authoritative after each cooking cycle, including after a reload.
pub fn snapshot(stack: &ItemStack) -> Option<String> {
    if stack.damage == 0 && stack.extra.is_none() {
        return None;
    }
    let mut unit = stack.clone();
    unit.count = 1;
    Some(crate::snbt::to_snbt(&item_to_nbt(&unit)))
}

pub fn restore(id: &str, count: u32, snapshot: Option<&str>) -> ItemStack {
    let mut stack = snapshot
        .and_then(|s| crate::command::snbt::parse_fully(s).ok())
        .and_then(|tag| item_from_nbt(&tag))
        .filter(|s| s.item.as_ref() == id && s.count == 1)
        .unwrap_or_else(|| ItemStack::new(id, 1));
    stack.count = count;
    stack
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skillet_stores_one_named_ingredient_and_returns_it_once_after_reload() {
        let mut pan = ItemStack::new(ITEM, 1);
        pan.damage = 8;
        let mut raw = ItemStack::new("minecraft:beef", 2);
        raw.data_mut().custom_name = Some(Tag::String("Brisket".into()));
        let (mut loaded, rest) = load(&pan, &raw, 600).unwrap();
        raw.count = 1;
        assert_eq!(rest, Some(raw.clone()));
        assert!(load(&loaded, &raw, 600).is_none());
        assert!(load(&pan, &raw, 600).unwrap().1.is_none());
        assert_eq!(bar(&loaded, 60), Some((7, 0xffff8b4f)));
        flip(&mut loaded, 200);
        let mut back = item_from_nbt(&item_to_nbt(&loaded)).unwrap();
        flip(&mut back, 206);
        advance(&mut back, 212);
        assert_eq!(elapsed(&back, 212), Some(12));
        assert!(!flipped(&back));
        advance(&mut back, 213);
        assert!(flipped(&back));
        assert_eq!(elapsed(&back, 213), None);
        flip(&mut back, 214);
        advance(&mut back, 227);
        assert!(!flipped(&back));
        assert_eq!(take(&mut back), Some(raw));
        assert_eq!(take(&mut back), None);
        assert_eq!(back, pan);
    }
    #[test]
    fn skillet_rejects_invalid_wrapped_counts() {
        for n in [-1, 0, 2, 999] {
            let mut pan = ItemStack::new(ITEM, 1);
            let tag = Tag::compound([
                ("id", Tag::String("minecraft:beef".into())),
                ("count", Tag::Int(n)),
            ]);
            pan.data_mut().set_other(INGREDIENT, Some(tag));
            assert!(take(&mut pan).is_none());
        }
    }

    #[test]
    fn skillet_snapshot_preserves_tool_and_only_returns_uncooked_units() {
        let mut pan = ItemStack::new(ITEM, 1);
        pan.damage = 17;
        pan.data_mut().custom_name = Some(Tag::String("Pantry".into()));
        let saved = snapshot(&pan);
        assert_eq!(restore(ITEM, 1, saved.as_deref()), pan);
        let mut raw = ItemStack::new("minecraft:beef", 5);
        raw.data_mut().custom_name = Some(Tag::String("Dinner".into()));
        let saved = snapshot(&raw);
        raw.count = 3;
        assert_eq!(restore("minecraft:beef", 3, saved.as_deref()), raw);
        assert_eq!(restore(ITEM, 1, saved.as_deref()), ItemStack::new(ITEM, 1));
    }
}
