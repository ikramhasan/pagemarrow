//! Whole-page snapshots. They also show that every platform makes the same decisions, with or without AVX2.
//! After an intended change: `UPDATE_SNAPSHOTS=1 cargo test --test pages`, then review the diff.
use pagemarrow::{extract, extract_bytes, Format, Options};
use std::{fs, path::PathBuf};

fn pages() -> Vec<(PathBuf, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pages");
    let mut v: Vec<PathBuf> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    v.retain(|p| p.extension().is_some_and(|e| e == "html"));
    v.sort();
    assert!(!v.is_empty());
    v.into_iter().map(|p| (p.clone(), fs::read_to_string(p).unwrap())).collect()
}

#[test]
fn snapshots() {
    let o = Options { url: Some("https://example.com/a/b".into()), ..Default::default() };
    for (path, html) in pages() {
        let got = extract(&html, &o).content;
        let snap = path.with_extension("md");
        if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
            fs::write(&snap, &got).unwrap();
        }
        let want = fs::read_to_string(&snap).unwrap_or_default();
        assert_eq!(got, want, "{} changed", path.display());
    }
}

/// Truncated, spliced and corrupted input must never panic, in any format.
#[test]
fn survives_broken_input() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    const JUNK: &[&[u8]] = &[
        b"<",
        b">",
        b"</div>",
        b"<table><tr>",
        b"<!--",
        b"<svg>",
        b"<pre>",
        b"&#x",
        b"\xff\xfe",
        b"\0",
        b"<a href='",
        b"\xe2\x80",
        b"<li>",
        b"<script>",
    ];
    for (_, html) in pages() {
        for k in 0..150 {
            let mut b = html.clone().into_bytes();
            match k % 3 {
                0 => b.truncate(rnd(b.len())),
                1 => {
                    for _ in 0..1 + rnd(20) {
                        let at = rnd(b.len());
                        let j = JUNK[rnd(JUNK.len())];
                        b.splice(at..at, j.iter().copied());
                    }
                }
                _ => {
                    let (x, y) = (rnd(b.len()), rnd(b.len()));
                    b.drain(x.min(y)..x.max(y));
                }
            }
            let format = [Format::Markdown, Format::Html, Format::Text][k / 3 % 3];
            extract_bytes(&b, &Options { format, ..Default::default() });
        }
    }
}

/// Deep nesting and unclosed elements once took quadratic time.
#[test]
fn pathological_input_is_fast() {
    let cases = [
        "<div>".repeat(20_000),
        "<svg>".repeat(20_000),
        "<b><i>".repeat(10_000),
        "<ul><li>".repeat(5_000),
        "<!--".repeat(50_000),
    ];
    for c in cases {
        let t = std::time::Instant::now();
        extract(&format!("{c}some words at the very end of it all"), &Options::default());
        assert!(t.elapsed().as_secs() < 10, "{}… took {:?}", &c[..12], t.elapsed());
    }
}
