# Folio

Folio is an offline-first macOS reader for Markdown articles and their local assets.

- [Product requirements](docs/PRD.md)
- [Phase 0 decisions and reader wireframes](docs/phase-0.md)
- [X Article Exporter format](docs/import-format.md)
- [Import fixture corpus](tests/fixtures/README.md)
- [V1 release and backup guide](docs/v1-release.md)
- [Performance report](docs/performance.md)

## Run locally on macOS

Install Apple’s Command Line Tools, current stable Rust including `rustfmt` and `clippy`, and Node 22.12 or later. Then run:

```sh
npm ci
npm run tauri dev
```

Use the native picker to open a Markdown folder or create an empty one. Folio saves the active library in Application Support and indexes Markdown in the background. In the library toolbar, use **Import** to choose Markdown files, folders, or ZIPs and select a duplicate policy. Dropping files onto Folio uses the default **Skip it** policy. Imports are stored in the active vault’s `Library/` folder. Folio watches the open vault for changes. Use **Rescan folder** to reconcile it manually.

Select an article to read it. Use **Aa** for typography, **⌘ F** to find text, and **⌘ ⇧ F** for focus mode. Click an inline image to zoom or pan. Folio saves your reading position, and **Mark read** records completion.

Use **⌘ K** to search the library. For example, `autoscaling tag:aws status:reading` combines full-text search with tag and reading-status filters. Use **Organize library** to manage topics, tags, collections and series, or **Organize article** in the reader to assign them. **⌘ D** toggles the selected article’s favorite status.

Select text and choose **Add highlight**, or press **⌘ ⇧ H** with the text selected. Choose a color and optionally add a note. Open **Article highlights** in the reader or **Highlights and notes** in the library toolbar to search, edit, jump to a passage, or export the matching highlights as Markdown. If the file changes and Folio cannot locate a passage confidently, the highlight and note remain in the list.

Folio stores annotations in the local vault database without changing the Markdown. Metadata backup version 2 includes annotations and Folio can still restore version 1 backups. Restoring adds missing highlights and keeps existing highlights with the same ID.

```sh
npm run lint
npm run format:check
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

The WKWebView smoke test exercises search, organization, annotations, and a long, image-heavy article with fixture native commands. Build the frontend before running it.

```sh
npm run build
swiftc tests/reader-wk-smoke.swift -o /tmp/folio-reader-wk-smoke
/tmp/folio-reader-wk-smoke dist tests/reader-wk-fixture.js
```
