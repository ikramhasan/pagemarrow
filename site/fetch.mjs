// Fetch a public web page, PDF or text: no browser, redirects followed, private networks refused at connect time.
import dns from 'node:dns'
import http from 'node:http'
import https from 'node:https'
import net from 'node:net'
import zlib from 'node:zlib'

const MAX = 20e6,
  MAX_HEADERS = 64 * 1024, // Node's 16 KB is too small for some security policies
  TIMEOUT = 20000,
  SILENT = 9000
const bad = new net.BlockList()
for (const [a, p] of [
  ['0.0.0.0', 8],
  ['10.0.0.0', 8],
  ['100.64.0.0', 10],
  ['127.0.0.0', 8],
  ['169.254.0.0', 16],
  ['172.16.0.0', 12],
  ['192.0.0.0', 24],
  ['192.168.0.0', 16],
  ['198.18.0.0', 15],
  ['224.0.0.0', 3],
])
  bad.addSubnet(a, p, 'ipv4')
for (const [a, p] of [
  ['::', 127],
  ['64:ff9b::', 96],
  ['fc00::', 7],
  ['fe80::', 10],
  ['ff00::', 8],
])
  bad.addSubnet(a, p, 'ipv6')
export const isPrivate = (ip) => bad.check(ip, net.isIPv6(ip) ? 'ipv6' : 'ipv4')
const fail = (m) => Object.assign(new Error(m), { user: true })
const lookup = (host, o, cb) =>
  dns.lookup(host, { ...o, all: true }, (e, list) => {
    if (e) return cb(e.code === 'ENOTFOUND' ? Object.assign(fail(`No such site: ${host}`), { code: e.code }) : e)
    const ok = list.filter((x) => !isPrivate(x.address))
    if (!ok.length) return cb(fail('That address is on a private network.'))
    o.all ? cb(null, ok) : cb(null, ok[0].address, ok[0].family)
  })
export function normalise(s) {
  s = (s || '').trim()
  if (!/^https?:\/\//i.test(s)) s = 'https://' + s.replace(/^https?:\/*/i, '')
  let u
  try {
    u = new URL(s)
  } catch {
    throw fail('That does not look like a link.')
  }
  if (!u.hostname.includes('.') && !u.hostname.startsWith('[')) throw fail('That does not look like a public link.')
  return u
}
/** Cookies set along one chain of redirects. Some sites redirect for ever without them. */
export function jar() {
  const all = new Map()
  return {
    store(u, lines) {
      for (const l of [].concat(lines || [])) {
        const [pair, ...attrs] = l.split(';').map((x) => x.trim())
        const at = (n) => attrs.find((x) => x.toLowerCase().startsWith(n))
        const domain = at('domain=')?.slice(7).replace(/^\./, '').toLowerCase()
        if (pair.indexOf('=') < 1 || (domain && !within(u.hostname, domain))) continue
        const c = { pair, host: domain || u.hostname, sub: !!domain, secure: attrs.some((x) => /^secure$/i.test(x)) }
        all.set(c.host + ' ' + pair.split('=')[0], c)
      }
    },
    header: (u) =>
      [...all.values()]
        .filter((c) => (c.sub ? within(u.hostname, c.host) : u.hostname === c.host))
        .filter((c) => !c.secure || u.protocol === 'https:')
        .map((c) => c.pair)
        .join('; '),
  }
}
const within = (host, domain) => host === domain || (domain.includes('.') && host.endsWith('.' + domain))
function once(u, signal, cookies) {
  const h = u.hostname.replace(/^\[|\]$/g, '')
  if (net.isIP(h) && isPrivate(h)) throw fail('That address is on a private network.')
  const cookie = cookies.header(u)
  return new Promise((ok, no) => {
    const r = (u.protocol === 'https:' ? https : http).get(
      u,
      {
        lookup,
        signal,
        maxHeaderSize: MAX_HEADERS,
        // Node gives up on each address after 250 ms, too soon for a server on another continent
        autoSelectFamilyAttemptTimeout: 3000,
        headers: {
          // say what we are: sites block a client that claims to be Chrome and does not behave like it
          'user-agent': process.env.USER_AGENT || 'Mozilla/5.0 (compatible; content-fetcher/1.0)',
          accept: 'text/html,application/xhtml+xml;q=0.9,application/pdf;q=0.8,*/*;q=0.5',
          'accept-language': 'en-US,en;q=0.8',
          'accept-encoding': 'gzip, deflate, br',
          ...(cookie && { cookie }),
        },
      },
      (x) => {
        clearTimeout(t)
        ok(x)
      },
    )
    // a connection that stays silent is dropped early enough to try another
    const t = setTimeout(() => r.destroy(Object.assign(new Error('no answer'), { code: 'ETIMEDOUT' })), SILENT)
    r.on('error', (e) => {
      clearTimeout(t)
      no(e)
    })
  })
}
async function collect(s) {
  const parts = []
  let n = 0
  for await (const c of s) {
    n += c.length
    if (n > MAX) {
      s.destroy()
      throw fail('That page is larger than 20 MB.')
    }
    parts.push(c)
  }
  return Buffer.concat(parts)
}
/** Length of a gzip header. */
function gzipHeader(b) {
  let i = 10
  if (b[3] & 4) i += 2 + b.readUInt16LE(i)
  for (const f of [8, 16]) if (b[3] & f) i = b.indexOf(0, i) + 1
  return b[3] & 2 ? i + 2 : i
}
async function unpack(b, encoding) {
  const gzip = /^(x-)?gzip$/.test(encoding)
  const make = gzip ? zlib.createGunzip : { deflate: zlib.createInflate, br: zlib.createBrotliDecompress }[encoding]
  if (!make || !b.length) return b
  const run = (z, x) => {
    z.end(x)
    return collect(z)
  }
  try {
    return await run(make(), b)
  } catch (e) {
    if (e.code !== 'Z_DATA_ERROR') throw e
    // plugins append plain text to the compressed page, and some servers send deflate without its wrapper:
    // browsers read the bare stream and ignore the rest
    if (gzip && (b.length < 18 || b.readUInt16BE(0) !== 0x1f8b)) throw e
    return run(zlib.createInflateRaw(), b.subarray(gzip ? gzipHeader(b) : 0)).catch((x) => {
      throw x.user ? x : e
    })
  }
}
/** What to do about a failure: another address, a pause in ms before one more try, or nothing. */
function remedy(u, e, r) {
  const code = e?.code
  // many sites answer only with www, or have a certificate only for that name; browsers try it too
  if (code === 'ENOTFOUND' || code === 'ERR_TLS_CERT_ALTNAME_INVALID') {
    if (u.hostname.startsWith('www.') || net.isIP(u.hostname)) return
    const w = new URL(u)
    w.hostname = 'www.' + u.hostname
    return { url: w }
  }
  if (['ECONNRESET', 'ECONNREFUSED', 'ETIMEDOUT', 'EPIPE', 'EAI_AGAIN', 'Z_BUF_ERROR'].includes(code))
    return { wait: 300 }
  if (r && [429, 502, 503, 504].includes(r.status)) {
    // wait as long as the site asks, if that is short; a 429 without a time is a plain no
    const s = r.after === undefined ? (r.status === 429 ? Infinity : 1) : +r.after
    if (s >= 0 && s <= 5) return { wait: Math.max(s * 1000, 300) }
  }
}
/** The page behind a link: kind is html, text (plain or Markdown) or pdf, body holds the bytes of the last two. */
export async function getPage(url) {
  const t = performance.now(),
    signal = AbortSignal.timeout(TIMEOUT)
  let u = normalise(url),
    renamed = false,
    tries = 0,
    first
  for (;;) {
    let r, err
    try {
      r = await load(u, signal)
    } catch (e) {
      err = e
    }
    const todo = !signal.aborted && remedy(err?.at || u, err, r)
    if (todo?.url && !renamed) {
      renamed = true
      first = err
      u = todo.url
      continue
    }
    if (todo?.wait && tries++ < 1 && performance.now() - t + todo.wait < TIMEOUT - 1000) {
      await new Promise((ok) => setTimeout(ok, todo.wait))
      continue
    }
    if (r) {
      const { after, ...page } = r
      return { ...page, ms: performance.now() - t }
    }
    if (signal.aborted) throw fail(`The site took longer than ${TIMEOUT / 1000} seconds to answer.`)
    err = (err.code === 'ENOTFOUND' && first) || err
    throw err.user ? err : fail(`Could not load the page (${err.code || err.message}).`)
  }
}
async function load(u, signal) {
  const cookies = jar()
  try {
    for (let hop = 0; hop < 12; hop++) {
      const r = await once(u, signal, cookies)
      cookies.store(u, r.headers['set-cookie'])
      if (r.statusCode >= 300 && r.statusCode < 400 && r.headers.location) {
        r.destroy()
        u = new URL(r.headers.location, u)
        if (!/^https?:$/.test(u.protocol)) throw fail('Redirected to something that is not a web page.')
        continue
      }
      const type = r.headers['content-type'] || ''
      if (type && !/html|xml|text\/(plain|(x-)?markdown)|application\/(x-)?pdf|octet-stream/i.test(type)) {
        r.destroy()
        throw fail(`That link is ${type.split(';')[0]}, not a web page.`)
      }
      let html = await unpack(await collect(r), (r.headers['content-encoding'] || '').toLowerCase())
      const page = { url: u.href, status: r.statusCode, after: r.headers['retry-after'] }
      if (html.subarray(0, 1024).includes('%PDF-')) return { ...page, kind: 'pdf', html: Buffer.alloc(0), body: html }
      if (/pdf|octet-stream/i.test(type)) throw fail(`That link is ${type.split(';')[0]}, not a web page.`)
      // the parser reads BOM and <meta charset>; a charset given only in the header has to be applied here
      const cs = /charset="?([\w-]+)/i.exec(type)?.[1]
      if (cs && !/^utf-?8$/i.test(cs))
        try {
          html = Buffer.from(new TextDecoder(cs).decode(html).replace(/charset\s*=\s*["']?[\w-]+/i, 'charset=utf-8'))
        } catch {}
      // some servers call their HTML plain text
      if (/text\/(plain|(x-)?markdown)/i.test(type) && !/^\s*<(!doctype|html|\?xml)/i.test(html.subarray(0, 200)))
        return { ...page, kind: 'text', markdown: /markdown/i.test(type), html: Buffer.alloc(0), body: html }
      return { ...page, kind: 'html', html }
    }
  } catch (e) {
    throw Object.assign(e, { at: u })
  }
  throw fail('Too many redirects.')
}
