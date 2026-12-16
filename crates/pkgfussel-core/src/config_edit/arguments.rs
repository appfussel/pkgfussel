//! Command line arguments, one per line, like Maven's maven.config. Each option is a setting:
//! `--settings=.mvn/settings.xml` and `-s` with the path on the next line are `--settings` with
//! `.mvn/settings.xml`, a flag like `--batch-mode` is `true`. Short forms count as their long
//! ones; lines that do not change stay as they are written.

use crate::{ConfigEntry, ConfigValue, Error, Result};

/// Maven's short options and their long forms.
const ALIASES: [(&str, &str); 8] = [
    ("-s", "--settings"),
    ("-gs", "--global-settings"),
    ("-B", "--batch-mode"),
    ("-o", "--offline"),
    ("-T", "--threads"),
    ("-U", "--update-snapshots"),
    ("-P", "--activate-profiles"),
    ("-q", "--quiet"),
];

/// One option: its long name, its value (`None` for a flag) and the lines it was read from.
struct Arg {
    key: String,
    value: Option<String>,
    lines: Vec<String>,
}

fn long(key: &str) -> String {
    ALIASES.iter().find(|(short, _)| *short == key).map_or(key, |(_, l)| l).to_owned()
}

/// A short option that takes its value as the next argument, like `-s path`.
fn takes_value(key: &str) -> bool {
    !key.starts_with("--")
        && !key.starts_with("-D")
        && ["-s", "-gs", "-T", "-P", "-pl", "-f", "-l", "-t"].contains(&key)
}

fn parse(text: &str) -> Vec<Arg> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        // `--name=value`, `-Dname=value`, or an old `-s path` on one line.
        let split = if line.starts_with("--") || line.starts_with("-D") {
            line.split_once('=')
        } else {
            line.split_once(char::is_whitespace).filter(|(k, _)| takes_value(k))
        };
        let (key, value, used) = match split {
            Some((k, v)) => (k, Some(v.trim().to_owned()), vec![line.to_owned()]),
            None if takes_value(line) && lines.get(i).is_some_and(|n| !n.starts_with('-')) => {
                i += 1;
                (line, Some(lines[i - 1].to_owned()), vec![line.to_owned(), lines[i - 1].to_owned()])
            }
            None => (line, None, vec![line.to_owned()]),
        };
        out.push(Arg { key: long(key), value, lines: used });
    }
    out
}

pub fn read(text: &str) -> Vec<ConfigEntry> {
    parse(text)
        .into_iter()
        .map(|a| ConfigEntry {
            key: vec![a.key],
            value: ConfigValue::Text { value: a.value.unwrap_or_else(|| "true".to_owned()) },
            comment: None,
        })
        .collect()
}

/// The line of `key` with `value`; `true` is a flag on its own.
fn written(key: &str, value: &str) -> String {
    if value == "true" && !key.starts_with("-D") { key.to_owned() } else { format!("{key}={value}") }
}

pub fn set(text: &str, key: &str, value: Option<&ConfigValue>) -> Result<String> {
    let key = long(key.trim());
    if !key.starts_with('-') {
        return Err(Error::invalid(format!("{key} is no option; options start with - or --")));
    }
    let value = match value {
        Some(ConfigValue::Text { value }) => Some(value.trim().to_owned()),
        None => None,
        Some(_) => return Err(Error::invalid(format!("{key} takes a single value"))),
    };
    // A flag set to `false` is a flag left out.
    let value = value.filter(|v| !(v == "false" && !key.starts_with("-D")));
    let mut args = parse(text);
    let line = value.as_deref().map(|v| written(&key, if v.is_empty() { "true" } else { v }));
    match (args.iter().position(|a| a.key == key), line) {
        (Some(i), Some(line)) => args[i].lines = vec![line],
        (Some(i), None) => {
            args.remove(i);
        }
        (None, Some(line)) => args.push(Arg { key, value: None, lines: vec![line] }),
        (None, None) => {}
    }
    Ok(args.iter().flat_map(|a| a.lines.iter()).map(|l| format!("{l}\n")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(v: &str) -> ConfigValue {
        ConfigValue::Text { value: v.into() }
    }

    #[test]
    fn options_as_settings() {
        let src = "-B\n-s\n.mvn/settings.xml\n-Dstyle.color=always\n-T 4\n";
        let entries: Vec<(String, ConfigValue)> = read(src).into_iter().map(|e| (e.key.join(""), e.value)).collect();
        assert_eq!(
            entries,
            [
                ("--batch-mode".to_owned(), text("true")),
                ("--settings".to_owned(), text(".mvn/settings.xml")),
                ("-Dstyle.color".to_owned(), text("always")),
                ("--threads".to_owned(), text("4")),
            ]
        );
        // Only the line that changes is written anew.
        let out = set(src, "--threads", Some(&text("1C"))).unwrap();
        assert_eq!(out, "-B\n-s\n.mvn/settings.xml\n-Dstyle.color=always\n--threads=1C\n");
        let out = set(&out, "-s", None).unwrap();
        assert_eq!(out, "-B\n-Dstyle.color=always\n--threads=1C\n");
        let out = set(&out, "--batch-mode", Some(&text("false"))).unwrap();
        let out = set(&out, "--offline", Some(&text(""))).unwrap();
        assert_eq!(out, "-Dstyle.color=always\n--threads=1C\n--offline\n");
        assert!(set(&out, "offline", Some(&text("true"))).is_err());
    }
}
