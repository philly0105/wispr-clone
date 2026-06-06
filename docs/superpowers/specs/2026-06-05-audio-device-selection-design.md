# Audio Input Device Selection — Design

**Date:** 2026-06-05  
**Status:** Approved

## Summary

Add a dropdown to the Settings window letting the user pick which microphone the app records from. If the saved device is unavailable at record time, fall back to the system default and show a brief warning in the recording overlay.

---

## Config

Add one optional field to `Config` in `config.rs`:

```rust
pub input_device: Option<String>, // None = system default
```

`Default` stays `None`. Existing saved configs without this field deserialize to `None` automatically (serde default).

---

## Backend

### `list_input_devices` command

New Tauri command in `lib.rs::commands`:

```rust
#[tauri::command]
pub fn list_input_devices() -> Vec<String>
```

Enumerates `cpal::default_host().input_devices()`, collects device names (`.name().unwrap_or_default()`), returns the list. Errors in enumeration are silently skipped (partial list is fine).

### `AudioRecorder::start(device_name: Option<String>)`

Signature change — takes the optional device name from config.

Resolution order in the recording thread:
1. If `device_name` is `Some(name)`, iterate `host.input_devices()` and find the first device whose name matches.
2. If found, use it. Set `used_fallback = false`.
3. If not found, fall back to `host.default_input_device()`. Set `used_fallback = true`.
4. If `device_name` is `None`, use `host.default_input_device()`. Set `used_fallback = false`.

`used_fallback` is an `Arc<AtomicBool>` stored on `AudioRecorder`, reset to `false` at the start of each `start()` call.

### `AudioRecorder::stop()` return type

Changes from `Result<Vec<f32>>` to `Result<(Vec<f32>, bool)>` where the bool is the value of `used_fallback` at the time the thread exits.

### `on_hotkey_release` (lib.rs)

After `stop()`:
- Destructure `(samples, fell_back)`.
- If `fell_back`, emit `device-fallback` with the configured device name as payload (so the UI can name the missing device).
- Existing empty-samples and error handling unchanged.

---

## Frontend

### Settings — new row

In `SettingsWindow.tsx`:
- Add `input_device: string | null` to the `Config` interface (`null` = system default; matches Rust's `Option<String>` over JSON).
- On mount, call `list_input_devices` and store the result in local state.
- New setting row between Hotkey and Whisper Model:
  - Label: **Microphone**
  - Control: `<select>` whose value is `input_device ?? ""`. First option: `"System Default"` (value `""`). Then one `<option>` per device name.
  - On change: convert `""` back to `null` before setting state (`value === "" ? null : value`).
- Saved as part of the existing `handleSave` flow — no new save command needed. `null` serializes to JSON `null`, which serde deserializes to `None`.

### RecordingOverlay — fallback warning

Listen for `device-fallback` event (payload: string = missing device name).

On receipt:
- Show warning text: `"[name] unavailable, using default"` alongside the existing phase label.
- Auto-clear after 3 seconds.
- Warning state is independent of phase — it can appear during "Transcribing…" if that's when the overlay is still visible.

---

## Error handling summary

| Scenario | Behavior |
|---|---|
| Saved device not found at record time | Fall back to system default + emit `device-fallback` |
| No input device at all | Error surfaced via existing `recording-error` path |
| `list_input_devices` fails / partial | Returns whatever names were enumerable; Settings shows what it has |

---

## Files touched

| File | Change |
|---|---|
| `src-tauri/src/config.rs` | Add `input_device: Option<String>` field |
| `src-tauri/src/audio.rs` | `start(device_name)`, `used_fallback` flag, `stop()` returns `(Vec<f32>, bool)` |
| `src-tauri/src/lib.rs` | New `list_input_devices` command; update `on_hotkey_release`; register command |
| `src/components/SettingsWindow.tsx` | Microphone dropdown row |
| `src/components/RecordingOverlay.tsx` | `device-fallback` warning display |
