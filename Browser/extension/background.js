"use strict";
if (typeof importScripts === "function") importScripts("catalog.js", "match.js");

const api = globalThis.browser ?? chrome;
const browserName = rules.browser === "chromium"
  ? (/\bEdg\//.test(navigator.userAgent) ? "edge" : "chrome") : rules.browser;
const host = "com.zhangchengze.essayrecording.activity";
let port, timer, pending, inFlight = false, epoch = 0, changed = false;
let retryAt = 0;

function send(message) {
  if (browserName === "safari") return api.runtime.sendNativeMessage(host, message);
  if (!port) {
    const connection = api.runtime.connectNative(host);
    port = connection;
    connection.onDisconnect.addListener(() => {
      void api.runtime.lastError;
      if (connection !== port) return;
      port = undefined;
      pending?.(null);
      retryAt = Date.now() + 4500;
    });
    connection.onMessage.addListener(reply => {
      if (connection === port) pending?.(reply);
    });
  }
  return new Promise(resolve => {
    const timeout = setTimeout(() => { port?.disconnect(); port = undefined; pending?.(null); }, 1800);
    pending = data => { clearTimeout(timeout); pending = undefined; resolve(data); };
    try { port.postMessage(message); } catch { port = undefined; pending(null); }
  });
}

async function sample() {
  if (inFlight) { changed = true; return; }
  if (Date.now() < retryAt) return;
  inFlight = true;
  try {
    const granted = await api.permissions.getAll();
    if (!granted.origins?.length) {
      port?.disconnect(); port = undefined; clearInterval(timer); timer = undefined; return;
    }
    if (!timer) timer = setInterval(sample, 1000);
    const gate = await send({state:"poll", browser:browserName});
    if (!gate?.enabled || !gate.token) return;
    const sequence = epoch;
    const win = await api.windows.getLastFocused();
    let state = "inactive", tool = "";
    if (win?.focused && win.type === "normal" && win.incognito === false) {
      const [tab] = await api.tabs.query({active:true, windowId:win.id});
      if (tab?.incognito === false && tab.active && !tab.discarded && tab.windowId === win.id) {
        state = "unavailable";
        // A tab URL can outlive a permission change. Recheck the exact HTTPS
        // grant here even if a browser provides more fields than requested.
        if (tab.url) {
          let origin;
          try { origin = new URL(tab.url).origin; } catch { /* no usable origin */ }
          const permission = origin && origin.startsWith("https:") ? origin + "/*" : "";
          if (permission && granted.origins.includes(permission) &&
              await api.permissions.contains({origins:[permission]})) {
            const current = await api.windows.getLastFocused();
            if (current?.id === win.id && current.focused && current.incognito === false) {
              tool = identify(tab.url, rules);
              state = tool ? "match" : "other";
            }
          }
        }
      }
    }
    if (sequence !== epoch) { changed = true; return; }
    // Stop, focus changes and permission revocation can race an asynchronous query.
    const live = await send({state:"poll", browser:browserName});
    if (sequence !== epoch || !live?.enabled || live.token !== gate.token) return;
    await send({state, browser:browserName, token:gate.token, epoch:sequence, tool});
  } catch {
    retryAt = Date.now() + 4500;
  } finally {
    inFlight = false;
    if (changed) { changed = false; void sample(); }
  }
}
function switched() { epoch++; void sample(); }
api.tabs.onActivated.addListener(switched);
api.tabs.onUpdated.addListener((_id, info, tab) => {
  if (tab.active && (Object.hasOwn(info,"url") || info.status === "loading")) switched();
  else if (tab.active && info.status === "complete") void sample();
});
api.windows.onFocusChanged.addListener(switched);
api.permissions.onAdded.addListener(switched);
api.permissions.onRemoved.addListener(switched);
api.runtime.onStartup.addListener(switched);
api.runtime.onInstalled.addListener(switched);
void sample();
