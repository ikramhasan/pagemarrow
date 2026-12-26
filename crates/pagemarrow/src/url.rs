//! Small, allocation-light URL joining; good enough for href/src on real pages.
pub fn join(base: &str, h: &str) -> Option<String> {
    let h: String = h.trim().chars().filter(|c| !matches!(c, '\n' | '\r' | '\t')).collect();
    let h = h.as_str();
    if h.is_empty() {
        return None;
    }
    if let Some(k) = h.find(':') {
        let sch = &h[..k];
        if !sch.is_empty()
            && sch.as_bytes()[0].is_ascii_alphabetic()
            && sch.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
        {
            let l = sch.to_ascii_lowercase();
            return if matches!(l.as_str(), "http" | "https" | "mailto" | "tel" | "ftp") { Some(esc(h)) } else { None };
        }
    }
    let Some(se) = base.find("://") else { return Some(esc(h)) };
    if h.starts_with("//") {
        return Some(esc(&format!("{}:{}", &base[..se], h)));
    }
    let hs = se + 3;
    let he = base[hs..].find(['/', '?', '#']).map_or(base.len(), |k| hs + k);
    let origin = &base[..he];
    if h.starts_with('#') {
        return Some(esc(h));
    }
    let path_end = base[he..].find(['?', '#']).map_or(base.len(), |k| he + k);
    let path = &base[he..path_end];
    let joined = if h.starts_with('/') {
        h.to_string()
    } else if h.starts_with('?') {
        return Some(esc(&format!("{origin}{path}{h}")));
    } else {
        format!("{}{}", &path[..path.rfind('/').map_or(0, |k| k + 1)], h)
    };
    let cut = joined.find(['?', '#']).unwrap_or(joined.len());
    let (p, tail) = joined.split_at(cut);
    if !p.contains("./") && !p.ends_with("/.") && !p.ends_with("/..") {
        return Some(esc(&format!("{origin}{}{p}{tail}", if p.starts_with('/') { "" } else { "/" })));
    }
    let mut seg: Vec<&str> = Vec::new();
    let n = p.split('/').count();
    for (i, x) in p.split('/').enumerate() {
        match x {
            "." => {
                if i + 1 == n {
                    seg.push("")
                }
            }
            ".." => {
                if seg.len() > 1 {
                    seg.pop();
                }
                if i + 1 == n {
                    seg.push("")
                }
            }
            _ => seg.push(x),
        }
    }
    let q = seg.join("/");
    Some(esc(&format!("{origin}{}{q}{tail}", if q.starts_with('/') { "" } else { "/" })))
}
fn esc(s: &str) -> String {
    if !s.bytes().any(|c| matches!(c, b' ' | b'(' | b')' | b'<' | b'>' | b'"' | b'\\' | b'`')) {
        return s.to_string();
    }
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            ' ' => o.push_str("%20"),
            '(' => o.push_str("%28"),
            ')' => o.push_str("%29"),
            '<' => o.push_str("%3C"),
            '>' => o.push_str("%3E"),
            '"' => o.push_str("%22"),
            '\\' => o.push_str("%5C"),
            '`' => o.push_str("%60"),
            c => o.push(c),
        }
    }
    o
}
#[test]
fn joins() {
    let b = "https://a.com/x/y/z.html?q=1#f";
    for (h, w) in [
        ("k.png", "https://a.com/x/y/k.png"),
        ("../k", "https://a.com/x/k"),
        ("/k", "https://a.com/k"),
        ("//b.com/k", "https://b.com/k"),
        ("?p=2", "https://a.com/x/y/z.html?p=2"),
        ("#t", "#t"),
        ("http://c.d/ e", "http://c.d/%20e"),
        ("./", "https://a.com/x/y/"),
        ("../../../q", "https://a.com/q"),
    ] {
        assert_eq!(join(b, h).as_deref(), Some(w), "{h}");
    }
    assert_eq!(join(b, "javascript:alert(1)"), None);
    assert_eq!(join(b, " JaVa\nscript:x"), None);
    assert_eq!(join(b, "data:text/html,x"), None);
    assert_eq!(join("https://a.com", "k").as_deref(), Some("https://a.com/k"));
}
