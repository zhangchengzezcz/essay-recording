"use strict";
if (typeof importScripts === "function") importScripts("catalog.js", "match.js");

const api = globalThis.browser ?? chrome;
const browserName = rules.browser === "chromium"
  ? (/\bEdg\//.test(navigator.userAgent) ? "edge" : "chrome") : rules.browser;
const host = "com.zhangchengze.essayrecording.activity";
const origins = catalogOrigins(rules);
let port, timer, pending, inFlight = false, epoch = 0, changed = false, reloading = false;
let retryAt = 0, sendChain = Promise.resolve();
let lastStatus = { reachable: false, sessionActive: false, at: 0 };

function setOffline() {
  lastStatus = { reachable: false, sessionActive: false, at: Date.now() };
}

// Serialize native messages over the persistent port so two overlapping sends
// can never overwrite the single reply slot and time out into disconnects.
function send(message) {
  const task = sendChain.then(() => sendOnce(message), () => sendOnce(message));
  sendChain = task.then(() => undefined, () => undefined);
  return task;
}

function sendOnce(message) {
  if (browserName === "safari") {
    return api.runtime.sendNativeMessage(host, message).then(
      data => {
        lastStatus = { reachable: data !== null && data !== undefined, sessionActive: !!(data && data.enabled && data.token), at: Date.now() };
        return data;
      },
      () => { setOffline(); return null; },
    );
  }
  if (!port) {
    const connection = api.runtime.connectNative(host);
    port = connection;
    connection.onDisconnect.addListener(() => {
      void api.runtime.lastError;
      if (connection !== port) return;
      port = undefined;
      setOffline();
      pending?.(null);
      retryAt = Date.now() + 4500;
    });
    connection.onMessage.addListener(reply => {
      // Auto-heal unpacked extensions after the app bundle updates on disk:
      // native host reports its catalog revision; reload to pick up new files.
      if (reply && reply.revision && reply.revision !== rules.revision && !reloading) {
        reloading = true;
        try { api.runtime.reload(); } catch { /* reload unavailable */ }
      }
      if (connection === port) pending?.(reply);
    });
  }
  return new Promise(resolve => {
    const timeout = setTimeout(() => {
      // Only drop the port on a real stalled native host so the next poll reconnects cleanly.
      const stuck = port;
      port = undefined;
      stuck?.disconnect();
      pending?.(null);
      setOffline();
    }, 3000);
    pending = data => {
      clearTimeout(timeout);
      pending = undefined;
      lastStatus = { reachable: data !== null && data !== undefined, sessionActive: !!(data && data.enabled && data.token), at: Date.now() };
      resolve(data);
    };
    try { port.postMessage(message); } catch { port = undefined; pending(null); }
  });
}

async function sample() {
  if (!timer) timer = setInterval(sample, 1000);
  if (inFlight) { changed = true; return; }
  if (Date.now() < retryAt) return;
  inFlight = true;
  try {
    // Always poll the local helper so permission-less sessions still report
    // liveness and grant count rather than looking like a dead extension.
    const granted = await api.permissions.getAll();
    const allowed = new Set(granted.origins || []);
    const count = origins.filter(o => allowed.has(o)).length;
    const gate = await send({state:"poll", browser:browserName, granted:count, total:origins.length});
    if (!gate?.enabled || !gate.token || lastStatus.sessionActive === false) return;
    const sequence = epoch;
    const base = { browser:browserName, token:gate.token, granted:count, total:origins.length };
    const win = await api.windows.getLastFocused();
    let state = "inactive", tool = "";
    if (win?.focused && win.type === "normal" && win.incognito === false) {
      const [tab] = await api.tabs.query({active:true, windowId:win.id});
      if (tab?.incognito === false && tab.active && !tab.discarded && tab.windowId === win.id) {
        state = "unverified";
        let origin = "";
        try { origin = new URL(tab.url || "").origin; } catch { /* no readable origin */ }
        const permission = origin.startsWith("https:") ? origin + "/*" : "";
        if (!permission) {
          // Browser-internal or unreadable tab: cannot verify whether it is a known AI site.
          state = tab.url && !tab.url.startsWith("https:") ? "outside" : "unverified";
        } else if (!origins.includes(permission)) {
          // Ordinary HTTPS site outside the AI catalog: extension is healthy and working.
          state = "other";
        } else if (allowed.has(permission) && await api.permissions.contains({origins:[permission]})) {
          const current = await api.windows.getLastFocused();
          if (current?.id === win.id && current.focused && current.incognito === false) {
            tool = identify(tab.url, rules);
            state = tool ? "match" : "other";
          } else { state = "unverified"; }
        } else {
          // A known catalogued AI host whose browser permission is missing.
          state = "permission";
        }
      }
    }
    if (sequence !== epoch) { changed = true; return; }
    const live = await send({state:"poll", browser:browserName});
    if (sequence !== epoch || !live?.enabled || live.token !== gate.token || lastStatus.sessionActive === false) return;
    await send({...base, state, epoch:sequence, tool});
  } catch {
    setOffline();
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
// MV3 backup wakeup: even if the worker is suspended, a periodic alarm resumes sampling.
if (api.alarms) {
  try { api.alarms.create("essay-recording-sample", { periodInMinutes: 0.5 }); } catch { /* alarms optional */ }
  api.alarms.onAlarm.addListener(alarm => {
    if (alarm?.name === "essay-recording-sample") switched();
  });
}
if (api.runtime.onMessage?.addListener) {
  api.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    if (message?.type === "status") sendResponse(lastStatus);
    return false;
  });
}
void sample();
