//! Readiness: "can this server actually do its job?" — i.e. do the external
//! tools (yt-dlp, gallery-dl, ffmpeg) start?
//!
//! The tools are **not** run on every `/readyz` request: that would let anyone
//! make the server spawn processes, and under load the check itself could time
//! out and make readiness flap. Instead a background task runs each tool's
//! version command once at startup and then every [`CHECK_INTERVAL`]; the
//! handler only reads the stored result.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use tokio::process::Command;

use crate::config::Config;

/// How often the background task checks the tools again.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(60);
/// A version command that takes longer than this counts as broken.
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// Result of the latest check of one tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    /// Not checked yet (the server just started).
    Unknown,
    Ok,
    Failed,
}

impl ToolStatus {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Ok,
            2 => Self::Failed,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug)]
struct Tool {
    name: &'static str,
    program: PathBuf,
    version_arg: &'static str,
    /// A [`ToolStatus`] stored as a number, so handlers can read it without a lock.
    status: AtomicU8,
}

/// Shared between the background checker and the `/readyz` handler.
/// Cloning is cheap (one `Arc`).
#[derive(Debug, Clone)]
pub struct Readiness {
    tools: Arc<[Tool]>,
}

impl Readiness {
    pub fn from_config(config: &Config) -> Self {
        let tool = |name, program: &PathBuf, version_arg| Tool {
            name,
            program: program.clone(),
            version_arg,
            status: AtomicU8::new(ToolStatus::Unknown as u8),
        };
        Self {
            tools: Arc::new([
                tool("yt-dlp", &config.ytdlp_path, "--version"),
                tool("gallery-dl", &config.gallerydl_path, "--version"),
                tool("ffmpeg", &config.ffmpeg_path, "-version"),
            ]),
        }
    }

    /// Run every tool's version command once and store the results.
    pub async fn check_now(&self) {
        for tool in self.tools.iter() {
            let output = version_output(tool).await;
            let ok = output.is_some();
            let was_ok = tool.status.load(Ordering::Relaxed) == ToolStatus::Ok as u8;
            if let Some(stdout) = &output
                && !was_ok
            {
                // Logged when a tool becomes usable (at startup or after a
                // failure), not every minute: the Render log then says which
                // yt-dlp / gallery-dl version this deploy runs.
                let version = first_line(stdout).unwrap_or_else(|| "unknown".into());
                tracing::info!(tool = tool.name, %version, "tool ready");
            }
            if !ok {
                // The path comes from our own config, never from a request.
                tracing::warn!(tool = tool.name, program = %tool.program.display(), "tool check failed");
            }
            let status = if ok {
                ToolStatus::Ok
            } else {
                ToolStatus::Failed
            };
            tool.status.store(status as u8, Ordering::Relaxed);
        }
    }

    /// Check now, then again every `interval`, for as long as the server runs.
    pub fn spawn_checks(&self, interval: Duration) -> tokio::task::JoinHandle<()> {
        let readiness = self.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            loop {
                ticker.tick().await; // the first tick fires immediately
                readiness.check_now().await;
            }
        })
    }

    /// Latest status of each tool, in a fixed order.
    pub fn statuses(&self) -> Vec<(&'static str, ToolStatus)> {
        self.tools
            .iter()
            .map(|t| {
                (
                    t.name,
                    ToolStatus::from_u8(t.status.load(Ordering::Relaxed)),
                )
            })
            .collect()
    }

    /// Ready = every tool passed its latest check.
    pub fn is_ready(&self) -> bool {
        self.statuses().iter().all(|(_, s)| *s == ToolStatus::Ok)
    }
}

/// Run the tool's version command. `Some(stdout)` when it exits with success
/// within [`CHECK_TIMEOUT`], `None` otherwise.
async fn version_output(tool: &Tool) -> Option<Vec<u8>> {
    let child = Command::new(&tool.program)
        .arg(tool.version_arg)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(CHECK_TIMEOUT, child).await {
        Ok(Ok(output)) if output.status.success() => Some(output.stdout),
        _ => None,
    }
}

/// Longest version text written to the log, in characters.
const MAX_VERSION_CHARS: usize = 100;

/// The first non-blank line of a version command's output, trimmed and cut
/// to [`MAX_VERSION_CHARS`]: `2026.10.26` for yt-dlp, `ffmpeg version 8.0.1 …`
/// for ffmpeg. `None` when there is no text at all.
fn first_line(output: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(output);
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(MAX_VERSION_CHARS).collect())
}

#[cfg(test)]
mod tests {
    use super::first_line;

    #[test]
    fn first_line_takes_the_version_line() {
        assert_eq!(first_line(b"2026.10.26\n").as_deref(), Some("2026.10.26"));
        assert_eq!(
            first_line(b"ffmpeg version 8.0.1 Copyright (c) 2000\nbuilt with gcc\n").as_deref(),
            Some("ffmpeg version 8.0.1 Copyright (c) 2000")
        );
        assert_eq!(first_line(b"\n  1.32.21  \n").as_deref(), Some("1.32.21"));
    }

    #[test]
    fn first_line_is_none_without_text() {
        assert_eq!(first_line(b""), None);
        assert_eq!(first_line(b"\n  \n"), None);
    }

    #[test]
    fn first_line_is_capped() {
        let long = "é".repeat(300);
        assert_eq!(first_line(long.as_bytes()).unwrap().chars().count(), 100);
    }
}
