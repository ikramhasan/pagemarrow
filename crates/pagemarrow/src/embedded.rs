//! Content that a client-rendered page carries only as data: JSON in scripts, `name = {...}` assignments, data-* attributes
//! and Next.js flight rows. Runs only when normal extraction found a shell. Text is taken from an object that names this page
//! by its title or address; anything less certain is left alone.
use crate::blocks::Map;
use crate::dom::decoded;
use crate::meta::Meta;
use crate::render::same_title;
use memchr::{memchr, memmem};
use serde_json::{Map as Object, Value};

pub enum Part {
    Head(String),
    /// Lines and blank lines as in the source
    Plain(String),
    Html(String),
    List(Vec<String>),
}
#[derive(Default)]
pub struct Found {
    pub title: Option<String>,
    pub author: Option<String>,
    pub published: Option<String>,
    pub description: Option<String>,
    pub parts: Vec<Part>,
    pub words: usize,
    /// A post without a title of its own: the page title repeats its text
    pub post: bool,
    /// The data holds only the beginning of the text
    pub cut: bool,
}

/// `shown` is the number of words that normal extraction found.
pub fn find(html: &str, meta: &Meta, url: &str, shown: usize) -> Option<Found> {
    if memmem::find(html.as_bytes(), b"ytInitialPlayerResponse").is_some() {
        return video(html);
    }
    let mut s = Search {
        titles: [meta.title.as_deref(), Some(meta.title_raw.as_str())]
            .into_iter()
            .flatten()
            .filter(|t| t.len() < 1000)
            .collect(),
        page: address(url),
        begin: meta.description.as_deref().and_then(cut_words).unwrap_or_default(),
        min: 60.max(shown + shown / 2),
        budget: 4 * html.len(),
        texts: Map::default(),
        best: None,
        full: None,
    };
    let mut flight = String::new();
    let b = html.as_bytes();
    let next = |p: &[u8], i: usize| memmem::find(&b[i..], p).map_or(b.len(), |k| i + k);
    let (mut tag, mut data) = (next(b"<script", 0), next(b" data-", 0));
    while tag.min(data) < b.len() {
        let i = if data < tag {
            attribute(html, data + 6, &mut s)
        } else {
            let from = memchr(b'>', &b[tag..]).map_or(b.len(), |k| tag + k + 1);
            let to = next(b"</script", from);
            script(&html[from..to], &mut s, &mut flight);
            to
        };
        if tag < i {
            tag = next(b"<script", i);
        }
        if data < i {
            data = next(b" data-", i);
        }
    }
    rows(&flight, &mut s);
    s.done()
}

/// The first JSON value in `s` and its length, or how far it was readable.
fn first(s: &str) -> Result<(Value, usize), usize> {
    let mut it = serde_json::Deserializer::from_str(s).into_iter();
    match it.next() {
        Some(Ok(v)) => Ok((v, it.byte_offset())),
        Some(Err(e)) => {
            let line = memchr::memchr_iter(b'\n', s.as_bytes()).take(e.line() - 1).last().map_or(0, |k| k + 1);
            Err((line + e.column()).clamp(1, s.len().max(1)))
        }
        None => Err(1),
    }
}
fn script(s: &str, out: &mut Search, flight: &mut String) {
    const PUSH: &str = "self.__next_f.push([1,";
    let t = s.trim();
    if t.starts_with(['{', '[']) {
        if let Ok(v) = serde_json::from_str(t) {
            out.look(&v);
            return;
        }
    }
    if let Some(x) = t.strip_prefix(PUSH) {
        if let Ok((Value::String(x), _)) = first(x) {
            flight.push_str(&x);
        }
        return;
    }
    let mut i = 0;
    while let Some(k) = memchr(b'=', &s.as_bytes()[i..]) {
        i += k + 1;
        let r = s[i..].trim_start();
        let at = s.len() - r.len();
        let v = if let Some(q) = r.strip_prefix("JSON.parse(").map(str::trim_start).filter(|q| q.starts_with('"')) {
            first(q).map(|(v, n)| (v.as_str().and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default(), n))
        } else if r.starts_with(['{', '[']) && r[1..].trim_start().starts_with(['"', '{', '[']) {
            first(r)
        } else {
            continue;
        };
        // go on behind the value, or where the parser gave up, so that every byte is read about once
        i = at
            + match v {
                Ok((v, n)) => {
                    out.look(&v);
                    n
                }
                Err(n) => n,
            };
        while !s.is_char_boundary(i) {
            i += 1;
        }
    }
}
/// JSON in a large data-* attribute, whose name goes on at `i`. Returns where it ends.
fn attribute(s: &str, mut i: usize, out: &mut Search) -> usize {
    let b = s.as_bytes();
    i += b[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':')).count();
    let q = match b.get(i..i + 2) {
        Some(b"=\"") => b'"',
        Some(b"='") => b'\'',
        _ => return i,
    };
    i += 2;
    let Some(n) = memchr(q, &b[i..]) else { return b.len() };
    let v = &s[i..i + n];
    if n >= 300 && ["{", "[", "&#", "&lbrace;", "&lbrack;"].iter().any(|p| v.trim_start().starts_with(p)) {
        if let Ok(v) = serde_json::from_str(&decoded(v)) {
            out.look(&v);
        }
    }
    i + n
}
/// Flight rows: `id:JSON` up to the end of the line, or `id:T<hex length>,text`. JSON refers to a text as "$id".
fn rows(s: &str, out: &mut Search) {
    let mut json = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let end = memchr(b'\n', &s.as_bytes()[i..]).map_or(s.len(), |k| i + k);
        let line = &s[i..end];
        i = end + 1;
        let Some((id, v)) = line.split_once(':') else { continue };
        if let Some((n, _)) = v.strip_prefix('T').and_then(|v| v.split_once(',')) {
            let from = end - line.len() + id.len() + n.len() + 3;
            let to = usize::from_str_radix(n, 16).ok().and_then(|n| from.checked_add(n));
            if let Some((t, to)) = to.and_then(|to| Some((s.get(from..to)?, to))) {
                out.texts.insert(id.to_string(), t.to_string());
                i = to;
            }
        } else if v.starts_with(['{', '[']) {
            json.push(v);
        }
    }
    for v in json {
        if let Ok(v) = serde_json::from_str(v) {
            out.look(&v);
        }
    }
}

/// Host and path of an address, without the last slash. No host for "/path".
fn address(u: &str) -> (&str, &str) {
    let u = u.trim().split(['?', '#']).next().unwrap_or("");
    let (h, p) = match u.split_once("//") {
        Some((_, r)) => r.split_at(r.find('/').unwrap_or(r.len())),
        None => ("", u),
    };
    (h, p.trim_matches('/'))
}
/// The words of a description that was cut off, without the last one, which may be half a word.
fn cut_words(d: &str) -> Option<Vec<String>> {
    let t = d.trim().strip_suffix(['…']).or(d.trim().strip_suffix("..."))?;
    let mut w: Vec<_> = t.split_whitespace().map(str::to_owned).collect();
    w.pop();
    (w.len() >= 8).then_some(w)
}
fn tokens(k: &str) -> Vec<String> {
    let mut v = vec![String::new()];
    let mut low = false;
    for c in k.chars() {
        if !c.is_alphanumeric() || low && c.is_uppercase() {
            v.push(String::new());
        }
        if c.is_alphanumeric() {
            v.last_mut().unwrap().extend(c.to_lowercase());
        }
        low = c.is_lowercase();
    }
    v.retain(|x| !x.is_empty());
    v
}
/// What a key says about its value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Items,
    Intro,
    Body,
    Description,
    Parts,
    Other,
    End,
    Never,
}
fn kind(k: &str) -> Kind {
    // interface, settings, other pages and other people's words
    #[rustfmt::skip]
    const NEVER: &[&str] = &[
        "ad", "ads", "advert", "aggregate", "alt", "analytics", "author", "authors", "banner", "bio", "biography", "brand",
        "breadcrumb", "breadcrumbs", "caption", "categories", "category", "children", "comment", "comments", "config",
        "configuration", "consent", "cookie", "cookies", "copyright", "credit", "css", "dangerously", "dialog", "dictionaries",
        "dictionary", "disclaimer", "discussion", "error", "errors", "excerpt", "footer", "header", "i18n", "image", "images",
        "intl", "l10n", "labels", "latest", "legal", "locale", "locales", "menu", "menus", "messages", "meta", "metadata",
        "modal", "more", "nav", "navigation", "newsletter", "next", "og", "organization", "placeholder", "popular", "popup",
        "prev", "previous", "privacy", "promo", "publisher", "recent", "recommended", "related", "replies", "review",
        "reviews", "script", "scripts", "seo", "settings", "sidebar", "similar", "site", "social", "sponsor", "strings",
        "style", "styles", "svg", "tag", "tags", "teaser", "terms", "thumbnail", "thumbnails", "title", "tooltip", "topic",
        "topics", "tracking", "translation", "translations", "trending", "user", "users",
    ];
    let t = tokens(k);
    let any = |l: &[&str]| t.iter().any(|x| l.contains(&x.as_str()));
    let last = t.last().map_or("", |x| x.as_str());
    if any(NEVER) {
        Kind::Never
    } else if any(&["ingredient", "ingredients"]) {
        Kind::Items
    } else if any(&["introduction", "intro"]) {
        Kind::Intro
    } else if any(&["conclusion", "outro"]) {
        Kind::End
    } else if any(&["description"]) {
        Kind::Description
    } else if ["articlebody", "body", "content", "cooked", "html", "instructions", "rendered", "text"].contains(&last) {
        Kind::Body
    } else if any(&["answer", "answers", "blocks", "posts", "sections", "step", "steps"]) {
        Kind::Parts
    } else {
        Kind::Other
    }
}
/// Whether the page itself may be under this key.
fn searched(k: &str) -> bool {
    kind(k) != Kind::Never || ["children", "category", "site", "topic"].contains(&k)
}
fn title(o: &Object<String, Value>) -> Option<&str> {
    let hidden = |k: &str| tokens(k).iter().any(|x| x == "show") && tokens(k).iter().any(|x| x == "title");
    if o.iter().any(|(k, v)| *v == Value::Bool(false) && hidden(k)) {
        return None;
    }
    ["title", "Title", "headline", "heading", "name"].iter().find_map(|k| o.get(*k)?.as_str()).filter(|s| !s.is_empty())
}
fn markup(s: &str) -> bool {
    s.contains("</") || s.contains("<p>") || s.contains("<br")
}
fn trimmed(s: &str) -> bool {
    s.trim_end().ends_with(['…']) || s.trim_end().ends_with("...")
}

struct Search<'a> {
    titles: Vec<&'a str>,
    page: (&'a str, &'a str),
    /// First words of a description that was cut off
    begin: Vec<String>,
    min: usize,
    /// Values and bytes of text left to visit; many keys can refer to one long text
    budget: usize,
    /// Flight texts by id
    texts: Map<String, String>,
    best: Option<Found>,
    /// The text that the description is the beginning of
    full: Option<String>,
}
#[derive(Default)]
struct Take {
    parts: Vec<Part>,
    seen: Map<String, ()>,
    words: usize,
    /// Words in values too short or broken to be prose
    odd: usize,
    texts: usize,
    cut: usize,
}
impl Search<'_> {
    fn look(&mut self, v: &Value) {
        if let Some(f) = self.object(v) {
            if self.best.as_ref().is_none_or(|b| b.words < f.words) {
                self.best = Some(f);
            }
        }
    }
    fn done(self) -> Option<Found> {
        self.best.or_else(|| {
            let t = self.full?;
            let words = t.split_whitespace().count();
            let p = if markup(&t) { Part::Html(t) } else { Part::Plain(t) };
            Some(Found { parts: vec![p], words, post: true, ..Default::default() })
        })
    }
    fn spend(&mut self, n: usize) {
        self.budget = self.budget.saturating_sub(n);
    }
    fn text<'v>(&'v self, s: &'v str) -> &'v str {
        s.strip_prefix('$').and_then(|id| self.texts.get(id)).map_or(s, |x| x)
    }
    /// The innermost object that names this page and holds enough text.
    fn object(&mut self, v: &Value) -> Option<Found> {
        self.spend(1);
        match v {
            Value::Array(a) => self.largest(&mut a.iter()),
            Value::Object(o) => {
                if !self.begin.is_empty() {
                    o.iter()
                        .filter(|x| kind(x.0) == Kind::Body)
                        .filter_map(|x| x.1.as_str())
                        .for_each(|s| self.whole(s));
                }
                if let Some(f) = self.largest(&mut o.iter().filter(|x| searched(x.0)).map(|x| x.1)) {
                    return Some(f);
                }
                if !self.names_page(o) {
                    return None;
                }
                let mut t = Take::default();
                self.collect(o, &mut t, 0);
                let ok = self.budget > 0 && t.words >= self.min && t.odd * 3 <= t.words;
                ok.then_some(Found { parts: t.parts, words: t.words, cut: t.cut * 4 > t.texts, ..Default::default() })
            }
            _ => None,
        }
    }
    /// Keeps `s` if it goes on where the description stops.
    fn whole(&mut self, s: &str) {
        let n = self.begin.len();
        if s.split_whitespace().take(n).eq(self.begin.iter())
            && s.split_whitespace().count() > n + 1
            && !trimmed(s)
            && self.full.as_ref().is_none_or(|f| f.len() < s.len())
        {
            self.full = Some(s.to_string());
        }
    }
    fn largest(&mut self, it: &mut dyn Iterator<Item = &Value>) -> Option<Found> {
        it.filter_map(|x| self.object(x)).fold(None, |b: Option<Found>, f| match b {
            Some(b) if b.words >= f.words => Some(b),
            _ => Some(f),
        })
    }
    fn names_page(&self, o: &Object<String, Value>) -> bool {
        o.iter().any(|(k, v)| {
            let Some(s) = v.as_str().filter(|s| (2..400).contains(&s.len())) else { return false };
            match k.to_ascii_lowercase().as_str() {
                "title" | "headline" | "name" | "heading" => self.titles.iter().any(|t| same_title(s, t)),
                "url" | "link" | "href" | "path" | "slug" | "permalink" | "canonical" | "pagelink" | "@id" => {
                    let (h, p) = address(s);
                    let last = self.page.1.rsplit('/').next().unwrap_or("");
                    !p.is_empty()
                        && (h.is_empty() || h == self.page.0)
                        && (p == self.page.1 || p == last && p.matches('-').count() >= 2)
                }
                _ => false,
            }
        })
    }
    fn collect(&mut self, o: &Object<String, Value>, t: &mut Take, level: usize) {
        let mut v: Vec<(Kind, &String, &Value)> = o.iter().map(|(k, v)| (kind(k), k, v)).collect();
        v.retain(|x| x.0 != Kind::Never);
        self.spend(o.len() + v.iter().filter_map(|x| x.2.as_str()).map(|s| self.text(s).len()).sum::<usize>());
        if self.budget == 0 {
            return;
        }
        v.sort_by_key(|x| x.0);
        let words = |s: &str| s.split_whitespace().count();
        let of = |x: Kind| v.iter().filter(move |y| y.0 == x).filter_map(|y| y.2.as_str()).map(|s| self.text(s));
        let body: usize = of(Kind::Body).map(words).sum();
        // the same description may be there with and without its links
        let about = of(Kind::Description).max_by_key(|s| (s.matches("<a ").count(), s.len())).map(str::to_owned);
        let (at, before) = (t.parts.len(), t.words);
        if let (true, Some(h)) = (level > 0, title(o)) {
            t.parts.push(Part::Head(decoded(h).into_owned()));
        }
        for (k, _, x) in &v {
            match (k, x) {
                (Kind::Items, Value::Array(a)) => {
                    let l: Vec<String> = a.iter().filter_map(|x| Some(decoded(x.as_str()?).into_owned())).collect();
                    t.words += l.iter().map(|x| words(x)).sum::<usize>();
                    t.parts.push(Part::List(l));
                }
                (Kind::Intro | Kind::Body | Kind::End, Value::String(s)) => t.add(self.text(s)),
                (Kind::Description, _) => {}
                // a full text of its own needs nothing from the objects around it
                (Kind::Other, _) if body >= 60 => {}
                (_, Value::Object(_) | Value::Array(_)) => self.inside(x, *k, t, level + 1),
                _ => {}
            }
        }
        // a description stands for the content only where there is nothing else
        if t.words == before {
            if let Some(s) = about {
                t.add(&s);
            }
        }
        if t.words == before {
            t.parts.truncate(at);
        }
    }
    fn inside(&mut self, v: &Value, k: Kind, t: &mut Take, level: usize) {
        self.spend(1 + v.as_str().map_or(0, |s| self.text(s).len()));
        if self.budget == 0 {
            return;
        }
        match v {
            Value::Object(o) => self.collect(o, t, level),
            Value::Array(a) => a.iter().for_each(|x| self.inside(x, k, t, level)),
            Value::String(s) if matches!(k, Kind::Intro | Kind::Body | Kind::End | Kind::Parts) => t.add(self.text(s)),
            _ => {}
        }
    }
}
impl Take {
    fn add(&mut self, s: &str) {
        let s = if s.contains("&lt;") && !markup(s) { decoded(s) } else { s.into() };
        let html = markup(&s);
        let w = s.split_whitespace().count();
        if w == 0 {
            return;
        }
        let ends = s.trim_end().ends_with(['.', '!', '?', ':', '…', ')', '"', '”', '。', '！', '？']);
        if !html && !ends && w < 12 {
            self.odd += w;
            return;
        }
        let mut tag = false;
        let id = s
            .chars()
            .filter(|&c| {
                let was = tag;
                tag = html && (c == '<' || tag && c != '>');
                !was && !tag && c.is_alphanumeric()
            })
            .take(60)
            .collect::<String>();
        if self.seen.insert(id, ()).is_some() {
            return;
        }
        // "Cut the board" above "Cut the board in half."
        if let Some(Part::Head(h)) = self.parts.last() {
            if s.trim_start().starts_with(h.as_str()) {
                self.parts.pop();
            }
        }
        self.words += w;
        self.texts += 1;
        self.cut += trimmed(&s) as usize;
        self.parts.push(if html { Part::Html(s.into_owned()) } else { Part::Plain(decoded(&s).into_owned()) });
    }
}

/// The value assigned to a variable in a script.
fn assigned(html: &str, name: &str) -> Option<Value> {
    memmem::find_iter(html.as_bytes(), name).find_map(|k| {
        let r = html[k + name.len()..].trim_start().strip_prefix('=')?.trim_start();
        r.starts_with('{').then(|| Some(first(r).ok()?.0))?
    })
}
/// YouTube: the description is the text of a video page. It is in the player's data, or else in the panel beside the video.
fn video(html: &str) -> Option<Found> {
    let str =
        |v: &Value, p: &str| v.pointer(p).and_then(Value::as_str).map(str::to_owned).filter(|s| !s.trim().is_empty());
    let player = assigned(html, "ytInitialPlayerResponse").unwrap_or_default();
    let data = assigned(html, "ytInitialData").unwrap_or_default();
    let of = |k: &str| str(&player, &format!("/videoDetails/{k}"));
    let mut f = Found { title: of("title"), author: of("author"), ..Default::default() };
    f.published = str(&player, "/microformat/playerMicroformatRenderer/publishDate");
    let mut text = of("shortDescription");
    let panels = data.get("engagementPanels").and_then(Value::as_array).into_iter().flatten();
    let items = panels.filter_map(|p| {
        p.pointer("/engagementPanelSectionListRenderer/content/structuredDescriptionContentRenderer/items")?.as_array()
    });
    for x in items.flatten() {
        let b = "/expandableVideoDescriptionBodyRenderer";
        let runs = || {
            let r = x.pointer(&format!("{b}/descriptionBodyText/runs"))?.as_array()?;
            Some(r.iter().filter_map(|r| r.get("text")?.as_str()).collect::<String>()).filter(|s| !s.trim().is_empty())
        };
        if text.is_none() {
            text = str(x, &format!("{b}/attributedDescriptionBodyText/content")).or_else(runs);
            f.description =
                text.as_ref().and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned));
        }
        let h = "/videoDescriptionHeaderRenderer";
        f.title = f.title.or_else(|| str(x, "/videoTitleHeaderViewModel/videoTitle/content"));
        f.author = f.author.or_else(|| str(x, &format!("{h}/channel/simpleText")));
        f.published = f.published.or_else(|| crate::date::parse(&str(x, &format!("{h}/publishDate/simpleText"))?));
    }
    let text = text?;
    const BAR: &str = "/playerOverlays/playerOverlayRenderer/decoratedPlayerBarRenderer/decoratedPlayerBarRenderer/playerBar/multiMarkersPlayerBarRenderer/markersMap";
    let marks = data.pointer(BAR).and_then(Value::as_array).into_iter().flatten();
    let chapters: Vec<(u64, String)> = marks
        .filter_map(|m| m.pointer("/value/chapters")?.as_array())
        .next()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let c = c.get("chapterRenderer")?;
            Some((c.get("timeRangeStartMillis")?.as_u64()? / 1000, str(c, "/title/simpleText")?))
        })
        .collect();
    f.words = text.split_whitespace().count();
    let told = chapters.iter().filter(|c| text.contains(c.1.trim())).count();
    f.parts.push(Part::Plain(text));
    if chapters.len() > 1 && 2 * told < chapters.len() {
        let time = |s: u64| match s / 3600 {
            0 => format!("{}:{:02}", s / 60, s % 60),
            h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
        };
        let l: Vec<String> = chapters.into_iter().map(|(s, t)| format!("{} {t}", time(s))).collect();
        f.words += l.iter().map(|x| x.split_whitespace().count()).sum::<usize>();
        f.parts.extend([Part::Head("Chapters".into()), Part::List(l)]);
    }
    Some(f)
}
