//! Page metadata from <head>, JSON-LD and a few body hints.
use crate::dom::{decoded, Attr, Dom, Tag};
#[derive(Default, Debug, Clone)]
pub struct Meta {
    pub title_raw: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub published: Option<String>,
    pub modified: Option<String>,
    pub description: Option<String>,
    pub site: Option<String>,
    pub image: Option<String>,
    pub url: Option<String>,
    pub language: Option<String>,
    pub base: Option<String>,
    pub ld_type: Option<String>,
    pub og_article: bool,
    pub kind: u8,
    pub path_depth: u8,
    pub slug_words: u8,
    /// articleBody / description carried only in structured data
    pub ld_body: Option<String>,
}
fn clean(s: &str) -> Option<String> {
    let t = decoded(s).split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}
fn set(o: &mut Option<String>, s: &str) {
    if o.is_none() {
        *o = clean(s);
    }
}
pub fn extract(d: &Dom, url: Option<&str>) -> Meta {
    let mut m = Meta::default();
    let (mut og, mut tt, mut tw) = (None, None, None);
    let mut time = None;
    let mut byline: Option<String> = None;
    let mut h1: Vec<String> = Vec::new();
    let mut i = 1;
    while i < d.nodes.len() {
        let n = d.nodes[i];
        match n.tag {
            Tag::Html => {
                if let Some(l) = d.attr(i, Attr::Lang) {
                    set(&mut m.language, l)
                }
            }
            Tag::Title => {
                if tt.is_none() && n.end as usize > i + 1 {
                    tt = clean(d.text(i + 1))
                }
            }
            Tag::Base => {
                if let Some(h) = d.attr(i, Attr::Href) {
                    set(&mut m.base, h)
                }
            }
            Tag::Link => {
                if d.attr(i, Attr::Rel).is_some_and(|r| r.eq_ignore_ascii_case("canonical")) {
                    if let Some(h) = d.attr(i, Attr::Href) {
                        set(&mut m.url, h)
                    }
                }
            }
            Tag::Meta => {
                let k = d.attr(i, Attr::Property).or(d.attr(i, Attr::Name)).or(d.attr(i, Attr::Itemprop)).unwrap_or("");
                if let (false, Some(c)) = (k.is_empty(), d.attr(i, Attr::Content)) {
                    match k.to_ascii_lowercase().as_str() {
                        "og:title" => set(&mut og, c),
                        "twitter:title" => set(&mut tw, c),
                        "author" | "article:author" | "og:article:author" | "parsely-author" | "dc.creator"
                        | "sailthru.author" | "citation_author" => {
                            if !c.starts_with("http") {
                                set(&mut m.author, c)
                            }
                        }
                        "article:published_time"
                        | "og:published_time"
                        | "datepublished"
                        | "date"
                        | "dc.date"
                        | "dc.date.issued"
                        | "pubdate"
                        | "parsely-pub-date"
                        | "sailthru.date"
                        | "citation_publication_date"
                        | "publish-date"
                        | "publishdate" => set(&mut m.published, c),
                        "article:modified_time" | "og:updated_time" | "datemodified" => set(&mut m.modified, c),
                        "og:description" => {
                            m.description = clean(c).or(m.description.take());
                        }
                        "description" | "twitter:description" => set(&mut m.description, c),
                        "og:site_name" | "application-name" => set(&mut m.site, c),
                        "og:image" | "og:image:url" | "twitter:image" => set(&mut m.image, c),
                        "og:url" => {
                            if m.url.is_none() {
                                set(&mut m.url, c)
                            }
                        }
                        "og:type" => m.og_article = c.contains("article"),
                        "og:locale" if m.language.is_none() => m.language = clean(&c.replace('_', "-")),
                        _ => {}
                    }
                }
            }
            Tag::Time => {
                if time.is_none() {
                    time = d.attr(i, Attr::Datetime).and_then(clean)
                }
            }
            Tag::H1 if h1.len() < 5 => {
                if let Some(t) = clean(&text(d, i, 300)) {
                    h1.push(t);
                }
            }
            _ => {}
        }
        if byline.is_none()
            && !matches!(n.tag, Tag::Text | Tag::Meta | Tag::Link)
            && n.b > n.a
            && n.end - (i as u32) < 14
        {
            let rel = d.attr(i, Attr::Rel).is_some_and(|r| r.contains("author"))
                || d.attr(i, Attr::Itemprop) == Some("author");
            let c = d.attr(i, Attr::Class).unwrap_or("");
            if rel
                || c.contains("byline")
                || c.contains("author-name")
                || c.contains("author__name")
                || c.contains("post-author")
                || c.contains("entry-author")
            {
                let t = text(d, i, 100);
                let t = t.trim();
                let t = t.strip_prefix("By ").or(t.strip_prefix("by ")).or(t.strip_prefix("BY ")).unwrap_or(t);
                if (2..=60).contains(&t.len()) && t.split_whitespace().count() <= 6 && !t.contains("http") {
                    byline = clean(t);
                }
            }
        }
        i += 1;
    }
    for (k, s) in &d.scripts {
        if *k == "ld" {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(s.trim()) {
                ld(&v, &mut m, 0);
            }
        }
    }
    if m.author.is_none() {
        m.author = byline;
    }
    if m.author.is_none() || (m.published.is_none() && time.is_none()) {
        fallback(d, &mut m);
    }
    m.author = m
        .author
        .take()
        .map(|a| {
            let a = a.trim_start_matches(['@']);
            let a = a.strip_prefix("By ").or(a.strip_prefix("by ")).unwrap_or(a);
            a.trim().to_string()
        })
        .filter(|a| !a.is_empty() && a.len() < 200);
    if m.published.is_none() {
        m.published = time;
    }
    m.published = m.published.take().and_then(|x| crate::date::parse(&x).or(Some(x)));
    m.modified = m.modified.take().and_then(|x| crate::date::parse(&x).or(Some(x)));
    m.title_raw = og.clone().or(tt.clone()).or(tw.clone()).unwrap_or_default();
    m.title = title(og, tw, tt, h1, m.site.as_deref());
    let u = url.map(str::to_owned).or(m.url.clone()).unwrap_or_default();
    if let Some(p) = u.split_once("://").map(|x| x.1).and_then(|x| x.split_once('/')) {
        let p = p.1.split(['?', '#']).next().unwrap_or("").trim_matches('/');
        if !p.is_empty() {
            m.path_depth = p.split('/').count().min(9) as u8;
            m.slug_words = p.rsplit('/').next().unwrap_or("").split(['-', '_']).count().min(20) as u8;
        }
    } else if u.is_empty() {
        m.path_depth = 10;
    }
    m.kind = match m.ld_type.as_deref().unwrap_or("") {
        "" => 0,
        t if t.contains("Article") || t.contains("Posting") && !t.contains("Discussion") && !t.contains("Job") => 1,
        "Product" | "ProductGroup" => 2,
        "DiscussionForumPosting" | "QAPage" | "Question" => 3,
        "CollectionPage" | "ItemList" => 4,
        "Recipe" | "HowTo" => 5,
        _ => 6,
    };
    m
}
fn rank(t: &str) -> u8 {
    match t {
        "NewsArticle"
        | "Article"
        | "BlogPosting"
        | "TechArticle"
        | "Product"
        | "ProductGroup"
        | "Recipe"
        | "HowTo"
        | "DiscussionForumPosting"
        | "QAPage"
        | "Report"
        | "ScholarlyArticle" => 3,
        "ItemList" | "CollectionPage" | "Question" | "FAQPage" | "Event" | "JobPosting" | "Course" => 2,
        _ => 1,
    }
}
fn ld(v: &serde_json::Value, m: &mut Meta, depth: u8) {
    use serde_json::Value::*;
    if depth > 4 {
        return;
    }
    match v {
        Array(a) => {
            for x in a.iter().take(30) {
                ld(x, m, depth + 1)
            }
        }
        Object(o) => {
            let t = match o.get("@type") {
                Some(String(s)) => s.as_str(),
                Some(Array(a)) => a.first().and_then(|x| x.as_str()).unwrap_or(""),
                _ => "",
            };
            let t = t.rsplit('/').next().unwrap_or(t);
            if !t.is_empty() && m.ld_type.as_deref().map_or(0, rank) < rank(t) {
                m.ld_type = Some(t.to_string());
            }
            if rank(t) == 3 {
                if let Some(String(s)) = o.get("datePublished") {
                    set(&mut m.published, s);
                }
                if let Some(String(s)) = o.get("dateModified") {
                    set(&mut m.modified, s);
                }
                if let Some(a) = o.get("author") {
                    if m.author.is_none() {
                        m.author = names(a).and_then(|s| clean(&s));
                    }
                }
                let b = o.get("articleBody").or(o.get("text")).or(if t.starts_with("Product") {
                    o.get("description")
                } else {
                    None
                });
                if let Some(String(s)) = b {
                    if m.ld_body.as_ref().map_or(0, |x| x.len()) < s.len() {
                        m.ld_body = Some(s.clone());
                    }
                }
            }
            for k in ["@graph", "mainEntity", "mainEntityOfPage"] {
                if let Some(x) = o.get(k) {
                    ld(x, m, depth + 1);
                }
            }
        }
        _ => {}
    }
}
fn names(v: &serde_json::Value) -> Option<String> {
    use serde_json::Value as V;
    match v {
        V::String(s) if !s.starts_with("http") => Some(s.clone()),
        V::Object(o) => o.get("name").and_then(names),
        V::Array(a) => {
            let x: Vec<_> = a.iter().filter_map(names).collect();
            if x.is_empty() {
                None
            } else {
                Some(x.join(", "))
            }
        }
        _ => None,
    }
}
pub fn text(d: &Dom, i: usize, max: usize) -> String {
    let mut o = String::new();
    for j in i + 1..d.nodes[i].end as usize {
        if d.nodes[j].tag == Tag::Text {
            crate::dom::decode(d.text(j), &mut o);
            if o.len() > max {
                break;
            }
        } else if d.nodes[j].tag.is_block() {
            o.push(' ');
        }
    }
    o
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).map(|x| x.to_lowercase()).collect()
}
/// The visible headline wins when it agrees with the declared title; otherwise the declared one, minus site decoration.
fn title(
    og: Option<String>,
    tw: Option<String>,
    tt: Option<String>,
    h1: Vec<String>,
    site: Option<&str>,
) -> Option<String> {
    let decl: Vec<&String> = [&og, &tt, &tw].into_iter().flatten().collect();
    let mut best: Option<(f32, &String)> = None;
    for h in &h1 {
        let hw = words(h);
        if hw.is_empty() || site.is_some_and(|s| words(s) == hw && h1.len() > 1) {
            continue;
        }
        for t in &decl {
            let tw = words(t);
            let c = hw.iter().filter(|x| tw.contains(x)).count() as f32;
            let v = c / hw.len() as f32;
            if v >= 0.5 && best.is_none_or(|b| v > b.0) {
                best = Some((v, h));
            }
        }
    }
    if let Some((_, h)) = best {
        if site.is_none_or(|s| words(s) != words(h)) {
            return Some(h.clone());
        }
    }
    if h1.len() == 1 && words(&h1[0]).len() >= 3 && h1[0].len() < 160 {
        return Some(h1[0].clone());
    }
    let t = decl.first()?.as_str();
    for sep in [" | ", " – ", " — ", " · ", " :: ", " - ", " « ", " » "] {
        if let Some(k) = t.rfind(sep) {
            let (a, b) = (&t[..k], &t[k + sep.len()..]);
            if words(a).len() >= words(b).len() || site.is_some_and(|s| words(s) == words(b)) {
                return Some(a.trim().to_string());
            }
        }
    }
    Some(t.to_string())
}
/// Visible byline and date, for pages without usable metadata.
fn fallback(d: &Dom, m: &mut Meta) {
    let mut seen_h1 = false;
    let mut budget = 0;
    for i in 1..d.nodes.len() {
        let n = &d.nodes[i];
        if n.tag == Tag::H1 {
            seen_h1 = true;
        }
        if n.tag == Tag::Text {
            let t = d.text(i).trim();
            if t.is_empty() {
                continue;
            }
            if seen_h1 {
                budget += t.len();
                if budget > 1500 {
                    break;
                }
            }
            if t.len() > 160 {
                continue;
            }
            let par = d.nodes[n.parent as usize].tag;
            if m.published.is_none() && (seen_h1 || par == Tag::Time) && t.bytes().any(|c| c.is_ascii_digit()) {
                if let Some(x) = crate::date::parse(&decoded(t)) {
                    m.published = Some(x);
                }
            }
            if m.author.is_none() && seen_h1 {
                let r = t
                    .strip_prefix("By ")
                    .or(t.strip_prefix("by "))
                    .or(t.strip_prefix("BY "))
                    .or(t.strip_prefix("Written by "))
                    .or(t.strip_prefix("Author: "))
                    .or(t.strip_prefix("Posted by "));
                let bare =
                    matches!(t, "By" | "by" | "BY" | "Written by" | "Posted by" | "Author:" | "By:" | "Written by:");
                let v = match r {
                    Some(r) => Some(r.to_string()),
                    None if bare => (i + 1..(i + 14).min(d.nodes.len()))
                        .find(|&j| d.nodes[j].tag == Tag::Text && !d.text(j).trim().is_empty())
                        .map(|j| d.text(j).trim().to_string()),
                    None => None,
                };
                if let Some(v) = v {
                    let v = decoded(&v);
                    let v = v
                        .split(['|', '•', '·', '\n', '—'])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_end_matches(',')
                        .to_string();
                    let w = v.split_whitespace().count();
                    if (1..=8).contains(&w)
                        && v.len() < 80
                        && v.chars().next().is_some_and(|c| c.is_uppercase() || !c.is_ascii())
                        && !v.bytes().any(|c| c.is_ascii_digit())
                    {
                        m.author = Some(v);
                    }
                }
            }
        } else if m.author.is_none()
            && n.b > n.a
            && n.end < i as u32 + 12
            && !matches!(n.tag, Tag::Img | Tag::Meta | Tag::Link | Tag::Form | Tag::Input)
        {
            let c = d.attr(i, Attr::Class).unwrap_or("");
            let h = d.attr(i, Attr::Href).unwrap_or("");
            if (c.contains("author") || c.contains("username") || h.contains("/author/") || h.contains("/authors/"))
                && !c.contains("author-bio")
                && !c.contains("related")
            {
                let t = text(d, i, 90);
                let t = t.trim();
                let t = t.strip_prefix("By ").or(t.strip_prefix("by ")).unwrap_or(t).trim();
                let w = t.split_whitespace().count();
                if (1..=6).contains(&w)
                    && t.len() < 60
                    && !t.bytes().any(|c| c.is_ascii_digit() && w > 1)
                    && !t.to_lowercase().starts_with("author")
                    && !t.to_lowercase().starts_with("about")
                {
                    m.author = clean(t);
                }
            }
        }
        if m.author.is_some() && m.published.is_some() {
            break;
        }
    }
}
