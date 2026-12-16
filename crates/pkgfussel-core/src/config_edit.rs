//! Single settings of package manager config files, read and changed in place: every other line,
//! comment and blank line of the file stays as it was.
//!
//! A setting's comment is the one after its value on the same line or, when there is none, the
//! comment lines right above it. A new one-line comment goes after the value, a longer one above.

use crate::{ConfigEntry, ConfigFormat, ConfigValue, Error, Result};
use std::ops::Range;

mod arguments;
mod xml;

/// The settings of `text`. YAML files show their top-level keys only; anything nested is
/// [`ConfigValue::Complex`] and can only be changed as text.
pub fn read(format: ConfigFormat, text: &str) -> Result<Vec<ConfigEntry>> {
    match format {
        ConfigFormat::Ini => Ok(lined::read::<Ini>(text)),
        ConfigFormat::YarnClassic => Ok(lined::read::<Yarn>(text)),
        ConfigFormat::Yaml => Ok(lined::read::<Yaml>(text)),
        ConfigFormat::Toml => toml::read(text),
        ConfigFormat::Json => json::read(text),
        ConfigFormat::Xml => xml::read(text),
        ConfigFormat::Arguments => Ok(arguments::read(text)),
    }
}

/// `text` with the setting `key` set to `value`, or removed with its comment on `None`.
pub fn set(format: ConfigFormat, text: &str, key: &[String], value: Option<&ConfigValue>) -> Result<String> {
    check(key)?;
    if matches!(value, Some(ConfigValue::Complex { .. })) {
        return Err(Error::invalid("This value can only be changed as text"));
    }
    match format {
        ConfigFormat::Ini => lined::set::<Ini>(text, single(key)?, value),
        ConfigFormat::YarnClassic => lined::set::<Yarn>(text, single(key)?, value),
        ConfigFormat::Yaml => lined::set::<Yaml>(text, single(key)?, value),
        ConfigFormat::Toml => toml::set(text, key, value),
        ConfigFormat::Json => json::set(text, single(key)?, value),
        ConfigFormat::Xml => xml::set(text, key, value),
        ConfigFormat::Arguments => arguments::set(text, single(key)?, value),
    }
}

/// `text` with the comment of the setting `key` set to `comment`, or removed on `None`.
pub fn set_comment(format: ConfigFormat, text: &str, key: &[String], comment: Option<&str>) -> Result<String> {
    check(key)?;
    let comment = comment.map(str::trim).filter(|c| !c.is_empty());
    match format {
        ConfigFormat::Ini => lined::set_comment::<Ini>(text, single(key)?, comment),
        ConfigFormat::YarnClassic => lined::set_comment::<Yarn>(text, single(key)?, comment),
        ConfigFormat::Yaml => lined::set_comment::<Yaml>(text, single(key)?, comment),
        ConfigFormat::Toml => toml::set_comment(text, key, comment),
        ConfigFormat::Json => Err(Error::invalid("JSON has no comments")),
        ConfigFormat::Xml | ConfigFormat::Arguments => Err(Error::invalid("Comments of this file are changed as text")),
    }
}

fn check(key: &[String]) -> Result<()> {
    if key.is_empty() || key.iter().any(|k| k.trim().is_empty()) {
        return Err(Error::invalid("A setting needs a name"));
    }
    Ok(())
}

fn single(key: &[String]) -> Result<&str> {
    match key {
        [k] => Ok(k),
        _ => Err(Error::invalid("This file has no nested settings")),
    }
}

fn not_set(key: &[String]) -> Error {
    Error::not_found(format!("{} is not set; give it a value first", key.join(".")))
}

/// Splits `text` into lines that keep their line ends, so joining them gives `text` back.
fn lines(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(str::to_owned).collect()
}

/// A line without its line end, and the line end.
fn body(line: &str) -> (&str, &str) {
    let b = line.trim_end_matches(['\n', '\r']);
    (b, &line[b.len()..])
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            let inner = &s[1..s.len() - 1];
            return if q == '"' { inner.replace("\\\"", "\"").replace("\\\\", "\\") } else { inner.replace("''", "'") };
        }
    }
    s.to_owned()
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn is_plain_number(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// Where a comment starts in the value part `s`, with the space before it: a `mark` after
/// whitespace, outside the quotes of a quoted value.
fn comment_start(s: &str, marks: &[char]) -> Option<usize> {
    let lead = s.len() - s.trim_start().len();
    let mut from = lead;
    if let Some(q) = s[lead..].chars().next().filter(|c| *c == '"' || *c == '\'') {
        let close = s[lead + 1..].find(q)?;
        from = lead + 1 + close + 1;
    }
    let mut prev_space = from == 0 || s[..from].ends_with(char::is_whitespace);
    for (i, c) in s[from..].char_indices() {
        if marks.contains(&c) && prev_space {
            return Some(s[..from + i].trim_end().len());
        }
        prev_space = c.is_whitespace();
    }
    None
}

/// The text of a comment line or of the comment after a value: without the mark and one space.
fn comment_text(s: &str, marks: &[char]) -> String {
    let t = s.trim_start().trim_start_matches(marks);
    t.strip_prefix(' ').unwrap_or(t).trim_end().to_owned()
}

/// A setting of a line-based file: the lines it takes and where its comment starts on the first.
struct Item {
    key: String,
    lines: Range<usize>,
    value: ConfigValue,
    comment_at: Option<usize>,
}

/// How a line-based file is written.
trait Syntax {
    /// What starts a comment.
    const MARKS: &'static [char];
    fn items(lines: &[String]) -> Vec<Item>;
    /// The lines that set `key` to `value`.
    fn write(key: &str, value: &ConfigValue) -> Result<Vec<String>>;
}

mod lined {
    use super::*;

    fn is_comment<S: Syntax>(line: &str) -> bool {
        line.trim_start().starts_with(S::MARKS)
    }

    /// The comment lines right above line `start`.
    fn above<S: Syntax>(lines: &[String], start: usize) -> Range<usize> {
        let mut from = start;
        while from > 0 && is_comment::<S>(&lines[from - 1]) {
            from -= 1;
        }
        from..start
    }

    fn comment_of<S: Syntax>(lines: &[String], item: &Item) -> Option<String> {
        if let Some(at) = item.comment_at {
            return Some(comment_text(&body(&lines[item.lines.start]).0[at..], S::MARKS));
        }
        let above = above::<S>(lines, item.lines.start);
        (!above.is_empty())
            .then(|| lines[above].iter().map(|l| comment_text(l, S::MARKS)).collect::<Vec<_>>().join("\n"))
    }

    pub fn read<S: Syntax>(text: &str) -> Vec<ConfigEntry> {
        let lines = lines(text);
        let mut entries: Vec<ConfigEntry> = Vec::new();
        for item in S::items(&lines) {
            entries.retain(|e| e.key[0] != item.key);
            let comment = comment_of::<S>(&lines, &item);
            entries.push(ConfigEntry { key: vec![item.key], value: item.value, comment });
        }
        entries
    }

    fn comment_lines<S: Syntax>(comment: &str) -> Vec<String> {
        comment
            .lines()
            .map(|l| {
                if l.trim().is_empty() { S::MARKS[0].to_string() } else { format!("{} {}", S::MARKS[0], l.trim_end()) }
            })
            .collect()
    }

    /// Takes the lines of `range` out, and a blank line after them when one is left before.
    fn remove(lines: &mut Vec<String>, range: Range<usize>) {
        let mut end = range.end;
        let blank_before = range.start == 0 || lines[range.start - 1].trim().is_empty();
        if blank_before {
            while end < lines.len() && lines[end].trim().is_empty() {
                end += 1;
            }
        }
        lines.drain(range.start..end);
    }

    pub fn set<S: Syntax>(text: &str, key: &str, value: Option<&ConfigValue>) -> Result<String> {
        let mut lines = lines(text);
        let items: Vec<Item> = S::items(&lines).into_iter().filter(|i| i.key == key).collect();
        let Some(value) = value else {
            for item in items.iter().rev() {
                let from = above::<S>(&lines, item.lines.start).start;
                remove(&mut lines, from..item.lines.end);
            }
            return Ok(lines.concat());
        };
        let mut new = S::write(key, value)?;
        let Some(item) = items.last() else {
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push('\n');
            }
            lines.extend(new.into_iter().map(|l| format!("{l}\n")));
            return Ok(lines.concat());
        };
        // The comment after the old value stays after the new one.
        let (old, eol) = body(&lines[item.lines.start]);
        if let Some(at) = item.comment_at {
            new[0].push_str(&old[at..]);
        }
        let eol = if eol.is_empty() && item.lines.end == lines.len() { "" } else { "\n" };
        let count = new.len();
        let replaced: Vec<String> = new
            .into_iter()
            .enumerate()
            .map(|(i, l)| if i + 1 == count { format!("{l}{eol}") } else { format!("{l}\n") })
            .collect();
        lines.splice(item.lines.clone(), replaced);
        Ok(lines.concat())
    }

    pub fn set_comment<S: Syntax>(text: &str, key: &str, comment: Option<&str>) -> Result<String> {
        let mut lines = lines(text);
        let item = S::items(&lines).into_iter().rfind(|i| i.key == key).ok_or_else(|| not_set(&[key.to_owned()]))?;
        let start = item.lines.start;
        let above = above::<S>(&lines, start);
        let multi = comment.is_some_and(|c| c.contains('\n'));
        let (old, eol) = body(&lines[start]);
        let (base, space) = match item.comment_at {
            Some(at) => (&old[..at], {
                let rest = &old[at..];
                rest[..rest.len() - rest.trim_start().len()].to_owned()
            }),
            None => (old, " ".to_owned()),
        };
        let eol = eol.to_owned();
        if item.comment_at.is_some() || (above.is_empty() && !multi) {
            lines[start] = match comment {
                Some(c) if !multi => format!("{base}{space}{} {c}{eol}", S::MARKS[0]),
                _ => format!("{base}{eol}"),
            };
            if let Some(c) = comment.filter(|_| multi) {
                lines.splice(start..start, comment_lines::<S>(c).into_iter().map(|l| format!("{l}\n")));
            }
        } else {
            let new = comment.map(comment_lines::<S>).unwrap_or_default();
            lines.splice(above, new.into_iter().map(|l| format!("{l}\n")));
        }
        Ok(lines.concat())
    }
}

/// `.npmrc`: `key=value` lines, `#` and `;` comments.
struct Ini;

impl Syntax for Ini {
    const MARKS: &'static [char] = &['#', ';'];

    fn items(lines: &[String]) -> Vec<Item> {
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let (b, _) = body(line);
            let t = b.trim();
            if t.is_empty() || t.starts_with(Self::MARKS) {
                continue;
            }
            let (key, value, comment_at) = match b.find('=') {
                Some(eq) => {
                    let rest = &b[eq + 1..];
                    let at = comment_start(rest, Self::MARKS);
                    (b[..eq].trim(), unquote(&rest[..at.unwrap_or(rest.len())]), at.map(|a| eq + 1 + a))
                }
                None => {
                    let at = comment_start(b, Self::MARKS);
                    (b[..at.unwrap_or(b.len())].trim(), "true".to_owned(), at)
                }
            };
            out.push(Item { key: key.to_owned(), lines: i..i + 1, value: ConfigValue::Text { value }, comment_at });
        }
        out
    }

    fn write(key: &str, value: &ConfigValue) -> Result<Vec<String>> {
        let ConfigValue::Text { value } = value else {
            return Err(Error::invalid("This file takes a single value per setting"));
        };
        // Quoted where it would otherwise read back as a comment or lose its spaces.
        let plain =
            comment_start(value, Self::MARKS).is_none() && value.trim() == value && !value.starts_with(['"', '\'']);
        Ok(vec![format!("{key}={}", if plain { value.clone() } else { quoted(value) })])
    }
}

/// Yarn 1's `.yarnrc`: `key value` lines, either part may be quoted.
struct Yarn;

impl Syntax for Yarn {
    const MARKS: &'static [char] = &['#'];

    fn items(lines: &[String]) -> Vec<Item> {
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let (b, _) = body(line);
            let lead = b.len() - b.trim_start().len();
            let t = &b[lead..];
            if t.trim().is_empty() || t.starts_with('#') {
                continue;
            }
            let (key, key_len) = match t.strip_prefix('"').and_then(|r| r.find('"').map(|e| (r, e))) {
                Some((r, e)) => (r[..e].to_owned(), e + 2),
                None => {
                    let e = t.find(char::is_whitespace).unwrap_or(t.len());
                    (t[..e].to_owned(), e)
                }
            };
            let rest = &t[key_len..];
            let at = comment_start(rest, Self::MARKS);
            let value = unquote(&rest[..at.unwrap_or(rest.len())]);
            out.push(Item {
                key,
                lines: i..i + 1,
                value: ConfigValue::Text { value },
                comment_at: at.map(|a| lead + key_len + a),
            });
        }
        out
    }

    fn write(key: &str, value: &ConfigValue) -> Result<Vec<String>> {
        let ConfigValue::Text { value } = value else {
            return Err(Error::invalid("This file takes a single value per setting"));
        };
        let key = if key.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
            key.to_owned()
        } else {
            quoted(key)
        };
        let value =
            if value == "true" || value == "false" || is_plain_number(value) { value.clone() } else { quoted(value) };
        Ok(vec![format!("{key} {value}")])
    }
}

/// YAML, top-level keys only: a scalar, a list of scalars, or something nested left alone.
struct Yaml;

impl Yaml {
    /// A top-level key and where the rest of its line starts.
    fn key_of(line: &str) -> Option<(String, usize)> {
        if line.starts_with([' ', '\t', '#', '-']) || line.trim().is_empty() || line.starts_with("---") {
            return None;
        }
        let t = line.trim_end();
        if let Some(q) = t.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let end = t[1..].find(q)? + 1;
            t[end + 1..].starts_with(':').then(|| (t[1..end].to_owned(), end + 2))
        } else {
            let i = t.find(": ").or_else(|| t.ends_with(':').then(|| t.len() - 1))?;
            Some((t[..i].to_owned(), i + 1))
        }
    }

    /// A scalar as YAML writes it: plain where that reads back the same, quoted otherwise.
    fn scalar_text(s: &str) -> String {
        let plain = !s.is_empty()
            && !s.starts_with(|c: char| "-?:,[]{}#&*!|>'\"%@`~ ".contains(c))
            && !s.ends_with(' ')
            && !s.contains(": ")
            && !s.contains(" #")
            && !matches!(s.to_ascii_lowercase().as_str(), "null" | "yes" | "no" | "on" | "off" | "y" | "n");
        if plain { s.to_owned() } else { quoted(s) }
    }

    fn key_text(k: &str) -> String {
        if k.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) { k.to_owned() } else { quoted(k) }
    }
}

impl Syntax for Yaml {
    const MARKS: &'static [char] = &['#'];

    fn items(lines: &[String]) -> Vec<Item> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let (b, _) = body(&lines[i]);
            let Some((key, rest_at)) = Self::key_of(b) else {
                i += 1;
                continue;
            };
            // The block: the lines after the key that are indented or list items.
            let mut end = i + 1;
            let mut j = i + 1;
            while j < lines.len() {
                let l = &lines[j];
                if l.trim().is_empty() {
                    j += 1;
                } else if l.starts_with([' ', '\t', '-']) {
                    j += 1;
                    end = j;
                } else {
                    break;
                }
            }
            let rest = &b[rest_at.min(b.len())..];
            let at = comment_start(rest, Self::MARKS);
            let inline = rest[..at.unwrap_or(rest.len())].trim();
            let body_lines: Vec<&str> =
                lines[i + 1..end].iter().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
            let complex = || ConfigValue::Complex { text: lines[i..end].concat() };
            let value = if !inline.is_empty() && body_lines.is_empty() {
                match inline.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                    Some(items) if !items.contains(['[', '{']) => {
                        ConfigValue::List { items: items.split(',').map(unquote).filter(|s| !s.is_empty()).collect() }
                    }
                    _ if inline.starts_with(['{', '[', '|', '>', '&', '*']) => complex(),
                    _ => ConfigValue::Text { value: unquote(inline) },
                }
            } else if inline.is_empty()
                && !body_lines.is_empty()
                && body_lines.iter().all(|l| l.starts_with("- ") && !l[2..].contains(": "))
            {
                ConfigValue::List {
                    items: body_lines
                        .iter()
                        .map(|l| {
                            let item = &l[2..];
                            unquote(&item[..comment_start(item, Self::MARKS).unwrap_or(item.len())])
                        })
                        .collect(),
                }
            } else {
                complex()
            };
            out.push(Item { key, lines: i..end, value, comment_at: at.map(|a| rest_at + a) });
            i = end;
        }
        out
    }

    fn write(key: &str, value: &ConfigValue) -> Result<Vec<String>> {
        let key = Self::key_text(key);
        Ok(match value {
            ConfigValue::Text { value } => vec![format!("{key}: {}", Self::scalar_text(value))],
            ConfigValue::List { items } if items.is_empty() => vec![format!("{key}: []")],
            ConfigValue::List { items } => std::iter::once(format!("{key}:"))
                .chain(items.iter().map(|i| format!("  - {}", Self::scalar_text(i))))
                .collect(),
            ConfigValue::Complex { .. } => return Err(Error::invalid("This value can only be changed as text")),
        })
    }
}

/// TOML through `toml_edit`, which keeps comments and layout.
mod json {
    use super::*;
    use serde_json::{Map, Value};

    fn parse(text: &str) -> Result<Map<String, Value>> {
        if text.trim().is_empty() {
            return Ok(Map::new());
        }
        match serde_json::from_str(text) {
            Ok(Value::Object(map)) => Ok(map),
            Ok(_) => Err(Error::invalid("Not a JSON object")),
            Err(e) => Err(Error::invalid(format!("Not valid JSON: {e}"))),
        }
    }

    /// Indented by four spaces, as Composer writes it.
    pub fn pretty(value: &Value) -> String {
        let mut out = Vec::new();
        let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
        let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
        serde::Serialize::serialize(value, &mut serializer).expect("a JSON value serializes");
        String::from_utf8(out).expect("JSON is UTF-8")
    }

    fn value_of(value: &Value) -> ConfigValue {
        match value {
            Value::String(s) => ConfigValue::Text { value: s.clone() },
            Value::Bool(_) | Value::Number(_) => ConfigValue::Text { value: value.to_string() },
            Value::Array(items) if items.iter().all(Value::is_string) => {
                ConfigValue::List { items: items.iter().filter_map(Value::as_str).map(str::to_owned).collect() }
            }
            other => ConfigValue::Complex { text: pretty(other) },
        }
    }

    pub fn read(text: &str) -> Result<Vec<ConfigEntry>> {
        Ok(parse(text)?
            .iter()
            .map(|(key, value)| ConfigEntry { key: vec![key.clone()], value: value_of(value), comment: None })
            .collect())
    }

    /// Text that reads as a boolean or a number is written as one.
    fn typed(text: &str) -> Value {
        match text {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ if is_plain_number(text) => serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned())),
            _ => Value::String(text.to_owned()),
        }
    }

    pub fn set(text: &str, key: &str, value: Option<&ConfigValue>) -> Result<String> {
        let mut map = parse(text)?;
        match value {
            None => {
                map.shift_remove(key);
            }
            Some(ConfigValue::Text { value }) => {
                map.insert(key.to_owned(), typed(value));
            }
            Some(ConfigValue::List { items }) => {
                map.insert(key.to_owned(), Value::Array(items.iter().cloned().map(Value::String).collect()));
            }
            Some(ConfigValue::Complex { .. }) => return Err(Error::invalid("This value can only be changed as text")),
        }
        Ok(pretty(&Value::Object(map)))
    }
}

pub use json::pretty as pretty_json;

mod toml {
    use super::*;
    use toml_edit::{Array, Decor, DocumentMut, Item, Table, Value};

    fn parse(text: &str) -> Result<DocumentMut> {
        text.parse::<DocumentMut>().map_err(|e| Error::invalid(format!("Not valid TOML: {}", e.message())))
    }

    fn value_of(item: &Item) -> ConfigValue {
        let complex = || ConfigValue::Complex { text: item.to_string().trim().to_owned() };
        match item.as_value() {
            Some(Value::String(s)) => ConfigValue::Text { value: s.value().clone() },
            Some(Value::Boolean(b)) => ConfigValue::Text { value: b.value().to_string() },
            Some(Value::Integer(i)) => ConfigValue::Text { value: i.value().to_string() },
            Some(Value::Float(f)) => ConfigValue::Text { value: f.value().to_string() },
            Some(Value::Array(a)) => {
                match a.iter().map(|v| v.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>() {
                    Some(items) => ConfigValue::List { items },
                    None => complex(),
                }
            }
            _ => complex(),
        }
    }

    /// The comment lines at the end of a key's prefix: the ones right above it.
    fn above(prefix: &str) -> Vec<&str> {
        let lines: Vec<&str> = prefix.lines().collect();
        let start = lines.iter().rposition(|l| !l.trim_start().starts_with('#')).map_or(0, |i| i + 1);
        lines[start..].to_vec()
    }

    fn comment_of(key: &Decor, value: Option<&Decor>) -> Option<String> {
        let inline =
            value.and_then(|d| d.suffix()).and_then(|s| s.as_str()).filter(|s| s.trim_start().starts_with('#'));
        if let Some(s) = inline {
            return Some(comment_text(s, &['#']));
        }
        let above = above(key.prefix().and_then(|p| p.as_str()).unwrap_or(""));
        (!above.is_empty()).then(|| above.iter().map(|l| comment_text(l, &['#'])).collect::<Vec<_>>().join("\n"))
    }

    fn walk(table: &Table, path: &mut Vec<String>, out: &mut Vec<ConfigEntry>) {
        for (k, item) in table.iter() {
            path.push(k.to_owned());
            match item {
                Item::Table(t) => walk(t, path, out),
                Item::None => {}
                _ => {
                    let comment = table
                        .get_key_value(k)
                        .and_then(|(key, _)| comment_of(key.leaf_decor(), item.as_value().map(Value::decor)));
                    out.push(ConfigEntry { key: path.clone(), value: value_of(item), comment });
                }
            }
            path.pop();
        }
    }

    pub fn read(text: &str) -> Result<Vec<ConfigEntry>> {
        let doc = parse(text)?;
        let mut out = Vec::new();
        walk(doc.as_table(), &mut Vec::new(), &mut out);
        Ok(out)
    }

    fn typed(s: &str) -> Value {
        if s == "true" || s == "false" {
            Value::from(s == "true")
        } else if let Ok(i) = s.parse::<i64>()
            && is_plain_number(s)
        {
            Value::from(i)
        } else {
            Value::from(s)
        }
    }

    /// The table that holds `tables`, if it is there.
    fn table_at<'a>(doc: &'a mut DocumentMut, tables: &[String]) -> Option<&'a mut Table> {
        let mut table = doc.as_table_mut();
        for t in tables {
            table = table.get_mut(t).and_then(Item::as_table_mut)?;
        }
        Some(table)
    }

    pub fn set(text: &str, key: &[String], value: Option<&ConfigValue>) -> Result<String> {
        let mut doc = parse(text)?;
        let (name, tables) = key.split_last().expect("checked above");
        match value {
            None => {
                let Some(table) = table_at(&mut doc, tables) else { return Ok(text.to_owned()) };
                table.remove(name);
                // Tables left empty go too.
                for depth in (0..tables.len()).rev() {
                    let parent = table_at(&mut doc, &tables[..depth]).expect("walked above");
                    if parent.get(&tables[depth]).and_then(Item::as_table).is_some_and(Table::is_empty) {
                        parent.remove(&tables[depth]);
                    } else {
                        break;
                    }
                }
            }
            Some(v) => {
                let mut table = doc.as_table_mut();
                for t in tables {
                    let entry = table.entry(t).or_insert_with(|| Item::Table(Table::new()));
                    table = entry
                        .as_table_mut()
                        .ok_or_else(|| Error::invalid(format!("{t} is not a table; change it as text")))?;
                }
                let new = match v {
                    ConfigValue::Text { value } => typed(value),
                    ConfigValue::List { items } => Value::Array(items.iter().map(String::as_str).collect::<Array>()),
                    ConfigValue::Complex { .. } => unreachable!(),
                };
                match table.get_mut(name).and_then(Item::as_value_mut) {
                    // Keeps the comment and spacing around the old value.
                    Some(old) => {
                        let decor = old.decor().clone();
                        *old = new;
                        *old.decor_mut() = decor;
                    }
                    None => {
                        table.insert(name, Item::Value(new));
                    }
                }
            }
        }
        Ok(doc.to_string())
    }

    pub fn set_comment(text: &str, key: &[String], comment: Option<&str>) -> Result<String> {
        let mut doc = parse(text)?;
        let (name, tables) = key.split_last().expect("checked above");
        let table = table_at(&mut doc, tables).ok_or_else(|| not_set(key))?;
        let (mut k, item) = table.get_key_value_mut(name).ok_or_else(|| not_set(key))?;
        let value = item.as_value_mut().ok_or_else(|| Error::invalid("Only values take a comment here"))?;
        let multi = comment.is_some_and(|c| c.contains('\n'));
        let suffix = value.decor().suffix().and_then(|s| s.as_str()).unwrap_or("").to_owned();
        let prefix = k.leaf_decor().prefix().and_then(|p| p.as_str()).unwrap_or("").to_owned();
        let old_above = above(&prefix);
        let inline = suffix.trim_start().starts_with('#');
        let lines_of = |c: &str| {
            c.lines()
                .map(|l| if l.trim().is_empty() { "#\n".to_owned() } else { format!("# {}\n", l.trim_end()) })
                .collect::<String>()
        };
        if inline || (old_above.is_empty() && !multi) {
            match comment {
                Some(c) if !multi => value.decor_mut().set_suffix(format!(" # {c}")),
                _ => value.decor_mut().set_suffix(""),
            }
            if let Some(c) = comment.filter(|_| multi) {
                k.leaf_decor_mut().set_prefix(format!("{prefix}{}", lines_of(c)));
            }
        } else {
            // The prefix up to the comment lines right above the key, then the new ones.
            let keep: usize = prefix.lines().count() - old_above.len();
            let kept: String = prefix.split_inclusive('\n').take(keep).collect();
            k.leaf_decor_mut().set_prefix(format!("{kept}{}", comment.map(lines_of).unwrap_or_default()));
        }
        Ok(doc.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(v: &str) -> ConfigValue {
        ConfigValue::Text { value: v.into() }
    }

    fn list(items: &[&str]) -> ConfigValue {
        ConfigValue::List { items: items.iter().map(|s| s.to_string()).collect() }
    }

    fn k(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn ini_keeps_everything_else() {
        let src = "# registry\nregistry=https://a.example/\n; old\nsave-exact = true\n@x:registry=https://x.example/";
        let entries = read(ConfigFormat::Ini, src).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].value, text("true"));
        let out = set(ConfigFormat::Ini, src, &k(&["save-exact"]), Some(&text("false"))).unwrap();
        assert_eq!(
            out,
            "# registry\nregistry=https://a.example/\n; old\nsave-exact=false\n@x:registry=https://x.example/"
        );
        let out = set(ConfigFormat::Ini, &out, &k(&["engine-strict"]), Some(&text("true"))).unwrap();
        assert!(out.ends_with("@x:registry=https://x.example/\nengine-strict=true\n"));
        let out = set(ConfigFormat::Ini, &out, &k(&["registry"]), None).unwrap();
        // Its comment line goes along; the one of the next setting stays.
        assert!(!out.contains("a.example") && out.starts_with("; old\n"), "{out}");
        assert!(set(ConfigFormat::Ini, "", &k(&["a", "b"]), Some(&text("x"))).is_err());
    }

    #[test]
    fn yarn_classic_quotes_what_needs_it() {
        let src = "# yarn\nregistry \"https://a.example/\"\nnetwork-timeout 600000\n";
        let entries = read(ConfigFormat::YarnClassic, src).unwrap();
        assert_eq!(entries[0].value, text("https://a.example/"));
        assert_eq!(entries[1].value, text("600000"));
        let out = set(ConfigFormat::YarnClassic, src, &k(&["save-prefix"]), Some(&text("~"))).unwrap();
        assert!(out.ends_with("network-timeout 600000\nsave-prefix \"~\"\n"));
        let out = set(ConfigFormat::YarnClassic, &out, &k(&["@x:registry"]), Some(&text("https://x/"))).unwrap();
        assert!(out.ends_with("\"@x:registry\" \"https://x/\"\n"));
        assert_eq!(read(ConfigFormat::YarnClassic, &out).unwrap().last().unwrap().key, k(&["@x:registry"]));
    }

    #[test]
    fn yaml_changes_top_level_keys_only() {
        let src = "packages:\n  - apps/*\n  - 'packages/*'\n\n# how to link\nnodeLinker: isolated # default\ncatalog:\n  react: ^19.0.0\nonlyBuiltDependencies: [esbuild, \"sharp\"]\n";
        let entries = read(ConfigFormat::Yaml, src).unwrap();
        assert_eq!(entries[0].value, list(&["apps/*", "packages/*"]));
        assert_eq!(entries[1].value, text("isolated"));
        assert!(matches!(&entries[2].value, ConfigValue::Complex { text } if text.contains("react")));
        assert_eq!(entries[3].value, list(&["esbuild", "sharp"]));

        let out = set(ConfigFormat::Yaml, src, &k(&["nodeLinker"]), Some(&text("hoisted"))).unwrap();
        assert!(out.contains("# how to link\nnodeLinker: hoisted # default\ncatalog:\n  react: ^19.0.0\n"), "{out}");
        let out = set(ConfigFormat::Yaml, &out, &k(&["savePrefix"]), Some(&text("~"))).unwrap();
        assert!(out.ends_with("savePrefix: \"~\"\n"), "{out}");
        let out = set(ConfigFormat::Yaml, &out, &k(&["onlyBuiltDependencies"]), Some(&list(&["esbuild"]))).unwrap();
        assert!(out.contains("onlyBuiltDependencies:\n  - esbuild\nsavePrefix"), "{out}");
        let out = set(ConfigFormat::Yaml, &out, &k(&["packages"]), None).unwrap();
        assert!(out.starts_with("# how to link\n"), "{out}");
        assert_eq!(
            read(ConfigFormat::Yaml, &out).unwrap().iter().find(|e| e.key == k(&["savePrefix"])).unwrap().value,
            text("~")
        );
    }

    #[test]
    fn toml_keeps_comments_and_creates_tables() {
        let src = "# bun\n[install]\n# pin versions\nexact = false # for now\nregistry = \"https://a.example/\"\n\n[install.scopes]\nx = { url = \"https://x/\" }\n";
        let entries = read(ConfigFormat::Toml, src).unwrap();
        assert_eq!(
            entries[0],
            ConfigEntry { key: k(&["install", "exact"]), value: text("false"), comment: Some("for now".into()) }
        );
        assert!(matches!(entries[2].value, ConfigValue::Complex { .. }));
        let out = set(ConfigFormat::Toml, src, &k(&["install", "exact"]), Some(&text("true"))).unwrap();
        assert!(out.contains("# pin versions\nexact = true # for now\n"), "{out}");
        let out = set(ConfigFormat::Toml, "", &k(&["install", "linker"]), Some(&text("isolated"))).unwrap();
        assert_eq!(out.trim(), "[install]\nlinker = \"isolated\"");
        let out = set(ConfigFormat::Toml, &out, &k(&["install", "linker"]), None).unwrap();
        assert_eq!(out.trim(), "");
        assert!(set(ConfigFormat::Toml, "a = [", &k(&["a"]), None).is_err());
    }

    fn comment_of(format: ConfigFormat, src: &str, key: &[&str]) -> Option<String> {
        read(format, src).unwrap().into_iter().find(|e| e.key == k(key)).unwrap().comment
    }

    #[test]
    fn comments_are_apart_from_values() {
        // After the value, also for the value of a key without `=`, and not inside quotes.
        let src = "# keep\nmin-release-age=2   # days\n\n; pinned\n; for CI\nsave-exact\nname=\"a # b\"\n";
        let entries = read(ConfigFormat::Ini, src).unwrap();
        assert_eq!(entries[0].value, text("2"));
        assert_eq!(entries[0].comment.as_deref(), Some("days"));
        assert_eq!(entries[1].comment.as_deref(), Some("pinned\nfor CI"));
        assert_eq!(entries[2].value, text("a # b"));
        assert_eq!(entries[2].comment, None);

        // A new value keeps the comment and the space before it.
        let out = set(ConfigFormat::Ini, src, &k(&["min-release-age"]), Some(&text("3"))).unwrap();
        assert!(out.contains("min-release-age=3   # days\n"), "{out}");
        // Changed where it is: after the value, or above.
        let out = set_comment(ConfigFormat::Ini, &out, &k(&["min-release-age"]), Some("in days")).unwrap();
        assert!(out.contains("min-release-age=3   # in days\n"), "{out}");
        let out = set_comment(ConfigFormat::Ini, &out, &k(&["save-exact"]), Some("pinned")).unwrap();
        assert!(out.contains("\n# pinned\nsave-exact\n"), "{out}");
        // A new one goes after the value; removed, the line is as before.
        let out = set_comment(ConfigFormat::Ini, &out, &k(&["name"]), Some("who")).unwrap();
        assert!(out.contains("name=\"a # b\" # who\n"), "{out}");
        let out = set_comment(ConfigFormat::Ini, &out, &k(&["name"]), None).unwrap();
        assert!(out.contains("name=\"a # b\"\n"), "{out}");
        // A removed setting takes its comment lines along.
        let out = set(ConfigFormat::Ini, &out, &k(&["save-exact"]), None).unwrap();
        assert!(!out.contains("pinned"), "{out}");
        assert!(set_comment(ConfigFormat::Ini, &out, &k(&["nope"]), Some("x")).is_err());
        // Values that would read as comments are quoted.
        let out = set(ConfigFormat::Ini, "", &k(&["x"]), Some(&text("a #b"))).unwrap();
        assert_eq!(read(ConfigFormat::Ini, &out).unwrap()[0].value, text("a #b"));
    }

    #[test]
    fn comments_in_yarn_yaml_and_toml() {
        let yarn = "registry \"https://a/#x\" # mirror\n";
        assert_eq!(read(ConfigFormat::YarnClassic, yarn).unwrap()[0].value, text("https://a/#x"));
        assert_eq!(comment_of(ConfigFormat::YarnClassic, yarn, &["registry"]).as_deref(), Some("mirror"));
        let out = set(ConfigFormat::YarnClassic, yarn, &k(&["registry"]), Some(&text("https://b/"))).unwrap();
        assert_eq!(out, "registry \"https://b/\" # mirror\n");

        let yaml = "# allowed\nonlyBuiltDependencies:\n  - esbuild\nnodeLinker: hoisted # flat\n";
        assert_eq!(comment_of(ConfigFormat::Yaml, yaml, &["onlyBuiltDependencies"]).as_deref(), Some("allowed"));
        assert_eq!(comment_of(ConfigFormat::Yaml, yaml, &["nodeLinker"]).as_deref(), Some("flat"));
        let out = set(ConfigFormat::Yaml, yaml, &k(&["nodeLinker"]), Some(&text("isolated"))).unwrap();
        assert!(out.ends_with("nodeLinker: isolated # flat\n"), "{out}");
        let out =
            set_comment(ConfigFormat::Yaml, &out, &k(&["onlyBuiltDependencies"]), Some("may build\nreviewed")).unwrap();
        assert!(out.starts_with("# may build\n# reviewed\nonlyBuiltDependencies:\n"), "{out}");

        let toml = "[install]\n# pin versions\nexact = false # for now\nlinker = \"hoisted\"\n";
        assert_eq!(comment_of(ConfigFormat::Toml, toml, &["install", "linker"]), None);
        let out = set_comment(ConfigFormat::Toml, toml, &k(&["install", "exact"]), Some("on purpose")).unwrap();
        assert!(out.contains("# pin versions\nexact = false # on purpose\n"), "{out}");
        let out = set_comment(ConfigFormat::Toml, &out, &k(&["install", "linker"]), Some("like npm")).unwrap();
        assert!(out.contains("linker = \"hoisted\" # like npm\n"), "{out}");
        let out = set_comment(ConfigFormat::Toml, &out, &k(&["install", "exact"]), None).unwrap();
        assert!(out.contains("# pin versions\nexact = false\n"), "{out}");
    }

    #[test]
    fn json_objects() {
        let src = "{\n    \"sort-packages\": true,\n    \"platform\": {\"php\": \"8.2\"},\n    \"bin-dir\": \"bin\"\n}";
        let entries = read(ConfigFormat::Json, src).unwrap();
        assert_eq!(entries[0].value, text("true"));
        assert!(matches!(entries[1].value, ConfigValue::Complex { .. }));
        let out = set(ConfigFormat::Json, src, &k(&["process-timeout"]), Some(&text("600"))).unwrap();
        let out = set(ConfigFormat::Json, &out, &k(&["sort-packages"]), None).unwrap();
        let out = set(ConfigFormat::Json, &out, &k(&["github-protocols"]), Some(&list(&["https"]))).unwrap();
        // Keys stay in their order, new ones come last, numbers stay numbers.
        assert_eq!(
            out,
            "{\n    \"platform\": {\n        \"php\": \"8.2\"\n    },\n    \"bin-dir\": \"bin\",\n    \"process-timeout\": 600,\n    \"github-protocols\": [\n        \"https\"\n    ]\n}"
        );
        assert_eq!(set(ConfigFormat::Json, "", &k(&["a"]), Some(&text("x"))).unwrap(), "{\n    \"a\": \"x\"\n}");
        assert!(read(ConfigFormat::Json, "[1]").is_err());
        assert!(set_comment(ConfigFormat::Json, src, &k(&["bin-dir"]), Some("x")).is_err());
    }
}
