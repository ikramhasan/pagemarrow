import assert from 'node:assert/strict'
import test from 'node:test'
import { article, fromApi, summary, thread, xml } from './api.mjs'

test('XML with odd nesting does not break the reader', () => {
  const r = xml('<?xml version="1.0"?><!-- x --><a b="1 &amp; 2">one <b/>two</c><![CDATA[<3]]> &#65;&#x110000;</a></a>')
  assert.equal(r.kids[0].kids.filter((k) => typeof k === 'string').join(''), 'one two<3 A')
  assert.doesNotThrow(() => article('<article><front><article-meta></b>'))
  assert.equal(article('nothing'), undefined)
})

test('a journal article becomes a page', () => {
  const h = article(`<article><front><journal-meta><journal-title>J</journal-title></journal-meta><article-meta>
<title-group><article-title>Fish &amp; <italic>rivers</italic></article-title></title-group>
<contrib-group><contrib contrib-type="author"><name><surname>Writer</surname><given-names>Ann</given-names></name></contrib></contrib-group>
<abstract><p>In short.</p></abstract></article-meta></front>
<body><sec><title>Methods</title><p>We <bold>counted</bold> &lt;all&gt;.</p><sec><title>Sites</title><list list-type="order"><list-item><p>North</p></list-item></list></sec>
<table-wrap><label>Table 1</label><caption><p>Counts</p></caption><table><tr><td colspan="2">12</td></tr></table></table-wrap></sec></body>
<back><ref-list><title>References</title><ref><label>1</label><mixed-citation>Older work.</mixed-citation></ref></ref-list></back></article>`)
  for (const x of [
    '<h1>Fish &amp; rivers</h1>',
    'content="Ann Writer"',
    '<h2>Abstract</h2><p>In short.</p>',
    '<h2>Methods</h2><p>We <strong>counted</strong> &lt;all>.</p>',
    '<h3>Sites</h3><ol><li><p>North</p></li></ol>',
    '<strong>Table 1. Counts</strong>',
    '<td colspan="2">12</td>',
    '<h2>References</h2><ol><li>Older work.</li></ol>',
  ])
    assert.ok(h.includes(x), `${x}\n${h}`)
})

test('abstracts and question threads become pages', () => {
  const h = summary(
    '<x><PubmedArticle><ArticleTitle>T.</ArticleTitle><AbstractText Label="AIM">Why.</AbstractText></PubmedArticle></x>',
  )
  assert.ok(h.includes('<h2>Aim</h2><p>Why.</p>'), h)
  const t = thread({ title: 'A &amp; B?', body: '<p>q</p>' }, [
    { score: 3, is_accepted: true, body: '<p>a</p>', owner: { display_name: 'N' } },
  ])
  assert.ok(t.includes('<h1>A &amp; B?</h1><p>q</p><h2>Answer by N (score 3, accepted)</h2><p>a</p>'), t)
})

test('only known addresses are looked up', async (t) => {
  const asked = []
  t.mock.method(globalThis, 'fetch', async (u) => {
    asked.push(u)
    return new Response('{"items":[]}')
  })
  for (const u of [
    'https://example.com/questions/1',
    'https://stackoverflow.com/users/1',
    'https://evilstackoverflow.com/questions/1',
    'https://www.ncbi.nlm.nih.gov/books/NBK1',
    'https://notncbi.nlm.nih.gov/articles/PMC1',
  ])
    assert.equal(await fromApi(u), undefined, u)
  assert.equal(asked.length, 0)
  await fromApi('https://math.stackexchange.com/questions/12/x')
  assert.ok(asked[0].includes('questions/12?site=math.stackexchange.com'), asked[0])
})
