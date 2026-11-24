//! Run an external tool (yt-dlp, gallery-dl) safely.
//!
//! - Arguments are passed as a list, **never through a shell**: a URL like
//!   `https://x/$(rm -rf ~)` is just text to the tool.
//! - A semaphore caps how many tools run at once (each yt-dlp needs ~70 MB RAM).
//! - A time limit covers waiting for a slot *and* running; when it is hit the
//!   process is killed.
//! - stdout is capped (a misbehaving tool cannot fill our memory); stderr is
//!   kept (only its end) for error messages.

use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::Semaphore;

/// How much of stderr we keep (the end of it, where the error is).
const MAX_STDERR: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("could not start {program}: {source}")]
    Spawn { program: String, source: io::Error },
    #[error("timed out after {0:?}")]
    Timeout(Duration),
    #[error("output larger than {0} bytes")]
    OutputTooLarge(usize),
    #[error("I/O error while talking to the process: {0}")]
    Io(#[from] io::Error),
}

/// What a finished process produced.
#[derive(Debug)]
pub struct ProcessOutput {
    /// `None` if the process was killed by a signal.
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl ProcessOutput {
    pub fn success(&self) -> bool {
        self.exit_code == Some(0)
    }
}

/// Runs processes with a concurrency cap, a time limit and an output cap.
/// Create one and share it (`Arc`) between extractors.
#[derive(Debug)]
pub struct ProcessRunner {
    slots: Semaphore,
    timeout: Duration,
    max_stdout: usize,
}

impl ProcessRunner {
    pub fn new(max_concurrency: usize, timeout: Duration, max_stdout: usize) -> Self {
        Self {
            slots: Semaphore::new(max_concurrency.max(1)),
            timeout,
            max_stdout,
        }
    }

    /// Run `program` with `args` and collect its output.
    ///
    /// A non-zero exit code is **not** an error here — the caller looks at
    /// `stderr` to find out what went wrong.
    pub async fn run(
        &self,
        program: &Path,
        args: &[String],
    ) -> Result<ProcessOutput, ProcessError> {
        // If the time runs out, `run_inner`'s future is dropped, which drops the
        // child process, which kills it (`kill_on_drop`).
        tokio::time::timeout(self.timeout, self.run_inner(program, args))
            .await
            .unwrap_or(Err(ProcessError::Timeout(self.timeout)))
    }

    async fn run_inner(
        &self,
        program: &Path,
        args: &[String],
    ) -> Result<ProcessOutput, ProcessError> {
        // Wait for a free slot. The permit is released when `_slot` goes out of scope.
        let _slot = self
            .slots
            .acquire()
            .await
            .expect("semaphore is never closed");

        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|source| ProcessError::Spawn {
                program: program.display().to_string(),
                source,
            })?;
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");

        // Read both pipes *at the same time*. Reading one after the other can
        // deadlock: the child blocks writing to a full stderr pipe while we
        // wait for stdout to end. `try_join!` also stops early if stdout is too big.
        let (stdout, stderr) = tokio::try_join!(
            read_capped(stdout, self.max_stdout),
            read_tail(stderr, MAX_STDERR)
        )?;
        let status = child.wait().await?;

        Ok(ProcessOutput {
            exit_code: status.code(),
            stdout,
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        })
    }
}

/// Read everything, or fail as soon as there is more than `limit` bytes.
async fn read_capped(
    reader: impl AsyncRead + Unpin,
    limit: usize,
) -> Result<Vec<u8>, ProcessError> {
    let mut buf = Vec::new();
    // Ask for one byte more than allowed: getting it means "too large".
    reader.take(limit as u64 + 1).read_to_end(&mut buf).await?;
    if buf.len() > limit {
        return Err(ProcessError::OutputTooLarge(limit));
    }
    Ok(buf)
}

/// Read everything but keep only the last `keep` bytes.
pub(crate) async fn read_tail(
    mut reader: impl AsyncRead + Unpin,
    keep: usize,
) -> Result<Vec<u8>, ProcessError> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = reader.read(&mut chunk).await?;
        if n == 0 {
            return Ok(buf);
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 2 * keep {
            buf.drain(..buf.len() - keep);
        }
    }
}

/// Convenience for building `args`: `args(["-j", "--", url])`.
pub fn args<I, S>(items: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    items.into_iter().map(Into::into).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Instant;

    fn runner(timeout_ms: u64) -> ProcessRunner {
        ProcessRunner::new(4, Duration::from_millis(timeout_ms), 1024)
    }

    #[tokio::test]
    async fn captures_stdout_and_exit_code() {
        let out = runner(5000)
            .run(Path::new("echo"), &args(["hello"]))
            .await
            .unwrap();
        assert!(out.success());
        assert_eq!(out.stdout, b"hello\n");
    }

    #[tokio::test]
    async fn arguments_are_not_interpreted_by_a_shell() {
        let out = runner(5000)
            .run(Path::new("echo"), &args(["$(whoami); `id`"]))
            .await
            .unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), "$(whoami); `id`\n");
    }

    #[tokio::test]
    async fn failure_keeps_stderr_and_code() {
        let out = runner(5000)
            .run(
                Path::new("sh"),
                &args(["-c", "echo 'ERROR: boom' >&2; exit 3"]),
            )
            .await
            .unwrap();
        assert!(!out.success());
        assert_eq!(out.exit_code, Some(3));
        assert_eq!(out.stderr, "ERROR: boom\n");
    }

    #[tokio::test]
    async fn missing_program_is_a_spawn_error() {
        let err = runner(5000)
            .run(Path::new("/nonexistent/yt-dlp"), &[])
            .await
            .unwrap_err();
        assert!(matches!(err, ProcessError::Spawn { .. }), "{err:?}");
    }

    #[tokio::test]
    async fn slow_process_times_out_and_is_killed() {
        let started = Instant::now();
        // A unique argument so we can look for this exact process afterwards.
        let err = runner(300)
            .run(Path::new("sleep"), &args(["7.31415"]))
            .await
            .unwrap_err();
        assert!(matches!(err, ProcessError::Timeout(_)), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(2));

        tokio::time::sleep(Duration::from_millis(200)).await;
        let still_running = std::process::Command::new("pgrep")
            .args(["-f", "sleep 7.31415"])
            .status()
            .unwrap()
            .success();
        assert!(!still_running, "the timed-out process was not killed");
    }

    #[tokio::test]
    async fn too_much_output_is_refused() {
        let err = runner(5000)
            .run(Path::new("sh"), &args(["-c", "yes | head -c 100000"]))
            .await
            .unwrap_err();
        assert!(matches!(err, ProcessError::OutputTooLarge(1024)), "{err:?}");
    }

    #[tokio::test]
    async fn big_stderr_does_not_block() {
        // 1 MB on stderr would fill the pipe if we were not reading it.
        let out = runner(5000)
            .run(
                Path::new("sh"),
                &args([
                    "-c",
                    "head -c 1000000 /dev/zero | tr '\\0' x >&2; echo done",
                ]),
            )
            .await
            .unwrap();
        assert_eq!(out.stdout, b"done\n");
        assert!(out.stderr.len() <= 2 * MAX_STDERR);
    }

    #[tokio::test]
    async fn concurrency_is_limited() {
        let runner = Arc::new(ProcessRunner::new(2, Duration::from_secs(10), 1024));
        let started = Instant::now();
        let tasks: Vec<_> = (0..4)
            .map(|_| {
                let runner = runner.clone();
                tokio::spawn(async move { runner.run(Path::new("sleep"), &args(["0.3"])).await })
            })
            .collect();
        for task in tasks {
            task.await.unwrap().unwrap();
        }
        // 4 jobs of 0.3s with 2 slots = 2 rounds = at least 0.6s.
        assert!(started.elapsed() >= Duration::from_millis(600));
    }
}
