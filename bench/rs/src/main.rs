use std::io::*; use std::time::Instant; use serde_json::{json,Value};
fn main(){
 let e=std::env::args().nth(1).unwrap(); std::panic::set_hook(Box::new(|_|{}));
 let w=websift_core::WeightsBundle::parse(include_bytes!("../../../vendor/light-merlin-dark_websift/crates/websift-core/weights/tiny-v10c-mc.bin")).unwrap();
 let out=stdout();
 for l in stdin().lock().lines(){let q:Value=serde_json::from_str(&l.unwrap()).unwrap();
  let b=std::fs::read(q["path"].as_str().unwrap()).unwrap(); let h=String::from_utf8_lossy(&b).into_owned(); let u=q["url"].as_str().unwrap_or("").to_string();
  let rep:usize=std::env::var("REP").ok().and_then(|x|x.parse().ok()).unwrap_or(1); let mut ms=f64::MAX; let mut r=Ok(Err(String::new()));
  for _ in 0..rep{ let t=Instant::now();
  r=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||->std::result::Result<(&str,String),String>{Ok(match e.as_str(){
   "rs-trafilatura"=>("text",{let r=rs_trafilatura::extract_with_options(&h,&rs_trafilatura::Options{url:(!u.is_empty()).then(||u.clone()),..Default::default()}).map_err(|e|e.to_string())?;r.content_text}),
   "dom_smoothie"=>("text",dom_smoothie::Readability::new(h.as_str(),None,Some(dom_smoothie::Config{text_mode:dom_smoothie::TextMode::Formatted,..Default::default()})).map_err(|e|e.to_string())?.parse().map_err(|e|e.to_string())?.text_content.to_string()),
   "websift"=>("md",websift_core::extract_with_weights(&h,&w,websift_core::ExtractOptions{mode:websift_core::ExtractMode::MainContent,format:websift_core::OutputFormat::Markdown,frontmatter:false}).map_err(|e|e.to_string())?.body.unwrap_or_default()),
   "fast_html2md"=>("md",html2md::rewrite_html(&h,false)),
   "html-to-markdown"=>("md",html_to_markdown_rs::convert(&h,None).map_err(|e|e.to_string())?.content.unwrap_or_default()),
   _=>panic!()})}));
  ms=ms.min(t.elapsed().as_secs_f64()*1e3);}
  let v=match r{Ok(Ok((k,s)))=>json!({"id":q["id"],"ms":ms,k:s}),Ok(Err(x))=>json!({"id":q["id"],"ms":ms,"text":"","error":x}),Err(_)=>json!({"id":q["id"],"ms":ms,"text":"","error":"panic"})};
  let mut o=out.lock(); writeln!(o,"{v}").unwrap(); o.flush().unwrap();
 }}
