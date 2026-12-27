# Third-party notices

The model in `crates/pagemarrow/model/pagemarrow.bin` was trained on these datasets. Neither is included in this repository.

- [Web Content Extraction Benchmark (WCXB)](https://github.com/Murrough-Foley/web-content-extraction-benchmark), development split, by Murrough Foley, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Rows with cut-off or empty labels were left out.
- [WebMainBench](https://github.com/opendatalab/WebMainBench), Apache License 2.0. Annotator markers were removed.

Dependencies keep their own licences, which `cargo deny check licenses` verifies for Rust crates.

The optional browser fallback is distributed as a separate executable and communicates with pagemarrow over the Chrome DevTools Protocol:

- [Lightpanda 1.0.11](https://github.com/lightpanda-io/browser/tree/1.0.11), installed for supported platforms by `@lightpanda/browser`, [GNU Affero General Public License v3.0](https://github.com/lightpanda-io/browser/blob/1.0.11/LICENSE). The executable is unmodified; corresponding source is available from the linked tag.
- [`@lightpanda/browser` 2.0.6](https://github.com/lightpanda-io/node-packages/tree/main/packages/browser), Apache License 2.0.
- [`ws` 8.23.4](https://github.com/websockets/ws/tree/8.23.4), MIT License.
