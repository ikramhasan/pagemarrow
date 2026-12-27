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

test('Redis documentation JSON becomes a complete page', async () => {
  const request = async () =>
    new Response(
      JSON.stringify({
        title: 'Redis Streams',
        summary: 'Introduction to Redis streams.',
        url: 'https://redis.io/docs/latest/develop/data-types/streams/',
        sections: [
          { id: 'overview', title: 'Overview', text: 'Streams store an ordered sequence of entries for consumers.' },
          {
            id: 'usage',
            title: 'Usage',
            text: 'Add an entry and then read it from a consumer group. [code example]',
          },
        ],
        examples: [{ section_id: 'usage', language: 'redis', code: 'XADD events * field value' }],
      }),
    )
  const r = await fromApi('https://redis.io/docs/latest/develop/data-types/streams/index.json', request)
  assert.equal(r.via, 'redis.io JSON')
  assert.match(r.html, /<h1>Redis Streams<\/h1>/)
  assert.match(r.html, /<h2>Overview<\/h2><p>Streams store an ordered sequence/)
  assert.match(r.html, /<pre><code class="language-redis">XADD events \* field value<\/code><\/pre>/)
})

test('Terraform Registry pages use its public module API', async () => {
  const asked = []
  const request = async (u) => {
    asked.push(u)
    return new Response(
      JSON.stringify({
        modules: [
          {
            namespace: 'terraform-aws-modules',
            name: 'vpc',
            provider: 'aws',
            version: '6.9.0',
            description: 'Create AWS VPC resources safely.',
            source: 'https://github.com/terraform-aws-modules/terraform-aws-vpc',
            downloads: 247097668,
          },
        ],
      }),
    )
  }
  const all = await fromApi('https://registry.terraform.io/browse/modules', request)
  assert.ok(asked[0].endsWith('/v1/modules'))
  assert.match(all.html, /Terraform Registry modules/)
  assert.match(all.html, /terraform-aws-modules\/vpc.*Create AWS VPC resources safely/s)
  assert.equal(all.via, 'registry.terraform.io API')

  const one = await fromApi('https://registry.terraform.io/namespaces/terraform-aws-modules', request)
  assert.ok(asked[1].includes('namespace=terraform-aws-modules'))
  assert.match(one.html, /terraform-aws-modules modules/)
})

test('blocked DOI pages use substantive abstracts from open metadata APIs', async () => {
  const asked = []
  const request = async (u) => {
    asked.push(u)
    if (u.includes('crossref'))
      return new Response(
        JSON.stringify({
          message: {
            title: ['Accurate protein structures'],
            author: [{ given: 'Ann', family: 'Writer' }],
            published: { 'date-parts': [[2021]] },
          },
        }),
      )
    const words =
      'A public abstract describing the method, evidence, evaluation, limitations, and results in enough detail for a reader to understand the paper without relying on a client rendered publisher page. The researchers compare several protein structures, measure prediction quality across difficult targets, explain the model architecture, and report where the approach still fails before describing future work.'
    const inverted = {}
    words.split(' ').forEach((word, i) => {
      if (!inverted[word]) inverted[word] = []
      inverted[word].push(i)
    })
    return new Response(
      JSON.stringify({
        title: 'Accurate protein structures',
        publication_year: 2021,
        authorships: [{ author: { display_name: 'Ann Writer' } }],
        abstract_inverted_index: inverted,
      }),
    )
  }
  const r = await fromApi('https://www.nature.com/articles/s41586-021-03819-2', request)
  assert.ok(asked.some((u) => u.includes(encodeURIComponent('10.1038/s41586-021-03819-2'))))
  assert.match(r.html, /<h1>Accurate protein structures<\/h1>/)
  assert.match(r.html, /researchers compare several protein structures/)
  assert.equal(r.via, 'api.openalex.org')
})

test('a useful metadata provider wins without waiting for a stalled peer', async () => {
  const words = Array.from({ length: 60 }, (_, i) => `word${i}`)
  const inverted = Object.fromEntries(words.map((word, i) => [word, [i]]))
  let cancelled = false
  const request = async (u, { signal } = {}) => {
    if (!u.includes('crossref'))
      return new Response(JSON.stringify({ title: 'Fast abstract', abstract_inverted_index: inverted }))
    return new Promise((_, no) => {
      signal?.addEventListener(
        'abort',
        () => {
          cancelled = true
          no(signal.reason)
        },
        { once: true },
      )
    })
  }
  const r = await Promise.race([
    fromApi('https://www.nature.com/articles/s41586-021-03819-2', request),
    new Promise((_, no) => setTimeout(() => no(new Error('metadata fallback stalled')), 100)),
  ])
  assert.equal(r.via, 'api.openalex.org')
  assert.equal(cancelled, true)
})

test('malformed abstract positions cannot discard a valid provider result', async () => {
  const abstract = Array.from({ length: 60 }, (_, i) => `word${i}`).join(' ')
  const request = async (u) =>
    new Response(
      JSON.stringify(
        u.includes('crossref')
          ? { message: { title: ['Safe abstract'], abstract } }
          : { title: 'Broken abstract', abstract_inverted_index: { bad: 1_000_000_000 } },
      ),
    )
  const r = await fromApi('https://link.springer.com/article/10.1007/example', request)
  assert.equal(r.via, 'api.crossref.org')
})

test('Nature representation suffixes are removed from DOI lookups', async () => {
  const asked = []
  const request = async (u) => {
    asked.push(u)
    return new Response(JSON.stringify(u.includes('crossref') ? { message: {} } : {}))
  }
  await fromApi('https://nature.com/articles/s41598-026-49171-1_reference.pdf', request)
  assert.ok(
    asked.every((u) => {
      const decoded = decodeURIComponent(u)
      return decoded.includes('10.1038/s41598-026-49171-1') && !decoded.includes('_reference')
    }),
    asked,
  )
})

test('open metadata without an abstract is not substituted for a page', async () => {
  const request = async (u) =>
    new Response(
      JSON.stringify(u.includes('crossref') ? { message: { title: ['Only a title'] } } : { title: 'Only a title' }),
    )
  assert.equal(await fromApi('https://link.springer.com/article/10.1007/example', request), undefined)
})

test('only known addresses are looked up', async () => {
  const asked = []
  const request = async (u) => {
    asked.push(u)
    return new Response('{"items":[]}')
  }
  for (const u of [
    'https://example.com/questions/1',
    'https://stackoverflow.com/users/1',
    'https://evilstackoverflow.com/questions/1',
    'https://www.ncbi.nlm.nih.gov/books/NBK1',
    'https://notncbi.nlm.nih.gov/articles/PMC1',
  ])
    assert.equal(await fromApi(u, request), undefined, u)
  assert.equal(asked.length, 0)
  await fromApi('https://math.stackexchange.com/questions/12/x', request)
  assert.ok(asked[0].includes('questions/12?site=math.stackexchange.com'), asked[0])
})
