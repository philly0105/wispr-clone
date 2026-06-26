pub mod audio;
pub mod config;
pub mod history;
pub mod models;
pub mod ollama;
pub mod parakeet;
pub mod paste;
pub mod transcribe;
pub mod tray_menu;
pub mod vad;

use audio::AudioRecorder;
use config::Config;
use models::ModelSize;
use parking_lot::Mutex;
use paste::{capture_foreground, restore_and_paste, restore_and_press_enter, WindowHandle};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use whisper_rs::WhisperContext;

pub struct AppState {
    pub config: Mutex<Config>,
    pub recorder: Mutex<AudioRecorder>,
    pub captured_window: Mutex<Option<WindowHandle>>,
    pub recording: Mutex<bool>,
    /// True while a release→transcribe→paste pipeline is running.
    pub processing: Mutex<bool>,
    pub record_start: Mutex<Option<std::time::Instant>>,
    /// Cached Whisper context keyed by model name, so the model file is loaded
    /// from disk once and reused across dictations instead of per utterance.
    pub whisper: Mutex<Option<(String, WhisperContext)>>,
    /// Persistent Python worker for Parakeet — loads the ONNX model once and
    /// stays alive between dictations instead of spawning a new process each time.
    pub(crate) parakeet: Mutex<Option<parakeet::ParakeetWorker>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            config: Mutex::new(config::load().unwrap_or_default()),
            recorder: Mutex::new(AudioRecorder::new()),
            captured_window: Mutex::new(None),
            recording: Mutex::new(false),
            processing: Mutex::new(false),
            record_start: Mutex::new(None),
            whisper: Mutex::new(None),
            parakeet: Mutex::new(None),
        }
    }
}

// Tauri commands — placed in a submodule to work around a rustc 1.96 / tauri-macros 2.6.x
// macro-namespace conflict (E0255) that occurs when #[tauri::command] is used at the
// lib crate root.
fn sync_autostart(app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else if manager.is_enabled().unwrap_or(false) {
        // disable() errors with "file not found" when no Run entry exists yet
        manager.disable().map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

pub mod commands {
    use super::AppState;
    use super::sync_autostart;
    use crate::config::Config;
    use crate::history::HistoryEntry;
    use crate::models::{ModelInfo, ModelSize};
    use crate::paste;
    use std::sync::Arc;
    use tauri::{AppHandle, Emitter, Manager, State};

    #[tauri::command]
    pub fn get_config(state: State<Arc<AppState>>) -> Config {
        state.config.lock().clone()
    }

    #[tauri::command]
    pub fn save_config(
        app: tauri::AppHandle,
        state: State<Arc<AppState>>,
        config: Config,
    ) -> Result<(), String> {
        use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, Modifiers, Code};

        let old_shortcut_str = {
            let current = state.config.lock();
            current.shortcut.clone()
        };

        let old_shortcut = old_shortcut_str.parse::<Shortcut>().unwrap_or_else(|_| {
            Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::Space,
            )
        });

        let new_shortcut = config
            .shortcut
            .parse::<Shortcut>()
            .map_err(|e| format!("Invalid shortcut format: {e}"))?;

        let old_launch_at_login = {
            let current = state.config.lock();
            current.launch_at_login
        };
        let old_model = {
            let current = state.config.lock();
            current.model.clone()
        };
        let launch_at_login = config.launch_at_login;
        let new_model = config.model.clone();

        crate::config::save(&config).map_err(|e| e.to_string())?;
        *state.config.lock() = config;

        if old_shortcut_str != state.config.lock().shortcut {
            let _ = app.global_shortcut().unregister(old_shortcut);
            if let Err(e) = app.global_shortcut().register(new_shortcut) {
                return Err(format!("Failed to register new shortcut: {e}"));
            }
        }

        if old_launch_at_login != launch_at_login {
            sync_autostart(&app, launch_at_login)?;
        }

        if old_model != new_model {
            if old_model == ModelSize::ParakeetTdtV3.id() {
                crate::parakeet::shutdown(state.inner());
            }
            if new_model == ModelSize::ParakeetTdtV3.id()
                && crate::models::model_exists(&ModelSize::ParakeetTdtV3)
            {
                let app_clone = app.clone();
                std::thread::spawn(move || {
                    let state = app_clone.state::<Arc<AppState>>();
                    if let Err(e) = crate::parakeet::ensure_worker(&app_clone, &state) {
                        eprintln!("Parakeet prewarm failed: {e}");
                    }
                });
            }
        }

        Ok(())
    }

    #[tauri::command]
    pub fn check_model_exists(model: String) -> bool {
        ModelSize::from_str(&model)
            .map(|m| crate::models::model_exists(&m))
            .unwrap_or(false)
    }

    #[tauri::command]
    pub async fn download_model(model: String) -> Result<(), String> {
        let size =
            ModelSize::from_str(&model).ok_or_else(|| "Invalid model name".to_string())?;
        tauri::async_runtime::spawn_blocking(move || {
            crate::models::download_model(&size).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    #[tauri::command]
    pub fn list_input_devices() -> Vec<String> {
        use cpal::traits::{DeviceTrait, HostTrait};
        cpal::default_host()
            .input_devices()
            .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default()
    }

    #[tauri::command]
    pub fn list_models(state: State<Arc<AppState>>) -> Vec<ModelInfo> {
        let active = state.config.lock().model.clone();
        crate::models::list_models(&active)
    }

    #[tauri::command]
    pub fn get_models_disk_usage() -> u64 {
        crate::models::total_disk_usage()
    }

    #[tauri::command]
    pub fn delete_model(
        app: AppHandle,
        state: State<Arc<AppState>>,
        model: String,
    ) -> Result<(), String> {
        let active = state.config.lock().model.clone();
        crate::models::delete_model(&model, &active).map_err(|e| e.to_string())?;
        if state
            .whisper
            .lock()
            .as_ref()
            .map(|(name, _)| name == &model)
            .unwrap_or(false)
        {
            *state.whisper.lock() = None;
        }
        let _ = app.emit("models-updated", ());
        Ok(())
    }

    #[tauri::command]
    pub fn get_history() -> Vec<HistoryEntry> {
        crate::history::list()
    }

    #[tauri::command]
    pub fn delete_history_entry(app: AppHandle, id: String) -> Result<(), String> {
        crate::history::delete(&id).map_err(|e| e.to_string())?;
        let _ = crate::tray_menu::rebuild(&app);
        let _ = app.emit("history-updated", ());
        Ok(())
    }

    #[tauri::command]
    pub fn clear_history(app: AppHandle) -> Result<(), String> {
        crate::history::clear().map_err(|e| e.to_string())?;
        let _ = crate::tray_menu::rebuild(&app);
        let _ = app.emit("history-updated", ());
        Ok(())
    }

    #[tauri::command]
    pub fn repaste_text(text: String) -> Result<(), String> {
        paste::paste_to_foreground(&text).map_err(|e| e.to_string())
    }

    #[tauri::command]
    pub fn copy_to_clipboard(text: String) -> Result<(), String> {
        paste::copy_text(&text).map_err(|e| e.to_string())
    }
}

// Pipeline

/// Clears [`AppState::processing`] when the transcribe→paste pipeline finishes.
struct ProcessingGuard(Arc<AppState>);

impl Drop for ProcessingGuard {
    fn drop(&mut self) {
        *self.0.processing.lock() = false;
    }
}

/// True when the transcript is just the spoken command word "enter". Whisper
/// adds varying punctuation/casing/spacing (e.g. "Enter.", " enter ", "Enter!"),
/// so compare on letters only.
fn is_enter_command(transcript: &str) -> bool {
    let letters: String = transcript
        .chars()
        .filter(|c| c.is_alphabetic())
        .flat_map(|c| c.to_lowercase())
        .collect();
    letters == "enter"
}

pub fn on_hotkey_press(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    if *state.processing.lock() {
        return;
    }
    let mut recording = state.recording.lock();
    if *recording {
        return;
    }

    *state.captured_window.lock() = Some(capture_foreground());
    *state.record_start.lock() = Some(std::time::Instant::now());

    let device_name = state.config.lock().input_device.clone();
    if let Err(e) = state.recorder.lock().start(device_name) {
        eprintln!("Failed to start recording: {e}");
        return;
    }

    *recording = true;

    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.show();
    }
    let _ = app.emit("recording-start", ());

    // Spawn a polling task to monitor the physical key states on Windows.
    // This acts as a safety valve in case the OS misses the global shortcut release event.
    #[cfg(target_os = "windows")]
    {
        let toggle_shortcut = state.config.lock().toggle_shortcut;
        if !toggle_shortcut {
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                // Wait a short moment to let the user fully press the keys
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                
                extern "system" {
                    fn GetAsyncKeyState(vkey: i32) -> i16;
                }

                loop {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    
                    let state = app_clone.state::<Arc<AppState>>();
                    if !*state.recording.lock() {
                        // Recording was stopped normally by on_hotkey_release
                        break;
                    }

                    // Check if Ctrl (0x11), Shift (0x10), or Space (0x20) is released.
                    // If the user is no longer holding the shortcut, trigger the release handler.
                    unsafe {
                        let ctrl_pressed = GetAsyncKeyState(0x11) < 0;
                        let shift_pressed = GetAsyncKeyState(0x10) < 0;
                        let space_pressed = GetAsyncKeyState(0x20) < 0;
                        
                        if !ctrl_pressed || !shift_pressed || !space_pressed {
                            // Keys were physically released! Trigger the release handler.
                            on_hotkey_release(&app_clone);
                            break;
                        }
                    }
                }
            });
        }
    }
}

fn write_wav(path: &std::path::Path, samples: &[f32]) -> Result<(), std::io::Error> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    let sample_rate = 16000_u32;
    let channels = 1_u16;
    let bits_per_sample = 16_u16;
    let byte_rate = sample_rate * channels as u32 * (bits_per_sample as u32 / 8);
    let block_align = channels * (bits_per_sample / 8);
    let data_size = samples.len() * 2; // 16-bit samples = 2 bytes each
    let file_size = 36 + data_size;

    // RIFF header
    file.write_all(b"RIFF")?;
    file.write_all(&(file_size as u32).to_le_bytes())?;
    file.write_all(b"WAVE")?;

    // fmt chunk
    file.write_all(b"fmt ")?;
    file.write_all(&16_u32.to_le_bytes())?; // Subchunk1Size
    file.write_all(&1_u16.to_le_bytes())?; // AudioFormat (PCM = 1)
    file.write_all(&channels.to_le_bytes())?;
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&byte_rate.to_le_bytes())?;
    file.write_all(&block_align.to_le_bytes())?;
    file.write_all(&bits_per_sample.to_le_bytes())?;

    // data chunk
    file.write_all(b"data")?;
    file.write_all(&(data_size as u32).to_le_bytes())?;

    // Write PCM data
    for &sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let sample_i16 = (clamped * 32767.0) as i16;
        file.write_all(&sample_i16.to_le_bytes())?;
    }

    Ok(())
}

pub fn on_hotkey_release(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let mut recording = state.recording.lock();
    if !*recording {
        return;
    }
    *recording = false;

    let elapsed_ms = state
        .record_start
        .lock()
        .as_ref()
        .map(|t| t.elapsed().as_millis())
        .unwrap_or(0);

    if elapsed_ms < 300 {
        let _ = state.recorder.lock().stop();
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
        return; // accidental press
    }

    let (raw_samples, fell_back) = match state.recorder.lock().stop() {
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

    if raw_samples.is_empty() {
        let msg = "No audio captured. Check Windows Settings > Privacy & Security > Microphone.";
        eprintln!("{msg}");
        let _ = app.emit("recording-error", msg);
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
        return;
    }

    let samples = vad::trim_leading_trailing_silence(&raw_samples);
    if samples.is_empty() {
        // Dead air only — skip Whisper entirely.
        state.captured_window.lock().take();
        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
        let _ = app.emit("transcription-done", ());
        return;
    }

    if fell_back {
        let device_name = state.config.lock().input_device.clone().unwrap_or_default();
        let _ = app.emit("device-fallback", device_name);
    }
    let config = state.config.lock().clone();
    let app = app.clone();
    let duration_ms = elapsed_ms as u64;

    let _ = app.emit("transcribing-start", ());

    *state.processing.lock() = true;

    tauri::async_runtime::spawn(async move {
        let state = app.state::<Arc<AppState>>();
        let _processing_guard = ProcessingGuard(Arc::clone(&state));
        let size = ModelSize::from_str(&config.model).unwrap_or(ModelSize::Base);
        let model_path = models::model_path(&size);

        if !models::model_exists(&size) {
            let _ = app.emit("model-missing", ());
            state.captured_window.lock().take();
            if let Some(w) = app.get_webview_window("overlay") {
                let _ = w.hide();
            }
            if let Some(w) = app.get_webview_window("settings") {
                let _ = w.show();
                let _ = w.set_focus();
            }
            return;
        }

        let transcript = if matches!(size, ModelSize::ParakeetTdtV3) {
            let temp_wav_path = std::env::temp_dir().join("wispr_dictation.wav");
            if let Err(e) = write_wav(&temp_wav_path, &samples) {
                eprintln!("Failed to write temp WAV file: {e}");
                let _ = app.emit("transcription-error", format!("WAV write error: {e}"));
                if let Some(w) = app.get_webview_window("overlay") {
                    let _ = w.hide();
                }
                return;
            }

            let transcript_result = parakeet::transcribe(&app, &state, &temp_wav_path);
            let _ = std::fs::remove_file(&temp_wav_path);

            match transcript_result {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("Parakeet transcription error: {e}");
                    let _ = app.emit("transcription-error", e.to_string());
                    if let Some(w) = app.get_webview_window("overlay") {
                        let _ = w.hide();
                    }
                    return;
                }
            }
        } else {
            let mut cache = state.whisper.lock();
            // (Re)load the model only when missing or the user switched models.
            let needs_load = cache.as_ref().map(|(name, _)| name != &config.model).unwrap_or(true);
            if needs_load {
                match transcribe::load_context(&model_path) {
                    Ok(ctx) => *cache = Some((config.model.clone(), ctx)),
                    Err(e) => {
                        eprintln!("Model load error: {e}");
                        let _ = app.emit("transcription-error", e.to_string());
                        if let Some(w) = app.get_webview_window("overlay") {
                            let _ = w.hide();
                        }
                        return;
                    }
                }
            }
            let ctx = &cache.as_ref().unwrap().1;
            match transcribe::transcribe_with(ctx, &samples, &config.language) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("Transcription error: {e}");
                    let _ = app.emit("transcription-error", e.to_string());
                    if let Some(w) = app.get_webview_window("overlay") {
                        let _ = w.hide();
                    }
                    return;
                }
            }
        };

        // Whisper emits nothing (after stripping its blank-audio markers) when no
        // speech was captured — don't paste an empty string or run cleanup on it.
        if transcript.is_empty() {
            state.captured_window.lock().take();
            if let Some(w) = app.get_webview_window("overlay") {
                let _ = w.hide();
            }
            let _ = app.emit("transcription-done", ());
            return;
        }

        // Voice command: saying just "enter" presses the Enter key instead of
        // typing the word.
        if is_enter_command(&transcript) {
            let handle = state.captured_window.lock().take();
            if let Some(h) = handle {
                if let Err(e) = restore_and_press_enter(&h) {
                    eprintln!("Enter key error: {e}");
                }
            }
            if let Some(w) = app.get_webview_window("overlay") {
                let _ = w.hide();
            }
            let _ = app.emit("transcription-done", ());
            return;
        }

        let final_text = if config.ai_cleanup {
            match ollama::cleanup(&transcript, &config.ollama_url, &config.ollama_model) {
                Ok(cleaned) => cleaned,
                Err(e) => {
                    eprintln!("Ollama error (falling back to raw): {e}");
                    let _ = app.emit("ollama-fallback", ());
                    transcript
                }
            }
        } else {
            transcript
        };

        let final_text = config::apply_replacements(&final_text, &config.replacements);

        let handle = state.captured_window.lock().take();
        if let Some(h) = handle {
            if let Err(e) = restore_and_paste(&h, &final_text) {
                eprintln!("Paste error: {e}");
            }
        }

        if let Ok(entry) = history::push(final_text.clone(), duration_ms) {
            let _ = tray_menu::rebuild(&app);
            let _ = app.emit("history-updated", entry);
        }

        if let Some(w) = app.get_webview_window("overlay") {
            let _ = w.hide();
        }
        let _ = app.emit("transcription-done", ());
    });
}

