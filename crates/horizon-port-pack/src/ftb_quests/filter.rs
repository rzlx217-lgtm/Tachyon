//! FTB Filter System's smart filters, as an item's `ftbfiltersystem:filter`
//! component writes them: `or(item(create:cogwheel)item_tag(c:potions))`.

/// The ids and `#tags` any of which passes `filter`. None for a filter that
/// is more than such a list (`not`, `and` of several, `component`, `mod`).
pub fn any_of(filter: &str) -> Option<Vec<String>> {
    let (found, rest) = one(filter.trim(), 0)?;
    rest.trim().is_empty().then_some(found)
}

/// The filter `text` starts with, and what follows it.
fn one(text: &str, depth: usize) -> Option<(Vec<String>, &str)> {
    if depth > 16 {
        return None;
    }
    let (name, rest) = text.split_once('(')?;
    match name.trim() {
        kind @ ("item" | "item_tag") => {
            let (id, rest) = rest.split_once(')')?;
            let tag = if kind == "item_tag" { "#" } else { "" };
            Some((vec![format!("{tag}{}", id.trim())], rest))
        }
        kind @ ("or" | "and") => {
            let mut found = Vec::new();
            let mut members = 0;
            let mut rest = rest.trim_start();
            loop {
                if let Some(rest) = rest.strip_prefix(')') {
                    // `and` of one filter is that filter.
                    let listed = members > 0 && (kind == "or" || members == 1);
                    return listed.then_some((found, rest));
                }
                let (more, after) = one(rest, depth + 1)?;
                found.extend(more);
                members += 1;
                rest = after.trim_start();
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_of_items_and_tags_are_read_and_the_rest_refused() {
        let read = |filter: &str| any_of(filter).map(|ids| ids.join(" "));
        assert_eq!(
            read("or(item(create:cogwheel)item(create:large_cogwheel))").as_deref(),
            Some("create:cogwheel create:large_cogwheel")
        );
        assert_eq!(
            read("or(item_tag(c:tools/knife)and(item(a:b)))").as_deref(),
            Some("#c:tools/knife a:b")
        );
        assert_eq!(read("item_tag(c:potions)").as_deref(), Some("#c:potions"));
        for other in [
            "",
            "or()",
            "not(item(a:b))",
            "and(item(a:b)item_tag(c:d))",
            "or(item(a:b)",
            "item(a:b)item(c:d)",
            "mod(create)",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }
}
