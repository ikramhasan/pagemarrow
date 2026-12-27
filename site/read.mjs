// What getPage found, as Markdown and HTML
import { createRequire } from 'node:module'
import { fromApi } from './api.mjs'
import { copyCandidates } from './copies.mjs'
import { getPage, normalise } from './fetch.mjs'
import { renderWithLightpanda } from './lightpanda.mjs'
import { markdown, readPdf } from './pdf.mjs'

const pagemarrow = createRequire(import.meta.url)('../bindings/node')
pagemarrow.extract('<p>warm up</p>')
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')

/** Whether the direct representation is unusable enough to justify a known public API fallback. */
export const needsApi = (page, result, err) =>
  !!err ||
  page?.status !== 200 ||
  ['challenge', 'needs_js'].includes(result?.meta.warning) ||
  (result?.meta.words ?? Infinity) < 80

/** Fetch and read a link. A site that refuses its page is asked through its open API, where it has one. */
export const open = (url, title = true) => openWith(url, title)
export async function openWith(
  url,
  title = true,
  {
    fetchPage = getPage,
    fetchApi = fromApi,
    fetchCopies = copyCandidates,
    renderBrowser = renderWithLightpanda,
    readPage = read,
  } = {},
) {
  let page, err
  try {
    page = await fetchPage(url)
  } catch (e) {
    err = e
  }
  const result = page && (await readPage(page, title))
  if (needsApi(page, result, err)) {
    const original = page?.url || normalise(url).href,
      usable = (candidate, extracted) => {
        const text = String(extracted.markdown || '').slice(0, 100_000),
          lead = text
            .replace(/!?\[[^\]]*\]\([^)]*\)/g, '') // a menu would push the message out of it
            .replace(/\s+/g, ' ')
            .slice(0, 600),
          challenge =
            /(?:just a moment|verify(?:ing)? you are human|please verify|access denied|sorry, you have been blocked|are you a robot|robot challenge|attention required|additional verification required|javascript is disabled|cookies must be enabled|vercel security checkpoint|page (?:was )?not found)/i.test(
              lead,
            ),
          controls = [...text].filter((c) => {
            const n = c.charCodeAt(0)
            return (n < 32 && !'\n\r\t'.includes(c)) || (n >= 0x7f && n <= 0x9f) || c === '\uFFFD'
          }).length,
          mojibake = ['Ã', 'Â', 'â€', 'â€™', 'ï¿½', 'ðŸ'].reduce((n, broken) => n + text.split(broken).length - 1, 0)
        return (
          candidate.status === 200 &&
          extracted.meta.words >= 80 &&
          !candidate.challenge &&
          !extracted.meta.warning &&
          !challenge &&
          controls <= 2 &&
          mojibake <= 2
        )
      },
      t = performance.now(),
      r = await fetchApi(original).catch(() => {})
    if (r) {
      const candidate = {
        url: original,
        status: 200,
        kind: 'html',
        html: Buffer.from(r.html),
        via: r.via,
        ms: (page?.ms || 0) + performance.now() - t,
      }
      const extracted = await readPage(candidate, title, 9)
      if (usable(candidate, extracted)) return { page: candidate, result: extracted }
    }
    const copiesController = new AbortController(),
      browserController = new AbortController(),
      archived = async () => {
        for await (const candidate of fetchCopies(original, undefined, copiesController.signal)) {
          const extracted = await readPage(candidate, title, 9)
          if (usable(candidate, extracted)) return { page: candidate, result: extracted }
        }
        throw new Error('no usable public copy')
      },
      rendered = async () => {
        const candidate = await renderBrowser(original, browserController.signal)
        if (!candidate) throw new Error('Lightpanda is not configured')
        const extracted = await readPage(candidate, title)
        if (usable(candidate, extracted)) return { page: candidate, result: extracted }
        throw new Error('Lightpanda returned no usable content')
      }
    try {
      return await Promise.any([archived(), rendered()])
    } catch {
    } finally {
      copiesController.abort()
      browserController.abort()
    }
  }
  if (err) throw err
  return { page, result }
}
export async function read(p, title = true, recallBias = 0) {
  const t = performance.now()
  if (p.kind === 'pdf') {
    const { blocks, ...meta } = await readPdf(p.body)
    const html = blocks.map((b) => (b.level ? `<h${b.level}>${esc(b.text)}</h${b.level}>` : `<p>${esc(b.text)}</p>`))
    return {
      ms: performance.now() - t,
      markdown: markdown(blocks),
      html: html.join('\n'),
      meta: { ...meta, url: p.url },
    }
  }
  if (p.kind === 'text') {
    const s = p.body.toString('utf8').replace(/^\uFEFF/, '')
    const meta = { url: p.url, words: s.split(/\s+/).filter(Boolean).length }
    return { ms: performance.now() - t, markdown: s, html: `<pre>${esc(s)}</pre>`, meta }
  }
  const o = { url: p.url, title, recallBias },
    { content, ...meta } = pagemarrow.extract(p.html, o),
    ms = performance.now() - t
  return { ms, markdown: content, html: pagemarrow.extract(p.html, { ...o, format: 'html' }).content, meta }
}
