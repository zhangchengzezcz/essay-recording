@echo off
setlocal
chcp 65001 >nul
set "HOST=%~dp0..\essay-web-host.exe"
if not exist "%HOST%" set "HOST=%~dp0essay-web-host.exe"
if not exist "%HOST%" (
  echo Cannot find essay-web-host.exe. Keep Connect.cmd inside the app Browser folder.
  pause
  exit /b 1
)
set "EXT_ROOT=%LOCALAPPDATA%\essay recording\Extension"
set "target=%~1"
set "act=%~2"
if "%target%"=="" goto interactive
call :run "%target%" "%act%"
exit /b %ERRORLEVEL%

:interactive
echo essay recording - Browser Extension Setup / 浏览器扩展配置
echo   1  Chrome    2  Edge    3  Firefox    4  Chrome + Edge（默认）    Q 取消
choice /c 1234Q /n /m "Choose / 请选择: "
if errorlevel 5 exit /b 0
if errorlevel 4 goto pick_all
if errorlevel 3 goto pick_firefox
if errorlevel 2 goto pick_edge
goto pick_chrome
:pick_all
set "target=all"
goto run_interactive
:pick_firefox
set "target=firefox"
goto run_interactive
:pick_edge
set "target=edge"
goto run_interactive
:pick_chrome
set "target=chrome"

:run_interactive
call :run "%target%" "connect"
echo.
echo 下一步步骤（每个浏览器首次只需做一次）：
echo 1. 在已打开的扩展页开启右上角「开发者模式」。
echo 2. 点「加载已解压的扩展程序」——不要直接把文件夹拖进页面，拖动通常无效。
echo 3. Chrome 选择：%EXT_ROOT%\chromium
echo    Edge 选择：%EXT_ROOT%\edge
echo 4. 点浏览器工具栏上的 essay recording 图标，点「一键授权全部目录内 AI 网站」。
echo 5. 回到 essay recording 软件点「刷新」，全部浏览器显示已就绪后即可开始录制。
pause
exit /b 0

:run
set "target=%~1"
set "action=%~2"
if "%action%"=="" set "action=connect"
if /i "%action%"=="disconnect" (
  if /i "%target%"=="all" (
    "%HOST%" --disconnect chrome
    "%HOST%" --disconnect edge
  ) else (
    "%HOST%" --disconnect "%target%"
  )
  echo Disconnected / 已解除原生连接
  exit /b 0
)
if /i "%target%"=="all" (
  call :one chrome
  call :one edge
  exit /b 0
)
call :one "%target%"
exit /b 0

:one
set "b=%~1"
set "ext="
"%HOST%" --connect "%b%"
if errorlevel 1 (
  echo Failed to register native helper for %b% / 原生助手注册失败: %b%
  exit /b 1
)
if /i "%b%"=="chrome" (
  set "ext=%EXT_ROOT%\chromium"
  if exist "%ProgramFiles%\Google\Chrome\Application\chrome.exe" start "" "%ProgramFiles%\Google\Chrome\Application\chrome.exe" "chrome://extensions"
  if not exist "%ProgramFiles%\Google\Chrome\Application\chrome.exe" if exist "%LOCALAPPDATA%\Google\Chrome\Application\chrome.exe" start "" "%LOCALAPPDATA%\Google\Chrome\Application\chrome.exe" "chrome://extensions"
)
if /i "%b%"=="edge" (
  set "ext=%EXT_ROOT%\edge"
  if exist "%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe" start "" "%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe" "edge://extensions"
  if not exist "%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe" if exist "%ProgramFiles%\Microsoft\Edge\Application\msedge.exe" start "" "%ProgramFiles%\Microsoft\Edge\Application\msedge.exe" "edge://extensions"
)
if /i "%b%"=="firefox" (
  set "ext=%EXT_ROOT%\firefox"
  if exist "%ProgramFiles%\Mozilla Firefox\firefox.exe" start "" "%ProgramFiles%\Mozilla Firefox\firefox.exe" "about:debugging#/runtime/this-firefox"
)
echo Extension folder / 加载已解压时请选择此目录: %ext%
if defined ext start "" explorer.exe /select,"%ext%"
exit /b 0
