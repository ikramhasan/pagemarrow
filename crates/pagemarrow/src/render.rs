//! Renders the selected part of the DOM as Markdown, clean HTML or text.
use crate::blocks::Map;
use crate::dom::{decoded, Attr, Dom, Tag};
use crate::url;
use Tag::*;

pub struct Render<'d, 'a> {
    d: &'d Dom<'a>,
    /// cumulative count of kept leaves (text nodes, images, embeds)
    kc: Vec<u32>,
    has_block: Vec<bool>,
    base: String,
    pub links: bool,
    pub images: bool,
    html: bool,
    out: String,
    prefix: String,
    marker: Option<String>,
    tight: bool,
    link: Option<String>,
    splits: Map<u32, String>, // anchors that start a note inside a shared element -> label
    first_anchor: Map<u32, u32>,
    ref_open: bool,
    pub title: Option<String>, // heading to leave out because it is reported as metadata
    notes: Map<u32, String>,   // footnote target node -> label
    refs: Map<u32, String>,    // reference anchor node -> label
    backs: Map<&'a str, ()>,   // ids that links from a note back to its references point at
    seen_img: Vec<String>,
    /// Length of the outer prefix when a quote has just been opened, so the blank line before it is not quoted.
    fresh: Option<usize>,
    side: Vec<(String, String)>, // sidenotes collected while walking
    dead: &'d [(u32, u32)],
    listings: Vec<(usize, usize)>,
    in_note: Option<String>,
    in_heading: bool,
    whole: bool, // the heading is nothing but a button or its own permalink
}
fn cls<'a>(d: &Dom<'a>, i: usize) -> &'a str {
    d.attr(i, Attr::Class).unwrap_or("")
}
fn has(c: &str, ks: &[&str]) -> bool {
    ks.iter().any(|k| c.contains(k))
}
/// Visual duplicates of math that is also present as MathML or TeX.
pub fn math_shadow(c: &str) -> bool {
    has(c, &["katex-html", "MathJax_Preview", "mwe-math-fallback", "MathJax_SVG", "MathJax_CHTML"])
        || c == "MathJax"
        || c == "MJX_Assistive_MathML"
}
pub fn img_src<'a>(d: &Dom<'a>, i: usize) -> Option<std::borrow::Cow<'a, str>> {
    let good = |s: &&str| {
        let s = s.trim();
        !s.is_empty()
            && !s.starts_with("data:")
            && !s.starts_with("blob:")
            && !has(s, &["placeholder", "spacer.", "blank.gif", "1x1", "pixel.gif", "transparent.", "lazy_placeholder"])
    };
    let set = |s: &'a str| -> Option<&'a str> {
        let mut best = (0.0f32, None);
        let mut rest = s.trim();
        // candidates are separated by ", " but URLs may contain commas
        while !rest.is_empty() {
            let ue = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let (u, r) = rest.split_at(ue);
            let r = r.trim_start();
            let (u, desc, r) = if let Some(u2) = u.strip_suffix(',') {
                (u2, "", r)
            } else {
                let ce = r.find(',').unwrap_or(r.len());
                (u, r[..ce].trim(), r[ce..].trim_start_matches(',').trim_start())
            };
            let v = desc.trim_end_matches(['w', 'x']).parse::<f32>().unwrap_or(1.0);
            let v = if v > 2400.0 { 1.0 } else { v };
            if v > best.0 && !u.starts_with("data:") && !u.is_empty() {
                best = (v, Some(u));
            }
            rest = r;
        }
        best.1
    };
    let g = |a: Attr| d.attr(i, a);
    let direct = g(Attr::DataSrc)
        .filter(good)
        .or(g(Attr::DataLazySrc).filter(good))
        .or(g(Attr::DataOriginal).filter(good))
        .or(g(Attr::Src).filter(good))
        .or_else(|| {
            [
                Attr::DataLazy,
                Attr::DataImageLoader,
                Attr::DataActualsrc,
                Attr::DataHiRes,
                Attr::DataFullUrl,
                Attr::DataLazyload,
            ]
            .into_iter()
            .find_map(|a| g(a).filter(|s| s.contains(['/', '.'])).filter(good))
        });
    let r =
        direct.or_else(|| g(Attr::Srcset).and_then(set)).or_else(|| g(Attr::DataSrcset).and_then(set)).or_else(|| {
            let p = d.nodes[i].parent as usize;
            if d.nodes[p].tag != Picture {
                return None;
            }
            d.children(p)
                .filter(|&c| d.nodes[c].tag == Source)
                .find_map(|c| d.attr(c, Attr::Srcset).or(d.attr(c, Attr::DataSrcset)).and_then(set))
        });
    r.map(|s| decoded(s.trim()))
}
/// TeX kept in a data attribute by KaTeX/MathJax wrappers.
pub fn tex_attr(d: &Dom, i: usize) -> Option<(String, bool)> {
    let n = d.nodes[i];
    if n.b == n.a {
        return None;
    }
    let v = d
        .attr(i, Attr::DataTex)
        .or(d.attr(i, Attr::DataLatex))
        .or(d.attr(i, Attr::DataMath))
        .filter(|v| !v.is_empty() && *v != "true")?;
    Some((decoded(v).trim().to_string(), has(cls(d, i), &["display", "block"]) || n.tag == Div))
}
/// TeX behind an image: rendering services put it in the URL, publishers in alt.
fn tex_img(d: &Dom, i: usize) -> Option<(String, bool)> {
    let s = decoded(d.attr(i, Attr::Src)?);
    let alt = decoded(d.attr(i, Attr::Alt).unwrap_or("")).trim().to_string();
    let texy =
        |t: &str| t.contains('\\') && t.as_bytes().windows(2).any(|w| w[0] == b'\\' && w[1].is_ascii_alphabetic());
    let c = cls(d, i);
    if texy(&alt) {
        let t = alt.trim_matches('$').trim().to_string();
        let disp = t.starts_with("\\begin") || t.starts_with("\\displaystyle") || has(c, &["display", "block"]);
        return Some((t, disp));
    }
    let pct = |q: &str| {
        let b = q.as_bytes();
        let mut o = Vec::new();
        let mut k = 0;
        while k < b.len() {
            if b[k] == b'%' && k + 2 < b.len() {
                if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[k + 1..k + 3]).unwrap_or("zz"), 16) {
                    o.push(v);
                    k += 3;
                    continue;
                }
            }
            o.push(b[k]);
            k += 1;
        }
        String::from_utf8(o).ok()
    };
    if let Some(l) = s.rsplit('/').next().filter(|l| l.starts_with("%5C") || l.starts_with("%5c")) {
        if let Some(t) = pct(l).filter(|t| texy(t) && !t.ends_with(".png")) {
            return Some((t, false));
        }
    }
    if s.contains("codecogs.com") || s.contains("chart?cht=tx") || s.contains("latex.php") || s.contains("/latex") {
        let q = if let Some(k) = s.find("chl=") {
            &s[k + 4..]
        } else if let Some(k) = s.find("latex=") {
            s[k + 6..].split('&').next().unwrap()
        } else {
            s.split_once('?')?.1
        };
        let b = q.as_bytes();
        let mut o = Vec::new();
        let mut k = 0;
        while k < b.len() {
            if b[k] == b'%' && k + 2 < b.len() {
                if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[k + 1..k + 3]).unwrap_or("zz"), 16) {
                    o.push(v);
                    k += 3;
                    continue;
                }
            }
            o.push(if b[k] == b'+' && s.contains("latex.php") { b' ' } else { b[k] });
            k += 1;
        }
        let t = String::from_utf8(o).ok()?;
        if !t.trim().is_empty() {
            return Some((t.trim().to_string(), false));
        }
    }
    None
}
fn px(s: Option<&str>) -> Option<f32> {
    s.and_then(|x| x.trim().trim_end_matches("px").parse().ok())
}
/// Images that are decoration whatever surrounds them.
pub fn junk_img(d: &Dom, i: usize) -> bool {
    if tex_img(d, i).is_some() {
        return has(cls(d, i), &["mwe-math-fallback"]);
    }
    let small = |v: Option<f32>| v.is_some_and(|x| x < 48.0);
    if small(px(d.attr(i, Attr::Width))) || small(px(d.attr(i, Attr::Height))) {
        return true;
    }
    let c = cls(d, i);
    if math_shadow(c) || has(c, &["avatar", "emoji", "icon", "logo", "tracking", "pixel", "gravatar"]) {
        return true;
    }
    match img_src(d, i) {
        None => true,
        Some(s) => {
            has(
                &s,
                &[
                    "gravatar.com",
                    "/avatar",
                    "/emoji/",
                    "s.w.org/images/core/emoji",
                    "doubleclick",
                    "/pixel",
                    "facebook.com/tr",
                    "share-",
                    "/icons/",
                    "logo.svg",
                    "badge.svg",
                ],
            ) || (s.ends_with(".svg") && s.contains("icon"))
        }
    }
}
pub fn embed(d: &Dom, i: usize) -> Option<String> {
    let s = d.attr(i, Attr::Src).filter(|s| !s.is_empty() && *s != "about:blank").or(d.attr(i, Attr::DataSrc))?;
    for k in ["youtube.com/embed/", "youtube-nocookie.com/embed/"] {
        if let Some(p) = s.find(k) {
            let id: String =
                s[p + k.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
            if id.len() == 11 {
                return Some(format!("https://www.youtube.com/watch?v={id}"));
            }
        }
    }
    if let Some(p) = s.find("player.vimeo.com/video/") {
        let id: String = s[p + 23..].chars().take_while(|c| c.is_ascii_digit()).collect();
        return Some(format!("https://vimeo.com/{id}"));
    }
    None
}
const LANGS: &[&str] = &[
    "python",
    "javascript",
    "typescript",
    "rust",
    "go",
    "java",
    "ruby",
    "bash",
    "shell",
    "json",
    "yaml",
    "html",
    "css",
    "sql",
    "cpp",
    "c",
    "php",
    "kotlin",
    "swift",
    "haskell",
    "scala",
    "lua",
    "perl",
    "xml",
    "toml",
    "js",
    "ts",
    "jsx",
    "tsx",
    "sh",
    "py",
    "rb",
    "csharp",
    "clojure",
    "elixir",
    "dockerfile",
    "diff",
    "ini",
    "makefile",
    "r",
    "lean",
    "http",
    "graphql",
    "zig",
    "nix",
    "ocaml",
    "julia",
    "dart",
    "powershell",
    "markdown",
    "scss",
    "vue",
    "svelte",
];
/// Equal up to punctuation and case, or one is the other plus a site name.
pub fn same_title(a: &str, b: &str) -> bool {
    let n =
        |s: &str| decoded(s).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let (a, b) = (n(a), n(b));
    !a.is_empty()
        && (a == b
            || a.chars().count() > 9 && b.starts_with(&a)
            || b.chars().count() > 9 && a.starts_with(&b) && a.len() < b.len() * 3 / 2)
}
fn block_of(d: &Dom, mut t: usize) -> usize {
    while !matches!(d.nodes[t].tag, Li | P | Div | Dd | Td | Aside | Root | Body) {
        t = d.nodes[t].parent as usize;
    }
    t
}
/// Pairs of (reference node, note element, note anchor, label). `on` tells whether a reference is part of the content.
pub fn find_notes(d: &Dom, base: &str, on: impl Fn(usize) -> bool) -> Vec<(u32, u32, u32, String)> {
    let n = d.nodes.len();
    let mut want: Vec<(u32, String, String)> = Vec::new();
    let mut sups: Vec<(u32, String)> = Vec::new(); // unlinked "text<sup>1</sup>"
    let mut leads: Vec<(u32, String)> = Vec::new(); // "<p><sup>1</sup> The note"
    let num = |l: &str| !l.is_empty() && l.len() <= 3 && l.bytes().all(|c| c.is_ascii_digit());
    for i in 1..n {
        let t = d.nodes[i].tag;
        if t == A {
            let Some(h) = d.attr(i, Attr::Href) else { continue };
            let p = d.nodes[i].parent as usize;
            // script-driven references name their target elsewhere
            let js = d
                .attr(i, Attr::Onclick)
                .and_then(|o| o.split(['\'', '"']).find(|x| x.starts_with("footnote")))
                .or(d.attr(p, Attr::DataDefinition));
            let (k, id) = match (js, h.find('#')) {
                (Some(x), _) => (0, x),
                (None, Some(k)) => (k, &h[k + 1..]),
                _ => continue,
            };
            if id.is_empty()
                || (k > 0
                    && !base.starts_with(h[..k].trim_end_matches('/'))
                    && !has(id, &["fn", "note", "bib", "cite"]))
                || !on(i)
            {
                continue;
            }
            let t = crate::meta::text(d, i, 24);
            let l = t.trim().trim_matches(|c| matches!(c, '[' | ']' | '(' | ')'));
            if l.is_empty()
                || l.len() > 4
                || !(l.bytes().all(|c| c.is_ascii_digit())
                    || matches!(l, "*" | "†" | "‡" | "§")
                    || t.trim().starts_with('[') && letter(l))
            {
                continue;
            }
            let sup = d.nodes[p].tag == Sup
                || d.nodes[d.nodes[p].parent as usize].tag == Sup
                || d.children(i).any(|c| d.nodes[c].tag == Sup);
            if !(js.is_some()
                || sup
                || has(cls(d, i), &["footnote", "noteref", "fn-ref", "fnref", "reference"])
                || has(id, &["fn", "note", "ftn", "cite", "ref", "bib"])
                || t.trim().starts_with('['))
            {
                continue;
            }
            want.push((i as u32, id.to_string(), l.to_string()));
        } else if matches!(t, Sup | Strong | B) && d.nodes[i].end as usize <= i + 5 {
            let x = crate::meta::text(d, i, 8);
            let l = x.trim().trim_matches(['[', ']', '.', ')']).to_string();
            if !num(&l) || (i + 1..d.nodes[i].end as usize).any(|j| d.nodes[j].tag == A) || !on(i) {
                continue;
            }
            let mut p = i;
            let mut lead = true;
            loop {
                let q = d.nodes[p].parent as usize;
                if d.children(q).take_while(|&c| c < p).any(|c| d.nodes[c].tag != Text || !d.text(c).trim().is_empty())
                {
                    lead = false;
                    break;
                }
                p = q;
                if d.nodes[p].tag.is_block() || p == 0 {
                    break;
                }
            }
            if lead {
                if matches!(d.nodes[p].tag, P | Li | Div | Dd) {
                    leads.push((p as u32, l));
                }
            } else if t == Sup {
                sups.push((i as u32, l));
            }
        }
    }
    let mut out: Vec<(u32, u32, u32, String)> = Vec::new();
    if want.is_empty() && sups.is_empty() {
        return out;
    }
    let mut ids: Map<&str, u32> = Map::default();
    for i in 1..n {
        if d.nodes[i].tag == Text {
            continue;
        }
        if let Some(x) = d.attr(i, Attr::Id).or(if d.nodes[i].tag == A { d.attr(i, Attr::Name) } else { None }) {
            ids.entry(x).or_insert(i as u32);
        }
    }
    // the same symbol for every note ("*") cannot serve as a label
    let sym = want.iter().filter(|w| !num(&w.2)).count() > 1
        && want.iter().filter(|w| !num(&w.2)).any(|w| want.iter().any(|v| v.2 == w.2 && v.1 != w.1));
    let mut seq = 0;
    for (a, id, l) in want {
        // Word drops the target ids, but the note still links back to "..ref" + n
        let back = || {
            let r = if id.contains("ftnref") { return None } else { id.replacen("ftn", "ftnref", 1) };
            if r == id {
                return None;
            }
            (a as usize + 1..n)
                .find(|&j| {
                    d.nodes[j].tag == A
                        && d.attr(j, Attr::Href)
                            .is_some_and(|h| h.strip_suffix(r.as_str()).is_some_and(|x| x.ends_with('#')))
                })
                .map(|j| j as u32)
        };
        let Some(t0) = ids.get(id.as_str()).copied().or_else(back) else { continue };
        let mut t = block_of(d, t0 as usize);
        // "<h5>(1)</h5><p>The note</p>"
        {
            let mut p = t0 as usize;
            while p != t && d.nodes[p].tag.heading() == 0 {
                p = d.nodes[p].parent as usize;
            }
            if p != t {
                if let Some(x) = d.children(d.nodes[p].parent as usize).find(|&c| c > p && d.nodes[c].tag != Text) {
                    t = x;
                }
            }
        }
        if matches!(d.nodes[t].tag, Root | Body) || t <= a as usize && d.nodes[t].end > a {
            continue;
        }
        // a reference pointing back up is the note's own backlink
        let inside = |x: u32, t: usize| t <= x as usize && x < d.nodes[t].end;
        if t < a as usize && out.iter().any(|x| x.3 == l || inside(a, x.1 as usize) && inside(x.0, t)) {
            continue;
        }
        let l = if sym && !num(&l) {
            match out.iter().find(|x| x.1 == t as u32) {
                Some(x) => x.3.clone(),
                None => {
                    seq += 1;
                    seq.to_string()
                }
            }
        } else {
            l
        };
        out.push((a, t as u32, t0, l));
    }
    if !out.is_empty() || sups.is_empty() {
        return out;
    }
    // no links: match by id convention, by list position in a notes container, or by a leading number
    let lists: Vec<usize> = (1..n)
        .filter(|&i| d.nodes[i].tag == Ol)
        .filter(|&i| {
            let mut p = i;
            (0..3).any(|_| {
                let hit = d.nodes[p].tag == Aside || has(cls(d, p), &["footnote", "endnote", "sidenote"]);
                p = d.nodes[p].parent as usize;
                hit
            })
        })
        .collect();
    for (r, l) in sups {
        let k: usize = l.parse().unwrap_or(0);
        let t = ["fn", "fn-", "fn:", "footnote-", "footnote", "note-", "ft-"]
            .iter()
            .find_map(|p| ids.get(format!("{p}{l}").as_str()).copied())
            .map(|x| block_of(d, x as usize))
            .filter(|&t| t > 0 && !(t < r as usize && d.nodes[t].end > r))
            .or_else(|| {
                lists.iter().find_map(|&o| {
                    let s = d.attr(o, Attr::Start).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
                    d.children(o).filter(|&c| d.nodes[c].tag == Li).nth(k.checked_sub(s)?)
                })
            })
            .or_else(|| leads.iter().find(|x| x.1 == l && x.0 > r).map(|x| x.0 as usize));
        if let Some(t) = t {
            if !matches!(d.nodes[t].tag, Root | Body) {
                out.push((r, t as u32, t as u32, l));
            }
        }
    }
    out
}
/// "[a]": explanatory notes beside numbered sources.
fn letter(l: &str) -> bool {
    l.len() == 1 && l.as_bytes()[0].is_ascii_lowercase()
}
fn is_backref(t: &str) -> bool {
    matches!(
        t.trim(),
        "↩" | "↩︎" | "↑" | "^" | "⏎" | "↵" | "Jump up" | "Back" | "back" | "[back]" | "⬆" | "return" | "Return" | "↩️"
    )
}

impl<'d, 'a> Render<'d, 'a> {
    /// `keep` marks text nodes, images and embeds that belong to the content.
    pub fn new(
        d: &'d Dom<'a>,
        keep: &[bool],
        base: &str,
        html: bool,
        links: bool,
        images: bool,
        dead: &'d [(u32, u32)],
    ) -> Self {
        let n = d.nodes.len();
        let mut kc = Vec::with_capacity(n + 1);
        let mut a = 0;
        kc.push(0);
        for k in keep {
            a += *k as u32;
            kc.push(a);
        }
        let mut has_block = vec![false; n];
        for i in (1..n).rev() {
            let t = d.nodes[i].tag;
            if t.is_block() && t != Custom && t != Noscript || has_block[i] {
                has_block[d.nodes[i].parent as usize] = true;
            }
        }
        let mut r = Render {
            d,
            kc,
            has_block,
            base: base.to_string(),
            links,
            images,
            html,
            out: String::with_capacity(4096),
            prefix: String::new(),
            marker: None,
            tight: false,
            link: None,
            splits: Map::default(),
            first_anchor: Map::default(),
            ref_open: false,
            title: None,
            notes: Map::default(),
            refs: Map::default(),
            backs: Map::default(),
            seen_img: Vec::new(),
            fresh: None,
            side: Vec::new(),
            dead,
            in_note: None,
            in_heading: false,
            whole: false,
            listings: Vec::new(),
        };
        r.footnotes();
        r
    }
    /// Elements to write as code, with their number of lines.
    pub fn listings(mut self, l: Vec<(usize, usize)>) -> Self {
        self.listings = l;
        self
    }
    pub fn without(mut self, title: Option<String>) -> Self {
        self.title = title;
        self
    }
    #[inline]
    fn kept(&self, i: usize) -> bool {
        self.kc[self.d.nodes[i].end as usize] > self.kc[i]
    }
    fn footnotes(&mut self) {
        let found = find_notes(self.d, &self.base, |i| self.kept(i));
        if found.is_empty() {
            return;
        }
        self.backlinks(&found);
        for (a, t, anchor, l) in found {
            if !self.kept(t as usize) || self.note_len(t as usize) > 80 {
                continue;
            }
            match self.notes.get(&t) {
                // several notes share one element: each starts at its own anchor
                Some(x) if *x != l => {
                    if anchor != t {
                        self.splits.insert(anchor, l.clone());
                    } else {
                        continue;
                    }
                }
                Some(_) => {}
                None => {
                    self.notes.insert(t, l.clone());
                    if anchor != t {
                        self.first_anchor.insert(t, anchor);
                    }
                }
            }
            self.refs.insert(a, l);
        }
        // the element-level label is wrong once the element holds more than one note
        let multi: Vec<u32> = self.splits.keys().map(|&a| block_of(self.d, a as usize) as u32).collect();
        for t in multi {
            if let Some(l) = self.notes.remove(&t) {
                if let Some(&a) = self.first_anchor.get(&t) {
                    self.splits.insert(a, l);
                }
            }
        }
    }
    fn backlinks(&mut self, found: &[(u32, u32, u32, String)]) {
        let d = self.d;
        let ids: Map<&str, ()> =
            found.iter().flat_map(|x| [x.1, x.2]).filter_map(|i| Some((d.attr(i as usize, Attr::Id)?, ()))).collect();
        for i in 1..d.nodes.len() {
            let to = if d.nodes[i].tag == A { d.attr(i, Attr::Href) } else { None };
            if !to.and_then(|h| h.rsplit_once('#')).is_some_and(|h| ids.contains_key(h.1)) {
                continue;
            }
            let mut p = i;
            while !d.nodes[p].tag.is_block() && p != 0 {
                if let Some(x) = d.attr(p, Attr::Id).filter(|x| !ids.contains_key(x)) {
                    self.backs.insert(x, ());
                }
                p = d.nodes[p].parent as usize;
            }
        }
    }
    fn is_back(&self, i: usize) -> bool {
        self.d.nodes[i].tag == A
            && self.d.attr(i, Attr::Href).and_then(|h| h.rsplit_once('#')).is_some_and(|h| self.backs.contains_key(h.1))
    }
    /// Kept leaves of a note without its backlinks: a popular source has one for every time it is cited.
    fn note_len(&self, t: usize) -> usize {
        let e = self.d.nodes[t].end as usize;
        let (mut i, mut k) = (t, (self.kc[e] - self.kc[t]) as usize);
        while k > 80 && i < e {
            if self.is_back(i) {
                k -= (self.kc[self.d.nodes[i].end as usize] - self.kc[i]) as usize;
                i = self.d.nodes[i].end as usize;
            } else {
                // the spaces between backlinks
                k -= (self.d.nodes[i].tag == Text && self.kc[i + 1] > self.kc[i] && self.d.text(i).trim().is_empty())
                    as usize;
                i += 1;
            }
        }
        k
    }
    /// Everything kept under a heading is footnotes, which carry their own labels.
    fn heads_notes(&self, i: usize) -> bool {
        if self.notes.is_empty() && self.splits.is_empty() {
            return false;
        }
        let e = self.d.nodes[i].end as usize;
        let Some(j) = (e..self.d.nodes.len()).find(|&j| self.kc[j + 1] > self.kc[j]) else { return false };
        let t = crate::meta::text(self.d, i, 40).trim().trim_end_matches(':').to_lowercase();
        if !matches!(
            t.as_str(),
            "footnotes"
                | "footnote"
                | "notes"
                | "sidenotes"
                | "references"
                | "endnotes"
                | "citations"
                | "fußnoten"
                | "notas"
                | "bibliography"
        ) {
            return false;
        }
        let mut p = j;
        for _ in 0..12 {
            if self.notes.contains_key(&(p as u32)) || self.splits.contains_key(&(p as u32)) {
                return true;
            }
            p = self.d.nodes[p].parent as usize;
            if p == 0 {
                break;
            }
        }
        false
    }
    pub fn run(mut self) -> String {
        self.kids(0, 0);
        for (l, b) in std::mem::take(&mut self.side) {
            self.out.push_str(&format!("\n\n[^{l}]: {b}"));
        }
        let mut o = std::mem::take(&mut self.out);
        let l = o.trim_end().len();
        o.truncate(l);
        if !o.is_empty() {
            o.push('\n');
        }
        o
    }
    fn href(&self, h: &str) -> Option<String> {
        url::join(&self.base, &decoded(h))
    }

    // ---- block plumbing ----
    fn begin(&mut self) {
        if !self.out.is_empty() {
            self.out.push('\n');
            let f = self.fresh.unwrap_or(self.prefix.len()).min(self.prefix.len());
            if !self.tight {
                self.out.push_str(self.prefix[..f].trim_end());
                self.out.push('\n');
            }
        }
        self.tight = false;
        self.fresh = None;
        if let Some(m) = self.marker.take() {
            let k = self.prefix.len() - m.len().min(self.prefix.len());
            self.out.push_str(&self.prefix[..k]);
            self.out.push_str(&m);
        } else {
            self.out.push_str(&self.prefix);
        }
    }
    fn lines(&mut self, s: &str) {
        for (i, l) in s.split('\n').enumerate() {
            if i > 0 {
                self.out.push('\n');
                if l.is_empty() {
                    self.out.push_str(self.prefix.trim_end());
                } else {
                    self.out.push_str(&self.prefix);
                }
            }
            self.out.push_str(l);
        }
    }
    fn para(&mut self, buf: &mut String) {
        let b = std::mem::take(buf);
        let t = b.trim_matches(|c: char| c == ' ' || c == '\n');
        if t.is_empty() {
            return;
        }
        if let Some((l, r)) = t.strip_prefix('\u{1}').and_then(|x| x.split_once('\u{1}')) {
            let r = r.trim_start_matches([' ', '.', ':', ')', ']', '\n']);
            if self.html {
                self.out.push_str(&format!("<p><sup>{l}</sup> {r}</p>\n"));
            } else {
                if !self.out.is_empty() {
                    self.out.push_str("\n\n");
                }
                self.out.push_str(&format!("[^{l}]: {}", r.replace("  \n", " ")));
            }
            return;
        }
        if self.html {
            if let Some(h) = self.link.take() {
                self.out.push_str(&format!("<p><a href=\"{}\">{t}</a></p>\n", attr(&h)));
            } else {
                self.out.push_str("<p>");
                self.out.push_str(t);
                self.out.push_str("</p>\n");
            }
            return;
        }
        self.begin();
        if let Some(h) = self.link.take() {
            let s = format!("[{t}]({h})");
            self.lines(&s);
            return;
        }
        // a paragraph must not turn into another construct
        let b0 = t.as_bytes()[0];
        let digits = t.bytes().take_while(|c| c.is_ascii_digit()).count();
        let nx = |k: usize| t.as_bytes().get(k).is_none_or(|c| *c == b' ' || *c == b'\n');
        if (matches!(b0, b'-' | b'+') && nx(1))
            || (b0 == b'#' && nx(t.bytes().take_while(|c| *c == b'#').count()))
            || b0 == b'>'
        {
            self.out.push('\\');
            self.lines(t);
        } else if digits > 0 && digits < 10 && matches!(t.as_bytes().get(digits), Some(b'.' | b')')) && nx(digits + 1) {
            self.out.push_str(&t[..digits]);
            self.out.push('\\');
            let r = t[digits..].to_string();
            self.lines(&r);
        } else {
            self.lines(t);
        }
    }
    fn kids(&mut self, i: usize, depth: usize) {
        let mut buf = String::new();
        self.kids_into(i, &mut buf, depth);
        self.para(&mut buf);
    }
    fn kids_into(&mut self, i: usize, buf: &mut String, depth: usize) {
        let d = self.d;
        let mut it = d.children(i).peekable();
        while let Some(c) = it.next() {
            let t = d.nodes[c].tag;
            if t == Br {
                // consecutive breaks separate paragraphs
                let mut two = false;
                while let Some(&x) = it.peek() {
                    if d.nodes[x].tag == Br {
                        two = true;
                        it.next();
                    } else if d.nodes[x].tag == Text && d.text(x).trim().is_empty() {
                        it.next();
                    } else {
                        break;
                    }
                }
                if two {
                    self.para(buf);
                } else {
                    self.br(buf);
                }
                continue;
            }
            if !self.kept(c) {
                if t == Text && !buf.is_empty() && d.text(c).starts_with(|x: char| x.is_whitespace()) {
                    sp(buf);
                }
                if t == Hr && !self.out.is_empty() && self.kc[c] > 0 && self.kc[d.nodes[i].end as usize] > self.kc[c] {
                    self.para(buf);
                    self.rule();
                }
                continue;
            }
            if t == Code && buf.trim().is_empty() && self.code_block(i, c) {
                buf.clear();
                self.pre(c);
                continue;
            }
            let blocky = (t.is_block() && t != Custom) || self.has_block[c];
            if !blocky || depth > 380 {
                self.inline(c, buf, depth + 1);
                continue;
            }
            self.para(buf);
            self.block(c, depth + 1);
        }
    }
    /// <code> used as a block, without <pre>.
    fn code_block(&self, i: usize, c: usize) -> bool {
        let d = self.d;
        let k = cls(d, c);
        let alone = self.kc[d.nodes[i].end as usize] - self.kc[i] == self.kc[d.nodes[c].end as usize] - self.kc[c];
        if k.split_whitespace().any(|x| x == "block") && (alone || k.contains("hl")) {
            return true;
        }
        (c + 1..d.nodes[c].end as usize).any(|j| {
            d.nodes[j].tag == Br || d.nodes[j].tag == Text && d.text(j).trim_matches(['\n', ' ']).contains('\n')
        })
    }
    fn rule(&mut self) {
        if self.html {
            self.out.push_str("<hr>\n");
        } else if !self.out.ends_with("---") {
            self.begin();
            self.out.push_str("---");
        }
    }
    fn wrap(&mut self, tag: &str, i: usize, depth: usize) {
        self.out.push_str(&format!("<{tag}>"));
        self.out.push('\n');
        self.kids(i, depth);
        self.out.push_str(&format!("</{tag}>\n"));
    }
    fn quoted(&mut self, f: impl FnOnce(&mut Self)) {
        let old = self.prefix.len();
        let m = self.marker.take();
        self.fresh = Some(self.fresh.unwrap_or(old));
        self.prefix.push_str("> ");
        if let Some(m) = m {
            self.marker = Some(m + "> ");
        }
        f(self);
        self.fresh = None;
        self.prefix.truncate(old);
        self.tight = false;
    }
    fn block(&mut self, i: usize, depth: usize) {
        let d = self.d;
        let t = d.nodes[i].tag;
        let c = cls(d, i);
        if let Some(l) = self.notes.get(&(i as u32)).cloned() {
            if !self.html {
                let old = self.prefix.len();
                let m = format!("[^{l}]: ");
                self.marker = None;
                self.prefix.push_str("    ");
                // marker() is right aligned against the prefix, so write it by hand
                if !self.out.is_empty() {
                    self.out.push_str("\n\n");
                }
                let at = self.out.len();
                self.tight = true;
                self.in_note = Some(l.clone());
                self.kids(i, depth);
                self.in_note = None;
                let body = self.out[at..].trim_start().to_string();
                let body = body.strip_prefix("    ").map(str::to_owned).unwrap_or(body);
                let body = body.trim_start_matches(['^', '↑', ' ']).to_string();
                // drop a repeated label at the start of the note
                let bold = body.starts_with("**");
                let b = body.trim_start_matches(['[', '(', '*']);
                let cut = match b.strip_prefix(l.as_str()) {
                    Some(r)
                        if r.starts_with(['.', ']', ')', ':', '\\'])
                            || !letter(&l) && r.starts_with(|c: char| c == ' ' || c.is_alphabetic()) =>
                    {
                        r.trim_start_matches(['.', ']', ')', ' ', ':', '\\'])
                    }
                    _ => "",
                }
                .to_string();
                let body = if cut.is_empty() {
                    body
                } else if bold && !cut.starts_with("**") {
                    format!("**{cut}")
                } else {
                    cut.trim_start_matches("**").trim_start().to_string()
                };
                self.out.truncate(at);
                self.out.push_str(&m);
                self.out.push_str(&body);
                self.prefix.truncate(old);
                self.tight = false;
                return;
            }
        }
        if self.listings.iter().any(|l| l.0 == i) {
            return self.pre(i);
        }
        match t {
            H1 | H2 | H3 | H4 | H5 | H6 => {
                let mut b = String::new();
                self.in_heading = true;
                self.flat(i, &mut b, depth);
                if b.trim().is_empty() {
                    b.clear();
                    let images = std::mem::replace(&mut self.images, false);
                    self.whole = true;
                    self.flat(i, &mut b, depth);
                    self.whole = false;
                    self.images = images;
                }
                self.in_heading = false;
                let mut b = b.trim().replace('\n', " ");
                for x in ["Copy link", "Copy link to heading", "Link copied", "Permalink", "Anchor link"] {
                    if let Some(y) = b.strip_suffix(x) {
                        if y.len() > 1 {
                            b = y.trim_end().to_string();
                        }
                    }
                }
                if b.is_empty() {
                    return;
                }
                let l = t.heading() as usize;
                if let Some(x) = &self.title {
                    let bare = crate::meta::text(d, i, 400);
                    if l < 3 && same_title(&bare, x) {
                        self.title = None;
                        self.link = None;
                        return;
                    }
                }
                if self.notes.contains_key(&(d.nodes[i].end)) || self.notes.contains_key(&(d.nodes[i].end + 1)) {
                    let x = crate::meta::text(d, i, 8);
                    let x = x.trim().trim_matches(['(', ')', '[', ']', '.']);
                    if !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit()) {
                        return;
                    }
                }
                if self.heads_notes(i) {
                    self.link = None;
                    return;
                }
                if self.html {
                    let b = self.linked(b);
                    self.out.push_str(&format!("<h{l}>{b}</h{l}>\n"));
                    return;
                }
                let b = b
                    .strip_prefix("**")
                    .and_then(|x| x.strip_suffix("**"))
                    .filter(|x| !x.contains("**"))
                    .map(str::to_owned)
                    .unwrap_or(b);
                let b = self.linked(b);
                self.begin();
                self.out.push_str(&"######"[..l]);
                self.out.push(' ');
                self.out.push_str(&b);
            }
            Ul | Ol | Menu => self.list(i, depth),
            Li => {
                // stray item
                if self.html {
                    self.kids(i, depth)
                } else {
                    self.item(i, "- ".into(), depth)
                }
            }
            Blockquote => {
                if self.html {
                    self.wrap("blockquote", i, depth)
                } else {
                    self.quoted(|r| r.kids(i, depth))
                }
            }
            Pre => self.pre(i),
            // viewers that put every source line in a table row
            Table
                if d.attr(i, Attr::DataLanguage).is_some()
                    || c.split_whitespace()
                        .any(|x| matches!(x, "highlight" | "js-file-line-container" | "hljs-ln")) =>
            {
                self.pre(i)
            }
            Table => self.table(i, depth),
            Hr => self.rule(),
            Dt => {
                let mut b = String::new();
                self.flat(i, &mut b, depth);
                let b = b.trim();
                if !b.is_empty() {
                    let s = if self.html {
                        format!("<strong>{b}</strong>")
                    } else if b.contains("**") {
                        b.to_string()
                    } else {
                        format!("**{b}**")
                    };
                    self.para(&mut s.clone());
                }
            }
            Figure if self.html => self.wrap("figure", i, depth),
            Figcaption if self.html => {
                let mut b = String::new();
                self.flat(i, &mut b, depth);
                self.out.push_str(&format!("<figcaption>{}</figcaption>\n", b.trim()));
            }
            Iframe => {
                if let Some(u) = embed(d, i) {
                    let mut s = if self.html { format!("<a href=\"{u}\">{u}</a>") } else { format!("![]({u})") };
                    self.para(&mut s);
                }
            }
            Head | Select | Textarea | Title | Video | Audio => {}
            A if self.links && self.link.is_none() => {
                // a link around blocks: attach it to the first heading or paragraph inside
                self.link = d.attr(i, Attr::Href).and_then(|h| self.href(h)).filter(|h| !h.starts_with('#'));
                self.kids(i, depth);
                self.link = None;
            }
            Div if !self.has_block[i]
                && has(c, &["code"])
                && d.attr(i, Attr::DataLang).or(d.attr(i, Attr::DataLanguage)).is_some() =>
            {
                self.pre(i)
            }
            _ => {
                if !self.html {
                    if let Some(kind) = callout(d, i, c) {
                        self.quoted(|r| {
                            // title element, when there is one
                            let ti = (i + 1..d.nodes[i].end as usize).find(|&j| {
                                d.nodes[j].tag != Text
                                    && has(cls(d, j), &["callout-title", "alert-title", "admonition-title"])
                            });
                            let title = ti
                                .map(|j| {
                                    let mut b = String::new();
                                    r.flat(j, &mut b, depth);
                                    b.trim().replace('\n', " ")
                                })
                                .unwrap_or_default();
                            r.begin();
                            r.out.push_str(&format!("[!{kind}]"));
                            if !title.is_empty() {
                                r.out.push(' ');
                                r.out.push_str(&title);
                            }
                            r.tight = true;
                            if let Some(j) = ti {
                                r.skip_kids(i, d.nodes[j].parent as usize, j, depth)
                            } else {
                                r.kids(i, depth)
                            }
                        });
                        return;
                    }
                }
                self.kids(i, depth)
            }
        }
    }
    /// Render `i` but leave out the subtree `skip`.
    fn skip_kids(&mut self, i: usize, _p: usize, skip: usize, depth: usize) {
        let d = self.d;
        let mut buf = String::new();
        for c in d.children(i) {
            if c == skip || !self.kept(c) {
                continue;
            }
            if c < skip && (d.nodes[c].end as usize) > skip {
                self.para(&mut buf);
                self.skip_kids(c, 0, skip, depth);
                continue;
            }
            if d.nodes[c].tag.is_block() || self.has_block[c] {
                self.para(&mut buf);
                self.block(c, depth);
            } else {
                self.inline(c, &mut buf, depth);
            }
        }
        self.para(&mut buf);
    }
    fn linked(&mut self, b: String) -> String {
        match self.link.take() {
            Some(h) if !b.contains("](") && !b.contains("<a ") => {
                if self.html {
                    format!("<a href=\"{}\">{b}</a>", attr(&h))
                } else {
                    format!("[{b}]({h})")
                }
            }
            _ => b,
        }
    }
    fn list(&mut self, i: usize, depth: usize) {
        let d = self.d;
        let ol = d.nodes[i].tag == Ol;
        if self.html {
            self.out.push_str(if ol { "<ol>\n" } else { "<ul>\n" });
            for c in d.children(i) {
                if self.kept(c) {
                    if d.nodes[c].tag == Li {
                        self.out.push_str("<li>");
                        if self.has_block[c] {
                            self.kids(c, depth)
                        } else {
                            let mut b = String::new();
                            self.flat(c, &mut b, depth);
                            self.out.push_str(b.trim());
                        }
                        self.out.push_str("</li>\n");
                    } else if d.nodes[c].tag != Text {
                        self.block(c, depth)
                    }
                }
            }
            self.out.push_str(if ol { "</ol>\n" } else { "</ul>\n" });
            return;
        }
        let mut n = d.attr(i, Attr::Start).and_then(|s| s.parse::<i64>().ok()).unwrap_or(1);
        let mut first = true;
        let nested = self.marker.is_none() && self.prefix.ends_with(' ') && !self.prefix.ends_with("> ");
        for c in d.children(i) {
            if d.nodes[c].tag == Text && !self.kept(c) {
                continue;
            }
            if !self.kept(c) {
                if d.nodes[c].tag == Li {
                    n += 1;
                }
                continue;
            }
            if !first || nested {
                self.tight = true;
            }
            if self.notes.contains_key(&(c as u32)) {
                self.tight = false;
                self.block(c, depth + 1);
                first = false;
                continue;
            }
            match d.nodes[c].tag {
                Li => {
                    let m = if ol { format!("{n}. ") } else { "- ".into() };
                    self.item(c, m, depth);
                    n += 1;
                }
                Ul | Ol => {
                    let o = self.prefix.len();
                    self.prefix.push_str("  ");
                    self.list(c, depth + 1);
                    self.prefix.truncate(o);
                }
                Text => {
                    let mut b = String::new();
                    self.inline(c, &mut b, depth);
                    self.para(&mut b);
                }
                _ => self.block(c, depth + 1),
            }
            first = false;
        }
        self.tight = false;
    }
    /// State of a task list item. A checkbox beside blocks or lists folds them instead.
    fn task(&self, i: usize) -> Option<bool> {
        let d = self.d;
        let e = d.nodes[i].end as usize;
        let j = (i + 1..e)
            .take(6)
            .take_while(|&j| d.nodes[j].tag != Li)
            .find(|&j| d.nodes[j].tag == Input && d.attr(j, Attr::Type) == Some("checkbox"))?;
        let mut p = (j + 1..e).find(|&k| self.kc[k + 1] > self.kc[k])?;
        let list = d.nodes[i].parent as usize;
        let named = [i, list].iter().any(|&k| has(cls(d, k), &["task", "todo", "check"]));
        while p != i {
            let t = d.nodes[p].tag;
            if matches!(t, Li | Ul | Ol) || t.is_block() && t != P && !named {
                return None;
            }
            p = d.nodes[p].parent as usize;
        }
        Some(d.attr(j, Attr::Checked).is_some())
    }
    fn item(&mut self, i: usize, m: String, depth: usize) {
        let mut m = m;
        let old = self.prefix.len();
        let pad = m.len();
        if let Some(on) = self.task(i) {
            m.push_str(if on { "[x] " } else { "[ ] " });
        }
        let bullet = m;
        self.prefix.extend(std::iter::repeat_n(' ', pad));
        // marker replaces the padding; keep them the same width
        let mut mk = self.marker.take().unwrap_or_default();
        let extra = mk.len();
        mk.push_str(&bullet);
        let saved = self.prefix.clone();
        if bullet.len() > pad || extra > 0 {
            // write directly: padding bookkeeping only works for equal widths
            let base = self.prefix[..old - extra.min(old)].to_string();
            if !self.out.is_empty() {
                self.out.push('\n');
                if !self.tight {
                    self.out.push_str(base.trim_end());
                    self.out.push('\n');
                }
            }
            self.out.push_str(&base);
            self.out.push_str(&mk);
            let at = self.out.len();
            self.tight = true;
            self.kids(i, depth);
            let body = self.out[at..].trim_start().to_string();
            self.out.truncate(at);
            self.out.push_str(&body);
        } else {
            self.marker = Some(mk);
            self.kids(i, depth);
            self.marker = None;
        }
        self.prefix = saved;
        self.prefix.truncate(old);
        self.tight = false;
    }
    /// Everything below `i` as one inline run; block boundaries become spaces.
    fn flat(&mut self, i: usize, buf: &mut String, depth: usize) {
        for c in self.d.children(i) {
            if !self.kept(c) {
                if self.d.nodes[c].tag == Text {
                    sp(buf);
                }
                continue;
            }
            let b = self.d.nodes[c].tag.is_block();
            if b {
                sp(buf);
            }
            if self.d.nodes[c].tag == Br {
                sp(buf);
            } else if (b || self.has_block[c]) && self.d.nodes[c].tag != Iframe {
                self.flat(c, buf, depth + 1);
            } else {
                self.inline(c, buf, depth + 1);
            }
            if b {
                sp(buf);
            }
        }
    }
    fn br(&self, buf: &mut String) {
        while buf.ends_with(' ') {
            buf.pop();
        }
        if !buf.is_empty() {
            buf.push_str(if self.html { "<br>" } else { "  \n" });
        }
    }
    fn inline(&mut self, i: usize, buf: &mut String, depth: usize) {
        let d = self.d;
        let t = d.nodes[i].tag;
        match t {
            Text => {
                let s = decoded(d.text(i));
                let mut x: &str = &s;
                // "[1, 2]" has become a run of references: its brackets and commas go
                if self.ref_open {
                    let y = x.trim_start();
                    if let Some(rest) = y.strip_prefix(']') {
                        x = rest;
                        self.ref_open = false;
                    } else if matches!(y.trim_end(), "," | ";" | "–" | "-") {
                        sp(buf);
                        return;
                    } else if !y.is_empty() {
                        self.ref_open = false;
                    }
                }
                self.push_text(x, buf);
                return;
            }
            Img => {
                if let Some((x, disp)) = tex_img(d, i) {
                    if self.kept(i) {
                        self.math(&x, disp, buf);
                    }
                } else if self.images {
                    self.img(i, buf);
                }
                return;
            }
            Br => {
                self.br(buf);
                return;
            }
            Iframe => {
                if let Some(u) = embed(d, i) {
                    buf.push_str(&if self.html { format!("<a href=\"{u}\">{u}</a>") } else { format!("![]({u})") });
                }
                return;
            }
            Math => {
                if let Some((x, disp)) = crate::math::tex(d, i) {
                    let disp = disp || self.up(i, 4, &["katex-display", "MathJax_Display"]);
                    self.math(&x, disp, buf);
                }
                return;
            }
            Script => {
                let x = decoded(d.text(i + 1));
                self.math(x.trim(), d.attr(i, Attr::Type).is_some_and(|t| t.contains("display")), buf);
                return;
            }
            Select | Textarea | Canvas | Object | Embed | Video | Audio | Style | Opt | Annotation | Input
            | Template => return,
            _ => {}
        }
        if t == Custom && crate::math::is_mjx(d, i) {
            let x = crate::math::mjx(d, i);
            self.math(x.trim(), d.attr(i, Attr::Display) == Some("true"), buf);
            return;
        }
        if !self.dead.is_empty() && self.dead.binary_search_by_key(&(i as u32), |r| r.0).is_ok() {
            return;
        }
        if let Some((x, disp)) = tex_attr(d, i) {
            self.math(&x, disp, buf);
            return;
        }
        if !self.kept(i) {
            return;
        }
        let c = cls(d, i);
        if !c.is_empty() && !self.html && self.sidenote(i, c, buf, depth) {
            return;
        }
        if depth > 390 {
            let s = crate::meta::text(d, i, 1 << 20);
            self.push_text(&s, buf);
            return;
        }
        if let Some(l) = self.refs.get(&(i as u32)).cloned() {
            if buf.ends_with('[') {
                self.ref_open = !self.html;
            }
            if !(self.ref_open && buf.ends_with(' ') && buf.trim_end().ends_with(']')) {
                while buf.ends_with('[') || buf.ends_with(' ') {
                    buf.pop();
                }
            }
            if self.html {
                buf.push_str(&format!("<sup>{l}</sup>"));
            } else {
                buf.push_str(&format!("[^{l}]"));
            }
            return;
        }
        if let Some(l) = self.splits.get(&(i as u32)) {
            if buf.trim().is_empty() {
                buf.clear();
                buf.push_str(&format!("\u{1}{l}\u{1}"));
                return;
            }
        }
        let mut b = String::new();
        macro_rules! inner {
            () => {
                if self.has_block[i] {
                    self.flat(i, &mut b, depth)
                } else {
                    for c in d.children(i) {
                        if d.nodes[c].tag == Br || self.kept(c) {
                            self.inline(c, &mut b, depth + 1);
                        } else if d.nodes[c].tag == Text && !b.is_empty() {
                            sp(&mut b);
                        }
                    }
                }
            };
        }
        match t {
            Code | Tt | Samp | Kbd => {
                let mut x = String::new();
                raw(d, i, &mut x);
                let x = x.split_whitespace().collect::<Vec<_>>().join(" ");
                if x.is_empty() {
                    return;
                }
                if self.html {
                    buf.push_str("<code>");
                    esc_html(&x, buf);
                    buf.push_str("</code>");
                    return;
                }
                let f = if x.contains("``") {
                    "```"
                } else if x.contains('`') {
                    "``"
                } else {
                    "`"
                };
                let pad = if x.starts_with('`') || x.ends_with('`') { " " } else { "" };
                buf.push_str(f);
                buf.push_str(pad);
                buf.push_str(&x);
                buf.push_str(pad);
                buf.push_str(f);
            }
            B | Strong | Em | I | Cite | Dfn | Var | Del | S | Strike | Mark | U | Sup | Sub | Q => {
                inner!();
                let core = b.trim_matches([' ', '\n']);
                if core.is_empty() {
                    if !b.is_empty() {
                        sp(buf);
                    }
                    return;
                }
                if self.html {
                    let h = match t {
                        B | Strong => "strong",
                        Em | I | Cite | Dfn | Var => "em",
                        Del | S | Strike => "del",
                        Mark => "mark",
                        Sup => "sup",
                        Sub => "sub",
                        Q => "q",
                        _ => "",
                    };
                    if b.starts_with(' ') {
                        sp(buf);
                    }
                    if h.is_empty() {
                        buf.push_str(core)
                    } else {
                        buf.push_str(&format!("<{h}>{core}</{h}>"));
                    }
                    if b.ends_with(' ') {
                        sp(buf);
                    }
                    return;
                }
                let m = match t {
                    B | Strong => "**",
                    Em | I => "*",
                    Del | S | Strike => "~~",
                    Mark => "==",
                    _ => "",
                };
                if b.starts_with([' ', '\n']) {
                    sp(buf);
                }
                if m.is_empty() || core.contains("\n\n") || (m == "**" && core.contains("**")) || core.starts_with("![")
                {
                    if t == Q {
                        buf.push('"');
                    }
                    buf.push_str(core);
                    if t == Q {
                        buf.push('"');
                    }
                } else {
                    // adjacent runs of the same style merge
                    if buf.ends_with(m)
                        && m.len() == 2
                        && !buf[..buf.len() - 2].ends_with([' ', '\n'])
                        && buf.matches(m).count() % 2 == 0
                    {
                        buf.truncate(buf.len() - m.len());
                    } else {
                        buf.push_str(m);
                    }
                    buf.push_str(core);
                    buf.push_str(m);
                }
                if b.ends_with([' ', '\n']) {
                    sp(buf);
                }
            }
            A => {
                if self.in_note.is_some() && self.is_back(i) {
                    return;
                }
                let was = self.link.take();
                inner!();
                self.link = was;
                let core = b.trim_matches([' ', '\n']).replace("  \n", " ").replace('\n', " ");
                if core.is_empty() {
                    return;
                }
                if matches!(core.as_str(), "#" | "¶" | "§" | "🔗" | "\\#")
                    || !self.whole && has(c, &["headerlink", "hash-link", "heading-anchor", "anchorjs"])
                    || (!self.notes.is_empty() && is_backref(&core))
                {
                    return;
                }
                if let Some(l) = &self.in_note {
                    if d.attr(i, Attr::Href).is_some_and(|h| h.contains('#'))
                        && (is_backref(&core) || core.trim_matches(['[', ']', '(', ')', '.']) == l)
                    {
                        return;
                    }
                }
                if b.starts_with([' ', '\n']) {
                    sp(buf);
                }
                let h = if self.links && self.link.is_none() {
                    d.attr(i, Attr::Href)
                        .and_then(|h| self.href(h))
                        .filter(|h| !(self.in_heading && h.starts_with('#')))
                } else {
                    None
                };
                match h {
                    Some(h) if self.html => buf.push_str(&format!("<a href=\"{}\">{core}</a>", attr(&h))),
                    Some(h)
                        if !core.contains("](")
                            || (core.starts_with("![") && core.matches("](").count() == 1 && core.ends_with(')')) =>
                    {
                        buf.push('[');
                        buf.push_str(&core);
                        buf.push_str("](");
                        buf.push_str(&h);
                        buf.push(')');
                    }
                    _ => buf.push_str(&core),
                }
                if b.ends_with([' ', '\n']) {
                    sp(buf);
                }
            }
            Button if self.in_heading && !self.whole => {}
            Button => {
                inner!();
                sp(buf);
                buf.push_str(b.trim());
                sp(buf);
            }
            _ => {
                // transparent wrapper: write straight through
                if self.has_block[i] {
                    self.flat(i, buf, depth);
                } else {
                    for c in d.children(i) {
                        if d.nodes[c].tag == Br || self.kept(c) {
                            self.inline(c, buf, depth + 1);
                        } else if d.nodes[c].tag == Text && !buf.is_empty() && !d.text(c).is_empty() {
                            sp(buf);
                        }
                    }
                }
            }
        }
    }
    /// Notes set in the running text (margin notes, hover notes) become real footnotes.
    fn sidenote(&mut self, i: usize, c: &str, buf: &mut String, depth: usize) -> bool {
        let d = self.d;
        let t = d.nodes[i].tag;
        // LaTeXML (arXiv HTML): mark and note body together, inline
        if t == Span && c.split_whitespace().any(|x| x == "ltx_note") {
            let sub = |k: &str| {
                (i + 1..d.nodes[i].end as usize)
                    .find(|&j| d.nodes[j].tag != Text && cls(d, j).split_whitespace().any(|x| x == k))
            };
            let (Some(m), Some(body)) = (sub("ltx_note_mark"), sub("ltx_note_content")) else { return false };
            let l = crate::meta::text(d, m, 8).trim().to_string();
            if l.is_empty() {
                return false;
            }
            let mut b = String::new();
            for x in d.children(body) {
                if !has(cls(d, x), &["ltx_note_mark", "ltx_tag_note", "ltx_note_type"])
                    && (d.nodes[x].tag == Text || self.kept(x))
                {
                    self.inline(x, &mut b, depth + 1);
                }
            }
            while buf.ends_with(' ') {
                buf.pop();
            }
            // a repeated mark without a body only counts when its note is known
            if b.trim().is_empty() && !self.side.iter().any(|x| x.0 == l) {
                buf.push_str(&l);
                return true;
            }
            buf.push_str(&format!("[^{l}]"));
            let b = b.trim().replace("  \n", " ");
            if !b.is_empty() && !self.side.iter().any(|x| x.0 == l) {
                self.side.push((l, b));
            }
            return true;
        }
        if matches!(t, Label | Input) && has(c, &["footref", "sidenote", "margin-toggle", "marginnote"]) {
            return true;
        }
        if !(matches!(t, Span | Small | Aside | Custom)
            && has(
                c,
                &[
                    "sidenote",
                    "marginnote",
                    "margin-note",
                    "footnoteContent",
                    "footnote-content",
                    "footnote-text",
                    "inline-footnote",
                ],
            ))
            || has(c, &["number", "wrapper", "container", "ref"])
        {
            return false;
        }
        let mut b = String::new();
        // text of the note without its own number
        for x in d.children(i) {
            if self.kept(x) {
                self.inline(x, &mut b, depth + 1);
            }
        }
        let s = b.trim();
        if let Some(k) = s.rfind("[^") {
            if s.ends_with(']') && s[k..].len() < 8 {
                buf.push_str(s[..k].trim_end_matches(|c: char| c.is_ascii_digit()));
                buf.push_str(&s[k..]);
                return true;
            }
        }
        let digits = s.bytes().take_while(|c| c.is_ascii_digit()).count();
        let body = s[digits..].trim_start_matches(['.', ')', ']', ':', '\\']).trim();
        if body.is_empty() {
            return false;
        }
        // the reference may already be there, either as [^n] or as a bare number
        let l = buf.trim_end().len();
        let label = if buf[..l].ends_with(']') && buf[..l].rfind("[^").is_some() {
            let k = buf[..l].rfind("[^").unwrap();
            buf[k + 2..l - 1].to_string()
        } else {
            let n = if digits > 0 { s[..digits].to_string() } else { (self.side.len() + 1).to_string() };
            if buf[..l].ends_with(n.as_str()) {
                let k = l - n.len();
                buf.truncate(k);
            }
            while buf.ends_with(' ') {
                buf.pop();
            }
            buf.push_str(&format!("[^{n}]"));
            n
        };
        if !self.notes.values().any(|x| *x == label) && !self.side.iter().any(|x| x.0 == label) {
            self.side.push((label, body.replace("  \n", " ")));
        }
        true
    }
    fn up(&self, i: usize, k: usize, ks: &[&str]) -> bool {
        let mut p = i;
        for _ in 0..k {
            p = self.d.nodes[p].parent as usize;
            if p == 0 {
                break;
            }
            if has(cls(self.d, p), ks) {
                return true;
            }
        }
        false
    }
    fn math(&self, x: &str, disp: bool, buf: &mut String) {
        if x.is_empty() {
            return;
        }
        if self.html {
            buf.push_str(if disp { "\\[" } else { "\\(" });
            esc_html(x, buf);
            buf.push_str(if disp { "\\]" } else { "\\)" });
            return;
        }
        if disp {
            let l = buf.trim_end().len();
            buf.truncate(l);
            if !buf.is_empty() {
                buf.push_str("\n\n");
            }
            buf.push_str(&format!("$$\n{x}\n$$\n\n"));
        } else {
            buf.push('$');
            buf.push_str(&x.replace('\n', " "));
            buf.push('$');
        }
    }
    fn img(&mut self, i: usize, buf: &mut String) {
        let d = self.d;
        let Some(s) = img_src(d, i).and_then(|s| url::join(&self.base, &s)) else { return };
        let key = s.split('?').next().unwrap_or("").to_string();
        if self.seen_img.iter().rev().take(6).any(|x| *x == key) {
            return;
        }
        self.seen_img.push(key);
        let alt = decoded(d.attr(i, Attr::Alt).unwrap_or("")).split_whitespace().collect::<Vec<_>>().join(" ");
        if self.html {
            buf.push_str(&format!("<img src=\"{}\" alt=\"{}\">", attr(&s), attr(&alt)));
        } else {
            buf.push_str("![");
            buf.push_str(&alt.replace(['[', ']'], ""));
            buf.push_str("](");
            buf.push_str(&s);
            buf.push(')');
        }
    }
    fn push_text(&self, s: &str, buf: &mut String) {
        let b = s.as_bytes();
        // raw TeX in the text must survive untouched
        let tex = !self.html
            && s.contains('\\')
            && (s.contains('$') || s.contains("\\(") || s.contains("\\[") || s.contains("\\begin"));
        let mut st = 0;
        let mut i = 0;
        // copy clean spans whole; stop only at bytes that need work
        while i < b.len() {
            let c = b[i];
            if c > b' '
                && !matches!(
                    c,
                    b'*' | b'`' | b'<' | b'>' | b'&' | b']' | b'_' | b'\\' | b'$' | b'~' | 0xC2 | 0xE2 | 0xEF
                )
            {
                i += 1;
                continue;
            }
            if c == b' ' && b.get(i + 1).is_some_and(|n| *n > b' ') && i > st {
                i += 1;
                continue;
            }
            buf.push_str(&s[st..i]);
            if c <= b' ' {
                while i < b.len() && b[i] <= b' ' {
                    i += 1;
                }
                sp(buf);
                st = i;
                continue;
            }
            if c >= 0x80 {
                let l = if c == 0xC2 { 2 } else { 3 };
                if &b[i..(i + l).min(b.len())] == b"\xC2\xA0" {
                    sp(buf);
                } else {
                    // zero width space, bidi controls, soft hyphen, stray byte order mark
                    let invisible =
                        c == 0xE2 && b[i + 1] == 0x80 && matches!(b[i + 2], 0x8B | 0xAA..=0xAE | 0x8E | 0x8F)
                            || matches!(&b[i..i + l], b"\xC2\xAD" | b"\xEF\xBB\xBF");
                    if !invisible {
                        buf.push_str(&s[i..i + l]);
                    }
                }
                i += l;
                st = i;
                continue;
            }
            if self.html {
                match c {
                    b'<' => buf.push_str("&lt;"),
                    b'>' => buf.push_str("&gt;"),
                    b'&' => buf.push_str("&amp;"),
                    c => buf.push(c as char),
                }
            } else {
                let prev = if i > 0 { b[i - 1] } else { b' ' };
                let next = *b.get(i + 1).unwrap_or(&b' ');
                // \( \) and \[ \] are only delimiters while the backslash survives; $ is what Markdown readers expect
                if c == b'\\'
                    && tex
                    && matches!(next, b'(' | b')' | b'[' | b']')
                    && prev != b'\\'
                    && !s.contains('$')
                    && s.contains(if matches!(next, b'(' | b')') { "\\)" } else { "\\]" })
                {
                    buf.push_str(if matches!(next, b'(' | b')') { "$" } else { "$$" });
                    i += 2;
                    if next == b'(' {
                        while b.get(i) == Some(&b' ') {
                            i += 1;
                        }
                    }
                    st = i;
                    continue;
                }
                let e = match c {
                    b'*' => !(prev == b' ' && next == b' '),
                    b'`' => true,
                    b'<' => next.is_ascii_alphabetic() || next == b'/' || next == b'!',
                    b']' => next == b'(',
                    b'_' => {
                        !(prev.is_ascii_alphanumeric() && next.is_ascii_alphanumeric())
                            && !(prev == b' ' && next == b' ')
                            && next != b'_'
                            && prev != b'_'
                    }
                    b'~' => next == b'~',
                    _ => false,
                };
                if e && !tex {
                    buf.push('\\');
                }
                buf.push(c as char);
            }
            i += 1;
            st = i;
        }
        buf.push_str(&s[st..]);
    }
    // ---- code ----
    fn pre(&mut self, i: usize) {
        let d = self.d;
        let mut x = String::new();
        // an embedded editor: the source is in its content pane, the rest is toolbar
        let pane = (i + 1..d.nodes[i].end as usize).find(|&j| {
            d.nodes[j].tag == Div
                && cls(d, j).split_whitespace().any(|c| matches!(c, "cm-content" | "view-lines" | "CodeMirror-code"))
        });
        if let Some(l) = self.listings.iter().find(|l| l.0 == i) {
            x = listing(d, i, l.1);
        } else {
            code(d, pane.unwrap_or(i), &mut x);
        }
        if !x.contains('\n') {
            // one element per line, no newlines in the source
            let ls: Vec<usize> = (i + 1..d.nodes[i].end as usize)
                .filter(|&j| {
                    d.nodes[j].tag == Span
                        && cls(d, j)
                            .split_whitespace()
                            .any(|c| matches!(c, "line" | "code-line" | "view-line" | "token-line" | "hljs-line"))
                })
                .collect();
            if ls.len() > 1 {
                x.clear();
                for j in ls {
                    code(d, j, &mut x);
                    x.push('\n');
                }
            }
        }
        let x = x.replace('\u{a0}', " ").replace(['\u{200b}', '\r'], "");
        let x: String = x.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n");
        let x = x.trim_start_matches('\n').trim_end();
        // <code> set as a block starts wherever the markup was indented
        let x = if d.nodes[i].tag == Code { x.trim_start() } else { x };
        if x.trim().is_empty() {
            return;
        }
        // a gutter column holds nothing but line numbers
        if (x.split_whitespace().count() > 1 || self.up(i, 3, &["gutter", "lineno", "line-numbers"]))
            && x.split_whitespace().enumerate().all(|(k, w)| w.parse::<usize>().is_ok_and(|v| v >= k))
        {
            return;
        }
        let mut lang = lang(d, i);
        if let (Some(p), true) = (pane, lang.is_empty()) {
            if let Some(t) = (i + 1..p)
                .filter(|&j| d.nodes[j].tag == Text)
                .map(|j| d.text(j).trim().to_ascii_lowercase())
                .find(|t| !t.is_empty())
            {
                if LANGS.contains(&t.as_str()) {
                    lang = t;
                }
            }
        }
        let mut owned = x.to_string();
        // a header bar inside the block repeating the language name
        if let Some((f, r)) = owned.split_once('\n') {
            let f = f.trim();
            if !f.is_empty() && f.len() < 16 && !r.trim().is_empty() && (f.eq_ignore_ascii_case(&lang)) {
                owned = r.trim_start_matches('\n').to_string();
            }
        }
        // numbers and source on alternating lines
        {
            let ls: Vec<&str> = owned.split('\n').collect();
            let n0 = ls[0].trim().parse::<usize>().unwrap_or(9);
            if ls.len() > 3
                && n0 <= 1
                && ls.iter().step_by(2).enumerate().all(|(k, l)| l.trim().parse::<usize>() == Ok(n0 + k))
            {
                owned = ls.iter().skip(1).step_by(2).copied().collect::<Vec<_>>().join("\n");
            }
        }
        // line numbers set as text: every line starts with the next integer
        {
            let ls: Vec<&str> = owned.split('\n').collect();
            let num = |l: &str| {
                let t = l.trim_start();
                let k = t.bytes().take_while(|c| c.is_ascii_digit()).count();
                t[..k].parse::<usize>().ok().map(|v| (v, l.len() - t.len() + k))
            };
            if ls.len() > 1 {
                if let Some((v0, _)) = num(ls[0]) {
                    if v0 <= 1 && ls.iter().enumerate().all(|(k, l)| num(l).is_some_and(|x| x.0 == v0 + k)) {
                        owned = ls.iter().map(|l| &l[num(l).unwrap().1..]).collect::<Vec<_>>().join("\n");
                        if owned.split('\n').all(|l| l.is_empty() || l.starts_with(' ')) {
                            owned = owned
                                .split('\n')
                                .map(|l| l.strip_prefix(' ').unwrap_or(l))
                                .collect::<Vec<_>>()
                                .join("\n");
                        }
                    }
                }
            }
        }
        let x = owned.as_str();
        if self.html {
            if lang.is_empty() {
                self.out.push_str("<pre><code>")
            } else {
                self.out.push_str(&format!("<pre><code class=\"language-{}\">", attr(&lang)))
            }
            esc_html(x, &mut self.out);
            self.out.push_str("</code></pre>\n");
            return;
        }
        let mut f = String::from("```");
        while x.contains(f.as_str()) {
            f.push('`');
        }
        self.begin();
        let s = format!("{f}{lang}\n{x}\n{f}");
        self.lines(&s);
    }
    // ---- tables ----
    fn table(&mut self, i: usize, depth: usize) {
        let d = self.d;
        if !is_data_table(d, i) {
            self.kids(i, depth);
            return;
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut cap = String::new();
        let mut spans: Vec<(usize, usize)> = Vec::new(); // (column, rows left)
        let mut head = 0usize;
        let mut j = i + 1;
        while j < d.nodes[i].end as usize {
            match d.nodes[j].tag {
                Caption => {
                    if self.kept(j) {
                        self.flat(j, &mut cap, depth);
                    }
                    j = d.nodes[j].end as usize;
                }
                Tr => {
                    if !self.kept(j) {
                        j = d.nodes[j].end as usize;
                        continue;
                    }
                    let mut r: Vec<String> = Vec::new();
                    let mut ths = 0;
                    let mut cells = 0;
                    // (column, rows still covered) from cells above
                    let busy: Vec<usize> = spans.iter().map(|s| s.0).collect();
                    let mut next: Vec<(usize, usize)> =
                        spans.iter().filter(|s| s.1 > 1).map(|s| (s.0, s.1 - 1)).collect();
                    for c in d.children(j) {
                        if !matches!(d.nodes[c].tag, Td | Th) {
                            continue;
                        }
                        while busy.contains(&r.len()) {
                            r.push(String::new());
                        }
                        cells += 1;
                        ths += (d.nodes[c].tag == Th) as usize;
                        let mut b = String::new();
                        self.cell(c, &mut b, depth);
                        let b = b.trim().replace("  \n", "<br>").replace('\n', " ");
                        let b = if self.html { b } else { b.replace('|', "\\|") };
                        let sp = |a| d.attr(c, a).and_then(|x| x.trim().parse::<usize>().ok()).unwrap_or(1);
                        let (cs, rs) = (sp(Attr::Colspan).clamp(1, 60), sp(Attr::Rowspan).clamp(1, 500));
                        for k in 0..cs {
                            if rs > 1 {
                                next.push((r.len(), rs - 1));
                            }
                            r.push(if k == 0 { b.clone() } else { String::new() });
                        }
                    }
                    spans = next;
                    if rows.is_empty() && cells > 0 && ths == cells {
                        head = 1;
                    }
                    if r.iter().any(|x| !x.is_empty()) {
                        rows.push(r);
                    }
                    j = d.nodes[j].end as usize;
                }
                _ => j += 1,
            }
        }
        if !cap.trim().is_empty() {
            self.para(&mut cap);
        }
        if rows.is_empty() {
            return;
        }
        let w = rows.iter().map(|r| r.len()).max().unwrap();
        // columns that are empty in every row are spacing
        let used: Vec<usize> =
            (0..w).filter(|&c| rows.iter().any(|r| r.get(c).is_some_and(|x| !x.is_empty()))).collect();
        if used.len() == 1 && !self.html {
            for r in &rows {
                if let Some(x) = r.get(used[0]) {
                    self.para(&mut x.clone());
                }
            }
            return;
        }
        if self.html {
            self.out.push_str("<table>\n");
            for (k, r) in rows.iter().enumerate() {
                let t = if k < head { "th" } else { "td" };
                self.out.push_str("<tr>");
                for &c in &used {
                    self.out.push_str(&format!("<{t}>{}</{t}>", r.get(c).map_or("", |x| x.as_str())));
                }
                self.out.push_str("</tr>\n");
            }
            self.out.push_str("</table>\n");
            return;
        }
        self.begin();
        for (k, r) in rows.iter().enumerate() {
            if k > 0 {
                self.out.push('\n');
                self.out.push_str(&self.prefix);
            }
            self.out.push('|');
            for &c in &used {
                self.out.push(' ');
                self.out.push_str(r.get(c).map_or("", |x| x.as_str()));
                self.out.push_str(" |");
            }
            if k == 0 {
                self.out.push('\n');
                self.out.push_str(&self.prefix);
                self.out.push('|');
                for _ in &used {
                    self.out.push_str(" --- |");
                }
            }
        }
    }
    fn cell(&mut self, i: usize, buf: &mut String, depth: usize) {
        for c in self.d.children(i) {
            if self.d.nodes[c].tag == Br {
                self.br(buf);
                continue;
            }
            if !self.kept(c) {
                if self.d.nodes[c].tag == Text {
                    sp(buf);
                }
                continue;
            }
            let b = self.d.nodes[c].tag.is_block() && self.d.nodes[c].tag != Custom;
            if b && !buf.trim().is_empty() && !buf.ends_with("<br>") {
                while buf.ends_with([' ', '\n']) {
                    buf.pop();
                }
                buf.push_str("<br>");
            }
            if self.d.nodes[c].tag == Pre {
                let mut x = String::new();
                code(self.d, c, &mut x);
                let x = x.split_whitespace().collect::<Vec<_>>().join(" ");
                buf.push_str(&format!("`{x}`"));
            } else if b || self.has_block[c] {
                self.cell(c, buf, depth + 1);
            } else {
                self.inline(c, buf, depth + 1);
            }
        }
    }
}
fn callout<'a>(d: &Dom<'a>, i: usize, c: &'a str) -> Option<String> {
    if c.is_empty() {
        return None;
    }
    if let Some(k) = d.attr(i, Attr::DataCallout) {
        return Some(k.to_string());
    }
    for x in c.split_whitespace() {
        if let Some(k) = x.strip_prefix("markdown-alert-") {
            if k != "title" {
                return Some(k.to_string());
            }
        }
    }
    if c.split_whitespace().any(|x| x == "admonition") {
        return Some(
            c.split_whitespace()
                .map(|x| x.strip_prefix("admonition-").unwrap_or(x))
                .find(|x| {
                    matches!(
                        *x,
                        "note"
                            | "tip"
                            | "warning"
                            | "danger"
                            | "info"
                            | "important"
                            | "caution"
                            | "example"
                            | "hint"
                            | "seealso"
                            | "attention"
                            | "error"
                            | "success"
                            | "question"
                            | "quote"
                            | "bug"
                            | "abstract"
                            | "failure"
                    )
                })
                .unwrap_or("note")
                .to_string(),
        );
    }
    None
}
/// Tables that carry data, as opposed to 1990s page layout.
pub fn is_data_table(d: &Dom, i: usize) -> bool {
    if has(cls(d, i), &["ltx_eq", "equation"]) {
        return false;
    }
    if matches!(d.attr(i, Attr::Role), Some("presentation" | "none")) {
        return false;
    }
    let (mut rows, mut cells, mut th, mut heavy, mut chars, mut multi) = (0, 0, 0, 0, 0usize, 0);
    let mut rc = 0;
    for j in i + 1..d.nodes[i].end as usize {
        match d.nodes[j].tag {
            Table => return false,
            Tr => {
                rows += 1;
                if rc > 1 {
                    multi += 1;
                }
                rc = 0;
            }
            Td => {
                cells += 1;
                rc += 1;
            }
            Th => {
                cells += 1;
                th += 1;
                rc += 1;
            }
            H1 | H2 | H3 | Form | Article | Section => heavy += 1,
            Pre => heavy += 2,
            Ul | Ol | P | Blockquote => heavy += (th == 0) as i32,
            Text => chars += d.nodes[j].b as usize - d.nodes[j].a as usize,
            _ => {}
        }
    }
    if rc > 1 {
        multi += 1;
    }
    if cells < 2 || (multi == 0 && th == 0) {
        return false;
    }
    if th > 0 {
        return heavy <= cells;
    }
    heavy <= cells / 2 && chars / cells as usize <= 400 && (rows > 1 || cells > 2)
}
#[inline]
fn sp(b: &mut String) {
    if !b.ends_with([' ', '\n']) {
        b.push(' ');
    }
}
fn attr(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    esc_html(s, &mut o);
    o.replace('"', "&quot;")
}
fn esc_html(s: &str, o: &mut String) {
    for c in s.chars() {
        match c {
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '&' => o.push_str("&amp;"),
            c => o.push(c),
        }
    }
}
fn raw(d: &Dom, i: usize, o: &mut String) {
    for j in i + 1..d.nodes[i].end as usize {
        match d.nodes[j].tag {
            Text => crate::dom::decode(d.text(j), o),
            Br => o.push('\n'),
            _ => {}
        }
    }
}
pub fn blank(d: &Dom, i: usize) -> bool {
    d.nodes[i].tag == Text && d.text(i).trim().is_empty()
}
/// The `n` elements that are the lines of `i`: its children, or theirs where a viewer groups them. Empty when there is no such level.
pub fn source_lines(d: &Dom, i: usize, n: usize) -> Vec<usize> {
    let mut l = vec![i];
    while !l.is_empty() && l.len() < n {
        l = l.iter().flat_map(|&j| d.children(j)).filter(|&j| !blank(d, j)).collect();
    }
    l.retain(|&j| d.nodes[j].tag != Text);
    if l.len() == n {
        l
    } else {
        Vec::new()
    }
}
/// Source code with one element per line, some of them empty.
pub fn listing(d: &Dom, i: usize, n: usize) -> String {
    let mut o = String::new();
    for c in source_lines(d, i, n) {
        let mut l = String::new();
        code(d, c, &mut l);
        o.push_str(l.trim_end());
        o.push('\n');
    }
    o
}
fn code(d: &Dom, i: usize, o: &mut String) {
    for c in d.children(i) {
        let t = d.nodes[c].tag;
        match t {
            Text => {
                crate::dom::decode(d.text(c), o);
                continue;
            }
            Br => {
                o.push('\n');
                continue;
            }
            Button | Style | Select | Textarea => continue,
            _ => {}
        }
        let k = cls(d, c);
        if !k.is_empty()
            && has(
                k,
                &[
                    "lineno",
                    "line-number",
                    "linenumber",
                    "LineNumber",
                    "line-num",
                    "gutter",
                    "blob-num",
                    "copy-button",
                    "copy-btn",
                    "hover-info",
                    "rouge-gutter",
                    "lnt",
                    "hljs-ln-n",
                ],
            )
            && !k.contains("without")
            && k != "highlighttable"
        {
            continue;
        }
        if k.split_whitespace().any(|x| x == "ln")
            || (d.attr(c, Attr::DataLine).is_some() && d.nodes[c].end as usize <= c + 2)
        {
            continue;
        }
        let b = matches!(t, Div | P | Li | Tr | Table | Tbody);
        if b && !o.is_empty() && !o.ends_with('\n') {
            o.push('\n');
        }
        code(d, c, o);
        if b && !o.ends_with('\n') {
            o.push('\n');
        }
    }
}
fn lang(d: &Dom, i: usize) -> String {
    let look = |j: usize| -> Option<String> {
        if let Some(l) = d.attr(j, Attr::DataLang).or(d.attr(j, Attr::DataLanguage)).or(d.attr(j, Attr::Language)) {
            if !l.is_empty() && l.len() < 20 && !l.contains(' ') {
                return Some(l.to_ascii_lowercase());
            }
        }
        let c = cls(d, j);
        for x in c.split_whitespace() {
            for p in ["language-", "lang-", "highlight-source-", "brush:", "sourceCode-"] {
                if let Some(l) = x.strip_prefix(p) {
                    let l = l.trim_end_matches(';');
                    if !l.is_empty()
                        && l.len() < 20
                        && !matches!(
                            l,
                            "none"
                                | "plaintext"
                                | "text"
                                | "default"
                                | "block"
                                | "wrapper"
                                | "container"
                                | "notranslate"
                        )
                    {
                        return Some(l.to_ascii_lowercase());
                    }
                }
            }
        }
        const K: &[&str] = LANGS;
        if has(c, &["sourceCode", "hljs", "hl", "highlight", "code", "prettyprint", "chroma", "src"]) {
            for x in c.split_whitespace() {
                let x = x.strip_prefix("src-").unwrap_or(x);
                if K.contains(&x) {
                    return Some(x.to_string());
                }
            }
        }
        None
    };
    if let Some(l) = look(i) {
        return l;
    }
    for j in i + 1..(d.nodes[i].end as usize).min(i + 12) {
        if d.nodes[j].tag == Code {
            if let Some(l) = look(j) {
                return l;
            }
        }
    }
    let mut p = i;
    for _ in 0..4 {
        p = d.nodes[p].parent as usize;
        if p == 0 || matches!(d.nodes[p].tag, Body | Article | Main | Section) {
            break;
        }
        if let Some(l) = look(p) {
            return l;
        }
    }
    String::new()
}
