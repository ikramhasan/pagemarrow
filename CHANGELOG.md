# Changelog

Follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org).

## [Unreleased]

### Added

- Main-content extraction to Markdown, HTML and text, with metadata and warnings for bot checks and empty shells.
- Rust library, `pagemarrow` command, Python and Node.js bindings.
- Benchmark harness, training scripts and a local test site.
- Text of client-rendered pages from the data they carry, such as YouTube descriptions.
- Test site: PDFs, open APIs for PubMed, PMC and Stack Exchange, retries, and a list of 6,400 live links to check against.
- Test site: results of TinyFish and Tavily beside ours, with your own API keys.
- CI compares extraction quality before and after each change; a weekly run tries a sample of live links.

### Fixed

- Headings made only of a link or button came out empty.
- Lost captions, folded answers, announced lists and paragraphs; line numbers in source listings; half-converted citations.
- Bot checks and empty shells that were returned without a warning.
- Lost question-and-answer sections, terms of definitions, parts of lists, and captions of tables and videos; a self-closed frame inside `noscript` that swallowed the page; text printed twice when a page holds a copy for phones.
- Test site: links that never finished when a server closed HTTP/2 without a word, HTTP/2 resets, pages that redirect to themselves over HTTP/2, spaces copied along with a link, and saved copies of "page not found" pages.
