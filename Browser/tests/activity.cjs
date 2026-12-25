// Run against the generated extension directories, with no live browser or
// network. Inject tab/permission changes into the actual background script.
const assert = require("node:assert/strict"), fs = require("node:fs"), path = require("node:path");
const vm = require("node:vm"), crypto = require("node:crypto");
const identify = require("../extension/match.js");
const root = path.resolve(process.argv[2]);
const read = (type, file) => fs.readFileSync(path.join(root, type, file),"utf8");
const readCatalog = type => vm.runInNewContext(read(type,"catalog.js") + "\nrules");
const catalog = readCatalog("chromium");
const manifest = JSON.parse(read("chromium","manifest.json"));
assert.equal(crypto.createHash("sha256").update(Buffer.from(manifest.key,"base64")).digest("hex")
  .slice(0,32).replace(/./g, c => String.fromCharCode(97+parseInt(c,16))), "lhllfjcgpjegnlfckembmlnaedcgpdco");
for (const type of ["chromium","firefox","safari"]) {
  const m = JSON.parse(read(type,"manifest.json")), rules = readCatalog(type);
  assert.deepEqual(m.permissions, ["alarms","nativeMessaging"]);
  assert(!m.host_permissions && !m.content_scripts);
  assert(!m.optional_host_permissions.some(h => h.includes("<all_urls>") || h.includes("*.")));
  for (const [route, tool] of rules.routes) {
    assert.equal(identify("https://"+route+"/test?remove=private",rules),tool);
    assert(m.optional_host_permissions.includes("https://"+route.split("/")[0]+"/*"));
  }
}
for (const [url,answer] of [
  ["https://chatgpt.com/codex/tasks/123","Codex"],
  ["https://chatgpt.com/codex-new","ChatGPT"],
  ["https://github.com/copilotish",""],
  ["https://claude.ai/login",""],
  ["https://github.com/copilot","GitHub Copilot"],
  ["https://www.doubao.com/chat/123","豆包"],
  ["http://chat.deepseek.com",""],["https://chatgpt.com.evil.invalid/codex",""],
  ["https://chatgpt.com@evil.invalid",""], ["https://claude.ai:1234",""],
  ["https://chatgpt.com/%70ricing",""],["https://chatgpt.com/codex/docs",""],
  ["file:///chatgpt.com",""],["https://agent.minimax.io/agent","MiniMax"],
  ["https://www.doubao.com/work/tasks/1","豆包"],["https://www.doubao.com/work/docs",""],
  ["https://www.doubao.com/working",""],["https://app.devin.ai/workspaces/1","Devin"],
  ["https://app.devin.ai/login",""],["https://app.devin.ai.evil.invalid/",""]
]) assert.equal(identify(url,catalog),answer,url);

(async function() {
  let enabled=false, allowed=true, timer, intervalCount=0, queries=0, hooks={};
  let win={id:5,focused:true,type:"normal",incognito:false}, tab={id:3,windowId:5,incognito:false,active:true,url:"https://chatgpt.com/codex/PRIVATE",title:"SECRET"};
  const sent=[];
  function event(key) { return { addListener(f) { hooks[key]=f; } }; }
  const api = {
    permissions:{contains:async value=>allowed && value.origins[0]==="https://chatgpt.com/*",getAll:async()=>({origins:allowed?["https://chatgpt.com/*"]:[]}),request:async()=>true,remove:async()=>true,onAdded:event("add"),onRemoved:event("remove")},
    windows:{getLastFocused:async()=>win,onFocusChanged:event("focus")},
    tabs:{query:async args=>{ queries++;assert(args.active);return [tab]; },onActivated:event("tab"),onUpdated:event("update")},
    runtime:{onStartup:event("start"),onInstalled:event("install"),onMessage:event("message"),sendNativeMessage:async(_host,value)=>{
      sent.push(value);return {enabled,token:"temporary"};
    }}
  };
  vm.runInNewContext(["catalog.js","match.js","background.js"].map(f=>read("safari",f)).join("\n"),
    {browser:api,URL,setInterval:f=>{timer=f;intervalCount++;return intervalCount},clearInterval:()=>{timer=null},setTimeout,clearTimeout});
  const drain=()=>new Promise(resolve=>setImmediate(resolve));
  const lastSample=()=>sent.filter(m=>m.state!=="poll").at(-1);
  await drain();assert.equal(queries,0);
  enabled=true;await timer();assert.equal(lastSample().tool,"Codex");assert.equal(lastSample().state,"match");
  const epoch=lastSample().epoch;
  hooks.tab();await drain();assert(lastSample().epoch!==epoch);
  tab.incognito=true;await timer();assert.equal(lastSample().state,"inactive");
  tab.incognito=false;win.focused=false;await timer();assert.equal(lastSample().state,"inactive");
  win.focused=true;win.incognito=true;
  const count=queries;await timer();assert.equal(queries,count);assert.equal(lastSample().state,"inactive");
  win.incognito=false;tab.windowId=7;await timer();assert.equal(lastSample().state,"inactive");
  tab.windowId=5;

  // Ordinary non-catalog HTTPS websites are observed as outside AI sites, not gaps.
  tab.url="https://ordinary-example.invalid/page?SECRET=1";await timer();
  assert.equal(lastSample().state,"other");
  // A known AI catalog host without browser permission is a specific permission gap.
  tab.url="https://claude.ai/chat/PRIVATE";await timer();
  assert.equal(lastSample().state,"permission");assert.equal(lastSample().tool,"");
  // Unreadable active tab is explicitly unverified, never inferred as AI use.
  delete tab.url;await timer();assert.equal(lastSample().state,"unverified");
  tab.url="http://example.invalid/";await timer();assert.equal(lastSample().state,"outside");
  tab.url="https://chatgpt.com/login";await timer();assert.equal(lastSample().state,"other");
  tab.url="https://chatgpt.com/codex/PRIVATE";

  // Losing all grants must not kill the extension heartbeat or timer.
  allowed=false;await timer();
  assert(timer !== null,"heartbeat timer survives zero granted origins");
  assert.equal(lastSample().state,"permission");assert.equal(lastSample().granted,0);
  allowed=true;hooks.remove();
  for(let i=0;i<5;i++) await drain();

  const query=api.tabs.query;
  api.tabs.query=async a=>{enabled=false;return query(a)};
  await timer();assert.equal(sent.at(-1).state,"poll");enabled=true;api.tabs.query=query;
  hooks.update(9,{url:"PRIVATE"},{active:false});await drain();assert.equal(sent.at(-1).state,"poll");
  assert(!/SECRET|PRIVATE|https:|tabId|windowId/.test(JSON.stringify(sent)));
  console.log("Verified browser manifests, origin, "+catalog.routes.length+" routes, ordinary-site privacy, permission vs unverified states, zero-grant heartbeat and privacy");
})().catch(e=>{console.error(e);process.exitCode=1});

// Bulk permission needs only an explicit user click, never an active recording session.
(async function() {
  async function runPopup(browserType, lang = "en-US") {
    const elements = new Map();
    const node = () => ({append(){}, replaceChildren(){}, style:{}, value:"", textContent:"", classList:{toggle(){}}, disabled:false, checked:false});
    const get = key => { if(!elements.has(key)) elements.set(key,node()); return elements.get(key); };
    const document = {documentElement:{},querySelector:get,querySelectorAll:()=>[],createDocumentFragment:node,createElement:node};
    let requested = [], granted = [], tick = null, removedHook = null;
    let session = {reachable:true, sessionActive:false};
    const browser = {
      i18n:{getUILanguage:()=>lang},
      permissions:{
        getAll:async()=>({origins:granted}),
        request:async v=>{ requested.push([...v.origins]); granted=[...v.origins]; return true; },
        remove:async v=>{ granted = granted.filter(o=>!v.origins.includes(o)); return true; },
        onAdded:{addListener(){}}, onRemoved:{addListener(fn){removedHook = fn;}}
      },
      runtime:{lastError:null, sendMessage:(msg,cb)=>{ if(msg?.type==="status") cb(session); }}
    };
    vm.runInNewContext(["catalog.js","match.js","popup.js"].map(f=>read(browserType,f)).join("\n"),
      {document,browser,setInterval:(f)=>{tick=f;return 1},clearInterval:()=>{},setTimeout,clearTimeout,Date});
    await new Promise(resolve=>setImmediate(resolve));
    return {get, tick:async()=>{await tick();await new Promise(r=>setImmediate(r));}, fireRemoved:async()=>{removedHook?.();await new Promise(r=>setImmediate(r));await new Promise(r=>setImmediate(r));}, setSession:v=>{session=v}, requested:()=>requested, setGranted:g=>{granted=[...g]}};
  }

  const en = await runPopup("chromium");
  assert.equal(en.get("#grant-all").disabled,false,"bulk grant is enabled outside a recording session");
  await en.get("#grant-all").onclick();
  assert.equal(en.requested().length,1,"one click requests all catalog origins");
  assert.deepEqual(en.requested()[0].sort(),manifest.optional_host_permissions.slice().sort());
  assert.equal(en.get("#grant-all").disabled,true,"all granted -> button disabled");
  assert(en.get("#intro").textContent.includes("other websites are never identified or recorded"));
  assert(en.get("#intro").textContent.includes("URLs, page titles and conversations stay in this browser"));

  // Partial revocation (or legacy per-site grants) outside recording -> button re-enables without session.
  en.setGranted(["https://chatgpt.com/*"]);
  await en.fireRemoved();
  assert.equal(en.get("#grant-all").disabled,false,"partially granted catalog enables bulk grant outside session");

  // Safari variant carries Safari enablement guidance and Chinese scope notice.
  const zhSafari = await runPopup("safari", "zh-CN");
  assert(zhSafari.get("#intro").textContent.includes("其他网站不会被识别或记录"));
  assert(zhSafari.get("#intro").textContent.includes("Safari → 设置 → 扩展"));
  assert.equal(zhSafari.get("#grant-all").disabled,false);
  console.log("Session-independent one-click catalog grant, privacy scope notice, partial-grant recovery and Safari guidance verified");
})().catch(error=>{console.error(error);process.exitCode=1;});

// Chromium persistent native port: serialized sends, reconnect resilience and revision reload.
(async function() {
  const sent = [];
  let messageHook, disconnectHook, portCount = 0, reloads = 0;
  let outstanding = 0, maxOutstanding = 0, respondDelayMs = 30;
  function makePort() {
    const listeners = { message:[], disconnect:[] };
    portCount++;
    return {
      onMessage:{ addListener(fn){ listeners.message.push(fn); } },
      onDisconnect:{ addListener(fn){ listeners.disconnect.push(fn); disconnectHook = fn; } },
      postMessage(msg) {
        assert.equal(outstanding, 0, "never posts a new native message while one is awaiting reply");
        outstanding++;
        maxOutstanding = Math.max(maxOutstanding, outstanding);
        sent.push(msg);
        setTimeout(() => {
          outstanding--;
          const reply = {enabled:true, token:"tok"};
          if (lastReplyOverride) lastReplyOverride(reply);
          for (const fn of listeners.message) fn(reply);
        }, respondDelayMs);
      },
      disconnect() { for (const fn of listeners.disconnect) fn(); }
    };
  }
  let lastReplyOverride = null;
  let interval = null;
  const hooks = {};
  const event = k => ({ addListener(fn) { hooks[k] = fn; } });
  const api = {
    permissions:{
      getAll:async()=>({origins:manifest.optional_host_permissions}),
      contains:async()=>true,
      onAdded:event("permAdd"), onRemoved:event("permRem")
    },
    windows:{getLastFocused:async()=>({id:1,focused:true,type:"normal",incognito:false}),onFocusChanged:event("focus")},
    tabs:{
      query:async()=>[{id:1,windowId:1,incognito:false,active:true,url:"https://chatgpt.com/codex"}],
      onActivated:event("tab"), onUpdated:event("update")
    },
    runtime:{
      lastError:null,
      reload(){ reloads++; },
      onStartup:event("start"), onInstalled:event("install"),
      connectNative(name){ assert.equal(name, "com.zhangchengze.essayrecording.activity"); return makePort(); }
    },
    alarms:{ create(){}, onAlarm:{addListener(fn){hooks.alarm = fn;}} }
  };
  vm.runInNewContext(["catalog.js","match.js","background.js"].map(f=>read("chromium",f)).join("\n"), {
    chrome:api, URL, navigator:{userAgent:"Chrome/151"}, console,
    setInterval:(fn)=>{ interval = fn; return 1; }, clearInterval:()=>{},
    setTimeout, clearTimeout
  });
  const sleep = ms => new Promise(r=>setTimeout(r, ms));
  await sleep(20);
  // Hammer tab switches and alarm wakeups concurrently while native replies are slow.
  for (let i=0;i<12;i++) { hooks.tab(); if (hooks.alarm) hooks.alarm({name:"essay-recording-sample"}); }
  await sleep(700);
  assert.equal(outstanding, 0, "all serialized native messages completed");
  assert.equal(portCount, 1, "persistent native port never disconnected during normal traffic");
  assert.equal(maxOutstanding, 1);
  assert(sent.some(m=>m.state==="match" || m.state==="other" || m.tool==="Codex"), "activity samples were reported");

  // Host catalog revision differs -> extension reloads itself from disk once.
  reloads = 0;
  lastReplyOverride = r => { r.revision = "future-revision"; };
  hooks.tab();
  await sleep(120);
  assert(reloads >= 1, "catalog revision mismatch triggers extension self-reload");
  lastReplyOverride = null;
  console.log("Persistent Chromium native messaging serialization, single-port stability, alarm wakeup and auto-reload verified");
})().catch(e => { console.error(e); process.exitCode = 1; });
