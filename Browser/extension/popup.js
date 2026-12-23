"use strict";
const api = globalThis.browser ?? chrome;
const zh = api.i18n.getUILanguage().startsWith("zh");
document.documentElement.lang = zh ? "zh-Hans" : "en";
const search = document.querySelector("#filter"), notice = document.querySelector("#notice");
const grantAll = document.querySelector("#grant-all"), coverage = document.querySelector("#coverage");
grantAll.textContent = zh ? "一次授权目录内的 AI 网站" : "Allow all catalogued AI sites";
document.querySelector("#intro").textContent = zh
  ? "可一次授权或逐站选择。记录时只在本机匹配前台普通标签页。仅传递工具名与连接状态，网址、标题和对话留在浏览器内。"
  : "Allow the catalog together or choose individual sites. Only the focused regular tab is matched locally while recording. URLs, titles and conversations stay in the browser.";
search.placeholder = zh ? "搜索工具或网站" : "Find a tool or website";
const sites = new Map();
for (const [route, name] of rules.routes) {
  const host = route.split("/")[0];
  if (!sites.has(host)) sites.set(host, new Set());
  sites.get(host).add(name);
}
// The permission request is initiated only by a direct user click. It is
// restricted to the same fixed HTTPS allowlist as the shipping manifest.
const catalogOrigins = [...sites.keys()].map(host => "https://" + host + "/*");
grantAll.onclick = async () => {
  try {
    const ok = await api.permissions.request({origins:catalogOrigins});
    notice.textContent = ok ? (zh ? "授权已确认。" : "Permission confirmed.") : (zh ? "未授予全部权限；报告将保留未覆盖时段。" : "Not all sites were granted; unobserved intervals remain visible.");
  } catch { notice.textContent = zh ? "未更改权限，请检查浏览器设置。" : "Permission unchanged. Check browser settings."; }
  await show();
};
async function show() {
  const {origins} = await api.permissions.getAll();
  const granted = catalogOrigins.filter(pattern => origins?.includes(pattern)).length;
  coverage.textContent = zh ? `已授权 ${granted} / ${catalogOrigins.length} 个目录网站。` : `${granted} / ${catalogOrigins.length} catalogued hosts allowed.`;
  grantAll.disabled = granted === catalogOrigins.length;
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
  document.querySelector("main").replaceChildren(fragment);
  search.oninput = () => document.querySelectorAll("main label").forEach(label => {
    label.style.display = label.textContent.toLowerCase().includes(search.value.trim().toLowerCase()) ? "" : "none";
  });
}
void show();
