# Tauri + React + Typescript

This template should help get you started developing with Tauri, React and Typescript in Vite.

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

## ⚠️ Machine-specific files

A few committed files hardcode the original author's local paths and **must be
edited (or deleted) before building on another machine**:

- **`src-tauri/.cargo/config.toml`** — sets `target-dir = "C:/wt"` to keep build
  paths short. This works around a Windows `MAX_PATH` failure in the
  `ggml-vulkan` shader sub-build (MSBuild FileTracker `FTK1011`). Change the path
  or remove the file on non-Windows / when not using the Vulkan backend.
- **`launch-wispr.bat`** — dev-mode launcher used by a desktop shortcut. Hardcodes
  `C:\Users\aideo\wispr-clone`, `C:\VulkanSDK\1.4.350.0`, and CMake/LLVM paths.
  Update these to match your install locations.

## GPU acceleration (Vulkan)

`whisper-rs` is built with the `vulkan` feature so transcription runs on the GPU.
Building requires the **Vulkan SDK** (for `glslc`); set `VULKAN_SDK` and add its
`Bin` to `PATH`. To build CPU-only instead, drop `features = ["vulkan"]` from the
`whisper-rs` dependency in `src-tauri/Cargo.toml`.
