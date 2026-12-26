//! Block feature matrix. Column-major so the forest can bin and test whole columns with SIMD.
use crate::blocks::*;
use crate::dom::{Dom, Tag};
use crate::meta::Meta;

/// `need[k]` false means column k is never read by the model and is not computed.
pub struct Matrix<'a> {
    pub n: usize,
    pub cols: Vec<Vec<f32>>,
    pub names: Vec<&'static str>,
    need: &'a [bool],
}
impl<'a> Matrix<'a> {
    fn new(n: usize, need: &'a [bool]) -> Self {
        Matrix { n, cols: Vec::with_capacity(200), names: Vec::with_capacity(200), need }
    }
    #[inline]
    fn col(&mut self, name: &'static str, f: impl FnMut(usize) -> f32) {
        self.names.push(name);
        let on = self.need.get(self.cols.len()).copied().unwrap_or(self.need.is_empty());
        self.cols.push(if on { (0..self.n).map(f).collect() } else { Vec::new() });
    }
}
#[inline]
fn ln(x: f32) -> f32 {
    // fast log2(1+x); monotone, which is all a tree needs
    let v = (1.0 + x).to_bits();
    let e = (v >> 23) as f32 - 127.0;
    let m = f32::from_bits((v & 0x7F_FFFF) | 0x3F80_0000);
    e + (m - 1.0) * (1.3465 - 0.3465 * (m - 1.0) - 0.0).min(1.3465)
}
#[inline]
fn rt(a: f32, b: f32) -> f32 {
    if b > 0.0 {
        a / b
    } else {
        0.0
    }
}
fn tagcat(t: Tag) -> f32 {
    use Tag::*;
    match t {
        P => 1.,
        H1 => 2.,
        H2 => 3.,
        H3 => 4.,
        H4 | H5 | H6 => 5.,
        Li => 6.,
        Td => 7.,
        Th => 8.,
        Pre => 9.,
        Blockquote => 10.,
        Dt => 11.,
        Dd => 12.,
        Figcaption => 13.,
        Div => 14.,
        Section | Article | Main => 15.,
        Header | Footer | Nav | Aside => 16.,
        Summary | Details => 17.,
        Custom => 18.,
        Caption => 19.,
        _ => 20.,
    }
}
pub fn is_prose(b: &Block) -> bool {
    let s = &b.s;
    let ld = rt(s.link_words, s.words);
    b.flags & (F_NAV | F_FOOTER | F_HIDDEN | F_BUTTON | F_DIALOG) == 0
        && b.flags & K_COOKIE == 0
        && ld < 0.35
        && ((s.words >= 10.0 && s.stops + s.commas > 0) || s.words >= 25.0)
}
/// Prefix sums over blocks so any element's totals are O(1).
pub struct Prefix {
    pub w: Vec<f32>,
    pub lw: Vec<f32>,
    pub pw: Vec<f32>,
    pub hd: Vec<f32>,
    pub cm: Vec<f32>,
    pub lx: Vec<f32>,
}
pub struct Context {
    pub pre: Prefix,
    pub prose: Vec<bool>,
    pub sec: Vec<u32>,      // index of the governing heading block + 1
    pub best: u32,          // main container
    pub anc: Vec<[u32; 7]>, // nearest block elements, innermost first
}
fn title_tokens(s: &str) -> Vec<u32> {
    let mut v: Vec<u32> = s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|x| !x.is_empty())
        .map(|x| {
            let mut h = 7u32;
            for b in x.to_lowercase().bytes() {
                h = crate::lex::mix(h, b);
            }
            h
        })
        .collect();
    v.sort_unstable();
    v
}
fn sim(a: &[u32], b: &[u32]) -> f32 {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            _ => {
                n += 1;
                i += 1;
                j += 1;
            }
        }
    }
    rt(2.0 * n as f32, (a.len() + b.len()) as f32)
}

pub fn build<'a>(d: &Dom, pg: &Page, meta: &Meta, need: &'a [bool]) -> (Matrix<'a>, Context) {
    let bs = &pg.blocks;
    let els = &pg.bels;
    let n = bs.len();
    let mut m = Matrix::new(n, need);
    let prose: Vec<bool> = bs.iter().map(is_prose).collect();
    macro_rules! prefix {
        ($f:expr) => {{
            let mut v = Vec::with_capacity(n + 1);
            let mut a = 0.0f32;
            v.push(0.0);
            for i in 0..n {
                let f: f32 = $f(i);
                a += f;
                v.push(a);
            }
            v
        }};
    }
    let pre = Prefix {
        w: prefix!(|i: usize| bs[i].s.words),
        lw: prefix!(|i: usize| bs[i].s.link_words),
        pw: prefix!(|i: usize| if prose[i] { bs[i].s.words } else { 0.0 }),
        hd: prefix!(|i: usize| if bs[i].level > 0 { 1.0 } else { 0.0 }),
        cm: prefix!(|i: usize| (bs[i].s.commas + bs[i].s.stops) as f32),
        lx: prefix!(|i: usize| bs[i].s.lex_sum),
    };
    let rng = |v: &Vec<f32>, e: usize| v[els[e].b1 as usize] - v[els[e].b0 as usize];
    let tot = pre.w[n];
    let tprose = pre.pw[n];
    // ancestors, collapsing wrappers that hold exactly the same blocks
    let mut anc = vec![[0u32; 7]; n];
    let mut parent_real = vec![0u32; els.len()];
    for e in 1..els.len() {
        let mut p = els[e].parent;
        while p != 0 && els[p as usize].b0 == els[e].b0 && els[p as usize].b1 == els[e].b1 {
            p = els[p as usize].parent;
        }
        parent_real[e] = p;
    }
    for i in 0..n {
        let mut e = bs[i].bel;
        for slot in anc[i].iter_mut() {
            *slot = e;
            e = parent_real[e as usize];
        }
    }
    // aggregate class evidence down the tree
    let ne = els.len();
    let (mut lsum, mut lmin, mut lmax) = (vec![0.0f32; ne], vec![0.0f32; ne], vec![0.0f32; ne]);
    for e in 1..ne {
        let p = els[e].parent as usize;
        lsum[e] = lsum[p] * 0.8 + els[e].lex;
        lmin[e] = lmin[p].min(els[e].lex);
        lmax[e] = lmax[p].max(els[e].lex);
    }
    // repeated siblings: same parent, tag and class
    let mut groups: Map<(u32, u32), (f32, f32, f32, f32)> = Map::default();
    for e in els.iter().skip(1) {
        if e.b1 > e.b0 {
            let g = groups.entry((e.parent, e.sig)).or_default();
            g.0 += 1.0;
            g.1 += pre.w[e.b1 as usize] - pre.w[e.b0 as usize];
            g.2 += pre.lw[e.b1 as usize] - pre.lw[e.b0 as usize];
            g.3 += pre.hd[e.b1 as usize] - pre.hd[e.b0 as usize];
        }
    }
    // per element: nearest enclosing repeated group (count, words per item, link density, headings per item, element)
    let mut grp = vec![(0.0f32, 0.0f32, 0.0f32, 0.0f32, 0u32); ne];
    for e in 1..ne {
        grp[e] = grp[els[e].parent as usize];
        if els[e].b1 > els[e].b0 {
            let g = groups[&(els[e].parent, els[e].sig)];
            let wide = els[e].b1 - els[e].b0 > 1 || grp[e].0 == 0.0;
            if g.0 >= 3.0 && wide {
                grp[e] = (g.0, g.1 / g.0, rt(g.2, g.1), g.3 / g.0, e as u32);
            }
        }
    }
    // main container: descend while one child keeps most of the prose
    let mut best = 0u32;
    {
        let target = if tprose > 0.0 { &pre.pw } else { &pre.w };
        let mut kids: Vec<Vec<u32>> = vec![Vec::new(); ne];
        for e in 1..ne {
            if els[e].b1 > els[e].b0 {
                kids[els[e].parent as usize].push(e as u32);
            }
        }
        loop {
            let have = rng(target, best as usize);
            let Some(&k) = kids[best as usize]
                .iter()
                .max_by(|a, b| rng(target, **a as usize).total_cmp(&rng(target, **b as usize)))
            else {
                break;
            };
            if rng(target, k as usize) >= 0.65 * have && have > 0.0 {
                best = k;
            } else {
                break;
            }
        }
    }
    let (m0, m1) = (els[best as usize].b0 as usize, els[best as usize].b1 as usize);
    // governing heading
    let mut sec = vec![0u32; n];
    let mut last = 0u32;
    for i in 0..n {
        sec[i] = last;
        if bs[i].level > 0 {
            last = i as u32 + 1;
        }
    }
    let mut nexth = vec![n as u32; n];
    let mut nx = n as u32;
    for i in (0..n).rev() {
        nexth[i] = nx;
        if bs[i].level > 0 {
            nx = i as u32;
        }
    }
    // repeats
    let mut dup: Map<u32, u32> = Map::default();
    let mut paths: Map<u32, (u32, f32)> = Map::default();
    for b in bs {
        *dup.entry(b.s.text_hash).or_default() += 1;
        let p = paths.entry(els[b.bel as usize].path).or_default();
        p.0 += 1;
        p.1 += b.s.words;
    }
    let title = title_tokens(&meta.title_raw);
    let mut h1 = n;
    let mut bestsim = 0.0;
    let mut tsim = vec![0.0f32; n];
    for i in 0..n {
        if bs[i].s.runs <= 40 && (bs[i].level > 0 || bs[i].s.runs >= 3) {
            let t = block_text(d, pg, &bs[i]);
            let s = sim(&title_tokens(&t), &title);
            tsim[i] = s;
            let sc = s + if bs[i].level == 1 {
                0.5
            } else if bs[i].level > 0 {
                0.2
            } else {
                0.0
            };
            if sc > bestsim && bs[i].flags & (F_NAV | F_HIDDEN | F_FOOTER) == 0 {
                bestsim = sc;
                h1 = i;
            }
        }
    }
    let first_prose = prose.iter().position(|x| *x).unwrap_or(n);
    let last_prose = prose.iter().rposition(|x| *x).unwrap_or(0);

    // ---- block ----
    let s = |i: usize| &bs[i].s;
    m.col("tag", |i| tagcat(els[bs[i].bel as usize].tag));
    m.col("level", |i| bs[i].level as f32);
    m.col("words", |i| ln(s(i).words));
    m.col("chars_per_word", |i| rt(s(i).chars as f32, s(i).words));
    m.col("ld", |i| rt(s(i).link_words, s(i).words));
    m.col("links", |i| s(i).links as f32);
    m.col("btn", |i| rt(s(i).button_words, s(i).words));
    m.col("digits", |i| rt(s(i).digits as f32, s(i).chars as f32));
    m.col("caps", |i| rt(s(i).caps_words as f32, s(i).runs as f32));
    m.col("upper", |i| rt(s(i).upper as f32, s(i).chars as f32));
    m.col("commas", |i| ln(s(i).commas as f32));
    m.col("stops", |i| ln(s(i).stops as f32));
    m.col("punct", |i| rt(s(i).punct as f32, s(i).words));
    m.col("end", |i| s(i).end as f32);
    m.col("first", |i| s(i).first as f32);
    m.col("money", |i| (s(i).money as f32).min(3.0));
    m.col("special", |i| {
        (s(i).special & 1) as f32 * 4.0 + (s(i).special & 2) as f32 + ((s(i).special & 4) >> 2) as f32
    });
    m.col("codey", |i| ((s(i).special >> 4) & 1) as f32);
    m.col("brs", |i| s(i).brs as f32);
    m.col("bold", |i| rt(s(i).bold_words, s(i).words));
    m.col("lex_mean", |i| rt(s(i).lex_sum, s(i).lex_n));
    m.col("lex_sum", |i| s(i).lex_sum);
    m.col("lex_min", |i| s(i).lex_min);
    m.col("lex_max", |i| s(i).lex_max);
    m.col("prose", |i| prose[i] as u8 as f32);
    m.col("tsim", |i| tsim[i]);
    m.col("dup", |i| dup[&s(i).text_hash] as f32);
    // ---- context flags ----
    macro_rules! flag { ($($n:literal : $b:expr),* $(,)?) => { $( m.col($n, |i| (bs[i].flags & $b != 0) as u8 as f32); )* } }
    flag! { "f_nav": F_NAV, "f_header": F_HEADER, "f_footer": F_FOOTER, "f_aside": F_ASIDE, "f_main": F_MAIN, "f_article": F_ARTICLE, "f_form": F_FORM, "f_hidden": F_HIDDEN, "f_ariahid": F_ARIAHID,
    "f_sr": F_SR, "f_noscript": F_NOSCRIPT, "f_dialog": F_DIALOG | K_MODAL, "f_li": F_LI, "f_table": F_TABLE, "f_pre": F_PRE | F_CODE, "f_fig": F_FIG | K_CAPTION, "f_label": F_LABEL, "f_dl": F_DL, "f_quote": F_QUOTE, "f_template": F_TEMPLATE,
    "k_nav": K_NAV, "k_foot": K_FOOT, "k_side": K_SIDE, "k_comment": K_COMMENT, "k_related": K_RELATED, "k_share": K_SHARE, "k_promo": K_PROMO, "k_cookie": K_COOKIE, "k_crumb": K_CRUMB,
    "k_meta": K_META, "k_author": K_AUTHOR, "k_content": K_CONTENT, "k_ad": K_AD, "k_toc": K_TOC, "k_card": K_CARD, "k_product": K_PRODUCT, "k_post": K_POST, "k_tags": K_TAGS, "k_pager": K_PAGER,
    "k_search": K_SEARCH, "k_filter": K_FILTER, "k_cart": K_CART, "k_review": K_REVIEW, "k_desc": K_DESC, "k_head": K_HEAD, "k_login": K_LOGIN }
    m.col("own_kw", |i| (bs[i].own >> 32).count_ones() as f32);
    m.col("own_meta", |i| (bs[i].own & (K_META | K_AUTHOR | K_TAGS) != 0) as u8 as f32);
    m.col("own_title", |i| (bs[i].own & K_TITLE != 0) as u8 as f32);
    m.col("depth", |i| bs[i].depth as f32);
    m.col("li_depth", |i| bs[i].li_depth as f32);
    m.col("inline_cls", |i| bs[i].inline_cls);
    // ---- learned class evidence ----
    m.col("cls0", |i| els[bs[i].bel as usize].lex);
    m.col("cls1", |i| els[anc[i][1] as usize].lex);
    m.col("cls2", |i| els[anc[i][2] as usize].lex);
    m.col("cls_sum", |i| lsum[bs[i].bel as usize]);
    m.col("cls_min", |i| lmin[bs[i].bel as usize]);
    m.col("cls_max", |i| lmax[bs[i].bel as usize]);
    // ---- position ----
    let nf = n.max(1) as f32;
    m.col("pos", |i| i as f32 / nf);
    m.col("wpos", |i| rt(pre.w[i], tot));
    m.col("ppos", |i| rt(pre.pw[i], tprose));
    m.col("from_h1", |i| if h1 < n { (i as f32 - h1 as f32).clamp(-40.0, 200.0) } else { -99.0 });
    m.col("from_first", |i| (i as f32 - first_prose as f32).clamp(-60.0, 60.0));
    m.col("from_last", |i| (i as f32 - last_prose as f32).clamp(-60.0, 60.0));
    // ---- main container ----
    m.col("in_best", |i| (i >= m0 && i < m1) as u8 as f32);
    m.col("best_dist", |i| {
        if i < m0 {
            i as f32 - m0 as f32
        } else if i >= m1 {
            (i - m1 + 1) as f32
        } else {
            0.0
        }
    });
    // ---- enclosing elements ----
    const AN: [[&str; 6]; 4] = [
        ["a1w", "a1ld", "a1pr", "a1n", "a1ps", "a1lx"],
        ["a2w", "a2ld", "a2pr", "a2n", "a2ps", "a2lx"],
        ["a3w", "a3ld", "a3pr", "a3n", "a3ps", "a3lx"],
        ["a5w", "a5ld", "a5pr", "a5n", "a5ps", "a5lx"],
    ];
    for (k, a) in [1usize, 2, 3, 5].into_iter().zip(AN) {
        let e = |i: usize| anc[i][k] as usize;
        m.col(a[0], |i| ln(rng(&pre.w, e(i))));
        m.col(a[1], |i| rt(rng(&pre.lw, e(i)), rng(&pre.w, e(i))));
        m.col(a[2], |i| rt(rng(&pre.pw, e(i)), rng(&pre.w, e(i))));
        m.col(a[3], |i| ln((els[e(i)].b1 - els[e(i)].b0) as f32));
        m.col(a[4], |i| rt(rng(&pre.pw, e(i)), tprose));
        m.col(a[5], |i| rt(rng(&pre.lx, e(i)), (els[e(i)].b1 - els[e(i)].b0) as f32));
    }
    // ---- repetition ----
    let g = |i: usize| &grp[bs[i].bel as usize];
    m.col("g_n", |i| ln(g(i).0));
    m.col("g_w", |i| ln(g(i).1));
    m.col("g_ld", |i| g(i).2);
    m.col("g_h", |i| g(i).3);
    m.col("g_share", |i| if g(i).4 == 0 { 0.0 } else { rt(g(i).0 * g(i).1, tot) });
    m.col("path_n", |i| ln(paths[&els[bs[i].bel as usize].path].0 as f32));
    m.col("path_w", |i| rt(paths[&els[bs[i].bel as usize].path].1, tot));
    // what the other items of the same list look like
    let mut pe: Map<u32, (f32, f32, f32, f32)> = Map::default();
    for (i, b) in bs.iter().enumerate() {
        let e = pe.entry(els[b.bel as usize].path).or_default();
        e.0 += rt(b.s.lex_sum, b.s.lex_n.sqrt());
        if prose[i] {
            e.1 += 1.0;
        }
        e.2 += b.s.link_words;
        e.3 += b.s.words;
    }
    let pq = |i: usize| {
        let k = els[bs[i].bel as usize].path;
        (pe[&k], paths[&k].0 as f32)
    };
    m.col("path_lx", |i| {
        let (e, c) = pq(i);
        e.0 / c
    });
    m.col("path_pr", |i| {
        let (e, c) = pq(i);
        e.1 / c
    });
    m.col("path_ld", |i| {
        let (e, _) = pq(i);
        rt(e.2, e.3)
    });
    // shops: prices inside the repeated item, distance from the buy box
    let mut mp = Vec::with_capacity(n + 1);
    let mut a = 0.0f32;
    mp.push(0.0);
    for b in bs {
        a += (b.s.money > 0) as u8 as f32;
        mp.push(a);
    }
    m.col("g_money", |i| {
        let k = g(i).4 as usize;
        if k == 0 {
            -1.0
        } else {
            rng(&mp, k).min(9.0)
        }
    });
    let lo = if h1 < n { h1 } else { 0 };
    let buy = (lo..n).find(|&i| {
        bs[i].flags & (F_NAV | F_HEADER | F_HIDDEN | F_FOOTER) == 0
            && bs[i].flags & K_CART != 0
            && bs[i].s.words < 8.0
            && (bs[i].s.button_words > 0.0 || bs[i].flags & F_BUTTON != 0)
    });
    m.col("from_buy", |i| buy.map_or(-300.0, |b| (i as f32 - b as f32).clamp(-200.0, 400.0)));
    // ---- governing heading ----
    let h = |i: usize| (sec[i] as usize).checked_sub(1);
    m.col("h_lex", |i| h(i).map_or(0.0, |j| rt(bs[j].s.lex_sum, bs[j].s.lex_n.sqrt())));
    m.col("h_level", |i| h(i).map_or(0.0, |j| bs[j].level as f32));
    m.col("h_dist", |i| h(i).map_or(99.0, |j| (i - j) as f32));
    m.col("h_words", |i| h(i).map_or(0.0, |j| bs[j].s.words));
    m.col("sec_w", |i| ln(pre.w[nexth[i] as usize] - pre.w[i + 1]));
    m.col("sec_ld", |i| rt(pre.lw[nexth[i] as usize] - pre.lw[i + 1], pre.w[nexth[i] as usize] - pre.w[i + 1]));
    // ---- neighbours ----
    const NB: [[&str; 7]; 4] = [
        ["p1w", "p1ld", "p1t", "p1x", "p1s", "p1m", "p1c"],
        ["n1w", "n1ld", "n1t", "n1x", "n1s", "n1m", "n1c"],
        ["p2w", "p2ld", "p2t", "p2x", "p2s", "p2m", "p2c"],
        ["n2w", "n2ld", "n2t", "n2x", "n2s", "n2m", "n2c"],
    ];
    for (o, a) in [-1isize, 1, -2, 2].into_iter().zip(NB) {
        let j = |i: usize| {
            let k = i as isize + o;
            if k >= 0 && (k as usize) < n {
                Some(k as usize)
            } else {
                None
            }
        };
        m.col(a[0], |i| j(i).map_or(-1.0, |j| ln(bs[j].s.words)));
        m.col(a[1], |i| j(i).map_or(-1.0, |j| rt(bs[j].s.link_words, bs[j].s.words)));
        m.col(a[2], |i| j(i).map_or(0.0, |j| tagcat(els[bs[j].bel as usize].tag)));
        m.col(a[3], |i| j(i).map_or(0.0, |j| rt(bs[j].s.lex_sum, bs[j].s.lex_n.sqrt())));
        m.col(a[4], |i| {
            j(i).map_or(0.0, |j| {
                (els[bs[j].bel as usize].sig == els[bs[i].bel as usize].sig) as u8 as f32
                    + 2.0 * (anc[j][1] == anc[i][1]) as u8 as f32
            })
        });
        m.col(a[5], |i| j(i).map_or(0.0, |j| prose[j] as u8 as f32));
        m.col(a[6], |i| j(i).map_or(0.0, |j| lsum[bs[j].bel as usize]));
    }
    // ---- windows ----
    for (k, a) in [(5usize, ["w5p", "w5ld", "w5w"]), (15, ["w15p", "w15ld", "w15w"])] {
        let r = |i: usize| (i.saturating_sub(k), (i + k + 1).min(n));
        m.col(a[0], |i| {
            let (x, y) = r(i);
            rt(pre.pw[y] - pre.pw[x], pre.w[y] - pre.w[x])
        });
        m.col(a[1], |i| {
            let (x, y) = r(i);
            rt(pre.lw[y] - pre.lw[x], pre.w[y] - pre.w[x])
        });
        m.col(a[2], |i| {
            let (x, y) = r(i);
            ln(pre.w[y] - pre.w[x])
        });
    }
    // ---- page ----
    let c = |t: Tag| pg.counts[t as usize] as f32;
    let vis = bs.iter().filter(|b| b.flags & (F_HIDDEN | F_NAV | F_FOOTER) == 0).count().max(1) as f32;
    let cards = grp.iter().map(|g| if g.3 > 0.5 { g.0 } else { 0.0 }).fold(0.0f32, f32::max);
    let longest = bs.iter().zip(&prose).filter(|x| *x.1).map(|x| x.0.s.words).fold(0.0f32, f32::max);
    let moneyn = bs.iter().filter(|b| b.s.money > 0).count() as f32;
    let postn = bs.iter().filter(|b| b.flags & (K_POST | K_COMMENT) != 0).count() as f32;
    let maxsum = lsum.iter().fold(0.0f32, |a, b| a.max(*b));
    for (nm, v) in [
        ("pg_w", ln(tot)),
        ("pg_n", ln(nf)),
        ("pg_ld", rt(pre.lw[n], tot)),
        ("pg_prose", rt(tprose, tot)),
        ("pg_pn", ln(prose.iter().filter(|x| **x).count() as f32)),
        ("pg_vis", vis / nf),
        ("pg_art", c(Tag::Article).min(30.0)),
        ("pg_p", ln(c(Tag::P))),
        ("pg_h1", c(Tag::H1).min(9.0)),
        ("pg_h", ln(pre.hd[n])),
        ("pg_li", ln(c(Tag::Li))),
        ("pg_table", ln(c(Tag::Table))),
        ("pg_pre", ln(c(Tag::Pre))),
        ("pg_form", c(Tag::Form).min(20.0)),
        ("pg_btn", ln(c(Tag::Button))),
        ("pg_cards", ln(cards)),
        ("pg_long", ln(longest)),
        ("pg_money", ln(moneyn)),
        ("pg_post", postn / nf),
        ("pg_kind", meta.kind as f32),
        ("pg_ogart", meta.og_article as u8 as f32),
        ("pg_path", meta.path_depth as f32),
        ("pg_slug", meta.slug_words as f32),
        ("pg_best", rt(rng(&pre.w, best as usize), tot)),
        ("pg_main", c(Tag::Main).min(3.0)),
        ("pg_cls", maxsum),
        ("src", 1.0),
    ] {
        m.col(nm, |_| v);
    }
    (m, Context { pre, prose, sec, best, anc })
}

/// Second stage: how the first stage judged the neighbourhood.
pub fn stack(m: &mut Matrix, pg: &Page, cx: &Context, p: &[f32]) {
    let bs = &pg.blocks;
    let els = &pg.bels;
    let n = bs.len();
    let mut pp = Vec::with_capacity(n + 1);
    let mut a = 0.0f32;
    pp.push(0.0);
    for i in 0..n {
        a += p[i] * bs[i].s.words;
        pp.push(a);
    }
    let mut pc = Vec::with_capacity(n + 1);
    let mut a = 0.0f32;
    pc.push(0.0);
    for x in p.iter().take(n) {
        a += x;
        pc.push(a);
    }
    let w = &cx.pre.w;
    let mean = |x: usize, y: usize| rt(pp[y] - pp[x], w[y] - w[x]);
    m.col("s_p", |i| p[i]);
    for (o, nm) in [(-1isize, "s_p1"), (1, "s_n1"), (-2, "s_p2"), (2, "s_n2"), (-3, "s_p3"), (3, "s_n3")] {
        m.col(nm, |i| {
            let k = i as isize + o;
            if k >= 0 && (k as usize) < n {
                p[k as usize]
            } else {
                -0.1
            }
        });
    }
    for (k, nm) in [(4usize, "s_w4"), (10, "s_w10"), (30, "s_w30")] {
        m.col(nm, |i| mean(i.saturating_sub(k), (i + k + 1).min(n)));
    }
    for (k, nm) in [(1usize, "s_a1"), (2, "s_a2"), (3, "s_a3"), (4, "s_a4"), (5, "s_a5"), (6, "s_a6")] {
        m.col(nm, |i| {
            let e = &els[cx.anc[i][k] as usize];
            mean(e.b0 as usize, e.b1 as usize)
        });
    }
    for (k, nm) in [(1usize, "s_c1"), (2, "s_c2"), (3, "s_c3")] {
        m.col(nm, |i| {
            let e = &els[cx.anc[i][k] as usize];
            rt(pc[e.b1 as usize] - pc[e.b0 as usize], (e.b1 - e.b0) as f32)
        });
    }
    // same-shaped blocks elsewhere on the page
    let mut path: Map<u32, (f32, f32)> = Map::default();
    let mut sig: Map<u32, (f32, f32)> = Map::default();
    for i in 0..n {
        let e = &els[bs[i].bel as usize];
        let x = path.entry(e.path).or_default();
        x.0 += p[i];
        x.1 += 1.0;
        let x = sig.entry(e.sig).or_default();
        x.0 += p[i];
        x.1 += 1.0;
    }
    m.col("s_path", |i| {
        let x = path[&els[bs[i].bel as usize].path];
        x.0 / x.1
    });
    m.col("s_sig", |i| {
        let x = sig[&els[bs[i].bel as usize].sig];
        x.0 / x.1
    });
    m.col("s_head", |i| (cx.sec[i] as usize).checked_sub(1).map_or(-0.1, |j| p[j]));
    // section under a heading
    m.col("s_below", |i| mean((i + 1).min(n), (i + 7).min(n)));
    m.col("s_above", |i| mean(i.saturating_sub(6), i));
    let tot = pp[n];
    m.col("s_before", |i| rt(pp[i], tot));
    m.col("s_after", |i| rt(tot - pp[i + 1], tot));
    let b = &els[cx.best as usize];
    let (bm, pm) = (mean(b.b0 as usize, b.b1 as usize), rt(tot, w[n]));
    m.col("s_best", |_| bm);
    m.col("s_page", |_| pm);
    m.col("s_mass", |_| ln(tot));
    // distance to the nearest confident content block
    let mut l = vec![99.0f32; n];
    let mut k = 99.0;
    for i in 0..n {
        k = if p[i] > 0.7 && bs[i].s.words >= 8.0 { 0.0 } else { k + 1.0f32 };
        l[i] = k.min(99.0);
    }
    let mut r = vec![99.0f32; n];
    k = 99.0;
    for i in (0..n).rev() {
        k = if p[i] > 0.7 && bs[i].s.words >= 8.0 { 0.0 } else { k + 1.0f32 };
        r[i] = k.min(99.0);
    }
    m.col("s_dl", |i| l[i]);
    m.col("s_dr", |i| r[i]);
}
