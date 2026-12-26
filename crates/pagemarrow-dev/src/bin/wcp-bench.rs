//! Harness adapter: JSON requests on stdin, JSON lines on stdout. "ours" = text, "ours-md" = markdown.
use pagemarrow::*;
use serde_json::{json, Value};
use std::io::*;
use std::time::Instant;
fn main() {
    let e = std::env::args().nth(1).unwrap_or_default();
    let out = stdout();
    let rep: usize = std::env::var("REP").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    extract::model();
    for l in stdin().lock().lines() {
        let q: Value = serde_json::from_str(&l.unwrap()).unwrap();
        let b = std::fs::read(q["path"].as_str().unwrap()).unwrap();
        let h = String::from_utf8_lossy(&b).into_owned();
        let u = q["url"].as_str().filter(|u| !u.is_empty()).map(str::to_owned);
        let (f, k) = if e.ends_with("-md") {
            (Format::Markdown, "md")
        } else if e.ends_with("-html") {
            (Format::Html, "html")
        } else {
            (Format::Text, "text")
        };
        let o = Options { url: u, format: f, title: !e.contains("notitle"), ..Default::default() };
        let mut ms = f64::MAX;
        let mut r = Extracted::default();
        for _ in 0..rep {
            let t = Instant::now();
            r = pagemarrow::extract(&h, &o);
            ms = ms.min(t.elapsed().as_secs_f64() * 1e3);
        }
        let mut w = out.lock();
        writeln!(w, "{}", json!({"id": q["id"], "ms": ms, k: r.content, "conf": r.confidence})).unwrap();
        w.flush().unwrap();
    }
}
