# Wispr Clone

Offline voice dictation for Windows. Hold **Ctrl+Shift+Space**, talk, let go, and
the text is typed wherever your cursor is. Speech recognition runs on your own PC
with [whisper.cpp](https://github.com/ggerganov/whisper.cpp), so nothing you say
leaves your computer.

## Download (Windows)

1. Go to the [latest release](../../releases/latest) and download
   **`wispr-clone_<version>_x64-setup.exe`**.
2. Run it. No admin rights or developer tools are needed.
3. Windows SmartScreen will say *"Windows protected your PC"* because the installer
   isn't code-signed. Click **More info → Run anyway**.
4. Open Wispr Clone from the tray icon, pick a model and press **Download**
   (Base is about 150 MB). After that it works offline.

**Requirements:** Windows 10 or 11 (64-bit), a microphone, a CPU with AVX2 (any
Intel or AMD CPU from about 2013 on), and up-to-date graphics drivers (the app uses
Vulkan for GPU speed-up).

Optional extras:
- **NVIDIA Parakeet v3** model needs [Python 3](https://www.python.org/downloads/)
  on your PATH; the app installs its Python packages on first use.
- **AI cleanup** needs [Ollama](https://ollama.com) running locally.

## Releasing a new version (maintainer)

The `Windows installer` GitHub Actions workflow builds the installer on every pull
request (download it from the run's *Artifacts*). To publish:

1. Bump `version` in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and
   `package.json`, and merge to `master`.
2. Tag it: `git tag v0.2.0 && git push origin v0.2.0` (the tag must match the version).
3. The workflow attaches the `.exe` and `.msi` to a **draft** release. Check it, then
   press **Publish release**.

## Building from source

Tauri 2 + React + TypeScript (Vite) frontend, Rust backend.

- Recommended IDE: [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
- `npm ci`, then `npm run tauri dev` or `npm run tauri build`.

## ⚠️ Machine-specific files

A few committed files hardcode the original author's local paths and **must be
edited (or deleted) before building on another machine**:

- **`src-tauri/.cargo/config.toml`** — sets `target-dir = "C:/wt"` to keep build
  paths short. This works around a Windows `MAX_PATH` failure in the
  `ggml-vulkan` shader sub-build (MSBuild FileTracker `FTK1011`). Change the path
  or remove the file on non-Windows / when not using the Vulkan backend.
- **`launch-wispr.bat`** — launcher for a locally built release binary. Looks for
  `wispr-clone.exe` next to the script, then `C:\wt\release\wispr-clone.exe`.

## GPU acceleration (Vulkan)

`whisper-rs` is built with the `vulkan` feature so transcription runs on the GPU.
Building requires the **Vulkan SDK** (for `glslc`); set `VULKAN_SDK` and add its
`Bin` to `PATH`. To build CPU-only instead, drop `features = ["vulkan"]` from the
`whisper-rs` dependency in `src-tauri/Cargo.toml`.
