// PDF to Markdown. The file is untrusted, so it is parsed in a worker with limits on time and memory.
import { isMainThread, parentPort, Worker, workerData } from 'node:worker_threads'

const TIMEOUT = 20000,
  PAGES = 500

export function readPdf(body) {
  return new Promise((ok, no) => {
    const fail = (m) => no(Object.assign(new Error(m), { user: true }))
    const w = new Worker(new URL(import.meta.url), {
      workerData: new Uint8Array(body),
      resourceLimits: { maxOldGenerationSizeMb: 512 },
      stdout: true, // the parser prints warnings about odd files
      stderr: true,
    })
    const t = setTimeout(() => {
      w.terminate()
      fail('That PDF took too long to read.')
    }, TIMEOUT)
    w.once('message', (r) => {
      clearTimeout(t)
      w.terminate()
      r.error ? fail(r.error) : ok(r)
    })
    w.once('error', () => {
      clearTimeout(t)
      fail('That PDF could not be read.')
    })
  })
}

const size = (l) => Math.round(l.size * 2) / 2
/** Text runs of one page, in the order they were drawn, as lines. */
export function lines(items) {
  const out = []
  let l
  for (const i of items) {
    if (i.str === undefined) continue
    const [a, b, , d, x, y] = i.transform
    if (Math.abs(b) > Math.abs(a)) continue // sideways: stamps in the margin
    const s = Math.abs(d) || i.height
    if (!i.str.trim()) {
      if (l && i.str) l.gap = true
      continue
    }
    const end = x + i.width,
      back = i.dir === 'rtl',
      near = l && Math.abs(y - l.y) < 0.6 * Math.max(s, l.size),
      gap = near && (back ? l.x - end : x - l.end)
    if (near && gap > -2 * s) {
      if ((l.gap || gap > 0.15 * s) && !l.text.endsWith(' ') && !i.str.startsWith(' ')) l.text += ' '
      l.text += i.str
      l.x = Math.min(l.x, x)
      l.end = Math.max(l.end, end)
      // small raised text does not decide the size of its line
      if (i.str.length > l.main) [l.size, l.main, l.y] = [s, i.str.length, y]
    } else {
      l = { text: i.str, x, y, end, size: s, main: i.str.length }
      out.push(l)
    }
    l.gap = false
  }
  for (const l of out) l.text = l.text.replace(/_{5,}/g, ' ').replace(/\s+/g, ' ').trim()
  return out.filter((l) => l.text)
}
const plain = (s) => s.replace(/\d+/g, '0').toLowerCase()
/** Running heads, running feet and page numbers. */
function withoutEdges(pages) {
  const seen = new Map()
  const edges = pages.map((p) => {
    const by = [...p].sort((a, b) => b.y - a.y)
    return new Set([...by.slice(0, 2), ...by.slice(-2)])
  })
  for (const e of edges) for (const t of new Set([...e].map((l) => plain(l.text)))) seen.set(t, (seen.get(t) || 0) + 1)
  const often = Math.max(3, pages.length * 0.4)
  return pages.map((p, k) =>
    p.filter((l) => !edges[k].has(l) || !(seen.get(plain(l.text)) >= often || /^[-–\s]*\d{1,4}[-–\s]*$/.test(l.text))),
  )
}
const BULLET = /^[•●▪■◦‣∙·○*–—-]\s+(?=\S)/,
  NUMBER = /^(\d{1,2}|[a-z])[.)]\s+(?=\S)/
/** Lines of all pages as headings, list items and paragraphs. */
export function blocks(raw) {
  const pages = withoutEdges(raw),
    all = pages.flat()
  if (!all.length) return []
  // body text: the size that, with everything smaller, makes up most of the document
  const chars = new Map()
  for (const l of all) chars.set(size(l), (chars.get(size(l)) || 0) + l.text.length)
  const total = all.reduce((n, l) => n + l.text.length, 0)
  let sum = 0,
    body
  for (const [z, n] of [...chars].sort((a, b) => a[0] - b[0])) {
    body = z
    sum += n
    if (sum >= 0.6 * total) break
  }
  const pitch = []
  for (const p of pages)
    for (let i = 1; i < p.length; i++) {
      const g = p[i - 1].y - p[i].y
      if (size(p[i]) === body && size(p[i - 1]) === body && g > 0 && g < 3 * body) pitch.push(g)
    }
  pitch.sort((a, b) => a - b)
  const step = pitch[pitch.length >> 1] || 1.2 * body
  // sizes within a tenth of each other are one level
  const big = []
  for (const x of [...chars.keys()].sort((a, b) => b - a)) if (x >= 1.15 * body && !(x > 0.9 * big.at(-1))) big.push(x)
  const out = []
  for (const p of pages) {
    let prev
    // widest line that starts at each left edge
    const column = new Map()
    for (const l of p) column.set(Math.round(l.x), Math.max(column.get(Math.round(l.x)) || 0, l.end - l.x))
    for (const l of p) {
      const s = size(l),
        level = s >= 1.15 * body ? Math.min(big.findIndex((x) => s > 0.9 * x) + 1, 4) : 0,
        last = out.at(-1),
        item = BULLET.test(l.text) || NUMBER.test(l.text),
        gap = prev ? prev.y - l.y : undefined
      let join = last && !item && last.level === level && !(level && last.text.length > 200)
      if (join && prev) {
        const wide = prev.end - prev.x
        join =
          gap > 0
            ? gap < 1.45 * Math.max(level ? 1.3 * s : step, 1.05 * s)
            : // the next column carries on in the middle of a sentence
              !level && !/[.!?:;”"]$/.test(prev.text)
        // a line that stops well before the margin is the last of its paragraph, or an entry of a list
        if (join && !level && wide < (/[.!?:]$/.test(prev.text) ? 0.8 : 0.6) * column.get(Math.round(prev.x)))
          join = false
      } else if (join) join = !level && /^[a-z(]/.test(l.text) && !/[.!?:]$/.test(last.text)
      if (join) {
        last.text =
          /[a-zà-ÿ]-$/.test(last.text) && /^[a-zà-ÿ]/.test(l.text)
            ? last.text.slice(0, -1) + l.text
            : last.text + ' ' + l.text
      } else out.push({ level, item: !level && item, text: l.text })
      prev = l
    }
  }
  // a "heading" as long as a paragraph is just large print
  for (const b of out) if (b.level && b.text.length > 250) b.level = 0
  return out
}
const clean = (s) => s.replace(/[\\`*_<[\]]/g, '\\$&')
export function markdown(bs) {
  let o = '',
    was
  for (const b of bs) {
    const t = b.level
      ? '#'.repeat(b.level) + ' ' + clean(b.text)
      : BULLET.test(b.text)
        ? '- ' + clean(b.text.replace(BULLET, ''))
        : clean(b.text).replace(/^([#>+-])/, '\\$1')
    o += (o && (b.item && was?.item ? '\n' : '\n\n')) + t
    was = b
  }
  return o && o + '\n'
}

async function parse(data) {
  const { getDocumentProxy } = await import('unpdf')
  let d
  try {
    d = await getDocumentProxy(data, { isEvalSupported: false, verbosity: 0 })
  } catch (e) {
    return { error: e.name === 'PasswordException' ? 'That PDF needs a password.' : 'That PDF could not be read.' }
  }
  const pages = []
  for (let i = 1; i <= Math.min(d.numPages, PAGES); i++) {
    const p = await d.getPage(i)
    pages.push(lines((await p.getTextContent()).items))
    p.cleanup()
  }
  const info = (await d.getMetadata().catch(() => null))?.info || {},
    bs = blocks(pages),
    named = String(info.Title || '').trim()
  const bad =
    !/\p{L}.*\s.*\p{L}/u.test(named) ||
    /^(untitled|microsoft word|slide 1|.*\.(docx?|pdf|indd|qxd|tex|pptx?)$)/i.test(named)
  const text = bs.map((b) => b.text).join('')
  // fonts without a map from shapes to letters come out as private or missing characters
  const lost = text.match(/[\p{Co}\p{Cn}\p{Cc}\uFFFD]/gu)?.length || 0
  const words = bs.reduce((n, b) => n + b.text.split(/\s+/).length, 0)
  return {
    blocks: bs,
    pages: d.numPages,
    words,
    title: (bad ? bs.find((b) => b.level && /\p{L}{3}/u.test(b.text))?.text : named) || undefined,
    author: String(info.Author || '').trim() || undefined,
    // pictures of pages, without text behind them
    warning:
      words < 5 * Math.min(d.numPages, PAGES)
        ? 'scanned'
        : lost > 0.1 * text.length
          ? 'garbled'
          : d.numPages > PAGES
            ? 'cut'
            : undefined,
  }
}
if (!isMainThread && workerData instanceof Uint8Array) parentPort.postMessage(await parse(workerData))
