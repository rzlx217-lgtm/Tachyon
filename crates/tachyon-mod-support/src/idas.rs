//! Resolve the weighted entrance templates of Integrated Dungeons and Structures.
//! The caller supplies resource-pack precedence and active mod IDs. Checking the
//! presence of an NBT entry does not decode it, run processors or place blocks.

use serde::Deserialize;

#[derive(Debug, PartialEq, Eq)]
pub struct Template {
    /// Archive-relative path, including the namespace and `.nbt` extension.
    pub path: String,
    pub weight: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    MissingMod(String),
    Resolved {
        /// The selected pool key, including any active mod substitution.
        pool: String,
        templates: Vec<Template>,
    },
}

#[derive(Deserialize)]
struct Structure {
    #[serde(rename = "type")]
    kind: String,
    start_pool: String,
    required_mods: Option<String>,
    change_pool_mods: Option<String>,
    new_pool: Option<String>,
}

#[derive(Deserialize)]
struct Pool {
    fallback: String,
    elements: Vec<Weighted>,
}

#[derive(Deserialize)]
struct Weighted {
    weight: u32,
    element: Element,
}

#[derive(Deserialize)]
struct Element {
    element_type: String,
    location: String,
}

fn valid_part(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(&c))
}

fn data_path(id: &str, category: &str, ext: &str) -> Result<String, String> {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    if !valid_part(namespace) || !path.split('/').all(valid_part) {
        return Err(format!("invalid resource location {id:?}"));
    }
    Ok(format!("data/{namespace}/{category}/{path}.{ext}"))
}

fn single_mod(id: Option<String>) -> Result<String, String> {
    id.filter(|value| valid_part(value))
        .ok_or_else(|| "expected a single mod ID".into())
}

/// Return all candidates for the starting piece, preserving pool order and
/// weight. The registry key comes from the file path, as some IDAS pool names
/// differ from their actual keys. Both callbacks receive full archive paths.
pub fn resolve_start(
    structure_json: &[u8],
    mod_loaded: impl Fn(&str) -> bool,
    read_pool: impl FnOnce(&str) -> Result<Vec<u8>, String>,
    has_template: impl Fn(&str) -> bool,
) -> Result<Start, String> {
    let structure: Structure = serde_json::from_slice(structure_json).map_err(|e| e.to_string())?;
    let mut pool_id = structure.start_pool;
    match structure.kind.as_str() {
        "integrated_api:generic_structure"
        | "integrated_api:nether_structure"
        | "integrated_api:over_lava_nether_structure" => (),
        "integrated_api:optional_dependency_structure" => {
            let id = single_mod(structure.required_mods)?;
            if !mod_loaded(&id) {
                return Ok(Start::MissingMod(id));
            }
        }
        "integrated_api:mod_adaptive_structure" => {
            let id = single_mod(structure.change_pool_mods)?;
            let alternate = structure.new_pool.ok_or("missing new_pool")?;
            if mod_loaded(&id) {
                pool_id = alternate;
            }
        }
        other => return Err(format!("unsupported IDAS structure type {other}")),
    }
    let path = data_path(&pool_id, "worldgen/template_pool", "json")?;
    let bytes = read_pool(&path).map_err(|e| format!("{path}: {e}"))?;
    let pool: Pool = serde_json::from_slice(&bytes).map_err(|e| format!("{path}: {e}"))?;
    if pool.fallback != "minecraft:empty" {
        return Err(format!("{path}: unsupported fallback {}", pool.fallback));
    }
    if pool.elements.is_empty() {
        return Err(format!("{path}: empty starting pool"));
    }
    let mut templates = Vec::with_capacity(pool.elements.len());
    for Weighted { weight, element } in pool.elements {
        if element.element_type != "integrated_api:integrated_api_single_pool_element" {
            return Err(format!(
                "{path}: unsupported pool element {}",
                element.element_type
            ));
        }
        if weight == 0 {
            return Err(format!("{path}: zero template weight"));
        }
        let nbt = data_path(&element.location, "structure", "nbt")?;
        if !has_template(&nbt) {
            return Err(format!("{path}: missing template {nbt}"));
        }
        templates.push(Template { path: nbt, weight });
    }
    Ok(Start::Resolved {
        pool: pool_id,
        templates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONAL: &[u8] = br#"{
        "type":"integrated_api:optional_dependency_structure",
        "required_mods":"sorcery", "start_pool":"castle:gate/main"
    }"#;
    const POOL: &[u8] = br#"{
        "fallback":"minecraft:empty", "elements":[
          {"weight":3,"element":{"element_type":"integrated_api:integrated_api_single_pool_element","location":"castle:gate/large"}},
          {"weight":1,"element":{"element_type":"integrated_api:integrated_api_single_pool_element","location":"ruins:gate/small"}}
        ]
    }"#;

    #[test]
    fn optional_gate_skips_missing_mod_before_opening_any_resources() {
        let start = resolve_start(OPTIONAL, |_| false, |_| panic!(), |_| panic!()).unwrap();
        assert_eq!(start, Start::MissingMod("sorcery".into()));
        let start = resolve_start(
            OPTIONAL,
            |id| id == "sorcery",
            |file| {
                assert_eq!(file, "data/castle/worldgen/template_pool/gate/main.json");
                Ok(POOL.to_vec())
            },
            |_| true,
        )
        .unwrap();
        assert_eq!(
            start,
            Start::Resolved {
                pool: "castle:gate/main".into(),
                templates: vec![
                    Template {
                        path: "data/castle/structure/gate/large.nbt".into(),
                        weight: 3
                    },
                    Template {
                        path: "data/ruins/structure/gate/small.nbt".into(),
                        weight: 1
                    },
                ]
            }
        );
    }

    #[test]
    fn adaptive_structure_switches_pool_and_rejects_partial_results() {
        let adaptive = br#"{
          "type":"integrated_api:mod_adaptive_structure", "start_pool":"castle:main",
          "change_pool_mods":"sorcery", "new_pool":"castle:magic"
        }"#;
        for (loaded, expected) in [(false, "main"), (true, "magic")] {
            let error = resolve_start(
                adaptive,
                |_| loaded,
                |path| {
                    assert_eq!(
                        path,
                        format!("data/castle/worldgen/template_pool/{expected}.json")
                    );
                    Ok(POOL.to_vec())
                },
                |path| path.starts_with("data/castle/"),
            )
            .unwrap_err();
            assert!(error.contains("data/ruins/structure/gate/small.nbt"));
        }
    }

    #[test]
    fn refuses_invalid_paths_and_unhandled_elements() {
        let bad =
            br#"{"type":"integrated_api:generic_structure","start_pool":"castle:../outside"}"#;
        assert!(resolve_start(bad, |_| true, |_| panic!(), |_| panic!()).is_err());
        let unsupported = br#"{"fallback":"minecraft:empty","elements":[
          {"weight":1,"element":{"element_type":"test:unknown","location":"castle:gate"}}
        ]}"#;
        let error = resolve_start(
            OPTIONAL,
            |_| true,
            |_| Ok(unsupported.to_vec()),
            |_| panic!(),
        )
        .unwrap_err();
        assert!(error.contains("test:unknown"));
    }
}
