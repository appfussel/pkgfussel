//! The Composer repositories of a project: those of type `composer` in composer.json, in their
//! order, then packagist.org unless it is turned off. A package comes from the first one that has it.

use crate::auth::{Logins, host};
use crate::manifest;
use crate::registry::{Release, expand};
use pkgfussel_core::{ErrorKind, Net, Result, SearchHit, query_text};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;

pub const PACKAGIST: &str = "https://repo.packagist.org";

/// A repository and what its `packages.json` tells.
pub struct Repo {
    pub url: String,
    auth: Option<String>,
    /// Where one package's versions are, with `%package%` for its name.
    metadata: Option<String>,
    /// The search, with `%query%`.
    search: Option<String>,
    /// The names it has, when it lists them: every other name is not asked for.
    available: Option<Vec<String>>,
    patterns: Vec<String>,
    /// Composer 1 repositories without a metadata URL list every version in place.
    inline: HashMap<String, Vec<Value>>,
    /// Where its advisories can be asked for.
    pub advisories: Option<String>,
    /// Why it cannot be read.
    pub problem: Option<String>,
}

/// The releases of a package and where they come from.
pub struct Found {
    pub releases: Vec<Release>,
    pub stale: bool,
    /// The repository among `Repos::list`.
    pub repo: usize,
}

pub struct Repos {
    /// In the order they are asked; packagist.org is one of them unless it is turned off.
    pub list: Vec<Repo>,
}

/// `url` as the repository at `base` means it: absolute, from the host root, or below `base`.
fn absolute(base: &str, url: &str) -> String {
    if url.contains("://") {
        return url.to_owned();
    }
    if url.starts_with('/') {
        let scheme_end = base.find("://").map_or(0, |i| i + 3);
        let origin_end = base[scheme_end..].find('/').map_or(base.len(), |i| scheme_end + i);
        return format!("{}{url}", &base[..origin_end]);
    }
    format!("{}/{url}", base.trim_end_matches('/'))
}

fn matches_pattern(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((start, end)) => name.starts_with(start) && name.ends_with(end) && name.len() >= start.len() + end.len(),
        None => pattern == name,
    }
}

impl Repos {
    /// Only packagist.org, for tests and projects without repositories.
    pub fn packagist() -> Self {
        Self { list: vec![Repo::packagist()] }
    }

    pub async fn load(net: &Net, root: &Path, refresh: bool) -> Self {
        let Ok(manifest) = manifest::read(root) else { return Self::packagist() };
        let logins = Logins::read(root);
        let mut list = Vec::new();
        let mut named = false;
        for (kind, url) in manifest.repositories.all() {
            if kind != "composer" || url.is_empty() {
                continue;
            }
            let url = url.trim_end_matches('/').to_owned();
            // Naming packagist.org itself puts it in that place instead of last.
            if matches!(host(&url), "packagist.org" | "repo.packagist.org") {
                named = true;
                list.push(Repo::packagist());
            } else {
                list.push(Repo::load(net, &url, logins.header(&url), refresh).await);
            }
        }
        if !named && !manifest.repositories.packagist_off() {
            list.push(Repo::packagist());
        }
        Self { list }
    }

    /// The releases of `name` from the first repository that has it.
    pub async fn releases(&self, net: &Net, name: &str, refresh: bool) -> Result<Found> {
        let name = name.to_ascii_lowercase();
        let mut problem = None;
        for (i, repo) in self.list.iter().enumerate() {
            match repo.releases(net, &name, refresh).await {
                Ok(Some((releases, stale))) => return Ok(Found { releases, stale, repo: i }),
                Ok(None) => {}
                Err(e) => problem = problem.or(Some(e)),
            }
        }
        Err(problem
            .unwrap_or_else(|| pkgfussel_core::Error::not_found(format!("No repository of this project has {name}"))))
    }

    pub async fn search(&self, net: &Net, query: &str, refresh: bool) -> Vec<SearchHit> {
        let mut hits: Vec<SearchHit> = Vec::new();
        for repo in &self.list {
            for hit in repo.search(net, query, refresh).await {
                if !hits.iter().any(|h| h.name.eq_ignore_ascii_case(&hit.name)) {
                    hits.push(hit);
                }
            }
        }
        hits
    }
}

impl Repo {
    pub fn is_packagist(&self) -> bool {
        self.url == PACKAGIST
    }

    fn packagist() -> Self {
        Self {
            url: PACKAGIST.to_owned(),
            auth: None,
            metadata: Some(format!("{PACKAGIST}/p2/%package%.json")),
            search: Some("https://packagist.org/search.json?q=%query%&per_page=25".to_owned()),
            available: None,
            patterns: Vec::new(),
            inline: HashMap::new(),
            advisories: Some("https://packagist.org/api/security-advisories/".to_owned()),
            problem: None,
        }
    }

    async fn load(net: &Net, url: &str, auth: Option<String>, refresh: bool) -> Self {
        let mut repo = Self {
            url: url.to_owned(),
            auth,
            metadata: None,
            search: None,
            available: None,
            patterns: Vec::new(),
            inline: HashMap::new(),
            advisories: None,
            problem: None,
        };
        let index = if url.ends_with(".json") { url.to_owned() } else { format!("{url}/packages.json") };
        let doc = match repo.get_json(net, &index, refresh).await {
            Ok(Value::Object(doc)) => doc,
            Ok(_) => {
                repo.problem = Some(format!("{} has no Composer repository at {url}", host(url)));
                return repo;
            }
            Err(e) => {
                repo.problem = Some(e.message);
                return repo;
            }
        };
        let text = |key: &str| doc.get(key).and_then(Value::as_str).map(|t| absolute(url, t));
        repo.metadata = text("metadata-url");
        repo.search = text("search");
        repo.available = doc
            .get("available-packages")
            .and_then(Value::as_array)
            .map(|names| names.iter().filter_map(Value::as_str).map(str::to_ascii_lowercase).collect());
        repo.patterns = doc
            .get("available-package-patterns")
            .and_then(Value::as_array)
            .map(|p| p.iter().filter_map(Value::as_str).map(str::to_ascii_lowercase).collect())
            .unwrap_or_default();
        repo.advisories = doc
            .get("security-advisories")
            .and_then(|a| a.get("api-url"))
            .and_then(Value::as_str)
            .map(|a| absolute(url, a));
        if repo.metadata.is_none() {
            // Composer 1: every version in place, or in the files it includes.
            let mut packages = doc.get("packages").and_then(Value::as_object).cloned().unwrap_or_default();
            let includes: Vec<String> =
                doc.get("includes").and_then(Value::as_object).map_or(Vec::new(), |i| i.keys().cloned().collect());
            for include in includes {
                match repo.get_json(net, &absolute(url, &include), refresh).await {
                    Ok(included) => {
                        if let Some(more) = included.get("packages").and_then(Value::as_object) {
                            packages.extend(more.clone());
                        }
                    }
                    Err(e) => repo.problem = Some(e.message),
                }
            }
            if packages.is_empty() && repo.problem.is_none() {
                repo.problem = Some(format!("{} uses a repository format pkgfussel cannot read", host(url)));
            }
            repo.inline = packages
                .into_iter()
                .map(|(name, versions)| {
                    let list = match versions {
                        Value::Object(by_version) => by_version.into_iter().map(|(_, v)| v).collect(),
                        Value::Array(list) => list,
                        _ => Vec::new(),
                    };
                    (name.to_ascii_lowercase(), list)
                })
                .collect();
        }
        repo
    }

    pub async fn get_json(&self, net: &Net, url: &str, refresh: bool) -> Result<Value> {
        // The login of the repository goes to its own host only, not to another one it points to.
        let auth = self.auth.as_deref().filter(|_| host(url) == host(&self.url));
        net.get(url, "application/json", auth, refresh).await?.json(url)
    }

    fn may_have(&self, name: &str) -> bool {
        match &self.available {
            Some(names) => names.iter().any(|n| n == name) || self.patterns.iter().any(|p| matches_pattern(p, name)),
            None => true,
        }
    }

    /// `None` when it does not have `name`.
    async fn releases(&self, net: &Net, name: &str, refresh: bool) -> Result<Option<(Vec<Release>, bool)>> {
        if let Some(problem) = &self.problem {
            return Err(pkgfussel_core::Error::unavailable(problem.clone()));
        }
        if !self.may_have(name) {
            return Ok(None);
        }
        let Some(template) = &self.metadata else {
            return Ok(self.inline.get(name).map(|list| (expand(list, false), false)));
        };
        let url = template.replace("%package%", name);
        let auth = self.auth.as_deref().filter(|_| host(&url) == host(&self.url));
        let fetched = match net.get(&url, "application/json", auth, refresh).await {
            Ok(fetched) => fetched,
            Err(e) if e.kind == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let doc: Map<String, Value> = fetched.json(&url)?;
        let minified = doc.get("minified").and_then(Value::as_str) == Some("composer/2.0");
        let list = doc.get("packages").and_then(|p| p.get(name)).and_then(Value::as_array);
        Ok(list.map(|list| (expand(list, minified), fetched.stale)))
    }

    async fn search(&self, net: &Net, query: &str, refresh: bool) -> Vec<SearchHit> {
        let query = query.trim().to_ascii_lowercase();
        if let Some(template) = &self.search {
            let url = template.replace("%query%", &query_text(&query)).replace("%type%", "");
            let Ok(found) = self.get_json(net, &url, refresh).await else { return Vec::new() };
            let results = found.get("results").and_then(Value::as_array).cloned().unwrap_or_default();
            return results
                .iter()
                .filter(|r| r.get("virtual") != Some(&Value::Bool(true)))
                .filter_map(|r| {
                    Some(SearchHit {
                        name: r.get("name")?.as_str()?.to_owned(),
                        version: None,
                        description: r
                            .get("description")
                            .and_then(Value::as_str)
                            .map(|d| d.trim().to_owned())
                            .filter(|d| !d.is_empty()),
                        downloads: r.get("downloads").and_then(Value::as_u64),
                    })
                })
                .collect();
        }
        let names: Vec<&String> = match &self.available {
            Some(names) => names.iter().collect(),
            None => self.inline.keys().collect(),
        };
        names
            .into_iter()
            .filter(|n| n.contains(&query))
            .take(25)
            .map(|n| SearchHit { name: n.clone(), version: None, description: None, downloads: None })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_relative_to_the_repository() {
        let base = "https://repo.packagist.com/acme";
        assert_eq!(absolute(base, "/acme/p2/%package%.json"), "https://repo.packagist.com/acme/p2/%package%.json");
        assert_eq!(absolute(base, "include/all$1.json"), "https://repo.packagist.com/acme/include/all$1.json");
        assert_eq!(
            absolute(base, "https://cdn.example.org/p2/%package%.json"),
            "https://cdn.example.org/p2/%package%.json"
        );
        assert!(matches_pattern("acme/*", "acme/tools") && !matches_pattern("acme/*", "other/tools"));
    }
}
