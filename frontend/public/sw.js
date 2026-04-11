const cacheVersion = "cylenclar-v3";
const shellCacheName = `${cacheVersion}-shell`;
const assetCacheName = `${cacheVersion}-asset`;
const shellAssets = [
  "/",
  "/manifest.webmanifest",
  "/app-icon-192.png",
  "/app-icon-512.png",
  "/app-icon-maskable-192.png",
  "/app-icon-maskable-512.png",
  "/apple-touch-icon.png",
  "/favicon-32.png",
  "/favicon-16.png",
];

function isLocalDevelopmentHost(hostname) {
  return hostname === "localhost" || hostname === "127.0.0.1";
}

function isCacheableStaticAsset(pathname) {
  return /\.(?:css|js|mjs|woff2?|svg|png|jpg|jpeg|webp|ico)$/i.test(pathname);
}

async function cacheShellAssets() {
  const cache = await caches.open(shellCacheName);
  await cache.addAll(shellAssets);
}

async function removeStaleCaches() {
  const cacheNames = await caches.keys();
  const activeCacheNames = new Set([shellCacheName, assetCacheName]);

  await Promise.all(
    cacheNames
      .filter((cacheName) => !activeCacheNames.has(cacheName))
      .map((cacheName) => caches.delete(cacheName)),
  );
}

async function cacheFirst(request) {
  const cache = await caches.open(assetCacheName);
  const cachedResponse = await cache.match(request);
  if (cachedResponse) {
    return cachedResponse;
  }

  const networkResponse = await fetch(request);
  if (networkResponse.ok || networkResponse.type === "opaque") {
    await cache.put(request, networkResponse.clone());
  }
  return networkResponse;
}

async function networkFirstDocument(request) {
  const shellCache = await caches.open(shellCacheName);

  try {
    const networkResponse = await fetch(request, { redirect: "manual" });
    if (networkResponse.type === "opaqueredirect") {
      return networkResponse;
    }
    if (networkResponse.ok) {
      await shellCache.put(request, networkResponse.clone());
      return networkResponse;
    }
  } catch {}

  const cachedResponse = await shellCache.match(request);
  if (cachedResponse) {
    return cachedResponse;
  }

  return (await shellCache.match("/")) ?? Response.error();
}

self.addEventListener("install", (event) => {
  event.waitUntil(
    cacheShellAssets().then(() => {
      return self.skipWaiting();
    }),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    removeStaleCaches().then(() => {
      return self.clients.claim();
    }),
  );
});

self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method !== "GET") {
    return;
  }

  const url = new URL(request.url);
  if (url.origin !== self.location.origin) {
    return;
  }

  if (isLocalDevelopmentHost(self.location.hostname) || url.pathname.startsWith("/api/")) {
    return;
  }

  if (request.mode === "navigate") {
    event.respondWith(networkFirstDocument(request));
    return;
  }

  if (isCacheableStaticAsset(url.pathname)) {
    event.respondWith(cacheFirst(request));
  }
});

self.addEventListener("push", (event) => {
  const payload = event.data ? event.data.json() : {};
  const options = {
    body: payload.body ?? "You have a reminder.",
    data: {
      url: payload.url ?? "/calendar",
      action_data: payload.action_data ?? null,
    },
    icon: "/app-icon-192.png",
  };

  if (payload.action_data) {
    options.actions = [{ action: "mark_done", title: "対応済み" }];
  }

  event.waitUntil(self.registration.showNotification(payload.title ?? "Cylenclar", options));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const data = event.notification.data;

  if (event.action === "mark_done" && data?.action_data) {
    event.waitUntil(markDone(data.action_data));
    return;
  }

  const url = data?.url ?? "/calendar";
  event.waitUntil(
    clients.matchAll({ type: "window", includeUncontrolled: true }).then((windows) => {
      const existingWindow = windows[0];
      if (existingWindow) {
        existingWindow.focus();
        return existingWindow.navigate(url);
      }
      return clients.openWindow(url);
    }),
  );
});

async function markDone(actionData) {
  const { source_type, source_id, contract_id, completed_state } = actionData;
  let url;
  if (source_type === "ordinary_event") {
    url = `/api/events/${source_id}/action-state`;
  } else {
    url = `/api/contracts/${contract_id}/occurrences/${source_id}/action-state`;
  }

  try {
    await fetch(url, {
      method: "PATCH",
      credentials: "include",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      body: JSON.stringify({ action_state: completed_state }),
    });
  } catch (error) {
    console.error("Failed to mark as done from notification:", error);
  }
}
