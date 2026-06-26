use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager};

use crate::models::{self, ModelSize};
use crate::AppState;

#[derive(Deserialize)]
struct WorkerResponse {
    status: Option<String>,
    ok: Option<bool>,
    text: Option<String>,
    error: Option<String>,
}

pub(crate) struct ParakeetWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
}

impl ParakeetWorker {
    fn spawn(app: &AppHandle, model_dir: &Path) -> Result<Self> {
        let script = resolve_script(app)?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 8);

        #[cfg(target_os = "windows")]
        let python = "python";
        #[cfg(not(target_os = "windows"))]
        let python = "python3";

        let mut cmd = Command::new(python);
        cmd.arg(&script)
            .arg("--worker")
            .arg("--model_dir")
            .arg(model_dir)
            .arg("--threads")
            .arg(threads.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        if let Some(path) = nvidia_pip_bin_path() {
            cmd.env("PATH", path);
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().context("Failed to spawn Parakeet worker")?;
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("Parakeet worker has no stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Parakeet worker has no stdout"))?;

        let mut worker = Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        };
        worker.wait_ready(Duration::from_secs(120))?;
        Ok(worker)
    }

    fn wait_ready(&mut self, timeout: Duration) -> Result<()> {
        let deadline = std::time::Instant::now() + timeout;
        let mut line = String::new();
        loop {
            if std::time::Instant::now() > deadline {
                return Err(anyhow!("Parakeet worker startup timed out"));
            }
            line.clear();
            self.stdout
                .read_line(&mut line)
                .context("Failed to read Parakeet worker startup message")?;
            let resp: WorkerResponse =
                serde_json::from_str(line.trim()).context("Invalid Parakeet worker startup JSON")?;
            if resp.status.as_deref() == Some("ready") {
                return Ok(());
            }
            if resp.ok == Some(false) {
                return Err(anyhow!(
                    resp.error
                        .unwrap_or_else(|| "Parakeet worker failed to start".to_string())
                ));
            }
        }
    }

    fn transcribe(&mut self, wav: &Path) -> Result<String> {
        let req = serde_json::json!({
            "cmd": "transcribe",
            "wav": wav.to_string_lossy(),
        });
        writeln!(self.stdin, "{req}").context("Failed to write Parakeet request")?;
        self.stdin.flush().context("Failed to flush Parakeet stdin")?;

        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .context("Failed to read Parakeet response")?;
        let resp: WorkerResponse =
            serde_json::from_str(line.trim()).context("Invalid Parakeet response JSON")?;

        if resp.ok == Some(true) {
            Ok(resp.text.unwrap_or_default())
        } else {
            Err(anyhow!(
                resp.error
                    .unwrap_or_else(|| "Parakeet transcription failed".to_string())
            ))
        }
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for ParakeetWorker {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, r#"{{"cmd":"shutdown"}}"#);
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Prepends pip-installed NVIDIA CUDA/cuDNN DLL directories to PATH for the worker.
#[cfg(windows)]
fn nvidia_pip_bin_path() -> Option<String> {
    let python_root = dirs::data_dir()?.join("Python");
    let mut bins = Vec::new();
    let versions = std::fs::read_dir(&python_root).ok()?;
    for version in versions.flatten() {
        let nvidia_root = version.path().join("site-packages").join("nvidia");
        let libs = std::fs::read_dir(&nvidia_root).ok()?;
        for lib in libs.flatten() {
            let bin = lib.path().join("bin");
            if bin.is_dir() {
                bins.push(bin.to_string_lossy().into_owned());
            }
        }
    }
    if bins.is_empty() {
        return None;
    }
    let existing = std::env::var_os("PATH").unwrap_or_default();
    let joined = bins.join(";");
    Some(format!("{joined};{}", existing.to_string_lossy()))
}

#[cfg(not(windows))]
fn nvidia_pip_bin_path() -> Option<String> {
    None
}

fn resolve_script(app: &AppHandle) -> Result<PathBuf> {
    app.path()
        .resolve("resources/transcribe_parakeet.py", BaseDirectory::Resource)
        .map_err(|e| anyhow!("Failed to resolve transcribe_parakeet.py: {e}"))
}

pub fn shutdown(state: &Arc<AppState>) {
    *state.parakeet.lock() = None;
}

pub fn prewarm(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<Arc<AppState>>();
        let should_start = {
            let config = state.config.lock();
            config.model == ModelSize::ParakeetTdtV3.id()
                && models::model_exists(&ModelSize::ParakeetTdtV3)
        };
        if should_start {
            if let Err(e) = ensure_worker(&app, &state) {
                eprintln!("Parakeet prewarm failed: {e}");
            }
        }
    });
}

pub fn ensure_worker(app: &AppHandle, state: &Arc<AppState>) -> Result<()> {
    let mut guard = state.parakeet.lock();
    if let Some(worker) = guard.as_mut() {
        if worker.is_alive() {
            return Ok(());
        }
        *guard = None;
    }

    let model_dir = models::model_path(&ModelSize::ParakeetTdtV3);
    let worker = ParakeetWorker::spawn(app, &model_dir)?;
    *guard = Some(worker);
    Ok(())
}

pub fn transcribe(app: &AppHandle, state: &Arc<AppState>, wav: &Path) -> Result<String> {
    ensure_worker(app, state)?;
    {
        let mut guard = state.parakeet.lock();
        if let Some(worker) = guard.as_mut() {
            match worker.transcribe(wav) {
                Ok(text) => return Ok(text),
                Err(e) => eprintln!("Parakeet worker error (will restart): {e}"),
            }
        }
    }

    shutdown(state);
    ensure_worker(app, state)?;
    let mut guard = state.parakeet.lock();
    let worker = guard
        .as_mut()
        .ok_or_else(|| anyhow!("Parakeet worker failed to restart"))?;
    worker.transcribe(wav)
}