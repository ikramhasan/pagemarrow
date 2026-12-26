// Test site: paste a link, see the extracted content. node site/server.mjs (PORT, HOST=comma separated addresses, NAMES=extra host names to answer to)
import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import http from 'node:http'
import { createRequire } from 'node:module'
import { hostname } from 'node:os'
import { fileURLToPath } from 'node:url'
import { Worker } from 'node:worker_threads'
import { getPage } from './fetch.mjs'

const at = (p) => fileURLToPath(new URL(p, import.meta.url))
const pagemarrow = createRequire(import.meta.url)('../bindings/node')
const PORT = +(process.env.PORT || 4177),
  HOSTS = (process.env.HOST || '127.0.0.1').split(',')
const hasDefuddle = existsSync(at('../bench/js/node_modules/defuddle'))
pagemarrow.extract('<p>warm up</p>')
function defuddle(html, url) {
  return new Promise((ok) => {
    const w = new Worker(at('../bench/js/site-worker.mjs'), {
      workerData: { html, url },
      resourceLimits: { maxOldGenerationSizeMb: 512 },
    })
    const end = (r) => {
      clearTimeout(t)
      w.terminate()
      ok(r)
    }
    const t = setTimeout(() => end({ error: 'Defuddle took longer than 20 seconds.' }), 20000)
    w.once('message', end)
    w.once('error', (e) => {
      console.error('defuddle', e)
      end({ error: 'Defuddle failed on this page.' })
    })
  })
}
function ours(p, title) {
  const o = { url: p.url, title },
    t = performance.now(),
    r = pagemarrow.extract(p.html, o),
    ms = performance.now() - t
  const { content, ...meta } = r
  return { ms, markdown: content, html: pagemarrow.extract(p.html, { ...o, format: 'html' }).content, meta }
}
const FILES = {
  '/': ['index.html', 'text/html'],
  '/app.js': ['app.js', 'text/javascript'],
  '/style.css': ['style.css', 'text/css'],
  '/favicon.svg': ['favicon.svg', 'image/svg+xml'],
}
// Only answer to our own names, so another website cannot reach this through DNS tricks
const names = new Set([
  'localhost',
  '127.0.0.1',
  hostname().toLowerCase(),
  ...HOSTS,
  ...(process.env.NAMES || '').split(',').filter(Boolean),
])
let busy = 0
const LIMIT = 6 // pages in progress at once
const known = (h) => {
  h = (h || '').replace(/:\d+$/, '').toLowerCase()
  return names.has(h)
}
async function handle(q, s) {
  const send = (code, type, body) => {
    s.writeHead(code, {
      'content-type': `${type}; charset=utf-8`,
      'x-content-type-options': 'nosniff',
      'cache-control': 'no-store',
      'referrer-policy': 'no-referrer',
      'content-security-policy':
        "default-src 'self'; img-src * data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'",
    })
    s.end(body)
  }
  if (!known(q.headers.host)) return send(403, 'text/plain', 'Unknown host name')
  if (q.method !== 'GET') return send(405, 'text/plain', 'GET only')
  const u = new URL(q.url.startsWith('/') ? 'http://x' + q.url : 'http://x/'),
    api = u.pathname === '/api/extract'
  let held = false
  const enter = () => {
    if (busy >= LIMIT)
      throw Object.assign(new Error('Too many pages at once. Try again in a few seconds.'), { user: true })
    busy++
    held = true
  }
  try {
    if (FILES[u.pathname]) {
      const [f, t] = FILES[u.pathname]
      return send(200, t, await readFile(at('./public/' + f)))
    }
    if (api) {
      enter()
      const p = await getPage(u.searchParams.get('url')),
        r = {
          url: p.url,
          status: p.status,
          bytes: p.html.length,
          fetchMs: p.ms,
          pagemarrow: ours(p, u.searchParams.get('title') !== '0'),
        }
      if (u.searchParams.get('compare') === '1')
        r.defuddle = hasDefuddle
          ? await defuddle(p.html.toString('utf8'), p.url)
          : { error: 'Defuddle is not installed in bench/js.' }
      return send(200, 'application/json', JSON.stringify(r))
    }
    const link = q.url.slice(1) // like defuddle.md: /<link> gives plain Markdown
    if (!/^(https?:|[^/]+\.[a-z]{2,})/i.test(link) || link === 'favicon.ico')
      return send(404, 'text/plain', 'Not found')
    enter()
    send(200, 'text/markdown', ours(await getPage(link), true).markdown)
  } catch (e) {
    if (!e.user) console.error(e)
    const m = e.user ? e.message : 'Something went wrong in the server.'
    api ? send(422, 'application/json', JSON.stringify({ error: m })) : send(422, 'text/plain', m)
  } finally {
    if (held) busy--
  }
}
for (const h of HOSTS) http.createServer(handle).listen(PORT, h, () => console.log(`http://${h}:${PORT}`))
