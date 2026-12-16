//! Composer's settings for a project: the `config` section of composer.json, and auth.json with
//! the logins.

use pkgfussel_core::config_edit::{self, pretty_json};
use pkgfussel_core::{ConfigFile, ConfigFormat, ConfigValue, Error, Result, config_files, json_edit};
use serde_json::Value;
use std::path::Path;

const MANIFEST: &str = "composer.json";
const SECTION: &str = "config";
const AUTH: [config_files::Known; 1] =
    [("auth.json", "Logins for private repositories, GitHub and GitLab; keep it out of Git", ConfigFormat::Json)];

fn manifest_text(root: &Path) -> Result<String> {
    Ok(std::fs::read_to_string(root.join(MANIFEST))?)
}

/// The `config` section as its own JSON text; `None` when there is none.
fn section(root: &Path) -> Result<Option<String>> {
    let text = manifest_text(root)?;
    let doc: Value =
        serde_json::from_str(&text).map_err(|e| Error::invalid(format!("{MANIFEST} cannot be read: {e}")))?;
    Ok(doc.get(SECTION).map(pretty_json))
}

pub fn files(root: &Path) -> Result<Vec<ConfigFile>> {
    let content = section(root)?;
    let (entries, problem) = match config_edit::read(ConfigFormat::Json, content.as_deref().unwrap_or("")) {
        Ok(entries) => (Some(entries), None),
        Err(e) => (None, Some(e.message)),
    };
    let mut files = vec![ConfigFile {
        name: MANIFEST.to_owned(),
        about: "Composer's settings for this project, in the config section of composer.json".to_owned(),
        exists: content.is_some(),
        content: content.unwrap_or_default(),
        format: ConfigFormat::Json,
        entries,
        problem,
        section: Some(SECTION.to_owned()),
    }];
    files.extend(config_files::files(root, &AUTH)?);
    Ok(files)
}

/// Writes `content` as the `config` section; empty or `{}` takes the section out.
fn save_section(root: &Path, content: Option<&str>) -> Result<()> {
    let value = match content.map(str::trim).filter(|c| !c.is_empty()) {
        Some(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(map)) if map.is_empty() => None,
            Ok(value @ Value::Object(_)) => Some(pretty_json(&value)),
            Ok(_) => return Err(Error::invalid("The config section must be a JSON object")),
            Err(e) => return Err(Error::invalid(format!("Not valid JSON: {e}"))),
        },
        None => None,
    };
    let text = manifest_text(root)?;
    let changed = json_edit::set_top_level(&text, SECTION, value.as_deref())?;
    if changed != text {
        let path = root.join(MANIFEST);
        let temp = root.join(format!("{MANIFEST}.pkgfussel-tmp"));
        std::fs::write(&temp, changed)?;
        std::fs::rename(&temp, &path).inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })?;
    }
    Ok(())
}

pub fn save(root: &Path, name: &str, content: Option<&str>) -> Result<()> {
    if name == MANIFEST {
        return save_section(root, content);
    }
    config_files::save(root, &AUTH, name, content)
}

pub fn set_value(root: &Path, name: &str, key: &[String], value: Option<&ConfigValue>) -> Result<()> {
    if name == MANIFEST {
        let old = section(root)?.unwrap_or_default();
        let new = config_edit::set(ConfigFormat::Json, &old, key, value)?;
        return save_section(root, Some(&new));
    }
    config_files::set_value(root, &AUTH, name, key, value)
}

pub fn set_comment(root: &Path, name: &str, key: &[String], comment: Option<&str>) -> Result<()> {
    if name == MANIFEST {
        return Err(Error::invalid("JSON has no comments"));
    }
    config_files::set_comment(root, &AUTH, name, key, comment)
}
