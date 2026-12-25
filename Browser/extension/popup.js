"use strict";
const api = globalThis.browser ?? chrome;
const zh = api.i18n.getUILanguage().startsWith("zh");
document.documentElement.lang = zh ? "zh-Hans" : "en";
const search = document.querySelector("#filter"), notice = document.querySelector("#notice");
const grantAll = document.querySelector("#grant-all"), coverage = document.querySelector("#coverage");
const connection = document.querySelector("#connection"), list = document.querySelector("main");
const isSafari = rules.browser === "safari";
grantAll.textContent = zh ? "一键授权全部目录内 AI 网站" : "Allow all catalogued AI sites";
document.querySelector("#advanced-title").textContent = zh ? "高级设置 · 逐站管理权限" : "Advanced settings · per-site access";
const scopeNotice = zh
  ? "扩展只会检测目录内特定的 AI 网站和路径，其他网站不会被识别或记录。只向本地录制程序发送匹配到的工具名称和状态，网址、页面标题与对话正文始终留在浏览器内。即使已授予网站权限，也只有当 App 内开启「已授权网站」且处于可见录制会话时才进行识别。"
  : "The extension only detects specific catalogued AI sites and paths; other websites are never identified or recorded. Only the matched tool name and state are sent to the local recorder; URLs, page titles and conversations stay in this browser. Even with site permissions granted, matching runs only when Allowed websites is enabled in a visible recording session.";
const safariNotice = zh
  ? "Safari 首次使用需在 Safari → 设置 → 扩展 中手动勾选启用本扩展（macOS 系统要求，只需一次）；如 Safari 询问网站访问权限，请选择「始终允许」。"
  : "First-time Safari setup: enable this extension once in Safari → Settings → Extensions (required by macOS). If Safari asks about website access, choose Always Allow.";
document.querySelector("#intro").textContent = zh
  ? "随时可点击下方按钮一次授权全部目录内 AI 网站（无需正在录制），权限保留至你主动撤销，也可在高级设置中逐站管理。"
  : "Click below anytime to grant all catalogued AI sites at once (no active recording needed). Grants stay until you revoke them and can be managed per site under Advanced settings.";
document.querySelector("#intro").textContent += "\n\n" + scopeNotice + (isSafari ? "\n\n" + safariNotice : "");
search.placeholder = zh ? "搜索工具或网站" : "Find a tool or website";
const isEdge = /\bEdg\//.test(navigator.userAgent);
document.querySelector("#setup-title").textContent = zh ? "首次加载步骤与常见误区" : "First-time loading steps";
const stepsEl = document.querySelector("#steps");
if (isSafari) {
  stepsEl.textContent = zh
    ? "1. 在 Safari → 设置 → 扩展 中勾选启用本扩展。\n2. 网站权限提示选择「始终允许」。\n3. 回到 App 权限页点「刷新」。"
    : "1. Enable the extension in Safari → Settings → Extensions.\n2. Choose Always Allow for website access.\n3. Click Refresh in the app permissions page.";
} else {
  const folderHint = isEdge ? "edge" : "chromium";
  stepsEl.textContent = zh
    ? `1. 在扩展管理页右上角开启「开发者模式」。\n2. 点「加载已解压的扩展程序 / Load unpacked」，选择 App 内「浏览器扩展检测与配置」给出的 ${folderHint} 文件夹（含 manifest.json）。\n注意：不要直接把文件夹拖进扩展页，Chrome/Edge 对拖入文件夹经常会忽略或报错。\n3. 加载后点上方「一键授权全部目录内 AI 网站」，再回 App 点「刷新」。`
    : `1. Turn on Developer mode at the top right of the extensions page.\n2. Click Load unpacked and select the ${folderHint} folder shown in the app's Browser extension setup (it contains manifest.json).\nNote: do not drag folders into the page — Chrome/Edge often ignore or reject folder drops.\n3. After loading, click Allow all catalogued AI sites above, then click Refresh in the app.`;
}
document.querySelector("#setup").open = true;

const sites = new Map();
for (const [route, name] of rules.routes) {
  const host = route.split("/")[0];
  if (!sites.has(host)) sites.set(host, new Set());
  sites.get(host).add(name);
}
// Fixed catalog HTTPS origins from match.js, identical to optional_host_permissions.
const bulkOrigins = catalogOrigins(rules);

let status = { reachable:false, sessionActive:false, at:0 };
let grantedCount = 0;
const sessionFresh = () => status.sessionActive && Date.now() - status.at < 3500;

function renderStatus() {
  const active = sessionFresh();
  connection.classList.toggle("active", active);
  connection.textContent = active
    ? (zh ? "已连接 · 可见录制会话进行中" : "Connected · visible recording session active")
    : status.reachable
      ? (zh ? "原生助手已连接 · 当前未在可见录制会话中" : "Local helper reachable · no visible recording session")
      : (zh ? "未连接到录制应用（未录制、助手未安装或连接中断）" : "Not connected to recorder (not recording, helper unavailable or disconnected)");
  coverage.textContent = zh
    ? `已授权 ${grantedCount} / ${bulkOrigins.length} 个目录网站。`
    : `${grantedCount} / ${bulkOrigins.length} catalogued hosts allowed.`;
  grantAll.disabled = grantedCount === bulkOrigins.length;
}

function fetchStatus() {
  return new Promise(resolve => {
    if (!api.runtime.sendMessage) { resolve(undefined); return; }
    let done = false;
    const timer = setTimeout(() => finish(undefined), 800);
    function finish(value) {
      if (done) return;
      done = true; clearTimeout(timer); resolve(value);
    }
    try {
      const result = api.runtime.sendMessage({type:"status"}, response => {
        void api.runtime.lastError;
        finish(response);
      });
      if (result && typeof result.then === "function") result.then(finish, () => finish(undefined));
    } catch { finish(undefined); }
  });
}

async function refreshStatus() {
  const reply = await fetchStatus();
  if (reply && typeof reply.reachable === "boolean") status = { ...reply, at: Date.now() };
  else status = { reachable:false, sessionActive:false, at:Date.now() };
  renderStatus();
}

// The permission request must start synchronously in the direct user click so
// browser transient-activation rules are never lost to an earlier IPC await.
// The button is intentionally available outside recording sessions so users can
// grant all catalogued hosts once up front instead of toggling them one by one.
grantAll.onclick = async () => {
  try {
    const ok = await api.permissions.request({origins:bulkOrigins});
    notice.textContent = ok
      ? (zh ? "目录网站权限已授予；仅在 App 开启「已授权网站」并可见录制时识别。" : "Catalog site permissions granted; matching runs only when Allowed websites is on during visible recording.")
      : (zh ? "未授予全部权限；未覆盖的网站会如实显示为权限缺口，也可在下方逐站补充。" : "Not all permissions were granted; uncovered sites remain visible as permission gaps, or grant them individually below.");
  } catch {
    notice.textContent = zh ? "未更改权限，请检查浏览器设置。" : "Permission unchanged. Check browser settings.";
  }
  await show();
};

async function show() {
  const {origins} = await api.permissions.getAll();
  grantedCount = bulkOrigins.filter(pattern => origins?.includes(pattern)).length;
  renderStatus();
  const fragment = document.createDocumentFragment();
  for (const [host, names] of [...sites].sort(([a],[b]) => a.localeCompare(b))) {
    const label = document.createElement("label"), captions = document.createElement("span");
    const domain = document.createElement("small"), box = document.createElement("input");
    const pattern = "https://" + host + "/*";
    box.type = "checkbox"; box.checked = origins?.includes(pattern);
    captions.textContent = [...names].join(" · ");
    domain.textContent = host; captions.append(domain); label.append(captions, box);
    box.onchange = async () => {
      const method = box.checked ? "request" : "remove";
      try {
        const ok = await api.permissions[method]({origins:[pattern]});
        if (!ok) throw new Error();
        notice.textContent = "";
        await show();
      } catch {
        box.checked = !box.checked;
        notice.textContent = zh ? "权限未更改，请检查浏览器设置。" : "Permission unchanged. Check browser settings.";
      }
    };
    fragment.append(label);
  }
  list.replaceChildren(fragment);
  search.oninput = () => document.querySelectorAll("main label").forEach(label => {
    label.style.display = label.textContent.toLowerCase().includes(search.value.trim().toLowerCase()) ? "" : "none";
  });
}
if (api.permissions.onAdded?.addListener) api.permissions.onAdded.addListener(() => void show());
if (api.permissions.onRemoved?.addListener) api.permissions.onRemoved.addListener(() => void show());
if (typeof setInterval === "function") setInterval(() => void refreshStatus(), 1000);
void refreshStatus().then(show);
