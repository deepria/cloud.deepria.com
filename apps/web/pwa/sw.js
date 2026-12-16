/* global __PRECACHE__ */
/* Public application assets only. Never cache authenticated documents or data. */
const VERSION = '__VERSION__'
const CACHE_PREFIX = 'deepria-public-'
const CACHE = CACHE_PREFIX + VERSION
const ASSETS = __PRECACHE__
const PUBLIC = new Set(ASSETS)
const sameOrigin = url => url.origin === self.location.origin
const appNavigation = path => /^\/(?:|tasks|files|admin\/users|memos(?:\/(?:new|[0-9a-f-]{36}))?)$/i.test(path)

self.addEventListener('install', event => {
  event.waitUntil((async () => {
    try {
      const cache = await caches.open(CACHE)
      for (const path of ASSETS) {
        const response = await fetch(new Request(path, {cache: 'reload', credentials: 'omit'}))
        const type = response.headers.get('Content-Type') || ''
        const validType = path.endsWith('.js') ? /(?:javascript|ecmascript)/.test(type) : path.endsWith('.css') ? type.startsWith('text/css') : path.endsWith('.png') ? type.startsWith('image/png') : path.endsWith('.svg') ? type.startsWith('image/svg+xml') : path.endsWith('.webmanifest') ? /(?:manifest\+json|application\/json)/.test(type) : path === '/offline.html' && type.startsWith('text/html')
        if (response.status !== 200 || response.redirected || new URL(response.url).origin !== self.location.origin || !validType) throw new Error('Public asset unavailable')
        await cache.put(path, response)
      }
    } catch (error) {
      await caches.delete(CACHE)
      throw error
    }
  })())
  // Updates wait for an explicit user action, or all existing windows to close.
})

self.addEventListener('fetch', event => {
  const request = event.request
  const url = new URL(request.url)
  if (request.method !== 'GET' || !sameOrigin(url)) return
  // API, OAuth, upload and protected paths always pass directly to the network.
  if (PUBLIC.has(url.pathname) && !url.search) {
    event.respondWith((async () => (await caches.open(CACHE)).match(url.pathname).then(hit => hit || fetch(request)))())
  } else if (request.mode === 'navigate' && appNavigation(url.pathname)) {
    event.respondWith(fetch(request).catch(async () => {
      const page = await (await caches.open(CACHE)).match('/offline.html')
      return page || new Response('Offline. Reconnect and try again.', {status: 503, headers: {'Content-Type': 'text/plain; charset=utf-8'}})
    }))
  }
})

self.addEventListener('message', event => {
  const source = event.source
  if (!source || source.type !== 'window' || !sameOrigin(new URL(source.url))) return
  if (event.data?.type === 'GET_VERSION') event.ports[0]?.postMessage({version: VERSION})
  if (event.data?.type === 'APPLY_UPDATE' && event.data.version === VERSION) event.waitUntil(self.skipWaiting())
  // Keep old assets while another window may still run its previous JS bundle.
  // Only a sole, fully loaded client matching this worker can prune older caches.
  if (event.data?.type === 'CLIENT_READY' && event.data.version === VERSION) {
    event.waitUntil((async () => {
      const windows = await self.clients.matchAll({type: 'window', includeUncontrolled: true})
      if (windows.length !== 1 || windows[0].id !== source.id) return
      const names = await caches.keys()
      await Promise.all(names.filter(name => name.startsWith(CACHE_PREFIX) && name !== CACHE).map(name => caches.delete(name)))
    })())
  }
})
// No clients.claim or controllerchange-triggered reload: other tabs keep working.
