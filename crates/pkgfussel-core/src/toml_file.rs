//! Changing one string in a TOML file, e.g. a version requirement in Cargo.toml.

use crate::{Error, Result};
use std::path::Path;
use toml_edit::{DocumentMut, TableLike, Value};

/// Sets the string at `keys` (one key per level of tables, inline ones too) in the TOML file at
/// `path`; the comments and the layout of the file stay.
pub fn set_string_in_file(path: &Path, keys: &[String], value: &str) -> Result<()> {
    let text = std::fs::read_to_string(path)?;
    let changed = set_string(&text, keys, value)
        .ok_or_else(|| Error::not_found(format!("{} has no string at {}", path.display(), keys.join("."))))?;
    let partial = path.with_extension("toml.partial");
    std::fs::write(&partial, changed)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

/// `text` with the string at `keys` replaced by `value`; `None` when there is no string there.
pub fn set_string(text: &str, keys: &[String], value: &str) -> Option<String> {
    let mut doc: DocumentMut = text.parse().ok()?;
    let (last, path) = keys.split_last()?;
    let mut table: &mut dyn TableLike = doc.as_table_mut();
    for key in path {
        table = table.get_mut(key)?.as_table_like_mut()?;
    }
    let old = table.get_mut(last)?.as_value_mut()?;
    if !old.is_str() {
        return None;
    }
    let decor = old.decor().clone();
    *old = Value::from(value);
    *old.decor_mut() = decor;
    Some(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(k: &[&str]) -> Vec<String> {
        k.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn strings_in_every_kind_of_table() {
        let text = "[dependencies]\nserde = \"1\" # pinned\ntokio = { version = \"1.40\", features = [\"full\"] }\n\n\
                    [target.'cfg(unix)'.dependencies.libc]\nversion = \"0.2\"\n";
        let out = set_string(text, &keys(&["dependencies", "serde"]), "2").unwrap();
        assert!(out.contains("serde = \"2\" # pinned"), "{out}");
        let out = set_string(&out, &keys(&["dependencies", "tokio", "version"]), "1.54").unwrap();
        assert!(out.contains("tokio = { version = \"1.54\", features = [\"full\"] }"), "{out}");
        let out = set_string(&out, &keys(&["target", "cfg(unix)", "dependencies", "libc", "version"]), "0.3").unwrap();
        assert!(out.contains("version = \"0.3\""), "{out}");
        // Not a string, or not there.
        assert!(set_string(text, &keys(&["dependencies", "tokio"]), "1").is_none());
        assert!(set_string(text, &keys(&["dependencies", "nope"]), "1").is_none());
    }
}
