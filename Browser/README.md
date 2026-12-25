# 网站识别 · Website detection

为防止在浏览器里漏记 AI 使用，本机所有已安装浏览器（Chrome、Edge、Firefox，Mac 另含 Safari）的扩展必须已启用、已连接原生助手且已授齐全部目录内 AI 网站权限，才能进入录制或开始/恢复录制。扩展只检测目录内特定 AI 网站；屏幕截图也会正常记录浏览器画面（密码管理器与系统凭据窗口仍被保护跳过）。安装应用本身不会自动更改浏览器设置。

**Windows 配置（推荐全部在 App 内完成）：**
1. 在权限页点击「浏览器扩展检测与配置…」，或在 Profile 页点击「浏览器扩展」，打开应用内配置弹窗。
2. 点「一键连接全部已安装浏览器」（或单个浏览器旁的「连接 Chrome / Edge」）：App 会直接运行 `essay-web-host.exe --connect` 注册原生通信并写入注册表、把扩展同步到 `%LOCALAPPDATA%\essay recording\Extension\`、打开对应浏览器的扩展页并在资源管理器中选中扩展目录。无需运行外部脚本；也可运行 `Connect.cmd chrome|edge|firefox|all`。
3. 在扩展管理页右上角开启「开发者模式」，点击「加载已解压的扩展程序 / Load unpacked」——**不要直接把文件夹拖进页面**（浏览器常忽略或拒绝拖入文件夹）。Chrome 选择 `Extension\chromium`，Edge 选择 `Extension\edge`（两个独立目录，同一扩展包和固定 key）。Firefox 在 `about:debugging` 加载 `Extension\firefox\manifest.json`。
4. 点击浏览器工具栏的 essay recording 图标 →「一键授权全部目录内 AI 网站」，然后回到 App 点「刷新状态」。

**macOS 配置：**
3. Mac 的 Safari 在「Safari 浏览器 → 设置 → 扩展」中启用 essay recording，无需运行 Connect。若开发签名不被系统接受，请改用手动补记。
4. 点扩展图标可查看原生连接心跳与授权进度。首页提供「一键授权全部目录内 AI 网站」，无需正在录制即可点击，一次请求目录内全部已列出 AI 网站的权限（需在浏览器弹出的提示中确认，如 Safari 提示网站访问请选择「始终允许」）。权限授予后保留至你主动撤销，逐站授权与撤回在「高级设置」折叠面板中；也可在录制开始前预先授好，录制时不再打扰。扩展只检测目录内特定的 AI 网站与路径，其他网站即使浏览器允许访问也不会被识别或记录为 AI 使用。识别只在 App 开启「已授权网站」且处于可见录制会话时进行。未授权、URL 不可读、非 HTTPS、普通非 AI 网站和未核验状态在录制条与报告中分别记录。Safari 用户首次使用需在「Safari 浏览器 → 设置 → 扩展」中手动勾选启用本扩展（macOS 系统强制要求一次）。工具排除、停止记录和网站授权互相独立。卸载前取消授权、移除扩展并在 Connect 中解除登记。

扩展不申请读取所有标签页或页面正文的权限。它在本机对前台普通标签的 HTTPS 主机与路径做匹配，仅发送工具名称、临时连接标识和状态。不发送网址、页面标题、标签页编号或聊天正文。使用多个浏览器配置文件时，请仅在一个配置文件启用。授权被撤销、连接丢失或识别范围有限时可能漏记。屏幕截图仍可能记录网页上的文字，请单独设置截图范围和遮挡。

# Website detection

Every installed supported browser (Chrome, Edge, Firefox; plus Safari on Mac) must have its extension enabled, connected to the native helper and granted all catalogued AI sites before recording can start or resume. The extension adds AI site matching on top of screen capture, which records browser windows normally. Installing the app never changes browser settings by itself.

**Windows setup (all inside the app):**
1. Click "Browser extension setup…" on the Recording permissions page, or "Browser extension" in Profile, to open the in-app setup dialog.
2. Click "Connect all installed browsers" (or Connect next to one browser). The app runs `essay-web-host.exe --connect` to register the native messaging host (HKCU + manifest), copies the extension to `%LOCALAPPDATA%\essay recording\Extension\`, opens the browser's extensions page and selects the unpacked folder in Explorer. You do not need to run external scripts (`Connect.cmd chrome|edge|firefox|all` is also provided).
3. Turn on Developer mode on that page and click "Load unpacked". **Do not drag folders into the page** (browsers often ignore or reject folder drops). Pick `Extension\chromium` for Chrome and `Extension\edge` for Edge (separate folders, same bundle and fixed key). For Firefox, load `Extension\firefox\manifest.json` in `about:debugging`.
4. Click the extension toolbar icon and choose "Allow all catalogued AI sites", then click Refresh in the app.

**macOS setup:**
1. Install the app in its permanent location. Click "Browser Extension…" in the app's Recording permissions page, or run `Connect.command chrome` (`edge` or `firefox`). This registers the native messaging host, copies the extension to the permanent folder `~/Library/Application Support/essay recording/Extension/` (unaffected by ejecting DMGs or moving the app) and opens the browser's extensions page plus that folder.
2. First time only, enable developer mode in Chrome/Edge Extensions and choose "Load unpacked", selecting `Extension/chromium` for Chrome or `Extension/edge` for Edge (do not drag the folder into the page). Chrome on macOS rejects silent install of non-Web-Store CRX files; this one manual load is a platform requirement. In Firefox, temporarily load `Extension/firefox/manifest.json` in `about:debugging` after each browser restart.
3. In Safari on Mac, enable essay recording in Safari → Settings → Extensions. Skip Connect. If Safari rejects the development signature, use a manual note.
4. Click the extension to check native-host heartbeat and grant progress. The main page offers one-click bulk grant for all catalogued AI sites at any time (no active recording needed; confirm in the browser prompt, choosing Always Allow if Safari asks about website access). Grants stay until you revoke them, and per-site grants and revocation live under Advanced settings, so permissions can be granted once ahead of time. The extension only detects specific catalogued AI sites and paths; other websites are never identified or recorded even if browser access is allowed. Matching runs only when Allowed websites is enabled in a visible recording session. Safari users must enable the extension once manually in Safari → Settings → Extensions (required by macOS). Ungranted catalog sites, unreadable URLs, non-HTTPS pages, ordinary non-AI sites and unverified states are reported distinctly. To uninstall, revoke site access, remove the extension and disconnect the helper with Connect.

The extension checks only the active regular tab against approved HTTPS hosts and paths. It sends tool names and temporary connection data locally. URLs, titles, tab IDs and conversations stay in the browser. Use one browser profile at a time. Missing permissions and connectivity may leave gaps. Screenshots have separate controls and can still capture page content.
