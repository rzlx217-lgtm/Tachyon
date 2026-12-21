//! JEI's recipe screen, drawn by the mod over the open container: where the window, its tabs,
//! page buttons, recipes and their slots go, in GUI pixels. Pure maths, tested below.

use crate::jei::model::{Category, Recipe, Shape};

pub const SLOT: f32 = 18.0;
pub const TAB: f32 = 24.0;
const HEADER: f32 = 36.0;
const NOTE: f32 = 12.0;
const GAP: f32 = 6.0;

pub type Rect = [f32; 4];

pub fn contains(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[1] >= r[1] && p[0] < r[0] + r[2] && p[1] < r[1] + r[3]
}

pub fn window_sized(container: Rect, screen_h: f32) -> Rect {
    let w = container[2].max(176.0);
    let min_h = container[3].max(166.0);
    let h = if screen_h > 0.0 {
        (screen_h - 68.0).clamp(min_h, min_h.max(232.0))
    } else {
        min_h
    };
    [
        container[0] + (container[2] - w) / 2.0,
        (container[1] + (container[3] - h) / 2.0).max(TAB + 4.0),
        w,
        h,
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub size: [f32; 2],
    pub inputs: Vec<[f32; 2]>,
    pub outputs: Vec<[f32; 2]>,
    pub slots: Vec<[f32; 2]>,
    pub arrow: [f32; 2],
    pub shapeless: bool,
}

fn grid3() -> Vec<[f32; 2]> {
    (0..9)
        .map(|i| [(i % 3) as f32 * SLOT, (i / 3) as f32 * SLOT])
        .collect()
}

pub fn layout(r: &Recipe) -> Layout {
    let cooking = matches!(
        r.category,
        Category::Smelting
            | Category::Blasting
            | Category::Smoking
            | Category::Campfire
            | Category::Fuel
            | Category::Brewing
            | Category::LootTable
    );
    let mut l = match &r.shape {
        Shape::Shaped { width, cells, .. } => {
            let w = (*width).max(1) as usize;
            let inputs = cells
                .iter()
                .enumerate()
                .filter(|(_, c)| c.is_some())
                .map(|(i, _)| [(i % w) as f32 * SLOT, (i / w) as f32 * SLOT])
                .collect();
            Layout {
                size: [116.0, 54.0],
                inputs,
                outputs: vec![[94.0, 18.0]],
                slots: grid3(),
                arrow: [61.0, 19.0],
                shapeless: false,
            }
        }
        Shape::Shapeless(v) => {
            let side = if v.len() <= 4 { 2 } else { 3 };
            let inputs = (0..v.len())
                .map(|i| [(i % side) as f32 * SLOT, (i / side) as f32 * SLOT])
                .collect();
            Layout {
                size: [116.0, 54.0],
                inputs,
                outputs: vec![[94.0, 18.0]],
                slots: grid3(),
                arrow: [61.0, 19.0],
                shapeless: true,
            }
        }
        Shape::Single(_) if r.category == Category::Fuel => Layout {
            size: [148.0, 36.0],
            inputs: vec![[4.0, 16.0]],
            outputs: vec![],
            slots: vec![[4.0, 16.0]],
            arrow: [24.0, 18.0],
            shapeless: false,
        },
        Shape::Inputs(_) if r.category == Category::Brewing => Layout {
            size: [110.0, 56.0],
            inputs: vec![[38.0, 1.0], [15.0, 34.0], [38.0, 38.0], [61.0, 34.0]],
            outputs: vec![[90.0, 19.0]],
            slots: vec![[38.0, 1.0], [15.0, 34.0], [38.0, 38.0], [61.0, 34.0]],
            arrow: [70.0, 19.0],
            shapeless: false,
        },
        Shape::Single(_) if cooking => Layout {
            size: [82.0, 54.0],
            inputs: vec![[0.0, 0.0]],
            outputs: vec![[60.0, 18.0]],
            slots: vec![],
            arrow: [24.0, 18.0],
            shapeless: false,
        },
        Shape::Single(_) => Layout {
            size: [82.0, 18.0],
            inputs: vec![[0.0, 0.0]],
            outputs: vec![[60.0, 0.0]],
            slots: vec![],
            arrow: [24.0, 1.0],
            shapeless: false,
        },
        Shape::Smithing { .. } => Layout {
            size: [108.0, 18.0],
            inputs: vec![[0.0, 0.0], [18.0, 0.0], [36.0, 0.0]],
            outputs: vec![[90.0, 0.0]],
            slots: vec![],
            arrow: [61.0, 1.0],
            shapeless: false,
        },
        Shape::Inputs(v) => {
            let n = v.len().min(16);
            let inputs = (0..n)
                .map(|i| [(i % 4) as f32 * SLOT, (i / 4) as f32 * SLOT])
                .collect();
            let in_w = n.clamp(1, 4) as f32 * SLOT;
            let ax = in_w + 6.0;
            let ox = ax + 30.0;
            let outs = r.outputs.len().clamp(1, 6);
            let outputs = (0..outs)
                .map(|i| [ox + (i / 3) as f32 * SLOT, (i % 3) as f32 * SLOT])
                .collect();
            let rows = n.div_ceil(4).max(1).max(outs.min(3)) as f32;
            Layout {
                size: [ox + outs.div_ceil(3) as f32 * SLOT, rows * SLOT],
                inputs,
                outputs,
                slots: vec![],
                arrow: [ax, (rows * SLOT - 16.0) / 2.0],
                shapeless: false,
            }
        }
    };
    if l.slots.is_empty() {
        l.slots = l.inputs.clone();
    }
    l.slots.extend(l.outputs.iter().copied());
    l
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub index: usize,
    pub origin: [f32; 2],
    pub layout: Layout,
    pub plus: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub tabs: Vec<Rect>,
    pub cat_prev: Rect,
    pub cat_next: Rect,
    pub prev: Rect,
    pub next: Rect,
    pub back: Rect,
    pub per_page: usize,
    pub pages: usize,
    pub placed: Vec<Placed>,
}

pub fn geometry(win: Rect, tab_count: usize, list: &[&Recipe], page: usize) -> Geometry {
    let max_tabs = ((win[2] - 8.0) / TAB).floor().max(1.0) as usize;
    let tabs = (0..tab_count.min(max_tabs))
        .map(|i| [win[0] + 4.0 + i as f32 * TAB, win[1] - TAB + 4.0, TAB, TAB])
        .collect();
    let layouts: Vec<Layout> = list.iter().map(|r| layout(r)).collect();
    let has_note = list.iter().any(|r| {
        r.cook_ticks.is_some()
            || matches!(
                r.category,
                Category::Smelting
                    | Category::Blasting
                    | Category::Smoking
                    | Category::Campfire
                    | Category::Fuel
                    | Category::Brewing
                    | Category::LootTable
            )
    });
    let block =
        layouts.iter().map(|l| l.size[1]).fold(SLOT, f32::max) + if has_note { NOTE } else { 0.0 };
    let area = win[3] - HEADER - GAP;
    let per_page = ((area + GAP) / (block + GAP)).floor().max(1.0) as usize;
    let pages = list.len().div_ceil(per_page).max(1);
    let page = page.min(pages - 1);
    let mut placed = vec![];
    for (slot_on_page, index) in
        (page * per_page..list.len().min((page + 1) * per_page)).enumerate()
    {
        let l = layouts[index].clone();
        let ox = (win[0] + (win[2] - l.size[0]) / 2.0).round();
        let oy = win[1] + HEADER + slot_on_page as f32 * (block + GAP);
        let plus = (list[index].category == Category::Crafting)
            .then(|| [ox + l.size[0] + 2.0, oy + l.size[1] - 13.0, 13.0, 13.0]);
        placed.push(Placed {
            index,
            origin: [ox, oy],
            layout: l,
            plus,
        });
    }
    Geometry {
        tabs,
        cat_prev: [win[0] + 6.0, win[1] + 6.0, 13.0, 13.0],
        cat_next: [win[0] + win[2] - 19.0, win[1] + 6.0, 13.0, 13.0],
        prev: [win[0] + 6.0, win[1] + 21.0, 13.0, 13.0],
        next: [win[0] + win[2] - 19.0, win[1] + 21.0, 13.0, 13.0],
        back: [win[0] + 21.0, win[1] + 6.0, 13.0, 13.0],
        per_page,
        pages,
        placed,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Tab(usize),
    CatTitle,
    CatPrev,
    CatNext,
    Prev,
    Next,
    Back,
    Plus(usize),
    Input { recipe: usize, input: usize },
    Output { recipe: usize, output: usize },
    Window,
    Outside,
}

pub fn hit(win: Rect, g: &Geometry, p: [f32; 2], has_back: bool) -> Hit {
    if let Some(i) = g.tabs.iter().position(|t| contains(*t, p)) {
        return Hit::Tab(i);
    }
    if !contains(win, p) {
        return Hit::Outside;
    }
    if contains(g.back, p) {
        return if has_back { Hit::Back } else { Hit::Window };
    }
    if g.tabs.len() > 1 && contains(g.cat_prev, p) {
        return Hit::CatPrev;
    }
    if g.tabs.len() > 1 && contains(g.cat_next, p) {
        return Hit::CatNext;
    }
    let cat_bar = [
        g.cat_prev[0] + g.cat_prev[2],
        g.cat_prev[1],
        g.cat_next[0] - (g.cat_prev[0] + g.cat_prev[2]),
        g.cat_prev[3],
    ];
    if contains(cat_bar, p) {
        return Hit::CatTitle;
    }
    if g.pages > 1 && contains(g.prev, p) {
        return Hit::Prev;
    }
    if g.pages > 1 && contains(g.next, p) {
        return Hit::Next;
    }
    for pl in &g.placed {
        if pl.plus.is_some_and(|r| contains(r, p)) {
            return Hit::Plus(pl.index);
        }
        let at = |o: [f32; 2]| [pl.origin[0] + o[0], pl.origin[1] + o[1], SLOT, SLOT];
        if let Some(i) = pl.layout.inputs.iter().position(|o| contains(at(*o), p)) {
            return Hit::Input {
                recipe: pl.index,
                input: i,
            };
        }
        if let Some(i) = pl.layout.outputs.iter().position(|o| contains(at(*o), p)) {
            return Hit::Output {
                recipe: pl.index,
                output: i,
            };
        }
    }
    Hit::Window
}

pub fn cycle(seconds: f64, alternatives: usize) -> usize {
    if alternatives == 0 {
        0
    } else {
        (seconds.max(0.0) as usize) % alternatives
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jei::model::Id;
    use crate::jei::model::Source;
    use crate::jei::parse::parse_value;

    fn r(json: &str) -> Recipe {
        parse_value(
            &Id::parse("t:r"),
            &mod_api::serde_json::from_str(json).unwrap(),
            Source::Synced,
        )
        .unwrap()
    }
    fn sword() -> Recipe {
        r(
            r#"{"type":"minecraft:crafting_shaped","pattern":[" R "," R "," S "],"key":{"R":"examplemod:ruby","S":"minecraft:stick"},"result":{"id":"examplemod:ruby_sword"}}"#,
        )
    }

    #[test]
    fn crafting_layout_is_jeis() {
        let l = layout(&sword());
        assert_eq!(l.inputs, vec![[18.0, 0.0], [18.0, 18.0], [18.0, 36.0]]);
        assert_eq!(l.outputs, vec![[94.0, 18.0]]);
        assert_eq!(l.slots.len(), 10, "3x3 grid and the output");
        let s = r(
            r#"{"type":"minecraft:crafting_shapeless","ingredients":["a:b","a:c","a:d"],"result":{"id":"a:e"}}"#,
        );
        let l = layout(&s);
        assert!(l.shapeless);
        assert_eq!(l.inputs, vec![[0.0, 0.0], [18.0, 0.0], [0.0, 18.0]]);
    }

    #[test]
    fn modded_layout_fits_inputs_and_outputs() {
        let m = r(
            r#"{"type":"examplemod:mixing","ingredients":[{"item":"a:b"},{"item":"a:c"}],"results":[{"id":"a:d","count":2}]}"#,
        );
        let l = layout(&m);
        assert_eq!(l.inputs.len(), 2);
        assert!(
            l.outputs[0][0] > l.arrow[0] + 16.0,
            "output after the arrow"
        );
        assert!(l.size[0] <= 176.0);
    }

    #[test]
    fn window_covers_the_container_and_pages_recipes() {
        let win = window_sized([112.0, 37.0, 176.0, 166.0], 234.0);
        assert_eq!(win, [112.0, 37.0, 176.0, 166.0]);
        let list = [sword(), sword(), sword(), sword(), sword()];
        let refs: Vec<&Recipe> = list.iter().collect();
        let g = geometry(win, 3, &refs, 0);
        assert_eq!(g.per_page, 2, "two crafting recipes fit, as in JEI");
        assert_eq!(g.pages, 3);
        assert_eq!(g.placed.len(), 2);
        for p in &g.placed {
            assert!(
                p.origin[1] + p.layout.size[1] + NOTE <= win[1] + win[3],
                "inside the window"
            );
            let plus = p.plus.unwrap();
            assert!(plus[0] + plus[2] <= win[0] + win[2]);
        }
        let last = geometry(win, 3, &refs, 99);
        assert_eq!(last.placed.len(), 1, "page clamped to the last");
        assert_eq!(last.placed[0].index, 4);
    }

    #[test]
    fn hits() {
        let win = window_sized([112.0, 37.0, 176.0, 166.0], 234.0);
        let list = [sword(), sword(), sword()];
        let refs: Vec<&Recipe> = list.iter().collect();
        let g = geometry(win, 2, &refs, 0);
        let p0 = &g.placed[0];
        let stick = [p0.origin[0] + 18.0 + 5.0, p0.origin[1] + 36.0 + 5.0];
        assert_eq!(
            hit(win, &g, stick, false),
            Hit::Input {
                recipe: 0,
                input: 2
            }
        );
        let out = [p0.origin[0] + 94.0 + 5.0, p0.origin[1] + 18.0 + 5.0];
        assert_eq!(
            hit(win, &g, out, false),
            Hit::Output {
                recipe: 0,
                output: 0
            }
        );
        let plus = p0.plus.unwrap();
        assert_eq!(
            hit(win, &g, [plus[0] + 2.0, plus[1] + 2.0], false),
            Hit::Plus(0)
        );
        assert_eq!(
            hit(win, &g, [g.tabs[1][0] + 3.0, g.tabs[1][1] + 3.0], false),
            Hit::Tab(1)
        );
        assert_eq!(
            hit(win, &g, [g.next[0] + 2.0, g.next[1] + 2.0], false),
            Hit::Next
        );
        assert_eq!(
            hit(win, &g, [g.back[0] + 2.0, g.back[1] + 2.0], false),
            Hit::Window,
            "no history: no back button"
        );
        assert_eq!(
            hit(win, &g, [g.back[0] + 2.0, g.back[1] + 2.0], true),
            Hit::Back
        );
        assert_eq!(hit(win, &g, [5.0, 5.0], false), Hit::Outside);
        assert_eq!(cycle(0.5, 3), 0);
        assert_eq!(cycle(4.2, 3), 1);
    }
}
