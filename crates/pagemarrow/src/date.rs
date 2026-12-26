//! Finds a calendar date in short text and returns it as ISO 8601 (YYYY-MM-DD, keeping a trailing time if it was ISO already).
const M: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
fn month(w: &str) -> Option<u32> {
    let l = w.to_ascii_lowercase();
    if l.len() < 3 || !l.is_ascii() {
        return None;
    }
    let i = M.iter().position(|m| l.starts_with(m))?;
    const F: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    if F[i].starts_with(l.as_str()) || l == "sept" {
        Some(i as u32 + 1)
    } else {
        None
    }
}
fn iso(y: u32, m: u32, d: u32) -> Option<String> {
    if (1990..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
        Some(format!("{y:04}-{m:02}-{d:02}"))
    } else {
        None
    }
}
pub fn parse(s: &str) -> Option<String> {
    let t = s.trim();
    let b = t.as_bytes();
    // already ISO: keep the time part
    if b.len() >= 10 && b[..4].iter().all(u8::is_ascii_digit) && b[4] == b'-' && b[7] == b'-' {
        if let (Ok(y), Ok(m), Ok(d)) = (t[..4].parse(), t.get(5..7)?.parse(), t.get(8..10)?.parse()) {
            let i = iso(y, m, d)?;
            return Some(if b.len() > 10 && matches!(b[10], b'T' | b' ') && t.len() <= 35 && t.is_ascii() {
                format!("{i}T{}", t[11..].trim())
            } else {
                i
            });
        }
    }
    if b.len() == 8 && b.iter().all(u8::is_ascii_digit) {
        return iso(t[..4].parse().ok()?, t[4..6].parse().ok()?, t[6..].parse().ok()?);
    }
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).take(40).collect();
    let num = |x: &str| -> Option<u32> {
        let k = x.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let suf = &x[k.len()..];
        if k.is_empty() || k.len() > 4 || !(suf.is_empty() || matches!(suf, "st" | "nd" | "rd" | "th")) {
            None
        } else {
            k.parse().ok()
        }
    };
    for i in 0..w.len() {
        if let Some(m) = month(w[i]) {
            let n = |k: isize| {
                let j = i as isize + k;
                if j >= 0 {
                    w.get(j as usize).and_then(|x| num(x))
                } else {
                    None
                }
            };
            // Month D YYYY | D Month YYYY | YYYY Month D
            if let (Some(d), Some(y)) = (n(1), n(2)) {
                if let Some(r) = iso(y, m, d) {
                    return Some(r);
                }
            }
            if let (Some(d), Some(y)) = (n(-1), n(1)) {
                if let Some(r) = iso(y, m, d).or_else(|| if d < 1990 { None } else { iso(d, m, y) }) {
                    return Some(r);
                }
            }
        }
        if i + 2 < w.len() {
            if let (Some(a), Some(b), Some(c)) = (num(w[i]), num(w[i + 1]), num(w[i + 2])) {
                if w[i].len() == 4 {
                    if let Some(r) = iso(a, b, c) {
                        return Some(r);
                    }
                }
                if w[i + 2].len() == 4 && w[i].len() <= 2 && w[i + 1].len() <= 2 {
                    let (d, m) = if a > 12 || t.contains('.') { (a, b) } else { (b, a) };
                    if let Some(r) = iso(c, m, d) {
                        return Some(r);
                    }
                }
            }
        }
    }
    None
}
#[test]
fn dates() {
    for (a, b) in [
        ("Dec 17th 2025", "2025-12-17"),
        ("2023 Jan 7", "2023-01-07"),
        ("Thu, 09/25/2025 - 11:38", "2025-09-25"),
        ("17 March 2024", "2024-03-17"),
        ("Published on September 4, 2025 by X", "2025-09-04"),
        ("04.09.2025", "2025-09-04"),
        ("2025-12-19", "2025-12-19"),
        ("2025-06-23T18:44:33+00:00", "2025-06-23T18:44:33+00:00"),
        ("2025/06/23", "2025-06-23"),
    ] {
        assert_eq!(parse(a).as_deref(), Some(b));
    }
    for a in ["", "hello may 5", "version 1.2.3", "marketing 5, 2020", "é2025-1", "日本語テキスト"] {
        assert_eq!(parse(a), None, "{a}");
    }
}
