# Folio 1.0 release candidate

Folio 1.0 is an offline Markdown reader and library for Apple Silicon Macs. The release target is macOS 13 or later. This release was built and verified on Apple Silicon macOS 27.2.1.

## What’s in 1.0

- Open a folder or create a library. Import Markdown, folders, and supported X Article Exporter ZIPs. Folio copies imported bundles with their local assets into the vault's `Library/` folder.
- Read Markdown with adjustable typography and themes, local image zoom, code copying, an outline, find, and focus mode. Folio restores your reading position independently of completion.
- Organize articles with nested topics, tags, collections, favorites, and ordered series. Search locally with **⌘ K**. The open library tracks external file edits.
- Open **Library maintenance** from the toolbar to export or restore metadata or rebuild search.

## Back up a library

Keep a separate backup of the original Markdown and assets in your vault. **Export backup** captures a consistent snapshot of Folio's topics, tags, collections, series, reading state and favorites. It writes a versioned JSON file with a vault manifest and relative file references. Place that file somewhere you back up regularly.

To restore, open the vault and let its initial scan finish. Choose **Library maintenance → Preview backup** and review the matched and unmatched counts. Folio can match the original vault's article IDs or match articles by relative path and content hash, unique content hash, or a unique source ID. Unmatched articles are skipped. If the live metadata changed after preview, preview again.

The default restore policy retains current values and fills missing metadata. **Use saved reading state, topic, and series part** allows a saved value to replace the corresponding value on a matched article. Both policies merge tags and membership. Existing collection order stays in place, and new members are appended in saved order. An empty collection gets the saved order. Restore preserves source files and does not install files from a backup.

**Rebuild search** stages a replacement before publishing it. An interrupted staging run leaves the existing search table available, and organizer and reading-state records stay attached to their article IDs.

## Build a local installer

Install the Apple Command Line Tools, stable Rust, and Node 22.12 or later. Run these commands on an Apple Silicon Mac.

```sh
npm ci
APPLE_SIGNING_IDENTITY=- npm run tauri build -- --ci --bundles app,dmg
hdiutil verify src-tauri/target/release/bundle/dmg/Folio_1.0.0_aarch64.dmg
codesign --verify --deep --strict src-tauri/target/release/bundle/macos/Folio.app
```

Mount the disk image and copy **Folio.app** to a location you control. The local build uses an ad-hoc signature. A public installer needs Developer ID signing and notarization through the release account. [Tauri macOS distribution documentation](https://v2.tauri.app/distribute/sign/macos/)

## Release verification

- The optimized native tests replay synthetic single and bulk ZIP imports, verify duplicate handling and exact Markdown and image bytes, and exercise live macOS filesystem events. The reader test reopens a fresh registry and reader session and checks that the reading position, favorite, series part, and original source bytes survive.
- The local DMG passed `hdiutil verify`. A separate ad-hoc signed QA copy of the same release, built with its own app identifier, launched under a sandbox profile denying outbound connections, opened an existing fixture vault through the native folder picker, and displayed the indexed Markdown. The WKWebView fixture test separately verifies offline frontend workflows for search, reading, backup preview, and rebuild.

## Remaining V1 checks

- Run the installed exporter's original single-article, regular-post, image-only-post, and mixed bulk ZIPs through Folio. The current suite covers synthetic ZIPs and an already-extracted nine-post exporter batch.
- On the packaged app, verify ZIP and folder import through the file picker and drag-and-drop, backup and recovery, and settings, series, and reading position after a full quit and relaunch. Complete the keyboard-only and VoiceOver workflows on the packaged app.
- Measure packaged startup, WebView memory, scrolling, and keystroke-to-visible search using the procedure in the performance report and the targets in the PRD.
- Sign the public installer with Developer ID, notarize it, and validate the distributed artifact. The local DMG uses an ad-hoc signature.

## Known limits

- One vault is active at a time.
- Remote images stay disabled. PDF, EPUB, annotations and cloud sync are outside the V1 feature set.

[Performance report](performance.md)
