//! Crew stations are supported by the actual deck below the nose computer.
use mod_quantum_voyages::rocket::{
    COCKPIT,
    blueprint::{FRAME, GLASS},
};
type Pos = [i32; 3];
pub(crate) const CHAIRS: [Pos; 2] = [[-1, -9, 0], [1, -9, 0]];

pub(crate) fn feet<'a>(
    blocks: impl Iterator<Item = (Pos, &'a str)>,
    seat: Pos,
) -> Option<[f64; 3]> {
    if seat != [0; 3] && !CHAIRS.contains(&seat) {
        return None;
    }
    let mut mask = 0u8;
    for (p, id) in blocks {
        match p {
            [0, 0, 0] if id == COCKPIT => mask |= 1,
            [-1..=1, -9, 0] if id == FRAME => mask |= 2 << (p[0] + 1),
            [0, -7, -2 | 2] if id == GLASS => mask |= 16,
            [-1..=1, -8..=-6, 0] => return None,
            _ => {}
        }
    }
    (mask == 31).then_some([seat[0] as f64 + 0.5, -7.61, 0.5])
}

pub(crate) fn local(s: &crate::net::VesselSnapshot, seat: Pos) -> Option<[f64; 3]> {
    feet(
        s.blocks.iter().map(|b| (b.local, b.block_id.as_str())),
        seat,
    )
}

pub(crate) fn pilot(s: &crate::net::VesselSnapshot) -> [f64; 3] {
    let p = local(s, [0; 3]).unwrap_or([0.5, 0.56, 0.5]);
    std::array::from_fn(|i| s.position[i] + p[i])
}

/// Cabin fittings follow the interpolated hull, including pitch and roll.
pub(crate) fn draw(
    event: &mut mod_api::RenderLevelStageEvent<'_>,
    world: impl Fn([f64; 3]) -> [f64; 3],
) {
    use mod_api::{WorldDepth, WorldQuad};
    let mut slab = |[x, y, z]: [f64; 3], [w, h, d]: [f64; 3], color| {
        let corners: [[f64; 3]; 8] = std::array::from_fn(|i| {
            world([
                x + w * (i & 1) as f64,
                y + h * ((i >> 1) & 1) as f64,
                z + d * ((i >> 2) & 1) as f64,
            ])
        });
        let faces = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .map(|face| WorldQuad::new(face.map(|i| corners[i]), color, WorldDepth::Tested));
        let _ = event.draw.quads(&faces);
    };
    for x in [-0.5, 0.5, 1.5] {
        slab([x - 0.36, -8., 0.16], [0.72, 0.38, 0.68], 0xff35414b);
        slab([x - 0.32, -7.62, 0.81], [0.64, 0.96, 0.12], 0xff202831);
    }
    slab([0.04, -8., -0.94], [0.92, 1.19, 0.43], 0xff26313a);
    slab([0.09, -7.15, -0.51], [0.82, 0.28, 0.02], 0xff0b151c);
    for i in 0..6 {
        slab(
            [0.14 + i as f64 * 0.12, -7.03, -0.486],
            [0.08, 0.045, 0.01],
            if i == 5 { 0xffe3b16c } else { 0xff75c4c8 },
        );
    }
}
