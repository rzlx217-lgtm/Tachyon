//! JEI's search bar syntax:
//!
//! | Input        | Matches                                  |
//! |--------------|------------------------------------------|
//! | `stick`      | display name contains "stick"            |
//! | `@create`    | mod id or mod name contains "create"     |
//! | `#fuel`      | a tooltip line contains "fuel"           |
//! | `$planks`    | one of the item's tags contains "planks" |
//! | `&minecraft:oak_log` | the item's id contains the text  |
//! | `-word`      | negates any of the above                 |
//! | `"two words"`| a quoted phrase is one term              |
//! | `a | b`      | either group matches                     |
//!
//! All text is matched case-insensitively. Terms in one group must all match.

use crate::jei::model::Id;

#[derive(Clone, Debug)]
pub struct Entry {
    pub stack: Option<mod_api::ItemStack>,
    pub components: String,
    pub id: Id,
    pub name: String,
    pub mod_name: String,
    pub tooltip: Vec<String>,
    pub tags: Vec<Id>,
    // Lowercased copies, built once so typing in the search bar stays cheap.
    lc_name: String,
    lc_mod: String,
    lc_tooltip: String,
    lc_tags: String,
    lc_id: String,
}

impl Entry {
    pub fn new(id: Id, name: &str, mod_name: &str, tooltip: Vec<String>, tags: Vec<Id>) -> Entry {
        let lc_tooltip = tooltip.join("\n").to_lowercase();
        let lc_tags = tags
            .iter()
            .map(|t| t.0.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        Entry {
            lc_name: name.to_lowercase(),
            lc_mod: format!("{} {}", id.namespace(), mod_name).to_lowercase(),
            lc_id: id.0.clone(),
            lc_tooltip,
            lc_tags,
            id,
            name: name.to_string(),
            mod_name: mod_name.to_string(),
            tooltip,
            tags,
            stack: None,
            components: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Field {
    Name,
    Mod,
    Tooltip,
    Tag,
    Id,
}

#[derive(Clone, Debug, PartialEq)]
struct Term {
    field: Field,
    text: String,
    negate: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Query {
    groups: Vec<Vec<Term>>,
}

impl Query {
    pub fn parse(input: &str) -> Query {
        let mut groups = vec![];
        for part in split_or(input) {
            let terms: Vec<Term> = tokenize(&part).into_iter().filter_map(term).collect();
            if !terms.is_empty() {
                groups.push(terms);
            }
        }
        Query { groups }
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn matches(&self, e: &Entry) -> bool {
        if self.groups.is_empty() {
            return true;
        }
        self.groups
            .iter()
            .any(|g| g.iter().all(|t| term_matches(t, e)))
    }

    /// Filters a list, keeping its order (the panel's order).
    pub fn filter<'a>(&self, entries: &'a [Entry]) -> Vec<&'a Entry> {
        entries.iter().filter(|e| self.matches(e)).collect()
    }
}

fn term_matches(t: &Term, e: &Entry) -> bool {
    let hay = match t.field {
        Field::Name => &e.lc_name,
        Field::Mod => &e.lc_mod,
        Field::Tooltip => &e.lc_tooltip,
        Field::Tag => &e.lc_tags,
        Field::Id => &e.lc_id,
    };
    hay.contains(&t.text) != t.negate
}

fn split_or(input: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in input.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                out.last_mut().unwrap().push(c);
            }
            '|' if !quoted => out.push(String::new()),
            _ => out.last_mut().unwrap().push(c),
        }
    }
    out
}

fn tokenize(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn term(tok: String) -> Option<Term> {
    let mut s = tok.as_str();
    let negate = s.starts_with('-') && s.len() > 1;
    if negate {
        s = &s[1..];
    }
    let (field, rest) = match s.chars().next()? {
        '@' => (Field::Mod, &s[1..]),
        '#' => (Field::Tooltip, &s[1..]),
        '$' => (Field::Tag, &s[1..]),
        '&' => (Field::Id, &s[1..]),
        _ => (Field::Name, s),
    };
    if rest.is_empty() {
        return None; // a lone prefix while typing matches everything
    }
    Some(Term {
        field,
        text: rest.to_lowercase(),
        negate,
    })
}
