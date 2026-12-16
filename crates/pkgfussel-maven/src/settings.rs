//! Maven's settings.xml: the logins of `<servers>`, `<mirrors>` and the repositories of active
//! profiles. The file is the one `.mvn/maven.config` passes with `--settings`, else
//! ~/.m2/settings.xml, as Maven run in the project would use it.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use roxmltree::{Document, Node};
use std::path::{Path, PathBuf};

pub const PROJECT_FILE: &str = ".mvn/settings.xml";
pub const MAVEN_CONFIG: &str = ".mvn/maven.config";

#[derive(Debug, Default)]
pub struct Settings {
    pub servers: Vec<Server>,
    pub mirrors: Vec<Mirror>,
    /// `id` and URL of the repositories of active profiles.
    pub repositories: Vec<(String, String)>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Server {
    pub id: String,
    pub username: Option<String>,
    pub password: Option<String>,
    /// `httpHeaders` of its configuration, e.g. a `Private-Token` or `Authorization`.
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, PartialEq)]
pub struct Mirror {
    pub id: String,
    pub url: String,
    pub of: String,
}

/// What a repository gets from the settings: the value of an Authorization header, or why it has none.
#[derive(Clone, Debug, PartialEq)]
pub enum Login {
    None,
    Header(String),
    Unusable(String),
}

fn child<'a>(node: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    node.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a>(node: Node<'a, 'a>, list: &str, item: &str) -> Vec<Node<'a, 'a>> {
    child(node, list).map(|l| l.children().filter(|c| c.has_tag_name(item)).collect()).unwrap_or_default()
}

fn text(node: Node, name: &str) -> Option<String> {
    child(node, name).and_then(|c| c.text()).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// `${env.NAME}` and `${user.home}` filled in; `None` while one stays unknown.
fn interpolate(value: &str) -> Option<String> {
    let mut out = value.to_owned();
    while let Some(start) = out.find("${") {
        let len = out[start..].find('}')?;
        let key = &out[start + 2..start + len];
        let found = match key.strip_prefix("env.") {
            Some(name) => std::env::var(name).ok(),
            None if key == "user.home" => dirs::home_dir().map(|h| h.to_string_lossy().into_owned()),
            None => None,
        }?;
        out = format!("{}{found}{}", &out[..start], &out[start + len + 1..]);
    }
    Some(out)
}

/// The arguments in `.mvn/maven.config`: one per line, or split at spaces as older Maven reads them.
fn maven_config(root: &Path) -> Vec<String> {
    std::fs::read_to_string(root.join(MAVEN_CONFIG))
        .map(|t| t.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// The settings file Maven uses in `root`.
pub fn file(root: &Path) -> Option<PathBuf> {
    let args = maven_config(root);
    let mut given = None;
    for (i, arg) in args.iter().enumerate() {
        if let Some(path) = arg.strip_prefix("--settings=") {
            given = Some(path.to_owned());
        } else if arg == "-s" || arg == "--settings" {
            given = args.get(i + 1).cloned();
        }
    }
    if let Some(path) = given {
        let path = path
            .replace("${session.rootDirectory}", &root.to_string_lossy())
            .replace("${maven.multiModuleProjectDirectory}", &root.to_string_lossy());
        return Some(root.join(path));
    }
    Some(dirs::home_dir()?.join(".m2/settings.xml"))
}

/// Profiles `.mvn/maven.config` turns on with `-P` or `--activate-profiles`.
fn profiles_given(root: &Path) -> Vec<String> {
    let args = maven_config(root);
    let mut out = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        let list = match arg.strip_prefix("--activate-profiles=") {
            Some(list) => Some(list.to_owned()),
            None if arg == "-P" || arg == "--activate-profiles" => args.get(i + 1).cloned(),
            None => arg.strip_prefix("-P").filter(|l| !l.is_empty()).map(str::to_owned),
        };
        out.extend(
            list.iter()
                .flat_map(|l| l.split(','))
                .map(|p| p.trim().to_owned())
                .filter(|p| !p.is_empty() && !p.starts_with(['!', '-'])),
        );
    }
    out
}

pub fn load(root: &Path) -> Settings {
    let text = file(root).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    parse(&text, &profiles_given(root))
}

/// The settings in `text`; `given` are profiles turned on beside its `activeProfiles`.
pub fn parse(text_: &str, given: &[String]) -> Settings {
    let Ok(doc) = Document::parse(text_) else { return Settings::default() };
    let root = doc.root_element();
    let servers = children(root, "servers", "server")
        .into_iter()
        .map(|s| Server {
            id: text(s, "id").unwrap_or_default(),
            username: text(s, "username"),
            password: text(s, "password"),
            headers: child(s, "configuration")
                .map(|c| children(c, "httpHeaders", "property"))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|p| Some((text(p, "name")?, text(p, "value")?)))
                .collect(),
        })
        .collect();
    let mirrors = children(root, "mirrors", "mirror")
        .into_iter()
        .filter_map(|m| {
            Some(Mirror { id: text(m, "id")?, url: text(m, "url")?, of: text(m, "mirrorOf").unwrap_or_default() })
        })
        .collect();
    let mut active: Vec<String> = children(root, "activeProfiles", "activeProfile")
        .iter()
        .filter_map(|p| p.text())
        .map(|p| p.trim().to_owned())
        .collect();
    active.extend(given.iter().cloned());
    let mut repositories = Vec::new();
    for profile in children(root, "profiles", "profile") {
        let by_default =
            child(profile, "activation").and_then(|a| text(a, "activeByDefault")).is_some_and(|d| d == "true");
        if !by_default && !text(profile, "id").is_some_and(|id| active.contains(&id)) {
            continue;
        }
        for repo in children(profile, "repositories", "repository") {
            if let (Some(id), Some(url)) = (text(repo, "id"), text(repo, "url")) {
                repositories.push((id, url));
            }
        }
    }
    Settings { servers, mirrors, repositories }
}

impl Mirror {
    /// Whether `mirrorOf` covers the repository `id` at `url`: `*`, `external:*`, `external:http:*`,
    /// ids, and `!id` to leave one out.
    fn covers(&self, id: &str, url: &str) -> bool {
        let local = url.contains("://localhost") || url.contains("://127.0.0.1") || url.starts_with("file:");
        let mut hit = false;
        for part in self.of.split(',').map(str::trim) {
            if let Some(left_out) = part.strip_prefix('!') {
                if left_out == id {
                    return false;
                }
                continue;
            }
            hit |= match part {
                "*" => true,
                "external:*" => !local,
                "external:http:*" => !local && url.starts_with("http:"),
                _ => part == id,
            };
        }
        hit
    }
}

impl Settings {
    /// The repository `id` at `url`, or the mirror that stands in for it.
    pub fn mirrored(&self, id: &str, url: &str) -> (String, String) {
        let mirror = self
            .mirrors
            .iter()
            .find(|m| m.of.split(',').any(|p| p.trim() == id))
            .or_else(|| self.mirrors.iter().find(|m| m.covers(id, url)));
        match mirror {
            Some(m) => (m.id.clone(), m.url.clone()),
            None => (id.to_owned(), url.to_owned()),
        }
    }

    /// The login of the server `id`.
    pub fn login(&self, id: &str) -> Login {
        let Some(server) = self.servers.iter().find(|s| s.id == id) else { return Login::None };
        let unknown = |what: &str| {
            Login::Unusable(format!("the {what} of server {id} in settings.xml uses a variable that is not set"))
        };
        if let Some((_, value)) = server.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case("authorization")) {
            return interpolate(value).map_or_else(|| unknown("Authorization header"), Login::Header);
        }
        if let Some((name, value)) = server.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case("private-token")) {
            // GitLab takes its token as a password too.
            let Some(token) = interpolate(value) else { return unknown(name) };
            return Login::Header(format!("Basic {}", BASE64.encode(format!("token:{token}"))));
        }
        let (Some(user), Some(password)) = (&server.username, &server.password) else { return Login::None };
        if password.starts_with('{') && password.ends_with('}') {
            return Login::Unusable(format!(
                "the password of server {id} in settings.xml is encrypted; use ${{env.NAME}} to give it to pkgfussel"
            ));
        }
        match (interpolate(user), interpolate(password)) {
            (Some(user), Some(password)) => {
                Login::Header(format!("Basic {}", BASE64.encode(format!("{user}:{password}"))))
            }
            _ => unknown("login"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: &str = r#"<settings>
  <servers>
    <server><id>company</id><username>ci</username><password>${env.PKGFUSSEL_TEST_TOKEN}</password></server>
    <server><id>locked</id><username>me</username><password>{COQLCE6DU6GtcS5P=}</password></server>
    <server><id>gitlab</id><configuration><httpHeaders><property><name>Private-Token</name><value>abc</value></property></httpHeaders></configuration></server>
  </servers>
  <mirrors>
    <mirror><id>proxy</id><url>https://proxy.example.com/maven</url><mirrorOf>external:*,!company</mirrorOf></mirror>
  </mirrors>
  <profiles>
    <profile><id>company</id><repositories><repository><id>company</id><url>https://maven.company.example/releases</url></repository></repositories></profile>
    <profile><id>off</id><repositories><repository><id>off</id><url>https://off.example</url></repository></repositories></profile>
  </profiles>
  <activeProfiles><activeProfile>company</activeProfile></activeProfiles>
</settings>"#;

    #[test]
    fn servers_mirrors_and_profiles() {
        let settings = parse(SETTINGS, &[]);
        assert_eq!(parse(SETTINGS, &["off".to_owned()]).repositories.len(), 2);
        assert_eq!(
            settings.repositories,
            [("company".to_owned(), "https://maven.company.example/releases".to_owned())]
        );
        assert_eq!(settings.mirrored("central", "https://repo.maven.apache.org/maven2").0, "proxy");
        assert_eq!(settings.mirrored("company", "https://maven.company.example/releases").0, "company");
        assert_eq!(settings.mirrored("dev", "http://localhost:8081/repo").0, "dev");

        assert!(matches!(settings.login("company"), Login::Unusable(_)));
        // SAFETY of the test: the variable is only read by this test.
        unsafe { std::env::set_var("PKGFUSSEL_TEST_TOKEN", "secret") };
        assert_eq!(settings.login("company"), Login::Header(format!("Basic {}", BASE64.encode("ci:secret"))));
        assert!(matches!(settings.login("locked"), Login::Unusable(m) if m.contains("encrypted")));
        assert_eq!(settings.login("gitlab"), Login::Header(format!("Basic {}", BASE64.encode("token:abc"))));
        assert_eq!(settings.login("proxy"), Login::None);
    }

    #[test]
    fn settings_given_in_maven_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".mvn")).unwrap();
        std::fs::write(dir.path().join(MAVEN_CONFIG), "--batch-mode\n-s\n${session.rootDirectory}/.mvn/settings.xml\n")
            .unwrap();
        assert_eq!(file(dir.path()), Some(dir.path().join(dir.path().join(".mvn/settings.xml"))));
        std::fs::write(
            dir.path().join(MAVEN_CONFIG),
            "--settings=.mvn/settings.xml\n-P\nci,!slow\n--activate-profiles=company",
        )
        .unwrap();
        assert_eq!(file(dir.path()), Some(dir.path().join(".mvn/settings.xml")));
        assert_eq!(profiles_given(dir.path()), ["ci", "company"]);
    }
}
