// The same link read by other services, to put beside our result. Needs TINYFISH_API_KEY or TAVILY_API_KEY; every new link uses up quota.
import { marked } from 'marked'
import { assertPublic, normalise } from './fetch.mjs'

const TIMEOUT = 60_000,
  KEEP_MS = 10 * 60_000,
  KEEP = 50,
  MAX_TEXT = 2e6
const fail = (m) => Object.assign(new Error(m), { user: true })
// the settings of docs/benchmarks.md, so that the site shows what was measured there
const SERVICES = {
  tinyfish: {
    name: 'TinyFish',
    env: 'TINYFISH_API_KEY',
    api: 'https://api.fetch.tinyfish.ai',
    headers: (key) => ({ 'x-api-key': key }),
    body: (url) => ({ urls: [url], format: 'markdown' }),
    text: (j) => j.results?.[0]?.text,
    error: (j) => j.errors?.[0]?.error,
  },
  tavily: {
    name: 'Tavily',
    env: 'TAVILY_API_KEY',
    api: 'https://api.tavily.com/extract',
    headers: (key) => ({ authorization: `Bearer ${key}` }),
    body: (url) => ({ urls: [url], extract_depth: 'advanced', format: 'markdown', timeout: 30 }),
    text: (j) => j.results?.[0]?.raw_content,
    error: (j) => j.failed_results?.[0]?.error,
  },
}
/** The services that have a key, and so can be offered. */
export const available = (env = process.env) => Object.keys(SERVICES).filter((id) => env[SERVICES[id].env]?.trim())
const refusal = (name, status) =>
  [401, 403].includes(status)
    ? `${name} did not accept the API key.`
    : [402, 432, 433].includes(status)
      ? `The ${name} account has used up its quota.`
      : status === 429
        ? `${name} is limiting requests. Try again in a minute.`
        : `${name} answered with error ${status}.`

async function ask(s, key, url, request) {
  const t = performance.now()
  let r, j
  try {
    r = await request(s.api, {
      method: 'POST',
      headers: { ...s.headers(key), 'content-type': 'application/json' },
      body: JSON.stringify(s.body(url)),
      signal: AbortSignal.timeout(TIMEOUT),
    })
    if (r.ok) j = await r.json()
  } catch (e) {
    throw fail(e.name === 'TimeoutError' ? `${s.name} took longer than 60 seconds.` : `Could not reach ${s.name}.`)
  }
  if (!r.ok) throw fail(refusal(s.name, r.status))
  const ms = performance.now() - t,
    text = s.text(j)
  if (typeof text !== 'string' || !text.trim()) {
    const why = s.error(j)
    throw fail(`${s.name} could not read this page${typeof why === 'string' && why ? `: ${why.slice(0, 200)}` : '.'}`)
  }
  const markdown = text.slice(0, MAX_TEXT)
  return { ms, markdown, html: marked.parse(markdown) }
}

/** Returns compare(service, link). Answers are kept for ten minutes, so looking again costs nothing. */
export function comparer({ env = process.env, request = fetch, check = assertPublic, now = Date.now } = {}) {
  const kept = new Map()
  return async (id, link) => {
    const s = Object.hasOwn(SERVICES, id) && SERVICES[id]
    if (!s) throw fail('No such service.')
    const key = env[s.env]?.trim()
    if (!key) throw fail(`${s.name} is not set up here. Start the server with ${s.env}.`)
    const u = normalise(link)
    u.username = u.password = u.hash = ''
    await check(u) // a private address must not be told to someone else
    const k = `${id} ${u.href}`,
      old = kept.get(k)
    if (old && now() - old.at < KEEP_MS) return old.answer
    const answer = ask(s, key, u.href, request)
    kept.delete(k)
    kept.set(k, { at: now(), answer })
    if (kept.size > KEEP) kept.delete(kept.keys().next().value)
    answer.catch(() => kept.get(k)?.answer === answer && kept.delete(k))
    return answer
  }
}
