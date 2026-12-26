//! Dropped-item conversions run at the end of `ItemEntity.tick`, after merge
//! and despawn. Keeping the timer on the stack lets pickup pause the conversion.
use super::ItemEntity;
use crate::items::{ItemStack, Items};
use crate::save::{item_from_nbt, item_to_nbt, number, text};
use horizon_core::nbt::{Tag, clone_tag};

const CONVERTER: &str = "aeronautics:converter";
const CLOUD_SKIPPER: &str = "aeronautics:music_disc_cloud_skipper";
const TRANSFORM_SOUND: &str = "aeronautics:item.cloud_skipper_transform";

pub struct ItemConversion {
    pub sound: Option<String>,
    pub particle: Option<String>,
}

fn eligible(items: &Items, id: &str) -> bool {
    // NeoForge supplies vanilla's entries in #c:music_discs. Horizon can
    // load the mod tag alone, so include the registered vanilla discs here.
    id != CLOUD_SKIPPER
        && (items.item_in_tag("aeronautics:converts_to_cloud_skipper", id)
            || items.item_in_tag("c:music_discs", id)
            || (id.starts_with("minecraft:music_disc_")
                && items
                    .get(id)
                    .is_some_and(|info| info.jukebox_song.is_some())))
}

impl ItemEntity {
    /// A running converter keeps counting down outside the original dimension
    /// and height band. At zero the target stack replaces all old components.
    pub fn tick_aeronautics_converter(
        &mut self,
        items: &Items,
        overworld: bool,
    ) -> Option<ItemConversion> {
        if self.stack.count == 0 {
            return None;
        }
        if let Some(component) = self.stack.data().and_then(|data| data.other(CONVERTER)) {
            let ticks = i32::try_from(number(component.get("ticks"))?).ok()?;
            let target = component.get("item")?;
            if ticks > 0 {
                let mut next = clone_tag(component);
                *next.get_mut("ticks")? = Tag::Int(ticks - 1);
                self.stack.data_mut().set_other(CONVERTER, Some(next));
                return None;
            }
            let mut converted = item_from_nbt(target)?;
            items.get(&converted.item)?;
            converted.count = self.stack.count;
            if converted
                .data()
                .is_some_and(|data| data.other(CONVERTER).is_some())
            {
                converted.data_mut().set_other(CONVERTER, None);
                converted.tidy();
            }
            let effects = ItemConversion {
                sound: text(component.get("sound")),
                particle: text(component.get("particle")),
            };
            self.stack = converted;
            self.needs_sync = true;
            return Some(effects);
        }
        if !overworld
            || !(192.0..=196.0).contains(&self.position.y)
            || !eligible(items, &self.stack.item)
        {
            return None;
        }
        items.get(CLOUD_SKIPPER)?;
        let converter = Tag::compound([
            ("item", item_to_nbt(&ItemStack::new(CLOUD_SKIPPER, 1))),
            ("ticks", Tag::Int(60)),
            ("sound", Tag::String(TRANSFORM_SOUND.into())),
            ("particle", Tag::String("minecraft:white_smoke".into())),
        ]);
        let data = self.stack.data_mut();
        data.set_other("!aeronautics:converter", None);
        data.set_other("!aeronautics:levitating", None);
        data.set_other(CONVERTER, Some(converter));
        data.set_other(
            "aeronautics:levitating",
            Some(Tag::Compound(Default::default())),
        );
        self.velocity = self.velocity.scale(0.5);
        self.needs_sync = true;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::honey_slide_tests::falling_item;
    use crate::items::ItemInfo;

    fn discs() -> Items {
        let mut items = Items::empty();
        for id in [CLOUD_SKIPPER, "minecraft:music_disc_cat", "test:record"] {
            items.items.insert(
                id.into(),
                ItemInfo {
                    id: id.into(),
                    jukebox_song: Some("test:song".into()),
                    ..Default::default()
                },
            );
        }
        items.item_tags.insert(
            "c:music_discs".into(),
            [CLOUD_SKIPPER.into(), "test:record".into()].into(),
        );
        items
    }

    #[test]
    fn cloud_skipper_requires_a_disc_and_the_inclusive_overworld_height_band() {
        let items = discs();
        for (disc, y, overworld, starts) in [
            ("minecraft:music_disc_cat", 192.0, true, true),
            ("test:record", 196.0, true, true),
            ("test:record", 191.9999, true, false),
            ("test:record", 196.0001, true, false),
            ("test:record", 194.0, false, false),
            (CLOUD_SKIPPER, 193.0, true, false),
            ("minecraft:stone", 193.0, true, false),
        ] {
            let mut drop = falling_item(0., y, 0., 1., 0.5, -0.5);
            drop.stack = ItemStack::new(disc, 1);
            let velocity = drop.velocity;
            assert!(drop.tick_aeronautics_converter(&items, overworld).is_none());
            assert_eq!(
                drop.stack
                    .data()
                    .is_some_and(|d| d.other(CONVERTER).is_some()),
                starts,
                "{disc} at {y}"
            );
            assert_eq!(
                drop.velocity,
                velocity.scale(if starts { 0.5 } else { 1.0 })
            );
        }
    }

    #[test]
    fn cloud_skipper_survives_save_and_preserves_count_then_fires_once_after_sixty_ticks() {
        let items = discs();
        let mut drop = falling_item(0., 193., 0., 1., 0.5, -0.5);
        drop.stack = ItemStack::new("test:record", 3);
        assert!(drop.tick_aeronautics_converter(&items, true).is_none());
        let velocity = drop.velocity;
        for remaining in (0..60).rev() {
            if remaining == 50 {
                drop.stack = item_from_nbt(&item_to_nbt(&drop.stack)).unwrap();
                drop.position.y = 70.;
            }
            assert!(
                drop.tick_aeronautics_converter(&items, remaining > 50)
                    .is_none()
            );
            assert_eq!(drop.velocity, velocity);
            let data = drop.stack.data().unwrap();
            assert!(data.other("aeronautics:levitating").is_some());
            assert_eq!(
                data.other(CONVERTER).unwrap().get("ticks"),
                Some(&Tag::Int(remaining))
            );
        }
        let effects = drop.tick_aeronautics_converter(&items, false).unwrap();
        assert_eq!(effects.sound.as_deref(), Some(TRANSFORM_SOUND));
        assert_eq!(effects.particle.as_deref(), Some("minecraft:white_smoke"));
        assert!(drop.stack.matches(&ItemStack::new(CLOUD_SKIPPER, 3)));
        drop.position.y = 193.;
        assert!(drop.tick_aeronautics_converter(&items, true).is_none());
        assert!(drop.stack.data().is_none());
    }
}
