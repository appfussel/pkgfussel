use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use pkgfussel_core::{ConfigFormat, ConfigValue, config_edit};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const NPM_REGISTRY: &str = "https://registry.npmjs.org";

/// The registries a project uses: `registry` and `@scope:registry` from the user's and the project's
/// `.npmrc`, and the logins for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registries {
    default: String,
    scoped: HashMap<String, String>,
    /// By the registry they are for, as `.npmrc` names it: `//host/path/`.
    logins: HashMap<String, Login>,
}

/// What an `.npmrc` holds to log in to one registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Login {
    token: Option<String>,
    /// `user:password` in base64.
    basic: Option<String>,
    username: Option<String>,
    /// In base64, as npm writes it.
    password: Option<String>,
}

impl Default for Registries {
    fn default() -> Self {
        Self { default: NPM_REGISTRY.to_owned(), scoped: HashMap::new(), logins: HashMap::new() }
    }
}

impl Registries {
    /// The project's `.npmrc` wins over the user's.
    pub async fn load(root: &Path) -> Self {
        let mut registries = Self::default();
        for path in [user_npmrc(), Some(root.join(".npmrc"))].into_iter().flatten() {
            if let Ok(text) = tokio::fs::read_to_string(&path).await {
                registries.read(&text);
            }
        }
        registries
    }

    fn read(&mut self, text: &str) {
        // Read as npm does: comments after a value and quotes do not belong to it.
        let entries = config_edit::read(ConfigFormat::Ini, text).unwrap_or_default();
        for entry in entries {
            let ([key], ConfigValue::Text { value }) = (entry.key.as_slice(), &entry.value) else { continue };
            let key = key.as_str();
            let value = expand_env(value);
            if key == "registry" {
                self.default = value.trim_end_matches('/').to_owned();
            } else if let Some(scope) = key.strip_suffix(":registry").filter(|s| s.starts_with('@')) {
                self.scoped.insert(scope.to_owned(), value.trim_end_matches('/').to_owned());
            } else if let Some((place, field)) = key.rsplit_once(':').filter(|(p, _)| p.starts_with("//")) {
                let place = if place.ends_with('/') { place.to_owned() } else { format!("{place}/") };
                let login = self.logins.entry(place).or_default();
                let value = Some(value).filter(|v| !v.is_empty());
                match field {
                    "_authToken" => login.token = value,
                    "_auth" => login.basic = value,
                    "username" => login.username = value,
                    "_password" => login.password = value,
                    _ => {}
                }
            }
        }
    }

    /// The registry `name` is fetched from, without a trailing slash.
    pub fn for_package(&self, name: &str) -> &str {
        name.split_once('/').and_then(|(scope, _)| self.scoped.get(scope)).unwrap_or(&self.default)
    }

    /// The Authorization header for the registry of `name`: the login whose `//host/path/` the
    /// registry's address starts with, the longest one when several do. Never one for another host.
    pub fn auth_for(&self, name: &str) -> Option<String> {
        let registry = self.for_package(name);
        let place = format!("//{}/", registry.split_once("://").map_or(registry, |(_, rest)| rest));
        let (_, login) =
            self.logins.iter().filter(|(p, _)| place.starts_with(p.as_str())).max_by_key(|(p, _)| p.len())?;
        if let Some(token) = &login.token {
            return Some(format!("Bearer {token}"));
        }
        if let Some(basic) = &login.basic {
            return Some(format!("Basic {basic}"));
        }
        let (user, password) = (login.username.as_ref()?, login.password.as_ref()?);
        let password = String::from_utf8(BASE64.decode(password).ok()?).ok()?;
        Some(format!("Basic {}", BASE64.encode(format!("{user}:{password}"))))
    }

    /// The URL of `name`'s document; the slash of a scoped name is encoded.
    pub fn url(&self, name: &str) -> String {
        format!("{}/{}", self.for_package(name), name.replace('/', "%2f"))
    }

    /// Whether `name` comes from the public npm registry, which has a website.
    pub fn is_public(&self, name: &str) -> bool {
        self.for_package(name) == NPM_REGISTRY
    }
}

fn user_npmrc() -> Option<PathBuf> {
    std::env::var_os("NPM_CONFIG_USERCONFIG").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".npmrc")))
}

/// `${NAME}` replaced by the environment variable, as npm does; unknown ones become empty.
fn expand_env(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            rest = &rest[start..];
            break;
        };
        out.push_str(&std::env::var(&rest[start + 2..start + end]).unwrap_or_default());
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_and_default() {
        let mut r = Registries::default();
        r.read("# comment\nregistry = https://mirror.example/npm/\n@acme:registry=\"https://npm.acme.dev\"\n//npm.acme.dev/:_authToken=${TOKEN}\n");
        assert_eq!(r.for_package("left-pad"), "https://mirror.example/npm");
        assert_eq!(r.url("@acme/ui"), "https://npm.acme.dev/@acme%2fui");
        assert_eq!(r.url("@types/node"), "https://mirror.example/npm/@types%2fnode");
        assert!(!r.is_public("left-pad"));
        assert!(Registries::default().is_public("@types/node"));
    }

    #[test]
    fn logins_go_to_their_registry_only() {
        let mut r = Registries::default();
        r.read(
            "@fortawesome:registry=https://npm.fontawesome.com/\n//npm.fontawesome.com/:_authToken=ABC # mine\n\
             @acme:registry=https://npm.acme.dev/api/npm/\n//npm.acme.dev/api/:username=me\n//npm.acme.dev/api/:_password=c2VjcmV0\n\
             //npm.acme.dev/api/npm/:_auth=QUJD\n",
        );
        assert_eq!(r.auth_for("@fortawesome/fontawesome-pro").as_deref(), Some("Bearer ABC"));
        // The longest place wins.
        assert_eq!(r.auth_for("@acme/ui").as_deref(), Some("Basic QUJD"));
        // Nothing for the public registry, nor for a host that only starts the same.
        assert_eq!(r.auth_for("left-pad"), None);
        r.read("registry=https://npm.fontawesome.com.evil.example/\n");
        assert_eq!(r.auth_for("left-pad"), None);

        let mut r = Registries::default();
        r.read("registry=https://npm.acme.dev/api/\n//npm.acme.dev/api/:username=me\n//npm.acme.dev/api/:_password=c2VjcmV0\n");
        assert_eq!(r.auth_for("x").as_deref(), Some(format!("Basic {}", BASE64.encode("me:secret")).as_str()));
    }

    #[test]
    fn environment() {
        // PATH is set wherever the tests run.
        assert_eq!(expand_env("${PATH}"), std::env::var("PATH").unwrap());
        assert_eq!(expand_env("a${PKGFUSSEL_NOT_SET}b"), "ab");
        assert_eq!(expand_env("no ${end"), "no ${end");
    }
}
