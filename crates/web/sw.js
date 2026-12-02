// Service worker de Walkman II.
// La coque (HTML, WASM, styles, icônes) est mise en cache pour démarrer
// hors-ligne, mais servie en réseau d'abord : après un rebuild, le téléphone
// récupère la nouvelle version dès qu'il revoit le serveur.

const VERSION = "walkman-v2";
const SHELL = [
  "/",
  "/index.html",
  "/manifest.webmanifest",
  "/icon.svg",
  "/icons/icon-192.png",
  "/icons/icon-512.png",
  "/pkg/walkman_web.js",
  "/pkg/walkman_web_bg.wasm",
  "/styles/base.css",
  "/styles/theme-cassette.css",
  "/styles/theme-graphite.css",
  "/styles/theme-aurora.css",
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(VERSION).then(async (cache) => {
      // Fichier par fichier : un asset manquant ne doit pas annuler l'installation.
      await Promise.all(
        SHELL.map((path) => cache.add(path).catch(() => undefined)),
      );
      // Le module WASM importe des snippets dont le nom contient un hash :
      // on les découvre dans le JS pour qu'une première visite suffise hors-ligne.
      try {
        const source = await (await fetch("/pkg/walkman_web.js")).text();
        const imports = [...source.matchAll(/["'](\.\/snippets\/[^"']+)["']/g)].map(
          (match) => new URL(match[1], self.location.origin + "/pkg/").pathname,
        );
        await Promise.all(imports.map((path) => cache.add(path).catch(() => undefined)));
      } catch (_) {}
      await self.skipWaiting();
    }),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(keys.filter((key) => key !== VERSION).map((key) => caches.delete(key))),
      )
      .then(() => self.clients.claim()),
  );
});

function isPrivate(pathname) {
  return pathname.startsWith("/api/") || pathname.startsWith("/media/");
}

async function fresh(request, cacheKey) {
  const cache = await caches.open(VERSION);
  try {
    // Une requête de navigation ne supporte pas d'options de cache explicites.
    const response = await fetch(
      request,
      request.mode === "navigate" ? undefined : { cache: "no-store" },
    );
    if (response.ok) await cache.put(cacheKey || request, response.clone());
    return response;
  } catch (_) {
    const cached = await cache.match(cacheKey || request);
    if (cached) return cached;
    throw _;
  }
}

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET") return;

  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  if (isPrivate(url.pathname)) return;

  // Navigation et coque : réseau d'abord (donc un rebuild est visible tout de
  // suite), cache en secours (donc l'app démarre sans serveur).
  if (request.mode === "navigate") {
    event.respondWith(
      fresh(request, "/index.html").catch(async () => {
        const cache = await caches.open(VERSION);
        return (
          (await cache.match("/index.html")) ||
          (await cache.match("/")) ||
          new Response("Walkman II hors-ligne", {
            status: 503,
            headers: { "content-type": "text/plain" },
          })
        );
      }),
    );
    return;
  }

  event.respondWith(
    fresh(request).catch(
      () =>
        new Response("", { status: 504, statusText: "hors-ligne" }),
    ),
  );
});
