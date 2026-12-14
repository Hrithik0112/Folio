# Folio 1.0 native performance

Measured on a MacBookPro18,3 with Apple M1 Pro, arm64, and macOS 27.2.1 (26B131). The probe uses the optimized Rust build with the same custom-protocol feature as the macOS app. The synthetic libraries contain 1,000 or 10,000 Markdown documents across 40 folders, with an image reference in every tenth document. The query `replication` matches every document and returns the first ranked page, including snippets.

The initial index starts with a fresh SQLite database. Files are generated immediately before indexing, so the operating system may cache their contents. Subsequent operations are warm and run 20 times per library. Distinct article opens use 20 different documents. The table reports milliseconds.

| Operation | 1,000 p50 | 1,000 p95 | 10,000 p50 | 10,000 p95 |
| --- | ---: | ---: | ---: | ---: |
| Reopen registry and active vault database | 0.28 | 0.34 | 0.31 | 0.34 |
| Ranked search with snippets | 1.75 | 1.80 | 8.76 | 8.82 |
| First library page | 1.06 | 1.11 | 10.46 | 10.69 |
| Reopen the same article in Rust | 0.12 | 0.15 | 0.25 | 0.28 |
| Open distinct articles in Rust | 0.12 | 0.13 | 0.15 | 0.17 |

| Reconciliation | 1,000 documents | 10,000 documents |
| --- | ---: | ---: |
| Initial index | 288 ms | 3,588 ms |
| Rescan of unchanged documents | 26 ms | 249 ms |

Before limiting snippet generation to the requested page, the broad query at 10,000 documents measured 159.23 ms p95. The revised query measured 8.82 ms p95, within the 50 ms Rust query target.

The optimized test process peaked at 17.9 MiB RSS according to macOS `/usr/bin/time -l` while running both corpora. This measurement covers the Rust test process. Packaged-app cold startup, WebView memory, scroll frame rate, and time from a keystroke to visible results still need measurement. Native article timings exclude WebView layout and full-resolution image decode.

```sh
npm run build
cargo test --locked --release --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml \
  profile_release_libraries -- --ignored --nocapture
```
