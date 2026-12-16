use std::path::Path;
use tracing::Level;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

/// Days of logs that are kept; older files are deleted at the next rotation.
const KEEP_DAYS: usize = 7;

/// Writes warnings and errors of all crates, and what pkgfussel itself reports, to one file per day in `dir`.
/// Panics land there too, so a crash leaves something to attach to a bug report.
pub fn init(dir: &Path, version: &str) {
    // The appender cleans up old files before it creates the folder, and complains on a first start.
    let _ = std::fs::create_dir_all(dir);
    let file = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("pkgfussel")
        .filename_suffix("log")
        .max_log_files(KEEP_DAYS)
        .build(dir);
    let filter = Targets::new()
        .with_default(Level::WARN)
        .with_target("pkgfussel_lib", Level::INFO)
        .with_target("frontend", Level::INFO)
        .with_target("panic", Level::ERROR);
    let (file, failed) = match file {
        Ok(file) => (Some(fmt::layer().with_ansi(false).with_writer(file)), None),
        Err(e) => (None, Some(e)),
    };
    let stderr = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));
    if tracing_subscriber::registry().with(file).with(stderr).with(filter).try_init().is_err() {
        return;
    }
    if let Some(e) = failed {
        eprintln!("cannot write logs to {}: {e}", dir.display());
    }

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!(target: "panic", "{info}\n{backtrace}");
        previous(info);
    }));
    tracing::info!("pkgfussel {version} on {} {}", std::env::consts::OS, std::env::consts::ARCH);
}
