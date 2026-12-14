# X Article Exporter format

Checked against the local exporter source, manifest version 0.2.1, and an extracted batch of nine X posts. The extracted batch verifies the folder layout and relative assets. The original ZIP files are still needed for end-to-end validation.

## ZIP layout

A single successful export writes one Markdown file and its relative assets at the ZIP root. A bulk export places each document and its assets in a separate folder. Select document roots by discovering Markdown files and resolving references relative to each document. The ZIP filename and top-level directory name are descriptive.

```text
single.zip
  article-name.md
  images/image-001.png
  missing-images.txt           (optional, alongside its Markdown)

bulk.zip
  first-article/
    first-article.md
    images/image-001.jpg
  second-article/
    second-article.md
  export-report.txt            (optional, at archive root)
```

Markdown-only bulk exports use the same per-document layout without local image files. Report files may inform diagnostics. They do not define article boundaries or invalidate otherwise complete articles.

## Metadata and assets

Current exports start with a level-one title, an `Author:` line, and a `Source:` URL. The exporter escapes Markdown punctuation in title and author fields. For example, render `@example\_author` as `@example_author`. A cover image may come before the body. Keep each document’s relative paths and bytes when copying it.

The exporter accepts HTTPS X and Twitter URLs with `/<user>/status/<id>` and `/<user>/article/<id>` paths. Use the ID string as the shared X post identity, regardless of the supported URL form or host alias. Preserve the original source URL for the user.

Local image references commonly start with `./images/`. References may also use nested directories, spaces, or URL-encoded names. Resolve them inside the authorized root. On failed image downloads, the exporter leaves a remote URL in Markdown and writes `missing-images.txt`. The offline reader shows a placeholder for unavailable images.

Valid YAML frontmatter may add metadata, following the PRD. The current exporter emits the heading and labeled fields described above.

## Import behavior

Folio accepts single-volume ZIPs with stored or deflated entries and a conventional central directory. The importer checks archive and streamed file limits before publishing any document from a ZIP. Relative paths are retained for copied documents and their local references. Unavailable references are reported with the import result.

Duplicate matches use the source post ID or SHA-256 of the original Markdown bytes. **Update imported copy** keeps the existing article ID and reading state, and leaves the previous bundle on disk as a recovery copy. Folio excludes that previous bundle from the library. **Keep both** creates a new article ID.

The importer passed the generated Phase 0 ZIP corpus and a folder import of the nine extracted exporter posts with local thumbnails. Validation with original ZIP files from the installed extension is deferred.
