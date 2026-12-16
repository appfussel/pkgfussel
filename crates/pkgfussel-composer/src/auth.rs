//! Logins for Composer repositories: `auth.json` in Composer's home folder and in the project, and
//! the `COMPOSER_AUTH` variable, each overriding the one before. A login only goes to its host.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Default)]
#[serde(default)]
struct AuthFile {
    #[serde(rename = "http-basic")]
    http_basic: HashMap<String, Basic>,
    bearer: HashMap<String, String>,
}

#[derive(Deserialize, Clone)]
struct Basic {
    username: String,
    password: String,
}

#[derive(Default)]
pub struct Logins {
    basic: HashMap<String, Basic>,
    bearer: HashMap<String, String>,
}

impl Logins {
    pub fn read(root: &Path) -> Self {
        let mut logins = Self::default();
        let files = [home().map(|h| h.join("auth.json")), Some(root.join("auth.json"))];
        for text in files.into_iter().flatten().filter_map(|f| std::fs::read_to_string(f).ok()) {
            logins.add(&text);
        }
        if let Ok(text) = std::env::var("COMPOSER_AUTH") {
            logins.add(&text);
        }
        logins
    }

    fn add(&mut self, text: &str) {
        let Ok(file) = serde_json::from_str::<AuthFile>(text) else { return };
        for (host, basic) in file.http_basic {
            self.basic.insert(host.to_ascii_lowercase(), basic);
        }
        for (host, token) in file.bearer {
            self.bearer.insert(host.to_ascii_lowercase(), token);
        }
    }

    /// The Authorization header for `url`, from the login of its host.
    pub fn header(&self, url: &str) -> Option<String> {
        let host = host(url).to_ascii_lowercase();
        let bare = host.split(':').next().unwrap_or(&host).to_owned();
        for key in [&host, &bare] {
            if let Some(b) = self.basic.get(key) {
                return Some(format!("Basic {}", BASE64.encode(format!("{}:{}", b.username, b.password))));
            }
            if let Some(token) = self.bearer.get(key) {
                return Some(format!("Bearer {token}"));
            }
        }
        None
    }
}

pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?']).next().unwrap_or(rest);
    host.rsplit_once('@').map_or(host, |(_, h)| h)
}

/// Composer's home folder: `COMPOSER_HOME`, else `%APPDATA%\Composer` on Windows, `~/.composer`
/// where it exists, else `~/.config/composer`.
pub fn home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("COMPOSER_HOME") {
        return Some(PathBuf::from(home));
    }
    if cfg!(windows) {
        return dirs::config_dir().map(|d| d.join("Composer"));
    }
    let old = dirs::home_dir().map(|h| h.join(".composer"));
    if old.as_ref().is_some_and(|d| d.is_dir()) {
        return old;
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .map(|d| d.join("composer"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logins_go_to_their_host_only() {
        let mut logins = Logins::default();
        logins.add(
            r#"{"http-basic": {"repo.packagist.com": {"username": "token", "password": "secret"}},
                       "bearer": {"satis.example.org:8443": "abc"}}"#,
        );
        logins.add(r#"{"bearer": {"other.example.org": "xyz"}}"#);
        assert_eq!(
            logins.header("https://repo.packagist.com/acme/p2/a/b.json").as_deref(),
            Some("Basic dG9rZW46c2VjcmV0")
        );
        assert_eq!(logins.header("https://satis.example.org:8443/packages.json").as_deref(), Some("Bearer abc"));
        assert_eq!(logins.header("https://other.example.org/x").as_deref(), Some("Bearer xyz"));
        assert_eq!(logins.header("https://repo.packagist.org/p2/a/b.json"), None);
        assert_eq!(logins.header("https://evil.example.com/?u=repo.packagist.com"), None);
    }
}
