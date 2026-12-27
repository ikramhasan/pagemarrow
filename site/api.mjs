// Sites that turn programs away from their pages but publish the same text through an open API, without a key.
// Each API answer is turned back into a page.
import { getData } from './fetch.mjs'

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;')
const page = (title, author, body) =>
  `<!doctype html><meta charset="utf-8"><title>${title}</title>${author ? `<meta name="author" content="${author}">` : ''}<article><h1>${title}</h1>${body}</article>`
async function safeGet(url, { signal } = {}) {
  const p = await getData(url, signal)
  if (p.status < 200 || p.status >= 300) throw new Error(`${new URL(url).host} ${p.status}`)
  return {
    json: async () => JSON.parse(p.body.toString('utf8')),
    text: async () => p.body.toString('utf8'),
  }
}

// ---- XML ----
const ENT = { lt: '<', gt: '>', amp: '&', quot: '"', apos: "'" }
const text = (s) =>
  s.replace(/&(?:#x([\da-f]+)|#(\d+)|(\w+));/gi, (m, h, d, n) => {
    const c = h ? Number.parseInt(h, 16) : +d
    return n ? (ENT[n] ?? m) : c <= 0x10ffff ? String.fromCodePoint(c) : ''
  })
/** Elements as { tag, attrs, kids }, text as strings. */
export function xml(s) {
  const root = { tag: '', attrs: '', kids: [] },
    open = [root]
  for (const m of s.matchAll(
    /<!--[\s\S]*?-->|<!\[CDATA\[([\s\S]*?)\]\]>|<[?!][^>]*>|<(\/?)([\w:.-]+)([^>]*?)(\/?)>|([^<]+)/g,
  )) {
    const top = open.at(-1)
    if (m[1] !== undefined) top.kids.push(m[1])
    else if (m[6] !== undefined) top.kids.push(text(m[6]))
    else if (m[3] && m[2]) {
      const k = open.findLastIndex((e) => e.tag === m[3])
      if (k > 0) open.length = k
    } else if (m[3]) {
      const e = { tag: m[3], attrs: m[4], kids: [] }
      top.kids.push(e)
      if (!m[5]) open.push(e)
    }
  }
  return root
}
const all = (e, tag, out = []) => {
  for (const k of e?.kids || [])
    if (k.tag === tag) out.push(k)
    else if (k.kids) all(k, tag, out)
  return out
}
const one = (e, tag) => all(e, tag)[0]
const words = (e) => (e ? (typeof e === 'string' ? e : e.kids.map(words).join('')).replace(/\s+/g, ' ') : '')
const attr = (e, n) => text(new RegExp(`(?:^|\\s)${n}="([^"]*)"`).exec(e.attrs)?.[1] || '')

// ---- journal articles (JATS) ----
const SAME = {
  italic: 'em',
  bold: 'strong',
  sup: 'sup',
  sub: 'sub',
  p: 'p',
  break: 'br',
  'list-item': 'li',
  monospace: 'code',
}
const TABLE = /^(table|thead|tbody|tfoot|tr|td|th)$/
const SKIP = /^(object-id|alternatives-id|graphic|media|permissions|journal-meta|processing-meta|label-alt|mml:math)$/
function jats(e, depth = 2) {
  if (typeof e === 'string') return esc(e)
  const t = e.tag,
    inner = (d = depth) => e.kids.map((k) => jats(k, d)).join('')
  if (SKIP.test(t)) return ''
  if (SAME[t]) return `<${SAME[t]}>${inner()}</${SAME[t]}>`
  if (TABLE.test(t)) {
    const span = ['colspan', 'rowspan'].map((n) => (attr(e, n) ? ` ${n}="${esc(attr(e, n))}"` : '')).join('')
    return `<${t}${span}>${inner()}</${t}>`
  }
  switch (t) {
    case 'sec':
    case 'ack':
    case 'app':
      return `<section>${inner(depth + 1)}</section>`
    case 'title': {
      const h = Math.min(Math.max(depth - 1, 2), 6)
      return `<h${h}>${inner()}</h${h}>`
    }
    case 'list': {
      const l = /order|roman|alpha/.test(attr(e, 'list-type')) ? 'ol' : 'ul'
      return `<${l}>${inner()}</${l}>`
    }
    case 'fig':
    case 'table-wrap': {
      const say = [one(e, 'label'), one(e, 'caption')].map((x) => esc(words(x).trim())).filter(Boolean)
      const rest = e.kids.filter((k) => !['label', 'caption'].includes(k.tag))
      return `<p><strong>${say.join('. ')}</strong></p>${rest.map((k) => jats(k, depth)).join('')}`
    }
    case 'disp-quote':
      return `<blockquote>${inner()}</blockquote>`
    case 'ext-link':
      return `<a href="${esc(attr(e, 'xlink:href'))}">${inner()}</a>`
    case 'tex-math': {
      // a whole LaTeX document around one formula
      const m = /\\begin\{document\}([\s\S]*)\\end\{document\}/.exec(words(e))
      return esc((m ? m[1] : words(e)).trim())
    }
    case 'ref-list':
      return `<h2>${esc(words(one(e, 'title')) || 'References')}</h2><ol>${all(e, 'ref')
        .map((r) => `<li>${esc(words({ kids: r.kids.filter((k) => k.tag !== 'label') }).trim())}</li>`)
        .join('')}</ol>`
    default:
      return inner()
  }
}
export function article(s) {
  const a = one(xml(s), 'article'),
    front = one(a, 'article-meta'),
    title = esc(words(one(front, 'article-title')).trim())
  if (!title) return
  const people = all(front, 'contrib')
    .filter((c) => attr(c, 'contrib-type') === 'author')
    .map((c) => `${words(one(c, 'given-names'))} ${words(one(c, 'surname'))}`.trim())
  const abstract = all(front, 'abstract').map((x) => (one(x, 'title') ? '' : '<h2>Abstract</h2>') + jats(x, 3))
  const rest = ['body', 'back'].map((n) => a.kids.find((k) => k.tag === n)).filter(Boolean)
  return page(title, esc(people.join(', ')), abstract.join('') + rest.map((x) => jats(x)).join(''))
}
export function summary(s) {
  const a = one(xml(s), 'PubmedArticle'),
    parts = all(a, 'AbstractText')
  if (!parts.length) return
  const people = all(one(a, 'AuthorList'), 'Author').map(
    (p) => `${words(one(p, 'ForeName'))} ${words(one(p, 'LastName'))}`,
  )
  const body = parts.map((p) => {
    const l = attr(p, 'Label')
    return `${l ? `<h2>${esc(l[0] + l.slice(1).toLowerCase())}</h2>` : ''}<p>${esc(words(p))}</p>`
  })
  return page(esc(words(one(a, 'ArticleTitle'))), esc(people.join(', ')), body.join(''))
}

// ---- questions and answers ----
export function thread(q, answers) {
  const a = answers.map(
    (x) =>
      `<h2>Answer by ${x.owner?.display_name || 'unknown'} (score ${+x.score}${x.is_accepted ? ', accepted' : ''})</h2>${x.body}`,
  )
  return page(q.title, q.owner?.display_name, q.body + a.join('')) // the API escapes names and titles
}

// ---- pages whose publishers expose the same material through public metadata APIs ----
async function redis(u, request) {
  if (u.hostname !== 'redis.io' || !u.pathname.endsWith('/index.json')) return
  const data = await (await request(u.href)).json()
  if (!data.title || !data.sections?.length) return
  const examples = new Map()
  for (const x of data.examples || []) examples.set(x.section_id, [...(examples.get(x.section_id) || []), x])
  const paragraphs = (s) =>
    String(s || '')
      .replace(/\[code example\]/gi, '')
      .split(/\n\s*\n/)
      .filter((x) => x.trim())
      .map((x) => `<p>${esc(x.trim()).replace(/\n/g, '<br>')}</p>`)
      .join('')
  const body = `${paragraphs(data.summary)}${data.sections
    .map(
      (section) =>
        `<h2>${esc(section.title || '')}</h2>${paragraphs(section.text)}${(examples.get(section.id) || [])
          .map(
            (x) => `<pre><code${x.language ? ` class="language-${esc(x.language)}"` : ''}>${esc(x.code)}</code></pre>`,
          )
          .join('')}`,
    )
    .join('')}`
  return { html: page(esc(data.title), '', body), via: 'redis.io JSON' }
}
function terraform(u) {
  if (u.hostname !== 'registry.terraform.io') return
  if (u.pathname === '/browse/modules')
    return { title: 'Terraform Registry modules', url: 'https://registry.terraform.io/v1/modules' }
  const namespace = /^\/namespaces\/([^/]+)\/?$/.exec(u.pathname)?.[1]
  if (namespace)
    return {
      title: `${decodeURIComponent(namespace)} modules`,
      url: `https://registry.terraform.io/v1/modules?namespace=${encodeURIComponent(decodeURIComponent(namespace))}`,
    }
}
async function registry(u, request) {
  const route = terraform(u)
  if (!route) return
  const data = await (await request(route.url)).json()
  if (!data.modules?.length) return
  const body = `<ul>${data.modules
    .map((m) => {
      const name = `${m.namespace}/${m.name}`
      return `<li><h2>${esc(name)}</h2><p>${esc(m.description || '')}</p><p>Provider: ${esc(m.provider)}. Version: ${esc(m.version)}. Downloads: ${Number(m.downloads).toLocaleString('en-US')}.</p>${m.source ? `<p><a href="${esc(m.source)}">Source</a></p>` : ''}</li>`
    })
    .join('')}</ul>`
  return { html: page(esc(route.title), '', body), via: 'registry.terraform.io API' }
}
const PUBLISHER = /(^|\.)(nature\.com|springer\.com|pnas\.org|science\.org|tandfonline\.com|pubs\.acs\.org)$/
function doi(u) {
  if (!PUBLISHER.test(u.hostname)) return
  const path = decodeURIComponent(u.pathname)
  if (/(^|\.)nature\.com$/.test(u.hostname)) {
    const id = /^\/articles\/(s[\w.-]+)/i.exec(path)?.[1]?.replace(/(?:_reference)?\.pdf$/i, '')
    if (id) return `10.1038/${id}`
  }
  return (
    /\/(?:article|content\/pdf)\/(10\.\d{4,9}\/[^?#]+?)(?:\.pdf)?$/i.exec(path)?.[1] ||
    /\/doi\/(?:pdf\/|full\/)?(10\.\d{4,9}\/[^?#]+?)(?:\.pdf)?$/i.exec(path)?.[1]
  )
}
const abstractWords = (s) => (s ? s.trim().split(/\s+/).length : 0)
const abstractText = (s) =>
  text(String(s || '').replace(/<[^>]*>/g, ' '))
    .replace(/\s+/g, ' ')
    .trim()
function uninvert(index) {
  if (!index || typeof index !== 'object') return ''
  const out = [],
    limit = 10_000
  for (const [word, places] of Object.entries(index)) {
    if (!Array.isArray(places)) continue
    for (const i of places) if (Number.isSafeInteger(i) && i >= 0 && i < limit) out[i] = word
  }
  return out.join(' ').replace(/\s+/g, ' ').trim()
}
async function paper(u, request) {
  const id = doi(u)
  if (!id) return
  const encoded = encodeURIComponent(id),
    controllers = [new AbortController(), new AbortController()],
    useful = (promise, source) =>
      promise.then((data) => {
        const record = source === 'api.crossref.org' ? data?.message || {} : data || {},
          abstract =
            source === 'api.crossref.org' ? abstractText(record.abstract) : uninvert(record.abstract_inverted_index)
        if (abstractWords(abstract) < 50) throw new Error('no substantive abstract')
        const title = source === 'api.crossref.org' ? record.title?.[0] : record.title,
          authors =
            source === 'api.crossref.org'
              ? (record.author || []).map((a) => [a.given, a.family].filter(Boolean).join(' ')).join(', ')
              : (record.authorships || [])
                  .map((a) => a.author?.display_name)
                  .filter(Boolean)
                  .join(', '),
          year = source === 'api.crossref.org' ? record.published?.['date-parts']?.[0]?.[0] : record.publication_year
        return { abstract, title: title || id, authors, year, source }
      }),
    calls = [
      useful(
        request(`https://api.crossref.org/works/${encoded}`, { signal: controllers[0].signal }).then((r) => r.json()),
        'api.crossref.org',
      ),
      useful(
        request(
          `https://api.openalex.org/works/https://doi.org/${encoded}?select=title,authorships,publication_year,abstract_inverted_index`,
          { signal: controllers[1].signal },
        ).then((r) => r.json()),
        'api.openalex.org',
      ),
    ],
    found = await Promise.any(calls).catch(() => undefined)
  for (const controller of controllers) controller.abort()
  if (!found) return
  const body = `${found.year ? `<p>Published ${esc(found.year)}.</p>` : ''}<h2>Abstract</h2><p>${esc(found.abstract)}</p>`
  return { html: page(esc(found.title), esc(found.authors), body), via: found.source }
}

const NCBI = 'https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi?retmode=xml&db='
const STACK =
  /^(stackoverflow|superuser|serverfault|askubuntu|stackapps)\.com$|^mathoverflow\.net$|\.stackexchange\.com$/
/** The same content from an open API as { html, via }, or nothing when there is none for this address. */
export async function fromApi(url, request = safeGet) {
  const u = new URL(url),
    host = u.hostname.replace(/^(www|m)\./, '')
  const published = (await redis(u, request)) || (await registry(u, request)) || (await paper(u, request))
  if (published) return published
  if (/(^|\.)ncbi\.nlm\.nih\.gov$/.test(host)) {
    const pmc = /^(?:\/pmc)?\/articles\/PMC(\d+)/i.exec(u.pathname)?.[1],
      pubmed = host.startsWith('pubmed.') && /^\/(\d+)\/?$/.exec(u.pathname)?.[1]
    if (!pmc && !pubmed) return
    const s = await (await request(NCBI + (pmc ? `pmc&id=${pmc}` : `pubmed&id=${pubmed}`))).text(),
      html = pmc ? article(s) : summary(s)
    return html && { html, via: 'eutils.ncbi.nlm.nih.gov' }
  }
  const id = STACK.test(host) && /^\/(?:questions|q)\/(\d+)/.exec(u.pathname)?.[1]
  if (!id) return
  const at = `https://api.stackexchange.com/2.3/questions/${id}`,
    ask = `site=${host}&filter=withbody`
  const [q, a] = await Promise.all(
    [`${at}?${ask}`, `${at}/answers?${ask}&order=desc&sort=votes&pagesize=50`].map(async (x) =>
      (await request(x)).json(),
    ),
  )
  return q.items?.[0] && { html: thread(q.items[0], a.items || []), via: 'api.stackexchange.com' }
}
