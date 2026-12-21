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

copy /Y "%CARGO_TARGET_DIR%\release\essay-web-host.exe" "dist\essay-web-host.exe" || exit /b 1
cargo --config "%flags%" run --manifest-path ..\Shared\Cargo.toml --release --locked --example browser_package -- "%CD%\dist\Browser" || exit /b 1
copy /Y "..\Browser\Connect.cmd" "dist\Browser\Connect.cmd" || exit /b 1

rem Read package version from Cargo.toml for the installer filename.
for /f "tokens=2 delims== " %%V in ('findstr /r /c:"^version *=" Cargo.toml') do set "APP_VER=%%~V"
if not defined APP_VER set "APP_VER=1.3.2"

rem Build Inno Setup installer when ISCC.exe is available.
set "ISCC="
where iscc.exe >nul 2>nul && set "ISCC=iscc.exe"
if not defined ISCC if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if defined ISCC (
    "%ISCC%" "/DAppVersion=%APP_VER%" "installer\essay-recording.iss" || exit /b 1
    echo Ready: dist\essay-recording-%APP_VER%-Windows-x64-Setup.exe
) else (
    echo Note: Inno Setup 6 ^(ISCC.exe^) not found. Skipping Setup.exe; portable exe is in dist\essay recording.exe
)
popd
