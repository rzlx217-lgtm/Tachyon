//! Create's placement helpers (PoleHelper, CogwheelBlockItem's
//! SmallCogHelper/LargeCogHelper/DiagonalCogHelper; MIT,
//! THIRD_PARTY_NOTICES.md) on the ported create:* blocks, after Kinetics for
//! Horizon's assist (sakurartro, MIT). A shaft in hand aimed at a shaft
//! goes at the free end of its row. The mod-create client alone draws the
//! placement ghost and indicator for the offered shaft or cogwheel.
use super::water_wheel::replaceable;
use horizon_client::items::ItemStack;
use horizon_core::{
    geometry::{Direction, Vec3},
    position::BlockPos,
};
use horizon_world::{level::PlaceContext, registry::BlockStateId};

pub(super) const SHAFT: &str = "create:shaft";
const COG: &str = "create:cogwheel";
const LARGE_COG: &str = "create:large_cogwheel";
/// How far along a row the helper reaches (Create's `placementAssistRange`).
const RANGE: i32 = 12;
/// How near the aimed block must be.
const REACH: f32 = 6.0;

/// 0, 1, 2 for the axis `x`, `y`, `z`.
fn axis_index(axis: &str) -> Option<usize> {
    ["x", "y", "z"].iter().position(|a| *a == axis)
}

/// `PoleHelper.getOffset`: the free cell along `axis` past the shafts in a
/// row from `pos`, on the side the hit is nearer to (else the other).
fn pole_target(
    axis: usize,
    pos: [i32; 3],
    hit: [f64; 3],
    is_pole: impl Fn([i32; 3]) -> bool,
    free: impl Fn([i32; 3]) -> bool,
) -> Option<[i32; 3]> {
    let at = |dir: i32, n: i32| {
        let mut p = pos;
        p[axis] += dir * n;
        p
    };
    let distance = |dir: i32| {
        let c = at(dir, 1);
        (0..3)
            .map(|i| (f64::from(c[i]) + 0.5 - hit[i]).powi(2))
            .sum::<f64>()
    };
    let mut dirs = [1, -1];
    dirs.sort_by(|a, b| distance(*a).total_cmp(&distance(*b)));
    for dir in dirs {
        let mut poles = 0;
        while poles < RANGE && is_pole(at(dir, poles + 1)) {
            poles += 1;
        }
        if poles < RANGE && free(at(dir, poles + 1)) {
            return Some(at(dir, poles + 1));
        }
    }
    None
}

/// What the cog rules know of a cell.
#[derive(Clone, Copy, Default)]
struct Cell {
    /// `Some(large)` for a cogwheel.
    cog: Option<bool>,
    axis: Option<usize>,
    free: bool,
}

/// `Some(true)` for a large cogwheel (bare or cased), `Some(false)` a small one.
fn cog_kind(block: &str) -> Option<bool> {
    match block.strip_prefix("create:")? {
        "cogwheel" | "andesite_encased_cogwheel" | "brass_encased_cogwheel" => Some(false),
        "large_cogwheel" | "andesite_encased_large_cogwheel" | "brass_encased_large_cogwheel" => {
            Some(true)
        }
        _ => None,
    }
}

/// Axis and sign, in `Direction.values()` order.
type Dir = (usize, i32);
const DIRECTIONS: [Dir; 6] = [(1, -1), (1, 1), (2, -1), (2, 1), (0, -1), (0, 1)];

/// `IPlacementHelper.orderedByDistance`: the kept directions, nearest the hit first.
fn ordered(pos: [i32; 3], hit: [f64; 3], keep: impl Fn(Dir) -> bool) -> Vec<Dir> {
    let off: [f64; 3] = std::array::from_fn(|i| hit[i] - (f64::from(pos[i]) + 0.5));
    let dist = |d: Dir| {
        (0..3)
            .map(|i| (if i == d.0 { f64::from(d.1) } else { 0.0 } - off[i]).powi(2))
            .sum::<f64>()
    };
    let mut v: Vec<Dir> = DIRECTIONS.into_iter().filter(|d| keep(*d)).collect();
    v.sort_by(|a, b| dist(*a).total_cmp(&dist(*b)));
    v
}

fn step(p: [i32; 3], d: Dir) -> [i32; 3] {
    let mut q = p;
    q[d.0] += d.1;
    q
}

/// `CogWheelBlock.isValidCogwheelPosition`.
fn cog_position_ok(
    large: bool,
    cell: [i32; 3],
    axis: usize,
    info: &impl Fn([i32; 3]) -> Cell,
) -> bool {
    DIRECTIONS.into_iter().filter(|d| d.0 != axis).all(|d| {
        let n = info(step(cell, d));
        n.axis == Some(d.0) || !(n.cog == Some(true) || (large && n.cog == Some(false)))
    })
}

/// The cell and axis for a cog of size `hand_large` aimed at the cog at
/// `pos`; nothing when the hit is on its shaft.
fn cog_target(
    hand_large: bool,
    pos: [i32; 3],
    hit: [f64; 3],
    info: impl Fn([i32; 3]) -> Cell,
) -> Option<([i32; 3], usize)> {
    let here = info(pos);
    let (aimed_large, axis) = (here.cog?, here.axis?);
    let on_shaft = (0..3).filter(|i| *i != axis).all(|i| {
        let l = hit[i] - hit[i].floor();
        (5.0 / 16.0 - 0.001..=11.0 / 16.0 + 0.001).contains(&l)
    });
    if on_shaft {
        return None;
    }
    if hand_large != aimed_large {
        let closest = *ordered(pos, hit, |d| d.0 != axis).first()?;
        return ordered(pos, hit, |d| d.0 != axis && d.0 != closest.0)
            .into_iter()
            .find_map(|d| {
                let cell = step(step(pos, d), closest);
                (info(cell).free && cog_position_ok(aimed_large, cell, axis, &info))
                    .then_some((cell, axis))
            });
    }
    if !hand_large {
        return ordered(pos, hit, |d| d.0 != axis)
            .into_iter()
            .find_map(|d| {
                let cell = step(pos, d);
                (cog_position_ok(false, cell, axis, &info) && info(cell).free)
                    .then_some((cell, axis))
            });
    }
    let side = *ordered(pos, hit, |d| d.0 == axis).first()?;
    ordered(pos, hit, |d| d.0 != axis)
        .into_iter()
        .find_map(|d| {
            let cell = step(step(pos, d), side);
            (cog_position_ok(true, cell, d.0, &info) && info(cell).free).then_some((cell, d.0))
        })
}

/// What the helper offers for placement.
struct Offer {
    pos: [i32; 3],
    cell: [i32; 3],
    axis: usize,
}

impl super::super::Game<'_> {
    fn tachyon_assist_offer(&self, item: &str) -> Option<Offer> {
        let hand_cog = match item {
            COG => Some(false),
            LARGE_COG => Some(true),
            SHAFT => None,
            _ => return None,
        };
        let (distance, hit) = self.view_hit()?;
        if distance > REACH {
            return None;
        }
        let pos = [hit.block_x, hit.block_y, hit.block_z];
        let point = [hit.x, hit.y, hit.z];
        let free = |p: [i32; 3]| {
            replaceable(
                &self.native_block(p),
                self.native_block_property(p, "layers").as_deref(),
            )
        };
        if let Some(large) = hand_cog {
            let info = |p: [i32; 3]| Cell {
                cog: cog_kind(&self.native_block(p)),
                axis: self
                    .native_block_property(p, "axis")
                    .and_then(|a| axis_index(&a)),
                free: free(p),
            };
            let (cell, axis) = cog_target(large, pos, point, info)?;
            return Some(Offer { pos, cell, axis });
        }
        if self.native_block(pos) != SHAFT {
            return None;
        }
        let axis_name = self.native_block_property(pos, "axis")?;
        let axis = axis_index(&axis_name)?;
        let is_pole = |p: [i32; 3]| {
            self.native_block(p) == SHAFT
                && self.native_block_property(p, "axis").as_deref() == Some(axis_name.as_str())
        };
        let cell = pole_target(axis, pos, point, is_pole, free)?;
        Some(Offer { pos, cell, axis })
    }

    /// Computes and validates the assist placement (resolving `BlockItem -> block`,
    /// `state_for_placement`, `waterlogged`, `can_survive`, `is_unobstructed`).
    pub(super) fn tachyon_assist_plan(
        &mut self,
        stack: &ItemStack,
        pos: [i32; 3],
    ) -> Option<(PlaceContext, BlockPos, BlockStateId, &'static str)> {
        if !self.may_build() || self.block_action_restricted(pos) {
            return None;
        }
        let item = stack.item.to_string();
        let offer = self.tachyon_assist_offer(&item)?;
        // The ray is the local player's: a click it doesn't agree with places as usual.
        if offer.pos != pos || self.block_action_restricted(offer.cell) {
            return None;
        }
        let axis_name = ["x", "y", "z"][offer.axis];
        let face = [Direction::East, Direction::Up, Direction::South][offer.axis];
        let clicked_pos = BlockPos::new(offer.cell[0], offer.cell[1], offer.cell[2]);
        let ctx = PlaceContext {
            clicked_pos,
            face,
            hit: Vec3::new(
                f64::from(offer.cell[0]) + 0.5,
                f64::from(offer.cell[1]) + 0.5,
                f64::from(offer.cell[2]) + 0.5,
            ),
            inside: false,
            yaw: self.yaw,
            pitch: self.pitch,
            sneaking: self.tachyon_sneaking(),
            item,
            can_use_game_master_blocks: self.can_use_game_master_blocks(),
        };
        let (placed_pos, state, _) = self.tachyon_validated_block_state(&ctx, Some(axis_name))?;
        Some((ctx, placed_pos, state, axis_name))
    }

    /// A shaft or cogwheel used on its kind goes where the helper shows.
    pub(in crate::game) fn tachyon_assist_use(
        &mut self,
        stack: &ItemStack,
        pos: [i32; 3],
        claimed: &mut bool,
    ) {
        if *claimed {
            return;
        }
        let Some((ctx, _, _, axis_name)) = self.tachyon_assist_plan(stack, pos) else {
            return;
        };
        if self.player_place_canceled(&ctx) {
            self.use_failed = true;
            *claimed = true;
            return;
        }
        let Some((placed_pos, placed_state)) =
            self.tachyon_place_validated_block(&ctx, Some(axis_name))
        else {
            return;
        };
        let target = [placed_pos.x, placed_pos.y, placed_pos.z];
        let _state = self
            .apply_item_block_state(target, placed_state, stack)
            .unwrap_or(placed_state);
        if self
            .world
            .block_entities
            .get(&(target[0], target[1], target[2]))
            .is_some()
        {
            self.apply_placed_item(target, stack, self.can_use_game_master_blocks());
        }
        self.award_stat("used", &stack.item, 1);
        self.trigger_block("minecraft:placed_block", target, stack);
        let placer = self.native_acting_player();
        self.block_item_placed(stack, placer, placed_pos, &ctx);
        if self.held().is_some_and(|h| &*h.item == &*stack.item) {
            self.consume_held();
        } else if !self.creative {
            self.native_take_items(&stack.item, 1);
        }
        *claimed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shaft_goes_past_its_row_on_the_nearer_side() {
        let free = |_| true;
        assert_eq!(
            pole_target(0, [0, 0, 0], [0.9, 0.5, 0.5], |_| false, free),
            Some([1, 0, 0])
        );
        assert_eq!(
            pole_target(0, [0, 0, 0], [0.1, 0.5, 0.5], |_| false, free),
            Some([-1, 0, 0])
        );
        let row = |p: [i32; 3]| (1..=3).contains(&p[2]);
        assert_eq!(
            pole_target(2, [0, 0, 0], [0.5, 0.5, 0.9], row, |p| !row(p)),
            Some([0, 0, 4])
        );
        let long = |p: [i32; 3]| p[0] >= 1;
        assert_eq!(
            pole_target(0, [0, 0, 0], [0.9, 0.5, 0.5], long, |_| true),
            Some([-1, 0, 0])
        );
        assert_eq!(
            pole_target(0, [0, 0, 0], [0.9, 0.5, 0.5], |_| false, |_| false),
            None
        );
    }

    fn world(cogs: Vec<([i32; 3], bool, usize)>) -> impl Fn([i32; 3]) -> Cell {
        move |p| match cogs.iter().find(|c| c.0 == p) {
            Some(c) => Cell {
                cog: Some(c.1),
                axis: Some(c.2),
                free: false,
            },
            None => Cell {
                cog: None,
                axis: None,
                free: true,
            },
        }
    }

    #[test]
    fn cogs_mesh_beside_or_diagonally() {
        let w = world(vec![([0, 0, 0], false, 1)]);
        assert_eq!(
            cog_target(false, [0, 0, 0], [0.95, 0.5, 0.5], &w),
            Some(([1, 0, 0], 1))
        );
        assert_eq!(cog_target(false, [0, 0, 0], [0.5, 0.5, 0.5], &w), None);
        assert_eq!(
            cog_target(true, [0, 0, 0], [0.95, 0.5, 0.8], &w),
            Some(([1, 0, 1], 1))
        );
        let w = world(vec![([0, 0, 0], true, 1)]);
        assert_eq!(
            cog_target(true, [0, 0, 0], [0.95, 0.9, 0.5], &w),
            Some(([1, 1, 0], 0))
        );
        assert_eq!(
            cog_target(false, [0, 0, 0], [0.95, 0.5, 0.8], &w),
            Some(([1, 0, 1], 1))
        );
        let w = world(vec![([0, 0, 0], false, 1), ([2, 0, 0], true, 1)]);
        assert_ne!(
            cog_target(false, [0, 0, 0], [0.95, 0.5, 0.5], &w).map(|t| t.0),
            Some([1, 0, 0])
        );
    }

    #[test]
    fn cog_kinds_exclude_shafts() {
        assert_eq!(cog_kind("create:cogwheel"), Some(false));
        assert_eq!(cog_kind("create:brass_encased_large_cogwheel"), Some(true));
        assert_eq!(cog_kind("create:shaft"), None);
    }
}
