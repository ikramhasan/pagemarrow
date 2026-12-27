// Test site: paste a link, see the extracted content. node site/server.mjs (PORT, HOST=comma separated addresses, NAMES=extra host names to answer to, TINYFISH_API_KEY and TAVILY_API_KEY=to compare with them), also read from site/.env
import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import http from 'node:http'
import { hostname } from 'node:os'
import { fileURLToPath } from 'node:url'
import { Worker } from 'node:worker_threads'
import { available, comparer } from './compare.mjs'
import { closeLightpanda } from './lightpanda.mjs'
import { open } from './read.mjs'

const at = (p) => fileURLToPath(new URL(p, import.meta.url))
if (existsSync(at('.env'))) process.loadEnvFile(at('.env')) // what is already set wins
const PORT = +(process.env.PORT || 4177),
  HOSTS = (process.env.HOST || '127.0.0.1').split(',')
const hasDefuddle = existsSync(at('../bench/js/node_modules/defuddle'))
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
const compare = comparer()
let busy = 0,
  asking = 0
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
    comparing = u.pathname === '/api/compare',
    api = comparing || u.pathname === '/api/extract'
  if (u.pathname === '/api/services') return send(200, 'application/json', JSON.stringify(available()))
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
    if (comparing) {
      // Another website can make a browser send a plain GET here, but not this header. It would spend our quota.
      if (!q.headers['x-pagemarrow']) return send(403, 'application/json', JSON.stringify({ error: 'Not from here.' }))
      if (asking >= LIMIT)
        throw Object.assign(new Error('Too many comparisons at once. Try again in a few seconds.'), { user: true })
      asking++
      try {
        const r = await compare(u.searchParams.get('with'), u.searchParams.get('url'))
        return send(200, 'application/json', JSON.stringify(r))
      } finally {
        asking--
      }
    }
    if (api) {
      enter()
      const t = performance.now(),
        { page: p, result } = await open(u.searchParams.get('url'), u.searchParams.get('title') !== '0'),
        totalMs = performance.now() - t,
        r = {
          url: p.url,
          status: p.status,
          bytes: (p.body || p.html).length,
          fetchMs: p.ms,
          totalMs,
          via: p.via,
          pagemarrow: result,
        }
      if (u.searchParams.get('compare') === '1')
        r.defuddle = p.body
          ? { error: 'Defuddle reads web pages only.' }
          : hasDefuddle
            ? await defuddle(p.html.toString('utf8'), p.url)
            : { error: 'Defuddle is not installed in bench/js.' }
      return send(200, 'application/json', JSON.stringify(r))
    }
    const link = q.url.slice(1) // like defuddle.md: /<link> gives plain Markdown
    if (!/^(https?:|[^/]+\.[a-z]{2,})/i.test(link) || link === 'favicon.ico')
      return send(404, 'text/plain', 'Not found')
    enter()
    send(200, 'text/markdown', (await open(link)).result.markdown)
  } catch (e) {
    if (!e.user) console.error(e)
    const m = e.user ? e.message : 'Something went wrong in the server.'
    api ? send(422, 'application/json', JSON.stringify({ error: m })) : send(422, 'text/plain', m)
  } finally {
    if (held) busy--
  }
}
const servers = HOSTS.map((h) => http.createServer(handle).listen(PORT, h, () => console.log(`http://${h}:${PORT}`)))
let shuttingDown = false
async function shutdown() {
  if (shuttingDown) return
  shuttingDown = true
  const forced = setTimeout(() => process.exit(1), 5000)
  await Promise.all(servers.map((server) => new Promise((ok) => server.close(ok))))
  await closeLightpanda()
  clearTimeout(forced)
  process.exit(0)
}
process.once('SIGTERM', shutdown)
process.once('SIGINT', shutdown)
