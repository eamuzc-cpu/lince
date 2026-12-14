/* Caché SOLO del shell (página, estilos, scripts, fuentes). Nunca de /api ni de /movil/ping o /movil/emparejar. */
const CACHE = 'lince-shell-v6';
const SHELL = ['/movil', '/movil/movil.css', '/movil/movil.js', '/movil/escena.js', '/movil/ajustes.js', '/movil/agentes.js', '/movil/codigo.js', '/movil/cerebros.js', '/md.js', '/sistema-solar.js', '/hijos.js', '/sonda.js', '/lanzamiento.js', '/asteroides.js', '/motas3d.js', '/vendor/marked.js', '/vendor/purify.js', '/vendor/three.module.js',
  '/vendor/addons/controls/OrbitControls.js', '/vendor/addons/renderers/CSS2DRenderer.js', '/assets/favicon.svg',
  '/vendor/fonts/ibm-plex-sans-latin-400-normal.woff2', '/vendor/fonts/ibm-plex-sans-latin-500-normal.woff2', '/vendor/fonts/jetbrains-mono-latin-400-normal.woff2', '/vendor/fonts/space-grotesk-latin-600-normal.woff2'];

// No cambian: se bajan la primera vez que se usan y después salen de la copia. Al renovar uno, sube CACHE.
const FIJOS = ['/assets/espacio/cielo.webp', '/vendor/codemirror/codemirror.mjs'];

self.addEventListener('install', e => e.waitUntil(caches.open(CACHE).then(c => c.addAll(SHELL)).then(() => self.skipWaiting())));
self.addEventListener('activate', e => e.waitUntil(caches.keys().then(k => Promise.all(k.filter(x => x !== CACHE).map(x => caches.delete(x)))).then(() => self.clients.claim())));

// Primero la red (la UI cambia con Lince); la copia solo cuando el PC no responde.
self.addEventListener('fetch', e => {
  const u = new URL(e.request.url);
  if (e.request.method === 'GET' && u.origin === location.origin && FIJOS.includes(u.pathname)) {
    e.respondWith(caches.open(CACHE).then(async c => {
      const copia = await c.match(u.pathname); if (copia) return copia;
      const r = await fetch(e.request); if (r.ok) c.put(u.pathname, r.clone()); return r;
    }));
    return;
  }
  if (e.request.method !== 'GET' || u.origin !== location.origin || !SHELL.includes(u.pathname)) return;
  e.respondWith((async () => {
    const c = await caches.open(CACHE);
    try {
      const r = await fetch(e.request, {signal: AbortSignal.timeout(5000)});
      if (r.ok) c.put(u.pathname, r.clone());
      else if (r.status >= 500) return (await c.match(u.pathname)) ?? r;
      return r; // un 401 (revocado) se respeta: no se tapa con la copia
    } catch (err) {
      const copia = await c.match(u.pathname);
      if (copia) return copia;
      throw err;
    }
  })());
});
