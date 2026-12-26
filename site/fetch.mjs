// Fetch a public web page: no browser, redirects followed, private networks refused at connect time.
import dns from 'node:dns'
import http from 'node:http'
import https from 'node:https'
import net from 'node:net'
import zlib from 'node:zlib'

const MAX = 20e6,
  TIMEOUT = 20000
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
    if (e) return cb(e.code === 'ENOTFOUND' ? fail(`No such site: ${host}`) : e)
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
function once(u, signal) {
  const h = u.hostname.replace(/^\[|\]$/g, '')
  if (net.isIP(h) && isPrivate(h)) throw fail('That address is on a private network.')
  return new Promise((ok, no) => {
    const r = (u.protocol === 'https:' ? https : http).get(
      u,
      {
        lookup,
        signal,
        headers: {
          'user-agent':
            'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36',
          accept: 'text/html,application/xhtml+xml;q=0.9,*/*;q=0.5',
          'accept-language': 'en-US,en;q=0.8',
          'accept-encoding': 'gzip, deflate, br',
        },
      },
      ok,
    )
    r.on('error', no)
  })
}
export async function getPage(url) {
  const t = performance.now(),
    signal = AbortSignal.timeout(TIMEOUT)
  let u = normalise(url)
  try {
    for (let hop = 0; hop < 8; hop++) {
      const r = await once(u, signal)
      if (r.statusCode >= 300 && r.statusCode < 400 && r.headers.location) {
        r.destroy()
        u = new URL(r.headers.location, u)
        if (!/^https?:$/.test(u.protocol)) throw fail('Redirected to something that is not a web page.')
        continue
      }
      const type = r.headers['content-type'] || ''
      if (type && !/html|xml|text\/plain/i.test(type)) {
        r.destroy()
        throw fail(`That link is ${type.split(';')[0]}, not a web page.`)
      }
      const z = {
        gzip: zlib.createGunzip,
        'x-gzip': zlib.createGunzip,
        deflate: zlib.createInflate,
        br: zlib.createBrotliDecompress,
      }[(r.headers['content-encoding'] || '').toLowerCase()]
      let s = r
      if (z) {
        s = z()
        r.on('error', (e) => s.destroy(e))
        r.pipe(s)
      }
      const parts = []
      let n = 0
      for await (const c of s) {
        n += c.length
        if (n > MAX) {
          r.destroy()
          throw fail('That page is larger than 20 MB.')
        }
        parts.push(c)
      }
      let html = Buffer.concat(parts)
      // the parser reads BOM and <meta charset>; a charset given only in the header has to be applied here
      const cs = /charset="?([\w-]+)/i.exec(type)?.[1]
      if (cs && !/^utf-?8$/i.test(cs))
        try {
          html = Buffer.from(new TextDecoder(cs).decode(html).replace(/charset\s*=\s*["']?[\w-]+/i, 'charset=utf-8'))
        } catch {}
      return { html, url: u.href, status: r.statusCode, ms: performance.now() - t }
    }
  } catch (e) {
    if (signal.aborted) throw fail('The site took longer than 20 seconds to answer.')
    throw e.user ? e : fail(`Could not load the page (${e.code || e.message}).`)
  }
  throw fail('Too many redirects.')
}
