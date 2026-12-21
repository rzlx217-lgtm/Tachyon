//! Compare quads from the mapped Java 1.21.1 FaceBakery to Tachyon's real baker.
//! Permit different starting corners, never reversed winding or a UV shuffle.
use super::*;
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
struct Face {
    sprite: String,
    vertices: [[f32; 5]; 4],
}

impl Face {
    fn matches(&self, q: &ModelQuad) -> bool {
        self.sprite == q.material.sprite
            && (0..4).any(|shift| {
                (0..4).all(|i| {
                    let j = (i + shift) % 4;
                    self.vertices[i]
                        .iter()
                        .zip(q.positions[j].iter().chain(&q.uv[j]))
                        .all(|(a, b)| (a - b).abs() < 1e-5)
                })
            })
    }
}

pub struct Oracle {
    original: BTreeMap<String, Vec<Face>>,
    tested: BTreeSet<String>,
    failures: Vec<String>,
}

impl Oracle {
    pub fn load(path: std::ffi::OsString) -> Self {
        Self {
            original: serde_json::from_slice(&fs::read(path).unwrap()).unwrap(),
            tested: BTreeSet::new(),
            failures: vec![],
        }
    }
    pub fn compare(&mut self, id: &str, rotation: [u8; 3], quads: &[ModelQuad]) {
        let [x, y, z] = rotation.map(|n| u16::from(n) * 90);
        assert_eq!(z, 0);
        let key = format!("{id}/{x}/{y}");
        if !self.tested.insert(key.clone()) {
            return;
        }
        let Some(expected) = self.original.get(&key) else {
            self.failures.push(format!("missing reference for {key}"));
            return;
        };
        let mut remaining: Vec<_> = quads.iter().collect();
        for face in expected {
            if let Some(idx) = remaining.iter().position(|q| face.matches(q)) {
                remaining.swap_remove(idx);
            } else {
                if self.failures.len() < 2 {
                    eprintln!(
                        "{key} expected {} {:?} actual {:?}",
                        face.sprite,
                        face.vertices,
                        remaining
                            .iter()
                            .filter(|q| q.material.sprite == face.sprite)
                            .take(2)
                            .map(|q| (&q.positions, &q.uv))
                            .collect::<Vec<_>>()
                    );
                }
                self.failures.push(key);
                return;
            }
        }
        if !remaining.is_empty() {
            self.failures.push(key);
        }
    }
    pub fn finish(self) {
        let missing: Vec<_> = self
            .original
            .keys()
            .filter(|k| !self.tested.contains(*k))
            .collect();
        println!(
            "Compared {} model transforms, {} Java quads, {} differences, {} not exercised",
            self.tested.len(),
            self.original.values().map(Vec::len).sum::<usize>(),
            self.failures.len(),
            missing.len()
        );
        assert!(
            self.failures.is_empty(),
            "{:?}",
            &self.failures[..self.failures.len().min(12)]
        );
        assert!(missing.is_empty(), "{missing:?}");
    }
}
