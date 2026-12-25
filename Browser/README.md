# 网站识别 · Website detection

网页识别是可选功能。安装应用不会更改浏览器设置。在项目的「活动统计 → AI 使用」打开「已授权网站」并开始记录。仅记录文件、暂停、锁屏和空闲时不会统计。

1. 请先把应用安装到固定位置。最简单的方法是在应用的「录制权限」页点击「Browser Extension…」（Chrome/Edge/Firefox），或运行此处的 `Connect.command chrome`（Edge 用 `edge`，Firefox 用 `firefox`）。它会自动注册本机通信程序，并把扩展复制到固定目录 `~/Library/Application Support/essay recording/Extension/`（不会随 DMG 弹出或 App 移动失效），并自动打开浏览器扩展页与 Finder 对应目录。再次运行断开参数可以解除登记。
2. 首次仍需在 Chrome/Edge 扩展管理页开启「开发者模式」，点「加载已解压的扩展程序」，选择上面给出的 `Extension/chromium` 固定目录（macOS 版 Chrome 不接受未经应用商店签名的本地 CRX 静默安装，首次手动加载一次是系统要求）。之后 App 升级时扩展会自动按目录版本号重载更新，无需重新加载。Firefox 在 `about:debugging` 临时加载 `Extension/firefox/manifest.json`（重启后需重新加载）。
3. Mac 的 Safari 在「Safari 浏览器 → 设置 → 扩展」中启用 essay recording，无需运行 Connect。若开发签名不被系统接受，请改用手动补记。
4. 点扩展图标可查看原生连接心跳与授权进度。首页提供「一键授权全部目录内 AI 网站」，无需正在录制即可点击，一次请求目录内全部已列出 AI 网站的权限（需在浏览器弹出的提示中确认，如 Safari 提示网站访问请选择「始终允许」）。权限授予后保留至你主动撤销，逐站授权与撤回在「高级设置」折叠面板中；也可在录制开始前预先授好，录制时不再打扰。扩展只检测目录内特定的 AI 网站与路径，其他网站即使浏览器允许访问也不会被识别或记录为 AI 使用。识别只在 App 开启「已授权网站」且处于可见录制会话时进行。未授权、URL 不可读、非 HTTPS、普通非 AI 网站和未核验状态在录制条与报告中分别记录。Safari 用户首次使用需在「Safari 浏览器 → 设置 → 扩展」中手动勾选启用本扩展（macOS 系统强制要求一次）。工具排除、停止记录和网站授权互相独立。卸载前取消授权、移除扩展并在 Connect 中解除登记。

扩展不申请读取所有标签页或页面正文的权限。它在本机对前台普通标签的 HTTPS 主机与路径做匹配，仅发送工具名称、临时连接标识和状态。不发送网址、页面标题、标签页编号或聊天正文。使用多个浏览器配置文件时，请仅在一个配置文件启用。授权被撤销、连接丢失或识别范围有限时可能漏记。屏幕截图仍可能记录网页上的文字，请单独设置截图范围和遮挡。

# Website detection

This optional feature is off by default. In Activity → AI Use, enable Allowed Websites for your project and start recording. Files Only, pause, lock and idle time suspend detection.

1. Install the app in its permanent location. Click "Browser Extension…" in the app's Recording permissions page, or run `Connect.command chrome` (`edge` or `firefox`). This registers the native messaging host, copies the extension to the permanent folder `~/Library/Application Support/essay recording/Extension/` (unaffected by ejecting DMGs or moving the app) and opens the browser's extensions page plus that folder.
2. First time only, enable developer mode in Chrome/Edge Extensions and choose "Load unpacked", selecting the `Extension/chromium` folder above. (Chrome on macOS rejects silent install of non-Web-Store CRX files; this one manual load is a platform requirement. Afterward the extension auto-reloads when its catalog revision changes.) In Firefox, temporarily load `Extension/firefox/manifest.json` in `about:debugging` after each browser restart.
3. In Safari on Mac, enable essay recording in Safari → Settings → Extensions. Skip Connect. If Safari rejects the development signature, use a manual note.
4. Click the extension to check native-host heartbeat and grant progress. The main page offers one-click bulk grant for all catalogued AI sites at any time (no active recording needed; confirm in the browser prompt, choosing Always Allow if Safari asks about website access). Grants stay until you revoke them, and per-site grants and revocation live under Advanced settings, so permissions can be granted once ahead of time. The extension only detects specific catalogued AI sites and paths; other websites are never identified or recorded even if browser access is allowed. Matching runs only when Allowed websites is enabled in a visible recording session. Safari users must enable the extension once manually in Safari → Settings → Extensions (required by macOS). Ungranted catalog sites, unreadable URLs, non-HTTPS pages, ordinary non-AI sites and unverified states are reported distinctly. To uninstall, revoke site access, remove the extension and disconnect the helper with Connect.

The extension checks only the active regular tab against approved HTTPS hosts and paths. It sends tool names and temporary connection data locally. URLs, titles, tab IDs and conversations stay in the browser. Use one browser profile at a time. Missing permissions and connectivity may leave gaps. Screenshots have separate controls and can still capture page content.
