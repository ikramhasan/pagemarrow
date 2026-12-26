//! Public API: bytes or str in, Markdown / HTML / text plus metadata out.
use crate::blocks::*;
use crate::dom::{Dom, Tag};
use crate::features;
use crate::meta::{self, Meta};
use crate::model::Model;
use crate::render::{self, Render};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Format {
    #[default]
    Markdown,
    Html,
    Text,
}
#[derive(Clone, Debug)]
pub struct Options {
    pub url: Option<String>,
    pub format: Format,
    pub links: bool,
    pub images: bool,
    /// false leaves out the heading that repeats the page title, which is in the metadata anyway
    pub title: bool,
    /// >0 keeps more, <0 keeps less; 0 is balanced
    pub recall_bias: f32,
}
impl Default for Options {
    fn default() -> Self {
        Options { url: None, format: Format::Markdown, links: true, images: true, title: true, recall_bias: 0.0 }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Extracted {
    pub content: String,
    pub meta: Meta,
    /// Mean model confidence over the selected words, 0..1
    pub confidence: f32,
    pub words: u32,
    /// Why the result may not be the real page: "challenge" (bot check or block page) or "needs_js" (client-rendered shell).
    pub warning: Option<&'static str>,
}

static MODEL: &[u8] = include_bytes!("../model/pagemarrow.bin");
pub fn model() -> &'static Model {
    static M: std::sync::OnceLock<Model> = std::sync::OnceLock::new();
    M.get_or_init(|| Model::parse(MODEL).expect("embedded model"))
}

/// Decode bytes using BOM, <meta charset> or UTF-8, whichever applies first.
pub fn decode(b: &[u8]) -> std::borrow::Cow<'_, str> {
    if let Some((e, _)) = encoding_rs::Encoding::for_bom(b) {
        return e.decode(b).0;
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return s.into();
    }
    let head = &b[..b.len().min(4096)];
    let l = head.to_ascii_lowercase();
    if let Some(k) = memchr::memmem::find(&l, b"charset=") {
        let v: Vec<u8> = l[k + 8..]
            .iter()
            .copied()
            .skip_while(|c| matches!(c, b'"' | b'\'' | b' '))
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            .collect();
        if let Some(e) = encoding_rs::Encoding::for_label(&v) {
            return e.decode(b).0;
        }
    }
    // mostly-UTF-8 pages with a few broken bytes stay UTF-8
    let s = String::from_utf8_lossy(b);
    if s.matches('\u{FFFD}').count() * 50 < b.iter().filter(|c| **c >= 128).count() {
        return s;
    }
    encoding_rs::WINDOWS_1252.decode(b).0
}
pub fn extract_bytes(b: &[u8], o: &Options) -> Extracted {
    extract(&decode(b), o)
}

/// Pick the set of blocks with the highest expected F1 given calibrated probabilities.
fn choose(p: &[f32], w: &[f32], bias: f32) -> Vec<bool> {
    let n = p.len();
    let mut o: Vec<u32> = (0..n as u32).collect();
    o.sort_unstable_by(|a, b| p[*b as usize].total_cmp(&p[*a as usize]));
    let tot: f32 = p.iter().zip(w).map(|(p, w)| p * w).sum();
    let beta = (1.0 + bias).clamp(0.3, 4.0);
    let beta = beta * beta;
    let (mut hit, mut sel, mut best, mut cut) = (0.0f32, 0.0f32, 0.0f32, 0);
    for (k, &i) in o.iter().enumerate() {
        let i = i as usize;
        hit += p[i] * w[i];
        sel += w[i];
        let f = (1.0 + beta) * hit / (sel + beta * tot + 1e-6);
        if f > best {
            best = f;
            cut = k + 1;
        }
    }
    let mut s = vec![false; n];
    for &i in &o[..cut] {
        s[i as usize] = true;
    }
    s
}
pub struct Analysis<'a> {
    pub dom: Dom<'a>,
    pub page: Page,
    pub meta: Meta,
    pub prob: Vec<f32>,
    pub keep: Vec<bool>,
}
pub fn analyse<'a>(html: &'a str, url: Option<&str>, bias: f32, m: &Model) -> Analysis<'a> {
    let dom = Dom::parse(html);
    let meta = meta::extract(&dom, url);
    let page = segment(&dom, &m.lex);
    let (mut prob, mut keep) = (Vec::new(), Vec::new());
    if !page.blocks.is_empty() {
        let (mut mx, cx) = features::build(&dom, &page, &meta, &m.need);
        let p1 = m.stage1.as_ref().unwrap().predict(&mx.cols, mx.n);
        let mut p1 = p1;
        peers(&page, &mut p1);
        prob = match &m.stage2 {
            Some(f) => {
                features::stack(&mut mx, &page, &cx, &p1);
                f.predict(&mx.cols, mx.n)
            }
            None => p1,
        };
        let w: Vec<f32> = page.blocks.iter().map(|b| b.s.words).collect();
        keep = choose(&prob, &w, bias);
        settle(&dom, &page, &prob, &mut keep);
        islands(&page, &prob, &mut keep);
        headings(&page, &prob, &mut keep);
        notes(&dom, &page, url.or(meta.url.as_deref()).unwrap_or(""), &mut keep);
    }
    Analysis { dom, page, meta, prob, keep }
}
/// Blocks with the same element path are items of one list, rows of one table, posts of one thread. Judge them together:
/// blend each block's log-odds with the average of its peers, so a list is kept or dropped as a whole.
fn peers(pg: &Page, p: &mut [f32]) {
    const A: f32 = 0.6;
    let lo = |p: f32| {
        let p = p.clamp(1e-4, 1.0 - 1e-4);
        (p / (1.0 - p)).ln()
    };
    let mut m: Map<u32, (f32, f32, u32)> = Map::default();
    let l: Vec<f32> = p.iter().map(|x| lo(*x)).collect();
    for (b, l) in pg.blocks.iter().zip(&l) {
        let w = (b.s.words + 1.0).sqrt();
        let e = m.entry(pg.bels[b.bel as usize].path).or_default();
        e.0 += l * w;
        e.1 += w;
        e.2 += 1;
    }
    for ((b, l), p) in pg.blocks.iter().zip(&l).zip(p.iter_mut()) {
        let e = m[&pg.bels[b.bel as usize].path];
        if e.2 >= 3 {
            let x = (1.0 - A) * l + A * e.0 / e.1;
            *p = 1.0 / (1.0 + (-x).exp());
        }
    }
}
/// Code samples and table cells look unlike prose, so they score low even in the middle of an article.
/// Keep them when the text around them was kept.
fn islands(pg: &Page, p: &[f32], keep: &mut [bool]) {
    let n = p.len();
    let bs = &pg.blocks;
    let which =
        |i: usize| bs[i].flags & (F_PRE | F_CODE) != 0 || matches!(pg.bels[bs[i].bel as usize].tag, Tag::Td | Tag::Th);
    if !(0..n).any(|i| !keep[i] && p[i] > 0.05 && which(i)) {
        return;
    }
    // a code block directly under a heading we keep is that section's content, even when nothing follows it (citations, install commands)
    for i in 1..n {
        if keep[i] || bs[i].flags & F_PRE == 0 || p[i] <= 0.2 || bs[i].flags & (F_HIDDEN | F_NAV | F_FOOTER) != 0 {
            continue;
        }
        let pre = |k: usize| bs[k].flags & F_PRE != 0;
        let mut h = i - 1;
        while h > 0 && pre(h) {
            h -= 1;
        }
        if keep[h] && bs[h].level > 0 {
            keep[i] = true;
        }
    }
    let (mut kw, mut tw, mut ow) = (vec![0.0f32; n + 1], vec![0.0f32; n + 1], vec![0.0f32; n + 1]);
    for i in 0..n {
        let w = bs[i].s.words;
        kw[i + 1] = kw[i] + if keep[i] { w } else { 0.0 };
        tw[i + 1] = tw[i] + w;
        ow[i + 1] = ow[i] + if !keep[i] && which(i) { w } else { 0.0 };
    }
    let (Some(first), Some(last)) = (keep.iter().position(|k| *k), keep.iter().rposition(|k| *k)) else { return };
    for i in first..last {
        if keep[i] || p[i] <= 0.05 || !which(i) {
            continue;
        }
        let mut e = pg.bels[bs[i].bel as usize].parent as usize;
        loop {
            let (a, b) = (pg.bels[e].b0 as usize, pg.bels[e].b1 as usize);
            let rest = tw[b] - tw[a] - (ow[b] - ow[a]);
            if rest >= 60.0 {
                keep[i] = kw[b] - kw[a] >= 0.6 * rest;
                break;
            }
            if e == 0 {
                break;
            }
            e = pg.bels[e].parent as usize;
        }
    }
}
/// A heading directly above kept text belongs to it; a heading whose section was dropped goes too.
fn headings(pg: &Page, p: &[f32], keep: &mut [bool]) {
    let n = p.len();
    let bs = &pg.blocks;
    let Some(first) = keep.iter().position(|k| *k) else { return };
    for i in (first + 1..n.saturating_sub(1)).rev() {
        if !keep[i]
            && bs[i].level > 1
            && p[i] > 0.05
            && keep[i + 1]
            && (bs[i + 1].level == 0 || bs[i + 1].level > bs[i].level)
        {
            keep[i] = true;
        }
    }
    let (mut h, mut t) = (0.0, 0.0);
    for i in 0..n {
        if keep[i] {
            t += bs[i].s.words;
            if bs[i].level > 0 {
                h += bs[i].s.words;
            }
        }
    }
    if h > 0.1 * t {
        return;
    } // a page of headlines
    let mut next: Option<usize> = None;
    for i in (0..n).rev() {
        if !keep[i] {
            continue;
        }
        if bs[i].level > 0 {
            let gap = next.unwrap_or(n) > i + 1;
            if gap && next.is_none_or(|j| bs[j].level > 0 && bs[j].level <= bs[i].level) {
                keep[i] = false;
                continue;
            }
        }
        next = Some(i);
    }
}
/// A footnote whose reference is in the content belongs to the content, wherever the page puts it.
fn notes(d: &Dom, pg: &Page, base: &str, keep: &mut [bool]) {
    let bs = &pg.blocks;
    let at = |i: usize| bs.partition_point(|b| b.n0 as usize <= i).checked_sub(1).filter(|&k| (bs[k].n1 as usize) > i);
    let r = render::find_notes(d, base, |i| at(i).is_some_and(|k| keep[k]));
    if r.is_empty() {
        return;
    }
    let have: f32 = bs.iter().zip(keep.iter()).filter(|x| *x.1).map(|x| x.0.s.words).sum();
    let mut add: Vec<usize> = Vec::new();
    for (_, t, _, _) in &r {
        let (t0, t1) = (*t as usize, d.nodes[*t as usize].end as usize);
        let mut k = bs.partition_point(|b| (b.n1 as usize) <= t0);
        while k < bs.len() && (bs[k].n0 as usize) < t1 {
            if !keep[k] {
                add.push(k);
            }
            k += 1;
        }
    }
    add.sort_unstable();
    add.dedup();
    // long reference lists that the model left out stay out
    if add.iter().map(|&k| bs[k].s.words).sum::<f32>() <= 0.5 * have {
        for k in add {
            keep[k] = true;
        }
    }
}
/// Structural clean-up of the raw decision: data tables and code stay whole.
fn settle(d: &Dom, pg: &Page, p: &[f32], keep: &mut [bool]) {
    for e in pg.bels.iter().filter(|e| e.tag == Tag::Table && e.b1 > e.b0 + 1) {
        let r = e.b0 as usize..e.b1 as usize;
        let k = r.clone().filter(|&i| keep[i]).count();
        if k == 0 || k == r.len() || !render::is_data_table(d, e.node as usize) {
            continue;
        }
        let (mut a, mut b) = (0.0, 0.0);
        for i in r.clone() {
            a += p[i] * pg.blocks[i].s.words;
            b += pg.blocks[i].s.words;
        }
        let v = a > 0.45 * b;
        for i in r {
            keep[i] = v;
        }
    }
}
pub fn extract(html: &str, o: &Options) -> Extracted {
    let mut r = run(html, o);
    if r.words < 80 {
        r.warning = suspicious(html, &r);
    }
    r
}
fn suspicious(html: &str, r: &Extracted) -> Option<&'static str> {
    let t = format!("{} {}", r.meta.title_raw, r.content.chars().take(600).collect::<String>()).to_lowercase();
    const C: &[&str] = &[
        "just a moment",
        "enable javascript and cookies",
        "verify you are human",
        "verifying you are human",
        "are you a robot",
        "not a robot",
        "captcha",
        "unusual traffic",
        "access denied",
        "attention required! | cloudflare",
        "checking your browser",
        "pardon our interruption",
        "request blocked",
        "security check",
        "you have been blocked",
        "403 forbidden",
    ];
    if C.iter().any(|c| t.contains(c)) || html.contains("/cdn-cgi/challenge-platform/h/") && r.words < 30 {
        return Some("challenge");
    }
    if t.contains("enable javascript")
        || t.contains("requires javascript")
        || (r.words < 15 && html.matches("<script").take(3).count() >= 2)
    {
        return Some("needs_js");
    }
    None
}
/// The heading that carries the page title: just above, or among the first of, the kept blocks.
fn title_block(a: &Analysis) -> Option<usize> {
    let t = a.meta.title.as_deref()?;
    let bs = &a.page.blocks;
    let k0 = a.keep.iter().position(|k| *k)?;
    let hit = |i: &usize| {
        matches!(bs[*i].level, 1 | 2)
            && bs[*i].flags & (F_HIDDEN | F_NAV | F_FOOTER | F_DIALOG) == 0
            && render::same_title(&block_text(&a.dom, &a.page, &bs[*i]), t)
    };
    let r = 0..(k0 + 12).min(bs.len()); // Wikipedia puts a hundred language links between title and text
    r.clone().rev().filter(|&i| bs[i].level == 1).find(hit).or_else(|| r.rev().find(hit))
}
fn run(html: &str, o: &Options) -> Extracted {
    let mut a = analyse(html, o.url.as_deref(), o.recall_bias, model());
    if let Some(k) = title_block(&a) {
        a.keep[k] = o.title;
    }
    let (mut wk, mut pk, mut wn) = (0.0f32, 0.0f32, 0u32);
    for (i, b) in a.page.blocks.iter().enumerate() {
        if a.keep[i] {
            wk += b.s.words;
            pk += b.s.words * a.prob[i];
            wn += b.s.runs;
        }
    }
    let mut r = Extracted { confidence: if wk > 0.0 { pk / wk } else { 0.0 }, words: wn, ..Default::default() };
    // Client-rendered shells: the text may exist only in structured data
    if let Some(b) = &a.meta.ld_body {
        let n = b.split_whitespace().count() as f32;
        if wk < 40.0 && n > 60.0 && n > wk * 3.0 {
            let h = if b.contains("</") || b.contains("&lt;") {
                crate::dom::decoded(b).into_owned()
            } else {
                String::new()
            };
            r.words = n as u32;
            r.content = if h.is_empty() {
                let t = b.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n\n");
                if o.format == Format::Html {
                    t.split("\n\n")
                        .map(|p| format!("<p>{}</p>\n", p.replace('&', "&amp;").replace('<', "&lt;")))
                        .collect()
                } else {
                    t + "\n"
                }
            } else {
                let d = Dom::parse(&h);
                let k: Vec<bool> = d.nodes.iter().map(|n| n.tag == Tag::Text).collect();
                if o.format == Format::Text {
                    text_all(&d)
                } else {
                    Render::new(&d, &k, "", o.format == Format::Html, o.links, false, &[]).run()
                }
            };
            r.meta = a.meta;
            return r;
        }
    }
    if wk == 0.0 {
        if let Some(t) = a.meta.description.clone().filter(|_| a.page.blocks.is_empty()) {
            r.words = t.split_whitespace().count() as u32;
            r.content = if o.format == Format::Html {
                format!("<p>{}</p>\n", t.replace('&', "&amp;").replace('<', "&lt;"))
            } else {
                t + "\n"
            };
        }
        r.meta = a.meta;
        return r;
    }
    if o.format == Format::Text {
        r.content = text(&a.dom, &a.page, &a.keep);
        r.meta = a.meta;
        return r;
    }
    let mask = leaves(&a, o.images);
    let mut base = o.url.clone().or(a.meta.url.clone()).unwrap_or_default();
    if let Some(b) = &a.meta.base {
        if let Some(j) = crate::url::join(&base, b) {
            base = j;
        }
    }
    r.content = Render::new(&a.dom, &mask, &base, o.format == Format::Html, o.links, o.images, &a.page.dead)
        .without(a.meta.title.clone().filter(|_| !o.title))
        .run();
    r.meta = a.meta;
    r
}
/// Mark kept text nodes, then decide which images and embeds travel with them.
fn leaves(a: &Analysis, images: bool) -> Vec<bool> {
    let (d, pg) = (&a.dom, &a.page);
    let n = d.nodes.len();
    let mut m = vec![false; n];
    for (b, _) in pg.blocks.iter().zip(&a.keep).filter(|x| *x.1) {
        let mut i = b.n0 as usize;
        while i < b.n1 as usize {
            if d.nodes[i].tag != Tag::Text {
                if let Some(e) = pg.dead_end(i) {
                    i = e;
                    continue;
                }
            }
            let t = d.nodes[i].tag;
            if matches!(t, Tag::Style | Tag::Select | Tag::Textarea | Tag::Object | Tag::Canvas) {
                i = d.nodes[i].end as usize;
                continue;
            }
            m[i] = matches!(t, Tag::Text | Tag::Math)
                || (t == Tag::Script)
                || (images && t == Tag::Img && !render::junk_img(d, i));
            i += 1;
        }
    }
    // math in its own element has no countable words of its own around it
    let first = a.keep.iter().position(|k| *k).unwrap_or(0);
    let last = a.keep.iter().rposition(|k| *k).unwrap_or(0);
    // up to the next piece of text that was dropped, so a formula that ends the page still counts as inside
    let (n0, n1) = (pg.blocks[first].n0 as usize, pg.blocks[last].n1 as usize);
    let n2 = pg.blocks.get(last + 1).map_or(n1, |b| (b.n0 as usize).max(n1)).max(if last + 1 == pg.blocks.len() {
        d.nodes[pg.bels[pg.blocks[last].bel as usize].node as usize].end as usize
    } else {
        0
    });
    // words kept / total per block element, for judging media by their surroundings
    let mut kw = vec![0.0f32; pg.blocks.len() + 1];
    let mut tw = kw.clone();
    for (i, b) in pg.blocks.iter().enumerate() {
        kw[i + 1] = kw[i] + if a.keep[i] { b.s.words } else { 0.0 };
        tw[i + 1] = tw[i] + b.s.words;
    }
    let mut e = 0usize; // innermost block element, maintained by scanning in preorder
    let mut stack = vec![0usize];
    let mut i = 1;
    while i < n {
        while d.nodes[pg.bels[*stack.last().unwrap()].node as usize].end as usize <= i {
            stack.pop();
        }
        if e + 1 < pg.bels.len() && pg.bels[e + 1].node as usize == i {
            e += 1;
            stack.push(e);
        }
        let t = d.nodes[i].tag;
        let want = match t {
            Tag::Img => images && !render::junk_img(d, i),
            Tag::Iframe => images && render::embed(d, i).is_some(),
            Tag::Math | Tag::Script => i > n0 && i < n1,
            // symbol-only cells ("—", "✓") are not blocks but belong to their table
            Tag::Text => {
                i > n0
                    && i < n1
                    && matches!(d.nodes[d.nodes[i].parent as usize].tag, Tag::Td | Tag::Th | Tag::Span | Tag::P)
                    && !d.text(i).trim().is_empty()
                    && stack.iter().rev().take(2).any(|&s| matches!(pg.bels[s].tag, Tag::Td | Tag::Th))
            }
            _ => {
                t != Tag::Text
                    && i > n0
                    && i < n2
                    && (render::tex_attr(d, i).is_some() || t == Tag::Custom && crate::math::is_mjx(d, i))
            }
        };
        if want && !m[i] {
            let mut ok = false;
            // climb to the first element with a meaningful amount of text and see whether we kept it
            for (up, &s) in stack.iter().rev().enumerate() {
                let el = &pg.bels[s];
                if el.own & (K_RELATED | K_SHARE | K_AD | K_AUTHOR | K_PROMO | K_COOKIE) != 0 && el.own & K_CONTENT == 0
                    || matches!(el.tag, Tag::Nav | Tag::Footer | Tag::Aside)
                {
                    break;
                }
                let (b0, b1) = (el.b0 as usize, el.b1 as usize);
                let (k, w) = (kw[b1] - kw[b0], tw[b1] - tw[b0]);
                if w < 12.0 && !(k > 0.0 && k == w) {
                    if up > 12 {
                        break;
                    }
                    continue;
                }
                ok = k >= 0.6 * w;
                // before the first / after the last kept block only a lead image is welcome
                if ok && !(n0..n1).contains(&i) {
                    let gap = if i < n0 { pg.blocks[..first].iter().filter(|b| b.n0 as usize > i).count() } else { 9 };
                    ok = gap <= 4;
                }
                break;
            }
            m[i] = ok;
            if ok && matches!(t, Tag::Script) {
                m[i] = true;
            }
        }
        i += 1;
    }
    m
}
fn text(d: &Dom, pg: &Page, keep: &[bool]) -> String {
    let mut o = String::new();
    let mut prev: Option<&Block> = None;
    for (b, _) in pg.blocks.iter().zip(keep).filter(|x| *x.1) {
        if let Some(p) = prev {
            let (x, y) = (&pg.bels[p.bel as usize], &pg.bels[b.bel as usize]);
            let cell = |e: &Bel| matches!(e.tag, Tag::Td | Tag::Th);
            o.push_str(if cell(x) && cell(y) && x.parent == y.parent {
                "\t"
            } else if (cell(x) && cell(y)) || (b.flags & F_LI != 0 && p.flags & F_LI != 0) {
                "\n"
            } else {
                "\n\n"
            });
        }
        let t = block_text(d, pg, b);
        if b.flags & F_PRE != 0 {
            o.push_str(t.trim_matches('\n'));
        } else {
            for (k, l) in t.split('\n').enumerate() {
                let mut f = k > 0;
                for w in l.split_whitespace() {
                    if f || !(o.is_empty() || o.ends_with(['\n', '\t', ' '])) {
                        o.push(' ');
                    }
                    f = false;
                    o.push_str(w);
                }
            }
        }
        prev = Some(b);
    }
    if !o.is_empty() {
        o.push('\n');
    }
    o
}
fn text_all(d: &Dom) -> String {
    let pg = segment(d, &crate::lex::Lexicon::default());
    let k = vec![true; pg.blocks.len()];
    text(d, &pg, &k)
}
impl Extracted {
    pub fn to_json(&self) -> serde_json::Value {
        let m = &self.meta;
        serde_json::json!({"content": self.content, "title": m.title, "author": m.author, "published": m.published, "modified": m.modified, "description": m.description, "site": m.site, "image": m.image, "url": m.url, "language": m.language, "type": m.ld_type, "confidence": self.confidence, "warning": self.warning, "words": self.words})
    }
}
