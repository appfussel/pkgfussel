use pkgfussel_core::{Command, Error, Result, Step, json_edit, toml_file};
use serde::Serialize;
use specta::Type;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::ipc::Channel;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

/// What the console hears from a running package manager.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ProcessEvent {
    /// A command started; its `id` cancels it.
    Started {
        id: u32,
        command: String,
    },
    Output {
        text: String,
        error: bool,
    },
}

/// The package manager commands that run now, so they can be cancelled.
#[derive(Default)]
pub struct Processes {
    next: AtomicU32,
    running: Mutex<HashMap<u32, Running>>,
}

struct Running {
    pid: Option<u32>,
    cancelled: bool,
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl Processes {
    /// Runs `steps` one after the other and stops at the first that fails.
    pub async fn run(&self, steps: &[Step], events: &Channel<ProcessEvent>) -> Result<()> {
        for step in steps {
            match step {
                Step::Run(command) => self.run_one(command, events).await?,
                Step::SetJson { file, keys, value } => {
                    let _ = events.send(ProcessEvent::Output { text: step.display(), error: false });
                    let (file, keys, value) = (PathBuf::from(file), keys.clone(), value.clone());
                    tauri::async_runtime::spawn_blocking(move || json_edit::set_string_in_file(&file, &keys, &value))
                        .await
                        .map_err(|e| Error::internal(e.to_string()))??;
                }
                Step::SetToml { file, keys, value } => {
                    let _ = events.send(ProcessEvent::Output { text: step.display(), error: false });
                    let (file, keys, value) = (PathBuf::from(file), keys.clone(), value.clone());
                    tauri::async_runtime::spawn_blocking(move || toml_file::set_string_in_file(&file, &keys, &value))
                        .await
                        .map_err(|e| Error::internal(e.to_string()))??;
                }
                Step::WriteFile { file, content, .. } => {
                    let _ = events.send(ProcessEvent::Output { text: step.display(), error: false });
                    let (file, content) = (PathBuf::from(file), content.clone());
                    tauri::async_runtime::spawn_blocking(move || std::fs::write(&file, content))
                        .await
                        .map_err(|e| Error::internal(e.to_string()))?
                        .map_err(|e| Error::internal(e.to_string()))?;
                }
            }
        }
        Ok(())
    }

    async fn run_one(&self, command: &Command, events: &Channel<ProcessEvent>) -> Result<()> {
        let shown = command.display();
        // Finds `npm.cmd` and the like on Windows too.
        let program = which::which(&command.program).map_err(|_| {
            Error::not_found(format!("{} was not found; is it installed and in PATH?", command.program))
        })?;
        let mut child = tokio::process::Command::new(program);
        child
            .args(&command.args)
            .current_dir(&command.cwd)
            .envs(command.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            // Plain text for the console, and no questions nobody can answer.
            .env("NO_COLOR", "1")
            .env("FORCE_COLOR", "0")
            .env("npm_config_color", "false")
            .env("npm_config_progress", "false")
            .env("npm_config_fund", "false")
            .env("npm_config_update_notifier", "false")
            .env("npm_config_confirm_modules_purge", "false");
        // Its own process group, so cancelling stops the scripts it started as well.
        #[cfg(unix)]
        child.process_group(0);
        #[cfg(windows)]
        child.creation_flags(CREATE_NO_WINDOW);
        let mut child = child.spawn().map_err(|e| Error::internal(format!("Cannot start {}: {e}", command.program)))?;

        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.lock().insert(id, Running { pid: child.id(), cancelled: false });
        tracing::info!("run {shown} in {}", command.cwd);
        let _ = events.send(ProcessEvent::Started { id, command: shown.clone() });

        let stdout = forward(child.stdout.take(), events, false);
        let stderr = forward(child.stderr.take(), events, true);
        let (status, ..) = tokio::join!(child.wait(), stdout, stderr);
        let cancelled = self.lock().remove(&id).is_some_and(|r| r.cancelled);
        let status = status.map_err(|e| Error::internal(e.to_string()))?;
        if cancelled {
            return Err(Error::cancelled());
        }
        if !status.success() {
            let code = status.code().map_or_else(|| "a signal".to_owned(), |c| format!("exit code {c}"));
            return Err(Error::failed(format!("{shown} failed with {code}")));
        }
        Ok(())
    }

    /// Stops the command `id` and everything it started.
    pub fn cancel(&self, id: u32) {
        let mut running = self.lock();
        let Some(process) = running.get_mut(&id) else { return };
        process.cancelled = true;
        if let Some(pid) = process.pid {
            kill_tree(pid);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u32, Running>> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }
}

async fn forward(stream: Option<impl AsyncRead + Unpin>, events: &Channel<ProcessEvent>, error: bool) {
    let Some(stream) = stream else { return };
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).await.is_ok_and(|n| n > 0) {
        let text = clean(&String::from_utf8_lossy(&line));
        if !text.trim().is_empty() {
            let _ = events.send(ProcessEvent::Output { text, error });
        }
        line.clear();
    }
}

/// A line without colour codes, and only the last state of one redrawn with `\r`.
fn clean(line: &str) -> String {
    let line = line.trim_end_matches(['\n', '\r']);
    let line = line.rsplit('\r').next().unwrap_or(line);
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next_if_eq(&'[').is_some() {
                // Parameters up to the final letter.
                while chars.next().is_some_and(|c| !c.is_ascii_alphabetic()) {}
            } else {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(unix)]
fn kill_tree(pid: u32) {
    let Ok(pid) = i32::try_from(pid) else { return };
    // SAFETY: only sends a signal; a negative pid names the process group the child leads.
    unsafe {
        libc::kill(-pid, libc::SIGTERM);
    }
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn cleans_lines() {
        assert_eq!(clean("\u{1b}[32madded\u{1b}[39m 1 package\n"), "added 1 package");
        assert_eq!(clean("progress 10%\rprogress 100%\r\n"), "progress 100%");
        assert_eq!(clean("plain"), "plain");
    }
}
