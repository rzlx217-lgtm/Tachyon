//! The SNBT FTB Library writes: entries end at a line break as well as at a
//! comma, and keys such as `quest.0013FD56165BCB86.title` are bare. Read into
//! JSON values, the number suffixes dropped.
use serde_json::{Map, Number, Value};

/// Deeper than any quest file nests; stops a crafted file before the stack
/// runs out.
const MAX_DEPTH: usize = 64;

pub fn parse(text: &str) -> Result<Value, String> {
    let mut parser = Parser {
        text: text.strip_prefix('\u{feff}').unwrap_or(text),
        at: 0,
    };
    let value = parser.value(0)?;
    parser.skip();
    match parser.peek() {
        None => Ok(value),
        Some(c) => Err(parser.error(&format!("unexpected `{c}` after the end"))),
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn error(&self, message: &str) -> String {
        let line = self.text[..self.at].matches('\n').count() + 1;
        format!("line {line}: {message}")
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn take(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.at += c.len_utf8();
        }
        found
    }

    /// Past spaces, line breaks and the commas between entries.
    fn skip(&mut self) {
        while self.peek().is_some_and(|c| c.is_whitespace() || c == ',') {
            self.next();
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err(self.error("nested too deep"));
        }
        self.skip();
        match self.peek() {
            None => Err(self.error("the file ends where a value should be")),
            Some('{') => self.compound(depth),
            Some('[') => self.list(depth),
            Some('"' | '\'') => self.quoted().map(Value::String),
            Some(_) => {
                let word = self.bare(false);
                if word.is_empty() {
                    return Err(self.error("a value is missing"));
                }
                Ok(scalar(word))
            }
        }
    }

    fn compound(&mut self, depth: usize) -> Result<Value, String> {
        self.next();
        let mut entries = Map::new();
        loop {
            self.skip();
            let key = match self.peek() {
                None => return Err(self.error("a `{` is never closed")),
                Some('}') => {
                    self.next();
                    return Ok(Value::Object(entries));
                }
                Some('"' | '\'') => self.quoted()?,
                Some(_) => self.bare(true).to_owned(),
            };
            self.skip();
            if key.is_empty() || !self.take(':') {
                return Err(self.error(&format!("`:` expected after the key `{key}`")));
            }
            entries.insert(key, self.value(depth + 1)?);
        }
    }

    fn list(&mut self, depth: usize) -> Result<Value, String> {
        self.next();
        // `[I; 1, 2]`: an int, long or byte array.
        let rest = &self.text[self.at..];
        if ["I;", "L;", "B;"].iter().any(|kind| rest.starts_with(kind)) {
            self.at += 2;
        }
        let mut entries = Vec::new();
        loop {
            self.skip();
            match self.peek() {
                None => return Err(self.error("a `[` is never closed")),
                Some(']') => {
                    self.next();
                    return Ok(Value::Array(entries));
                }
                Some(_) => entries.push(self.value(depth + 1)?),
            }
        }
    }

    fn bare(&mut self, key: bool) -> &str {
        let start = self.at;
        while self.peek().is_some_and(|c| {
            !(c.is_whitespace() || matches!(c, ',' | '{' | '}' | '[' | ']') || (key && c == ':'))
        }) {
            self.next();
        }
        &self.text[start..self.at]
    }

    fn quoted(&mut self) -> Result<String, String> {
        let quote = self.next();
        let mut out = String::new();
        loop {
            match self.next() {
                None => return Err(self.error("a string is never closed")),
                c if c == quote => return Ok(out),
                Some('\\') => match self.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('u') => {
                        let code = self
                            .text
                            .get(self.at..self.at + 4)
                            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                            .ok_or_else(|| self.error("`\\u` needs four hex digits"))?;
                        self.at += 4;
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    Some(c) => out.push(c),
                    None => return Err(self.error("a string is never closed")),
                },
                Some(c) => out.push(c),
            }
        }
    }
}

/// `true`, a number with or without its suffix (`6L`, `1.5d`), else a string.
fn scalar(word: &str) -> Value {
    match word {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        _ => {}
    }
    let whole = word.strip_suffix(['b', 'B', 's', 'S', 'l', 'L']);
    if let Ok(n) = whole.unwrap_or(word).parse::<i64>() {
        return Value::Number(n.into());
    }
    let digits = word.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(word);
    // `parse` also takes `nan` and `infinity`, which are words here.
    if digits.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
        && let Some(n) = digits.parse().ok().and_then(Number::from_f64)
    {
        return Value::Number(n);
    }
    Value::String(word.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_what_ftb_library_writes() {
        let text = "{\n\tid: \"68332475542ACEA2\"\n\timages: [ ]\n\tquests: [\n\t\t{\n\t\t\tcount: 10L\n\t\t\titem: { count: 1, id: \"create:shaft\" }\n\t\t\tx: -4.5d\n\t\t}\n\t\t{ optional: true }\n\t]\n\tposition: [I; 1, -2, 3]\n\tquest.0013.title: \"Gadgets \\\\& \\\"Gizmos\\\" \\u00e9\"\n\ttable_id: 5249651026717322459L\n}\n";
        assert_eq!(
            parse(text).unwrap(),
            json!({
                "id": "68332475542ACEA2",
                "images": [],
                "quests": [
                    { "count": 10, "item": { "count": 1, "id": "create:shaft" }, "x": -4.5 },
                    { "optional": true },
                ],
                "position": [1, -2, 3],
                "quest.0013.title": "Gadgets \\& \"Gizmos\" é",
                "table_id": 5_249_651_026_717_322_459_i64,
            })
        );
    }

    #[test]
    fn a_broken_file_says_where() {
        assert_eq!(
            parse("{\n\ta: 1\n\tb 2\n}").unwrap_err(),
            "line 3: `:` expected after the key `b`"
        );
        for bad in [
            "",
            "{",
            "{a:",
            "{a: [1",
            "{a: \"x",
            "{} x",
            "{a: \"\\u12\"}",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&"[".repeat(100_000)).is_err());
    }
}
