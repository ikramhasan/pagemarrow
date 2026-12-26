//! Training dump. dump tokens <list> <out>       : per page JSON lines with block text + token hashes
//!                dump feats <list> <out> [model] : lexicon (+ stage1) from model; writes f32 matrix
use pagemarrow::*;
use std::io::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let list = std::fs::read_to_string(&a[2]).unwrap();
    let mut out = BufWriter::new(std::fs::File::create(&a[3]).unwrap());
    let model = a.get(4).map(|p| pagemarrow::model::Model::parse(&std::fs::read(p).unwrap()).expect("model"));
    let empty = lex::Lexicon::default();
    for l in list.lines() {
        let (path, url) = l.split_once('\t').unwrap_or((l, ""));
        let bytes = std::fs::read(path).unwrap();
        let h = String::from_utf8_lossy(&bytes);
        let d = dom::Dom::parse(&h);
        let url = if url.is_empty() { None } else { Some(url) };
        if a[1] == "tokens" {
            blocks::DUMP.with(|x| x.set(true));
            blocks::TOKS.with(|x| x.borrow_mut().clear());
            let pg = blocks::segment(&d, &empty);
            let toks = blocks::TOKS.with(|x| std::mem::take(&mut *x.borrow_mut()));
            assert_eq!(toks.len(), pg.blocks.len());
            let mut arr = Vec::new();
            for (b, t) in pg.blocks.iter().zip(toks) {
                let mut cls = Vec::new();
                let mut e = b.bel;
                let mut k = 0;
                while e != 0 && k < 6 {
                    let nd = pg.bels[e as usize].node as usize;
                    if !matches!(d.nodes[nd].tag, dom::Tag::Body | dom::Tag::Html) {
                        for at in [dom::Attr::Class, dom::Attr::Id, dom::Attr::DataTestid, dom::Attr::Itemprop] {
                            if let Some(c) = d.attr(nd, at) {
                                lex::class_tokens(c, |h| cls.push(h));
                            }
                        }
                    }
                    e = pg.bels[e as usize].parent;
                    k += 1;
                }
                cls.sort_unstable();
                cls.dedup();
                arr.push(serde_json::json!({"t": blocks::block_text(&d, &pg, b), "w": t, "c": cls, "n": b.s.runs}));
            }
            writeln!(out, "{}", serde_json::Value::Array(arr)).unwrap();
        } else if a[1] == "struct" {
            // per block: element, tag, path, sig, pre flag, then b0/b1 of six enclosing elements
            let pg = blocks::segment(&d, &empty);
            let mt = meta::extract(&d, url);
            let (_, cx) = features::build(&d, &pg, &mt, &[]);
            out.write_all(&(pg.blocks.len() as u32).to_le_bytes()).unwrap();
            for (i, b) in pg.blocks.iter().enumerate() {
                let e = &pg.bels[b.bel as usize];
                let mut r = vec![
                    b.bel,
                    e.tag as u32,
                    e.path,
                    e.sig,
                    (b.flags & (blocks::F_PRE | blocks::F_CODE) != 0) as u32,
                    b.level as u32,
                ];
                for k in 1..7 {
                    let x = &pg.bels[cx.anc[i][k] as usize];
                    r.push(x.b0);
                    r.push(x.b1);
                }
                for v in r {
                    out.write_all(&v.to_le_bytes()).unwrap();
                }
            }
        } else {
            let m = model.as_ref().unwrap();
            let pg = blocks::segment(&d, &m.lex);
            let mt = meta::extract(&d, url);
            let (mut mx, cx) = features::build(&d, &pg, &mt, &[]);
            if let Some(f) = &m.stage1 {
                let p = f.predict(&mx.cols, mx.n);
                features::stack(&mut mx, &pg, &cx, &p);
            }
            if a.get(5).is_some() {
                println!("{}", mx.names.join(" "));
                return;
            }
            out.write_all(&(mx.n as u32).to_le_bytes()).unwrap();
            out.write_all(&(mx.cols.len() as u32).to_le_bytes()).unwrap();
            let mut row = Vec::with_capacity(mx.n * mx.cols.len() * 4);
            for i in 0..mx.n {
                for c in &mx.cols {
                    row.extend_from_slice(&c[i].to_le_bytes());
                }
            }
            out.write_all(&row).unwrap();
        }
    }
}
