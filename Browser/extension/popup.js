"use strict";
const api = globalThis.browser ?? chrome;
const zh = api.i18n.getUILanguage().startsWith("zh");
document.documentElement.lang = zh ? "zh-Hans" : "en";
const search = document.querySelector("#filter"), notice = document.querySelector("#notice");
document.querySelector("#intro").textContent = zh
  ? "逐站授权。记录时只在本机匹配前台普通标签页。仅传递工具名与连接状态，网址、标题和对话留在浏览器内。"
  : "Allow sites individually. Only the focused regular tab is matched locally while recording. URLs, titles and conversations stay in the browser.";
search.placeholder = zh ? "搜索工具或网站" : "Find a tool or website";
const sites = new Map();
for (const [route, name] of rules.routes) {
  const host = route.split("/")[0];
  if (!sites.has(host)) sites.set(host, new Set());
  sites.get(host).add(name);
}
async function show() {
  const {origins} = await api.permissions.getAll();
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
