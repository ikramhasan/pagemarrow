use napi::bindgen_prelude::*;
use napi_derive::napi;
use pagemarrow::{Extracted, Format, Options};

#[napi(object)]
#[derive(Default)]
pub struct ExtractOptions {
    pub url: Option<String>,
    pub format: Option<String>,
    pub links: Option<bool>,
    pub images: Option<bool>,
    pub title: Option<bool>,
    pub recall_bias: Option<f64>,
}
#[napi(object)]
pub struct ExtractResult {
    pub content: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub published: Option<String>,
    pub modified: Option<String>,
    pub description: Option<String>,
    pub site: Option<String>,
    pub image: Option<String>,
    pub url: Option<String>,
    pub language: Option<String>,
    pub r#type: Option<String>,
    pub confidence: f64,
    pub words: u32,
    pub warning: Option<String>,
}
impl From<Extracted> for ExtractResult {
    fn from(r: Extracted) -> Self {
        let m = r.meta;
        ExtractResult {
            content: r.content,
            title: m.title,
            author: m.author,
            published: m.published,
            modified: m.modified,
            description: m.description,
            site: m.site,
            image: m.image,
            url: m.url,
            language: m.language,
            r#type: m.ld_type,
            confidence: r.confidence as f64,
            words: r.words,
            warning: r.warning.map(Into::into),
        }
    }
}
fn opts(o: Option<ExtractOptions>) -> Result<Options> {
    let o = o.unwrap_or_default();
    let format = match o.format.as_deref() {
        None | Some("markdown" | "md") => Format::Markdown,
        Some("html") => Format::Html,
        Some("text") => Format::Text,
        Some(f) => {
            return Err(Error::new(
                Status::InvalidArg,
                format!("format must be 'markdown', 'html' or 'text', got '{f}'"),
            ))
        }
    };
    Ok(Options {
        url: o.url,
        format,
        links: o.links.unwrap_or(true),
        images: o.images.unwrap_or(true),
        title: o.title.unwrap_or(true),
        recall_bias: o.recall_bias.unwrap_or(0.0) as f32,
    })
}
fn run(h: &Either<String, Buffer>, o: &Options) -> Extracted {
    match h {
        Either::A(s) => pagemarrow::extract(s, o),
        Either::B(b) => pagemarrow::extract_bytes(b, o),
    }
}
/// Extract on the calling thread. Typically about a millisecond.
#[napi]
pub fn extract(html: Either<String, Buffer>, options: Option<ExtractOptions>) -> Result<ExtractResult> {
    let o = opts(options)?;
    Ok(run(&html, &o).into())
}
pub struct Job {
    h: Either<String, Buffer>,
    o: Options,
}
impl Task for Job {
    type Output = Extracted;
    type JsValue = ExtractResult;
    fn compute(&mut self) -> Result<Extracted> {
        Ok(run(&self.h, &self.o))
    }
    fn resolve(&mut self, _: Env, r: Extracted) -> Result<ExtractResult> {
        Ok(r.into())
    }
}
/// Extract on the libuv thread pool.
#[napi(ts_return_type = "Promise<ExtractResult>")]
pub fn extract_async(html: Either<String, Buffer>, options: Option<ExtractOptions>) -> Result<AsyncTask<Job>> {
    Ok(AsyncTask::new(Job { h: html, o: opts(options)? }))
}
