// Service worker: simpan kerangka aplikasi agar cepat dibuka. Data & API tidak pernah di-cache.
const C = 'nsp-web-v3.1';
const T = ['umum', 'konstruksi', 'kesehatan', 'pendidikan', 'bisnis'];
const ASSETS = ['./', 'index.html', 'style.css', 'app.js', 'web.js', 'manifest.webmanifest', 'icon-192.png', 'icon-512.png']
  .concat(T.map(t => `resources/templates/${t}.txt`), T.map(t => `resources/glosarium/${t}.txt`));
self.addEventListener('install', e => {
  e.waitUntil(caches.open(C).then(c => Promise.all(ASSETS.map(a => c.add(a).catch(() => { })))).then(() => self.skipWaiting()));
});
self.addEventListener('activate', e => {
  e.waitUntil(caches.keys().then(ks => Promise.all(ks.filter(k => k !== C).map(k => caches.delete(k)))).then(() => self.clients.claim()));
});
self.addEventListener('fetch', e => {
  const r = e.request, u = new URL(r.url);
  if (r.method !== 'GET' || u.origin !== location.origin) return;
  // jaringan dulu (selalu versi terbaru), cadangan dari cache bila offline
  e.respondWith(fetch(r).then(res => { const cp = res.clone(); caches.open(C).then(c => c.put(r, cp)); return res; }).catch(() => caches.match(r)));
});
