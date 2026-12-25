//! Honey uses the existing save format of inclusive cuboids. Face connectivity
//! defines a selection, so a concave union needs neither a bounding-box fill
//! nor a second, fallible mapping from persistent IDs to component parts.
use super::*;

type Part = [Pos; 2];

fn bounds([a, b]: Part) -> GlueBox {
    GlueBox::span(a, b)
}

fn touches(a: GlueBox, b: GlueBox) -> bool {
    let mut gaps = 0;
    for i in 0..3 {
        let gap = i64::from(a.min[i].max(b.min[i])) - i64::from(a.max[i].min(b.max[i]));
        if gap > 1 {
            return false;
        }
        gaps += usize::from(gap == 1);
    }
    gaps <= 1
}

/// A hull traversal or Smart Glue scan only queries six-neighbours. Two
/// adjacent occupied cells always belong to the same Honey component, even
/// if their common face is the seam between two differently shaped parts.
pub(super) fn connected(zones: &[Part], a: Pos, b: Pos) -> bool {
    zones.iter().any(|&z| bounds(z).contains(a)) && zones.iter().any(|&z| bounds(z).contains(b))
}

pub(super) fn contains(zones: &[Part], pos: Pos) -> bool {
    zones.iter().any(|&z| bounds(z).contains(pos))
}

fn visit(parts: &[Part], start: usize, seen: &mut [bool]) {
    let mut queue = vec![start];
    seen[start] = true;
    while let Some(index) = queue.pop() {
        let current = bounds(parts[index]);
        for (i, &part) in parts.iter().enumerate() {
            if !seen[i] && touches(current, bounds(part)) {
                seen[i] = true;
                queue.push(i);
            }
        }
    }
}

pub(super) fn count(parts: &[Part]) -> usize {
    let mut seen = vec![false; parts.len()];
    let mut count = 0;
    for i in 0..parts.len() {
        if !seen[i] {
            visit(parts, i, &mut seen);
            count += 1;
        }
    }
    count
}

pub(super) fn remove(parts: &mut Vec<Part>, at: usize) {
    let mut seen = vec![false; parts.len()];
    visit(parts, at, &mut seen);
    let mut marked = seen.into_iter();
    parts.retain(|_| !marked.next().unwrap());
}

/// Compact rectangular unions on insertion. Keep smaller pieces where a
/// merge would exceed the 32-block per-part limit or fill an empty corner.
pub(super) fn add(parts: &mut Vec<Part>, part: Part) {
    let mut new = bounds(part);
    let mut i = 0;
    while i < parts.len() {
        let old = bounds(parts[i]);
        if old.contains(new.min) && old.contains(new.max) {
            return;
        }
        if new.contains(old.min) && new.contains(old.max) {
            parts.remove(i);
            continue;
        }
        let shared = (0..3)
            .filter(|&k| old.min[k] == new.min[k] && old.max[k] == new.max[k])
            .count();
        if shared == 2 && touches(old, new) {
            let lo = [0, 1, 2].map(|k| old.min[k].min(new.min[k]));
            let hi = [0, 1, 2].map(|k| old.max[k].max(new.max[k]));
            if (0..3).all(|k| hi[k].abs_diff(lo[k]) < 32) {
                new = GlueBox::span(lo, hi);
                parts.remove(i);
                i = 0;
                continue;
            }
        }
        i += 1;
    }
    parts.push([new.min, new.max]);
}

/// Transfer single-cell parts as well when their other endpoint lies across
/// a seam. `minimised` alone drops these and silently breaks L-shaped hulls.
pub(super) fn lift(parts: &mut Vec<Part>, positions: &[Pos], origin: Pos) -> Vec<Part> {
    let mut carried = Vec::new();
    let occupied: HashSet<_> = positions
        .iter()
        .copied()
        .filter(|&p| contains(parts, p))
        .collect();
    parts.retain(|&part| {
        let zone = bounds(part);
        let captured = minimised(&zone, positions).or_else(|| {
            let pos = positions.iter().copied().find(|&p| zone.contains(p))?;
            Dir::ALL
                .iter()
                .any(|d| {
                    let n = d.normal();
                    occupied.contains(&[0, 1, 2].map(|i| pos[i] + n[i]))
                })
                .then_some(GlueBox::span(pos, pos))
        });
        if let Some(captured) = captured {
            let local = captured.relative_to(origin);
            carried.push([local.min, local.max]);
            false
        } else {
            true
        }
    });
    carried
}

/// Keep the authoritative in-memory selection unchanged if the save fails.
pub(super) fn edit<R>(
    host: &dyn ServerHost,
    s: &mut State,
    dim: &str,
    modify: impl FnOnce(&mut Vec<Part>) -> R,
) -> Result<R, Text> {
    let mut parts = s.glued_boxes.get(dim).cloned().unwrap_or_default();
    let result = modify(&mut parts);
    let before = s.glued_boxes.insert(dim.to_owned(), parts);
    if let Err(err) = persist(host, s) {
        if let Some(before) = before {
            s.glued_boxes.insert(dim.to_owned(), before);
        } else {
            s.glued_boxes.remove(dim);
        }
        return Err(err);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridging_overlaps_and_reversed_boxes_merge_without_filling_empty_corners() {
        let mut parts = Vec::new();
        for part in [
            [[3, 0, 0], [4, 0, 0]],
            [[1, 0, 0], [0, 0, 0]],
            [[1, 0, 0], [2, 0, 0]],
        ] {
            add(&mut parts, part);
        }
        assert_eq!(parts, [[[0; 3], [4, 0, 0]]]);
        add(&mut parts, [[2, 1, 0], [2, 2, 0]]);
        add(&mut parts, [[3, 3, 0]; 2]);
        assert_eq!(count(&parts), 2);
        assert!(connected(&parts, [2, 0, 0], [2, 1, 0]));
        assert!(!connected(&parts, [2, 1, 0], [3, 1, 0]));
        let mut restored: Vec<Part> =
            serde_json::from_slice(&serde_json::to_vec(&parts).unwrap()).unwrap();
        remove(&mut restored, 1);
        assert_eq!(restored, [[[3, 3, 0]; 2]]);
    }

    #[test]
    fn single_cell_seam_survives_lift_and_an_unrelated_zone_stays_put() {
        let mut parts = vec![[[0; 3], [1, 0, 0]], [[1, 1, 0]; 2], [[8; 3]; 2]];
        let local = lift(&mut parts, &[[0; 3], [1, 0, 0], [1, 1, 0]], [1, 0, 0]);
        assert_eq!(parts, [[[8; 3]; 2]]);
        assert!(connected(&local, [0; 3], [0, 1, 0]));
        assert_eq!(count(&local), 1);
    }
}
