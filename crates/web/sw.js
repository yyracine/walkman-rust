// Service worker de Walkman II.
// Met en cache la coque de l'application (HTML, WASM, styles, icônes) pour que
// l'interface démarre hors-ligne ; l'API et l'audio passent toujours par le réseau.

const VERSION = "walkman-v1";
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

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET") return;

  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  if (isPrivate(url.pathname)) return;

  // Navigation : réseau d'abord, coque en cache sinon.
  if (request.mode === "navigate") {
    event.respondWith(
      fetch(request)
        .then((response) => {
          const copy = response.clone();
          caches.open(VERSION).then((cache) => cache.put("/index.html", copy));
          return response;
        })
        .catch(async () => {
          const cache = await caches.open(VERSION);
          return (
            (await cache.match("/index.html")) ||
            (await cache.match("/")) ||
            new Response("Walkman II hors-ligne", { status: 503, headers: { "content-type": "text/plain" } })
          );
        }),
    );
    return;
  }

  // Assets : cache d'abord, réseau ensuite (et on mémorise ce qui passe).
  event.respondWith(
    caches.match(request).then((cached) => {
      if (cached) return cached;
      return fetch(request).then((response) => {
        if (response.ok) {
          const copy = response.clone();
          caches.open(VERSION).then((cache) => cache.put(request, copy));
        }
        return response;
      });
    }),
  );
});
