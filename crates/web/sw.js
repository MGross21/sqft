// Adds the headers that browsers require for threads and that GitHub Pages cannot send,
// and keeps what was used before available without a connection.
const WORKERS = ["worker.js", "solver.js", "solver_bg.wasm"];
const HASHED = /-[0-9a-f]{16}(_bg)?\.\w+$/;
const IN_PAGE = /[\w-]+-[0-9a-f]{16}(_bg)?\.\w+/g;
const PATIENCE_MS = 4000;

const open = () => caches.open("app");
const fetchWorkers = async () => {
  const cache = await open();
  await cache.addAll(WORKERS.map((path) => new Request(path, { cache: "no-cache" })));
};

async function keepPage(cache, page) {
  const [old, now] = await Promise.all([cache.match("./").then((r) => r?.text()), page.clone().text()]);
  await cache.put("./", page);
  if (old === now) return;
  const stale = (await cache.keys()).filter(({ url }) => HASHED.test(url) && !now.includes(url.split("/").pop()));
  const files = new Set(now.match(IN_PAGE));
  await Promise.all([fetchWorkers(), cache.addAll([...files]), ...stale.map((request) => cache.delete(request))]);
}

async function keepOpenPage() {
  const page = await fetch("./", { cache: "no-cache" });
  if (page.ok) await keepPage(await open(), page);
}

async function answer(e) {
  const { request } = e;
  const { pathname, origin } = new URL(request.url);
  // The picture readers keep their own models.
  if (request.method !== "GET" || pathname.includes("/models/")) return fetch(request);

  const cache = await open();
  const page = request.mode === "navigate";
  const key = page ? "./" : origin + pathname;
  const kept = await cache.match(key);
  if (kept && HASHED.test(pathname)) return kept;

  const fresh = fetch(page ? request.url : request, { cache: "no-cache" }).then((r) => {
    if (r.status === 200) {
      const copy = r.clone();
      e.waitUntil((page ? keepPage(cache, copy) : cache.put(key, copy)).catch(() => {}));
    }
    return r;
  });
  if (!kept) return fresh;
  const late = new Promise((done) => setTimeout(done, PATIENCE_MS, kept));
  return Promise.race([fresh.catch(() => kept), late]);
}

async function isolated(response) {
  const r = await response;
  const headers = new Headers(r.headers);
  headers.set("Cross-Origin-Opener-Policy", "same-origin");
  headers.set("Cross-Origin-Embedder-Policy", "require-corp");
  return new Response(r.body, { status: r.status, statusText: r.statusText, headers });
}

addEventListener("install", (e) => {
  skipWaiting();
  e.waitUntil(fetchWorkers().catch(() => {}));
});
addEventListener("activate", (e) => e.waitUntil(clients.claim()));
addEventListener("message", (e) => e.waitUntil(keepOpenPage().catch(() => {})));
addEventListener("fetch", (e) => {
  if (new URL(e.request.url).origin === location.origin) e.respondWith(isolated(answer(e)));
});
