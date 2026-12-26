//! Segments the DOM into text blocks and gathers everything the features need, in one pass.
use crate::dom::{Attr, Dom, Tag};
use crate::lex::{class_tokens, fin, mix, Lexicon, SEED_CLASS, SEED_TEXT};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
pub struct Fx(u64);
impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    #[inline]
    fn write(&mut self, b: &[u8]) {
        let (words, rest) = b.as_chunks::<8>();
        for x in words {
            self.write_u64(u64::from_le_bytes(*x));
        }
        let mut t = b.len() as u64;
        for &x in rest {
            t = (t << 8) | x as u64;
        }
        self.write_u64(t);
    }
    #[inline]
    fn write_u8(&mut self, x: u8) {
        self.write_u64(x as u64)
    }
    #[inline]
    fn write_u32(&mut self, x: u32) {
        self.write_u64(x as u64)
    }
    #[inline]
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    #[inline]
    fn write_usize(&mut self, x: usize) {
        self.write_u64(x as u64)
    }
}
pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;

macro_rules! bits { ($($n:ident = $i:expr),* $(,)?) => { $(pub const $n: u64 = 1 << $i;)* } }
bits! {
    F_NAV=0, F_HEADER=1, F_FOOTER=2, F_ASIDE=3, F_MAIN=4, F_ARTICLE=5, F_FORM=6, F_HIDDEN=7, F_ARIAHID=8, F_SR=9, F_NOSCRIPT=10, F_DIALOG=11,
    F_LINK=12, F_BUTTON=13, F_LI=14, F_TABLE=15, F_CELL=16, F_PRE=17, F_QUOTE=18, F_FIG=19, F_HEAD=20, F_CODE=21, F_LABEL=22, F_DL=23, F_TEMPLATE=24, F_P=25,
    // class/id keywords
    K_NAV=32, K_FOOT=33, K_SIDE=34, K_COMMENT=35, K_RELATED=36, K_SHARE=37, K_PROMO=38, K_COOKIE=39, K_CRUMB=40, K_META=41, K_AUTHOR=42, K_CONTENT=43,
    K_AD=44, K_MODAL=45, K_TOC=46, K_CARD=47, K_PRODUCT=48, K_POST=49, K_TITLE=50, K_TAGS=51, K_PAGER=52, K_SEARCH=53, K_CAPTION=54, K_FILTER=55, K_CART=56, K_REVIEW=57,
    K_CODE=58, K_DESC=59, K_HEAD=60, K_LOGIN=61, K_SKIP=62,
}
const KW: &[(&str, u64)] = &[
    ("nav", K_NAV),
    ("menu", K_NAV),
    ("footer", K_FOOT),
    ("copyright", K_FOOT),
    ("colophon", K_FOOT),
    ("sidebar", K_SIDE),
    ("side-bar", K_SIDE),
    ("widget", K_SIDE),
    ("rail", K_SIDE),
    ("aside", K_SIDE),
    ("comment", K_COMMENT),
    ("disqus", K_COMMENT),
    ("respond", K_COMMENT),
    ("reply", K_COMMENT),
    ("replies", K_COMMENT),
    ("related", K_RELATED),
    ("recommend", K_RELATED),
    ("similar", K_RELATED),
    ("more-", K_RELATED),
    ("trending", K_RELATED),
    ("popular", K_RELATED),
    ("latest", K_RELATED),
    ("also-", K_RELATED),
    ("upsell", K_RELATED),
    ("carousel", K_RELATED),
    ("slider", K_RELATED),
    ("share", K_SHARE),
    ("social", K_SHARE),
    ("follow", K_SHARE),
    ("facebook", K_SHARE),
    ("twitter", K_SHARE),
    ("promo", K_PROMO),
    ("newsletter", K_PROMO),
    ("subscribe", K_PROMO),
    ("signup", K_PROMO),
    ("sign-up", K_PROMO),
    ("cta", K_PROMO),
    ("banner", K_PROMO),
    ("sponsor", K_AD),
    ("advert", K_AD),
    ("-ad-", K_AD),
    ("ad-", K_AD),
    ("ads", K_AD),
    ("cookie", K_COOKIE),
    ("consent", K_COOKIE),
    ("gdpr", K_COOKIE),
    ("privacy", K_COOKIE),
    ("onetrust", K_COOKIE),
    ("breadcrumb", K_CRUMB),
    ("crumb", K_CRUMB),
    ("meta", K_META),
    ("date", K_META),
    ("time", K_META),
    ("info", K_META),
    ("author", K_AUTHOR),
    ("byline", K_AUTHOR),
    ("bio", K_AUTHOR),
    ("user", K_AUTHOR),
    ("avatar", K_AUTHOR),
    ("profile", K_AUTHOR),
    ("content", K_CONTENT),
    ("article", K_CONTENT),
    ("entry", K_CONTENT),
    ("body", K_CONTENT),
    ("prose", K_CONTENT),
    ("markdown", K_CONTENT),
    ("richtext", K_CONTENT),
    ("rich-text", K_CONTENT),
    ("rte", K_CONTENT),
    ("wysiwyg", K_CONTENT),
    ("modal", K_MODAL),
    ("popup", K_MODAL),
    ("overlay", K_MODAL),
    ("dialog", K_MODAL),
    ("drawer", K_MODAL),
    ("tooltip", K_MODAL),
    ("dropdown", K_MODAL),
    ("toast", K_MODAL),
    ("toc", K_TOC),
    ("table-of-contents", K_TOC),
    ("card", K_CARD),
    ("tile", K_CARD),
    ("grid", K_CARD),
    ("item", K_CARD),
    ("product", K_PRODUCT),
    ("price", K_PRODUCT),
    ("sku", K_PRODUCT),
    ("post", K_POST),
    ("message", K_POST),
    ("thread", K_POST),
    ("topic", K_POST),
    ("answer", K_POST),
    ("question", K_POST),
    ("title", K_TITLE),
    ("headline", K_TITLE),
    ("heading", K_TITLE),
    ("tag", K_TAGS),
    ("categor", K_TAGS),
    ("label", K_TAGS),
    ("badge", K_TAGS),
    ("pagination", K_PAGER),
    ("pager", K_PAGER),
    ("paging", K_PAGER),
    ("search", K_SEARCH),
    ("caption", K_CAPTION),
    ("credit", K_CAPTION),
    ("filter", K_FILTER),
    ("sort", K_FILTER),
    ("facet", K_FILTER),
    ("refine", K_FILTER),
    ("cart", K_CART),
    ("basket", K_CART),
    ("checkout", K_CART),
    ("wishlist", K_CART),
    ("review", K_REVIEW),
    ("rating", K_REVIEW),
    ("testimonial", K_REVIEW),
    ("code", K_CODE),
    ("highlight", K_CODE),
    ("desc", K_DESC),
    ("summary", K_DESC),
    ("excerpt", K_DESC),
    ("teaser", K_DESC),
    ("intro", K_DESC),
    ("header", K_HEAD),
    ("masthead", K_HEAD),
    ("topbar", K_HEAD),
    ("login", K_LOGIN),
    ("account", K_LOGIN),
    ("signin", K_LOGIN),
    ("register", K_LOGIN),
    ("sr-only", F_SR),
    ("visually-hidden", F_SR),
    ("visuallyhidden", F_SR),
    ("screen-reader", F_SR),
    ("screenreader", F_SR),
    ("a11y-hidden", F_SR),
];
fn kw_ac() -> &'static aho_corasick::AhoCorasick {
    static T: std::sync::OnceLock<aho_corasick::AhoCorasick> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        aho_corasick::AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .kind(Some(aho_corasick::AhoCorasickKind::DFA))
            .build(KW.iter().map(|k| k.0))
            .unwrap()
    })
}
#[derive(Clone, Copy, Default)]
pub struct ClassInfo {
    pub kw: u64,
    pub lex: f32,
    pub hash: u32,
}

/// Raw text statistics of a block.
#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    pub runs: u32,
    pub words: f32,
    pub chars: u32,
    pub link_words: f32,
    pub button_words: f32,
    pub links: u32,
    pub digits: u32,
    pub upper: u32,
    pub caps_words: u32,
    pub commas: u32,
    pub stops: u32,
    pub punct: u32,
    pub special: u32,
    pub money: u32,
    pub brs: u32,
    pub bold_words: f32,
    pub end: u8,
    pub first: u8,
    pub lex_sum: f32,
    pub lex_n: f32,
    pub lex_min: f32,
    pub lex_max: f32,
    pub text_hash: u32,
}
#[derive(Clone, Debug)]
pub struct Block {
    pub n0: u32,
    pub n1: u32,
    pub bel: u32,
    pub flags: u64,
    pub own: u64,
    pub depth: u16,
    pub level: u8,
    pub li_depth: u8,
    pub inline_cls: f32,
    pub s: Stats,
}
/// Block-level element that contains blocks.
#[derive(Clone, Debug)]
pub struct Bel {
    pub node: u32,
    pub parent: u32,
    pub tag: Tag,
    pub b0: u32,
    pub b1: u32,
    pub own: u64,
    pub lex: f32,
    pub sig: u32,
    pub path: u32,
}
pub struct Page {
    pub blocks: Vec<Block>,
    pub bels: Vec<Bel>,
    pub counts: [u32; crate::dom::NTAGS],
    /// Inline subtrees that are never content (hidden, screen-reader-only, visual math copies), as sorted node ranges.
    pub dead: Vec<(u32, u32)>,
}
impl Page {
    /// If node `i` starts a dead range, where it ends.
    #[inline]
    pub fn dead_end(&self, i: usize) -> Option<usize> {
        self.dead.binary_search_by_key(&(i as u32), |r| r.0).ok().map(|k| self.dead[k].1 as usize)
    }
}

const ALNUM: u8 = 1;
const SPACE: u8 = 2;
const DIGIT: u8 = 4;
const UPPER: u8 = 8;
const PUNCT: u8 = 16;
const HI: u8 = 32;
static CT: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let c = i as u8;
        t[i] = if c.is_ascii_digit() {
            ALNUM | DIGIT
        } else if c.is_ascii_uppercase() {
            ALNUM | UPPER
        } else if c.is_ascii_lowercase() || c == b'_' {
            ALNUM
        } else if c.is_ascii_whitespace() {
            SPACE
        } else if c >= 128 {
            HI
        } else {
            PUNCT
        };
        i += 1;
    }
    t
};
#[derive(Default)]
struct Scan {
    h: u32,
    inw: bool,
    up: bool,
    words_seen: u32,
    cjk: u32,
    toks: Vec<u32>,
}

impl Scan {
    #[inline]
    fn end_word(&mut self, s: &mut Stats, lex: &Lexicon) {
        if !self.inw {
            return;
        }
        self.inw = false;
        s.runs += 1;
        s.caps_words += self.up as u32;
        s.text_hash = s.text_hash.rotate_left(7) ^ self.h;
        self.words_seen += 1;
        if self.words_seen <= 40 {
            let h = fin(self.h);
            if DUMP.with(|d| d.get()) {
                self.toks.push(h);
            }
            if let Some(v) = lex.get(h) {
                let v = v as f32 / 16.0;
                s.lex_sum += v;
                s.lex_n += 1.0;
                s.lex_min = s.lex_min.min(v);
                s.lex_max = s.lex_max.max(v);
            }
        }
    }
    fn feed(&mut self, t: &str, s: &mut Stats, lex: &Lexicon) {
        let b = t.as_bytes();
        let n = b.len();
        let mut i = 0;
        while i < n {
            let c = b[i];
            let k = CT[c as usize];
            if k & ALNUM != 0 {
                if !self.inw {
                    self.inw = true;
                    self.h = SEED_TEXT;
                    self.up = k & UPPER != 0;
                    if s.first == 0 {
                        s.first = if k & UPPER != 0 {
                            1
                        } else if k & DIGIT != 0 {
                            2
                        } else {
                            3
                        };
                    }
                }
                self.h = mix(self.h, c.to_ascii_lowercase());
                s.digits += (k & DIGIT != 0) as u32;
                s.upper += (k & UPPER != 0) as u32;
                s.chars += 1;
                s.end = 0;
                i += 1;
            } else if k & SPACE != 0 {
                self.end_word(s, lex);
                i += 1;
            } else if k & HI != 0 {
                let l = if c >= 0xF0 {
                    4
                } else if c >= 0xE0 {
                    3
                } else {
                    2
                };
                let l = l.min(n - i);
                let c1 = *b.get(i + 1).unwrap_or(&0);
                let c2 = *b.get(i + 2).unwrap_or(&0);
                let punct = (c == 0xC2 && c1 < 0xC0 && !matches!(c1, 0xAA | 0xB5 | 0xBA))
                    || (c == 0xE2)
                    || (c == 0xE3 && c1 == 0x80)
                    || (c == 0xEF && c1 == 0xBC && !(0x90..0xBB).contains(&c2))
                    || c >= 0xF0;
                s.chars += 1;
                if punct {
                    self.end_word(s, lex);
                    if !(c == 0xC2 && c1 == 0xA0) {
                        s.punct += 1;
                    }
                    if c == 0xC2 && c1 == 0xA9 {
                        s.special |= 1;
                    }
                    if (c == 0xC2 && (c1 == 0xA3 || c1 == 0xA5)) || (c == 0xE2 && c1 == 0x82) {
                        s.money += 1;
                    }
                    if (c == 0xE3 && c1 == 0x80 && c2 == 0x82) || (c == 0xEF && c1 == 0xBC && matches!(c2, 0x81 | 0x9F))
                    {
                        s.end = 1;
                        s.stops += 1;
                    }
                    if (c == 0xEF && c1 == 0xBC && c2 == 0x8C) || (c == 0xE3 && c1 == 0x80 && c2 == 0x81) {
                        s.commas += 1;
                    }
                    if c == 0xE2 && c1 == 0x80 && matches!(c2, 0x9D | 0x99 | 0xA6) && c2 != 0x99 {
                        s.end = 1;
                    }
                } else {
                    if !self.inw {
                        self.inw = true;
                        self.h = SEED_TEXT;
                        self.up = false;
                        if s.first == 0 {
                            s.first = 3;
                        }
                    }
                    if (0xE3..=0xE9).contains(&c) {
                        self.cjk += 1;
                        // two-character shingles stand in for words in unspaced scripts
                        if self.cjk.is_multiple_of(2) {
                            s.words += 1.0;
                            self.words_seen += 1;
                            if self.words_seen <= 40 {
                                let mut h = self.h;
                                for &x in &b[i..i + l] {
                                    h = mix(h, x);
                                }
                                let h = fin(h);
                                if DUMP.with(|d| d.get()) {
                                    self.toks.push(h);
                                }
                                if let Some(v) = lex.get(h) {
                                    let v = v as f32 / 16.0;
                                    s.lex_sum += v;
                                    s.lex_n += 1.0;
                                    s.lex_min = s.lex_min.min(v);
                                    s.lex_max = s.lex_max.max(v);
                                }
                            }
                            self.h = SEED_TEXT;
                        }
                    }
                    for &x in &b[i..i + l] {
                        self.h = mix(self.h, x);
                    }
                    s.end = 0;
                }
                i += l;
            } else {
                if c == b'&' {
                    // entities: letters (é) keep the word going, everything else ends it
                    if let Some(k) = b[i + 1..n.min(i + 10)].iter().position(|x| *x == b';') {
                        let e = &t[i + 1..i + 1 + k];
                        i += k + 2;
                        s.chars += 1;
                        if e.ends_with("acute")
                            || e.ends_with("grave")
                            || e.ends_with("uml")
                            || e.ends_with("circ")
                            || e.ends_with("cedil")
                            || e.ends_with("tilde")
                        {
                            self.inw = true;
                            continue;
                        }
                        self.end_word(s, lex);
                        if e != "nbsp" && e != "#160" {
                            s.punct += 1;
                        }
                        if e == "copy" || e == "#169" {
                            s.special |= 1;
                        }
                        if e == "euro" || e == "pound" || e == "#36" || e == "#8364" {
                            s.money += 1;
                        }
                        continue;
                    }
                }
                self.end_word(s, lex);
                s.chars += 1;
                s.punct += 1;
                match c {
                    b',' => s.commas += 1,
                    b'.' | b'!' | b'?' => {
                        s.end = 1;
                        if CT[*b.get(i + 1).unwrap_or(&b' ') as usize] & SPACE != 0 {
                            s.stops += 1;
                        }
                    }
                    b':' => s.end = 2,
                    b'"' | b'\'' | b')' => {}
                    b'$' => s.money += 1,
                    b'@' => s.special |= 2,
                    b'|' => s.special |= 4,
                    b'#' => s.special |= 8,
                    b'{' | b'}' | b';' | b'=' => s.special |= 16,
                    b'%' => s.special |= 32,
                    b'/' => s.special |= 64,
                    _ => {}
                }
                i += 1;
            }
        }
    }
}
thread_local! {
    pub static DUMP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Per block token hashes, only filled in training mode: (text tokens, class tokens).
    pub static TOKS: std::cell::RefCell<Vec<Vec<u32>>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy)]
struct Ctx {
    end: u32,
    flags: u64,
    bel: u32,
    depth: u16,
    level: u8,
    li: u8,
    block: bool,
    icls: f32,
    bold: bool,
}

pub fn segment(d: &Dom, lex: &Lexicon) -> Page {
    let n = d.nodes.len();
    let ac = kw_ac();
    let mut memo: Map<&str, ClassInfo> = Map::default();
    let mut blocks: Vec<Block> = Vec::with_capacity(n / 8 + 8);
    let mut bels: Vec<Bel> = Vec::with_capacity(n / 4 + 8);
    let mut dead = Vec::new();
    let mut counts = [0u32; crate::dom::NTAGS];
    bels.push(Bel { node: 0, parent: 0, tag: Tag::Root, b0: 0, b1: 0, own: 0, lex: 0.0, sig: 0, path: 0 });
    let mut st: Vec<Ctx> =
        vec![Ctx { end: n as u32, flags: 0, bel: 0, depth: 0, level: 0, li: 0, block: true, icls: 0.0, bold: false }];
    let mut sc = Scan::default();
    let mut cur: Option<Block> = None;
    let dump = DUMP.with(|x| x.get());
    macro_rules! flush {
        () => {
            if let Some(mut b) = cur.take() {
                sc.end_word(&mut b.s, lex);
                let s = &mut b.s;
                s.words += s.runs as f32;
                if s.link_words > s.words {
                    s.link_words = s.words;
                }
                if dump {
                    let t = std::mem::take(&mut sc.toks);
                    if s.runs > 0 {
                        TOKS.with(|x| x.borrow_mut().push(t));
                    }
                }
                if s.runs > 0 {
                    blocks.push(b);
                }
                let toks = std::mem::take(&mut sc.toks);
                #[allow(unused_assignments)]
                {
                    sc = Scan { toks, ..Scan::default() };
                }
            }
        };
    }
    let mut i = 1usize;
    while i < n {
        while st.last().unwrap().end as usize <= i {
            let c = st.pop().unwrap();
            if c.block {
                flush!();
                bels[c.bel as usize].b1 = blocks.len() as u32;
            }
        }
        let c = *st.last().unwrap();
        let nd = d.nodes[i];
        let t = nd.tag;
        if t == Tag::Text {
            let txt = d.text(i);
            if cur.is_none() {
                if txt.bytes().all(|c| c.is_ascii_whitespace()) {
                    i += 1;
                    continue;
                }
                cur = Some(Block {
                    n0: i as u32,
                    n1: 0,
                    bel: c.bel,
                    flags: 0,
                    own: 0,
                    depth: c.depth,
                    level: c.level,
                    li_depth: c.li,
                    inline_cls: 0.0,
                    s: Stats { text_hash: 7, ..Default::default() },
                });
            }
            let b = cur.as_mut().unwrap();
            b.n1 = i as u32 + 1;
            let before = (b.s.runs, b.s.words);
            sc.feed(txt, &mut b.s, lex);
            let w = (b.s.runs - before.0) as f32 + (b.s.words - before.1) + if sc.inw { 1.0 } else { 0.0 };
            if c.flags & F_LINK != 0 {
                b.s.link_words += w;
            }
            if c.flags & F_BUTTON != 0 {
                b.s.button_words += w;
            }
            if c.bold {
                b.s.bold_words += w;
            }
            if w > 0.0 {
                b.flags |= c.flags;
                b.inline_cls = b.inline_cls.min(c.icls);
                if c.level > 0 {
                    b.level = c.level;
                }
            }
            i += 1;
            continue;
        }
        counts[t as usize] += 1;
        use Tag::*;
        match t {
            Head | Script | Style | Select | Opt | Optgroup | Canvas | Object | Embed | Iframe | Textarea | Title
            | Video | Audio | Annotation => {
                if matches!(t, Iframe | Video | Head) {
                    flush!();
                }
                i = nd.end as usize;
                continue;
            }
            Br => {
                // two breaks in a row end a paragraph on old-style pages
                if let Some(b) = cur.as_mut() {
                    b.s.brs += 1;
                    let mut j = i + 1;
                    while j < n && d.nodes[j].tag == Text && d.text(j).bytes().all(|c| c.is_ascii_whitespace()) {
                        j += 1;
                    }
                    if j < n && d.nodes[j].tag == Br {
                        flush!();
                    } else {
                        sc.end_word(&mut cur.as_mut().unwrap().s, lex);
                    }
                }
                i += 1;
                continue;
            }
            Img | Wbr | Input | Link | Meta | Hr => {
                if t == Hr {
                    flush!();
                }
                i += 1;
                continue;
            }
            _ => {}
        }
        // ---- element context ----
        let mut own = match t {
            Nav => F_NAV,
            Header => F_HEADER,
            Footer => F_FOOTER,
            Aside => F_ASIDE,
            Main => F_MAIN,
            Article => F_ARTICLE,
            Form | Fieldset => F_FORM,
            Noscript => F_NOSCRIPT,
            Dialog => F_DIALOG,
            A => F_LINK,
            Button => F_BUTTON,
            Li => F_LI,
            Table => F_TABLE,
            Td | Th => F_CELL,
            Pre => F_PRE,
            Blockquote => F_QUOTE,
            Figure | Figcaption => F_FIG,
            Code | Kbd | Samp | Tt => F_CODE,
            Label | Legend => F_LABEL,
            Dl => F_DL,
            P => F_P,
            Template => F_TEMPLATE,
            H1 | H2 | H3 | H4 | H5 | H6 => F_HEAD,
            _ => 0,
        };
        let mut lx = 0.0f32;
        let mut hash = t as u32;
        for a in &d.attrs[nd.a as usize..nd.b as usize] {
            match a.0 {
                Attr::Class | Attr::Id | Attr::DataTestid | Attr::Itemprop => {
                    if a.1.is_empty() {
                        continue;
                    }
                    let ci = *memo.entry(a.1).or_insert_with(|| {
                        let mut ci = ClassInfo::default();
                        for m in ac.find_overlapping_iter(a.1) {
                            let (s, bit) = KW[m.pattern().as_usize()];
                            if s.len() <= 3 {
                                // short keywords need a word start
                                let st = m.start();
                                let b = a.1.as_bytes();
                                if st > 0 && b[st - 1].is_ascii_lowercase() && b[st].is_ascii_lowercase() {
                                    continue;
                                }
                            }
                            ci.kw |= bit;
                        }
                        if a.0 == Attr::Class
                            && (crate::render::math_shadow(a.1)
                                || a.1.contains("mw-editsection")
                                || a.1.contains("mw-jump-link"))
                        {
                            ci.kw |= K_SKIP;
                        }
                        let (mut sum, mut k) = (0.0f32, 0.0f32);
                        class_tokens(a.1, |h| {
                            if let Some(v) = lex.get(h) {
                                sum += v as f32 / 16.0;
                                k += 1.0;
                            }
                        });
                        ci.lex = if k > 0.0 { sum / k.sqrt() } else { 0.0 };
                        let mut h = SEED_CLASS;
                        for &c in a.1.as_bytes().iter().take(64) {
                            h = mix(h, c);
                        }
                        ci.hash = h;
                        ci
                    });
                    own |= ci.kw;
                    if a.0 == Attr::Class {
                        hash = hash.rotate_left(9) ^ ci.hash;
                    }
                    lx += ci.lex;
                }
                Attr::Hidden => own |= F_HIDDEN,
                Attr::AriaHidden => {
                    if a.1 == "true" {
                        own |= F_ARIAHID
                    }
                }
                Attr::Style => {
                    if style_hidden(a.1) {
                        own |= F_HIDDEN
                    }
                }
                Attr::Role => {
                    own |= match a.1 {
                        "navigation" | "menu" | "menubar" | "tablist" => F_NAV,
                        "banner" => F_HEADER,
                        "contentinfo" => F_FOOTER,
                        "complementary" => F_ASIDE,
                        "main" => F_MAIN,
                        "article" => F_ARTICLE,
                        "search" => F_FORM,
                        "dialog" | "alertdialog" => F_DIALOG,
                        "button" => F_BUTTON,
                        "heading" => F_HEAD,
                        _ => 0,
                    }
                }
                Attr::Shadow => own &= !F_TEMPLATE,
                _ => {}
            }
        }
        // folded call-outs are content the reader opens with a click
        if own & F_HIDDEN != 0 && d.attr(i, Attr::Class).is_some_and(|c| c.contains("callout-content")) {
            own &= !F_HIDDEN;
        }
        // tabs of a custom element, hidden until its script has drawn them
        if own & F_HIDDEN != 0 && t == Dl && d.nodes[nd.parent as usize].tag == Custom {
            own &= !F_HIDDEN;
        }
        let block = t.is_block();
        let hasmath =
            own & (K_SKIP | F_HIDDEN | F_SR) != 0 && d.nodes[i..nd.end as usize].iter().any(|x| x.tag == Math);
        let texnext = || d.nodes.get(nd.end as usize).is_some_and(|x| x.tag == Script);
        if (own & K_SKIP != 0 && (!hasmath || texnext()))
            || (!block
                && !hasmath
                && own & (F_HIDDEN | F_SR) != 0
                && (nd.end as usize) < i + 60
                && !d.nodes[i..nd.end as usize].iter().any(|x| x.tag.is_block() && x.tag != Custom)
                && !d.attr(i, Attr::Class).is_some_and(|c| c.contains("ootnote") || c.contains("ltx_note")))
        {
            dead.push((i as u32, nd.end));
            i = nd.end as usize;
            continue;
        }
        if t == A {
            if let Some(b) = cur.as_mut() {
                b.s.links += 1;
            }
        }
        let mut nc = Ctx {
            end: nd.end,
            flags: c.flags | own,
            bel: c.bel,
            depth: c.depth + 1,
            level: c.level,
            li: c.li + (t == Li) as u8,
            block,
            icls: 0.0,
            bold: c.bold || matches!(t, B | Strong),
        };
        // html/body classes describe the page, not the block
        if matches!(t, Html | Body) {
            nc.flags = c.flags;
        }
        if t.heading() > 0 {
            nc.level = t.heading();
        }
        if block {
            flush!();
            let p = &bels[c.bel as usize];
            let path = p.path.rotate_left(5) ^ hash.wrapping_mul(0x9E37_79B9);
            let bel = Bel {
                node: i as u32,
                parent: c.bel,
                tag: t,
                b0: blocks.len() as u32,
                b1: 0,
                own: if matches!(t, Html | Body) { 0 } else { own },
                lex: if matches!(t, Html | Body) { 0.0 } else { lx },
                sig: hash,
                path,
            };
            nc.bel = bels.len() as u32;
            bels.push(bel);
        } else {
            nc.icls = c.icls + lx.min(0.0);
        }
        if nd.end as usize > i + 1 {
            st.push(nc);
        } else if block {
            bels[nc.bel as usize].b1 = blocks.len() as u32;
        }
        i += 1;
    }
    flush!();
    while let Some(c) = st.pop() {
        if c.block {
            bels[c.bel as usize].b1 = blocks.len() as u32;
        }
    }
    for b in &mut blocks {
        b.own = bels[b.bel as usize].own;
    }
    Page { blocks, bels, counts, dead }
}
fn style_hidden(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while let Some(k) = memchr::memchr(b':', &b[i..]) {
        let at = i + k;
        let v = s[at + 1..].trim_start();
        let p = s[..at].trim_end();
        if (p.ends_with("display") && v.starts_with("none")) || (p.ends_with("visibility") && v.starts_with("hidden")) {
            return true;
        }
        i = at + 1;
    }
    false
}
pub fn block_text(d: &Dom, pg: &Page, b: &Block) -> String {
    let mut o = String::new();
    let mut i = b.n0 as usize;
    while i < b.n1 as usize {
        if !pg.dead.is_empty() && d.nodes[i].tag != Tag::Text {
            if let Some(e) = pg.dead_end(i) {
                i = e;
                continue;
            }
        }
        match d.nodes[i].tag {
            Tag::Text => crate::dom::decode(d.text(i), &mut o),
            Tag::Br => o.push('\n'),
            Tag::Script
            | Tag::Style
            | Tag::Select
            | Tag::Canvas
            | Tag::Object
            | Tag::Textarea
            | Tag::Annotation
            | Tag::Opt => {
                i = d.nodes[i].end as usize;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    o
}
