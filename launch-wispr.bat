@echo off
rem Launches the release Wispr Clone binary. Quit from the tray "Quit" menu.
cd /d "%~dp0"

rem Prefer a local copy; fall back to the tauri build output (CARGO_TARGET_DIR).
set "EXE=%~dp0wispr-clone.exe"
if not exist "%EXE%" set "EXE=C:\wt\release\wispr-clone.exe"

rem --- Clean up orphaned instance from a previous run ---
taskkill /F /IM wispr-clone.exe >nul 2>&1

if not exist "%EXE%" (
  echo Release binary not found.
  echo Expected: %~dp0wispr-clone.exe or C:\wt\release\wispr-clone.exe
  echo Run "npm run tauri build" first.
  exit /b 1
)

start "" "%EXE%"