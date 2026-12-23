# 网站识别 · Website detection

网页识别是可选功能。安装应用不会更改浏览器设置。在项目的「活动统计 → AI 使用」打开「已授权网站」并开始记录。仅记录文件、暂停、锁屏和空闲时不会统计。

1. 请先把应用安装到固定位置。Chrome、Edge 和 Firefox 用户运行此处的 Connect，选择对应浏览器。此操作只为当前用户登记本机通信程序。再次运行可以解除登记。
2. Chrome 或 Edge 在扩展管理页打开开发者模式，选择「加载已解压的扩展程序」，选择这里的 `chromium` 目录。Firefox 在 `about:debugging` 临时加载 `firefox/manifest.json`，重启后需重新加载。开发版没有商店签名。
3. Mac 的 Safari 在「Safari 浏览器 → 设置 → 扩展」中启用 essay recording，无需运行 Connect。若开发签名不被系统接受，请改用手动补记。
4. 点扩展图标，可一次请求目录内已列出的 AI 网站权限，或逐一选择。浏览器可能弹出确认；不会自动授权未列出的网站。网页访问授权由浏览器管理。工具排除、停止记录和网站授权互相独立。卸载前取消授权、移除扩展并在 Connect 中解除登记。

扩展不申请读取所有标签页或页面正文的权限。它在本机对前台普通标签的 HTTPS 主机与路径做匹配，仅发送工具名称、临时连接标识和状态。不发送网址、页面标题、标签页编号或聊天正文。使用多个浏览器配置文件时，请仅在一个配置文件启用。授权被撤销、连接丢失或识别范围有限时可能漏记。屏幕截图仍可能记录网页上的文字，请单独设置截图范围和遮挡。

# Website detection

This optional feature is off by default. In Activity → AI Use, enable Allowed Websites for your project and start recording. Files Only, pause, lock and idle time suspend detection.

1. Install the app in its permanent location. For Chrome, Edge or Firefox run Connect here. Select a browser to register the local helper for your account. Run Connect again to remove the registration.
2. In Chrome or Edge, enable developer mode in Extensions and load the unpacked `chromium` folder. In Firefox, temporarily load `firefox/manifest.json` in `about:debugging`. Repeat after restarting Firefox. This development build has no store signature.
3. In Safari on Mac, enable essay recording in Safari → Settings → Extensions. Skip Connect. If Safari rejects the development signature, use a manual note.
4. Click the extension to request the catalogued AI-site permissions together, or grant individual sites. The browser controls confirmation; unrelated sites are not requested. To uninstall, revoke site access, remove the extension and disconnect the helper with Connect.

The extension checks only the active regular tab against approved HTTPS hosts and paths. It sends tool names and temporary connection data locally. URLs, titles, tab IDs and conversations stay in the browser. Use one browser profile at a time. Missing permissions and connectivity may leave gaps. Screenshots have separate controls and can still capture page content.
