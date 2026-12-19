@echo off
setlocal
pushd "%~dp0" || exit /b 1
rem Keep the native CRT flags from .cargo and scrub local paths from Rust diagnostics.
if not defined CARGO_HOME set "CARGO_HOME=%USERPROFILE%\.cargo"
for %%D in ("..") do set "sourceRoot=%%~fD"
set "flags=target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=%sourceRoot%=source','--remap-path-prefix=%CARGO_HOME%=cargo']"
cargo --config "%flags%" test --release --locked || exit /b 1
cargo --config "%flags%" build --release --locked || exit /b 1
if not exist "dist" mkdir "dist"
if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=target"
copy /Y "%CARGO_TARGET_DIR%\release\essay_recording.exe" "dist\essay recording.exe" || exit /b 1
popd
