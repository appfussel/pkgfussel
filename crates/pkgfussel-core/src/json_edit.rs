//! Changes one value in a JSON file and keeps everything else as it was written.

use crate::{Error, Result};
use std::path::Path;

/// Sets the string at `keys` (one key per level of objects) in the JSON file at `path`.
pub fn set_string_in_file(path: &Path, keys: &[String], value: &str) -> Result<()> {
    let text = std::fs::read_to_string(path)?;
    let changed = set_string(&text, keys, value)
        .ok_or_else(|| Error::not_found(format!("{} has no string at {}", path.display(), keys.join("."))))?;
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, changed)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

/// `text` with the string at `keys` replaced by `value`; `None` when there is no string there.
pub fn set_string(text: &str, keys: &[String], value: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut at = 0;
    for (level, key) in keys.iter().enumerate() {
        at = skip_space(bytes, at);
        if bytes.get(at) != Some(&b'{') {
            return None;
        }
        at = find_key(bytes, at + 1, key)?;
        at = skip_space(bytes, at);
        if level + 1 == keys.len() {
            if bytes.get(at) != Some(&b'"') {
                return None;
            }
            let end = string_end(bytes, at)?;
            let quoted = serde_json::to_string(value).ok()?;
            return Some(format!("{}{quoted}{}", &text[..at], &text[end..]));
        }
    }
    None
}

/// `text` with the top-level `key` set to `raw`, a JSON value written from column 0: in place,
/// added at the end when missing, or removed when `raw` is `None`.
pub fn set_top_level(text: &str, key: &str, raw: Option<&str>) -> Result<String> {
    let bytes = text.as_bytes();
    let broken = || Error::invalid("The file is no JSON object");
    let open = skip_space(bytes, 0);
    if bytes.get(open) != Some(&b'{') {
        return Err(broken());
    }
    let close = value_end(bytes, open).ok_or_else(broken)? - 1;
    // Every entry: where its key starts and where its value ends.
    let mut entries: Vec<(usize, usize, usize)> = Vec::new();
    let mut at = open + 1;
    loop {
        at = skip_space(bytes, at);
        match bytes.get(at).ok_or_else(broken)? {
            b'}' => break,
            b',' => at += 1,
            b'"' => {
                let start = at;
                at = skip_space(bytes, string_end(bytes, at).ok_or_else(broken)?);
                if bytes.get(at) != Some(&b':') {
                    return Err(broken());
                }
                let value = skip_space(bytes, at + 1);
                at = value_end(bytes, value).ok_or_else(broken)?;
                entries.push((start, value, at));
            }
            _ => return Err(broken()),
        }
    }
    let line_start = |at: usize| text[..at].rfind('\n').map_or(0, |i| i + 1);
    let indent = entries.first().map_or("    ", |&(start, ..)| &text[line_start(start)..start]);
    let indent = if indent.trim().is_empty() && !indent.is_empty() { indent } else { "    " };
    let placed = |raw: &str| raw.replace('\n', &format!("\n{indent}"));
    let name = |start: usize| -> String {
        serde_json::from_slice(&bytes[start..string_end(bytes, start).unwrap_or(start)]).unwrap_or_default()
    };
    let found = entries.iter().position(|&(start, ..)| name(start) == key);
    Ok(match (found, raw) {
        (Some(i), Some(raw)) => {
            let (_, value, end) = entries[i];
            format!("{}{}{}", &text[..value], placed(raw), &text[end..])
        }
        (Some(i), None) => {
            let (start, _, end) = entries[i];
            if i > 0 {
                // From the end of the entry before, its comma included.
                format!("{}{}", &text[..entries[i - 1].2], &text[end..])
            } else if let Some(&(next, ..)) = entries.get(1) {
                format!("{}{}", &text[..start], &text[next..])
            } else {
                format!("{}{}", &text[..=open], &text[close..])
            }
        }
        (None, Some(raw)) => {
            let quoted = serde_json::to_string(key).map_err(|e| Error::internal(e.to_string()))?;
            let entry = format!("{indent}{quoted}: {}", placed(raw));
            match entries.last() {
                Some(&(.., end)) => format!("{},\n{entry}{}", &text[..end], &text[end..]),
                None => format!("{}\n{entry}\n{}", &text[..=open], &text[close..]),
            }
        }
        (None, None) => text.to_owned(),
    })
}

/// The position after the `:` of `key` in the object whose `{` is just before `at`.
fn find_key(bytes: &[u8], mut at: usize, key: &str) -> Option<usize> {
    loop {
        at = skip_space(bytes, at);
        match bytes.get(at)? {
            b'}' => return None,
            b',' => at += 1,
            b'"' => {
                let end = string_end(bytes, at)?;
                let name: String = serde_json::from_slice(&bytes[at..end]).ok()?;
                at = skip_space(bytes, end);
                if bytes.get(at) != Some(&b':') {
                    return None;
                }
                at += 1;
                if name == key {
                    return Some(at);
                }
                at = value_end(bytes, skip_space(bytes, at))?;
            }
            _ => return None,
        }
    }
}

/// The position after the value that starts at `at`.
fn value_end(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at)? {
        b'"' => string_end(bytes, at),
        b'{' | b'[' => {
            let mut depth = 0;
            let mut i = at;
            while i < bytes.len() {
                match bytes[i] {
                    b'"' => {
                        i = string_end(bytes, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            None
        }
        _ => {
            let len = bytes[at..].iter().position(|b| matches!(b, b',' | b'}' | b']') || b.is_ascii_whitespace());
            Some(at + len.unwrap_or(bytes.len() - at))
        }
    }
}

/// The position after the closing quote of the string that starts at `at`.
fn string_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

fn skip_space(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::{set_string, set_top_level};

    #[test]
    fn top_level_values_keep_the_rest() {
        let text = "{\n  \"name\": \"a/b\",\n  \"config\": {\"x\": 1},\n  \"require\": {}\n}\n";
        let raw = "{\n    \"sort-packages\": true\n}";
        let set = set_top_level(text, "config", Some(raw)).unwrap();
        assert_eq!(
            set,
            "{\n  \"name\": \"a/b\",\n  \"config\": {\n      \"sort-packages\": true\n  },\n  \"require\": {}\n}\n"
        );
        let removed = set_top_level(text, "config", None).unwrap();
        assert_eq!(removed, "{\n  \"name\": \"a/b\",\n  \"require\": {}\n}\n");
        let first = set_top_level(text, "name", None).unwrap();
        assert_eq!(first, "{\n  \"config\": {\"x\": 1},\n  \"require\": {}\n}\n");
        let added = set_top_level(&removed, "config", Some("{}")).unwrap();
        assert_eq!(added, "{\n  \"name\": \"a/b\",\n  \"require\": {},\n  \"config\": {}\n}\n");
        assert_eq!(set_top_level("{}", "config", Some("{}")).unwrap(), "{\n    \"config\": {}\n}");
        assert_eq!(set_top_level("{\"config\": 1}", "config", None).unwrap(), "{}");
        assert!(set_top_level("[1]", "config", None).is_err());
    }

    fn keys(k: &[&str]) -> Vec<String> {
        k.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn keeps_the_rest() {
        let text = "{\n    \"name\": \"x\",\n    \"scripts\": { \"a\": \"echo \\\"dependencies\\\"\" },\n    \"files\": [\"a\", {\"b\": 1}],\n    \"dependencies\": {\n        \"left-pad\": \"^1.1.0\",\n        \"lodash.merge\" :\"4\"\n    }\n}\n";
        let changed = set_string(text, &keys(&["dependencies", "left-pad"]), "^1.2.0").unwrap();
        assert_eq!(changed, text.replace("^1.1.0", "^1.2.0"));
        let changed = set_string(text, &keys(&["dependencies", "lodash.merge"]), "~4.6.2").unwrap();
        assert_eq!(changed, text.replace(":\"4\"", ":\"~4.6.2\""));
        assert_eq!(set_string(text, &keys(&["dependencies", "missing"]), "1"), None);
        assert_eq!(set_string(text, &keys(&["devDependencies", "left-pad"]), "1"), None);
        // Only at the top level: the word inside the script does not count.
        assert_eq!(set_string(text, &keys(&["scripts", "dependencies"]), "1"), None);
    }
}
