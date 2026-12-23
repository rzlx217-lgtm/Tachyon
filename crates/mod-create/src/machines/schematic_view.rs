//! What the client draws for the schematic items (`SchematicRenderer`, `SchematicHandler.render`,
//! `AABBOutline`, `SchematicAndQuillHandler.tick`): the hologram of a positioned Schematic in hand,
//! the box where an unpositioned one would go, and the Schematic and Quill's selection. The server
//! tells the client what the player holds (`schematic.rs`, channel `create:schematic`); the client
//! receives the visible boxes only. Guests need no local copy of the file.
//!
//! Known differences from Create, for the README:
//! - The hologram is **translucent boxes in each block's map colour** (`world_primitives` draws
//!   lines, boxes and text, not block models, and a mod can't draw a model in the world without a
//!   block entity), so stairs and slabs are shown as their bounding box and nothing is textured. A
//!   block hidden behind its neighbours is left out, up to 12,000 within 64 blocks are drawn,
//!   and the outline is Create's blue.
//! - The selection and the box a Schematic would take are plain blue outlines, with no checkered
//!   faces or face highlight.

use std::sync::{Arc, Mutex};

use crate::compat::{
    Hooks, Host, NetFromServerEvent, WorldPrimitivesEvent,
    serde_json::{self, Value, json},
};
use create_kinetics::rules::schematic_printer::{Layout, is_air};
use create_kinetics::rules::schematic_transform::{
    Mirror, Rotation, Transformation, transform_pos,
};
use mod_api::HostBlockStates;

use super::{schematic as items, schematic_files as files};

/// Create's `0x6886c5` outline.
const BLUE: u32 = 0xFF68_86C5;
/// Hologram boxes: the block's colour at about half strength.
const ALPHA: u32 = 0x78;
/// The most boxes drawn in a frame, and how far from the camera.
const MAX_BOXES: usize = 12_000;
const RANGE: f64 = 64.0;

struct View;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(View)
}

/// One block of the hologram relative to the schematic anchor.
#[derive(Clone, Copy)]
struct Cell {
    min: [f64; 3],
    max: [f64; 3],
    colour: u32,
}

struct Hologram {
    cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq)]
struct Spec {
    file: String,
    deployed: bool,
    anchor: [i32; 3],
    rotation: Rotation,
    mirror: Mirror,
    bounds: [i32; 3],
}

#[derive(Default)]
struct State {
    spec: Option<Spec>,
    hologram: Option<Arc<Hologram>>,
    selection: Option<([i32; 3], Option<[i32; 3]>)>,
}

static STATE: Mutex<State> = Mutex::new(State {
    spec: None,
    hologram: None,
    selection: None,
});

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn triple(value: Option<&Value>) -> Option<[i32; 3]> {
    let list = value?.as_array()?;
    Some([
        list.first()?.as_i64()? as i32,
        list.get(1)?.as_i64()? as i32,
        list.get(2)?.as_i64()? as i32,
    ])
}

fn spec_of(value: &Value) -> Option<Spec> {
    Some(Spec {
        file: value.get("file")?.as_str()?.to_owned(),
        deployed: value.get("deployed")?.as_bool()?,
        anchor: triple(value.get("anchor"))?,
        rotation: Rotation::from_name(value.get("rotation")?.as_str()?)?,
        mirror: Mirror::from_name(value.get("mirror")?.as_str()?)?,
        bounds: triple(value.get("bounds"))?,
    })
}

static COLOURS: std::sync::OnceLock<&'static [u32]> = std::sync::OnceLock::new();

/// Tachyon supplies the engine's map palette without a game dependency here.
pub fn set_map_colours(colours: &'static [u32]) {
    let _ = COLOURS.set(colours);
}

const CUBE: [f64; 6] = [0., 0., 0., 1., 1., 1.];

/// Query the transformed state once per distinct material. The compatibility
/// layer's old block_states iterator has no entries on the current engine.
fn appearance(host: &dyn Host, text: &str, at: [i32; 3]) -> ([f64; 6], u32) {
    let base = host.new_host();
    let Some(state) = base.block_state_id(text) else {
        return (CUBE, 0x909090);
    };
    let rgb = base
        .block_states()
        .map_color(state)
        .filter(|&id| id != 0)
        .and_then(|id| COLOURS.get()?.get(usize::from(id)).copied())
        .unwrap_or(0x909090);
    let Some(boxes) = host
        .level(host.dimension())
        .and_then(|l| l.block_shape(base, state, at, mod_api::BlockShapeKind::Outline))
    else {
        return (CUBE, rgb);
    };
    if boxes.is_empty() {
        return ([0.3, 0., 0.3, 0.7, 0.6, 0.7], rgb);
    }
    let mut bounds = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
    for b in boxes.iter() {
        for i in 0..3 {
            bounds[i] = bounds[i].min(b[i]);
            bounds[i + 3] = bounds[i + 3].max(b[i + 3]);
        }
    }
    (bounds, rgb)
}

/// No block entity data, inventory or file contents are copied to the client.
fn project(layout: &Layout, mut look: impl FnMut(&str, [i32; 3]) -> ([f64; 6], u32)) -> Value {
    let mut palette = Vec::new();
    let mut ids = std::collections::HashMap::new();
    let mut full = std::collections::HashSet::new();
    let mut cells = Vec::new();
    for pos in layout.positions() {
        let state = layout.state(pos);
        if is_air(&state) || state.is("minecraft:structure_void") {
            continue;
        }
        let text = state.text();
        let index = *ids.entry(text).or_insert_with_key(|key| {
            palette.push(look(key, pos));
            palette.len() - 1
        });
        if palette[index].0 == CUBE {
            full.insert(pos);
        }
        cells.push((pos, index));
    }
    cells.retain(|(p, _)| {
        !full.contains(p)
            || (0..3).any(|axis| {
                [-1, 1].into_iter().any(|step| {
                    let mut q = *p;
                    q[axis] += step;
                    !full.contains(&q)
                })
            })
    });
    cells.truncate(MAX_BOXES);
    json!({"palette":palette,"cells":cells})
}

/// Called only when the held file or placement changes, never per frame.
pub(super) fn attach_preview(host: &dyn Host, message: &mut Value) {
    let Some(spec) = message.get("holo").and_then(spec_of) else {
        return;
    };
    let Ok(template) = files::load(host, &spec.file) else {
        return;
    };
    let layout = Layout::new(&template, spec.rotation, spec.mirror);
    message["preview"] = project(&layout, |text, p| {
        appearance(host, text, std::array::from_fn(|i| spec.anchor[i] + p[i]))
    });
}

fn decode_preview(data: &Value) -> Option<Hologram> {
    let palette: Vec<([f64; 6], u32)> =
        serde_json::from_value(data.get("palette")?.clone()).ok()?;
    let mut cells = Vec::new();
    for item in data.get("cells")?.as_array()?.iter().take(MAX_BOXES) {
        let pos = triple(item.get(0))?.map(f64::from);
        let &(b, rgb) = palette.get(usize::try_from(item.get(1)?.as_u64()?).ok()?)?;
        cells.push(Cell {
            min: std::array::from_fn(|i| pos[i] + b[i] + 0.01),
            max: std::array::from_fn(|i| pos[i] + b[i + 3] - 0.01),
            colour: (ALPHA << 24) | (rgb & 0xffffff),
        });
    }
    Some(Hologram { cells })
}

/// The block under the cursor and the face it is hit on, from the hit point.
fn hit(host: &dyn Host) -> Option<([i32; 3], [i32; 3])> {
    let (_, hit) = host.view_hit()?;
    let pos = [hit.block_x, hit.block_y, hit.block_z];
    let local = [
        hit.x - f64::from(pos[0]),
        hit.y - f64::from(pos[1]),
        hit.z - f64::from(pos[2]),
    ];
    let mut best = (f64::MAX, [0, 1, 0]);
    for axis in 0..3 {
        for (edge, sign) in [(0.0, -1), (1.0, 1)] {
            let distance = (local[axis] - edge).abs();
            if distance < best.0 {
                let mut face = [0; 3];
                face[axis] = sign;
                best = (distance, face);
            }
        }
    }
    Some((pos, best.1))
}

fn preview_anchor(host: &dyn Host, spec: &Spec) -> Option<[i32; 3]> {
    if spec.deployed {
        return Some(spec.anchor);
    }
    let (pos, face) = hit(host)?;
    let selected = items::picked_for_deploy(host, pos, face);
    let mut t = Transformation::new([0; 3], spec.rotation, spec.mirror, spec.bounds);
    t.target = Transformation::deploy_target(selected, spec.bounds);
    Some(t.anchor())
}

fn outline(spec: &Spec, anchor: [i32; 3]) -> ([f64; 3], [f64; 3]) {
    let far = [spec.bounds[0] - 1, spec.bounds[1] - 1, spec.bounds[2] - 1];
    let a = transform_pos([0, 0, 0], spec.mirror, spec.rotation);
    let b = transform_pos(far, spec.mirror, spec.rotation);
    let min = [a[0].min(b[0]), 0, a[2].min(b[2])];
    let max = [a[0].max(b[0]), far[1], a[2].max(b[2])];
    (
        [
            f64::from(anchor[0] + min[0]),
            f64::from(anchor[1]),
            f64::from(anchor[2] + min[2]),
        ],
        [
            f64::from(anchor[0] + max[0] + 1),
            f64::from(anchor[1] + max[1] + 1),
            f64::from(anchor[2] + max[2] + 1),
        ],
    )
}

impl Hooks for View {
    fn net_from_server(&self, _host: &mut dyn Host, event: &mut NetFromServerEvent<'_>) {
        if event.channel != items::CHANNEL {
            return;
        }
        let Ok(message) = serde_json::from_slice::<Value>(event.data) else {
            return;
        };
        let spec = message
            .get("holo")
            .filter(|v| !v.is_null())
            .and_then(spec_of);
        let selection = message
            .get("sel")
            .filter(|v| !v.is_null())
            .and_then(|v| Some((triple(v.get("a"))?, triple(v.get("b")))));
        let hologram = message
            .get("preview")
            .and_then(decode_preview)
            .map(Arc::new);
        let mut state = lock(&STATE);
        state.spec = spec;
        state.hologram = hologram;
        state.selection = selection;
    }

    fn world_primitives(&self, host: &dyn Host, event: &mut WorldPrimitivesEvent<'_>) {
        let state = lock(&STATE);
        let camera = event.camera;
        if let Some((a, b)) = state.selection {
            let (low, high) = match b {
                Some(b) => {
                    let (lo, hi) = super::schematic_world::corners(a, b);
                    (lo, hi)
                }
                None => (a, a),
            };
            event.primitives.box_outline(
                [f64::from(low[0]), f64::from(low[1]), f64::from(low[2])],
                [
                    f64::from(high[0] + 1),
                    f64::from(high[1] + 1),
                    f64::from(high[2] + 1),
                ],
                BLUE,
                2.0,
            );
            // The block the next click would take (`SchematicAndQuillHandler.tick`).
            if let Some((pos, face)) = hit(host) {
                let at = items::picked(host, pos, face);
                event.primitives.box_outline(
                    [f64::from(at[0]), f64::from(at[1]), f64::from(at[2])],
                    [
                        f64::from(at[0] + 1),
                        f64::from(at[1] + 1),
                        f64::from(at[2] + 1),
                    ],
                    0x66FF_FFFF,
                    1.0,
                );
            }
        }
        let Some(spec) = state.spec.clone() else {
            return;
        };
        let hologram = state.hologram.clone();
        drop(state);
        let Some(anchor) = preview_anchor(host, &spec) else {
            return;
        };
        let (lo, hi) = outline(&spec, anchor);
        event.primitives.box_outline(lo, hi, BLUE, 2.);
        let Some(hologram) = hologram else { return };
        let offset = |p: [f64; 3]| std::array::from_fn(|i| p[i] + f64::from(anchor[i]));
        let mut drawn = 0;
        let limit = RANGE * RANGE;
        for cell in &hologram.cells {
            let (min, max) = (offset(cell.min), offset(cell.max));
            let centre = [
                (min[0] + max[0]) / 2.0 - camera[0],
                (min[1] + max[1]) / 2.0 - camera[1],
                (min[2] + max[2]) / 2.0 - camera[2],
            ];
            if centre[0] * centre[0] + centre[1] * centre[1] + centre[2] * centre[2] > limit {
                continue;
            }
            event.primitives.filled_box(min, max, cell.colour);
            drawn += 1;
            if drawn >= MAX_BOXES {
                break;
            }
        }
    }
}

#[test]
fn phone_preview_decodes_shapes_and_omits_hidden_cells_and_air() {
    use create_kinetics::rules::{
        contraption::State,
        schematic_structure::{WorldBlock, fill_from_world},
    };
    let template = fill_from_world([4, 3, 3], &mut |[x, _, _]| {
        Some(WorldBlock {
            state: State::new(if x == 3 {
                "minecraft:structure_void"
            } else {
                "minecraft:stone"
            }),
            nbt: None,
        })
    });
    let layout = Layout::new(&template, Rotation::Clockwise90, Mirror::None);
    let data = project(&layout, |_, _| (CUBE, 0x123456));
    let preview = decode_preview(&serde_json::from_str(&data.to_string()).unwrap()).unwrap();
    assert_eq!(preview.cells.len(), 26);
    assert!(preview.cells.iter().all(|c| c.colour == 0x78123456));
    assert!(decode_preview(&json!({"palette":[],"cells":[[[0,0,0],1]]})).is_none());
}
