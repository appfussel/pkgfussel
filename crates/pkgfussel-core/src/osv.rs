//! Known vulnerabilities from an OSV export: one zip per ecosystem with every advisory of it.
//! It is downloaded whole, so no package names leave the computer, and checked here. The
//! versions are compared the way the ecosystem orders them.

use crate::{Advisory, Severity, Vulnerable};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Read;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Entry {
    id: String,
    aliases: Vec<String>,
    summary: Option<String>,
    withdrawn: Option<String>,
    affected: Vec<Affected>,
    references: Vec<Reference>,
    severity: Vec<Score>,
    database_specific: Option<EntryInfo>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct EntryInfo {
    severity: Option<String>,
    cwe_ids: Vec<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Affected {
    package: AffectedPackage,
    ranges: Vec<Range>,
    versions: Vec<String>,
    database_specific: Option<AffectedInfo>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct AffectedPackage {
    name: String,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct AffectedInfo {
    /// `unmaintained`, `unsound` or `notice`: RustSec's warnings that are no vulnerability.
    informational: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct Range {
    events: Vec<Event>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct Event {
    introduced: Option<String>,
    fixed: Option<String>,
    last_affected: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Reference {
    #[serde(rename = "type")]
    kind: String,
    url: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Score {
    #[serde(rename = "type")]
    kind: String,
    score: String,
}

/// Each affected version, with the `affected` entry behind each of its advisories.
pub type Found = Vec<(Vulnerable, Vec<Affected>)>;

/// The advisories in the export `zip` for `packages`, each name with its installed versions;
/// `parse` reads a version of the ecosystem.
pub fn check<V: Ord>(
    zip: &[u8],
    packages: &[(String, Vec<String>)],
    parse: impl Fn(&str) -> Option<V>,
) -> Result<Found, String> {
    let wanted: HashSet<&str> = packages.iter().map(|(n, _)| n.as_str()).collect();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    // GitHub's rating of every advisory, also for RustSec ones that name it as an alias.
    let mut rated: HashMap<String, Severity> = HashMap::new();
    let mut text = String::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        text.clear();
        if file.read_to_string(&mut text).is_err() {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Entry>(&text) else { continue };
        if let Some(severity) = entry.database_specific.as_ref().and_then(|d| d.severity.as_deref()).and_then(rating) {
            rated.insert(entry.id.clone(), severity);
        }
        if entry.withdrawn.is_none() && entry.affected.iter().any(|a| wanted.contains(a.package.name.as_str())) {
            entries.push(entry);
        }
    }
    Ok(matches(entries, &rated, packages, &parse))
}

fn matches<V: Ord>(
    mut entries: Vec<Entry>,
    rated: &HashMap<String, Severity>,
    packages: &[(String, Vec<String>)],
    parse: &impl Fn(&str) -> Option<V>,
) -> Found {
    // One advisory is often in there twice, as RUSTSEC and as GHSA: RustSec's comes first.
    let order = |id: &str| ["RUSTSEC", "GHSA", "MAL"].iter().position(|p| id.starts_with(p)).unwrap_or(3);
    entries.sort_by(|a, b| order(&a.id).cmp(&order(&b.id)).then_with(|| a.id.cmp(&b.id)));
    let mut seen: HashSet<String> = HashSet::new();
    let mut found: Found = Vec::new();
    for entry in &entries {
        if seen.contains(&entry.id) || entry.aliases.iter().any(|a| seen.contains(a)) {
            continue;
        }
        seen.insert(entry.id.clone());
        seen.extend(entry.aliases.iter().cloned());
        for affected in &entry.affected {
            let Some((name, versions)) = packages.iter().find(|(n, _)| *n == affected.package.name) else { continue };
            for version in versions {
                let Some(v) = parse(version) else { continue };
                if !affects(affected, version, &v, parse) {
                    continue;
                }
                let advisory = advisory(entry, affected, rated);
                match found.iter_mut().find(|(f, _)| f.name == *name && f.version == *version) {
                    Some((f, behind)) => {
                        f.advisories.push(advisory);
                        behind.push(affected.clone());
                    }
                    None => found.push((
                        Vulnerable {
                            name: name.clone(),
                            version: version.clone(),
                            advisories: vec![advisory],
                            fix: None,
                        },
                        vec![affected.clone()],
                    )),
                }
            }
        }
    }
    found
}

/// Whether `affected` concerns the version `v`, written as `text`.
pub fn affects<V: Ord>(affected: &Affected, text: &str, v: &V, parse: impl Fn(&str) -> Option<V>) -> bool {
    if affected.versions.iter().any(|x| x == text) {
        return true;
    }
    // Events come in order: each `introduced` at or below `v` opens, a `fixed` or `last_affected` below closes.
    affected.ranges.iter().any(|range| {
        let mut inside = false;
        for event in &range.events {
            if event.introduced.as_deref().is_some_and(|s| s == "0" || parse(s).is_some_and(|start| *v >= start)) {
                inside = true;
            }
            if event.fixed.as_deref().and_then(&parse).is_some_and(|end| *v >= end)
                || event.last_affected.as_deref().and_then(&parse).is_some_and(|end| *v > end)
            {
                inside = false;
            }
        }
        inside
    })
}

fn advisory(entry: &Entry, affected: &Affected, rated: &HashMap<String, Severity>) -> Advisory {
    let informational = affected.database_specific.as_ref().and_then(|d| d.informational.clone());
    let vector = entry.severity.iter().find(|s| s.kind == "CVSS_V3").map(|s| s.score.as_str());
    let cvss = vector.and_then(cvss3);
    let severity = if entry.id.starts_with("MAL") {
        Severity::Critical
    } else if informational.is_some() {
        Severity::Info
    } else {
        rated
            .get(&entry.id)
            .or_else(|| entry.aliases.iter().find_map(|a| rated.get(a)))
            .copied()
            .or_else(|| cvss.map(from_score))
            .unwrap_or(Severity::Moderate)
    };
    let summary = entry.summary.clone().unwrap_or_else(|| entry.id.clone());
    let title = match informational.as_deref() {
        Some("unmaintained") => format!("Unmaintained: {summary}"),
        Some("unsound") => format!("Unsound: {summary}"),
        _ => summary,
    };
    let url = entry
        .references
        .iter()
        .find(|r| r.kind == "ADVISORY")
        .or_else(|| entry.references.first())
        .map(|r| r.url.clone());
    Advisory {
        id: entry.id.clone(),
        title,
        url,
        severity,
        vulnerable: described(affected),
        cvss,
        cwe: entry.database_specific.as_ref().map(|d| d.cwe_ids.clone()).unwrap_or_default(),
        fixed: None,
    }
}

/// The affected versions as a range, e.g. `>=0.3.0, <0.5.1 || >=0.6.0`.
fn described(affected: &Affected) -> String {
    let mut parts: Vec<String> = Vec::new();
    for range in &affected.ranges {
        // The bounds of the range that is open, if one is.
        let mut open: Option<Vec<String>> = None;
        for event in &range.events {
            if let Some(start) = &event.introduced {
                if let Some(bounds) = open.take() {
                    parts.push(joined(bounds));
                }
                let lowest = ["0", "0.0.0", "0.0.0-0"].contains(&start.as_str());
                open = Some(if lowest { Vec::new() } else { vec![format!(">={start}")] });
            }
            let end = event
                .fixed
                .as_ref()
                .map(|e| format!("<{e}"))
                .or(event.last_affected.as_ref().map(|e| format!("<={e}")));
            if let Some(end) = end {
                let mut bounds = open.take().unwrap_or_default();
                bounds.push(end);
                parts.push(joined(bounds));
            }
        }
        if let Some(bounds) = open {
            parts.push(joined(bounds));
        }
    }
    if parts.is_empty() && !affected.versions.is_empty() {
        return affected.versions.join(" || ");
    }
    parts.join(" || ")
}

fn joined(bounds: Vec<String>) -> String {
    if bounds.is_empty() { "*".to_owned() } else { bounds.join(", ") }
}

fn rating(text: &str) -> Option<Severity> {
    Some(match text.to_ascii_uppercase().as_str() {
        "LOW" => Severity::Low,
        "MODERATE" | "MEDIUM" => Severity::Moderate,
        "HIGH" => Severity::High,
        "CRITICAL" => Severity::Critical,
        _ => return None,
    })
}

fn from_score(score: f64) -> Severity {
    match score {
        s if s >= 9.0 => Severity::Critical,
        s if s >= 7.0 => Severity::High,
        s if s >= 4.0 => Severity::Moderate,
        s if s > 0.0 => Severity::Low,
        _ => Severity::Info,
    }
}

/// The base score of a CVSS 3.0 or 3.1 vector.
fn cvss3(vector: &str) -> Option<f64> {
    let metrics: HashMap<&str, &str> = vector.split('/').skip(1).filter_map(|m| m.split_once(':')).collect();
    let changed = *metrics.get("S")? == "C";
    let av: f64 = match *metrics.get("AV")? {
        "N" => 0.85,
        "A" => 0.62,
        "L" => 0.55,
        "P" => 0.2,
        _ => return None,
    };
    let ac = match *metrics.get("AC")? {
        "L" => 0.77,
        "H" => 0.44,
        _ => return None,
    };
    let pr = match (*metrics.get("PR")?, changed) {
        ("N", _) => 0.85,
        ("L", false) => 0.62,
        ("L", true) => 0.68,
        ("H", false) => 0.27,
        ("H", true) => 0.5,
        _ => return None,
    };
    let ui = match *metrics.get("UI")? {
        "N" => 0.85,
        "R" => 0.62,
        _ => return None,
    };
    let cia = |key: &str| -> Option<f64> {
        match metrics.get(key).copied() {
            Some("H") => Some(0.56),
            Some("L") => Some(0.22),
            Some("N") => Some(0.0),
            _ => None,
        }
    };
    let iss: f64 = 1.0 - (1.0 - cia("C")?) * (1.0 - cia("I")?) * (1.0 - cia("A")?);
    let impact = if changed { 7.52 * (iss - 0.029) - 3.25 * (iss - 0.02).powi(15) } else { 6.42 * iss };
    if impact <= 0.0 {
        return Some(0.0);
    }
    let exploitability = 8.22 * av * ac * pr * ui;
    let sum = if changed { 1.08 * (impact + exploitability) } else { impact + exploitability };
    Some(round_up(sum.min(10.0)))
}

/// Up to one decimal, as CVSS 3.1 rounds.
fn round_up(x: f64) -> f64 {
    let whole = (x * 100_000.0).round() as i64;
    if whole % 10_000 == 0 { whole as f64 / 100_000.0 } else { ((whole / 10_000) + 1) as f64 / 10.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use semver::Version;

    #[test]
    fn cvss_scores() {
        assert_eq!(cvss3("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H"), Some(9.8));
        assert_eq!(cvss3("CVSS:3.1/AV:N/AC:H/PR:N/UI:N/S:U/C:N/I:L/A:H"), Some(6.5));
        assert_eq!(cvss3("CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:L/I:L/A:N"), Some(6.1));
        assert_eq!(cvss3("CVSS:3.1/AV:L/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:N"), Some(0.0));
    }

    fn entry(json: &str) -> Entry {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn versions_ranges_and_twins() {
        let rustsec = entry(
            r#"{"id":"RUSTSEC-2026-0001","aliases":["GHSA-aaaa"],"summary":"Overflow",
                "affected":[{"package":{"name":"demo"},"ranges":[{"type":"SEMVER","events":[
                  {"introduced":"0.0.0-0"},{"fixed":"0.5.1"},{"introduced":"0.6.0"},{"fixed":"0.6.2"}]}]}],
                "references":[{"type":"ADVISORY","url":"https://rustsec.org/advisories/RUSTSEC-2026-0001.html"}],
                "severity":[{"type":"CVSS_V3","score":"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H"}]}"#,
        );
        let twin = entry(
            r#"{"id":"GHSA-aaaa","aliases":["RUSTSEC-2026-0001"],"summary":"Same",
                "affected":[{"package":{"name":"demo"},"ranges":[{"type":"ECOSYSTEM","events":[{"introduced":"0"},{"fixed":"0.5.1"}]}]}],
                "database_specific":{"severity":"HIGH","cwe_ids":["CWE-190"]}}"#,
        );
        let unmaintained = entry(
            r#"{"id":"RUSTSEC-2026-0002","summary":"demo is unmaintained",
                "affected":[{"package":{"name":"demo"},"ranges":[{"type":"SEMVER","events":[{"introduced":"0.0.0-0"}]}],
                             "database_specific":{"informational":"unmaintained"}}]}"#,
        );
        let rated = HashMap::from([("GHSA-aaaa".to_owned(), Severity::High)]);
        let packages = [("demo".to_owned(), vec!["0.4.0".to_owned(), "0.5.1".to_owned(), "0.6.1".to_owned()])];
        let parse = |s: &str| Version::parse(s).ok();
        let found = matches(vec![twin, unmaintained, rustsec], &rated, &packages, &parse);

        let of =
            |v: &str| found.iter().find(|(f, _)| f.version == v).map(|(f, _)| f.advisories.clone()).unwrap_or_default();
        let old = of("0.4.0");
        let ids: Vec<_> = old.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["RUSTSEC-2026-0001", "RUSTSEC-2026-0002"]);
        // GitHub's rating wins over the computed one; the score stays.
        assert_eq!((old[0].severity, old[0].cvss), (Severity::High, Some(9.8)));
        assert_eq!(old[0].vulnerable, "<0.5.1 || >=0.6.0, <0.6.2");
        assert_eq!((old[1].severity, old[1].title.as_str()), (Severity::Info, "Unmaintained: demo is unmaintained"));
        assert_eq!(old[1].vulnerable, "*");
        assert_eq!(of("0.5.1").len(), 1);
        assert_eq!(of("0.6.1").len(), 2);

        // The overflow is fixed in 0.5.1 and again in 0.6.2; nothing ends the unmaintained one.
        let published: Vec<Version> =
            ["0.5.0", "0.5.1", "0.6.1", "0.6.2"].iter().map(|v| Version::parse(v).unwrap()).collect();
        let fixes = |v: &str| {
            let (f, affected) = found.iter().find(|(f, _)| f.version == v).unwrap().clone();
            let f = f.with_fixes(&Version::parse(v).unwrap(), &published, |i, v| {
                affects(&affected[i], &v.to_string(), v, parse)
            });
            (f.advisories.iter().map(|a| a.fixed.clone()).collect::<Vec<_>>(), f.fix)
        };
        assert_eq!(fixes("0.4.0"), (vec![Some("0.5.1".to_owned()), None], None));
        assert_eq!(fixes("0.6.1").0[0].as_deref(), Some("0.6.2"));
    }
}
