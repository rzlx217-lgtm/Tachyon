//! Optional local Easy Magic table. The visible book is also the reroll target.
//! Remote tables are server owned and keep vanilla menu button ids.
use super::{Game, ItemStack, Station, Text, rgba};
use horizon_client::entities::Experience as PlayerXp;
use horizon_core::random::RandomSource;
use tachyon_mod_support::easy_magic::{Experience, Rules};

pub(super) const BOOK: [f32; 4] = [12.0, 14.0, 42.0, 29.0];

impl Game<'_> {
    pub(super) fn local_reroll_rules(&self) -> Option<Rules> {
        if self.remote.is_some()
            || !self.mods.selected.iter().any(|p| {
                let m = &p.package.manifest;
                m.id == "easymagic" && m.version == "21.1.4"
            })
        {
            return None;
        }
        let inventory =
            horizon_mod_package::enabled::EnabledMods::read(&self.options.resources).ok()?;
        if !inventory.server_ids().any(|id| id == "easymagic") {
            return None;
        }
        let path = Self::game_dir().join("config/easymagic-server.toml");
        let rules = match std::fs::File::open(&path) {
            Ok(file) => {
                use std::io::Read;
                let mut text = String::new();
                let size = file.take(65537).read_to_string(&mut text).ok()?;
                if size > 65536 {
                    return None;
                }
                Rules::from_toml(&text).ok()?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Rules::default(),
            Err(_) => return None,
        };
        // A dedicated catalyst needs a third slot, absent from this menu.
        (rules.enabled() && !rules.dedicated_catalyst()).then_some(rules)
    }

    pub(super) fn reroll_book(&mut self) {
        if self.remote.is_some() {
            return;
        }
        let Some(s) = self.station.as_ref() else {
            return;
        };
        let Some(rules) = &s.reroll else { return };
        if s.inputs[0].is_none() || !s.offers.costs.iter().any(|cost| *cost > 0) {
            return;
        }
        let payment = if self.creative {
            None
        } else {
            let slot = s.inputs[1].as_ref();
            let valid = slot.is_some_and(|item| {
                self.items()
                    .item_in_tag("easymagic:enchanting_catalysts", &item.item)
            });
            let Some(payment) = debit(rules, slot, valid, self.experience) else {
                return;
            };
            Some(payment)
        };
        let pos = s.pos;
        let old_level = self.experience.level;
        if let Some((count, xp)) = payment {
            let s = self.station.as_mut().expect("open local table");
            if count == 0 {
                s.inputs[1] = None;
            } else if let Some(item) = &mut s.inputs[1] {
                item.count = count;
            }
            self.experience = xp;
        }
        self.level.xp_seed = self.world.random.next_int();
        self.station_changed();
        self.native_player_level_changed(old_level);
        self.play_at("minecraft:block.enchantment_table.use", pos, 1.0, 1.0);
    }
}

// The historical total does not fall when the player spends levels. Count
// spendable points from the bar and the levels crossed by this payment.
fn debit(
    rules: &Rules,
    slot: Option<&ItemStack>,
    valid: bool,
    mut player: PlayerXp,
) -> Option<(u32, PlayerXp)> {
    let mut count = slot.map_or(0, |s| s.count);
    match rules.reroll_cost().1 {
        Experience::Levels(_) => {
            let mut xp = Experience::Levels(player.level.try_into().ok()?);
            rules.pay(valid, &mut count, &mut xp).ok()?;
            let Experience::Levels(left) = xp else {
                return None;
            };
            player.level = left as i32;
        }
        Experience::Points(cost) => {
            let needed = PlayerXp::needed(player.level);
            if needed <= 0 || !(0.0..1.0).contains(&player.progress) {
                return None;
            }
            let mut points = (player.progress * needed as f32).round() as u32;
            while points < cost && player.level > 0 {
                player.level -= 1;
                let step = PlayerXp::needed(player.level);
                if step <= 0 {
                    return None;
                }
                points = points.checked_add(step as u32)?;
            }
            let mut xp = Experience::Points(points);
            rules.pay(valid, &mut count, &mut xp).ok()?;
            let Experience::Points(left) = xp else {
                return None;
            };
            if cost > 0 {
                player.progress = left as f32 / PlayerXp::needed(player.level) as f32;
                player.total = player.total.saturating_sub(cost as i32).max(0);
            }
        }
    }
    Some((count, player))
}

impl Station {
    pub(super) fn reroll_tip(&self, creative: bool) -> Option<Vec<(Text, u32)>> {
        let rules = self.reroll.as_ref()?;
        let (lapis, cost) = rules.reroll_cost();
        let mut tip = vec![(Text::translate("container.enchant.reroll", &[]), u32::MAX)];
        let color = rgba(170, 170, 170, 255);
        if !creative && lapis > 0 {
            let key = if lapis == 1 {
                "container.enchant.lapis.one"
            } else {
                "container.enchant.lapis.many"
            };
            tip.push((Text::tr(key, &[&lapis]), color));
        }
        let (n, key) = match cost {
            Experience::Points(1) => (1, "container.enchant.experience.one"),
            Experience::Points(n) => (n, "container.enchant.experience.many"),
            Experience::Levels(1) => (1, "container.enchant.level.one"),
            Experience::Levels(n) => (n, "container.enchant.level.many"),
        };
        if !creative && n > 0 {
            tip.push((Text::tr(key, &[&n]), color));
        }
        Some(tip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tachyon_reroll_spends_across_levels_and_rejects_unpayable_costs() {
        let rules = Rules::default();
        let lapis = ItemStack::new("minecraft:lapis_lazuli", 1);
        let xp = PlayerXp {
            level: 1,
            total: 7,
            ..Default::default()
        };
        let (count, left) = debit(&rules, Some(&lapis), true, xp).unwrap();
        assert_eq!((count, left.level, left.total), (0, 0, 2));
        assert!((left.progress - 2.0 / 7.0).abs() < 0.0001);
        assert!(debit(&rules, Some(&lapis), true, left).is_none());
        assert!(debit(&rules, Some(&lapis), false, xp).is_none());
        assert!(debit(&rules, None, false, xp).is_none());
        let levels = Rules::from_toml(
            "rerolling_takes_enchantment_levels=true\nreroll_experience_points_cost=1",
        )
        .unwrap();
        let (_, after) = debit(&levels, Some(&lapis), true, xp).unwrap();
        assert_eq!((after.level, after.total), (0, 7));
        assert!(debit(&rules, Some(&lapis), true, after).is_none());
    }
}
