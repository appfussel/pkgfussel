use crate::settings::Settings;
use pkgfussel_core::{Net, Result, SizeReport};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

pub struct AppState {
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    client: reqwest::Client,
    cache_dir: PathBuf,
    /// Measured sizes by workspace folder, with the install signature they belong to.
    sizes: Mutex<HashMap<String, (String, SizeReport)>>,
}

impl AppState {
    pub fn new(config_dir: &Path, cache_dir: PathBuf) -> Result<Self> {
        let settings_path = config_dir.join("settings.json");
        let settings = Settings::load(&settings_path);
        Ok(Self {
            settings: Mutex::new(settings),
            settings_path,
            client: Net::client()?,
            cache_dir,
            sizes: Mutex::default(),
        })
    }

    /// The network with the cache TTL and the GitHub settings of the current settings.
    pub fn net(&self) -> Net {
        let s = self.settings();
        let ttl = Duration::from_secs(u64::from(s.cache_ttl_minutes) * 60);
        Net::new(self.client.clone(), self.cache_dir.join("http"), ttl, Some(s.github_token))
            .with_github(s.github_notes)
    }

    /// The sizes measured for `dir`, if nothing was installed since.
    pub fn sizes(&self, dir: &str, signature: &str) -> Option<SizeReport> {
        let sizes = self.sizes.lock().unwrap_or_else(|e| e.into_inner());
        sizes.get(dir).filter(|(s, _)| s == signature).map(|(_, r)| r.clone())
    }

    pub fn keep_sizes(&self, dir: &str, signature: String, report: SizeReport) {
        self.sizes.lock().unwrap_or_else(|e| e.into_inner()).insert(dir.to_owned(), (signature, report));
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Changes the settings and saves them.
    pub fn update_settings<T>(&self, f: impl FnOnce(&mut Settings) -> T) -> T {
        let mut settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        let out = f(&mut settings);
        settings.save(&self.settings_path);
        out
    }
}
