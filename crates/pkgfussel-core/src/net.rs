use crate::{Error, Result};
use reqwest::StatusCode;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// HTTP for registries and release notes, with a cache on disk.
///
/// A response younger than the TTL comes from the cache unless `refresh` asks for a new one.
/// When the network fails, an older cached response is better than nothing and is marked stale.
#[derive(Clone)]
pub struct Net {
    client: reqwest::Client,
    cache: PathBuf,
    ttl: Duration,
    github_token: Option<String>,
    /// Whether GitHub may be asked at all; when not, no request goes there.
    github: bool,
}

/// A response body, and whether it is an old one from the cache.
pub struct Fetched {
    pub body: Vec<u8>,
    pub stale: bool,
}

impl Fetched {
    pub fn json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T> {
        serde_json::from_slice(&self.body).map_err(|e| Error::invalid(format!("{url}: {e}")))
    }
}

impl Net {
    /// The client shared by all calls; build it once.
    pub fn client() -> Result<reqwest::Client> {
        reqwest::Client::builder()
            .user_agent(concat!("pkgfussel/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| Error::internal(e.to_string()))
    }

    pub fn new(client: reqwest::Client, cache: PathBuf, ttl: Duration, github_token: Option<String>) -> Self {
        Self { client, cache, ttl, github_token: github_token.filter(|t| !t.trim().is_empty()), github: true }
    }

    /// The same, with GitHub allowed or not.
    pub fn with_github(mut self, allowed: bool) -> Self {
        self.github = allowed;
        self
    }

    pub fn github_allowed(&self) -> bool {
        self.github
    }

    /// `url` with `accept` as the wanted format; `auth` is the value of an Authorization header.
    pub async fn get(&self, url: &str, accept: &str, auth: Option<&str>, refresh: bool) -> Result<Fetched> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_str(accept).map_err(|e| Error::internal(e.to_string()))?);
        if let Some(auth) = auth {
            let mut value = HeaderValue::from_str(auth).map_err(|_| {
                Error::invalid(format!("the login for {} has characters a header cannot hold", host(url)))
            })?;
            value.set_sensitive(true);
            headers.insert(AUTHORIZATION, value);
        }
        self.fetch(url, accept, headers, None, refresh).await
    }

    /// `body` sent to `url` as JSON; the answer is cached by URL and body.
    pub async fn post_json(&self, url: &str, body: Vec<u8>, auth: Option<&str>, refresh: bool) -> Result<Fetched> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if let Some(auth) = auth {
            let mut value = HeaderValue::from_str(auth).map_err(|_| {
                Error::invalid(format!("the login for {} has characters a header cannot hold", host(url)))
            })?;
            value.set_sensitive(true);
            headers.insert(AUTHORIZATION, value);
        }
        let variant = String::from_utf8_lossy(&body).into_owned();
        self.fetch(url, &variant, headers, Some(body), refresh).await
    }

    /// A call to the GitHub API, with the token from the settings when there is one.
    pub async fn github(&self, url: &str, refresh: bool) -> Result<Fetched> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/vnd.github+json"));
        headers.insert("X-GitHub-Api-Version", HeaderValue::from_static("2022-11-28"));
        if let Some(token) = &self.github_token {
            let value = HeaderValue::from_str(&format!("Bearer {}", token.trim()))
                .map_err(|_| Error::invalid("the GitHub token has characters a header cannot hold"))?;
            headers.insert(AUTHORIZATION, value);
        }
        self.fetch(url, "github", headers, None, refresh).await
    }

    async fn fetch(
        &self,
        url: &str,
        variant: &str,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
        refresh: bool,
    ) -> Result<Fetched> {
        if !self.github && is_github(url) {
            return Err(Error::unsupported("GitHub is turned off in Settings"));
        }
        let authorized = headers.contains_key(AUTHORIZATION);
        let path = self.cache.join(cache_name(url, variant));
        let cached = read_cache(&path).await;
        if let Some((body, at)) = &cached
            && !refresh
            && at.elapsed().is_ok_and(|age| age < self.ttl)
        {
            return Ok(Fetched { body: body.clone(), stale: false });
        }
        let request = match body {
            Some(body) => self.client.post(url).body(body),
            None => self.client.get(url),
        };
        let response = match request.headers(headers).send().await {
            Ok(response) => response,
            Err(e) => {
                return match cached {
                    Some((body, _)) => Ok(Fetched { body, stale: true }),
                    None => Err(Error::unavailable(format!("Cannot reach {}: {}", host(url), source_text(&e)))),
                };
            }
        };
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(url, status, response.headers(), authorized));
        }
        let body = match response.bytes().await {
            Ok(body) => body.to_vec(),
            Err(e) => {
                return match cached {
                    Some((body, _)) => Ok(Fetched { body, stale: true }),
                    None => Err(Error::unavailable(format!("{}: {}", host(url), source_text(&e)))),
                };
            }
        };
        write_cache(&path, &body).await;
        Ok(Fetched { body, stale: false })
    }
}

fn is_github(url: &str) -> bool {
    let host = host(url);
    host == "github.com" || host.ends_with(".github.com") || host.ends_with("githubusercontent.com")
}

fn status_error(url: &str, status: StatusCode, headers: &HeaderMap, authorized: bool) -> Error {
    let host = host(url);
    let rate_limited = headers.get("x-ratelimit-remaining").is_some_and(|v| v == "0");
    match status {
        StatusCode::NOT_FOUND => Error::not_found(format!("Not found on {host}")),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
            if rate_limited || status == StatusCode::TOO_MANY_REQUESTS =>
        {
            let hint = if host == "api.github.com" { "; a GitHub token in Settings raises the limit" } else { "" };
            Error::unavailable(format!("{host} limits the requests for now{hint}"))
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN if authorized => {
            Error::unavailable(format!("{host} turned the login down ({status}); the token may be outdated"))
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            Error::unavailable(format!("{host} wants a login ({status}) and none is set for it"))
        }
        _ => Error::unavailable(format!("{host} answered {status}")),
    }
}

/// The innermost cause, which says what really failed (DNS, refused, timed out).
fn source_text(e: &(dyn std::error::Error + 'static)) -> String {
    let mut inner = e;
    while let Some(next) = inner.source() {
        inner = next;
    }
    inner.to_string()
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?']).next().unwrap_or(rest)
}

/// A file name for a cached response: a readable part for debugging, and a hash that tells them apart.
fn cache_name(url: &str, variant: &str) -> String {
    // FNV-1a: stable across builds, unlike the standard library's hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.bytes().chain([0]).chain(variant.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let readable: String = host(url)
        .chars()
        .chain(url.rsplit('/').next().unwrap_or_default().chars())
        .filter(|c| c.is_ascii_alphanumeric())
        .take(40)
        .collect();
    format!("{readable}-{hash:016x}.cache")
}

async fn read_cache(path: &Path) -> Option<(Vec<u8>, SystemTime)> {
    let modified = tokio::fs::metadata(path).await.ok()?.modified().ok()?;
    Some((tokio::fs::read(path).await.ok()?, modified))
}

async fn write_cache(path: &Path, body: &[u8]) {
    let Some(dir) = path.parent() else { return };
    if tokio::fs::create_dir_all(dir).await.is_err() {
        return;
    }
    // Written aside and moved, so a reader never sees half a file.
    let partial = path.with_extension("partial");
    if tokio::fs::write(&partial, body).await.is_ok() {
        let _ = tokio::fs::rename(&partial, path).await;
    }
}

/// `text` as a value in a URL's query: everything but letters, digits and `-._~` percent-encoded.
pub fn query_text(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_values() {
        assert_eq!(query_text("@scope/name x"), "%40scope%2Fname%20x");
        assert_eq!(query_text("serde_json-1.0~"), "serde_json-1.0~");
    }

    #[test]
    fn cache_names_differ_and_stay_readable() {
        let a = cache_name("https://registry.npmjs.org/@types%2fnode", "x");
        let b = cache_name("https://registry.npmjs.org/@types%2fnode", "y");
        assert_ne!(a, b);
        assert!(a.starts_with("registrynpmjsorgtypes2fnode-"), "{a}");
    }

    #[tokio::test]
    async fn github_can_be_turned_off() {
        let dir = tempfile::tempdir().unwrap();
        let net = Net::new(Net::client().unwrap(), dir.path().to_owned(), Duration::ZERO, None).with_github(false);
        for url in
            ["https://api.github.com/repos/a/b/releases", "https://raw.githubusercontent.com/a/b/HEAD/CHANGELOG.md"]
        {
            let error = net.get(url, "*/*", None, false).await.err().expect(url);
            assert_eq!(error.kind, crate::ErrorKind::Unsupported);
        }
        assert!(!is_github("https://notgithub.com.example/x"));
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://registry.npmjs.org/left-pad"), "registry.npmjs.org");
        assert_eq!(host("https://api.github.com?x=1"), "api.github.com");
    }

    #[tokio::test]
    async fn offline_falls_back_to_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        // Nothing listens on port 9 of localhost: the request fails at once.
        let url = "http://127.0.0.1:9/left-pad";
        let net = Net::new(Net::client().unwrap(), dir.path().to_owned(), Duration::ZERO, None);
        let error = net.get(url, "application/json", None, false).await.err().expect("no cache yet");
        assert_eq!(error.kind, crate::ErrorKind::Unavailable);
        assert!(error.message.starts_with("Cannot reach 127.0.0.1:9"), "{}", error.message);

        write_cache(&dir.path().join(cache_name(url, "application/json")), b"{}").await;
        let fetched = net.get(url, "application/json", None, true).await.unwrap();
        assert!(fetched.stale);
        assert_eq!(fetched.body, b"{}");
    }
}
