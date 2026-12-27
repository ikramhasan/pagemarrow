// Browser-free public archive copies for pages that cannot be fetched directly.
// Candidates are still passed through pagemarrow; challenge, garbled and short copies are rejected by read.mjs.
import { getData } from './fetch.mjs'

const page = (url, body, via, archived, status = 200) => ({
  url,
  status,
  kind: 'html',
  html: Buffer.from(body),
  via,
  archived,
})
const pause = (ms, signal) => {
  if (signal?.aborted) return Promise.reject(signal.reason || new Error('aborted'))
  return new Promise((ok, no) => {
    const timer = setTimeout(ok, ms)
    signal?.addEventListener(
      'abort',
      () => {
        clearTimeout(timer)
        no(signal.reason || new Error('aborted'))
      },
      { once: true },
    )
  })
}
const gates = new Map()
async function limited(name, max, signal, run) {
  let gate = gates.get(name)
  if (!gate) {
    gate = { active: 0, waiting: [] }
    gates.set(name, gate)
  }
  if (gate.active >= max)
    await new Promise((ok, no) => {
      const resume = () => {
          signal?.removeEventListener('abort', abort)
          ok()
        },
        abort = () => {
          const i = gate.waiting.indexOf(resume)
          if (i >= 0) gate.waiting.splice(i, 1)
          no(signal.reason || new Error('aborted'))
        }
      gate.waiting.push(resume)
      signal?.addEventListener('abort', abort, { once: true })
    })
  if (signal?.aborted) throw signal.reason || new Error('aborted')
  gate.active++
  try {
    return await run()
  } finally {
    gate.active--
    gate.waiting.shift()?.()
  }
}
async function ask(name, max, request, url, signal) {
  return limited(name, max, signal, async () => {
    let r
    try {
      r = await request(url, signal)
    } catch (e) {
      if (!/ECONNREFUSED|ECONNRESET|ETIMEDOUT|longer than/i.test(e.message)) throw e
      await pause(300, signal)
      return request(url, signal)
    }
    if (r.status >= 500) {
      await pause(300, signal)
      r = await request(url, signal)
    }
    return r
  })
}
const sameOriginal = (requested, original) => {
  try {
    const a = new URL(requested),
      b = new URL(original),
      host = (u) => u.hostname.replace(/^www\./, '').toLowerCase(),
      path = (u) => u.pathname.replace(/\/$/, '') || '/',
      query = (u) =>
        [...u.searchParams]
          .sort(([ak, av], [bk, bv]) => ak.localeCompare(bk) || av.localeCompare(bv))
          .map(([k, v]) => `${k}=${v}`)
          .join('&')
    return host(a) === host(b) && path(a) === path(b) && query(a) === query(b)
  } catch {
    return false
  }
}
const archivedUrl = (raw, requested) => {
  const match = /^https?:\/\/web\.archive\.org\/web\/(\d{8,14})\/(https?:\/\/.+)$/i.exec(raw)
  if (!match || !sameOriginal(requested, match[2])) return
  return `https://web.archive.org/web/${match[1]}id_/${match[2]}`
}

async function latestArchive(url, request, signal) {
  const r = await ask(
    'wayback',
    2,
    request,
    `https://archive.org/wayback/available?url=${encodeURIComponent(url)}`,
    signal,
  )
  const hit = JSON.parse(r.body).archived_snapshots?.closest
  if (!hit?.available || hit.status !== '200') return
  const at = archivedUrl(hit.url, url)
  if (!at) return
  const saved = await ask('wayback', 2, request, at, signal)
  return page(url, saved.body, 'web.archive.org', at, saved.status)
}

async function alternateArchive(url, request, signal) {
  const api =
    `https://arquivo.pt/wayback/cdx?url=${encodeURIComponent(url)}` +
    '&output=json&filter=statuscode%3A200&filter=mime%3Atext%2Fhtml&limit=1'
  const r = await ask('arquivo', 1, request, api, signal)
  const line = r.body
    .toString('utf8')
    .split('\n')
    .find((x) => x.startsWith('{'))
  if (!line) return
  const hit = JSON.parse(line)
  if (!/^\d{8,14}$/.test(hit.timestamp) || !sameOriginal(url, hit.url)) return
  const at = `https://arquivo.pt/wayback/${hit.timestamp}id_/${hit.url}`
  const saved = await ask('arquivo', 1, request, at, signal)
  return page(url, saved.body, 'arquivo.pt', at, saved.status)
}

async function* archiveHistory(url, request, signal) {
  const api =
    `https://web.archive.org/cdx/search/cdx?url=${encodeURIComponent(url)}` +
    '&output=json&filter=statuscode%3A200&filter=mimetype%3Atext%2Fhtml' +
    '&fl=timestamp%2Coriginal&limit=10&from=2018&collapse=digest'
  const r = await ask('wayback', 2, request, api, signal)
  const rows = JSON.parse(r.body).slice(1, 4)
  for (const [timestamp, original] of rows) {
    if (!/^\d{8,14}$/.test(timestamp) || !sameOriginal(url, original)) continue
    const at = `https://web.archive.org/web/${timestamp}id_/${original}`
    try {
      const saved = await ask('wayback', 2, request, at, signal)
      yield page(url, saved.body, 'web.archive.org', at, saved.status)
    } catch {}
  }
}

/** Yield candidates in roughly fastest-first order. Stopping iteration cancels outstanding requests. */
export async function* copyCandidates(url, request = getData, externalSignal) {
  const controllers = [new AbortController(), new AbortController(), new AbortController()],
    abort = () => {
      for (const controller of controllers) controller.abort(externalSignal?.reason)
    }
  if (externalSignal?.aborted) abort()
  else externalSignal?.addEventListener('abort', abort, { once: true })
  const pending = new Map()
  for (const [index, promise] of [
    latestArchive(url, request, controllers[0].signal),
    alternateArchive(url, request, controllers[1].signal),
  ].entries()) {
    const token = Symbol(index)
    pending.set(
      token,
      promise.then(
        (value) => ({ token, value }),
        () => ({ token }),
      ),
    )
  }
  try {
    while (pending.size) {
      const done = await Promise.race(pending.values())
      pending.delete(done.token)
      if (done.value) yield done.value
    }
    yield* archiveHistory(url, request, controllers[2].signal)
  } catch {
  } finally {
    abort()
  }
}
