@echo off
rem Launches Wispr Clone in dev mode (vite + Tauri). Console stays open as the
rem dev server; closing it stops the app.
cd /d "C:\Users\aideo\Projects\wispr-clone"

rem --- Clean up any orphaned instance from a previous run ---
rem An old vite server squatting on port 1420 would make this launch fail with
rem "Port 1420 is already in use", so free it first.
for /f "tokens=5" %%p in ('netstat -ano ^| findstr "LISTENING" ^| findstr ":1420"') do taskkill /F /PID %%p >nul 2>&1
taskkill /F /IM wispr-clone.exe >nul 2>&1

set "VULKAN_SDK=C:\VulkanSDK\1.4.350.0"
set "LIBCLANG_PATH=C:\Program Files\LLVM\bin"
set "PATH=%PATH%;%VULKAN_SDK%\Bin;C:\Program Files\CMake\bin;C:\Program Files\LLVM\bin"
title Wispr Clone (dev server - close to quit)
call npx tauri dev
