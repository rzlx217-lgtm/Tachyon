//! FTB Quests' text as the plain text the quest book shows.
use serde_json::Value;

/// `text` without its formatting: `&6` and `§6` codes, `&#RRGGBB` colours and
/// the `\&` that stands for a plain `&`. A line that is a JSON text component
/// gives its words.
pub fn plain(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with(['{', '['])
        && let Ok(component) = serde_json::from_str::<Value>(trimmed)
    {
        let mut words = String::new();
        collect(&component, &mut words);
        return plain(&words);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        rest = match c {
            '\\' if after.starts_with('&') => {
                out.push('&');
                &after[1..]
            }
            '&' | '§'
                if after.starts_with(|c| matches!(c, '0'..='9' | 'a'..='f' | 'k'..='o' | 'r')) =>
            {
                &after[1..]
            }
            '&' if is_colour(after) => &after[7..],
            _ => {
                out.push(c);
                after
            }
        };
    }
    out.trim().to_owned()
}

fn is_colour(text: &str) -> bool {
    text.strip_prefix('#')
        .and_then(|hex| hex.get(..6))
        .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn collect(component: &Value, words: &mut String) {
    match component {
        Value::String(text) => words.push_str(text),
        Value::Array(parts) => parts.iter().for_each(|part| collect(part, words)),
        Value::Object(fields) => {
            for key in ["text", "fallback", "extra"] {
                if let Some(part) = fields.get(key) {
                    collect(part, words);
                }
            }
        }
        _ => {}
    }
}

/// A line that is one of the book's own marks: `{@pagebreak}`, `{image:…}`.
pub fn is_mark(line: &str) -> bool {
    let line = line.trim();
    line.ends_with('}')
        && ["{@", "{image:", "{open_url:"]
            .iter()
            .any(|m| line.starts_with(m))
}

/// The name to show for an id nobody titled: `create:andesite_alloy` is
/// "Andesite Alloy".
pub fn name_of(id: &str) -> String {
    let path = id.rsplit([':', '/']).next().unwrap_or(id);
    let words = path.split('_').filter(|word| !word.is_empty());
    let capital = |word: &str| {
        let mut letters = word.chars();
        letters.next().map_or(String::new(), |first| {
            first.to_uppercase().chain(letters).collect()
        })
    };
    words.map(capital).collect::<Vec<String>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_goes_and_ampersands_stay() {
        assert_eq!(plain(" &6&n&lFarming and Food"), "Farming and Food");
        assert_eq!(plain("&e Gadgets \\& Gizmos&r"), "Gadgets & Gizmos");
        assert_eq!(plain("§aGo &#FF00aanow & then"), "Go now & then");
        assert_eq!(
            plain(r#"["", {"text": "See ", "color": "red"}, {"text": "&9this"}]"#),
            "See this"
        );
        assert_eq!(plain("[not json"), "[not json");
        assert!(is_mark("{@pagebreak}") && !is_mark("{curly} words"));
        assert_eq!(name_of("create:andesite_alloy"), "Andesite Alloy");
        assert_eq!(name_of("#c:tools/knife"), "Knife");
    }
}
