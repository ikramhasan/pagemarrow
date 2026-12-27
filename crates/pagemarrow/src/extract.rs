//! Public API: bytes or str in, Markdown / HTML / text plus metadata out.
use crate::blocks::*;
use crate::dom::{Attr, Dom, Tag};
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
    /// Why the result may not be the real page: "challenge" (bot check or block page) or "needs_js" (client-rendered shell, or only the beginning of its text).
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
    /// Elements that hold source code, one element per line, and their number of lines
    pub listings: Vec<(usize, usize)>,
}
pub fn analyse<'a>(html: &'a str, url: Option<&str>, bias: f32, m: &Model) -> Analysis<'a> {
    let dom = Dom::parse(html);
    let meta = meta::extract(&dom, url);
    let page = segment(&dom, &m.lex);
    let (mut prob, mut keep, mut lists) = (Vec::new(), Vec::new(), Vec::new());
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
        data(&dom, &page, &mut prob, &mut keep);
        settle(&dom, &page, &prob, &mut keep);
        islands(&page, &prob, &mut keep);
        level(&page, &prob, &mut keep);
        terms(&page, &mut keep);
        paragraphs(&page, &prob, &mut keep);
        introduced(&dom, &page, &prob, &mut keep);
        labels(&page, &prob, &mut keep);
        questions(&dom, &page, &prob, &mut keep);
        answers(&dom, &page, &prob, &mut keep);
        captions(&dom, &page, &prob, &mut keep);
        lists = listings(&dom, &page, &mut keep);
        copies(&dom, &page, &mut keep);
        headings(&page, &prob, &mut keep);
        notes(&dom, &page, url.or(meta.url.as_deref()).unwrap_or(""), &mut keep);
    }
    Analysis { dom, page, meta, prob, keep, listings: lists }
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
/// Lists whose items all score at the cut-off lose some of them at random, and definitions lose their terms.
/// Where a good part of a list was kept and the rest scores nearly the same, keep all of it.
fn level(pg: &Page, p: &[f32], keep: &mut [bool]) {
    let bs = &pg.blocks;
    // definition lists with the same element path are one, such as the facts under each entry of a review
    let mut m: Map<(u32, Tag), Vec<usize>> = Map::default();
    for e in pg.bels.iter().filter(|e| matches!(e.tag, Tag::Dl | Tag::Ul | Tag::Ol) && e.b1 > e.b0 + 1) {
        let k = if e.tag == Tag::Dl { e.path } else { e.node };
        m.entry((k, e.tag)).or_default().extend(e.b0 as usize..e.b1 as usize);
    }
    let mut add = Vec::new();
    for ((_, tag), r) in m {
        let sum = |f: &dyn Fn(usize) -> f32| r.iter().map(|&i| f(i)).sum::<f32>();
        let all = sum(&|i| bs[i].s.words);
        let kept = sum(&|i| keep[i] as u8 as f32 * bs[i].s.words);
        if kept == all || kept < 0.25 * all || r.iter().any(|&i| bs[i].flags & (NOT | K_NAV) != 0) {
            continue;
        }
        // a list of links is a menu, unless each is as long as a citation
        if sum(&|i| bs[i].s.link_words) > 0.5 * all && sum(&|i| bs[i].s.stops as f32) < 2.0 * r.len() as f32 {
            continue;
        }
        let cut = r.iter().filter(|&&i| keep[i]).map(|&i| p[i]).fold(1.0, f32::min);
        // terms score lower than what they define
        let near = if tag == Tag::Dl { 0.12 } else { 0.06 };
        if r.iter().all(|&i| p[i] >= cut - near) {
            add.extend(r);
        }
    }
    add.into_iter().for_each(|i| keep[i] = true);
}
/// A definition says little without its term, however low that scores.
fn terms(pg: &Page, keep: &mut [bool]) {
    for t in pg.bels.iter().filter(|e| e.tag == Tag::Dt && e.b1 == e.b0 + 1) {
        let (a, b) = (t.b0 as usize, t.b1 as usize);
        if keep[a] || keep.get(b) != Some(&true) || pg.blocks[a].flags & NOT != 0 {
            continue;
        }
        let mut e = pg.blocks[b].bel as usize;
        while e != 0 && !matches!(pg.bels[e].tag, Tag::Dd | Tag::Dt | Tag::Dl) {
            e = pg.bels[e].parent as usize;
        }
        keep[a] = pg.bels[e].tag == Tag::Dd;
    }
}
/// Menus, forms and the like: structural rules never add text from these.
const OUT: u64 = F_HIDDEN | F_NAV | F_FOOTER | F_ASIDE | F_DIALOG;
const NOT: u64 = OUT | F_FORM | K_COMMENT | K_RELATED | K_AD | K_AUTHOR | K_PROMO | K_COOKIE | K_SHARE | K_MODAL;
/// Settings and state left in the page as text: blocks that are nothing but a JSON object or a list of them,
/// and bare values beside them. Code and paragraphs may show JSON to the reader and are left alone, as are pages of mostly data.
fn data(d: &Dom, pg: &Page, p: &mut [f32], keep: &mut [bool]) {
    let bs = &pg.blocks;
    let el = |i: usize| &pg.bels[bs[i].bel as usize];
    let json = |i: usize| {
        let first = (bs[i].n0 as usize..bs[i].n1 as usize).filter(|&j| d.nodes[j].tag == Tag::Text);
        if bs[i].flags & (F_PRE | F_CODE | K_CODE | F_TABLE) != 0
            || !matches!(el(i).tag, Tag::Div | Tag::Section | Tag::Form)
            || !first.map(|j| d.text(j).trim_start()).find(|t| !t.is_empty()).is_some_and(|t| t.starts_with(['{', '[']))
        {
            return false;
        }
        match serde_json::from_str(&block_text(d, pg, &bs[i])) {
            Ok(serde_json::Value::Object(o)) => !o.is_empty(),
            Ok(serde_json::Value::Array(a)) => a.first().is_some_and(|x| x.is_object()),
            _ => false,
        }
    };
    let mut out: Vec<usize> = (0..bs.len()).filter(|&i| json(i)).collect();
    if out.is_empty() {
        return;
    }
    let at: Map<(u32, u32), ()> = out.iter().map(|&i| ((el(i).parent, el(i).path), ())).collect();
    let bare = |i: usize| {
        let t = block_text(d, pg, &bs[i]);
        matches!(t.trim(), "true" | "false" | "null") || t.trim().parse::<f64>().is_ok()
    };
    out.extend((0..bs.len()).filter(|&i| bs[i].s.runs == 1 && at.contains_key(&(el(i).parent, el(i).path)) && bare(i)));
    let sum = |r: &mut dyn Iterator<Item = usize>| r.filter(|&i| keep[i]).map(|i| bs[i].s.words).sum::<f32>();
    if 2.0 * sum(&mut out.iter().copied()) > sum(&mut (0..bs.len())) {
        return;
    }
    // no later rule brings them back
    out.into_iter().for_each(|i| (p[i], keep[i]) = (0.0, false));
}
/// A long article whose scores all sit at the cut-off loses paragraphs at random. Where some of a run of sibling
/// paragraphs were kept, keep the rest of the run, as long as kept text comes before and after.
fn paragraphs(pg: &Page, p: &[f32], keep: &mut [bool]) {
    let bs = &pg.blocks;
    let run = |i: usize| (pg.bels[bs[i].bel as usize].parent, pg.bels[bs[i].bel as usize].path);
    let is_p = |i: usize| pg.bels[bs[i].bel as usize].tag == Tag::P;
    let (Some(first), Some(last)) = (keep.iter().position(|k| *k), keep.iter().rposition(|k| *k)) else { return };
    let mut add: Vec<usize> = (first..last)
        .filter(|&i| {
            let s = &bs[i].s;
            !keep[i]
                && p[i] >= 0.1
                && is_p(i)
                && bs[i].flags & NOT == 0
                && s.words >= 20.0
                && s.stops > 0
                && s.link_words <= 0.3 * s.words
                && s.button_words == 0.0
        })
        .collect();
    if add.is_empty() {
        return;
    }
    let mut runs: Map<(u32, u32), u32> = Map::default();
    let mut have: Map<u32, ()> = Map::default();
    let mut kept = vec![0u32; keep.len() + 1];
    (0..keep.len()).for_each(|i| kept[i + 1] = kept[i] + keep[i] as u32);
    for i in (first..=last).filter(|&i| keep[i] && is_p(i)) {
        *runs.entry(run(i)).or_default() += 1;
        have.insert(bs[i].s.text_hash, ());
    }
    add.retain(|&i| {
        let e = &pg.bels[run(i).0 as usize];
        runs.get(&run(i)).is_some_and(|&n| n >= 3)
            && kept[e.b0 as usize] < kept[i]
            && kept[i] < kept[e.b1 as usize]
            // the same text again, for another screen size
            && have.insert(bs[i].s.text_hash, ()).is_none()
    });
    add.into_iter().for_each(|i| keep[i] = true);
}
/// "The steps are as follows:" promises a list. Keep the list when that line was kept.
fn introduced(d: &Dom, pg: &Page, p: &[f32], keep: &mut [bool]) {
    let bs = &pg.blocks;
    for e in pg.bels.iter().filter(|e| matches!(e.tag, Tag::Ul | Tag::Ol) && e.b0 > 0 && e.b1 > e.b0) {
        let (a, r) = (e.b0 as usize - 1, e.b0 as usize..e.b1 as usize);
        let up = &pg.bels[e.parent as usize];
        if !keep[a]
            || bs[a].level > 0
            || (up.b0 as usize) > a
            || r.clone().all(|i| keep[i])
            || r.clone().any(|i| bs[i].flags & (OUT | F_FORM) != 0)
            || !block_text(d, pg, &bs[a]).trim_end().ends_with([':', '：'])
        {
            continue;
        }
        let (mut w, mut l, mut x) = (0.0, 0.0, 0.0);
        for i in r.clone() {
            w += bs[i].s.words;
            l += bs[i].s.link_words;
            x += p[i] * bs[i].s.words;
        }
        if l <= 0.5 * w && x > 0.2 * w {
            keep[r].fill(true);
        }
    }
}
/// A few words directly above a kept list say what it lists.
fn labels(pg: &Page, p: &[f32], keep: &mut [bool]) {
    let bs = &pg.blocks;
    for e in pg.bels.iter().filter(|e| matches!(e.tag, Tag::Ul | Tag::Ol) && e.b0 > 0 && e.b1 > e.b0 + 1) {
        let a = e.b0 as usize - 1;
        let s = &bs[a].s;
        if !keep[a]
            && p[a] > 0.25
            && bs[a].level == 0
            && pg.bels[bs[a].bel as usize].parent == e.parent
            && bs[a].flags & (NOT | K_CAPTION) == 0
            && s.words <= 8.0
            && s.link_words + s.button_words == 0.0
            && (e.b0..e.b1).all(|i| keep[i as usize])
        {
            keep[a] = true;
        }
    }
}
/// Folded questions and answers. A question goes with its answer, and a group of them inside kept text belongs to it.
fn questions(d: &Dom, pg: &Page, p: &[f32], keep: &mut [bool]) {
    if pg.counts[Tag::Details as usize] == 0 {
        return;
    }
    let bs = &pg.blocks;
    // details elements by parent: blocks, whether the answer was kept, whether it is prose after a question
    let mut groups: Map<u32, Vec<(usize, usize, bool, bool)>> = Map::default();
    for e in pg.bels.iter().filter(|e| e.tag == Tag::Details && e.b1 > e.b0 + 1) {
        let (a, b) = (e.b0 as usize, e.b1 as usize);
        if pg.bels[bs[a].bel as usize].tag != Tag::Summary || (a..b).any(|i| bs[i].flags & (OUT | F_FORM) != 0) {
            continue;
        }
        let (mut w, mut k, mut l, mut stops) = (0.0, 0.0, 0.0, 0);
        for i in a + 1..b {
            w += bs[i].s.words;
            k += if keep[i] { bs[i].s.words } else { 0.0 };
            l += bs[i].s.link_words;
            stops += bs[i].s.stops;
        }
        let q = stops > 0 && l <= 0.3 * w && block_text(d, pg, &bs[a]).contains(['?', '？', '؟']);
        groups.entry(e.parent).or_default().push((a, b, k > 0.5 * w, q));
    }
    for (g, mut m) in groups {
        // a lone "Show more" is only a switch
        for x in m.iter().filter(|x| x.2 && (x.3 || m.len() > 1)) {
            keep[x.0] = true;
        }
        m.retain(|x| x.3);
        let sum = |a: usize, b: usize, f: &dyn Fn(usize) -> f32| (a..b).map(|i| f(i) * bs[i].s.words).sum::<f32>();
        let of = |f: &dyn Fn(usize) -> f32| m.iter().map(|x| sum(x.0, x.1, f)).sum::<f32>();
        let kept = |i: usize| keep[i] as u8 as f32;
        let (own, had) = (of(&|_| 1.0), of(&kept));
        if m.len() < 2 || had == own || of(&|i| p[i]) <= 0.15 * own {
            continue;
        }
        if belongs(pg, keep, g as usize, m[0].0, own, had) {
            m.iter().for_each(|x| keep[x.0..x.1].fill(true));
        }
    }
}
/// Whether the text around a group of blocks was kept, before it and on the whole. The group is in element `e`,
/// starts at block `at` and has `own` words, of which `had` were kept.
fn belongs(pg: &Page, keep: &[bool], mut e: usize, at: usize, own: f32, had: f32) -> bool {
    loop {
        let r = pg.bels[e].b0 as usize..pg.bels[e].b1 as usize;
        let sum = |all: bool| r.clone().filter(|&i| all || keep[i]).map(|i| pg.blocks[i].s.words).sum::<f32>();
        let rest = sum(true) - own;
        if rest >= 60.0 {
            return (r.start..at).any(|i| keep[i]) && sum(false) - had >= 0.6 * rest;
        }
        if e == 0 {
            return false;
        }
        e = pg.bels[e].parent as usize;
    }
}
/// A run of questions, each followed by its answer, without markup that says so. Where the questions were kept, keep the answers.
/// Headings and switches that ask and are answered in sentences are kept with their answers when the text around them was,
/// and so are questions whose answers were kept.
fn answers(d: &Dom, pg: &Page, p: &[f32], keep: &mut [bool]) {
    let bs = &pg.blocks;
    let path = |i: usize| pg.bels[bs[i].bel as usize].path;
    let asks = |i: usize| {
        let t = (bs[i].n0 as usize..bs[i].n1 as usize).rev().filter(|&j| d.nodes[j].tag == Tag::Text);
        t.map(|j| d.text(j).trim_end()).find(|t| !t.is_empty()).is_some_and(|t| t.ends_with(['?', '？', '؟']))
    };
    let mut runs: Map<u32, Vec<usize>> = Map::default();
    let switch = |i: usize| bs[i].flags & (F_HEAD | F_BUTTON) != 0;
    let marked = |keep: &[bool], i: usize| {
        bs[i].flags & (OUT | F_FORM) == 0
            && (bs[i].level > 0 || switch(i) || keep.get(i + 1) == Some(&true) && bs[i].s.link_words == 0.0)
    };
    for i in (0..bs.len()).filter(|&i| (keep[i] || marked(keep, i)) && asks(i)) {
        runs.entry(path(i)).or_default();
    }
    if runs.is_empty() {
        return;
    }
    // questions with nothing else on the same element path between them
    let mut done: Vec<Vec<usize>> = Vec::new();
    for i in 0..bs.len() {
        if let Some(r) = runs.get_mut(&path(i)) {
            if asks(i) {
                r.push(i);
            } else {
                done.push(std::mem::take(r));
            }
        }
    }
    done.extend(runs.into_values());
    for mut q in done {
        if q.len() < 2 {
            continue;
        }
        // the first of them is often open, which its class and so its path says
        let mut g = bs[q[0]].bel as usize;
        while g != 0 && (pg.bels[g].b1 as usize) <= q[1] {
            g = pg.bels[g].parent as usize;
        }
        let like = |i: &usize| {
            let (a, b) = (&bs[*i], &bs[q[0]]);
            (a.depth, a.level) == (b.depth, b.level) && pg.bels[a.bel as usize].tag == pg.bels[b.bel as usize].tag
        };
        if let Some(i) = (pg.bels[g].b0 as usize..q[0]).rev().find(like).filter(|&i| marked(keep, i) && asks(i)) {
            q.insert(0, i);
        }
        if q.len() < 3 {
            continue;
        }
        let known = 2 * q.iter().filter(|&&i| keep[i]).count() >= q.len();
        // the last answer ends with the element around its question, or where the group does
        let (l, before) = (q[q.len() - 1], q[q.len() - 2]);
        let mut e = bs[l].bel as usize;
        while e != 0 && pg.bels[e].b1 as usize <= l + 1 && pg.bels[pg.bels[e].parent as usize].b0 as usize > before {
            e = pg.bels[e].parent as usize;
        }
        if pg.bels[e].b1 as usize <= l + 1 {
            e = pg.bels[e].parent as usize;
        }
        let long = q.windows(2).map(|x| x[1] - x[0]).max().unwrap_or(1);
        let end = (pg.bels[e].b1 as usize).min(l + long);
        let end = (l + 1..end).find(|&i| bs[i].level > 0).unwrap_or(end);
        // an answer may be folded under its question
        let shut = if q.iter().all(|&i| bs[i].flags & F_HIDDEN == 0) { OUT & !F_HIDDEN } else { OUT };
        let open = |i: usize| bs[i].flags & (shut | F_FORM) == 0;
        let sum =
            |r: &std::ops::Range<usize>, f: &dyn Fn(usize) -> f32| r.clone().filter(|&i| open(i)).map(f).sum::<f32>();
        let ends = q[1..].iter().copied().chain([end]);
        // answers and the kept share of their words
        let r: Vec<_> = q.iter().zip(ends).filter(|x| !known || keep[*x.0]).map(|(a, b)| a + 1..b).collect();
        // answers say more than their questions; lists of headlines do not
        if r.iter().map(|r| sum(r, &|i| bs[i].s.words)).sum::<f32>() < q.iter().map(|&i| bs[i].s.words).sum() {
            continue;
        }
        let mut low = 0.15;
        if !known {
            let all = q[0]..end;
            let words = |i: usize| bs[i].s.words;
            let own = sum(&all, &words);
            let mut g = bs[q[0]].bel as usize;
            while g != 0 && (pg.bels[g].b1 as usize) < end {
                g = pg.bels[g].parent as usize;
            }
            // a keyword around the kept text before the group too says nothing about the group
            let around = keep[..q[0]].iter().rposition(|k| *k).map_or(0, |i| bs[i].flags);
            // switches score low everywhere
            low = if q.iter().all(|&i| switch(i)) { 0.03 } else { low };
            if all.clone().any(|i| bs[i].flags & NOT & !F_HIDDEN & !around != 0)
                || r.iter().any(|r| sum(r, &|i| bs[i].s.stops as f32) == 0.0)
                || sum(&all, &|i| bs[i].s.link_words) > 0.3 * own
                || sum(&all, &|i| p[i] * words(i)) <= low * own
                || !belongs(pg, keep, g, q[0], own, sum(&all, &|i| keep[i] as u8 as f32 * words(i)))
            {
                continue;
            }
            q.iter().for_each(|&i| keep[i] = true);
        }
        let had = |r| sum(r, &|i| keep[i] as u8 as f32 * bs[i].s.words) / sum(r, &|i| bs[i].s.words).max(1.0);
        let had: Vec<f32> = r.iter().map(had).collect();
        let lost = 2 * had.iter().filter(|&&x| x < 0.5).count() > had.len();
        for (r, had) in r.iter().zip(had) {
            let linked = sum(r, &|i| bs[i].s.link_words) > 0.3 * sum(r, &|i| bs[i].s.words);
            // a hole in a kept answer is an advert or a button
            if had > 0.0 && !lost || linked || sum(r, &|i| bs[i].s.stops as f32) == 0.0 {
                continue;
            }
            for i in r.clone() {
                // buttons and file names score lower than the text, code scores low everywhere
                let low = if bs[i].flags & F_PRE != 0 || asks(i) { 0.05 } else { low };
                keep[i] |= p[i] > low && open(i);
            }
        }
    }
}
/// The figcaption around block `b`, if any, and its figure.
fn caption_of(pg: &Page, b: &Block) -> Option<(usize, usize)> {
    if b.flags & F_FIG == 0 {
        return None;
    }
    let up = |mut e: usize, t: Tag| {
        while e != 0 && pg.bels[e].tag != t {
            e = pg.bels[e].parent as usize;
        }
        (e != 0).then_some(e)
    };
    let c = up(b.bel as usize, Tag::Figcaption)?;
    Some((c, up(c, Tag::Figure)?))
}
/// A wrapper that holds one of the kept `tables` and a few lines beside it: its label and caption.
fn beside(pg: &Page, p: &[f32], tables: &[u32], keep: &mut [bool]) {
    let bs = &pg.blocks;
    for t in tables {
        let Ok(t) = pg.bels.binary_search_by_key(t, |e| e.node) else { continue };
        let (a, b) = (pg.bels[t].b0 as usize, pg.bels[t].b1 as usize);
        let mut e = pg.bels[t].parent as usize;
        let mut r = a..b;
        while e != 0 && matches!(pg.bels[e].tag, Tag::Div | Tag::Section | Tag::Figure | Tag::Custom) {
            let x = pg.bels[e].b0 as usize..pg.bels[e].b1 as usize;
            if x.len() > b - a + 4 {
                break;
            }
            r = x;
            e = pg.bels[e].parent as usize;
        }
        let side: Vec<usize> = (r.start..a)
            .chain(b..r.end)
            .filter(|&i| {
                let s = &bs[i].s;
                bs[i].flags & (NOT | K_PAGER | K_SEARCH | K_FILTER) == 0
                    && p[i] > 0.25
                    && bs[i].level == 0
                    && s.button_words == 0.0
                    && s.link_words <= 0.5 * s.words
            })
            .collect();
        // a label alone may be a switch or a hint
        if side.iter().any(|&i| bs[i].s.words >= 5.0 && bs[i].s.end == 1) {
            side.into_iter().for_each(|i| keep[i] = true);
        }
    }
}
/// Captions are short and full of credits, so they score low. They belong to their image or table: keep them when it is kept.
fn captions(d: &Dom, pg: &Page, p: &[f32], keep: &mut [bool]) {
    let tables = pg.bels.iter().filter(|e| e.tag == Tag::Table && (e.b0..e.b1).any(|i| keep[i as usize]));
    let tables: Vec<u32> = tables.filter(|e| render::is_data_table(d, e.node as usize)).map(|e| e.node).collect();
    let c: Vec<(usize, usize)> = (0..keep.len())
        .filter(|&i| {
            let b = &pg.blocks[i];
            // all link or button: the label of a card, not a caption
            !keep[i] && b.flags & OUT == 0 && b.s.link_words.max(b.s.button_words) <= 0.8 * b.s.words
        })
        .filter_map(|i| Some((i, pg.bels[caption_of(pg, &pg.blocks[i])?.1].node as usize)))
        .collect();
    beside(pg, p, &tables, keep);
    if c.is_empty() || !keep.contains(&true) {
        return;
    }
    let m = leaves(d, pg, keep, true);
    for (i, f) in c {
        keep[i] = (f..d.nodes[f].end as usize)
            .any(|j| m[j] && matches!(d.nodes[j].tag, Tag::Img | Tag::Iframe | Tag::Video))
            || tables.iter().any(|&t| (f..d.nodes[f].end as usize).contains(&(t as usize)));
    }
}
/// Source viewers built from plain elements: a column of line numbers, then a column with one element per line.
/// Drops the numbers, keeps or drops the lines as a whole and returns the elements that hold them.
fn listings(d: &Dom, pg: &Page, keep: &mut [bool]) -> Vec<(usize, usize)> {
    let (bs, mut out, mut i) = (&pg.blocks, Vec::new(), 0);
    let num = |i: usize| match bs.get(i) {
        Some(b) if b.s.runs == 1 && b.flags & F_PRE == 0 => d.text(b.n0 as usize).trim().parse::<usize>().ok(),
        _ => None,
    };
    while i < bs.len() {
        let (a, Some(v)) = (i, num(i)) else {
            i += 1;
            continue;
        };
        i += 1;
        while num(i) == Some(v + i - a) {
            i += 1;
        }
        // the element that holds these numbers and nothing else
        let holds = |e: usize| (pg.bels[e].b0 as usize, pg.bels[e].b1 as usize) == (a, i);
        let mut e = bs[a].bel as usize;
        while e != 0 && (pg.bels[e].b1 as usize) < i || holds(pg.bels[e].parent as usize) && e != 0 {
            e = pg.bels[e].parent as usize;
        }
        if i - a < 3 || !holds(e) || e == 0 {
            continue;
        }
        let end = d.nodes[pg.bels[pg.bels[e].parent as usize].node as usize].end as usize;
        let mut next = d.nodes[pg.bels[e].node as usize].end as usize..end;
        let Some(c) = next.find(|&j| !render::blank(d, j)) else { continue };
        let r = bs.partition_point(|b| (b.n0 as usize) < c)..bs.partition_point(|b| b.n0 < d.nodes[c].end);
        if !d.nodes[c].tag.is_block()
            || !r.clone().any(|j| bs[j].flags & (F_CODE | K_CODE) != 0)
            || r.clone().any(|j| bs[j].flags & F_PRE != 0)
            || !render::source_lines(d, c, i - a).iter().any(|&j| d.nodes[j].tag.is_block())
        {
            continue;
        }
        let sum = |f: &dyn Fn(usize) -> bool| r.clone().filter(|&j| f(j)).map(|j| bs[j].s.words).sum::<f32>();
        let v = sum(&|j| keep[j]) > 0.5 * sum(&|_| true);
        keep[a..i].fill(false);
        keep[r].fill(v);
        out.push((c, i - a));
    }
    out
}
/// Text that the page holds twice, such as one copy for phones and one for wide screens: drop the second.
/// Only for a long part of the output, copied block by block into another element, so that quotations and refrains stay.
fn copies(d: &Dom, pg: &Page, keep: &mut [bool]) {
    let bs = &pg.blocks;
    let k: Vec<usize> = (0..bs.len()).filter(|&i| keep[i]).collect();
    let sum = |k: &[usize]| k.iter().map(|&i| bs[i].s.words).sum::<f32>();
    let least = (0.2 * sum(&k)).max(150.0);
    let same = |a: usize, b: usize| {
        let (x, y) = (&bs[a], &bs[b]);
        (x.s.text_hash, x.s.chars) == (y.s.text_hash, y.s.chars)
            && pg.bels[x.bel as usize].parent != pg.bels[y.bel as usize].parent
            && block_text(d, pg, x) == block_text(d, pg, y)
    };
    // where each longer text was seen last
    let mut seen: Map<u32, usize> = Map::default();
    let mut j = 0;
    while j < k.len() {
        let of = |j: usize| Some(&bs[k[j]].s).filter(|s| s.words >= 20.0).map(|s| s.text_hash);
        let first = of(j).and_then(|h| seen.get(&h)).copied();
        let n = first.map_or(0, |i| (0..(k.len() - j).min(j - i)).take_while(|&x| same(k[i + x], k[j + x])).count());
        let run = &k[j..j + n];
        if n >= 5 && sum(run) >= least && run.iter().all(|&i| bs[i].flags & (F_PRE | F_CELL) == 0) {
            let texts: Map<u32, ()> = run.iter().map(|&i| (bs[i].s.text_hash, ())).collect();
            if texts.len() >= 5 {
                run.iter().for_each(|&i| keep[i] = false);
                j += n;
                continue;
            }
        }
        for j in j..j + n.max(1) {
            of(j).map(|h| seen.insert(h, j));
        }
        j += n.max(1);
    }
}
/// The heading element around block `i`.
fn heading_of(pg: &Page, i: usize) -> Option<usize> {
    let mut e = pg.blocks[i].bel as usize;
    while e != 0 && pg.bels[e].tag.heading() == 0 {
        e = pg.bels[e].parent as usize;
    }
    (e != 0).then_some(e)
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
            // a date inside the same heading does not begin another section
            let begins = |j: usize| {
                bs[j].level > 0
                    && bs[j].level <= bs[i].level
                    && !heading_of(pg, i).is_some_and(|e| heading_of(pg, j) == Some(e))
            };
            if gap && next.is_none_or(begins) {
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
    if r.words < 200 {
        r.warning = suspicious(html, &r).or(r.warning);
    }
    if r.warning == Some("needs_js") || r.warning.is_none() && r.words < 40 {
        recover(html, o, &mut r);
    }
    r
}
/// Replaces a shell by the text that its data holds, if there is any.
fn recover(html: &str, o: &Options, r: &mut Extracted) {
    use crate::embedded::{find, Part};
    let url = o.url.clone().or(r.meta.url.clone()).unwrap_or_default();
    let Some(f) = find(html, &r.meta, &url, r.content.split_whitespace().count()) else { return };
    let m = &mut r.meta;
    m.title = f.title.or(m.title.take());
    m.author = f.author.or(m.author.take());
    m.published = f.published.or(m.published.take());
    m.description = f.description.or(m.description.take());
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
    let mut h = String::new();
    let mut t = String::new();
    if let Some(x) = m.title.as_deref().filter(|_| o.title && !f.post) {
        h = format!("<h1>{}</h1>", esc(x));
        t = format!("{x}\n\n");
    }
    for p in f.parts {
        match p {
            Part::Head(x) => {
                h += &format!("<h2>{}</h2>", esc(&x));
                t += &x;
            }
            Part::Plain(x) => {
                let l: Vec<String> = x.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
                for p in l.split(|l| l.is_empty()).filter(|p| !p.is_empty()) {
                    h += &format!("<p>{}</p>", esc(&p.join("\n")).replace('\n', "<br>"));
                    t += &(p.join("\n") + "\n\n");
                }
            }
            Part::Html(x) => {
                // its own element, so that unclosed tags end with it
                h += &format!("<div>{x}</div>");
                if o.format == Format::Text {
                    t += &text_all(&Dom::parse(&x));
                }
            }
            Part::List(l) => {
                h += &format!("<ul>{}</ul>", l.iter().map(|x| format!("<li>{}</li>", esc(x))).collect::<String>());
                t += &l.join("\n");
            }
        }
        t.truncate(t.trim_end().len());
        t += "\n\n";
    }
    r.content = if o.format == Format::Text {
        t.trim_end().to_string() + "\n"
    } else {
        let d = Dom::parse(&h);
        let img = |i: usize| o.images && d.nodes[i].tag == Tag::Img && !render::junk_img(&d, i);
        let k: Vec<bool> = (0..d.nodes.len()).map(|i| d.nodes[i].tag == Tag::Text || img(i)).collect();
        Render::new(&d, &k, &url, o.format == Format::Html, o.links, o.images, &[]).run()
    };
    r.words = f.words as u32;
    // cut off in the data too: the rest still needs the script
    r.warning = f.cut.then_some("needs_js");
}
fn suspicious(html: &str, r: &Extracted) -> Option<&'static str> {
    let body = r.content.chars().take(600).collect::<String>().to_lowercase();
    let t = format!("{} {body}", r.meta.title_raw.to_lowercase());
    // error pages can carry a screenful of request details
    if t.contains("request is automated") {
        return Some("challenge");
    }
    // block pages that begin with their verdict; an article about them begins otherwise
    let mut lead = body.trim_start();
    while let Some((_, x)) = lead.strip_prefix('<').and_then(|x| x.split_once('>')) {
        lead = x.trim_start();
    }
    let lead = lead.trim_start_matches(['#', ' ']);
    if t.contains("you are unable to access")
        && t.contains("security service to protect itself")
        && (lead.starts_with("sorry, you have been blocked") || lead.starts_with("you are unable to access"))
    {
        return Some("challenge");
    }
    if r.words >= 80 {
        return None;
    }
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
    if C.iter().any(|c| t.contains(c))
        || html.contains("/cdn-cgi/challenge-platform/h/") && r.words < 30
        || html.contains("/_Incapsula_Resource") && r.words == 0
        || lead.starts_with("a required part of this site couldn")
        || lead.starts_with("enable cookies for ") && lead.contains("reload")
    {
        return Some("challenge");
    }
    if t.contains("enable javascript")
        || t.contains("requires javascript")
        || (r.words < 15 && html.matches("<script").take(3).count() >= 2)
        || (r.words == 0 && html.matches("<script").count() > html.matches("application/ld+json").count())
    {
        return Some("needs_js");
    }
    None
}
/// More than one script that is not structured data.
fn scripted(html: &str) -> bool {
    html.matches("<script").count() > 1 + html.matches("application/ld+json").count()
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
    let (mut wk, mut pk, mut lk, mut wn) = (0.0f32, 0.0f32, 0.0f32, 0u32);
    for (i, b) in a.page.blocks.iter().enumerate() {
        if a.keep[i] {
            wk += b.s.words;
            pk += b.s.words * a.prob[i];
            lk += b.s.link_words;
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
            r.warning = scripted(html).then_some("needs_js");
        }
        r.meta = a.meta;
        return r;
    }
    // nothing but a menu that the model does not believe in: the article is drawn by script
    if r.confidence < 0.15 && wk < 150.0 && lk > 0.5 * wk && scripted(html) {
        r.warning = Some("needs_js");
    }
    if o.format == Format::Text {
        r.content = text(&a.dom, &a.page, &a.keep, &a.listings);
        r.meta = a.meta;
        return r;
    }
    let mask = leaves(&a.dom, &a.page, &a.keep, o.images);
    let mut base = o.url.clone().or(a.meta.url.clone()).unwrap_or_default();
    if let Some(b) = &a.meta.base {
        if let Some(j) = crate::url::join(&base, b) {
            base = j;
        }
    }
    r.content = Render::new(&a.dom, &mask, &base, o.format == Format::Html, o.links, o.images, &a.page.dead)
        .listings(a.listings)
        .without(a.meta.title.clone().filter(|_| !o.title))
        .run();
    r.meta = a.meta;
    r
}
/// Mark kept text nodes, then decide which images and embeds travel with them.
fn leaves(d: &Dom, pg: &Page, keep: &[bool], images: bool) -> Vec<bool> {
    let n = d.nodes.len();
    let mut m = vec![false; n];
    for (b, _) in pg.blocks.iter().zip(keep).filter(|x| *x.1) {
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
    let first = keep.iter().position(|k| *k).unwrap_or(0);
    let last = keep.iter().rposition(|k| *k).unwrap_or(0);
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
        // a dropped caption says nothing about its image
        let w = if keep[i] || caption_of(pg, b).is_none() { b.s.words } else { 0.0 };
        kw[i + 1] = kw[i] + if keep[i] { w } else { 0.0 };
        tw[i + 1] = tw[i] + w;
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
            // only its caption can be shown
            Tag::Video => images,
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
            // MediaWiki numbers elements in base 64, and the number of a section may spell a word: mwBio, mwAds
            let counter = |e: &Bel| {
                let at = |a| d.attr(e.node as usize, a);
                at(Attr::Class).is_none() && at(Attr::Id).is_some_and(|x| x.len() <= 6 && x.starts_with("mw"))
            };
            // climb to the first element with a meaningful amount of text and see whether we kept it
            for (up, &s) in stack.iter().rev().enumerate() {
                let el = &pg.bels[s];
                if !counter(el)
                    && el.own & (K_RELATED | K_SHARE | K_AD | K_AUTHOR | K_PROMO | K_COOKIE) != 0
                    && el.own & K_CONTENT == 0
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
fn text(d: &Dom, pg: &Page, keep: &[bool], lists: &[(usize, usize)]) -> String {
    let mut o = String::new();
    let mut prev: Option<&Block> = None;
    let mut done = 0;
    for (b, _) in pg.blocks.iter().zip(keep).filter(|x| *x.1) {
        if (b.n0 as usize) < done {
            continue;
        }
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
        if let Some(&(l, n)) = lists.iter().find(|&&(l, _)| (l..d.nodes[l].end as usize).contains(&(b.n0 as usize))) {
            o.push_str(render::listing(d, l, n).trim_matches('\n'));
            done = d.nodes[l].end as usize;
            prev = Some(b);
            continue;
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
    text(d, &pg, &k, &[])
}
impl Extracted {
    pub fn to_json(&self) -> serde_json::Value {
        let m = &self.meta;
        serde_json::json!({"content": self.content, "title": m.title, "author": m.author, "published": m.published, "modified": m.modified, "description": m.description, "site": m.site, "image": m.image, "url": m.url, "language": m.language, "type": m.ld_type, "confidence": self.confidence, "warning": self.warning, "words": self.words})
    }
}
