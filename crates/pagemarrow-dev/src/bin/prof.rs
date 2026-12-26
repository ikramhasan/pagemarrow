//! Phase timings: prof <list> ; min over 7 repeats per page, so background load is filtered out.
use pagemarrow::*;
use std::time::Instant;
fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let step: usize = std::env::args().nth(2).and_then(|x| x.parse().ok()).unwrap_or(5);
    let m = extract::model();
    let mut tot = [0f64; 8];
    let (mut n, mut bytes, mut nb) = (0, 0usize, 0usize);
    let mut all = Vec::new();
    for l in list.lines().step_by(step) {
        let (p, u) = l.split_once('\t').unwrap_or((l, ""));
        let b = std::fs::read(p).unwrap();
        let h = String::from_utf8_lossy(&b).into_owned();
        let mut best = [f64::MAX; 8];
        for _ in 0..7 {
            let mut k = 0;
            let mut t = Instant::now();
            macro_rules! lap {
                () => {
                    #[allow(unused_assignments)]
                    {
                        let e = t.elapsed().as_secs_f64() * 1e3;
                        if e < best[k] {
                            best[k] = e;
                        }
                        k += 1;
                        t = Instant::now();
                    }
                };
            }
            let d = dom::Dom::parse(&h);
            lap!();
            let mt = meta::extract(&d, Some(u));
            lap!();
            let pg = blocks::segment(&d, &m.lex);
            lap!();
            if pg.blocks.is_empty() {
                break;
            }
            let (mx, _cx) = features::build(&d, &pg, &mt, &m.need);
            lap!();
            let q = m.stage1.as_ref().unwrap().predict(&mx.cols, mx.n);
            std::hint::black_box(&q);
            lap!();
            drop((mx, _cx, pg, mt, d));
            lap!();
            let r = extract::extract(&h, &Options { url: Some(u.into()), ..Default::default() });
            std::hint::black_box(&r);
            lap!();
            if k > 7 {
                break;
            }
        }
        if best[6] < f64::MAX {
            for i in 0..8 {
                if best[i] < f64::MAX {
                    tot[i] += best[i];
                }
            }
            n += 1;
            bytes += h.len();
            all.push(best[6]);
            let d = dom::Dom::parse(&h);
            nb += blocks::segment(&d, &m.lex).blocks.len();
        }
    }
    all.sort_by(f64::total_cmp);
    println!("pages {n}  mean KB {:.0}  mean blocks {}", bytes as f64 / n as f64 / 1024.0, nb / n);
    for (i, x) in ["parse", "meta", "segment", "features", "forest", "drop", "TOTAL extract->md"].iter().enumerate() {
        println!("{x:20} {:.3} ms", tot[i] / n as f64);
    }
    println!(
        "p50 {:.3}  p95 {:.3}  throughput {:.0} MB/s",
        all[n / 2],
        all[n * 95 / 100],
        bytes as f64 / 1e6 / (all.iter().sum::<f64>() / 1e3)
    );
}
