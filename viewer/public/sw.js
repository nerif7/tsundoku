/*
 * Service worker Tsundoku (tampilan HP).
 *
 * - Halaman: coba jaringan dulu (supaya login Access yang habis tetap diarahkan ke
 *   halaman login); kalau offline atau lambat, pakai salinan terakhir.
 * - /assets/*: nama file berisi hash, jadi cukup disimpan sekali.
 * - /api/covers/* dan /api/thumbs/*: nama file = hash isi sampul, jadi disimpan sekali dan dipakai offline.
 * - /api/snapshot tidak disentuh di sini; aplikasi menyimpan salinannya sendiri.
 */
const SHELL = "tsundoku-shell-v1";
const ASSETS = "tsundoku-assets-v1";
const COVERS = "tsundoku-covers-v2"; // v2: sampul kecil (thumbs); v1 berisi ukuran asli, dibuang saat aktif
const KEEP = [SHELL, ASSETS, COVERS, "tsundoku-data-v1"];

// Simpan halaman + JS/CSS + font sejak awal, supaya bisa dibuka offline
// walau halaman pertama dimuat sebelum service worker ini aktif.
self.addEventListener("install", (event) => {
  event.waitUntil(precache().catch(() => {}).then(() => self.skipWaiting()));
});

async function precache() {
  const res = await fetch("/", { credentials: "same-origin" });
  const type = res.headers.get("Content-Type") || "";
  if (!res.ok || res.type !== "basic" || !type.includes("text/html")) return; // mis. login Access
  const html = await res.text();
  await (await caches.open(SHELL)).put("/", new Response(html, { headers: { "Content-Type": type } }));
  const assets = await caches.open(ASSETS);
  const files = new Set(html.match(/\/assets\/[^"'\s)]+/g) || []);
  for (const css of [...files].filter((f) => f.endsWith(".css"))) {
    const text = await (await fetch(css)).text();
    for (const font of text.match(/\/assets\/[^"'\s)]+\.woff2/g) || []) files.add(font);
  }
  await Promise.all(
    [...files].map(async (f) => {
      if (await assets.match(f)) return;
      const r = await fetch(f);
      if (r.ok) await assets.put(f, r);
    }),
  );
}

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await caches.keys()) {
        if (!KEEP.includes(name)) await caches.delete(name);
      }
      await self.clients.claim();
    })(),
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  if (req.mode === "navigate") {
    event.respondWith(page(req));
  } else if (url.pathname.startsWith("/assets/")) {
    event.respondWith(cacheFirst(ASSETS, req));
  } else if (url.pathname.startsWith("/api/covers/") || url.pathname.startsWith("/api/thumbs/")) {
    event.respondWith(cacheFirst(COVERS, req));
  } else if (url.pathname.startsWith("/icons/") || url.pathname === "/manifest.webmanifest") {
    event.respondWith(cacheFirst(SHELL, req));
  }
});

async function page(req) {
  const cache = await caches.open(SHELL);
  try {
    const res = await withTimeout(fetch(req), 5000);
    const type = res.headers.get("Content-Type") || "";
    if (res.ok && res.type === "basic" && type.includes("text/html")) {
      const html = await res.clone().text();
      await cache.put("/", new Response(html, { headers: { "Content-Type": type } }));
      pruneAssets(html);
    }
    return res; // termasuk pengalihan ke login Access
  } catch {
    const cached = await cache.match("/");
    return cached || new Response("Offline dan belum ada salinan. Buka sekali saat online.", {
      status: 503,
      headers: { "Content-Type": "text/plain; charset=utf-8" },
    });
  }
}

async function cacheFirst(name, req) {
  const cache = await caches.open(name);
  const hit = await cache.match(req);
  if (hit) return hit;
  const res = await fetch(req);
  if (res.ok && res.type === "basic") await cache.put(req, res.clone());
  return res;
}

/** Buang file /assets lama yang tidak dipakai lagi oleh halaman terbaru. */
async function pruneAssets(html) {
  const used = new Set(html.match(/\/assets\/[^"'\s)]+/g) || []);
  const cache = await caches.open(ASSETS);
  for (const req of await cache.keys()) {
    const path = new URL(req.url).pathname;
    // CSS memuat font; font dipakai lewat CSS, jadi hanya JS/CSS yang dicek.
    if (/\.(js|css)$/.test(path) && !used.has(path)) await cache.delete(req);
  }
}

function withTimeout(promise, ms) {
  return new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error("timeout")), ms);
    promise.then(
      (v) => { clearTimeout(t); resolve(v); },
      (e) => { clearTimeout(t); reject(e); },
    );
  });
}
