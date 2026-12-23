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
  assert.deepEqual(m.permissions, ["nativeMessaging"]);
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
  ["file:///chatgpt.com",""],["https://agent.minimax.io/agent","MiniMax"]
]) assert.equal(identify(url,catalog),answer,url);

(async function() {
  let enabled=false, allowed=true, timer, queries=0, hooks={};
  let win={id:5,focused:true,type:"normal",incognito:false}, tab={id:3,windowId:5,incognito:false,active:true,url:"https://chatgpt.com/codex/PRIVATE",title:"SECRET"};
  const sent=[];
  function event(key) { return { addListener(f) { hooks[key]=f; } }; }
  const api = {
    permissions:{contains:async value=>allowed && value.origins[0]==="https://chatgpt.com/*",getAll:async()=>({origins:allowed?["https://chatgpt.com/*"]:[]}),onAdded:event("add"),onRemoved:event("remove")},
    windows:{getLastFocused:async()=>win,onFocusChanged:event("focus")},
    tabs:{query:async args=>{ queries++;assert(args.active);return [tab]; },onActivated:event("tab"),onUpdated:event("update")},
    runtime:{onStartup:event("start"),onInstalled:event("install"),sendNativeMessage:async(_host,value)=>{
      sent.push(value);return {enabled,token:"temporary"};
    }}
  };
  vm.runInNewContext(["catalog.js","match.js","background.js"].map(f=>read("safari",f)).join("\n"),
    {browser:api,URL,setInterval:f=>{timer=f;return 1},clearInterval:()=>{timer=null},setTimeout,clearTimeout});
  const drain=()=>new Promise(resolve=>setImmediate(resolve));
  await drain();assert.equal(queries,0);
  enabled=true;await timer();assert.equal(sent.at(-1).tool,"Codex");
  const epoch=sent.at(-1).epoch;
  hooks.tab();await drain();assert(sent.at(-1).epoch!==epoch);
  tab.incognito=true;await timer();assert.equal(sent.at(-1).state,"inactive");
  tab.incognito=false;win.focused=false;await timer();assert.equal(sent.at(-1).state,"inactive");
  win.focused=true;win.incognito=true;
  const count=queries;await timer();assert.equal(queries,count);assert.equal(sent.at(-1).state,"inactive");
  win.incognito=false;tab.windowId=7;await timer();assert.equal(sent.at(-1).state,"inactive");
  tab.windowId=5;tab.url="https://claude.ai/chat/PRIVATE";await timer();assert.equal(sent.at(-1).state,"unavailable");
  delete tab.url;await timer();assert.equal(sent.at(-1).state,"unavailable");
  tab.url="https://chatgpt.com/login";await timer();assert.equal(sent.at(-1).state,"other");
  tab.url="https://chatgpt.com/codex/PRIVATE";
  const query=api.tabs.query;
  api.tabs.query=async a=>{enabled=false;return query(a)};
  await timer();assert.equal(sent.at(-1).state,"poll");enabled=true;api.tabs.query=query;
  hooks.update(9,{url:"PRIVATE"},{active:false});await drain();assert.equal(sent.at(-1).state,"poll");
  allowed=false;hooks.remove();await drain();assert.equal(timer,null);
  assert(!/SECRET|PRIVATE|https:|tabId|windowId/.test(JSON.stringify(sent)));
  console.log("Verified browser manifests, origin, "+catalog.routes.length+" routes, exclusions, focus, switching, revoke and privacy");
})().catch(e=>{console.error(e);process.exitCode=1});

// Bulk permission is explicit and bounded by the shipping catalog. Merely
// opening the popup does not request any site permissions.
(async function() {
  const elements = new Map();
  const node = () => ({append(){}, replaceChildren(){}, style:{}, value:"", textContent:""});
  const get = key => { if(!elements.has(key)) elements.set(key,node()); return elements.get(key); };
  const document = {documentElement:{},querySelector:get,querySelectorAll:()=>[],createDocumentFragment:node,createElement:node};
  let requested = [], granted = [];
  const browser = {i18n:{getUILanguage:()=>"en-US"}, permissions:{
    getAll:async()=>({origins:granted}), request:async v=>{ requested.push([...v.origins]); granted=[...v.origins]; return true; },
    remove:async()=>true,
  }};
  vm.runInNewContext(read("chromium","catalog.js")+"\n"+read("chromium","popup.js"),{document,browser});
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(requested.length,0,"opening popup must not request permissions");
  await get("#grant-all").onclick();
  assert.equal(requested.length,1);
  assert.deepEqual(requested[0].sort(),manifest.optional_host_permissions.slice().sort());
  assert(get("#grant-all").disabled);
  console.log("Explicit catalog-wide grant and initial permission boundary verified");
})().catch(error=>{console.error(error);process.exitCode=1;});
