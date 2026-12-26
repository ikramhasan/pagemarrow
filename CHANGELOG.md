# Changelog

Follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org).

## [Unreleased]

### Added

- Main-content extraction to Markdown, HTML and text, with metadata and warnings for bot checks and empty shells.
- Rust library, `pagemarrow` command, Python and Node.js bindings.
- Benchmark harness, training scripts and a local test site.
- Text of client-rendered pages from the data they carry, such as YouTube descriptions.
- Test site: PDFs, open APIs for PubMed, PMC and Stack Exchange, retries, and a list of 3,850 live links to check against.
- CI compares extraction quality before and after each change; a weekly run tries a sample of live links.

### Fixed

- Headings made only of a link or button came out empty.
- Lost captions, folded answers, announced lists and paragraphs; line numbers in source listings; half-converted citations.
- Bot checks and empty shells that were returned without a warning.
