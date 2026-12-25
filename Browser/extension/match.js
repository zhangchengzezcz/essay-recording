// Runs in the extension context. Never serialize a location or tab.
function identify(raw, catalog) {
  let url;
  try { url = new URL(raw); } catch { return ""; }
  if (url.protocol !== "https:" || url.port || url.username || url.password) return "";
  let path;
  try { path = decodeURIComponent(url.pathname).toLowerCase().replace(/\/+$/, ""); }
  catch { return ""; }
  if (path.includes("\\") || path.includes("//") || path.split("/").some(p => catalog.exclude.includes(p))) return "";
  const route = url.hostname.toLowerCase() + path;
  return catalog.routes.find(([r]) => route === r || route.startsWith(r + "/"))?.[1] || "";
}
// Fixed HTTPS origins from the catalogued routes; never derived from visited tabs.
function catalogOrigins(catalog) {
  const hosts = new Set();
  for (const [route] of catalog.routes) hosts.add(route.split("/")[0]);
  return [...hosts].sort().map(host => "https://" + host + "/*");
}
if (typeof module !== "undefined") {
  module.exports = identify;
  module.exports.origins = catalogOrigins;
}
