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
