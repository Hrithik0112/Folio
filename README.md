# Folio

Folio is an offline-first macOS reader for Markdown articles and their local assets.

- [Product requirements](docs/PRD.md)
- [Phase 0 decisions and reader wireframes](docs/phase-0.md)
- [X Article Exporter format](docs/import-format.md)
- [Import fixture corpus](tests/fixtures/README.md)

## Run locally on macOS

Install Apple’s Command Line Tools, current stable Rust including `rustfmt` and `clippy`, and Node 22.12 or later. Then run:

```sh
npm ci
npm run tauri dev
```

Use the native picker to open a Markdown folder or create an empty one. Folio saves the active library in Application Support and indexes Markdown in the background. In the library toolbar, use **Import** to choose Markdown files, folders, or ZIPs and select a duplicate policy. Dropping files onto Folio uses the default **Skip it** policy. Imports are stored in the active vault’s `Library/` folder. Use **Rescan folder** after editing the vault externally.

```sh
npm run lint
npm run format:check
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```
