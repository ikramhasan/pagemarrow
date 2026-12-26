use ::pagemarrow as core;
use core::{Extracted, Format, Options};
use pyo3::{exceptions::PyValueError, prelude::*};
use rayon::prelude::*;

#[pyclass(get_all, frozen)]
struct Result {
    content: String,
    title: Option<String>,
    author: Option<String>,
    published: Option<String>,
    modified: Option<String>,
    description: Option<String>,
    site: Option<String>,
    image: Option<String>,
    url: Option<String>,
    language: Option<String>,
    r#type: Option<String>,
    confidence: f32,
    words: u32,
    warning: Option<&'static str>,
}
#[pymethods]
impl Result {
    fn __repr__(&self) -> String {
        format!(
            "Result(title={:?}, words={}, confidence={:.2})",
            self.title.as_deref().unwrap_or(""),
            self.words,
            self.confidence
        )
    }
    fn __str__(&self) -> String {
        self.content.clone()
    }
}
impl From<Extracted> for Result {
    fn from(r: Extracted) -> Self {
        let m = r.meta;
        Result {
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
            confidence: r.confidence,
            words: r.words,
            warning: r.warning,
        }
    }
}
#[derive(FromPyObject)]
enum Input {
    Str(String),
    Bytes(Vec<u8>),
}
impl Input {
    fn run(&self, o: &Options) -> Extracted {
        match self {
            Input::Str(s) => core::extract(s, o),
            Input::Bytes(b) => core::extract_bytes(b, o),
        }
    }
}
fn opts(
    url: Option<String>,
    format: &str,
    links: bool,
    images: bool,
    title: bool,
    recall_bias: f32,
) -> PyResult<Options> {
    let format = match format {
        "markdown" | "md" => Format::Markdown,
        "html" => Format::Html,
        "text" => Format::Text,
        f => return Err(PyValueError::new_err(format!("format must be 'markdown', 'html' or 'text', got {f:?}"))),
    };
    Ok(Options { url, format, links, images, title, recall_bias })
}
#[pyfunction]
#[allow(clippy::too_many_arguments)] // keyword arguments in Python
#[pyo3(signature = (html, url=None, *, format="markdown", links=true, images=true, title=true, recall_bias=0.0))]
fn extract(
    py: Python<'_>,
    html: Input,
    url: Option<String>,
    format: &str,
    links: bool,
    images: bool,
    title: bool,
    recall_bias: f32,
) -> PyResult<Result> {
    let o = opts(url, format, links, images, title, recall_bias)?;
    Ok(py.detach(|| html.run(&o)).into())
}
#[pyfunction]
#[allow(clippy::too_many_arguments)] // keyword arguments in Python
#[pyo3(signature = (pages, urls=None, *, format="markdown", links=true, images=true, title=true, recall_bias=0.0))]
fn extract_many(
    py: Python<'_>,
    pages: Vec<Input>,
    urls: Option<Vec<Option<String>>>,
    format: &str,
    links: bool,
    images: bool,
    title: bool,
    recall_bias: f32,
) -> PyResult<Vec<Result>> {
    let base = opts(None, format, links, images, title, recall_bias)?;
    if urls.as_ref().is_some_and(|u| u.len() != pages.len()) {
        return Err(PyValueError::new_err("urls and pages must have the same length"));
    }
    Ok(py
        .detach(|| {
            pages
                .par_iter()
                .enumerate()
                .map(|(i, p)| p.run(&Options { url: urls.as_ref().and_then(|u| u[i].clone()), ..base.clone() }))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .map(Into::into)
        .collect())
}
#[pymodule]
fn pagemarrow(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Result>()?;
    m.add_function(wrap_pyfunction!(extract, m)?)?;
    m.add_function(wrap_pyfunction!(extract_many, m)?)?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))
}
