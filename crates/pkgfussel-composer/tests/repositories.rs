//! A private Composer repository with a login, served from this test on localhost.

use pkgfussel_composer::ComposerEcosystem;
use pkgfussel_core::{Ecosystem, Net, Severity};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `token:secret` in base64.
const LOGIN: &str = "Basic dG9rZW46c2VjcmV0";

/// Each path asked for, with the login it came with.
type Asked = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// Serves a small repository and notes what it is asked for.
fn serve() -> (String, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let path = first.split_whitespace().nth(1).unwrap_or("").to_owned();
            let mut auth = None;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("authorization")
                {
                    auth = Some(value.trim().to_owned());
                }
            }
            log.lock().unwrap().push((path.clone(), auth.clone()));
            let (status, body) = answer(&path, auth.as_deref());
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (url, asked)
}

fn answer(path: &str, auth: Option<&str>) -> (&'static str, String) {
    if auth != Some(LOGIN) {
        return ("401 Unauthorized", "{}".into());
    }
    let path = path.split('?').next().unwrap_or(path);
    match path {
        "/packages.json" => (
            "200 OK",
            r#"{"metadata-url": "/p2/%package%.json", "available-packages": ["acme/private"],
                "search": "/search.json?q=%query%", "security-advisories": {"metadata": false, "api-url": "/api/advisories"}}"#
                .into(),
        ),
        "/p2/acme/private.json" => (
            "200 OK",
            r#"{"minified": "composer/2.0", "packages": {"acme/private": [
                {"name": "acme/private", "version": "2.0.0-beta1", "description": "Ours", "license": ["proprietary"]},
                {"version": "1.2.0"},
                {"version": "1.1.0"}
            ]}}"#
                .into(),
        ),
        "/search.json" => ("200 OK", r#"{"results": [{"name": "acme/private", "description": "Ours"}]}"#.into()),
        "/api/advisories" => (
            "200 OK",
            r#"{"advisories": {"acme/private": [{"advisoryId": "ACME-1", "title": "Leaks", "link": "",
                "affectedVersions": "<1.2.0", "severity": "high"}]}}"#
                .into(),
        ),
        _ => ("404 Not Found", "{}".into()),
    }
}

fn project(url: &str, minimum: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let manifest = format!(
        r#"{{
    "name": "demo/demo",
    "repositories": [{{"type": "composer", "url": "{url}"}}, {{"packagist.org": false}}],
    "require": {{"acme/private": "^1.1 || ^2.0", "psr/log": "^3.0"}},
    "minimum-stability": "{minimum}",
    "prefer-stable": true
}}
"#
    );
    std::fs::write(dir.path().join("composer.json"), manifest).unwrap();
    dir
}

fn installed(dir: &std::path::Path, version: &str) {
    std::fs::create_dir_all(dir.join("vendor/composer")).unwrap();
    let packages = format!(r#"{{"packages": [{{"name": "acme/private", "version": "{version}"}}]}}"#);
    std::fs::write(dir.join("vendor/composer/installed.json"), packages).unwrap();
}

fn net(cache: &std::path::Path) -> Net {
    Net::new(Net::client().unwrap(), cache.to_owned(), Duration::from_secs(3600), None)
}

#[tokio::test]
async fn private_repository_with_a_login() {
    let (url, asked) = serve();
    let dir = project(&url, "stable");
    let root = dunce::canonicalize(dir.path()).unwrap();
    installed(&root, "1.1.0");
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let packages = ComposerEcosystem.packages(workspace).unwrap();

    // No login yet: the repository says no, and nothing falls back to packagist.org.
    let report = ComposerEcosystem.updates(&net, &root, &packages, false).await.unwrap();
    let private = report.packages.iter().find(|s| s.name == "acme/private").unwrap();
    assert!(private.error.as_deref().is_some_and(|e| e.contains("wants a login")), "{:?}", private.error);

    std::fs::write(
        root.join("auth.json"),
        r#"{"http-basic": {"127.0.0.1": {"username": "token", "password": "secret"}}}"#,
    )
    .unwrap();
    let report = ComposerEcosystem.updates(&net, &root, &packages, true).await.unwrap();
    let status = |name: &str| report.packages.iter().find(|s| s.name == name).unwrap();
    let private = status("acme/private");
    assert_eq!(
        (private.wanted.as_deref(), private.latest.as_deref(), &private.error),
        (Some("1.2.0"), Some("1.2.0"), &None)
    );
    // packagist.org is turned off, so psr/log is found nowhere, and the repository was not asked for it.
    assert!(status("psr/log").error.as_deref().is_some_and(|e| e.contains("No repository")));
    assert!(asked.lock().unwrap().iter().all(|(path, _)| !path.contains("psr")));

    let details = ComposerEcosystem.details(&net, &root, "acme/private", false).await.unwrap();
    assert_eq!((details.license.as_deref(), details.page.as_deref()), (Some("proprietary"), None));
    let hits = ComposerEcosystem.search(&net, &root, "priv", false).await.unwrap();
    assert_eq!(hits.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["acme/private"]);

    let found = ComposerEcosystem
        .advisories(&net, &root, &[("acme/private".into(), vec!["1.1.0".into(), "1.2.0".into()])], false)
        .await;
    assert!(found.problems.is_empty(), "{:?}", found.problems);
    assert_eq!(found.found.len(), 1);
    let found = &found.found[0];
    let advisory = &found.advisories[0];
    assert_eq!((found.version.as_str(), advisory.severity, advisory.url.as_deref()), ("1.1.0", Severity::High, None));
    assert_eq!((advisory.fixed.as_deref(), found.fix.as_deref()), (Some("1.2.0"), Some("1.2.0")));
    // Every request after the first carried the login.
    assert!(asked.lock().unwrap().iter().skip(2).all(|(_, auth)| auth.as_deref() == Some(LOGIN)));
}

#[tokio::test]
async fn minimum_stability_lets_pre_releases_in() {
    let (url, _) = serve();
    let dir = project(&url, "beta");
    let root = dunce::canonicalize(dir.path()).unwrap();
    installed(&root, "1.1.0");
    std::fs::write(
        root.join("auth.json"),
        r#"{"http-basic": {"127.0.0.1": {"username": "token", "password": "secret"}}}"#,
    )
    .unwrap();
    let cache = tempfile::tempdir().unwrap();
    let net = net(cache.path());
    let workspace = &ComposerEcosystem.workspaces(&root).unwrap()[0];
    let packages = ComposerEcosystem.packages(workspace).unwrap();
    let report = ComposerEcosystem.updates(&net, &root, &packages, false).await.unwrap();
    let private = report.packages.iter().find(|s| s.name == "acme/private").unwrap();
    // prefer-stable keeps 1.2.0 while betas are allowed.
    assert_eq!(private.wanted.as_deref(), Some("1.2.0"));

    let manifest = std::fs::read_to_string(root.join("composer.json"))
        .unwrap()
        .replace("\"prefer-stable\": true", "\"prefer-stable\": false");
    std::fs::write(root.join("composer.json"), manifest).unwrap();
    let report = ComposerEcosystem.updates(&net, &root, &packages, false).await.unwrap();
    let private = report.packages.iter().find(|s| s.name == "acme/private").unwrap();
    assert_eq!((private.wanted.as_deref(), private.latest.as_deref()), (Some("2.0.0-beta1"), Some("2.0.0-beta1")));
}
