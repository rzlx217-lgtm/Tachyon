//! Simulated 1.3.3 attachment boxes, shared by the importer and vessel grids.
use create_kinetics::{Dir, rules::gauges::rotation_axis};

/// Block-local boxes in the same order as SimBlockShapes. The shaft runs
/// along Z for the upward, axis_along_first=false pose. DirectionalAxisShaper
/// exchanges the two rotations for east/west, as does rotation_axis.
pub fn attachment_boxes(
    name: &str,
    facing: &str,
    size: &str,
    along_first: bool,
) -> Option<Vec<[f32; 6]>> {
    let face = Dir::from_name(facing)?;
    // SimBlockShapes.REDSTONE_INDUCTOR rotates only the raised coil about Y.
    if name == "redstone_inductor" {
        let coil = match face {
            Dir::North | Dir::South => [4, 2, 5, 12, 6, 11],
            Dir::West | Dir::East => [5, 2, 4, 11, 6, 12],
            _ => return None,
        };
        return Some(vec![
            [0., 0., 0., 1., 0.125, 1.],
            coil.map(|v| v as f32 / 16.),
        ]);
    }
    let y = face.axis().index();
    let z = rotation_axis(face, along_first).index();
    let x = 3 - y - z;
    let orient = |[left, bottom, back, right, top, front]: [u8; 6]| {
        let mut b = [0; 6];
        b[x] = left;
        b[x + 3] = right;
        b[z] = back;
        b[z + 3] = front;
        if face.normal()[y] > 0 {
            b[y] = bottom;
            b[y + 3] = top;
        } else {
            b[y] = 16 - top;
            b[y + 3] = 16 - bottom;
        }
        b.map(|v| f32::from(v) / 16.)
    };
    Some(match name {
        "spring" => {
            let inset = match size {
                "small" => 5,
                "medium" => 4,
                "large" => 3,
                _ => return None,
            };
            vec![orient([inset, 0, inset, 16 - inset, 4, 16 - inset])]
        }
        "torsion_spring" => vec![orient([0, 0, 0, 16, 6, 16]), orient([2, 6, 2, 14, 16, 14])],
        "rope_connector" => vec![orient([3, 0, 3, 13, 2, 13]), orient([6, 2, 3, 10, 6, 13])],
        "rope_winch" => vec![orient([4, 0, 0, 12, 2, 16]), orient([2, 2, 0, 14, 14, 16])],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_mounts_leave_clearance_and_turn_with_the_axle() {
        let boxes = |block, facing, first| {
            attachment_boxes(block, facing, "medium", first)
                .unwrap()
                .into_iter()
                .map(|b| b.map(|v| v * 16.))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            boxes("rope_winch", "south", true),
            [[0., 4., 0., 16., 12., 2.], [0., 2., 2., 16., 14., 14.]]
        );
        assert_eq!(
            boxes("rope_connector", "west", false)[1],
            [10., 6., 3., 14., 10., 13.]
        );
        assert_eq!(
            boxes("rope_connector", "west", true)[1],
            [10., 3., 6., 14., 13., 10.]
        );
        assert_eq!(
            boxes("torsion_spring", "down", false)[0],
            [0., 10., 0., 16., 16., 16.]
        );
    }
}
