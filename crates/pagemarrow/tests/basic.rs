use pagemarrow::{extract, extract_bytes, Format, Options};
fn md(h: &str) -> String {
    extract(h, &Options { url: Some("https://a.com/p/q".into()), ..Default::default() }).content
}
fn page(b: &str) -> String {
    format!("<html><head><title>T</title></head><body><nav><ul><li><a href=/>Home</a><li><a href=/b>Blog</a></ul></nav><main><article><h1>A heading for the page</h1><p>An opening paragraph that is clearly prose, long enough to be content, and says something.</p>{b}<p>A closing paragraph that is also clearly prose, with commas, and enough words to be kept.</p></article></main><footer>© 2026 Example. <a href=/privacy>Privacy policy</a></footer></body></html>")
}
#[test]
fn drops_chrome_keeps_content() {
    let m = md(&page(""));
    assert!(m.contains("opening paragraph") && m.contains("closing paragraph"));
    assert!(!m.contains("Privacy") && !m.contains("Blog"), "{m}");
}
#[test]
fn nested_lists() {
    let m = md(&page("<ul><li>First item here<ul><li>Nested one</li><li>Nested two</li></ul></li><li>Second item here</li></ul><ol start=3><li>Third thing</li><li>Fourth thing</li></ol>"));
    assert!(m.contains("- First item here\n  - Nested one\n  - Nested two\n- Second item here"), "{m}");
    assert!(m.contains("3. Third thing\n4. Fourth thing"), "{m}");
}
#[test]
fn table_with_spans() {
    let m = md(&page("<table><thead><th>Name</th><th>Size</th></thead><tr><td rowspan=2>Alpha</td><td>1 | 2</td></tr><tr><td>—</td></tr></table>"));
    assert!(m.contains("| Name | Size |\n| --- | --- |\n| Alpha | 1 \\| 2 |\n|  | — |"), "{m}");
}
#[test]
fn code_fences() {
    let m = md(&page("<pre><code class=\"language-rust\">fn main() {\n    let x = &amp;1; // ```\n}\n</code></pre>"));
    assert!(m.contains("````rust\nfn main() {\n    let x = &1; // ```\n}\n````"), "{m}");
}
#[test]
fn math_and_footnotes() {
    let m = md(&page("<p>Energy is <span class=katex><span class=katex-mathml><math><semantics><mrow><mi>E</mi></mrow><annotation encoding=\"application/x-tex\">E=mc^2</annotation></semantics></math></span><span class=katex-html aria-hidden=true>E=mc2</span></span>, as everyone knows<sup><a href=#fn1>1</a></sup> by now.</p><ol><li id=fn1>A note about energy. <a href=#r1>↩</a></li></ol>"));
    assert!(m.contains("$E=mc^2$, as everyone knows[^1] by now."), "{m}");
    assert!(m.contains("[^1]: A note about energy."), "{m}");
    assert!(!m.contains("mc2"));
}
#[test]
fn html_is_safe() {
    let r = extract(&page("<p onclick=x()>Hello <a href=\"javascript:alert(1)\">bad link text</a> <a href='https://b.com/\"onx=\"1'>odd</a> &lt;script&gt;alert(1)&lt;/script&gt; and some more words to keep this.</p>"), &Options { format: Format::Html, ..Default::default() }).content;
    assert!(
        !r.contains("javascript:") && !r.contains("onclick") && !r.contains("<script") && !r.contains("\"onx"),
        "{r}"
    );
}
#[test]
fn charsets() {
    let mut b = b"<meta charset=windows-1252><p>Caf\xe9 culture in Paris is a long tradition, and people enjoy it every single day of the year.</p>".to_vec();
    assert!(extract_bytes(&b, &Options::default()).content.contains("Café"));
    b.clear();
    assert_eq!(extract_bytes(&b, &Options::default()).content, "");
}
#[test]
fn flags_block_pages() {
    assert_eq!(
        extract("<title>Just a moment...</title><body>Enable JavaScript and cookies to continue", &Options::default())
            .warning,
        Some("challenge")
    );
    assert_eq!(
        extract("<body><div id=root></div><script src=a.js></script><script src=b.js></script>", &Options::default())
            .warning,
        Some("needs_js")
    );
    assert_eq!(extract(&page(""), &Options::default()).warning, None);
}

// ---- structure regressions found on real pages ----
const PAD: &str = "<p>The committee published its findings on Tuesday, after months of review, and the report runs to several hundred pages. It covers the methods, the data and the conclusions in detail, with a chapter on each region.</p><p>Officials said the next step is a public consultation, which will remain open until the end of the year, and that comments from residents are welcome.</p>";
fn doc(body: &str) -> String {
    pagemarrow::extract(&format!("<html><head><title>Annual review of rivers</title></head><body><article><h1>Annual review of rivers</h1>{PAD}{body}{PAD}</article></body></html>"), &pagemarrow::Options { url: Some("https://example.com/a".into()), ..Default::default() }).content
}
#[test]
fn title_is_optional() {
    let h = format!("<html><head><title>Annual review of rivers</title></head><body><article><h1>Annual review of rivers</h1>{PAD}</article></body></html>");
    let on = pagemarrow::extract(&h, &Default::default()).content;
    let off = pagemarrow::extract(&h, &pagemarrow::Options { title: false, ..Default::default() }).content;
    assert!(on.starts_with("# Annual review of rivers\n"), "{on}");
    assert!(!off.contains("Annual review") && off.starts_with("The committee"), "{off}");
}
#[test]
fn wikipedia_edit_links_are_dropped() {
    let m = doc("<h2>History<span class=\"mw-editsection\">[<a href=\"/e\">edit</a>]</span></h2>");
    assert!(m.contains("## History\n") && !m.contains("edit"), "{m}");
}
#[test]
fn citation_groups_become_separate_notes() {
    let m = doc("<p>Earlier work looked at the same question in some depth <cite>[<a href=\"#bib1\">1</a>, <a href=\"#bib2\">2</a>]</cite>, with mixed results.</p><ul><li id=\"bib1\">First source, a long paper about rivers.</li><li id=\"bib2\">Second source, another paper about lakes.</li></ul>");
    assert!(m.contains("depth[^1] [^2], with") || m.contains("depth [^1] [^2], with"), "{m}");
    assert!(m.contains("[^2]: Second source"), "{m}");
}
#[test]
fn unlinked_and_word_footnotes() {
    let m = doc("<p>Prices rose sharply in the second quarter<sup><a href=\"#_ftn1\">[1]</a></sup> before falling again.</p><p><sup><a href=\"//X#_ftnref1\">[1]</a></sup> Figures from the statistics office.</p>");
    assert!(m.contains("quarter[^1] before") && m.contains("[^1]: Figures from"), "{m}");
    let m = doc("<p>Prices rose sharply in the second quarter<sup>1</sup>, before falling again.</p><aside><ol start=\"1\"><li>Figures from the statistics office.</li></ol></aside>");
    assert!(m.contains("quarter[^1], before") && m.contains("[^1]: Figures from"), "{m}");
}
#[test]
fn linked_images_keep_their_link() {
    let m = doc("<p>The map shows every site: <a href=\"/map\"><img src=\"/map.png\" alt=\"Map\"></a></p>");
    assert!(m.contains("[![Map](https://example.com/map.png)](https://example.com/map)"), "{m}");
}
#[test]
fn rendered_only_mathjax() {
    let m = doc("<p>The mean is <mjx-container class=\"MathJax\" jax=\"CHTML\"><mjx-math><mjx-mfrac><mjx-frac><mjx-num><mjx-mn><mjx-c class=\"mjx-c31\"></mjx-c></mjx-mn></mjx-num><mjx-dbox><mjx-den><mjx-mi><mjx-c class=\"mjx-c1D45B\"></mjx-c></mjx-mi></mjx-den></mjx-dbox></mjx-frac></mjx-mfrac></mjx-math></mjx-container> of the total, as the table shows.</p>");
    assert!(m.contains("$\\frac{1}{n}$"), "{m}");
}
#[test]
fn code_viewers() {
    let m = doc("<table class=\"highlight\" data-language=\"js\"><tr><td>const a = 1;</td></tr><tr><td>const b = 2;</td></tr></table>");
    assert!(m.contains("```js\nconst a = 1;\nconst b = 2;\n```"), "{m}");
}
#[test]
fn code_that_ends_the_article_stays() {
    let h = format!("<html><head><title>Annual review of rivers</title></head><body><main><h1>Annual review of rivers</h1>{PAD}<h2>Citation</h2><pre><code>@article{{x2026,\n  title={{Annual review}},\n  year={{2026}}\n}}</code></pre></main><footer><p>Released under CC-BY.</p></footer></body></html>");
    let m = pagemarrow::extract(&h, &Default::default()).content;
    assert!(m.contains("## Citation\n\n```\n@article{x2026,\n  title={Annual review},\n  year={2026}\n}\n```"), "{m}");
}
#[test]
fn captions_travel_with_their_image() {
    let fig = |c: &str| {
        format!("<figure><a href=\"/f\"><img src=\"/river.jpg\" width=\"600\"></a><figcaption class=\"wp-element-caption\">{c}</figcaption></figure>")
    };
    let long = "Photo Credit: J. Doe, J. Smith, A. Miller, R. Baker, CC BY 2.0, via Example Commons 2019";
    for c in ["Photo Credit: J. Doe", long] {
        let m = doc(&fig(c));
        assert!(m.contains("river.jpg") && m.contains(c), "{m}");
    }
    let t = page(&fig(long));
    assert!(extract(&t, &Options { format: Format::Text, ..Default::default() }).content.contains(long));
    // the image is not content, so neither is its caption
    let h = format!("<html><head><title>Annual review of rivers</title></head><body><article><h1>Annual review of rivers</h1>{PAD}{PAD}</article><aside class=\"related\"><h3>Related</h3>{}</aside></body></html>", fig("Ten bridges to see"));
    let m = extract(&h, &Default::default()).content;
    assert!(!m.contains("river.jpg") && !m.contains("Ten bridges"), "{m}");
}
#[test]
fn notes_cited_many_times_resolve() {
    let refs: String = (0..90).map(|k| format!("<p>Finding number {k} was confirmed by a later survey of the same river<sup id=\"ref_{k}\"><a href=\"#note_1\">[1]</a></sup>, as expected.</p>")).collect();
    let back: String = (0..90).map(|k| format!("<a href=\"#ref_{k}\"><sup>{k}</sup></a> ")).collect();
    let m = doc(&format!(
        "{refs}<ol><li id=\"note_1\"><span>^ {back}</span><cite>Survey of rivers, second edition.</cite></li></ol>"
    ));
    assert_eq!(m.matches("[^1],").count(), 90, "{m}");
    assert!(m.contains("[^1]: Survey of rivers") && !m.contains("](#"), "{m}");
    let m = doc("<p>The toll was raised twice in that period<sup><a href=\"#cite_note-2\">[1]</a></sup><sup><a href=\"#cite_note-1\">[a]</a></sup> by the council.</p><ol><li id=\"cite_note-1\">a few towns were exempt from the toll.</li></ol><ol><li id=\"cite_note-2\">Town records, volume two.</li></ol>");
    assert!(m.contains("period[^1][^a] by") && m.contains("[^a]: a few towns were"), "{m}");
}
#[test]
fn only_task_lists_get_checkboxes() {
    let m = doc("<ul><li><input type=\"checkbox\" checked disabled> Measure the river</li><li><p><input type=\"checkbox\"> Write the report</p></li></ul>");
    assert!(m.contains("- [x] Measure the river\n- [ ] Write the report"), "{m}");
    let m = doc("<ol><li><input type=\"checkbox\" id=\"f1\"><div><label for=\"f1\"></label><p>The first reply in the thread, which is long enough to keep.</p></div><ol><li><input type=\"checkbox\" id=\"f2\"><div><p>The second reply, which answers the first one at length.</p></div></li></ol></li></ol>");
    assert!(m.contains("1. The first reply") && m.contains("\n   1. The second reply"), "{m}");
    let m = doc("<ol><li><input type=\"checkbox\"> Measure the river<ul><li>At the bridge</li></ul></li></ol>");
    assert!(m.contains("1. [ ] Measure the river\n   - At the bridge"), "{m}");
}
#[test]
fn flags_shells_and_robot_blocks() {
    let warn = |h: &str| extract(h, &Options::default()).warning;
    let head = "<title>Rivers</title><meta name=description content=\"A long description of the video about rivers, which says what it covers and who made it, in twenty words or so.\">";
    let js = "<script src=a.js></script><script src=b.js></script>";
    assert_eq!(warn(&format!("<head>{head}</head><body><div id=app></div>{js}</body>")), Some("needs_js"));
    assert_eq!(warn(&format!("<head>{head}</head><body><img src=/river.jpg></body>")), None);
    let menu: String =
        ["Rivers", "Lakes", "Canals", "Bridges", "Maps", "Boats", "Tools", "Compare", "Popular", "Latest"]
            .iter()
            .map(|x| format!("<li><a href=/{x}>{x}</a></li>"))
            .collect();
    let menu = format!("<body><div class=nav><ul>{menu}</ul><ul>{menu}</ul></div><div data-app=page></div>");
    assert_eq!(warn(&format!("{menu}{js}")), Some("needs_js"));
    assert_eq!(warn(&menu), None);
    let details =
        "<p>Please include the details below when you report this problem to the people who run the site.</p>"
            .repeat(6);
    assert_eq!(warn(&format!("<title>Error</title><h1>Error</h1><p>We think this request is automated, so it was not served.</p>{details}")), Some("challenge"));
}
#[test]
fn headings_made_of_a_button_or_permalink_stay() {
    let m = doc("<h3><button aria-expanded=false>When is the river high?</button></h3><p>Mostly in April, once the snow has melted in the hills.</p><h3><a class=\"heading-anchor\" href=\"#low\">When is the river low?</a></h3><p>Mostly in August, after weeks without any rain at all.</p><h3>Floods <button>Copy link</button><a class=\"headerlink\" href=\"#f\">#</a></h3><p>Two floods were recorded in the last ten years.</p>");
    assert!(m.contains("### When is the river high?\n") && m.contains("### When is the river low?\n"), "{m}");
    assert!(m.contains("### Floods\n"), "{m}");
}
#[test]
fn folded_questions_belong_to_the_article() {
    let cards: String = ["Ten bridges to see", "The best boats", "Maps for walkers", "Canals and locks"]
        .iter()
        .map(|x| format!("<div class=\"card\"><a href=\"/x\"><h3>{x}</h3><span>5 min read</span></a></div>"))
        .collect();
    let cards = format!("<div class=\"related cards\"><h2>Keep reading</h2>{cards}</div>");
    // the classes and cards pull the score of the folded part below the cut-off, as on the pages where this was seen
    let page = |c: &str, inside: &str, after: &str| {
        let pad = PAD.repeat(6);
        md(&format!("<html><head><title>Annual review of rivers</title></head><body><div><h1>Annual review of rivers</h1>{pad}{cards}{cards}<section class=\"related promo sidebar widget {c}\">{inside}</section>{cards}</div><footer>{after}<p>© 2026 Rivers.</p></footer></body></html>"))
    };
    let faq = |c: &str| {
        let q = [
            ("Is the river safe to swim in?", "Yes, from June to September. Check the flags at the bridge first."),
            ("Where can I park?", "There are two car parks by the mill. Both are free."),
            ("Can I bring a dog?", "Dogs are welcome on a lead. They may not enter the water."),
        ];
        let q = q.map(|(q, a)| format!("<details class=\"card {c}\"><summary>{q}</summary><p>{a}</p></details>"));
        format!("<h2>Questions</h2>{}", q.concat())
    };
    // whole group dropped; only the questions dropped
    for c in ["meta share newsletter", ""] {
        let m = page(c, &faq(c), "");
        for x in [
            "## Questions",
            "Is the river safe",
            "from June",
            "Where can I park?",
            "two car parks",
            "a dog?",
            "Dogs are",
        ] {
            assert!(m.contains(x), "{x}: {m}");
        }
        assert!(!m.contains("Ten bridges"), "{m}");
    }
    assert!(!page("", "", &faq("")).contains("Dogs are"));
    let m = page("filter", "<details><summary>Size</summary><ul><li>Small</li><li>Large</li></ul></details><details><summary>Colour</summary><ul><li>Red</li><li>Blue</li></ul></details>", "");
    assert!(!m.contains("Small") && !m.contains("Colour"), "{m}");
}
#[test]
fn a_list_that_was_announced_is_kept() {
    let list = "<div class=\"related widget\"><p>The owner then takes the following steps, in this order, before the end of the month:</p><ol class=\"card-meta\"><li>Mail the team</li><li>Call the office</li><li>Close the ticket</li></ol></div>";
    let m = doc(list);
    assert!(m.contains("1. Mail the team\n2. Call the office\n3. Close the ticket"), "{m}");
}
#[test]
fn flags_verdict_pages_but_not_articles_about_them() {
    let warn = |h: &str| extract(h, &Options::default()).warning;
    let cf = "<h1>Sorry, you have been blocked</h1><h2>You are unable to access example.com</h2><h2>Why?</h2><p>This website is using a security service to protect itself from online attacks. ";
    let more = "Several actions could trigger this block, such as a certain word or a malformed request. ".repeat(6);
    let end = "</p><h2>What can I do?</h2><p>Write to the owner of the site and say what you were doing.</p>";
    assert_eq!(warn(&format!("<title>Attention</title>{cf}{more}{end}")), Some("challenge"));
    assert_eq!(warn(&format!("<title>Fixing the block page</title><h1>Fixing the block page</h1><p>Some of our readers see a page that starts like this when they open our site at work.</p><blockquote>{cf}</p></blockquote><p>{more}{end}")), None);
    assert_eq!(warn("<title>Client</title><body><p>A required part of this site couldn\u{2019}t load. Please check your connection or try a different browser.</p>"), Some("challenge"));
    assert_eq!(
        warn("<title>Cookies</title><body><p>Enable cookies for example.com and reload this page to continue.</p>"),
        Some("challenge")
    );
    assert_eq!(warn(&page("<p>It said: enable cookies for example.com and reload. A required part of this site couldn't load, it added.</p>")), None);
    let form = "<title>Site</title><body><main><form></form></main>";
    assert_eq!(warn(&format!("<script>solve()</script>{form}")), Some("needs_js"));
    assert_eq!(warn(form), None);
    assert_eq!(warn(&format!("<script type=\"application/ld+json\">{{}}</script>{form}")), None);
    assert_eq!(warn("<script src=\"/_Incapsula_Resource?x=1\"></script><body><iframe></iframe>"), Some("challenge"));
}
#[test]
fn source_viewers_built_from_plain_elements() {
    let src = ["fn main() {", "    let a = 1 &lt; 2;", "", "    // * not a list", "    print(a_b_c);", "}"];
    // numbers and lines in groups of three, as viewers that draw long files in pieces do
    let col = |c: &str, l: Vec<String>| {
        let g = l.chunks(3).map(|g| format!("<div>{}</div>", g.concat())).collect::<String>();
        format!("<div class={c}>{g}</div>")
    };
    let nums = |n: usize| (1..=n).map(|i| format!("<div class=no>{i}</div>")).collect::<Vec<_>>();
    let view = |c: &str| {
        let lines = src.iter().map(|l| format!("<div>{l}</div>\n")).collect();
        page(&format!("<div>{}{}</div>", col("numbers", nums(6)), col(c, lines)))
    };
    let code = "fn main() {\n    let a = 1 < 2;\n\n    // * not a list\n    print(a_b_c);\n}";
    let m = md(&view("code-lines"));
    assert!(m.contains(&format!("\n\n```\n{code}\n```\n\n")) && !m.contains("\n1\n"), "{m}");
    let o = |format| extract(&view("code-lines"), &Options { format, ..Default::default() }).content;
    assert!(o(Format::Text).contains(&format!("\n\n{code}\n\n")), "{}", o(Format::Text));
    assert!(o(Format::Html).contains("<pre><code>fn main() {\n    let a = 1 &lt; 2;\n\n"), "{}", o(Format::Html));
    // a table of ranks beside names, and numbered verses, are not source code
    assert!(!md(&view("teams")).contains("```"));
    let verses = (1..6).map(|i| {
        format!("<div class=code><div>{i}</div><div>The river rose on day {i} and the mill stood still.</div></div>")
    });
    let m = md(&page(&verses.collect::<String>()));
    assert!(!m.contains("```") && m.contains("\n4\n") && m.contains("day 4"), "{m}");
}
#[test]
fn kept_questions_bring_their_answers() {
    let q = [
        ("Is the river safe to swim in?", "Yes, from June to September. Check the flags at the bridge first."),
        ("Where can I park?", "There are two car parks by the mill. Both are free."),
        ("Can I bring a dog?", "Dogs are welcome on a lead. They may not enter the water."),
    ];
    let faq = |a: &str| {
        let q = q.map(|(q, t)| format!("<li><div class=faq-question>{q}</div><div class=\"{a}\">{t}</div></li>"));
        doc(&format!(
            "<ul>{}</ul><div class=\"related promo widget\">More from the valley and its people</div>",
            q.concat()
        ))
    };
    let m = faq("related promo widget share sidebar newsletter cookie");
    for x in ["Is the river safe", "from June", "Where can I park?", "two car parks", "a dog?", "Dogs are"] {
        assert!(m.contains(x), "{x}: {m}");
    }
    assert!(!m.contains("More from the valley"), "{m}");
}
#[test]
fn captions_of_kept_tables() {
    let m = doc("<figure><figcaption class=\"credit share\">Table 1: Flow by month</figcaption><div><table><tr><th>Month</th><th>Flow</th></tr><tr><td>May</td><td>12</td></tr><tr><td>June</td><td>9</td></tr></table></div></figure>");
    assert!(m.contains("Table 1: Flow by month\n\n| Month | Flow |"), "{m}");
}
/// Keeps only what the model is surest of, to put blocks of a small page on either side of the cut-off.
fn strict(h: &str) -> String {
    let o = Options { url: Some("https://example.com/a".into()), recall_bias: -0.7, ..Default::default() };
    extract(h, &o).content
}
#[test]
fn paragraphs_dropped_inside_a_run() {
    let boat = |i: usize| {
        format!("<p>Boat {i}. The last ferry ran in 1961, when the new road opened and people no longer needed to wait for the tide.</p>{}", "<div>7.5</div><div>Boat</div>".repeat(6))
    };
    // these read like a footer, so they score below the rest
    let a = "<a href=/x>Subscribe to our newsletter, follow</a> us and share: that is what the footer says. All rights reserved, privacy policy, terms of use, log in.";
    let b = "<a href=/x>Copyright notices, cookie policy, contact</a> us, sitemap, privacy policy and terms of service fill the rest. Click here to subscribe or log in.";
    let run = |a: &str, b: &str| {
        strict(&format!("<title>Boats</title><main><article><h1>Boats</h1><div class=\"footer menu\">{}{}{a}{b}{}{}</div></article></main>", boat(1), boat(2), boat(3), boat(4)))
    };
    let m = run(&format!("<p>{a}</p>"), &format!("<p>{b}</p>"));
    for x in ["Boat 1", "Boat 2", "is what the footer says", "service fill the rest", "Boat 4"] {
        assert!(m.contains(x), "{x}: {m}");
    }
    // the same text twice, and a paragraph that is not one of the run
    let m = run(&format!("<p>{a}</p>"), &format!("<p>{a}</p>"));
    assert_eq!(m.matches("is what the footer says").count(), 1, "{m}");
    let m = run(&format!("<p>{a}</p>"), &format!("<p class=newsletter>{b}</p>"));
    assert!(m.contains("is what the footer says") && !m.contains("service fill the rest"), "{m}");
}
#[test]
fn settings_left_in_the_page() {
    let m = md(&page("<div><section name=grid>{\"width\":1200,\"line\":40}</section><section name=wide>true</section><section name=min>767</section><section name=font>[{\"css\": \"p {margin: 0}\"}]</section></div><p>In 1961 the answer was</p><p>42</p>"));
    for x in ["width", "true", "767", "css"] {
        assert!(!m.contains(x), "{x}: {m}");
    }
    assert!(m.contains("\n42\n") && m.contains("closing paragraph"), "{m}");
    // JSON shown to the reader
    let m = md(&page("<p>The server sends an object such as {\"a\": 1} back:</p><pre>{\"width\": 1200}</pre><p>{\"height\": 800}</p><div>{see the note} on page 4</div>"));
    for x in ["{\"a\": 1}", "```\n{\"width\": 1200}\n```", "\"height\": 800", "{see the note}"] {
        assert!(m.contains(x), "{x}: {m}");
    }
}
#[test]
fn tabs_hidden_until_their_script_runs() {
    let tabs = |t: &str| {
        strict(&page(&format!("<h2>Create the boat</h2><{t}><dl style=\"display: none\"><dt>Console</dt><dd><ol><li><p>Open the boat console and sign in.</p></li><li><p>Choose Create boat, enter a name and wait until the boat is ready.</p></li></ol></dd><dt>CLI</dt><dd><p>Run the create command with the name of the boat.</p><pre>boat create --name heron</pre></dd></dl></{t}>")))
    };
    let m = tabs("doc-tabs");
    for x in ["Open the boat console", "Choose Create boat", "Run the create command", "boat create --name heron"] {
        assert!(m.contains(x), "{x}: {m}");
    }
    assert!(!tabs("div").contains("Choose Create boat"));
}
const TIDES: &str = "The tide in the estuary turns twice a day, and the ferry can only cross for two hours on either side of high water. Before the bridge was built, families on the north bank kept a lamp in the window so that the last boat could find the landing in fog.";
/// A page that is drawn by script, with `data` in it.
fn shell(data: &str) -> String {
    format!("<html><head><title>Life on the estuary</title><meta name=description content=\"A short note.\"><script src=a.js></script></head><body><div id=root></div>{data}<script src=b.js></script></body></html>")
}
fn load(h: &str, format: Format) -> pagemarrow::Extracted {
    extract(h, &Options { url: Some("https://a.com/notes/life-on-the-estuary".into()), format, ..Default::default() })
}
#[test]
fn text_that_is_only_in_data() {
    let more = "A second text says that the mill closed in 1961, when the new road opened and nobody needed to wait for the water any more.";
    let post = format!(
        r#"{{"post":{{"title":"Life on the estuary","body":"<p>{TIDES}</p><h2>The mill</h2><p>{more} <a href='/mill'>Map</a></p>"}},"related":[{{"title":"Ten boats","body":"<p>Unrelated words about ten boats for sale.</p>"}}]}}"#
    );
    let esc = post.replace('&', "&amp;").replace('"', "&quot;");
    let flight = |s: &str| format!("<script>self.__next_f.push([1,{}])</script>", serde_json::json!(s));
    let row = format!("<p>{TIDES}</p><h2>The mill</h2><p>{more} <a href='/mill'>Map</a></p>\n");
    let rows = format!("1:\"$Sreact.fragment\"\n16:T{:x},{row}7:[\"$\",\"$L1\",null,{{\"data\":{{\"title\":\"Life on the estuary\",\"content\":\"$16\"}}}}]\n", row.len());
    for data in [
        format!("<script id=__NEXT_DATA__ type=application/json>{post}</script>"),
        format!("<script>var a = {{b: 1}}; window.__STATE__ = {post};\nstart()</script>"),
        format!("<script>window.__STATE__ = JSON.parse({})</script>", serde_json::json!(post)),
        format!("<div data-vue=App data-props=\"{esc}\"></div>"),
        flight(&rows[..200]) + &flight(&rows[200..]),
    ] {
        let r = load(&shell(&data), Format::Markdown);
        let want = format!("# Life on the estuary\n\n{TIDES}\n\n## The mill\n\n{more} [Map](https://a.com/mill)\n");
        assert_eq!((r.content.as_str(), r.warning), (want.as_str(), None), "{data}");
        let r = load(&shell(&data), Format::Text).content;
        assert!(
            r.starts_with("Life on the estuary\n\nThe tide") && r.contains("\n\nThe mill\n\n") && !r.contains('<'),
            "{r}"
        );
    }
    // a normal article stays as it is
    let data = format!("<script type=application/json>{post}</script>");
    assert_eq!(md(&page(&data)), md(&page("")));
}
#[test]
fn steps_that_are_only_in_data() {
    let how = |end: &str| {
        shell(&format!(
            r#"<script type="application/ld+json">{{"@type":"HowTo","name":"Life on the estuary","description":"A short note.","step":[{{"name":"Wait","text":"{TIDES}"}},{{"name":"Cross & land","text":"Row to the far bank.\nTie the boat to the ring by the steps and carry the lamp up to the house{end}"}}]}}</script>"#
        ))
    };
    let r = load(&how("."), Format::Markdown);
    assert!(r.content.contains("\n\n## Cross & land\n\nRow to the far bank.  \nTie the boat"), "{}", r.content);
    assert_eq!(r.warning, None);
    // the data has only the beginning
    let r = load(&how("…"), Format::Markdown);
    assert!(r.content.contains("Tie the boat"), "{}", r.content);
    assert_eq!(r.warning, Some("needs_js"));
}
#[test]
fn a_post_cut_off_in_its_description() {
    let d = TIDES.split_whitespace().take(14).collect::<Vec<_>>().join(" ");
    let data = format!(
        r#"<script type="application/json">{{"a":[{{"message":{{"text":"Another post about something else that is just as long as the first."}}}},{{"message":{{"text":"{TIDES}"}}}}]}}</script>"#
    );
    let r = load(&shell(&data).replace("A short note.", &format!("{d}...")), Format::Markdown);
    assert_eq!((r.content.trim(), r.warning), (TIDES, None));
}
#[test]
fn data_that_is_not_the_page() {
    let long = format!("<p>{TIDES} {TIDES}</p>").replace("lamp", "light");
    let deep = "[".repeat(100_000);
    let good = format!(
        r#"<script type="application/json">{{"title":"Life on the estuary","body":"<p>{TIDES}</p><p>{TIDES} So they say.</p>"}}</script>"#
    );
    for data in [
        // interface text and translations, even beside the title
        format!(
            r#"<script type="application/json">{{"title":"Life on the estuary","translations":{{"help_text":"{TIDES} {TIDES}"}},"cookieConsent":{{"title":"Life on the estuary","body":"{long}"}}}}</script>"#
        ),
        format!(r#"<script>window.i18n = {{"help":{{"title":"How to ask for help","text":"{long}"}}}}</script>"#),
        // another page, on this site and on another one
        format!(
            r#"<script type="application/json">{{"url":"/notes/other","title":"Ten boats","body":"{long}"}}</script>"#
        ),
        format!(
            r#"<script type="application/json">{{"url":"https://b.com/notes/life-on-the-estuary","body":"{long}"}}</script>"#
        ),
        // broken off, wrong or hostile
        format!(r#"<script type="application/json">{{"title":"Life on the estuary","body":"{long}"</script>"#),
        format!(r#"<script>window.a = {{"title":"Life on the estuary","body":"{long}", b: undefined}}</script>"#),
        format!("<script>x = {deep}</script><script>é = [\"é</script><script>= {{\"é\n\nü</script>"),
        format!("<div data-a=\"{deep}\" data-b='[{{</div>"),
        format!("<script>self.__next_f.push([1,\"1:Tffffffffffffffff,é\\n2:T1,é\\n3:T-1,\\n:{deep}\"])</script>"),
    ] {
        let r = load(&shell(&data), Format::Markdown);
        assert_eq!(
            (r.content.as_str(), r.warning),
            ("A short note.\n", Some("needs_js")),
            "{}",
            &data[..data.len().min(300)]
        );
        let r = load(&shell(&(good.clone() + &data)), Format::Markdown);
        assert!(
            r.content.contains("So they say.") && !r.content.contains("light") && r.warning.is_none(),
            "{}",
            r.content
        );
    }
}
#[test]
fn video_descriptions() {
    let video = |details: &str, data: &str| {
        format!("<html><head><title>- YouTube</title><meta name=description content=\"Enjoy the videos.\"></head><body><script>var ytInitialPlayerResponse = null;</script><script>var ytInitialPlayerResponse = {{\"videoDetails\":{details},\"microformat\":{{\"playerMicroformatRenderer\":{{\"publishDate\":\"2024-05-06T07:00:00-07:00\"}}}}}};var meta = 1;</script><script>var ytInitialData = {data};</script></body></html>")
    };
    let marks = r#"{"playerOverlays":{"playerOverlayRenderer":{"decoratedPlayerBarRenderer":{"decoratedPlayerBarRenderer":{"playerBar":{"multiMarkersPlayerBarRenderer":{"markersMap":[{"key":"A","value":{"chapters":[{"chapterRenderer":{"title":{"simpleText":"The oars"},"timeRangeStartMillis":0}},{"chapterRenderer":{"title":{"simpleText":"The knot"},"timeRangeStartMillis":3725000}}]}}]}}}}}}}"#;
    let v = video(
        r#"{"title":"Rowing & knots","author":"Boat Club","shortDescription":"Short <b>film</b>.\n0 fees\n\nMap: https://a.com/map"}"#,
        marks,
    );
    let r = load(&v, Format::Markdown);
    assert_eq!(r.content, "# Rowing & knots\n\nShort \\<b>film\\</b>.  \n0 fees\n\nMap: https://a.com/map\n\n## Chapters\n\n- 0:00 The oars\n- 1:02:05 The knot\n");
    assert_eq!(
        (r.warning, r.meta.title.as_deref(), r.meta.author.as_deref()),
        (None, Some("Rowing & knots"), Some("Boat Club"))
    );
    assert_eq!(r.meta.published.as_deref(), Some("2024-05-06T07:00:00-07:00"));
    assert_eq!(load(&v, Format::Text).content, "Rowing & knots\n\nShort <b>film</b>.\n0 fees\n\nMap: https://a.com/map\n\nChapters\n\n0:00 The oars\n1:02:05 The knot\n");
    let h = load(&v, Format::Html).content;
    assert!(h.contains("&lt;b>film") || h.contains("&lt;b&gt;film"), "{h}");
    // chapters that the description lists already
    let v = video(r#"{"title":"Rowing","shortDescription":"0:00 The oars\n1:02:05 The knot"}"#, marks);
    assert!(!load(&v, Format::Markdown).content.contains("Chapters"));
    // only the panel beside the video has the text
    let panel = r#"{"engagementPanels":[{"engagementPanelSectionListRenderer":{"content":{"structuredDescriptionContentRenderer":{"items":[{"videoTitleHeaderViewModel":{"videoTitle":{"content":"Rowing"}}},{"videoDescriptionHeaderRenderer":{"channel":{"simpleText":"Boat Club"}}},{"expandableVideoDescriptionBodyRenderer":{"attributedDescriptionBodyText":{"content":"Two oars."}}}]}}}}]}"#;
    let r = load(&video("null", panel), Format::Markdown);
    assert_eq!((r.content.as_str(), r.meta.author.as_deref()), ("# Rowing\n\nTwo oars.\n", Some("Boat Club")));
    // broken off
    let cut =
        shell("<script>var ytInitialPlayerResponse = {\"videoDetails\":{\"title\":\"A\",\"shortDescription\"</script>");
    assert_eq!(load(&cut, Format::Markdown).warning, Some("needs_js"));
    // no description
    assert_eq!(
        load(&video(r#"{"title":"Rowing","shortDescription":""}"#, "{}"), Format::Markdown).warning,
        Some("needs_js")
    );
}
#[test]
fn html_from_data_is_safe() {
    let data = serde_json::json!({"title": "Life on the estuary", "body": format!("<p onclick=x()>{TIDES}</p><script>alert(1)</script><img src=x onerror=alert(1)><iframe src=\"javascript:alert(1)\"></iframe><p><a href=\"javascript:alert(1)\">A link</a> to a place on the north bank of the estuary, &lt;script&gt; and all, with a view of the ferry.</p>")});
    let r = load(
        &shell(&format!(
            "<div data-props=\"{}\"></div>",
            data.to_string().replace('&', "&amp;").replace('"', "&quot;")
        )),
        Format::Html,
    );
    assert!(r.warning.is_none() && r.content.contains("north bank"), "{}", r.content);
    for x in ["javascript:", "onclick", "onerror", "<script", "<iframe"] {
        assert!(!r.content.contains(x), "{x}: {}", r.content);
    }
}
#[test]
fn noscript_ends_an_open_frame() {
    // browsers read noscript as raw text, so the frame inside cannot swallow the page
    let m = md(&page("<noscript><iframe src=\"https://a.com/ns\" height=0 /></noscript><p>The river rose twice in May, and the mill stood still for a week.</p>"));
    assert!(m.contains("the mill stood still") && m.contains("closing paragraph"), "{m}");
}
/// An article between lists of cards, which pull the score of `body` towards the cut-off.
fn crowded(body: &str) -> String {
    let card = |x: &str| format!("<div class=card><a href=/x><h3>{x}</h3><span>5 min read</span></a></div>");
    let cards = ["Ten bridges to see", "The best boats", "Maps for walkers", "Canals and locks"].map(card).concat();
    let cards = format!("<div class=\"related cards\"><h2>Keep reading</h2>{cards}</div>");
    let pad = PAD.repeat(6);
    format!("<html><head><title>Rivers</title></head><body><div><h1>Rivers</h1>{pad}{cards}{cards}{body}{cards}</div><footer><p>© 2026 Rivers.</p></footer></body></html>")
}
#[test]
fn questions_under_headings() {
    let faq = |class: &str, answers: [&str; 3]| {
        let q = ["Is the river safe to swim in?", "Where can I park?", "Can I bring a dog?"];
        let q: String = q
            .iter()
            .zip(answers)
            .map(|(q, a)| format!("<div class=card><h3><button>{q}</button></h3>{a}</div>"))
            .collect();
        md(&crowded(&format!("<div class=\"{class}\"><h2>Questions</h2>{q}</div>")))
    };
    let low = "menu login pagination breadcrumb cart";
    let m = faq(
        low,
        [
            "<p>Yes, from June to September. Check the flags at the bridge first.</p>",
            "<p>There are two car parks by the mill. Both are free.</p>",
            "<p>Dogs are welcome on a lead. They may not enter the water.</p>",
        ],
    );
    for x in [
        "## Questions",
        "### Is the river safe",
        "from June",
        "Where can I park?",
        "two car parks",
        "a dog?",
        "Dogs are",
    ] {
        assert!(m.contains(x), "{x}: {m}");
    }
    assert!(!m.contains("Ten bridges"), "{m}");
    // folded under a question that is kept
    let fold = |x: &str| format!("<section style=\"display:none\"><div><p>{x}</p></div></section>");
    let long = "Swimmers should check the flags at the bridge first, because the current changes after rain, and the lifeguards leave at six in the evening.";
    let a = ["Yes, from June to September. ", "There are two car parks by the mill. ", "Dogs are welcome on a lead. "];
    let a = a.map(|x| fold(&format!("{x}{long}")));
    let m = faq("", [&a[0], &a[1], &a[2]]);
    for x in ["Is the river safe", "from June", "two car parks", "Dogs are"] {
        assert!(m.contains(x), "{x}: {m}");
    }
    // headlines that ask, with a link to the answer
    let more = "<p><a href=/x>Read the whole story here.</a></p>";
    let m = faq(low, [more; 3]);
    assert!(!m.contains("Where can I park?"), "{m}");
}
/// The output at every setting between strict and generous, so that the cut-off passes through all scores of the page.
fn sweep(h: &str) -> Vec<String> {
    let at = |i: i32| {
        extract(h, &Options { format: Format::Text, recall_bias: i as f32 * 0.02, ..Default::default() }).content
    };
    (-35..100).map(at).collect()
}
#[test]
fn lists_are_not_cut_at_the_threshold() {
    let cites = [
        "Gill S. Case of a miller who lost his way. Lancet. 1853.",
        "Smith E, Jones A, et al. The discovery of the source, and its identification. Rivers J. 1952;6(1):295-9.",
        "Kalita J. A matter of end points. 2015.",
        "Minot G, Murphy W. Treatment of flooded mills by a special gate. Nutr Rev. 1978;36(2):50-2.",
        "Dinu M. Effects of a dry month. Results from the valley trial. Front Water. 2019.",
        "Pawlak R, Lester S. The prevalence of low water among boats. Eur J Boats. 2014;68(5):541-8.",
    ];
    let list = cites.map(|c| format!("<li><cite><a href=\"https://doi.org/1\">{c}</a></cite></li>")).concat();
    let mut whole = 0;
    for m in sweep(&crowded(&format!("<h2>Sources</h2><ul>{list}</ul>"))) {
        let n = cites.iter().filter(|c| m.contains(*c)).count();
        assert!(n < 2 || n == 6, "{n}: {m}");
        whole += (n == 6) as u32;
    }
    assert!(whole > 0);
}
#[test]
fn definitions_keep_their_terms() {
    let facts = [("Height", "Mid, waterproof (listed)"), ("Upper", "Leather with a rubber toe cap"), ("Drop", "5 mm")];
    let dl = facts.map(|(t, d)| format!("<div><dt>{t}</dt><dd>{d}</dd></div>")).concat();
    let mut whole = 0;
    for m in sweep(&crowded(&format!("<h2>The boot</h2><dl>{dl}</dl>"))) {
        let n = facts.iter().filter(|x| m.contains(x.0)).count();
        let k = facts.iter().filter(|x| m.contains(x.1)).count();
        assert!(k < 2 || n == 3 && k == 3, "{n} {k}: {m}");
        whole += (n == 3) as u32;
    }
    assert!(whole > 0);
}
#[test]
fn lists_keep_their_label() {
    let list = "<p class=meta-label>What we like</p><ul><li>Roomy where other boots squeeze the foot</li><li>Dry after a day in the wet grass</li></ul>";
    let kept = |m: &String| m.contains("Roomy where") && m.contains("Dry after");
    let all: Vec<String> = sweep(&crowded(&format!("<h2>The boot</h2>{list}"))).into_iter().filter(kept).collect();
    assert!(!all.is_empty() && all.iter().all(|m| m.contains("What we like")), "{}", all[0]);
}
#[test]
fn captions_beside_tables() {
    let table = "<table><tr><th>Month</th><th>Flow</th></tr><tr><td>May</td><td>12</td></tr><tr><td>June</td><td>9</td></tr></table>";
    let c = "Flow by month, measured at the old mill.";
    let m = |extra: &str| {
        strict(&format!("<title>Rivers</title><main><h1>Rivers</h1>{0}<div class=\"tags card\"><p>Table 1</p><div>{table}</div><div class=\"tags credit\"><p>{c}</p>{extra}</div></div>{0}</main>", PAD.repeat(2)))
    };
    let x = m("");
    assert!(x.contains("Table 1\n\n| Month | Flow |") && x.contains(c), "{x}");
    let x = m("<button>Copy the table</button>");
    assert!(x.contains(c) && !x.contains("Copy the table"), "{x}");
}
#[test]
fn captions_of_videos() {
    let m = doc("<figure><video src=/a.webm controls></video><figcaption class=\"credit share\">The press at work in the old mill</figcaption></figure>");
    assert!(m.contains("The press at work in the old mill"), "{m}");
}
#[test]
fn numbered_ids_are_not_keywords() {
    // MediaWiki numbers its sections in base 64, and this number looks like a biography
    let m = doc(&format!("<section id=mwBio><h2>The mill</h2><figure><a href=/f><img src=/river.jpg width=600></a><figcaption class=\"credit share related promo cookie\">The mill in 1961, before the new road opened</figcaption></figure>{PAD}</section>"));
    assert!(m.contains("river.jpg") && m.contains("The mill in 1961"), "{m}");
}
#[test]
fn accordions_marked_by_role() {
    let qa = [
        (
            "Which permit is best for a small boat?",
            "There is no single best permit. It depends on the season, the lock and the length of the boat.",
        ),
        (
            "Can I change the permit later?",
            "Yes, once a year. A change applies to later trips and not to those already booked.",
        ),
        (
            "What happens when the lock is closed?",
            "The permit is extended by the days lost. You do not have to ask for this.",
        ),
        (
            "Do guests need a permit too?",
            "No. A permit covers the boat and everyone on board, as long as the owner is there.",
        ),
    ];
    let faq = |keyword: &str, answers: bool| {
        // the open item has a class of its own
        let item = |(i, (q, a)): (usize, &(&str, &str))| {
            let (on, a) = (if i == 0 { " active" } else { "" }, if answers { a } else { "Read more" });
            format!("<div class=\"card{on}\"><div class=card-header role=heading aria-level=3><a href=#c{i} role=button>{q}</a></div><div id=c{i} class=collapse role=region><p>{a}</p></div></div>")
        };
        let items: String = qa.iter().enumerate().map(item).collect();
        md(&crowded(&format!("<div class=\"login pagination cart\"><h2>Questions</h2>{items}</div>")).replacen(
            "<div>",
            &format!("<div class=\"{keyword}\">"),
            1,
        ))
    };
    // a keyword around the whole article is no reason to drop the group
    for keyword in ["", "related-article"] {
        let m = faq(keyword, true);
        for (q, a) in qa {
            assert!(m.contains(q) && m.contains(a), "{keyword} {q}: {m}");
        }
        assert!(m.contains("## Questions") && !m.contains("Ten bridges"), "{m}");
    }
    assert!(!faq("", false).contains("Can I change"));
}
#[test]
fn kept_answers_keep_their_questions() {
    let qa = [
        ("How do I ask for a longer lease?", "Write to the harbour office before the end of March, name the berth and the length of the boat, and say why you need more time than the usual two years."),
        ("What if the office refuses?", "The office has to give its reasons in writing, and you can answer them within a month, after which the harbour board decides at its next open meeting."),
        ("Should I ask when I like the first offer?", "It does no harm, because an offer is rarely withdrawn, and many tenants were given a lower rent or a better berth simply because they asked for one."),
    ];
    let items = qa
        .map(|(q, a)| format!("<div class=item><div class=\"login cart pagination\">{q}</div><p>{a}</p></div>"))
        .concat();
    let all: Vec<String> = sweep(&crowded(&format!("<h2>Questions</h2>{items}")))
        .into_iter()
        .filter(|m| qa.iter().all(|x| m.contains(x.1)))
        .collect();
    assert!(!all.is_empty());
    for m in all {
        assert!(qa.iter().all(|x| m.contains(x.0)), "{m}");
    }
}
#[test]
fn definitions_never_lose_only_the_term() {
    let facts = [
        ("Sensor", "A stacked sensor with 24 million pixels, read out twice as fast as before"),
        ("Screen", "Three inches, tilts up and down, and answers to touch"),
        ("Weight", "About 380 grams with the battery and one card"),
    ];
    let dl = facts
        .map(|(t, d)| {
            format!("<div><dt class=\"menu-label login cart\"><span>{t}</span></dt><dd><p>{d}</p></dd></div>")
        })
        .concat();
    let mut n = 0;
    for m in sweep(&crowded(&format!("<h2>The camera</h2><dl>{dl}</dl>"))) {
        for (t, d) in facts {
            assert!(!m.contains(d) || m.contains(t), "{t}: {m}");
            n += m.contains(d) as u32;
        }
    }
    assert!(n > 0);
}
#[test]
fn headings_that_hold_their_date() {
    let post = |h: &str, t: &str| {
        format!("<li><article><header><h3><span>{h}</span><div><div class=sr-only>{t} GMT 9 May</div><div aria-hidden=true>{t} 9 May</div></div></h3></header>{PAD}</article></li>")
    };
    let m = doc(&format!(
        "<h2>Live</h2><ol>{}{}</ol>",
        post("The river has passed its peak", "21:37"),
        post("Two bridges closed", "21:08")
    ));
    assert!(m.contains("The river has passed its peak") && m.contains("Two bridges closed"), "{m}");
}
#[test]
fn a_second_copy_of_the_text_is_dropped() {
    let p: Vec<String> = ["April", "May", "June", "July", "August", "September"]
        .iter()
        .map(|m| format!("<p>In {m} the committee measured the river at every bridge, compared the results with those of the year before, and published both of them in the town hall for anyone to read.</p>"))
        .collect();
    let text = p.concat();
    let count = |m: &str, x: &str| m.matches(x).count();
    // one copy for phones and one for wide screens
    let m = doc(&format!("<div class=\"lg:hidden\"><h2>Transcript</h2><div>{text}</div></div><div class=\"hidden lg:block\"><div>{text}</div></div><p>The next report follows in spring, when the measurements of the winter are complete.</p>"));
    assert!(count(&m, "In April") == 1 && count(&m, "In September") == 1 && m.contains("next report"), "{m}");
    // a refrain, a short quotation and a text that repeats one sentence are left alone
    let m = doc(&format!("<div>{text}{text}</div>"));
    assert_eq!(count(&m, "In May"), 2, "{m}");
    let m = doc(&format!("<div>{text}</div><blockquote>{}{}</blockquote>{PAD}", p[1], p[2]));
    assert_eq!(count(&m, "In May"), 2, "{m}");
    let same = |n: usize| format!("<div>{}</div>", p[0].repeat(n));
    let m = doc(&format!("{}{}", same(6), same(6)));
    assert_eq!(count(&m, "In April"), 12, "{m}");
}
