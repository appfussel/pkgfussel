//! The config files of a package manager in a project folder: read, edited setting by setting,
//! written whole or deleted. Only the files of the given list can be touched.

use crate::{ConfigFile, ConfigFormat, ConfigValue, Error, Result, config_edit};
use std::path::Path;

/// A config file: its path relative to the project root, what it is for, and its format.
pub type Known = (&'static str, &'static str, ConfigFormat);

pub fn files(root: &Path, known: &[Known]) -> Result<Vec<ConfigFile>> {
    known
        .iter()
        .copied()
        .map(|(name, about, format)| {
            let content = read(root, name)?;
            let (entries, problem) = match config_edit::read(format, content.as_deref().unwrap_or("")) {
                Ok(entries) => (Some(entries), None),
                Err(e) => (None, Some(e.message)),
            };
            Ok(ConfigFile {
                name: name.into(),
                about: about.into(),
                exists: content.is_some(),
                content: content.unwrap_or_default(),
                format,
                entries,
                problem,
                section: None,
            })
        })
        .collect()
}

fn read(root: &Path, name: &str) -> Result<Option<String>> {
    match std::fs::read_to_string(root.join(name)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn find(known: &[Known], name: &str) -> Result<Known> {
    known
        .iter()
        .copied()
        .find(|(n, ..)| *n == name)
        .ok_or_else(|| Error::invalid(format!("{name} is not a config file of this project")))
}

pub fn set_value(root: &Path, known: &[Known], name: &str, key: &[String], value: Option<&ConfigValue>) -> Result<()> {
    let (_, _, format) = find(known, name)?;
    let old = read(root, name)?;
    if old.is_none() && value.is_none() {
        return Ok(());
    }
    let new = config_edit::set(format, old.as_deref().unwrap_or(""), key, value)?;
    save(root, known, name, Some(&new))
}

pub fn set_comment(root: &Path, known: &[Known], name: &str, key: &[String], comment: Option<&str>) -> Result<()> {
    let (_, _, format) = find(known, name)?;
    let old = read(root, name)?.unwrap_or_default();
    let new = config_edit::set_comment(format, &old, key, comment)?;
    save(root, known, name, Some(&new))
}

pub fn save(root: &Path, known: &[Known], name: &str, content: Option<&str>) -> Result<()> {
    find(known, name)?;
    let path = root.join(name);
    match content {
        Some(text) => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            // Through a file next to it, so a failed write leaves the old one whole.
            let temp = root.join(format!("{name}.pkgfussel-tmp"));
            std::fs::write(&temp, text)?;
            std::fs::rename(&temp, &path).inspect_err(|_| {
                let _ = std::fs::remove_file(&temp);
            })?;
        }
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        },
    }
    Ok(())
}
