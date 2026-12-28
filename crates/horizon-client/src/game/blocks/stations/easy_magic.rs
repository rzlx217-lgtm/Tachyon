//! Optional local Easy Magic table. The visible book is also the reroll target.
//! An integrated client sends a button press. Only its server can spend XP.
use super::{Game, ItemStack, Station, Text, rgba};
use horizon_client::entities::Experience as PlayerXp;
use horizon_core::nbt::{JavaString, Tag};
use horizon_items::item_nbt;
use tachyon_mod_support::easy_magic::{Experience, Rules};

pub(super) const BOOK: [f32; 4] = [12.0, 14.0, 42.0, 29.0];

/// The three normal enchanting offers have button ids 0 through 2.
pub(in crate::game) const REROLL_BUTTON: i32 = 3;

/// Enchanting tables have no block inventory. Each player owns both inputs at
/// a dimension and position. Offers are derived from the current bookshelves,
/// enchantment registry and player's XP seed each time the menu opens.
pub(in crate::game) const TABLES_KEY: &str = "tachyon:easymagic_tables";

/// Ownership of one player's enchanting-table inputs while its menu is open.
/// An inactive session exists only to recover a previously saved table once.
#[derive(Clone)]
pub(in crate::game) struct TableSession {
    dimension: String,
    pos: [i32; 3],
    enabled: bool,
}

impl TableSession {
    /// Open an enabled table or a recovery-only session for a saved table.
    /// A malformed record blocks the session so it cannot be overwritten.
    pub(in crate::game) fn open(
        extra: Option<&Tag>,
        dimension: &str,
        pos: [i32; 3],
        enabled: bool,
    ) -> (Option<Self>, Option<[Option<ItemStack>; 2]>) {
        if let Some(player) = extra
            && !matches!(player, Tag::Compound(_))
        {
            return (None, None);
        }
        let key = table_key(dimension, pos);
        let saved = match extra.and_then(|player| player.get(TABLES_KEY)) {
            None => None,
            Some(Tag::Compound(tables)) => match tables.get(&key) {
                None => None,
                Some(tag) => match decode_table(tag) {
                    Some(inputs) => Some(inputs),
                    None => return (None, None),
                },
            },
            Some(_) => return (None, None),
        };
        if enabled {
            (
                Some(Self {
                    dimension: dimension.to_owned(),
                    pos,
                    enabled: true,
                }),
                saved,
            )
        } else if saved.is_some() {
            (
                Some(Self {
                    dimension: dimension.to_owned(),
                    pos,
                    enabled: false,
                }),
                saved,
            )
        } else {
            (None, None)
        }
    }

    /// Save the proposed inputs, including during disabled recovery.
    pub(in crate::game) fn save(
        &self,
        extra: &mut Option<Tag>,
        inputs: &[Option<ItemStack>; 2],
    ) -> Result<(), String> {
        store_table(extra, &self.dimension, self.pos, inputs)
    }

    /// A disconnected menu cannot retry a failed save. Remove its stale
    /// snapshot before refunding the live inputs. Leave other records intact.
    pub(in crate::game) fn clear_for_disconnect(&self, extra: &mut Option<Tag>) {
        // Only a readable record could reappear on the next open. Preserve
        // malformed data for repair, as on every other save path.
        if let Err(error) = store_table(extra, &self.dimension, self.pos, &[None, None]) {
            log::warn!("Horizon: keeping an unreadable Easy Magic record on disconnect: {error}");
        }
    }

    /// Active sessions keep ownership in player data. Recovery-only sessions
    /// clear their record before returning the inputs to the player's inventory.
    pub(in crate::game) fn close(
        &self,
        extra: &mut Option<Tag>,
        inputs: [Option<ItemStack>; 2],
    ) -> Result<Option<[Option<ItemStack>; 2]>, String> {
        if self.enabled {
            self.save(extra, &inputs)?;
            Ok(None)
        } else {
            store_table(extra, &self.dimension, self.pos, &[None, None])?;
            Ok(Some(inputs))
        }
    }
}

fn table_key(dimension: &str, [x, y, z]: [i32; 3]) -> JavaString {
    format!("{dimension}|{x},{y},{z}").as_str().into()
}

fn decode_table(tag: &Tag) -> Option<[Option<ItemStack>; 2]> {
    let Tag::List(items) = tag else { return None };
    let mut inputs = [None, None];
    for item in items {
        let Tag::Byte(index) = item.get("Slot")? else {
            return None;
        };
        let slot = inputs.get_mut(usize::try_from(*index).ok()?)?;
        // ItemStack.CODEC defaults missing or out-of-range counts to one.
        // Never silently repair a damaged player-owned record that way.
        if slot.is_some()
            || !matches!(item.get("count"), Some(Tag::Int(1..=99)))
            || (*index == 0 && item.get("count") != Some(&Tag::Int(1)))
            || !matches!(item.get("components"), None | Some(Tag::Compound(_)))
        {
            return None;
        }
        *slot = Some(item_nbt::item_from_nbt(item)?);
    }
    Some(inputs)
}

pub(in crate::game) fn load_table(
    extra: Option<&Tag>,
    dimension: &str,
    pos: [i32; 3],
) -> Option<[Option<ItemStack>; 2]> {
    let Tag::Compound(tables) = extra?.get(TABLES_KEY)? else {
        return None;
    };
    decode_table(tables.get(&table_key(dimension, pos))?)
}

/// Save the whole menu or clear the record after the last stack leaves. An
/// unreadable record is preserved so opening an empty window cannot erase it.
pub(in crate::game) fn store_table(
    extra: &mut Option<Tag>,
    dimension: &str,
    pos: [i32; 3],
    inputs: &[Option<ItemStack>; 2],
) -> Result<(), String> {
    let key = table_key(dimension, pos);
    let empty = inputs.iter().all(Option::is_none);
    if empty && extra.is_none() {
        return Ok(());
    }
    let encoded = (!empty).then(|| item_nbt::encode_items(inputs));
    if encoded
        .as_ref()
        .is_some_and(|tag| decode_table(tag).is_none())
    {
        return Err("invalid enchanting table inputs".into());
    }
    let Tag::Compound(player) = extra.get_or_insert_with(|| Tag::Compound(Default::default()))
    else {
        return Err("player record must be a compound".into());
    };
    let field = JavaString::from(TABLES_KEY);
    if empty && !player.contains_key(&field) {
        return Ok(());
    }
    let Tag::Compound(tables) = player
        .entry(field.clone())
        .or_insert_with(|| Tag::Compound(Default::default()))
    else {
        return Err("Easy Magic tables must be a compound".into());
    };
    if tables
        .get(&key)
        .is_some_and(|tag| decode_table(tag).is_none())
    {
        return Err("malformed Easy Magic table".into());
    }
    if let Some(encoded) = encoded {
        tables.insert(key, encoded);
    } else {
        tables.remove(&key);
        if tables.is_empty() {
            player.remove(&field);
        }
    }
    Ok(())
}

impl Game<'_> {
    /// Commit the proposed local inputs before publishing either side of a
    /// click or paying for an enchantment. Remote windows have no local owner.
    pub(in crate::game) fn persist_enchanting_transfer(
        &mut self,
        inputs: &[Option<ItemStack>; 2],
    ) -> bool {
        let Some(session) = self.station.as_ref().and_then(|s| s.table_session.as_ref()) else {
            return true;
        };
        if let Err(error) = session.save(&mut self.level.player_extra, inputs) {
            log::warn!("Horizon: rejected Easy Magic table change: {error}");
            return false;
        }
        true
    }

    pub(in crate::game) fn local_magic_rules(&self) -> Option<Rules> {
        if !self.has_singleplayer_server()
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
        Some(rules)
    }

    pub(super) fn reroll_book(&self) {
        if self.integrated.is_some() && self.station.as_ref().is_some_and(Station::can_reroll) {
            self.remote_station_button(REROLL_BUTTON);
        }
    }
}

// A dedicated catalyst needs a third slot, absent from this menu.
pub(in crate::game) fn reroll_enabled(rules: &Rules) -> bool {
    rules.enabled() && !rules.dedicated_catalyst()
}

/// Apply one request to the server's XP and a copy of its catalyst slot.
/// Nothing changes unless both debits succeed.
pub(in crate::game) fn charge_reroll(
    rules: &Rules,
    creative: bool,
    slot: &mut Option<ItemStack>,
    valid: bool,
    player: &mut PlayerXp,
) -> bool {
    if !reroll_enabled(rules) {
        return false;
    }
    if creative {
        return true;
    }
    let Some((count, xp)) = debit(rules, slot.as_ref(), valid, *player) else {
        return false;
    };
    if count == 0 {
        *slot = None;
    } else if let Some(stack) = slot {
        stack.count = count;
    }
    *player = xp;
    true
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
    pub(super) fn can_reroll(&self) -> bool {
        self.magic.as_ref().is_some_and(reroll_enabled)
    }

    pub(super) fn reroll_tip(&self, creative: bool) -> Option<Vec<(Text, u32)>> {
        let rules = self.magic.as_ref().filter(|r| reroll_enabled(r))?;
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
    fn tachyon_table_session_enabled_saves_and_recovery_only_clears_before_return() {
        let dim = "minecraft:overworld";
        let pos = [4, 70, -9];
        let inputs = [Some(ItemStack::new("minecraft:book", 1)), None];
        let (session, restored) = TableSession::open(None, dim, pos, true);
        assert!(restored.is_none());
        let session = session.unwrap();
        let mut extra = None;
        session.save(&mut extra, &inputs).unwrap();
        assert_eq!(load_table(extra.as_ref(), dim, pos), Some(inputs.clone()));
        assert!(session.close(&mut extra, inputs.clone()).unwrap().is_none());
        assert_eq!(load_table(extra.as_ref(), dim, pos), Some(inputs.clone()));

        let (session, restored) = TableSession::open(extra.as_ref(), dim, pos, false);
        assert_eq!(restored, Some(inputs.clone()));
        let returned = session.unwrap().close(&mut extra, inputs.clone()).unwrap();
        assert_eq!(returned, Some(inputs));
        assert!(load_table(extra.as_ref(), dim, pos).is_none());
        assert!(
            TableSession::open(extra.as_ref(), dim, pos, false)
                .0
                .is_none()
        );
    }

    #[test]
    fn recovery_snapshot_reopens_with_only_the_inputs_still_in_the_table() {
        let dim = "minecraft:overworld";
        let pos = [4, 70, -9];
        let book = ItemStack::new("minecraft:book", 1);
        let lapis = ItemStack::new("minecraft:lapis_lazuli", 2);
        let mut extra = None;
        store_table(
            &mut extra,
            dim,
            pos,
            &[Some(book.clone()), Some(lapis.clone())],
        )
        .unwrap();
        let (session, restored) = TableSession::open(extra.as_ref(), dim, pos, false);
        assert_eq!(restored, Some([Some(book), Some(lapis.clone())]));
        let remaining = [None, Some(lapis)];
        session.unwrap().save(&mut extra, &remaining).unwrap();

        let (session, restored) = TableSession::open(extra.as_ref(), dim, pos, false);
        assert_eq!(restored, Some(remaining.clone()));
        assert_eq!(
            session
                .unwrap()
                .close(&mut extra, remaining.clone())
                .unwrap(),
            Some(remaining)
        );
        assert_eq!(TableSession::open(extra.as_ref(), dim, pos, false).1, None);
    }

    #[test]
    fn tachyon_table_session_blocks_malformed_record_without_overwriting_it() {
        let dim = "minecraft:overworld";
        let pos = [1, 2, 3];
        let key = table_key(dim, pos);
        let extra = Some(Tag::compound([(
            TABLES_KEY,
            Tag::compound([(key, Tag::Int(3))]),
        )]));
        let original = extra.clone();
        let (session, restored) = TableSession::open(extra.as_ref(), dim, pos, true);
        assert!(session.is_none());
        assert!(restored.is_none());
        assert_eq!(extra, original);
    }

    #[test]
    fn tachyon_table_unencodable_transfer_preserves_last_good_snapshot() {
        let dim = "minecraft:overworld";
        let pos = [-8, 63, 23];
        let inputs = [Some(ItemStack::new("minecraft:book", 1)), None];
        let mut extra = None;
        store_table(&mut extra, dim, pos, &inputs).unwrap();
        let original = extra.clone();
        for enabled in [true, false] {
            let (session, _) = TableSession::open(extra.as_ref(), dim, pos, enabled);
            let session = session.unwrap();
            for invalid in [
                [Some(ItemStack::new("minecraft:book", 2)), None],
                [None, Some(ItemStack::new("minecraft:lapis_lazuli", 100))],
                [Some(ItemStack::new("minecraft:air", 1)), None],
            ] {
                assert!(session.save(&mut extra, &invalid).is_err());
                assert_eq!(extra, original);
                assert_eq!(load_table(extra.as_ref(), dim, pos), Some(inputs.clone()));
            }
        }
    }

    #[test]
    fn tachyon_table_damaged_player_blocks_last_withdrawal_and_recovery_refund() {
        let dim = "minecraft:overworld";
        let pos = [-8, 63, 23];
        let inputs = [Some(ItemStack::new("minecraft:book", 1)), None];
        let mut saved = None;
        store_table(&mut saved, dim, pos, &inputs).unwrap();
        for damaged in [Tag::Int(5), Tag::compound([(TABLES_KEY, Tag::Int(7))])] {
            for enabled in [true, false] {
                let mut extra = Some(damaged.clone());
                let (session, _) = TableSession::open(saved.as_ref(), dim, pos, enabled);
                let session = session.unwrap();
                assert!(session.save(&mut extra, &[None, None]).is_err());
                assert!(session.close(&mut extra, inputs.clone()).is_err());
                assert_eq!(extra.as_ref(), Some(&damaged));
                assert!(
                    TableSession::open(extra.as_ref(), dim, pos, enabled)
                        .0
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn tachyon_table_round_trip_preserves_components_and_isolates_each_location() {
        use horizon_client::save::Level;
        let mut level = Level {
            player_extra: Some(Tag::compound([("unrelated", Tag::Int(5))])),
            ..Level::default()
        };
        let pos = [-8, 63, 23];
        let overworld = "minecraft:overworld";
        let nether = "minecraft:the_nether";
        let sword = item_nbt::item_from_nbt(&Tag::compound([
            ("id", Tag::String("minecraft:diamond_sword".into())),
            ("count", Tag::Int(1)),
            (
                "components",
                Tag::compound([(
                    "minecraft:custom_data",
                    Tag::compound([("marker", Tag::Int(73))]),
                )]),
            ),
        ]))
        .unwrap();
        let inputs = [
            Some(sword),
            Some(ItemStack::new("minecraft:lapis_lazuli", 4)),
        ];
        let lapis = [None, Some(ItemStack::new("minecraft:lapis_lazuli", 2))];
        store_table(&mut level.player_extra, overworld, pos, &inputs).unwrap();
        store_table(&mut level.player_extra, nether, pos, &lapis).unwrap();
        let mut extra = Some(level.player_tag());
        assert_eq!(load_table(extra.as_ref(), overworld, pos), Some(inputs));
        assert!(load_table(extra.as_ref(), overworld, [8, 63, 23]).is_none());
        store_table(&mut extra, overworld, pos, &[None, None]).unwrap();
        assert!(load_table(extra.as_ref(), overworld, pos).is_none());
        assert_eq!(load_table(extra.as_ref(), nether, pos), Some(lapis));
        store_table(&mut extra, nether, pos, &[None, None]).unwrap();
        let player = extra.unwrap();
        assert_eq!(player.get("unrelated"), Some(&Tag::Int(5)));
        assert!(player.get(TABLES_KEY).is_none());
    }

    #[test]
    fn tachyon_table_rejects_bad_counts_and_duplicate_slots_without_replacing_saved_items() {
        let inputs = [Some(ItemStack::new("minecraft:book", 1)), None];
        let Tag::List(mut items) = item_nbt::encode_items(&inputs) else {
            unreachable!()
        };
        let book = items.pop().unwrap();
        let mut bad = book.clone();
        *bad.get_mut("count").unwrap() = Tag::Int(0);
        for damaged in [Tag::List(vec![bad]), Tag::List(vec![book.clone(), book])] {
            let mut extra = Some(Tag::compound([(
                TABLES_KEY,
                Tag::compound([(table_key("test:dim", [0; 3]), damaged)]),
            )]));
            let original = extra.clone();
            assert!(load_table(extra.as_ref(), "test:dim", [0; 3]).is_none());
            for change in [&inputs, &[None, None]] {
                assert!(store_table(&mut extra, "test:dim", [0; 3], change).is_err());
                assert_eq!(extra, original);
            }
        }
    }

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

    #[test]
    fn tachyon_reroll_one_request_charges_once_and_retains_the_last_lapis_on_failure() {
        let rules = Rules::default();
        let mut slot = Some(ItemStack::new("minecraft:lapis_lazuli", 2));
        let mut xp = PlayerXp {
            level: 1,
            total: 7,
            ..Default::default()
        };
        assert!(charge_reroll(&rules, false, &mut slot, true, &mut xp));
        assert_eq!(
            (slot.as_ref().unwrap().count, xp.total, xp.level),
            (1, 2, 0)
        );
        assert!(!charge_reroll(&rules, false, &mut slot, true, &mut xp));
        assert_eq!(
            (slot.as_ref().unwrap().count, xp.total, xp.level),
            (1, 2, 0)
        );
        assert!(charge_reroll(&rules, true, &mut slot, true, &mut xp));
        assert_eq!((slot.as_ref().unwrap().count, xp.total), (1, 2));
    }

    #[test]
    fn tachyon_reroll_hidden_and_refused_when_disabled_or_using_a_third_slot() {
        let mut table = Station::new(super::super::Kind::Enchanting, [0; 3]);
        assert!(!table.can_reroll());
        for text in [
            "reroll_enchantments=false",
            "dedicated_reroll_catalyst=true",
        ] {
            let rules = Rules::from_toml(text).unwrap();
            table.magic = Some(rules);
            assert!(!table.can_reroll());
            assert!(table.reroll_tip(false).is_none());
            assert!(!charge_reroll(
                &rules,
                true,
                &mut None,
                false,
                &mut PlayerXp::default()
            ));
        }
        table.magic = Some(Rules::default());
        assert!(table.can_reroll());
        assert!(table.reroll_tip(false).is_some());
    }
}
