// The earlier Open Ultron page installed a service worker at this address. It
// kept showing its own saved copy of that page. This one takes its place,
// deletes the saved copy, removes itself and loads the real page.
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await caches.keys()) await caches.delete(name);
      await self.registration.unregister();
      for (const page of await self.clients.matchAll({ type: "window" })) await page.navigate(page.url);
    })(),
  );
});
