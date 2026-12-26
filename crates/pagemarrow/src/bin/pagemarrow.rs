//! pagemarrow [--html|--text|--json] [--url U] [--no-links] [--no-images] [FILE|-]
use pagemarrow::*;
use std::io::Read;
fn main() {
    let mut o = Options::default();
    let mut file = None;
    let mut json = false;
    let mut probs = false;
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        match x.as_str() {
            "--html" => o.format = Format::Html,
            "--text" => o.format = Format::Text,
            "--markdown" | "--md" => o.format = Format::Markdown,
            "--json" => json = true,
            "--url" => o.url = a.next(),
            "--no-links" => o.links = false,
            "--no-images" => o.images = false,
            "--no-title" => o.title = false,
            "--blocks" => probs = true,
            "-h" | "--help" => {
                println!("pagemarrow: extract the main content of an HTML page\n\nusage: pagemarrow [--markdown|--html|--text] [--json] [--url URL] [--no-links] [--no-images] [--no-title] [--blocks] [FILE|-]");
                return;
            }
            f => file = Some(f.to_string()),
        }
    }
    let mut b = Vec::new();
    let r = match file.as_deref() {
        None | Some("-") => std::io::stdin().read_to_end(&mut b).map(|_| ()),
        Some(f) => std::fs::read(f).map(|x| b = x),
    };
    if let Err(e) = r {
        eprintln!("pagemarrow: {}: {e}", file.unwrap_or("stdin".into()));
        std::process::exit(1);
    }
    if probs {
        let h = extract::decode(&b);
        let x = extract::analyse(&h, o.url.as_deref(), 0.0, extract::model());
        for (i, bl) in x.page.blocks.iter().enumerate() {
            let t = blocks::block_text(&x.dom, &x.page, bl);
            println!(
                "{} {:.2} {:?} {}",
                if x.keep[i] { "+" } else { " " },
                x.prob[i],
                x.page.bels[bl.bel as usize].tag,
                t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(100).collect::<String>()
            );
        }
        return;
    }
    let r = extract_bytes(&b, &o);
    if json {
        println!("{}", r.to_json());
    } else {
        print!("{}", r.content);
    }
}
