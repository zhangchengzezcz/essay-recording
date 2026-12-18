@echo off
setlocal
cd /d "%~dp0windows"
cargo test --release --locked || exit /b 1
cargo build --release --locked || exit /b 1
if not exist "..\dist" mkdir "..\dist"
copy /Y "target\release\essay_recording.exe" "..\dist\essay recording.exe"
