//! Zero-copy, single-pass HTML parser. Nodes live in one preorder arena:
//! a subtree is the contiguous range `i..end`, so every later pass is a linear scan.
use memchr::{memchr, memmem};

macro_rules! tags {
    ($($id:ident = $s:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum Tag { Other, Custom, Text, Root, $($id),* }
        const NAMES: &[&str] = &["", "", "#text", "#root", $($s),*];
        const LIST: &[(&str, Tag)] = &[$(($s, Tag::$id)),*];
        pub const NTAGS: usize = NAMES.len();
    };
}
tags! {
    A="a", Abbr="abbr", Address="address", Annotation="annotation", Article="article", Aside="aside", Audio="audio", B="b",
    Base="base", Blockquote="blockquote", Body="body", Br="br", Button="button", Canvas="canvas", Caption="caption", Center="center",
    Cite="cite", Code="code", Col="col", Colgroup="colgroup", Dd="dd", Del="del", Details="details", Dfn="dfn", Dialog="dialog",
    Div="div", Dl="dl", Dt="dt", Em="em", Embed="embed", Fieldset="fieldset", Figcaption="figcaption", Figure="figure",
    Font="font", Footer="footer", Form="form", Frame="frame", Frameset="frameset", H1="h1", H2="h2", H3="h3", H4="h4", H5="h5", H6="h6",
    Head="head", Header="header", Hgroup="hgroup", Hr="hr", Html="html", I="i", Iframe="iframe", Img="img", Input="input", Ins="ins",
    Kbd="kbd", Label="label", Legend="legend", Li="li", Link="link", Main="main", Mark="mark", Math="math", Menu="menu", Meta="meta",
    Nav="nav", Noembed="noembed", Noframes="noframes", Noscript="noscript", Object="object", Ol="ol", Optgroup="optgroup",
    Opt="option", P="p", Param="param", Picture="picture", Pre="pre", Q="q", S="s", Samp="samp", Script="script",
    Search="search", Section="section", Select="select", Small="small", Source="source", Span="span", Strike="strike",
    Strong="strong", Style="style", Sub="sub", Summary="summary", Sup="sup", Svg="svg", Table="table", Tbody="tbody", Td="td",
    Template="template", Textarea="textarea", Tfoot="tfoot", Th="th", Thead="thead", Time="time", Title="title", Tr="tr",
    Track="track", Tt="tt", U="u", Ul="ul", Var="var", Video="video", Wbr="wbr", Xmp="xmp",
}
impl Tag {
    #[inline]
    pub fn name(self) -> &'static str {
        NAMES[self as usize]
    }
    #[inline]
    pub fn heading(self) -> u8 {
        let d = (self as u8).wrapping_sub(Tag::H1 as u8);
        if d < 6 {
            d + 1
        } else {
            0
        }
    }
    #[inline]
    pub fn is_void(self) -> bool {
        use Tag::*;
        matches!(self, Base | Br | Col | Embed | Frame | Hr | Img | Input | Link | Meta | Param | Source | Track | Wbr)
    }
    /// Elements that break an inline run.
    #[inline]
    pub fn is_block(self) -> bool {
        use Tag::*;
        matches!(
            self,
            Custom
                | Root
                | Address
                | Article
                | Aside
                | Blockquote
                | Body
                | Caption
                | Center
                | Dd
                | Details
                | Dialog
                | Div
                | Dl
                | Dt
                | Fieldset
                | Figcaption
                | Figure
                | Footer
                | Form
                | Frameset
                | H1
                | H2
                | H3
                | H4
                | H5
                | H6
                | Head
                | Header
                | Hgroup
                | Hr
                | Html
                | Legend
                | Li
                | Main
                | Menu
                | Nav
                | Noscript
                | Ol
                | Optgroup
                | Opt
                | P
                | Pre
                | Search
                | Section
                | Select
                | Summary
                | Table
                | Tbody
                | Td
                | Template
                | Tfoot
                | Th
                | Thead
                | Tr
                | Ul
                | Xmp
                | Iframe
                | Video
                | Audio
                | Textarea
                | Title
        )
    }
    #[inline]
    fn closes_p(self) -> bool {
        use Tag::*;
        matches!(
            self,
            Address
                | Article
                | Aside
                | Blockquote
                | Center
                | Details
                | Dialog
                | Div
                | Dl
                | Dd
                | Dt
                | Fieldset
                | Figcaption
                | Figure
                | Footer
                | Form
                | H1
                | H2
                | H3
                | H4
                | H5
                | H6
                | Header
                | Hgroup
                | Hr
                | Li
                | Main
                | Menu
                | Nav
                | Ol
                | P
                | Pre
                | Search
                | Section
                | Summary
                | Table
                | Ul
                | Xmp
        )
    }
}

#[inline]
fn key(b: &[u8]) -> u64 {
    let mut k = 0u64;
    for &c in b {
        k = (k << 8) | (c | 0x20) as u64;
    }
    k
}
struct TagTable {
    slots: [(u64, Tag); 512],
}
#[inline]
fn slot(k: u64) -> usize {
    (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55) as usize
}
impl TagTable {
    fn new() -> Self {
        let mut t = TagTable { slots: [(0, Tag::Other); 512] };
        for &(s, id) in LIST {
            if s.len() <= 8 {
                let k = key(s.as_bytes());
                let mut i = slot(k);
                while t.slots[i].0 != 0 {
                    i = (i + 1) & 511;
                }
                t.slots[i] = (k, id);
            }
        }
        t
    }
    #[inline]
    fn get(&self, b: &[u8]) -> Tag {
        if b.len() <= 8 {
            let k = key(b);
            let mut i = slot(k);
            loop {
                let (s, t) = self.slots[i];
                if s == k {
                    return t;
                }
                if s == 0 {
                    break;
                }
                i = (i + 1) & 511;
            }
        } else if b.len() == 10 {
            if b.eq_ignore_ascii_case(b"blockquote") {
                return Tag::Blockquote;
            }
            if b.eq_ignore_ascii_case(b"figcaption") {
                return Tag::Figcaption;
            }
            if b.eq_ignore_ascii_case(b"annotation") {
                return Tag::Annotation;
            }
        }
        if memchr(b'-', b).is_some() {
            Tag::Custom
        } else {
            Tag::Other
        }
    }
}
fn table() -> &'static TagTable {
    static T: std::sync::OnceLock<TagTable> = std::sync::OnceLock::new();
    T.get_or_init(TagTable::new)
}

macro_rules! attrs {
    ($($id:ident = $s:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Attr { $($id),* }
        #[inline]
        fn attr_id(b: &[u8]) -> Option<Attr> {
            // reject cheaply on length + first letter before comparing
            $( if b.len() == $s.len() && (b[0] | 0x20) == $s.as_bytes()[0] && b.eq_ignore_ascii_case($s.as_bytes()) { return Some(Attr::$id); } )*
            None
        }
    };
}
attrs! {
    Class="class", Id="id", Href="href", Style="style", Src="src", Alt="alt", Role="role", Type="type", Name="name", Content="content",
    Property="property", Itemprop="itemprop", Itemtype="itemtype", Rel="rel", Datetime="datetime", Title="title", Hidden="hidden", Lang="lang", AriaHidden="aria-hidden", AriaLabel="aria-label",
    Srcset="srcset", DataSrc="data-src", DataSrcset="data-srcset", DataLazySrc="data-lazy-src", DataOriginal="data-original",
    DataLang="data-lang", DataLanguage="data-language", Width="width", Height="height", Start="start", Colspan="colspan", Rowspan="rowspan",
    Encoding="encoding", Charset="charset", HttpEquiv="http-equiv", Alttext="alttext", DataTestid="data-testid", Shadow="shadowrootmode",
    Poster="poster", Open="open", Checked="checked", DataLine="data-line-number", Display="display", DataCallout="data-callout", DataMath="data-math", Language="language", DataTex="data-tex", DataLatex="data-latex", Onclick="onclick", DataLazy="data-lazy", DataImageLoader="data-image-loader", DataActualsrc="data-actualsrc", DataHiRes="data-hi-res-src", DataFullUrl="data-full-url", DataLazyload="data-lazyload", Notation="notation", Columnalign="columnalign", DataDefinition="data-definition", TagName="\u{1}",
}

#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub tag: Tag,
    pub parent: u32,
    /// One past the last descendant.
    pub end: u32,
    /// Text: byte range. Element: attribute range.
    pub a: u32,
    pub b: u32,
}

#[derive(Default)]
pub struct Dom<'a> {
    pub src: &'a str,
    pub nodes: Vec<Node>,
    pub attrs: Vec<(Attr, &'a str)>,
    /// Bodies of scripts worth keeping (JSON-LD, framework state), with their type attribute or id.
    pub scripts: Vec<(&'a str, &'a str)>,
}

struct Open {
    node: u32,
    tag: Tag,
    closed: bool,
}

const MAX_DEPTH: usize = 400;

impl<'a> Dom<'a> {
    #[inline]
    pub fn attr(&self, i: usize, a: Attr) -> Option<&'a str> {
        let n = &self.nodes[i];
        if n.tag == Tag::Text {
            return None;
        }
        self.attrs[n.a as usize..n.b as usize].iter().find(|x| x.0 == a).map(|x| x.1)
    }
    #[inline]
    pub fn text(&self, i: usize) -> &'a str {
        let n = &self.nodes[i];
        &self.src[n.a as usize..n.b as usize]
    }
    pub fn children(&self, i: usize) -> Children<'_, 'a> {
        Children { d: self, i: i + 1, end: self.nodes[i].end as usize }
    }

    pub fn parse(src: &'a str) -> Dom<'a> {
        let tt = table();
        let s = src.as_bytes();
        let n = s.len();
        let mut d = Dom {
            src,
            nodes: Vec::with_capacity(n / 40 + 16),
            attrs: Vec::with_capacity(n / 60 + 16),
            scripts: Vec::new(),
        };
        d.nodes.push(Node { tag: Tag::Root, parent: 0, end: 0, a: 0, b: 0 });
        let mut st: Vec<Open> = Vec::with_capacity(64);
        st.push(Open { node: 0, tag: Tag::Root, closed: false });
        let mut cnt = [0u32; NTAGS];
        let mut seen = [false; NTAGS];
        let mut svg_unclosed = false;
        let mut foreign = 0u32; // depth inside <math>
        let mut i = 0usize;
        while i < n {
            // ---- text run ----
            let lt = memchr(b'<', &s[i..]).map_or(n, |k| i + k);
            let mut j = lt;
            // "<" not followed by a tag opener is literal text
            while j < n && !matches!(s.get(j + 1), Some(b'a'..=b'z' | b'A'..=b'Z' | b'/' | b'!' | b'?')) {
                j = memchr(b'<', &s[j + 1..]).map_or(n, |k| j + 1 + k);
            }
            if j > i {
                let top = st.last().unwrap().tag;
                let blank = s[i..j].iter().all(|c| c.is_ascii_whitespace());
                // whitespace between structural elements carries nothing
                if !(blank
                    && matches!(
                        top,
                        Tag::Root
                            | Tag::Html
                            | Tag::Head
                            | Tag::Table
                            | Tag::Tbody
                            | Tag::Tr
                            | Tag::Ul
                            | Tag::Ol
                            | Tag::Thead
                    ))
                {
                    if !blank && top == Tag::Head {
                        pop_to(&mut d, &mut st, &mut cnt, Tag::Head);
                    }
                    d.nodes.push(Node {
                        tag: Tag::Text,
                        parent: st.last().unwrap().node,
                        end: d.nodes.len() as u32 + 1,
                        a: i as u32,
                        b: j as u32,
                    });
                }
                i = j;
                if i >= n {
                    break;
                }
            }
            // ---- markup ----
            match s[i + 1] {
                b'!' => {
                    if s[i..].starts_with(b"<!--") {
                        let from = i + 4;
                        if s[from..].starts_with(b">") {
                            i = from + 1;
                        } else if s[from..].starts_with(b"->") {
                            i = from + 2;
                        } else {
                            i = match memmem::find(&s[from..], b"-->") {
                                Some(k) => from + k + 3,
                                None => memchr(b'>', &s[from..]).map_or(n, |k| from + k + 1),
                            };
                        }
                    } else if s[i..].starts_with(b"<![CDATA[") && foreign > 0 {
                        i = memmem::find(&s[i..], b"]]>").map_or(n, |k| i + k + 3);
                    } else {
                        i = memchr(b'>', &s[i..]).map_or(n, |k| i + k + 1);
                    }
                    continue;
                }
                b'?' => {
                    i = memchr(b'>', &s[i..]).map_or(n, |k| i + k + 1);
                    continue;
                }
                b'/' => {
                    let b = i + 2;
                    let gt = memchr(b'>', &s[b..]).map_or(n, |k| b + k);
                    let e = s[b..gt].iter().position(|c| c.is_ascii_whitespace() || *c == b'/').map_or(gt, |k| b + k);
                    i = (gt + 1).min(n);
                    if e == b {
                        continue;
                    }
                    let t = tt.get(&s[b..e]);
                    if t == Tag::Math {
                        foreign = foreign.saturating_sub(1);
                    }
                    if t == Tag::P && cnt[t as usize] == 0 {
                        continue;
                    }
                    if t == Tag::Br {
                        push_el(&mut d, &st, Tag::Br);
                        continue;
                    }
                    close(&mut d, &mut st, &mut cnt, t);
                    continue;
                }
                _ => {}
            }
            // ---- start tag ----
            let b = i + 1;
            let mut p = b;
            while p < n && !matches!(s[p], b' ' | b'\t' | b'\n' | b'\r' | 0x0c | b'/' | b'>') {
                p += 1;
            }
            let t = tt.get(&s[b..p]);
            let a0 = d.attrs.len();
            if foreign > 0 || src[b..p].starts_with("mjx-") {
                d.attrs.push((Attr::TagName, &src[b..p]));
            }
            let mut selfclose = false;
            // attributes
            loop {
                while p < n && (s[p].is_ascii_whitespace() || s[p] == b'/') {
                    selfclose = s[p] == b'/';
                    p += 1;
                }
                if p >= n {
                    break;
                }
                if s[p] == b'>' {
                    p += 1;
                    break;
                }
                selfclose = false;
                let ns = p;
                p += 1;
                while p < n && !matches!(s[p], b'=' | b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r' | 0x0c) {
                    p += 1;
                }
                let ne = p;
                while p < n && s[p].is_ascii_whitespace() {
                    p += 1;
                }
                let (mut vs, mut ve) = (p, p);
                if p < n && s[p] == b'=' {
                    p += 1;
                    while p < n && s[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < n && (s[p] == b'"' || s[p] == b'\'') {
                        let q = s[p];
                        vs = p + 1;
                        ve = memchr(q, &s[vs..]).map_or(n, |k| vs + k);
                        p = (ve + 1).min(n);
                    } else {
                        vs = p;
                        while p < n && !s[p].is_ascii_whitespace() && s[p] != b'>' {
                            p += 1;
                        }
                        ve = p;
                    }
                }
                if let Some(id) = attr_id(&s[ns..ne]) {
                    if let (true, true) = (src.is_char_boundary(vs), src.is_char_boundary(ve)) {
                        d.attrs.push((id, &src[vs..ve]));
                    }
                }
            }
            i = p;
            // raw text elements
            match t {
                Tag::Script
                | Tag::Style
                | Tag::Textarea
                | Tag::Title
                | Tag::Xmp
                | Tag::Iframe
                | Tag::Noembed
                | Tag::Noframes => {
                    let (te, next) = raw_end(s, i, t.name().as_bytes(), cnt[Tag::Noscript as usize] > 0);
                    match t {
                        Tag::Script => {
                            let at = &d.attrs[a0..];
                            let ty = at.iter().find(|x| x.0 == Attr::Type).map_or("", |x| x.1);
                            let id = at.iter().find(|x| x.0 == Attr::Id).map_or("", |x| x.1);
                            if ty.starts_with("math/") {
                                // MathJax source: keep in document order as an annotation
                                let k = d.nodes.len() as u32;
                                let par = st.last().unwrap().node;
                                let al = d.attrs.len() as u32;
                                d.nodes.push(Node { tag: Tag::Script, parent: par, end: k + 2, a: a0 as u32, b: al });
                                d.nodes.push(Node { tag: Tag::Text, parent: k, end: k + 2, a: i as u32, b: te as u32 });
                                i = next;
                                continue;
                            }
                            if ty.contains("ld+json") {
                                d.scripts.push(("ld", &src[i..te]));
                            } else if id == "__NEXT_DATA__" || id == "__NUXT_DATA__" {
                                d.scripts.push((id, &src[i..te]));
                            }
                            d.attrs.truncate(a0);
                        }
                        Tag::Title | Tag::Xmp => {
                            if t == Tag::Title && std::mem::replace(&mut seen[Tag::Title as usize], true) {
                                d.attrs.truncate(a0);
                                i = next;
                                continue;
                            }
                            let k = push_el_a(&mut d, &st, if t == Tag::Xmp { Tag::Pre } else { t }, a0);
                            d.nodes.push(Node { tag: Tag::Text, parent: k, end: k + 2, a: i as u32, b: te as u32 });
                            d.nodes[k as usize].end = k + 2;
                        }
                        Tag::Iframe => {
                            push_el_a(&mut d, &st, t, a0);
                        }
                        _ => d.attrs.truncate(a0),
                    }
                    i = next;
                    continue;
                }
                Tag::Svg => {
                    d.attrs.truncate(a0);
                    if !selfclose && !svg_unclosed {
                        // skip to the matching </svg>
                        let mut depth = 1;
                        let mut q = i;
                        let f = memmem::Finder::new(b"svg");
                        loop {
                            match f.find(&s[q..]) {
                                // no matching end tag anywhere ahead: never scan for one again
                                None => {
                                    svg_unclosed = true;
                                    break;
                                }
                                Some(k) => {
                                    let at = q + k;
                                    q = at + 3;
                                    if at >= 2 && s[at - 1] == b'/' && s[at - 2] == b'<' {
                                        depth -= 1;
                                    } else if s[at - 1] == b'<' && matches!(s.get(q), Some(b' ' | b'>' | b'\n')) {
                                        let g = memchr(b'>', &s[q..]).map_or(n, |x| q + x);
                                        if s[g - 1] != b'/' {
                                            depth += 1;
                                        }
                                    }
                                    if depth == 0 {
                                        i = memchr(b'>', &s[q..]).map_or(n, |x| q + x + 1);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }
                _ => {}
            }
            // ---- tree construction ----
            use Tag::*;
            if cnt[Head as usize] > 0 && !matches!(t, Base | Link | Meta | Noscript | Template | Head | Html) {
                pop_to(&mut d, &mut st, &mut cnt, Head);
            }
            // duplicate structural tags are ignored, the first one wins
            if matches!(t, Html | Head | Body)
                && (std::mem::replace(&mut seen[t as usize], true) || cnt[Body as usize] > 0)
            {
                d.attrs.truncate(a0);
                continue;
            }
            if t.closes_p() && cnt[P as usize] > 0 {
                close_in_scope(&mut d, &mut st, &mut cnt, &[P], &[Table, Td, Th, Caption, Button, Object, Template]);
            }
            match t {
                Li => close_item(&mut d, &mut st, &mut cnt, &[Li], &[Ul, Ol, Menu]),
                Dd | Dt => close_item(&mut d, &mut st, &mut cnt, &[Dd, Dt], &[Dl]),
                Td | Th => close_in_scope(&mut d, &mut st, &mut cnt, &[Td, Th], &[Table]),
                Tr => {
                    close_in_scope(&mut d, &mut st, &mut cnt, &[Tr], &[Table]);
                    close_in_scope(&mut d, &mut st, &mut cnt, &[Caption, Colgroup], &[Table])
                }
                Tbody | Thead | Tfoot => {
                    close_in_scope(&mut d, &mut st, &mut cnt, &[Tbody, Thead, Tfoot, Caption, Colgroup], &[Table])
                }
                Opt => close_in_scope(&mut d, &mut st, &mut cnt, &[Opt], &[Select, Optgroup]),
                Optgroup => close_in_scope(&mut d, &mut st, &mut cnt, &[Optgroup], &[Select]),
                A => close_in_scope(&mut d, &mut st, &mut cnt, &[A], &[Table, Td, Th, Div, Li, Section, Article, P]),
                Button => close_in_scope(&mut d, &mut st, &mut cnt, &[Button], &[Table, Td, Th, Div]),
                H1 | H2 | H3 | H4 | H5 | H6 if st.last().unwrap().tag.heading() > 0 => {
                    let x = st.last().unwrap().tag;
                    pop_to(&mut d, &mut st, &mut cnt, x);
                }
                _ => {}
            }
            if matches!(t, Td | Th) && matches!(st.last().unwrap().tag, Table | Tbody | Thead | Tfoot) {
                // implied row
                let at = d.attrs.len();
                let k = push_el_a(&mut d, &st, Tr, at);
                cnt[Tr as usize] += 1;
                st.push(Open { node: k, tag: Tr, closed: false });
            }
            let k = push_el_a(&mut d, &st, t, a0);
            if t.is_void() || (selfclose && foreign > 0) {
                continue;
            }
            if t == Math {
                foreign += 1;
            }
            if st.len() < MAX_DEPTH {
                cnt[t as usize] += 1;
                st.push(Open { node: k, tag: t, closed: false });
            }
        }
        while !st.is_empty() {
            pop(&mut d, &mut st, &mut cnt);
        }
        d
    }
}

#[inline]
fn push_el(d: &mut Dom, st: &[Open], t: Tag) -> u32 {
    let a = d.attrs.len();
    push_el_a(d, st, t, a)
}
#[inline]
fn push_el_a(d: &mut Dom, st: &[Open], t: Tag, a0: usize) -> u32 {
    let k = d.nodes.len() as u32;
    d.nodes.push(Node { tag: t, parent: st.last().unwrap().node, end: k + 1, a: a0 as u32, b: d.attrs.len() as u32 });
    k
}
#[inline]
fn pop(d: &mut Dom, st: &mut Vec<Open>, cnt: &mut [u32; NTAGS]) {
    let o = st.pop().unwrap();
    d.nodes[o.node as usize].end = d.nodes.len() as u32;
    if o.tag != Tag::Root {
        cnt[o.tag as usize] -= 1;
    }
    // inline elements whose end tag was seen while something was still open inside them
    while st.last().is_some_and(|x| x.closed) {
        let o = st.pop().unwrap();
        d.nodes[o.node as usize].end = d.nodes.len() as u32;
        cnt[o.tag as usize] -= 1;
    }
}
fn pop_to(d: &mut Dom, st: &mut Vec<Open>, cnt: &mut [u32; NTAGS], t: Tag) {
    let Some(at) = st.iter().rposition(|o| o.tag == t) else { return };
    while st.len() > at.max(1) {
        pop(d, st, cnt);
    }
}
fn close_in_scope(d: &mut Dom, st: &mut Vec<Open>, cnt: &mut [u32; NTAGS], ts: &[Tag], stop: &[Tag]) {
    if ts.iter().all(|t| cnt[*t as usize] == 0) {
        return;
    }
    for at in (1..st.len()).rev() {
        if ts.contains(&st[at].tag) && !st[at].closed {
            while st.len() > at {
                pop(d, st, cnt);
            }
            return;
        }
        if stop.contains(&st[at].tag) {
            return;
        }
    }
}
fn close_item(d: &mut Dom, st: &mut Vec<Open>, cnt: &mut [u32; NTAGS], ts: &[Tag], stop: &[Tag]) {
    if ts.iter().all(|t| cnt[*t as usize] == 0) {
        return;
    }
    for at in (1..st.len()).rev() {
        let t = st[at].tag;
        if ts.contains(&t) {
            while st.len() > at {
                pop(d, st, cnt);
            }
            return;
        }
        if stop.contains(&t) || (t.is_block() && !matches!(t, Tag::Address | Tag::Div | Tag::P)) {
            return;
        }
    }
}
fn close(d: &mut Dom, st: &mut Vec<Open>, cnt: &mut [u32; NTAGS], t: Tag) {
    use Tag::*;
    if matches!(t, Html | Body) || cnt[t as usize] == 0 {
        return;
    }
    let block = t.is_block() && t != Custom;
    let heading = t.heading() > 0;
    let anon = matches!(t, Other | Custom);
    for at in (1..st.len()).rev() {
        let o = &st[at];
        let same = o.tag == t || (heading && o.tag.heading() > 0);
        if same && !o.closed {
            while st.len() > at {
                pop(d, st, cnt);
            }
            return;
        }
        let barrier = match t {
            Table => false,
            Tr | Tbody | Thead | Tfoot | Td | Th | Caption => o.tag == Table,
            Li => matches!(o.tag, Ul | Ol | Table | Td | Th),
            _ => matches!(o.tag, Table | Td | Th | Caption | Template),
        };
        if barrier {
            return;
        }
        if !block && o.tag.is_block() {
            // misnested inline end tag: remember it, close once the block inside is done
            if let Some(x) = st[..at].iter().rposition(|o| o.tag == t && !o.closed) {
                if !anon {
                    st[x].closed = true;
                }
            }
            return;
        }
    }
}
/// Where the raw text that starts at `from` ends, and where the markup goes on.
/// Browsers read noscript as raw text too, so its end tag also ends whatever was left open inside.
fn raw_end(s: &[u8], from: usize, name: &[u8], noscript: bool) -> (usize, usize) {
    let n = s.len();
    let ends = |at: usize, name: &[u8]| {
        let e = at + 2 + name.len();
        e <= n
            && s[at + 2..e].eq_ignore_ascii_case(name)
            && s.get(e).is_none_or(|c| matches!(c, b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r'))
    };
    let mut i = from;
    while let Some(k) = memmem::find(&s[i..], b"</") {
        let at = i + k;
        if ends(at, name) {
            return (at, memchr(b'>', &s[at..]).map_or(n, |x| at + x + 1));
        }
        if noscript && ends(at, b"noscript") {
            return (at, at);
        }
        i = at + 2;
    }
    (n, n)
}

pub struct Children<'d, 'a> {
    d: &'d Dom<'a>,
    i: usize,
    end: usize,
}
impl Iterator for Children<'_, '_> {
    type Item = usize;
    #[inline]
    fn next(&mut self) -> Option<usize> {
        if self.i >= self.end {
            return None;
        }
        let c = self.i;
        self.i = self.d.nodes[c].end as usize;
        Some(c)
    }
}

/// Decode entities, appending to `out`. No whitespace handling.
pub fn decode(s: &str, out: &mut String) {
    let b = s.as_bytes();
    let mut i = 0;
    while let Some(k) = memchr(b'&', &b[i..]) {
        let at = i + k;
        out.push_str(&s[i..at]);
        let (len, ok) = entity(&s[at..], out);
        if ok {
            i = at + len;
        } else {
            out.push('&');
            i = at + 1;
        }
    }
    out.push_str(&s[i..]);
}
/// Decode one entity at the start of `s`; returns (bytes consumed, decoded).
fn entity(s: &str, out: &mut String) -> (usize, bool) {
    let b = s.as_bytes();
    if b.len() < 3 {
        return (0, false);
    }
    if b[1] == b'#' {
        let hex = b[2] | 0x20 == b'x';
        let mut i = if hex { 3 } else { 2 };
        let st = i;
        let mut v = 0u32;
        while i < b.len() && i < st + 8 {
            let c = (b[i] as char).to_digit(if hex { 16 } else { 10 });
            match c {
                Some(x) => v = v.saturating_mul(if hex { 16 } else { 10 }).saturating_add(x),
                None => break,
            }
            i += 1;
        }
        if i == st {
            return (0, false);
        }
        if b.get(i) == Some(&b';') {
            i += 1;
        }
        // windows-1252 leftovers, as browsers do
        const W: [u32; 32] = [
            0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D,
            0x17D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A,
            0x153, 0x9D, 0x17E, 0x178,
        ];
        if (0x80..0xA0).contains(&v) {
            v = W[(v - 0x80) as usize];
        }
        out.push(if v == 0 { '\u{FFFD}' } else { char::from_u32(v).unwrap_or('\u{FFFD}') });
        return (i, true);
    }
    let mut i = 1;
    while i < b.len() && i < 33 && b[i].is_ascii_alphanumeric() {
        i += 1;
    }
    if i == 1 {
        return (0, false);
    }
    let name = &s[1..i];
    let semi = b.get(i) == Some(&b';');
    if let Some(r) = crate::entities::lookup(name) {
        if semi || crate::entities::legacy(name) {
            out.push_str(r);
            return (i + semi as usize, true);
        }
    }
    if !semi {
        // legacy prefix match: "&ampfoo", "&nbspfoo"
        for l in (2..name.len()).rev() {
            if let (true, Some(r)) = (crate::entities::legacy(&name[..l]), crate::entities::lookup(&name[..l])) {
                out.push_str(r);
                return (l + 1, true);
            }
        }
    }
    (0, false)
}
pub fn decoded(s: &str) -> std::borrow::Cow<'_, str> {
    if memchr(b'&', s.as_bytes()).is_none() {
        return s.into();
    }
    let mut o = String::with_capacity(s.len());
    decode(s, &mut o);
    o.into()
}
