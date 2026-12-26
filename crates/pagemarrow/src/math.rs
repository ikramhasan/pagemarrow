//! MathML -> TeX. Prefers the TeX source publishers embed, falls back to converting presentation markup.
use crate::dom::{decoded, Attr, Dom, Tag};
pub fn tex(d: &Dom, i: usize) -> Option<(String, bool)> {
    let end = d.nodes[i].end as usize;
    let display = d.attr(i, Attr::Display) == Some("block");
    let mut t = None;
    for j in i + 1..end {
        if d.nodes[j].tag == Tag::Annotation
            && d.attr(j, Attr::Encoding).is_some_and(|e| e.contains("tex") || e.contains("TeX"))
        {
            t = Some(crate::meta::text(d, j, 1 << 20));
            break;
        }
    }
    let t = t.or_else(|| d.attr(i, Attr::Alttext).map(|a| decoded(a).into_owned())).unwrap_or_else(|| {
        let mut o = String::new();
        kids(d, i, &mut o);
        o
    });
    let mut t = t.trim();
    if let Some(x) = t.strip_prefix("{\\displaystyle").and_then(|x| x.strip_suffix('}')) {
        t = x.trim();
    }
    if t.is_empty() {
        None
    } else {
        Some((t.to_string(), display))
    }
}
const fn hex(c: u8) -> bool {
    c.is_ascii_hexdigit()
}
fn nm<'a>(d: &Dom<'a>, i: usize) -> &'a str {
    d.attr(i, Attr::TagName).unwrap_or("")
}
/// MathJax output saved without its MathML copy.
pub fn is_mjx(d: &Dom, i: usize) -> bool {
    nm(d, i).eq_ignore_ascii_case("mjx-container")
        && !(i + 1..d.nodes[i].end as usize).any(|j| d.nodes[j].tag == Tag::Math)
        && (i + 1..d.nodes[i].end as usize).any(|j| nm(d, j) == "mjx-c")
}
pub fn mjx(d: &Dom, i: usize) -> String {
    let mut o = String::new();
    mj(d, i, &mut o);
    o
}
/// First descendant called `want`, without looking inside the other roles of the same construct.
fn role(d: &Dom, i: usize, want: &str, roles: &[&str]) -> Option<usize> {
    let mut j = i + 1;
    while j < d.nodes[i].end as usize {
        let n = nm(d, j);
        if n == want {
            return Some(j);
        }
        j = if roles.contains(&n) { d.nodes[j].end as usize } else { j + 1 };
    }
    None
}
/// Letters from the mathematical alphanumeric block back to plain ones.
fn plain(c: char) -> char {
    let u = c as u32;
    if (0x1D400..0x1D6A4).contains(&u) {
        let k = (u - 0x1D400) % 52;
        return (if k < 26 { b'A' + k as u8 } else { b'a' + (k - 26) as u8 }) as char;
    }
    if (0x1D6A8..0x1D7CA).contains(&u) {
        let k = (u - 0x1D6A8) % 58;
        if k < 25 {
            return char::from_u32(0x391 + k).unwrap_or(c);
        }
        if (26..51).contains(&k) {
            return char::from_u32(0x3B1 + k - 26).unwrap_or(c);
        }
    }
    if (0x1D7CE..0x1D800).contains(&u) {
        return (b'0' + ((u - 0x1D7CE) % 10) as u8) as char;
    }
    c
}
fn mj(d: &Dom, i: usize, o: &mut String) {
    let n = nm(d, i);
    let get = |r: &str, roles: &[&str]| role(d, i, r, roles).map(|x| mjx(d, x).trim().to_string()).unwrap_or_default();
    let ch: Vec<usize> = d.children(i).filter(|&c| d.nodes[c].tag != Tag::Text).collect();
    const F: &[&str] = &["mjx-num", "mjx-den"];
    const U: &[&str] = &["mjx-over", "mjx-under", "mjx-base"];
    match n {
        "mjx-c" => {
            let t = crate::meta::text(d, i, 8);
            let c = t.trim().chars().next().or_else(|| {
                d.attr(i, Attr::Class).unwrap_or("").split_whitespace().find_map(|x| {
                    x.strip_prefix("mjx-c")
                        .filter(|h| !h.is_empty() && h.bytes().all(hex))
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .and_then(char::from_u32)
                })
            });
            if let Some(c) = c.filter(|c| !matches!(c, '\u{2061}'..='\u{2064}')) {
                let c = plain(c).to_string();
                if let Some(m) = sym(&c) {
                    o.push_str(m);
                    o.push(' ');
                } else {
                    o.push_str(&c);
                }
            }
        }
        "mjx-assistive-mml" | "mjx-surd" => {}
        "mjx-mfrac" => o.push_str(&format!("\\frac{{{}}}{{{}}}", get("mjx-num", F), get("mjx-den", F))),
        "mjx-msqrt" => o.push_str(&format!("\\sqrt{{{}}}", get("mjx-box", &["mjx-surd"]))),
        "mjx-msub" | "mjx-msup" | "mjx-msubsup" if ch.len() > 1 => {
            let b = grp2(mjx(d, ch[0]).trim().to_string());
            let s: Vec<String> = d
                .children(ch[1])
                .filter(|&c| d.nodes[c].tag != Tag::Text && nm(d, c) != "mjx-spacer")
                .map(|c| grp(mjx(d, c).trim().to_string()))
                .collect();
            o.push_str(&b);
            match (n, s.as_slice()) {
                ("mjx-msub", [x, ..]) => o.push_str(&format!("_{x}")),
                ("mjx-msup", [x, ..]) => o.push_str(&format!("^{x}")),
                (_, [p, b]) => o.push_str(&format!("_{b}^{p}")),
                _ => {}
            }
        }
        "mjx-munderover" | "mjx-munder" | "mjx-mover" => {
            o.push_str(&get("mjx-base", U));
            let (u, v) = (get("mjx-under", U), get("mjx-over", U));
            if !u.is_empty() {
                o.push_str(&format!("_{}", grp(u)));
            }
            if !v.is_empty() {
                o.push_str(&format!("^{}", grp(v)));
            }
        }
        "mjx-mtext" => {
            let t: String =
                (i + 1..d.nodes[i].end as usize).filter(|&j| nm(d, j) == "mjx-c").map(|j| mjx(d, j)).collect();
            o.push_str(&format!("\\text{{{t}}}"));
        }
        "mjx-mtr" | "mjx-mlabeledtr" => {
            let r: Vec<String> =
                ch.iter().filter(|&&c| nm(d, c) == "mjx-mtd").map(|&c| mjx(d, c).trim().to_string()).collect();
            if !o.is_empty() && !o.ends_with("{matrix} ") {
                o.push_str(" \\\\ ");
            }
            o.push_str(&r.join(" & "));
        }
        "mjx-mtable" => {
            let mut t = String::from("\\begin{matrix} ");
            for c in ch {
                mj(d, c, &mut t);
            }
            o.push_str(&t);
            o.push_str(" \\end{matrix}");
        }
        _ => {
            for c in ch {
                mj(d, c, o);
            }
        }
    }
}
fn kids(d: &Dom, i: usize, o: &mut String) {
    for c in d.children(i) {
        if o.ends_with('\u{2}') && d.nodes[c].tag != Tag::Text {
            o.pop();
            continue;
        } // closing fence already part of the environment
        conv(d, c, o);
    }
    if o.ends_with('\u{2}') {
        o.pop();
    }
}
fn base(s: String) -> String {
    if s.is_empty() {
        "{}".into()
    } else {
        grp2(s)
    }
}
fn arg(d: &Dom, i: usize) -> String {
    let mut o = String::new();
    conv(d, i, &mut o);
    o.trim().to_string()
}
fn grp(s: String) -> String {
    if s.chars().count() == 1 {
        s
    } else {
        format!("{{{s}}}")
    }
}
fn conv(d: &Dom, i: usize, o: &mut String) {
    if d.nodes[i].tag == Tag::Text {
        let t = decoded(d.text(i));
        let t = t.trim();
        o.push_str(t);
        return;
    }
    let name = d.attr(i, Attr::TagName).unwrap_or("").to_ascii_lowercase();
    let c: Vec<usize> = d.children(i).filter(|&c| d.nodes[c].tag != Tag::Text).collect();
    let a = |k: usize| c.get(k).map_or(String::new(), |&x| arg(d, x));
    match name.as_str() {
        "mi" | "mn" | "mo" => {
            let mut t = String::new();
            kids(d, i, &mut t);
            let t: String = t.chars().filter(|c| !matches!(c, '\u{2061}'..='\u{2064}' | '\u{200b}')).collect();
            let m = sym(&t);
            if name == "mi" && t.chars().count() > 1 && t.is_ascii() {
                o.push_str(&if matches!(
                    t.as_str(),
                    "sin" | "cos" | "tan" | "log" | "ln" | "exp" | "lim" | "max" | "min" | "det" | "sup" | "inf"
                ) {
                    format!("\\{t} ")
                } else {
                    format!("\\mathrm{{{t}}}")
                });
            } else if let Some(m) = m {
                o.push_str(m);
                o.push(' ');
            } else {
                o.push_str(&t);
            }
        }
        "mtext" | "ms" => {
            let mut t = String::new();
            kids(d, i, &mut t);
            if !t.trim().is_empty() {
                o.push_str(&format!("\\text{{{t}}}"));
            }
        }
        "mspace" => {
            let w = d
                .attr(i, Attr::Width)
                .and_then(|w| w.trim().strip_suffix("em").and_then(|x| x.trim().parse::<f32>().ok()))
                .unwrap_or(0.0);
            o.push_str(if w >= 1.9 {
                "\\qquad "
            } else if w >= 0.9 {
                "\\quad "
            } else {
                " "
            });
        }
        "mmultiscripts" => {
            // base, (sub, sup)*, <mprescripts/>, (sub, sup)*
            let nm = |x: usize| d.attr(x, Attr::TagName).unwrap_or("").to_ascii_lowercase();
            let cut = c.iter().position(|&x| nm(x) == "mprescripts").unwrap_or(c.len());
            let pairs = |v: &[usize]| {
                let mut r = String::new();
                for p in v.chunks(2) {
                    for (k, &x) in p.iter().enumerate() {
                        let t = arg(d, x);
                        if !t.is_empty() && nm(x) != "none" {
                            r.push(if k == 0 { '_' } else { '^' });
                            r.push_str(&grp(t));
                        }
                    }
                }
                r
            };
            let pre = pairs(c.get(cut + 1..).unwrap_or(&[]));
            if !pre.is_empty() {
                o.push_str("{}");
                o.push_str(&pre);
                o.push(' ');
            }
            o.push_str(&grp2(a(0)));
            o.push_str(&pairs(c.get(1..cut).unwrap_or(&[])));
        }
        "menclose" => {
            let t = c.iter().map(|&x| arg(d, x)).collect::<String>();
            o.push_str(&match d.attr(i, Attr::Notation) {
                Some("top") => format!("\\overline{{{t}}}"),
                Some("bottom") => format!("\\underline{{{t}}}"),
                Some("box") => format!("\\boxed{{{t}}}"),
                _ => t,
            });
        }
        "msup" => o.push_str(&format!("{}^{}", base(a(0)), grp(a(1)))),
        "msub" => o.push_str(&format!("{}_{}", base(a(0)), grp(a(1)))),
        "msubsup" | "munderover" => o.push_str(&format!("{}_{}^{}", grp2(a(0)), grp(a(1)), grp(a(2)))),
        "mfrac" => o.push_str(&format!("\\frac{{{}}}{{{}}}", a(0), a(1))),
        "mroot" => o.push_str(&format!("\\sqrt[{}]{{{}}}", a(1), a(0))),
        "msqrt" => {
            let mut t = String::new();
            kids(d, i, &mut t);
            o.push_str(&format!("\\sqrt{{{}}}", t.trim()));
        }
        "mover" => {
            let (x, y) = (a(0), a(1));
            o.push_str(&match y.trim() {
                "¯" | "‾" | "―" | "_" => format!("\\overline{{{x}}}"),
                "^" | "ˆ" => format!("\\hat{{{x}}}"),
                "~" | "˜" => format!("\\tilde{{{x}}}"),
                "\\to" | "⃗" => format!("\\vec{{{x}}}"),
                "˙" | "." => format!("\\dot{{{x}}}"),
                "⏞" => format!("\\overbrace{{{x}}}"),
                _ => format!("{}^{}", grp2(x), grp(y)),
            });
        }
        "munder" if a(1).trim() == "⏟" => o.push_str(&format!("\\underbrace{{{}}}", a(0))),
        "munder" => o.push_str(&format!("{}_{}", grp2(a(0)), grp(a(1)))),
        "mfenced" => {
            o.push('(');
            o.push_str(&c.iter().map(|&x| arg(d, x)).collect::<Vec<_>>().join(", "));
            o.push(')');
        }
        // a numbered equation: the first cell is its label
        "mtable" if c.len() == 1 && nm(d, c[0]).eq_ignore_ascii_case("mlabeledtr") => {
            let r: Vec<usize> = d.children(c[0]).filter(|&x| d.nodes[x].tag != Tag::Text).collect();
            for &x in r.iter().skip(1) {
                o.push_str(&arg(d, x));
            }
            if let Some(&l) = r.first() {
                let l = crate::meta::text(d, l, 20);
                let l = l.trim().trim_matches(['(', ')']);
                if !l.is_empty() {
                    o.push_str(&format!(" \\tag{{{l}}}"));
                }
            }
        }
        "mtable" => {
            let r: Vec<String> = c
                .iter()
                .map(|&r| {
                    d.children(r)
                        .filter(|&x| d.nodes[x].tag != Tag::Text)
                        .map(|x| arg(d, x))
                        .collect::<Vec<_>>()
                        .join(" & ")
                })
                .collect();
            // a fence on either side names the environment
            let end = o.trim_end().len();
            let par = d.nodes[i].parent as usize;
            let after =
                d.children(par).find(|&x| x > i && d.nodes[x].tag != Tag::Text).map(|x| arg(d, x)).unwrap_or_default();
            let env = match (o[..end].chars().last(), after.as_str()) {
                (Some('('), ")") => "pmatrix",
                (Some('['), "]") => "bmatrix",
                (Some('|'), "|") => "vmatrix",
                (Some('{'), "") => "cases",
                _ if d.attr(i, Attr::Columnalign).is_some_and(|a| a.contains("right") && a.contains("left")) => {
                    "aligned"
                }
                _ => "matrix",
            };
            if !matches!(env, "matrix" | "aligned") {
                let k = if env == "cases" { 2 } else { 1 };
                let to = end - k.min(end);
                if o.is_char_boundary(to) {
                    o.truncate(to);
                }
            }
            o.push_str(&format!("\\begin{{{env}}} {} \\end{{{env}}}", r.join(" \\\\ ")));
            if matches!(env, "pmatrix" | "bmatrix" | "vmatrix") {
                o.push('\u{2}');
            }
        }
        "annotation-xml" => {}
        _ => {
            if d.nodes[i].tag != Tag::Annotation {
                kids(d, i, o)
            }
        }
    }
}
fn grp2(s: String) -> String {
    if s.chars().count() <= 1 || (s.starts_with('\\') && !s.contains([' ', '^', '_'])) {
        s
    } else {
        format!("{{{s}}}")
    }
}
fn sym(t: &str) -> Option<&'static str> {
    const T: &[(&str, &str)] = &[
        ("α", "\\alpha"),
        ("β", "\\beta"),
        ("γ", "\\gamma"),
        ("δ", "\\delta"),
        ("ε", "\\varepsilon"),
        ("ϵ", "\\epsilon"),
        ("ζ", "\\zeta"),
        ("η", "\\eta"),
        ("θ", "\\theta"),
        ("κ", "\\kappa"),
        ("λ", "\\lambda"),
        ("μ", "\\mu"),
        ("ν", "\\nu"),
        ("ξ", "\\xi"),
        ("π", "\\pi"),
        ("ρ", "\\rho"),
        ("σ", "\\sigma"),
        ("τ", "\\tau"),
        ("φ", "\\varphi"),
        ("ϕ", "\\phi"),
        ("χ", "\\chi"),
        ("ψ", "\\psi"),
        ("ω", "\\omega"),
        ("Γ", "\\Gamma"),
        ("Δ", "\\Delta"),
        ("Θ", "\\Theta"),
        ("Λ", "\\Lambda"),
        ("Π", "\\Pi"),
        ("Σ", "\\Sigma"),
        ("Φ", "\\Phi"),
        ("Ψ", "\\Psi"),
        ("Ω", "\\Omega"),
        ("∑", "\\sum"),
        ("∏", "\\prod"),
        ("∫", "\\int"),
        ("∮", "\\oint"),
        ("⋆", "\\star"),
        ("∧", "\\land"),
        ("∨", "\\lor"),
        ("¬", "\\neg"),
        ("⟨", "\\langle"),
        ("⟩", "\\rangle"),
        ("‖", "\\|"),
        ("∥", "\\parallel"),
        ("∣", "\\mid"),
        ("≪", "\\ll"),
        ("≫", "\\gg"),
        ("∼", "\\sim"),
        ("≃", "\\simeq"),
        ("≅", "\\cong"),
        ("∝", "\\propto"),
        ("∅", "\\emptyset"),
        ("∞", "\\infty"),
        ("≤", "\\leq"),
        ("≥", "\\geq"),
        ("≠", "\\neq"),
        ("≈", "\\approx"),
        ("≡", "\\equiv"),
        ("∈", "\\in"),
        ("∉", "\\notin"),
        ("⊂", "\\subset"),
        ("⊆", "\\subseteq"),
        ("∪", "\\cup"),
        ("∩", "\\cap"),
        ("→", "\\to"),
        ("⇒", "\\Rightarrow"),
        ("⇔", "\\Leftrightarrow"),
        ("↔", "\\leftrightarrow"),
        ("∀", "\\forall"),
        ("∃", "\\exists"),
        ("∂", "\\partial"),
        ("∇", "\\nabla"),
        ("×", "\\times"),
        ("·", "\\cdot"),
        ("⋅", "\\cdot"),
        ("±", "\\pm"),
        ("−", "-"),
        ("…", "\\dots"),
        ("⋯", "\\cdots"),
        ("∘", "\\circ"),
        ("⊗", "\\otimes"),
        ("⊕", "\\oplus"),
        ("ℝ", "\\mathbb{R}"),
        ("ℕ", "\\mathbb{N}"),
        ("ℤ", "\\mathbb{Z}"),
        ("ℂ", "\\mathbb{C}"),
        ("ℏ", "\\hbar"),
        ("ℓ", "\\ell"),
        ("{", "\\{"),
        ("}", "\\}"),
    ];
    T.iter().find(|x| x.0 == t).map(|x| x.1)
}
