const $ = (i) => document.getElementById(i)
const LINKS = [
  'https://en.wikipedia.org/wiki/Special:Random',
  'https://news.ycombinator.com/',
  'https://paulgraham.com/greatwork.html',
  'https://react.dev/reference/react/useState',
  'https://docs.python.org/3/library/asyncio-task.html',
  'https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html',
  'https://arxiv.org/html/1706.03762v7',
  'https://www.bbc.com/news',
  'https://github.com/kepano/defuddle',
  'https://stackoverflow.com/questions/11227809/why-is-processing-a-sorted-array-faster-than-processing-an-unsorted-array',
  'https://developer.mozilla.org/en-US/docs/Web/CSS/grid',
  'https://zh.wikipedia.org/wiki/Special:Random',
  'https://store.steampowered.com/app/105600/Terraria/',
  'https://simonwillison.net/',
  'https://www.theverge.com/',
]
const WARN = {
  challenge: 'This site answered with a bot check, so this is probably not the real page.',
  needs_js: 'This page is built by JavaScript in the browser, so there was little or nothing to extract.',
  scanned: 'This PDF is made of pictures of pages, so there was little or no text to read.',
  garbled: 'The fonts in this PDF do not say which letters they draw, so the text is unreadable.',
  cut: 'This PDF is very long. Only the first 500 pages were read.',
}
const ms = (x) => (x < 10 ? x.toFixed(2) + ' ms' : Math.round(x).toLocaleString() + ' ms'),
  el = (t, p = {}, ...c) => {
    const e = Object.assign(document.createElement(t), p)
    e.append(...c)
    return e
  }
let data,
  view = 'preview',
  job = 0,
  ctl
const words = (s) => s.split(/\s+/).filter(Boolean).length
const DOC = (b) =>
  `<!doctype html><meta charset=utf-8><base target=_blank><meta name=referrer content=no-referrer><style>:root{color-scheme:light dark}body{margin:0;padding:20px 24px;font:16px/1.65 system-ui,sans-serif;overflow-wrap:break-word}img{max-width:100%;height:auto}pre{overflow:auto;padding:12px;border-radius:6px;background:light-dark(#f3f3f2,#262626)}code{font:.9em ui-monospace,monospace}table{border-collapse:collapse;display:block;overflow:auto}td,th{border:1px solid light-dark(#ccc,#444);padding:4px 10px;text-align:left}blockquote{margin-left:0;padding-left:16px;border-left:3px solid light-dark(#ccc,#444)}a{color:light-dark(#0b57d0,#8ab4f8)}h1,h2,h3{line-height:1.25}</style>${b}`
function pane(name, r) {
  const p = el('section')
  if (r.error) {
    p.append(el('p', { textContent: r.error }))
    return p
  }
  const text = view === 'html' ? r.html : r.markdown,
    copy = el('button', { className: 'plain', textContent: 'Copy', type: 'button' })
  copy.onclick = async () => {
    let ok = false
    try {
      await navigator.clipboard.writeText(text)
      ok = true
    } catch {
      const t = el('textarea', { value: text })
      document.body.append(t)
      t.select()
      ok = document.execCommand('copy')
      t.remove()
    }
    copy.textContent = ok ? 'Copied' : 'Copy failed'
    setTimeout(() => (copy.textContent = 'Copy'), 1500)
  }
  p.append(
    el(
      'div',
      { className: 'head' },
      el('b', { textContent: name }),
      el('span', { textContent: `${ms(r.ms)}, ${words(r.markdown).toLocaleString()} words` }),
      copy,
    ),
  )
  if (view === 'preview') {
    const f = el('iframe', { title: `${name} preview`, srcdoc: DOC(r.html) })
    f.setAttribute('sandbox', 'allow-popups allow-popups-to-escape-sandbox')
    p.append(f)
  } else p.append(el('pre', { textContent: text || '(empty)', tabIndex: 0 }))
  return p
}
function draw() {
  for (const b of $('tabs').children) b.setAttribute('aria-selected', b.dataset.v === view)
  const two = !!data.defuddle && view !== 'details'
  $('panes').className = two ? 'two' : ''
  $('panes').replaceChildren()
  if (view === 'details') {
    const m = data.pagemarrow.meta,
      rows = {
        Title: m.title,
        Author: m.author,
        Published: m.published,
        Modified: m.modified,
        Site: m.site,
        Language: m.language,
        Type: m.type,
        Description: m.description,
        Image: m.image,
        Confidence: Math.round(m.confidence * 100) + '%',
        Words: m.words.toLocaleString(),
        'Page size': Math.round(data.bytes / 1024).toLocaleString() + ' KB',
        'HTTP status': data.status,
        'Download time': ms(data.fetchMs),
        'Extraction time': ms(data.pagemarrow.ms),
        'Final link': data.url,
      }
    $('panes').append(
      el(
        'dl',
        {},
        ...Object.entries(rows)
          .filter((r) => r[1] != null && r[1] !== '')
          .flatMap(([k, v]) => [el('dt', { textContent: k }), el('dd', { textContent: v })]),
      ),
    )
  } else {
    $('panes').append(pane('pagemarrow', data.pagemarrow))
    if (two) $('panes').append(pane('Defuddle', data.defuddle))
  }
}
async function go(push = true) {
  const url = $('u').value.trim()
  if (!url) return
  const me = ++job
  ctl?.abort()
  ctl = new AbortController()
  $('go').disabled = true
  $('msg').className = ''
  $('msg').textContent = 'Fetching the page…'
  $('out').hidden = true
  const q = new URLSearchParams({ url })
  if (!$('title').checked) q.set('title', '0')
  if ($('compare').checked) q.set('compare', '1')
  if (push) history.pushState(null, '', '/?' + q)
  try {
    const r = await fetch('/api/extract?' + q, { signal: ctl.signal }),
      j = await r.json()
    if (me !== job) return
    if (!r.ok) throw new Error(j.error)
    data = j
    $('msg').textContent = ''
    $('src').href = j.url
    const w =
      WARN[j.pagemarrow.meta.warning] ||
      (j.status >= 400 ? `The site answered with error ${j.status}, so this may not be the page you wanted.` : '')
    $('warn').hidden = !w
    $('warn').textContent = w
    $('out').hidden = false
    draw()
  } catch (e) {
    if (me === job) {
      $('msg').className = 'err'
      $('msg').textContent = e instanceof TypeError ? 'Could not reach the test server.' : e.message
    }
  } finally {
    if (me === job) $('go').disabled = false
  }
}
$('f').onsubmit = (e) => {
  e.preventDefault()
  go()
}
$('rand').onclick = () => {
  let l
  do l = LINKS[(Math.random() * LINKS.length) | 0]
  while (l === $('u').value)
  $('u').value = l
  go()
}
$('tabs').onclick = (e) => {
  if (e.target.dataset.v) {
    view = e.target.dataset.v
    draw()
  }
}
for (const i of ['title', 'compare'])
  $(i).onchange = () => {
    if (data) go()
  }
function fromUrl() {
  const q = new URLSearchParams(location.search)
  $('u').value = q.get('url') || ''
  $('title').checked = q.get('title') !== '0'
  $('compare').checked = q.get('compare') === '1'
  if (q.get('url')) go(false)
  else {
    job++
    ctl?.abort()
    data = null
    $('out').hidden = true
    $('msg').textContent = ''
    $('go').disabled = false
  }
}
addEventListener('popstate', fromUrl)
fromUrl()
