@echo off
setlocal
chcp 65001 >nul
pushd "%~dp0" || exit /b 1
echo essay recording
choice /c 123Q /m "1 Chrome    2 Edge    3 Firefox    Q Cancel"
if errorlevel 4 exit /b 0
if errorlevel 1 set "browser=chrome"
if errorlevel 2 set "browser=edge"
if errorlevel 3 set "browser=firefox"
choice /c 12Q /m "1 连接 Connect    2 断开 Disconnect    Q Cancel"
if errorlevel 3 exit /b 0
if errorlevel 2 (set "action=--disconnect") else (set "action=--connect")
"..\essay-web-host.exe" %action% %browser% || (pause & exit /b 1)
echo 完成 / Done
pause
popd
