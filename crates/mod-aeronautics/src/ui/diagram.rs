//! Read-only vessel plans. The local axes stay fixed as the vessel moves.
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use mod_api::{ClientHost, DrawContext};

use super::{
    BRASS, BTN_CLOSE, BTN_NEUTRAL, PANEL_BG, TEXT_LIGHT, TEXT_MUTED, draw_box, draw_button, in_rect,
};
use crate::net::RenderBlock;

const CYAN: u32 = 0xFF_70E1DF;
const PAPER: u32 = 0xFF_132833;
const VIEWS: [&str; 3] = ["top", "front", "side"];
type Rect = [f32; 4];

pub(crate) struct DiagramData {
    pub drive: Option<crate::net::DriveReading>,
    pub blocks: Arc<Vec<RenderBlock>>,
    pub center: [f64; 3],
    pub altitude: f64,
    pub speed: f64,
    pub rpm: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Diagram {
    id: u64,
    target: usize,
    mass: f64,
    zones: u32,
    view: usize,
    // A vessel's local grid is fixed until disassembly. Share the projections
    // across screen draws, including when the server updates block states.
    plans: Arc<[OnceLock<Plan>; 3]>,
}

#[derive(Debug)]
struct Plan {
    min: [f32; 2],
    span: [f32; 2],
    visible: Vec<usize>,
}

// Screen x, screen y, depth toward the viewer. Use block centres, including
// for negative coordinates, so the balance marker uses the very same scale.
fn project([x, y, z]: [f64; 3], view: usize) -> [f64; 3] {
    match view {
        0 => [x, z, y],
        1 => [x, -y, z],
        _ => [-z, -y, x],
    }
}

impl Plan {
    fn new(blocks: &[RenderBlock], view: usize) -> Self {
        let mut front = BTreeMap::new();
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for (i, block) in blocks.iter().enumerate() {
            let [x, y, depth] = project(block.local.map(f64::from), view);
            let key = (x as i64, y as i64);
            let entry = front.entry(key).or_insert((depth, i));
            if depth > entry.0 {
                *entry = (depth, i);
            }
            let [cx, cy, _] = project(block.local.map(|v| f64::from(v) + 0.5), view);
            for (axis, c) in [cx, cy].into_iter().enumerate() {
                min[axis] = min[axis].min(c as f32 - 0.5);
                max[axis] = max[axis].max(c as f32 + 0.5);
            }
        }
        Self {
            min,
            span: [max[0] - min[0], max[1] - min[1]],
            visible: front.into_values().map(|(_, i)| i).collect(),
        }
    }

    fn draw(&self, draw: &mut dyn DrawContext, rect: Rect, data: &DiagramData, diagram: &Diagram) {
        let [x, y, w, h] = rect;
        draw_box(draw, rect, PAPER, 0xFF_49656D);
        for i in 1..8 {
            draw.fill([x + w * i as f32 / 8.0, y + 1.0, 1.0, h - 2.0], 0xFF_1B3743);
            draw.fill([x + 1.0, y + h * i as f32 / 8.0, w - 2.0, 1.0], 0xFF_1B3743);
        }
        let [sx, sy] = self.span;
        let scale = ((w - 12.0) / sx).min((h - 12.0) / sy).min(26.0);
        let at = |pos| {
            let [px, py, _] = project(pos, diagram.view);
            [
                x + w * 0.5 + (px as f32 - self.min[0] - sx * 0.5) * scale,
                y + h * 0.5 + (py as f32 - self.min[1] - sy * 0.5) * scale,
            ]
        };
        let cell = |block: &RenderBlock| at(block.local.map(|v| f64::from(v) + 0.5));
        let size = if scale >= 4.0 {
            scale - 1.0
        } else {
            scale.max(1.0)
        };
        for &index in &self.visible {
            let Some(block) = data.blocks.get(index) else {
                continue;
            };
            let [cx, cy] = cell(block);
            draw.fill(
                [cx - size * 0.5, cy - size * 0.5, size, size],
                0xFF_000000 | block.rgb,
            );
        }
        // Always highlight the inspected position, even below another deck.
        let [tx, ty] = cell(&data.blocks[diagram.target]);
        let side = size.max(5.0);
        draw_box(
            draw,
            [tx - side * 0.5, ty - side * 0.5, side, side],
            0x40_FFE49A,
            0xFF_FFE49A,
        );
        let [cx, cy] = at(data.center);
        draw.fill([cx - 3.5, cy - 0.75, 7.0, 1.5], CYAN);
        draw.fill([cx - 0.75, cy - 3.5, 1.5, 7.0], CYAN);
    }
}

struct Layout {
    panel: Rect,
    close: Rect,
    chart: Rect,
    tabs: [Rect; 3],
}

impl Layout {
    fn new([width, height]: [f32; 2]) -> Self {
        let w = (width - 12.0).clamp(216.0, 328.0);
        let h = (height - 12.0).clamp(162.0, 212.0);
        let x = ((width - w) * 0.5).floor();
        let y = ((height - h) * 0.5).floor();
        let step = (w - 12.0) / 3.0;
        Self {
            panel: [x, y, w, h],
            close: [x + w - 28.0, y + 4.0, 24.0, 20.0],
            chart: [x + 8.0, y + 28.0, w - 122.0, h - 80.0],
            tabs: std::array::from_fn(|i| {
                [x + 8.0 + i as f32 * step, y + h - 29.0, step - 4.0, 22.0]
            }),
        }
    }
}

impl Diagram {
    pub(super) fn new(id: u64, block_index: u32, mass: f64, zones: u32) -> Self {
        Self {
            id,
            target: block_index as usize,
            mass,
            zones,
            view: 0,
            plans: Arc::default(),
        }
    }

    pub(super) fn cycle(&mut self, delta: i32) {
        self.view = (self.view as i32 + delta).rem_euclid(VIEWS.len() as i32) as usize;
    }

    /// True when the click requests closing the screen.
    pub(super) fn click(&mut self, size: [f32; 2], mouse: [f32; 2]) -> bool {
        let layout = Layout::new(size);
        if let Some(i) = layout.tabs.iter().position(|&r| in_rect(mouse, r)) {
            self.view = i;
        }
        in_rect(mouse, layout.close) || !in_rect(mouse, layout.panel)
    }

    pub(super) fn render(
        &self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
    ) {
        let layout = Layout::new(draw.size());
        let [x, y, w, h] = layout.panel;
        let tr = |suffix: &str| {
            let key = format!("tachyon_aeronautics.diagram.{suffix}");
            host.translate(&key).unwrap_or(key)
        };
        draw_box(draw, layout.panel, PANEL_BG, BRASS);
        draw_button(
            draw,
            layout.close,
            "X",
            BTN_CLOSE,
            in_rect(mouse, layout.close),
        );
        let title = format!("{} #{}", tr("title"), self.id);
        draw.text(&title, [x + 9.0, y + 10.0], TEXT_LIGHT, true);
        let data = crate::solid::diagram_data(self.id, host.dimension(), self.target);
        let Some(data) = data.filter(|v| self.target < v.blocks.len()) else {
            draw.text(&tr("missing"), [x + 9.0, y + 36.0], TEXT_MUTED, false);
            return;
        };
        let plan = self.plans[self.view].get_or_init(|| Plan::new(&data.blocks, self.view));
        plan.draw(draw, layout.chart, &data, self);
        let mut stats = [
            ("blocks", data.blocks.len().to_string()),
            ("mass", format!("{:.0} kg", self.mass)),
            ("glue", self.zones.to_string()),
            ("altitude", format!("{:.1} m", data.altitude)),
            ("speed", format!("{:.1} m/s", data.speed)),
            ("rpm", format!("{:.0}", data.rpm)),
        ];
        if let Some(r) = data.drive {
            stats[1] = ("stress", format!("{:.0}", r.stress));
            stats[2] = ("capacity", format!("{:.0}", r.capacity));
            stats[5] = (
                "rpm",
                if r.stalled {
                    tr("stalled")
                } else {
                    format!("{:.1}", r.rpm)
                },
            );
        }
        for (i, (key, value)) in stats.iter().enumerate() {
            let row = y + 31.0 + i as f32 * (h - 80.0) / 6.0;
            draw.text(&tr(key), [x + w - 107.0, row], TEXT_MUTED, false);
            let value_x = x + w - 9.0 - draw.text_width(value);
            draw.text(value, [value_x, row], TEXT_LIGHT, false);
        }
        let label = format!("+ {}", tr("center"));
        draw.text(&label, [x + 8.0, y + h - 44.0], CYAN, false);
        let target = &data.blocks[self.target].block_id;
        let block_key = format!("block.{}", target.replace(':', "."));
        let name = host.translate(&block_key).unwrap_or_else(|| target.clone());
        let right = x + w - 8.0;
        let left = x + 16.0 + draw.text_width(&label);
        if draw
            .push_clip([left, y + h - 46.0, right - left, 13.0])
            .is_ok()
        {
            let name_x = (right - draw.text_width(&name)).max(left);
            draw.text(&name, [name_x, y + h - 44.0], BRASS, false);
            let _ = draw.pop_clip();
        }
        for (i, rect) in layout.tabs.into_iter().enumerate() {
            let bg = if self.view == i {
                0xFF_245960
            } else {
                BTN_NEUTRAL
            };
            draw_button(draw, rect, &tr(VIEWS[i]), bg, in_rect(mouse, rect));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aeronautics_physics::{BlockCell, Facing};

    #[test]
    fn projections_show_the_outer_deck_and_fit_negative_coordinates() {
        let blocks = crate::net::render_blocks_from(&[
            BlockCell::new([-2, -1, 0], "minecraft:stone", Facing::North),
            BlockCell::new([-2, 2, 0], "minecraft:oak_planks", Facing::North),
            BlockCell::new([1, 2, 0], "minecraft:iron_block", Facing::North),
        ]);
        let top = Plan::new(&blocks, 0);
        assert_eq!(top.visible, [1, 2]);
        assert_eq!(top.min, [-2.0, 0.0]);
        assert_eq!(top.span, [4.0, 1.0]);
        let front = Plan::new(&blocks, 1);
        assert_eq!(front.min, [-2.0, -3.0]);
        assert_eq!(front.span, [4.0, 4.0]);
        assert_eq!(Plan::new(&blocks, 2).visible, [2, 0]);
    }

    #[test]
    fn touch_and_arrow_navigation_share_the_same_view_on_small_screens() {
        let mut diagram = Diagram::new(1, 0, 50.0, 1);
        let screen = [256.0, 180.0];
        assert!(!diagram.click(screen, [128.0, 155.0]));
        assert_eq!(diagram.view, 1);
        diagram.cycle(1);
        diagram.cycle(1);
        assert_eq!(diagram.view, 0);
        diagram.cycle(-1);
        assert_eq!(diagram.view, 2);
        assert!(diagram.click(screen, [235.0, 18.0]));
        assert!(diagram.click(screen, [2.0, 2.0]));
    }
}
