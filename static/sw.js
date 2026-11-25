// PasteGo service worker. Served at /sw.js (scope "/") with
// `Cache-Control: no-cache`; the server fills in VERSION and PRECACHE
// (src/routes/pwa.rs), so every build is a new worker that replaces the old.
//
// What it does, and nothing more:
// - /static/* (hashed, never change)  → cache first
// - page navigations                  → network first, offline page if that fails
// - /api/, /dl/, /zip/, /share        → not touched at all: answers and file
//   downloads go straight to the network (big streams, Range, fresh links)
'use strict';

const VERSION = '__VERSION__';
const PRECACHE = __PRECACHE__;
const CACHE = `pastego-${VERSION}`;
const OFFLINE_URL = '/offline';
const BYPASS = /^\/(api|dl|zip|share)(\/|$)/;

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll([OFFLINE_URL, ...PRECACHE]))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(
        keys.filter((key) => key.startsWith('pastego-') && key !== CACHE).map((key) => caches.delete(key)),
      ))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  // Not ours (CDN thumbnails) or must not be touched: let the browser do it.
  if (url.origin !== self.location.origin || BYPASS.test(url.pathname)) return;

  if (url.pathname.startsWith('/static/')) {
    event.respondWith(
      caches.match(request).then((hit) => hit || fetch(request).then((response) => {
        if (response.ok) {
          const copy = response.clone();
          caches.open(CACHE).then((cache) => cache.put(request, copy));
        }
        return response;
      })),
    );
    return;
  }

  if (request.mode === 'navigate') {
    event.respondWith(fetch(request).catch(() => caches.match(OFFLINE_URL)));
  }
});
