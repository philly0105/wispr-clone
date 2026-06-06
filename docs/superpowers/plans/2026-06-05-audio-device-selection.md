# Audio Input Device Selection — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let users pick their microphone in Settings; fall back to system default with a visible warning if the saved device is unavailable.

**Architecture:** Add `input_device: Option<String>` to persisted config. `AudioRecorder::start()` accepts the name, resolves the device, and sets a fallback flag. `on_hotkey_release` reads the flag and emits a `device-fallback` event the overlay displays for 3 seconds.

**Tech Stack:** Rust / cpal / Tauri v2 commands, React / TypeScript

---

## File Map

| File | Change |
|---|---|
| `src-tauri/src/config.rs` | Add `input_device` field |
| `src-tauri/src/audio.rs` | `start(device_name)`, `used_fallback` flag, `stop()` → `(Vec<f32>, bool)` |
| `src-tauri/src/lib.rs` | `list_input_devices` command; update `on_hotkey_press` / `on_hotkey_release` |
| `src-tauri/src/main.rs` | Register `list_input_devices` |
| `src/components/SettingsWindow.tsx` | Microphone dropdown row |
| `src/components/RecordingOverlay.tsx` | `device-fallback` warning |

---

### Task 1: Add `input_device` to Config

**Files:**
- Modify: `src-tauri/src/config.rs`

- [ ] **Step 1: Add the field**

Replace the `Config` struct and its `Default` impl in `src-tauri/src/config.rs`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub model: String,
    pub ai_cleanup: bool,
    pub ollama_url: String,
    #[serde(default)]
    pub input_device: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: "base".to_string(),
            ai_cleanup: false,
            ollama_url: "http://localhost:11434".to_string(),
            input_device: None,
        }
    }
}
```

- [ ] **Step 2: Add tests**

Append to the `#[cfg(test)]` block in `src-tauri/src/config.rs`:

```rust
#[test]
fn test_input_device_defaults_to_none_on_old_config() {
    // Simulates loading a saved config that predates this field
    let json = r#"{"model":"base","ai_cleanup":false,"ollama_url":"http://localhost:11434"}"#;
    let config: Config = serde_json::from_str(json).unwrap();
    assert_eq!(config.input_device, None);
}

#[test]
fn test_input_device_round_trip() {
    let config = Config {
        input_device: Some("My USB Mic".to_string()),
        ..Config::default()
    };
    let json = serde_json::to_string(&config).unwrap();
    let restored: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.input_device, Some("My USB Mic".to_string()));
}
```

- [ ] **Step 3: Run tests**

```
cd src-tauri && cargo test config
```

Expected: all config tests pass.

- [ ] **Step 4: Commit**

```
git add src-tauri/src/config.rs
git commit -m "feat: add input_device field to Config"
```

---

### Task 2: `list_input_devices` command

**Files:**
- Modify: `src-tauri/src/lib.rs` (commands module)
- Modify: `src-tauri/src/main.rs`

- [ ] **Step 1: Add the command**

Add this function inside `pub mod commands { ... }` in `src-tauri/src/lib.rs`, after `download_model`:

```rust
#[tauri::command]
pub fn list_input_devices() -> Vec<String> {
    use cpal::traits::HostTrait;
    cpal::default_host()
        .input_devices()
        .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}
```

- [ ] **Step 2: Register the command**

In `src-tauri/src/main.rs`, update the `invoke_handler` call:

```rust
.invoke_handler(tauri::generate_handler![
    wispr_clone_lib::commands::get_config,
    wispr_clone_lib::commands::save_config,
    wispr_clone_lib::commands::check_model_exists,
    wispr_clone_lib::commands::download_model,
    wispr_clone_lib::commands::list_input_devices,
])
```

- [ ] **Step 3: Verify it compiles**

```
cd src-tauri && cargo build 2>&1 | grep -E "^error"
```

Expected: no output (no errors).

- [ ] **Step 4: Commit**

```
git add src-tauri/src/lib.rs src-tauri/src/main.rs
git commit -m "feat: add list_input_devices command"
```

---

### Task 3: AudioRecorder device selection + fallback flag

**Files:**
- Modify: `src-tauri/src/audio.rs`

This task changes the `start()` signature, the `stop()` return type, and adds a `used_fallback` flag. Replace the entire file:

- [ ] **Step 1: Replace audio.rs**

```rust
use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub struct AudioRecorder {
    stop_flag: Arc<AtomicBool>,
    used_fallback: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<Result<Vec<f32>>>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            used_fallback: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    pub fn start(&mut self, device_name: Option<String>) -> Result<()> {
        if self.handle.is_some() {
            return Err(anyhow::anyhow!("Already recording"));
        }

        let stop = Arc::new(AtomicBool::new(false));
        self.stop_flag = Arc::clone(&stop);
        self.used_fallback.store(false, Ordering::Relaxed);
        let used_fallback = Arc::clone(&self.used_fallback);

        let handle = std::thread::spawn(move || -> Result<Vec<f32>> {
            let host = cpal::default_host();

            let device = match device_name {
                Some(name) => {
                    let found = host
                        .input_devices()?
                        .find(|d| d.name().map(|n| n == name).unwrap_or(false));
                    match found {
                        Some(d) => d,
                        None => {
                            used_fallback.store(true, Ordering::Relaxed);
                            host.default_input_device().ok_or_else(|| {
                                anyhow::anyhow!("No microphone found. Check Windows Settings > Privacy & Security > Microphone.")
                            })?
                        }
                    }
                }
                None => host.default_input_device().ok_or_else(|| {
                    anyhow::anyhow!("No microphone found. Check Windows Settings > Privacy & Security > Microphone.")
                })?,
            };

            let supported = device.default_input_config()?;
            let native_channels = supported.channels() as usize;
            let native_rate = supported.sample_rate().0 as usize;
            let sample_format = supported.sample_format();

            let config = cpal::StreamConfig {
                channels: native_channels as u16,
                sample_rate: supported.sample_rate(),
                buffer_size: cpal::BufferSize::Default,
            };

            let raw: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));

            macro_rules! build_stream {
                ($t:ty, $convert:expr) => {{
                    let writer = Arc::clone(&raw);
                    device.build_input_stream(
                        &config,
                        move |data: &[$t], _| {
                            writer.lock().extend(data.iter().map($convert));
                        },
                        |err| eprintln!("Audio stream error: {err}"),
                        None,
                    )?
                }};
            }

            let stream = match sample_format {
                SampleFormat::F32 => build_stream!(f32, |&s| s),
                SampleFormat::I16 => build_stream!(i16, |&s| s as f32 / 32768.0),
                SampleFormat::I32 => build_stream!(i32, |&s| s as f32 / 2_147_483_648.0),
                fmt => return Err(anyhow::anyhow!("Unsupported sample format: {fmt:?}")),
            };

            stream.play()?;

            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }

            drop(stream);

            let captured = raw.lock().clone();

            let mono: Vec<f32> = captured
                .chunks(native_channels)
                .map(|frame| frame.iter().sum::<f32>() / native_channels as f32)
                .collect();

            if mono.is_empty() {
                return Ok(mono);
            }

            const TARGET_RATE: usize = 16000;
            if native_rate == TARGET_RATE {
                return Ok(mono);
            }

            let ratio = native_rate as f64 / TARGET_RATE as f64;
            let out_len = (mono.len() as f64 / ratio) as usize;
            let mut resampled = Vec::with_capacity(out_len);
            for i in 0..out_len {
                let src = i as f64 * ratio;
                let lo = src.floor() as usize;
                let hi = (lo + 1).min(mono.len() - 1);
                let frac = src - src.floor();
                resampled.push(mono[lo] * (1.0 - frac) as f32 + mono[hi] * frac as f32);
            }
            Ok(resampled)
        });

        self.handle = Some(handle);
        Ok(())
    }

    /// Stops recording. Returns `(samples, fell_back)` where `fell_back` is true
    /// if the requested device was unavailable and the system default was used.
    pub fn stop(&mut self) -> Result<(Vec<f32>, bool)> {
        self.stop_flag.store(true, Ordering::Relaxed);
        let samples = self
            .handle
            .take()
            .ok_or_else(|| anyhow::anyhow!("Not recording"))?
            .join()
            .map_err(|_| anyhow::anyhow!("Recording thread panicked"))??;
        // Read after join() — happens-before guarantees thread's writes are visible
        let fell_back = self.used_fallback.load(Ordering::Relaxed);
        Ok((samples, fell_back))
    }
}
```

- [ ] **Step 2: Verify it compiles** (lib.rs still calls the old `start()` so expect errors here — that's fine, just check for audio.rs-internal errors)

```
cd src-tauri && cargo build 2>&1 | grep "src/audio"
```

Expected: no errors originating from `audio.rs` itself (errors from `lib.rs` callers are expected).

- [ ] **Step 3: Commit**

```
git add src-tauri/src/audio.rs
git commit -m "feat: AudioRecorder accepts device name, reports fallback"
```

---

### Task 4: Update pipeline (lib.rs) to use new signatures

**Files:**
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: Update `on_hotkey_press` to pass device name**

Replace:

```rust
if let Err(e) = state.recorder.lock().start() {
```

With:

```rust
let device_name = state.config.lock().input_device.clone();
if let Err(e) = state.recorder.lock().start(device_name) {
```

- [ ] **Step 2: Update `on_hotkey_release` to handle `(Vec<f32>, bool)`**

Replace the entire `let samples = match state.recorder.lock().stop() { ... };` block (lines 124–143 in the current file) with:

```rust
let (samples, fell_back) = match state.recorder.lock().stop() {
    Ok((s, _)) if s.is_empty() => {
        let msg = "No audio captured. Check Windows Settings > Privacy & Security > Microphone.";
        eprintln!("{msg}");
        let _ = app.emit("recording-error", msg);
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
        return;
    }
    Ok(result) => result,
    Err(e) => {
        eprintln!("Recording failed: {e}");
        let _ = app.emit("recording-error", e.to_string());
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
        return;
    }
};

if fell_back {
    let device_name = state.config.lock().input_device.clone().unwrap_or_default();
    let _ = app.emit("device-fallback", device_name);
}
```

- [ ] **Step 3: Verify full build**

```
cd src-tauri && cargo build 2>&1 | grep -E "^error"
```

Expected: no output.

- [ ] **Step 4: Commit**

```
git add src-tauri/src/lib.rs
git commit -m "feat: wire device name through recording pipeline, emit device-fallback"
```

---

### Task 5: Microphone dropdown in Settings

**Files:**
- Modify: `src/components/SettingsWindow.tsx`

- [ ] **Step 1: Replace SettingsWindow.tsx**

```tsx
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

interface Config {
  model: string;
  ai_cleanup: boolean;
  ollama_url: string;
  input_device: string | null;
}

const MODELS = [
  { value: "tiny",   label: "Tiny",   desc: "~75 MB · Fastest, less accurate" },
  { value: "base",   label: "Base",   desc: "~142 MB · Good balance (recommended)" },
  { value: "small",  label: "Small",  desc: "~466 MB · More accurate, slower" },
  { value: "medium", label: "Medium", desc: "~1.5 GB · Best accuracy" },
];

export default function SettingsWindow() {
  const [config, setConfig] = useState<Config>({
    model: "base",
    ai_cleanup: false,
    ollama_url: "http://localhost:11434",
    input_device: null,
  });
  const [inputDevices, setInputDevices] = useState<string[]>([]);
  const [modelOnDisk, setModelOnDisk] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [downloadError, setDownloadError] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    invoke<Config>("get_config").then(setConfig);
    invoke<string[]>("list_input_devices").then(setInputDevices);
  }, []);

  useEffect(() => {
    invoke<boolean>("check_model_exists", { model: config.model })
      .then(setModelOnDisk);
  }, [config.model]);

  async function handleSave() {
    await invoke("save_config", { config });
    setSaved(true);
    setTimeout(() => setSaved(false), 2000);
  }

  async function handleDownload() {
    setDownloading(true);
    setDownloadError("");
    try {
      await invoke("download_model", { model: config.model });
      setModelOnDisk(true);
    } catch (e) {
      setDownloadError(String(e));
    } finally {
      setDownloading(false);
    }
  }

  const selectedModel = MODELS.find((m) => m.value === config.model);

  return (
    <div className="settings">
      <h1>Wispr Clone</h1>

      <div className="setting-row">
        <div>
          <div className="setting-label">Hotkey</div>
          <div className="setting-desc">Hold to record</div>
        </div>
        <kbd>Ctrl + Shift + Space</kbd>
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-label">Microphone</div>
          <div className="setting-desc">Audio input device</div>
        </div>
        <select
          value={config.input_device ?? ""}
          onChange={(e) =>
            setConfig({
              ...config,
              input_device: e.target.value === "" ? null : e.target.value,
            })
          }
        >
          <option value="">System Default</option>
          {inputDevices.map((d) => (
            <option key={d} value={d}>{d}</option>
          ))}
        </select>
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-label">Whisper Model</div>
          <div className="setting-desc">{selectedModel?.desc}</div>
        </div>
        <select
          value={config.model}
          onChange={(e) => setConfig({ ...config, model: e.target.value })}
        >
          {MODELS.map((m) => (
            <option key={m.value} value={m.value}>{m.label}</option>
          ))}
        </select>
      </div>

      {!modelOnDisk && (
        <div className="setting-row">
          <div>
            <div className="warning">Model not downloaded</div>
            {downloadError && <div className="warning" style={{ marginTop: 4 }}>{downloadError}</div>}
          </div>
          <button onClick={handleDownload} disabled={downloading}>
            {downloading ? "Downloading…" : "Download"}
          </button>
        </div>
      )}

      <div className="setting-row">
        <div>
          <div className="setting-label">AI Cleanup</div>
          <div className="setting-desc">Fix grammar via local Ollama model</div>
        </div>
        <label className="toggle">
          <input
            type="checkbox"
            checked={config.ai_cleanup}
            onChange={(e) => setConfig({ ...config, ai_cleanup: e.target.checked })}
          />
          <span className="slider" />
        </label>
      </div>

      {config.ai_cleanup && (
        <div className="setting-row">
          <div className="setting-label">Ollama URL</div>
          <input
            type="text"
            value={config.ollama_url}
            style={{ width: 200 }}
            onChange={(e) => setConfig({ ...config, ollama_url: e.target.value })}
          />
        </div>
      )}

      <div className="setting-row save-row">
        <div />
        <button className={saved ? "saved" : ""} onClick={handleSave}>
          {saved ? "Saved!" : "Save Settings"}
        </button>
      </div>
    </div>
  );
}
```

- [ ] **Step 2: Commit**

```
git add src/components/SettingsWindow.tsx
git commit -m "feat: microphone dropdown in Settings"
```

---

### Task 6: Fallback warning in RecordingOverlay

**Files:**
- Modify: `src/components/RecordingOverlay.tsx`

- [ ] **Step 1: Replace RecordingOverlay.tsx**

```tsx
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";

type Phase = "recording" | "transcribing" | "error";

export default function RecordingOverlay() {
  const [phase, setPhase] = useState<Phase>("recording");
  const [errorMsg, setErrorMsg] = useState("");
  const [fallbackDevice, setFallbackDevice] = useState<string | null>(null);
  const fallbackTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const cleanups: (() => void)[] = [];

    listen("recording-start", () => setPhase("recording")).then((u) => cleanups.push(u));
    listen("transcribing-start", () => setPhase("transcribing")).then((u) => cleanups.push(u));
    listen<string>("recording-error", (e) => {
      setErrorMsg(e.payload);
      setPhase("error");
    }).then((u) => cleanups.push(u));
    listen<string>("device-fallback", (e) => {
      if (fallbackTimer.current) clearTimeout(fallbackTimer.current);
      setFallbackDevice(e.payload || "Selected device");
      fallbackTimer.current = setTimeout(() => setFallbackDevice(null), 3000);
    }).then((u) => cleanups.push(u));

    return () => {
      cleanups.forEach((u) => u());
      if (fallbackTimer.current) clearTimeout(fallbackTimer.current);
    };
  }, []);

  return (
    <div className="overlay-pill">
      <span className={`dot ${phase === "error" ? "recording" : phase}`} />
      <span>
        {phase === "error"
          ? (errorMsg || "Microphone error")
          : fallbackDevice
          ? `${fallbackDevice} unavailable, using default`
          : phase === "recording"
          ? "Recording…"
          : "Transcribing…"}
      </span>
    </div>
  );
}
```

- [ ] **Step 2: Run full dev build to verify no TypeScript errors**

```
cd .. && npm run build 2>&1 | grep -i error
```

Expected: no errors.

- [ ] **Step 3: Commit**

```
git add src/components/RecordingOverlay.tsx
git commit -m "feat: show device-fallback warning in recording overlay"
```

---

### Task 7: Smoke test

- [ ] **Step 1: Start the dev app**

```
cargo tauri dev
```

- [ ] **Step 2: Open Settings (tray → Open Settings)**

Verify: a **Microphone** dropdown appears between Hotkey and Whisper Model, populated with your system's input devices plus "System Default" at the top.

- [ ] **Step 3: Test system default**

Leave dropdown on "System Default", save, record. Verify transcription works as before.

- [ ] **Step 4: Test device selection**

Pick your actual microphone from the dropdown, save, record. Verify transcription works.

- [ ] **Step 5: Test fallback warning**

Select a device name that doesn't exist (temporarily edit config.json at `%APPDATA%\wispr-clone\config.json`, set `"input_device": "Fake Mic"`). Record. Verify the overlay briefly shows "Fake Mic unavailable, using default" during recording.
