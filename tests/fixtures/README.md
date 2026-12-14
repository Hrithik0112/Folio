# Import fixtures

Run `python3 tests/fixtures/generate.py` from the repository root. This writes synthetic, reproducible fixtures under the ignored `generated/` directory.

Then run `cargo test --manifest-path src-tauri/Cargo.toml checks_phase_zero_exporter_fixtures -- --ignored` to exercise the corpus through the importer. To check an extracted exporter batch with one or more images per document, set `FOLIO_EXTRACTED_EXPORT` to its path and run the ignored `checks_extracted_exporter_batch` test.

| Fixture | Expected result |
| --- | --- |
| `single-article.zip` | One article with an X source ID, one local image, a table, a fenced code block, and two distinct outline anchors for repeated headings. |
| `single-post.zip` | One text-only post with a status URL and no cover. |
| `image-only-post.zip` | One post with both local images in source order and the first image as cover. |
| `mixed-bulk.zip` | Three documents with independent relative image paths. Skip the report as an import candidate. Series parts sort as 7, 9, 10 after confirmation and show one gap. |
| `asset-paths.zip` | One `.markdown` document. Decode the nested Unicode filename, show placeholders for missing and remote images, and skip the sidecar as an import candidate. |
| `same-post-alternate-url.zip` | After the single article, detect the same source ID across article/status URLs and X/Twitter hosts, even though the content differs. |
| `hash-original.zip` and `hash-renamed.zip` | Import the original, then detect the renamed document by content hash. Both files have identical Markdown bytes and omit source metadata. |
| `corrupt.zip` | Report a failed import with no completed bundle. |

Release checks also cover invalid paths, unsupported archive entry types, extraction limits, malformed metadata, and unusable media. The importer and reader assertions belong to the phases implementing those features.

Keep archives captured from live posts in the ignored `local/` directory. Collect an original single-article ZIP, regular-post ZIP, image-only-post ZIP, and a mixed bulk ZIP. Record the exporter version, original filename, and expected Markdown and asset counts alongside the local files.
