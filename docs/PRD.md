# Folio — Product Requirements Document

- **Version:** 1.0 (proposed)
- **Date:** 14 December 2026
- **Platform:** macOS, Apple Silicon first
- **Product type:** Local-first desktop reading and knowledge library
- **Status:** Ready for implementation planning
- **Working name:** Folio (name availability not checked)

---

## 1. Executive summary

Folio is a lightweight, offline-first desktop application for collecting, organizing, reading and revisiting technical knowledge stored as Markdown files and local assets. Its initial content source is the existing X Article Exporter Chrome extension, which exports regular posts and long-form articles as Markdown with images in ZIP archives. Folio also accepts ordinary Markdown files and folders, independent of the extension.

Unlike a general-purpose note editor, Folio is optimized for reading. The application combines the portable file model of Obsidian, the typography and focus of a dedicated reader, and the rapid navigation of a keyboard-first desktop productivity application. Its key differentiator is structured learning through topics, tags, ordered article series, reading state and, later, annotations and review.

**Product promise:** Open the app, find the next interesting thing to read, and start reading without configuration, internet access or friction.

## 2. Problem statement

Technical readers save a growing number of useful X posts, articles, engineering blogs and diagrams. After downloading them, they are often left with disconnected Markdown files, images and archives in Finder. Finding a particular concept, remembering reading progress, following a multi-part series and revisiting useful diagrams become progressively harder.

General-purpose editors can display these files, but their primary workflows are writing, linking notes and managing plugins. Folio focuses on the narrower workflow of consuming and retaining saved knowledge.

### 2.1 Primary use cases

- Import a ZIP downloaded by X Article Exporter and immediately read its Markdown and local diagrams.
- Organize technical content into domains such as AWS, system design, frontend and AI.
- Follow a numbered series, identify missing entries and resume at the next unread article.
- Search a local library by article text, title, author, tag or collection.
- Read comfortably using custom fonts, spacing, themes and distraction-free mode.
- Reopen an article at the last reading position and eventually save highlights or personal notes.

### 2.2 Target audience

Primary: software engineers, technical learners and researchers who collect Markdown articles or image-based educational posts. Initial design persona: an individual using an Apple Silicon Mac and the existing exporter extension.

Secondary: anyone who maintains a local Markdown knowledge library and wants a dedicated reader without a cloud account.

## 3. Goals, non-goals and release definitions

### 3.1 Goals

1. Make exported Markdown and its local images immediately usable without manual conversion.
2. Provide a visually refined, comfortable technical reading experience.
3. Keep source files user-owned, portable and accessible in Finder.
4. Maintain responsiveness for libraries of thousands of articles.
5. Make organization, discovery and learning progress intuitive.
6. Operate without accounts, internet access or required paid services.

### 3.2 Non-goals for V1

- Full Obsidian-compatible editing, plugin runtime, Canvas or backlinks graph.
- Cloud synchronization, accounts, collaboration and mobile clients.
- Web crawling, X authentication or reimplementing the working Chrome extension.
- PDF/EPUB reading, video downloading or a general-purpose file manager.
- Automatic modification of user-owned Markdown files during reading.

AI implementation is out of scope for Folio, including future releases.

### 3.3 Release scope

| Priority | Release | Scope |
|---|---|---|
| P0 | V1 | Vault, ZIP/Markdown imports, library, reader, local images, themes and fonts, basic organization, series, search, favorites, reading state, shortcuts, safe packaging |
| P1 | V1.x | Highlights and notes, smart collections, richer rendering, watched import folder, richer library management, analytics |
| P2 | Later | Native Messaging, multiple active vaults, review, PDF/EPUB, MCP integration |

P0 is the minimum complete product, not a throwaway prototype. P1/P2 must not delay release. V1 supports one active vault at a time; the user can switch to a different vault. No background indexing of multiple vaults is required.

## 4. Core user journeys

### 4.1 First launch

1. User launches Folio without creating an account.
2. App offers **Create a library** or **Open an existing folder**.
3. User selects a location using a native folder picker.
4. App opens the library shell immediately, indexes Markdown in the background and displays progress.
5. User can import an exporter ZIP or select an indexed article.
6. Empty state explains supported inputs and offers an import action.

### 4.2 Daily capture and reading

1. User exports an X article or image-based post using X Article Exporter.
2. User drags the ZIP onto Folio or selects Import.
3. Folio validates the archive, discovers article roots, copies each document with its assets intact and indexes it.
4. The article appears in Inbox with title, author, thumbnail (when present) and reading estimate.
5. User opens the article, adjusts typography, and optionally assigns topic, tags or a collection.
6. User closes Folio; next launch restores the selected article and reading position.

### 4.3 Ordered learning series

1. User imports posts titled `AWS Essentials - #7`, `#9`, and `#10`.
2. Folio suggests a shared series and part numbers, subject to confirmation.
3. Series view sorts numerically, marks part 8 as a gap within the observed range, and offers Next unread.
4. User can attach their own supplementary part 8, explicitly identifying it as supplemental rather than an original source post.
5. Progress reflects completed known articles and separately reports missing numbered parts.

### 4.4 Search and revisit

User presses `⌘ K`, searches for `auto scaling tag:aws`, navigates results with the keyboard and opens the selected article. In P1, the same search can find highlights and notes.

## 5. Information architecture and UX

### 5.1 Main application shell

A native-feeling window with a three-pane layout and optional fourth pane:

| Area | Contents | Behavior |
|---|---|---|
| Left navigation | Inbox, All articles, Reading, Completed, Favorites, topics, tags, collections, series, settings | Collapsible; resizable; counts update after mutations |
| Middle article list | Title, author, thumbnail, reading state, date, reading time | Virtualized, searchable/filterable, sortable; preserves selection |
| Main reader | Article title, metadata, outline access, rendered Markdown, progress | Adjustable column width; scroll restoration; focus mode |
| Right inspector (P1) | Outline, highlights, notes, related content | Collapsible; outline can also be a P0 popover |

Default window target: 1280 × 800, responsive down to approximately 900 × 600 with automatic pane collapse. Persist pane widths and sidebar visibility. Support macOS full-screen, native menu actions, system appearance and standard window controls. Focus mode hides navigation and list without losing reading state.

### 5.2 Design system

- Native system sans-serif for navigation; independent reading and monospace font families.
- Neutral surfaces, restrained accent color, clear selection states, subtle separators; avoid gratuitous blur and animations.
- Light, Dark, Sepia, OLED and System theme modes. System follows macOS appearance. Reader can override shell theme.
- Consistent spacing, type hierarchy, keyboard focus, meaningful empty states and unobtrusive error feedback.
- Reading controls live in an `Aa` popover with live preview; restore defaults in one action.
- Settings sections: General, Library, Appearance, Reading, Keyboard, Storage/Backup, About.

### 5.3 Reading typography defaults

| Control | Proposed default / range |
|---|---|
| Body font | Source Serif 4 or system Georgia |
| Other font choices | Literata, Lora, Newsreader, Inter, IBM Plex Sans, Atkinson Hyperlegible, system fonts |
| Code font | JetBrains Mono or system monospace |
| Font size | 19 px; 14–30 px |
| Line height | 1.7; 1.2–2.2 |
| Reading width | 72ch; narrow/comfortable/wide/custom |
| Paragraph spacing | Adjustable, default approximately 1em |
| Alignment | Left by default, optional justification |

Bundle only fonts with verified redistribution licenses; use native system fonts by name, never redistribute Apple's proprietary font files. Load optional fonts only when selected. Maintain legible contrast in each theme, including code syntax themes and selected text.

## 6. Functional requirements and acceptance criteria

Requirements use stable IDs for tracking. P0 acceptance criteria are release gates unless explicitly marked as stretch targets.

### 6.1 Vault and persistence

| ID | Priority | Requirement | Acceptance criteria |
|---|---|---|---|
| VLT-01 | P0 | Create/open vault | A user-selected readable folder opens without network access; existing Markdown is discovered recursively; empty vault works. |
| VLT-02 | P0 | Non-destructive indexing | Opening an existing vault does not rewrite, rename or relocate its files. Hidden application directories are excluded. |
| VLT-03 | P0 | Vault lifecycle | Last selected vault restores; missing or inaccessible vault presents a relink action without deleting metadata. |
| VLT-04 | P0 | Incremental index | New, modified, renamed and removed files reconcile against the index; unchanged files are not reparsed. Startup reconciliation covers missed watcher events. |
| VLT-05 | P0 | Recoverability | User can rebuild search/index without erasing tags, reading progress or collection membership; backup and restore work across app restarts. |
| VLT-06 | P1 | Managed file operations | Rename, move, archive and trash are explicit, confirmed operations; relative assets remain usable; no silent destructive action. |

### 6.2 Import engine

| ID | Priority | Requirement | Acceptance criteria |
|---|---|---|---|
| IMP-01 | P0 | Input support | Native picker and drag/drop accept `.md`, `.markdown`, folders and ZIP archives. Multiple selected inputs are queued. |
| IMP-02 | P0 | Exporter compatibility | Single-article and bulk ZIP layouts from the working extension are accepted, including both article and tweet exports. Each Markdown file is associated with its relative assets. |
| IMP-03 | P0 | Metadata | Parse YAML frontmatter if valid; otherwise infer title from first heading/filename, author and source from exported metadata, and cover from first usable local image. Missing metadata does not block import. |
| IMP-04 | P0 | Deduplication | Normalize supported X status/article links to a shared post ID; detect duplicates via source ID or content hash; default skip, with explicit keep-copy/update choices. |
| IMP-05 | P0 | Progress and errors | Display queued/importing/completed/skipped/failed counts, item-level errors and retry. Cancellation cleans temporary files and does not remove successful items. |
| IMP-06 | P0 | Atomic staging | Validate and extract to a temporary directory, then move completed document bundles into `Library/` in the active vault. Interrupted operations are recoverable and incomplete bundles are not indexed as successful. |
| IMP-07 | P0 | Safe archive processing | Reject path traversal, absolute paths, symlinks, unsupported entries and resource-limit violations. Never extract outside staging. |
| IMP-10 | P0 | Read-only vaults | A readable vault remains available for indexing and reading. If Folio cannot create or write to its `Library/` import destination because of permissions, stop the import and prompt the user to choose a writable vault. |
| IMP-08 | P1 | Watched inbox | Optional user-approved folder monitors stable completed downloads, ignores partial Chrome downloads and deduplicates retries. |
| IMP-09 | P2 | Browser integration | Native Messaging receives a versioned import request from the registered extension, acknowledges job ID and reports completion/failure. |

Initial conservative, configurable import limits: 512 MiB compressed ZIP, 2 GiB cumulative uncompressed data, 10,000 entries, 100 MiB per asset, 20 MiB per Markdown file. Enforce actual streamed bytes, not just archive headers. No recursive nested archive extraction in V1. These limits are proposed defaults and must be tested on representative archives.

For individual Markdown imports, copy only safely resolved referenced local files under the selected document root; import-folder mode can preserve the folder hierarchy. Warn about missing or outside-root assets rather than copying arbitrary files. Keep original Markdown bytes unless an explicit managed update is requested.

### 6.3 Library

| ID | Priority | Requirement | Acceptance criteria |
|---|---|---|---|
| LIB-01 | P0 | Library views | All, Inbox, Reading, Completed and Favorites are available with consistent counts; opening alone does not mark content read. |
| LIB-02 | P0 | Article cards/list rows | Display title, author when known, reading estimate, state, thumbnail if available; fallback is clean and deterministic. |
| LIB-03 | P0 | Sorting/filtering | Sort by title, imported date, modified date, last opened and series position; combine status and tag filters. |
| LIB-04 | P0 | Article actions | Favorite/unfavorite, mark unread/reading/completed, assign metadata, reveal in Finder and open original source URL safely. |
| LIB-05 | P1 | Bulk actions and views | Multi-select, bulk tag, move collection, grid view and reversible archive/trash. |
| LIB-06 | P1 | Smart collections | User-saved filter expressions update automatically as articles or metadata change. |

### 6.4 Reader

| ID | Priority | Requirement | Acceptance criteria |
|---|---|---|---|
| RDR-01 | P0 | Markdown rendering | GFM headings, paragraphs, links, lists, tables, blockquotes, task lists and fenced code render correctly using fixtures and real exporter samples. |
| RDR-02 | P0 | Local images | Relative paths, nested folders, spaces and percent-encoded filenames resolve safely; inline order preserved; absent images display a placeholder. No network required. |
| RDR-03 | P0 | Image viewer | Clicking an image opens a zoomable viewer with fit/original size, pan, Escape close and keyboard-accessible controls. |
| RDR-04 | P0 | Typography | Font family, font size, line height, width, paragraph spacing and theme update immediately and persist across relaunch. |
| RDR-05 | P0 | Code and tables | Fenced code has highlighting for common languages, copy button and horizontal scrolling or wrap toggle; wide tables scroll without breaking the reader width. |
| RDR-06 | P0 | Outline | Headings form a clickable outline with stable anchors, including duplicate headings. Active heading is indicated where practical. |
| RDR-07 | P0 | Reading state | Store current progress and a text/heading anchor plus offset; restore on reopen even after changing typography. Explicit mark read is available. |
| RDR-08 | P0 | Focus mode | Toggle full reader without losing scroll position; exit using Escape or shortcut. |
| RDR-09 | P0 | Find within article | `⌘ F` finds text matches, highlights them and navigates next/previous; search UI is keyboard accessible. |
| RDR-10 | P1 | Advanced rendering | Add math, Mermaid, footnotes, safe SVG display and wiki links; unsupported content has readable fallback. |
| RDR-11 | P1 | Speech and preferences | Optional macOS text-to-speech; per-article appearance override and customizable defaults. |

Reading state semantics: `unread`, `reading`, `completed`. Start reading on meaningful reader interaction; completion is explicit in V1, with an optional prompt near the end. Scroll percent is an estimate, not proof of comprehension. Store session anchors separately from completion status.

### 6.5 Organization and series

| ID | Priority | Requirement | Acceptance criteria |
|---|---|---|---|
| ORG-01 | P0 | Topics | User creates, renames and nests topics; articles may have an optional primary topic. Cyclic nesting is rejected. |
| ORG-02 | P0 | Tags | Create, rename, merge and remove tags; many-to-many article membership; case-insensitive normalized uniqueness. Deleting a tag never deletes content. |
| ORG-03 | P0 | Collections | Manual collections can contain the same article independently; support manual reorder and add/remove membership. |
| ORG-04 | P0 | Series | Assign article to a series with integer part number; sort numerically, flag duplicate part assignments and show gaps only within known bounds. |
| ORG-05 | P0 | Series suggestions | Detect common title patterns such as `AWS Essentials - #8`; preview and confirm before assigning. |
| ORG-06 | P0 | Series navigation | Show completed count, known total, gap count, previous/next and next unread. Unknown final part count stays unknown. |
| ORG-07 | P1 | Portable metadata | Export organization and annotations to documented JSON/Markdown sidecar format; optionally write frontmatter only on explicit request. |

Series membership is optional and independent of topics or collections. An app-generated or user-created gap filler should allow a `supplemental` designation and should not falsely attribute it to the original author.

### 6.6 Search and navigation

| ID | Priority | Requirement | Acceptance criteria |
|---|---|---|---|
| SRC-01 | P0 | Global search | Search title, author and article plain text via SQLite FTS5; ranked, paginated results include snippets. |
| SRC-02 | P0 | Filters | `tag:`, `topic:`, `author:`, `status:`, `series:`, `has:images`; support quoted values; unknown/malformed expressions produce understandable feedback. |
| SRC-03 | P0 | Command palette | `⌘ K` opens a keyboard-navigable palette; Escape closes; Enter opens result; selection remains visible. |
| SRC-04 | P0 | Index consistency | Import and file changes update FTS; deletion removes stale results; rebuild retains app metadata. |
| SRC-05 | P1 | Extended discovery | Search annotations and notes; optional recent searches and saved filters. |

Debounce input approximately 100–150 ms and discard stale responses. Escape or parse FTS operators safely; never interpolate user text into SQL. Use bound parameters and an allowlist for sorting and filters. Return snippets as structured text, not unsafe HTML.

### 6.7 Highlights, notes and analytics (P1)

| ID | Priority | Requirement | Acceptance criteria |
|---|---|---|---|
| ANN-01 | P1 | Highlights | Selecting rendered text exposes a small toolbar; save color and note; highlight restores after relaunch. |
| ANN-02 | P1 | Anchoring | Store selected quote, surrounding prefix/suffix, normalized offsets and optional heading anchor. Re-anchor after file changes; ambiguous matches are flagged instead of silently attached to the wrong text. |
| ANN-03 | P1 | Highlights library | Browse, search, edit and delete annotations; jump to original passage; export as Markdown with source. |
| ANA-01 | P1 | Active reading sessions | Track foreground reading time, pause when app loses focus or exceeds configurable idle threshold; no external telemetry. |
| ANA-02 | P1 | Reading dashboard | Display articles completed, active reading time, topic breakdown and series progress; allow resetting analytics. |

### 6.8 Keyboard and accessibility

| Shortcut | Action |
|---|---|
| ⌘ K | Global search / command palette |
| ⌘ O | Open vault or Markdown via appropriate menu command |
| ⌘ I | Import |
| ⌘ F | Find in article |
| ⌘ 1 / 2 / 3 | Toggle navigation, list, outline/inspector |
| ⌘ + / − / 0 | Increase / decrease / reset reader font size |
| ⌘ D | Favorite |
| ⌘ Shift F | Focus mode |
| J / K | Navigate articles when list focused |
| R | Mark read when list/reader focused |
| T | Tag selected article |
| Space / Shift Space | Scroll down/up in reader |

Do not intercept single-letter shortcuts in input fields, editing contexts or when accessibility tools need them. Provide visible focus, semantic controls, accessible labels, keyboard-only operation, reduced motion support and VoiceOver smoke tests. Target WCAG 2.2 AA contrast where applicable.

## 7. Technical architecture

### 7.1 Recommended stack

| Layer | Choice | Rationale |
|---|---|---|
| Desktop | Tauri 2 | Rust core and system WKWebView on macOS; avoids bundling Chromium |
| UI | React, TypeScript, Vite | Familiar and productive UI stack |
| Design | Tailwind CSS v4, Base UI primitives, shadcn/ui selectively, Lucide | Accessible, composable, consistent UI |
| State | Zustand | UI preferences and transient state; SQLite remains authoritative |
| Reader | react-markdown, remark-gfm | Controlled Markdown renderer and custom components |
| Highlighting | Shiki, lazy-loaded languages | High-quality technical code rendering |
| Math/diagrams | KaTeX, Mermaid (P1) | Technical content; strict rendering configuration |
| Rust | serde, thiserror, tracing, uuid, sha2, notify, zip, image | Models, errors, logs, IDs, hashing, filesystem, archives, thumbnails |
| Database | SQLite via rusqlite, bundled SQLite/FTS5 verified in build | Local metadata and full-text index |
| List performance | TanStack Virtual | Bounded DOM size for large libraries |
| Desktop integrations | Tauri dialog, window, opener and appropriate scoped asset access | Native OS interaction |
| Testing | Vitest, React Testing Library, Rust unit/integration tests, Playwright for web UI, actual macOS app smoke tests | Coverage across boundaries |

Version families are architectural choices, not a verified dependency lockfile. Pin compatible dependency versions, review licenses, and verify Tauri permissions and WKWebView behavior before release. No server, external database or mandatory internet connection.

### 7.2 Architecture and responsibilities

```mermaid
flowchart TD
  UI[React application shell and reader] --> IPC[Typed Tauri commands and events]
  IPC --> Import[Import service]
  IPC --> Vault[Vault service]
  IPC --> Search[Search and metadata services]
  IPC --> Assets[Scoped asset service]
  Import --> Vault
  Vault --> FS[Markdown and local assets]
  Vault --> Index[Incremental indexer]
  Watch[Filesystem watcher and reconciliation] --> Index
  Index --> DB[(SQLite + FTS5)]
  Search --> DB
  Assets --> FS
  Assets --> Cache[Thumbnail cache]
```

- UI owns presentation, ephemeral selection state and local rendering. Rust owns filesystem access, import validation, persistent state and queries.
- Use a bounded background worker queue for imports, indexing and thumbnails. Blocking disk/CPU work must not block the UI or async runtime.
- SQLite writes are serialized (dedicated writer or equivalent); use short transactions, foreign keys, busy timeout and WAL where appropriate. Avoid holding locks while reading large files or decoding images.
- Emit coarse-grained progress events with job IDs. Avoid unbounded events and per-article IPC for list views.
- Use structured errors (`code`, user-safe message, retryability) and local diagnostic logs. Do not log article contents, secrets or arbitrary file paths to external services.

### 7.3 Persistence and source-of-truth rules

```text
~/Documents/Folio/                     # User-selected vault; example path
  Library/
    anurag-gharat-aws-essentials-09--a1b2c3d4/
      article.md
      images/
        cover.png
        diagram.png
  Inbox/                              # Optional external import folder

~/Library/Application Support/Folio/
  preferences.json
  vaults/<vault-uuid>/
    library.sqlite
    thumbnails/
    staging/                          # Or same-volume staging for atomic moves
    backups/
```

For a managed import, use a collision-safe document bundle identifier and retain the original relative layout. For both newly created vaults and existing folder vaults, Folio creates `Library/` when first needed for a managed import. Existing Markdown and assets stay in place. A readable vault can be indexed and read even when its import destination is unwritable, because the index and reading state live in Application Support. Resolve paths against the authorized vault and store relative paths in the index. Keep staging on the destination filesystem when atomic renames are needed.

| Data | Authoritative source |
|---|---|
| Article Markdown and original assets | User-owned filesystem |
| Imported author, title and source metadata | Parsed file metadata; user overrides stored separately in SQLite |
| Tags, topics, collections, reading state | SQLite; backup/export required |
| Search index and thumbnails | Derived and rebuildable |
| Preferences | Versioned app settings |

Rebuilding the index must preserve stable article IDs and all non-derived data. Match moves by known file identity where available, source ID and content hash; ambiguous matches require user choice. A disappeared file is marked unavailable before any metadata deletion. Keep vault identity independent of absolute folder path and allow relinking.

### 7.4 Metadata format

Suggested extension export format for a future version; current exports must continue to work without it.

```yaml
---
format_version: 1
source_type: x
source_id: '2124699464380121570'
source_url: 'https://x.com/anurag_gharat/status/2124699464380121570'
title: 'AWS Essentials - #9'
author: 'Anurag Gharat'
series: 'AWS Essentials'
series_part: 9
tags: [aws, storage]
---
```

Treat source IDs as strings to avoid JavaScript precision loss. Parse YAML as data only with bounded input size, reject unsafe tags, and validate expected fields. Publication time is optional and must not be invented from import time. Display imported date separately.

### 7.5 Data model

| Entity | Core fields and relationships |
|---|---|
| `articles` | `id` UUID PK, `relative_path` UNIQUE, `source_key` nullable indexed, `content_hash`, `title`, `author`, `source_url`, `source_type`, `topic_id` nullable FK, `word_count`, `cover_path`, `created_at`, `modified_at`, `imported_at`, `available`, user override fields |
| `reading_state` | `article_id` PK/FK, `status`, `progress`, `anchor_json`, `last_opened_at`, `completed_at`, `favorite` |
| `topics` | `id`, `parent_id` nullable self-FK, `name`, `normalized_name`, `color` |
| `tags` | `id`, `name`, `normalized_name` UNIQUE, `color` |
| `article_tags` | Composite PK (`article_id`, `tag_id`) |
| `collections` | `id`, `name`, `description`, `sort_order`, optional smart filter (P1) |
| `collection_articles` | Composite PK (`collection_id`, `article_id`), `position` |
| `series` | `id`, `name`, `expected_total` nullable, `description` |
| `series_parts` | `series_id`, `article_id`, `part_number`, `supplemental`; unique article membership per series, duplicate part numbers surfaced to UI |
| `assets` | `id`, `article_id`, `relative_path`, `mime_type`, `byte_size`, optional hash and thumbnail key |
| `articles_fts` | FTS5 virtual table with title, author, body text; maps to stable article row ID |
| `import_jobs` / `import_items` | Job ID, input identity, status, counts, timestamps, safe error detail |
| `highlights` (P1) | `id`, `article_id`, quote, prefix, suffix, anchor, color, note, resolution status |
| `reading_sessions` (P1) | `id`, `article_id`, active seconds, start/end timestamps |

Use migrations from the first commit, explicit deletion policy, indexes for common filters and join keys, and a transactional update of article metadata plus FTS. Source keys should not be globally unique if the user explicitly keeps duplicate copies. Keep FTS row mapping stable during rebuild; use a numeric surrogate row ID if required by SQLite's FTS design.

### 7.6 Tauri command contract (proposed)

| Command | Input | Result |
|---|---|---|
| `open_vault` | User-selected path | Vault summary + indexing job ID |
| `get_library_page` | Filter, sort, cursor, limit | Article summaries + next cursor |
| `get_article` | Article UUID | Markdown, safe metadata, asset references, reading state |
| `start_import` | Approved paths, duplicate policy | Job ID |
| `cancel_job` | Job ID | Cancellation requested |
| `get_job` | Job ID | Progress and item summaries |
| `search_articles` | Query, filters, cursor | Ranked hits + snippets |
| `set_reading_state` | Article UUID, validated state/anchor | Updated state |
| `set_favorite` | Article UUID, boolean | Updated state |
| `upsert_tag` / `assign_tags` | Validated tag input / IDs | Tag or updated memberships |
| `upsert_collection` / `set_collection_membership` | Validated collection input / IDs | Updated collection |
| `upsert_topic` / `assign_topic` | Validated topic input / IDs | Updated topic |
| `upsert_series` / `set_series_part` | Series and part metadata | Updated series membership |
| `rebuild_index` | Vault ID | Job ID |
| `create_backup` / `restore_backup` | Vault ID / approved backup path | Backup summary / restore job |

Progress events: `job:progress`, `job:finished`, `library:changed`. Generate or maintain shared TS interfaces from Rust models; validate the boundary. The UI must never request arbitrary filesystem reads by passing unrestricted absolute paths. Use article IDs and checked vault-relative assets, with narrowly scoped native file selection.

### 7.7 Security, privacy and integrity

- Local-first by default; no telemetry, analytics uploads or remote font requests. Remote images disabled by default, with an explicit option to open source or allow them later.
- Disable raw HTML execution in Markdown, never run imported code, and disallow unsafe URL schemes. Open approved external HTTP(S) links in the system browser only after user action. Treat Mermaid and SVG as untrusted content (strict mode/sanitization or rasterized safe display).
- Canonicalize local paths and enforce root containment; reject symlinks escaping the vault and archive extraction root. Validate both requested paths and actual resolved paths; avoid broad Tauri filesystem permissions.
- Narrow Tauri capabilities and CSP; do not allow arbitrary remote content to invoke privileged commands. Avoid a localhost service in V1.
- Protect image decoding with size/dimension limits and lazy loading. Unsupported formats show placeholders. Avoid loading full large images merely to render list thumbnails.
- Perform migrations with backup and error recovery. Use SQLite's backup mechanism or an equivalent consistent snapshot, not an unsafe copy of a live WAL database.
- Backup metadata independently of rebuildable cache. Offer an export that includes metadata plus a manifest describing the associated vault; disclose that original content files need their own backup. Restore previews conflicts and never overwrites files silently.
- Sign and notarize distributable macOS builds when distributing beyond local development; document local development build steps separately. Do not promise App Store distribution in V1.

## 8. Non-functional requirements

These are proposed performance objectives, not measured results. Benchmark a release build on the user's Apple Silicon Mac (M1 Pro baseline) with a representative mixed article/image fixture library.

| Metric | Target |
|---|---|
| Cold startup | Interactive shell within 1 second, stretch target |
| Warm article open | p95 ≤100 ms for typical cached text document |
| Uncached typical article open | p95 ≤300 ms excluding full-resolution image decode |
| Indexed search | p95 ≤50 ms Rust query; ≤200 ms UI-visible after debounce for typical queries |
| Library size | 10,000 documents with bounded list rendering |
| Idle memory | ≤150 MiB total app and attributable WebView processes, stretch target |
| Scrolling | Aim for 60 FPS on representative documents; no visible long stalls |
| Large imports | UI remains interactive; cancellable jobs, bounded memory |
| Offline | All P0 features except opening external source links work with network disabled |

Measurement: at least 20 startup/open samples, synthetic 1k/10k corpora plus actual exporter samples; record OS version, machine, build, dataset, p50/p95, cache state and memory methodology. Use Activity Monitor/Instruments and Rust/JS timing instrumentation. Do not block V1 solely on the stretch startup/memory goals if profiling identifies WebView/system overhead; document the measured result and prioritize regressions.

Optimization: render shell before scanning, incremental hashes, bounded concurrency, virtual lists, lazy image decoding, cached thumbnails, bounded reader cache, debounced state writes, batched queries, lazy-load code highlighting and optional fonts. Keep large Markdown bodies out of library list payloads.

## 9. Development plan

Estimates are rough focused implementation effort for one developer, not deadlines. Each phase must have a working deliverable. Test continuously rather than postponing all verification to the final phase.

| Phase | Effort | Deliverable | Dependencies |
|---|---|---|---|
| 0 — Contracts and fixtures | 1–2 days | Sample exporter archives, UX sketches, test corpus, architecture decisions | None |
| 1 — Foundation | 2–3 days | Tauri shell, vault picker, DB migrations, design tokens | 0 |
| 2 — Import and library | 3–5 days | Safe ZIP and MD imports, metadata, thumbnails, index | 1 |
| 3 — Reader | 3–5 days | Polished Markdown reading, local images, typography, progress | 2 |
| 4 — Organization/search | 3–5 days | Topics/tags/collections/series, FTS, shortcuts, watcher | 2–3 |
| 5 — V1 release hardening | 3–5 days | Recovery/backup, tests, performance report, DMG and docs | 1–4 |
| 6 — Annotations | 4–6 days | Highlights, robust anchors, notes and export | V1 |
| 7 — Capture and learning | 3–6 days | Watched folder, analytics, smart collections | V1 |
| 8 — Advanced | Separate planning | Native Messaging, review, additional formats | User validation |

### Phase 0 — Contracts and fixtures
- [ ] Collect actual single-article, regular tweet, image-only tweet and mixed bulk exports from the installed extension.
- [x] Document current archive structure and metadata conventions; do not assume proposed frontmatter is already supported.
- [ ] Prepare representative and malicious fixtures, including missing images, weird filenames, duplicate IDs and corrupt ZIP files.
- [x] Define initial UI tokens and reader wireframes; select installed system fonts for the first build.
- [x] Record decision: one active vault; no source rewrites; app metadata in SQLite.

**Exit:** Fixture corpus and scope are documented; test cases exist before implementation.

### Phase 1 — Foundation
- [x] Scaffold Tauri 2, React, TypeScript, Vite; enable lint, format and tests.
- [x] Create native window/menu and resizable three-pane shell; define themes.
- [x] Implement Rust command/error types, authorized vault selection and persistence.
- [x] Create SQLite schema migrations and repository layer; verify FTS5 availability.
- [x] Add background job manager with progress and cancellation.

**Exit:** App launches, opens a vault, remembers it across restart and displays a responsive empty state.

### Phase 2 — Import and library
- [x] Implement safe staged ZIP extraction and Markdown/folder import.
- [x] Implement metadata parser, canonical X post identity and hash deduplication.
- [x] Preserve local asset paths and support thumbnails.
- [x] Index Markdown incrementally; add library pagination, sorting and reading views.
- [x] Add import progress, errors, retry, cancellation and interrupted-job cleanup.

**Exit:** Actual extension exports import correctly and local image paths remain valid; malicious archives are rejected.

Phase 2 verification used the synthetic ZIP corpus and an extracted nine-post batch from the exporter. Original exporter ZIPs remain part of release validation.

### Phase 3 — Reader
- [x] Render GFM with custom safe image, link, code and table components.
- [x] Implement typography controls, all theme modes, width/spacing and persistent settings.
- [x] Add outline, focus mode, in-document find, image viewer, copy code.
- [x] Persist reading state and restore anchor after resize/theme/font changes.
- [x] Test a long, image-heavy technical article in WKWebView with fixture native commands. Verify the native image reader separately with the extracted exporter batch.

**Exit:** An imported article can be read entirely offline with intact diagrams and restored position; reader UI is comfortable and keyboard accessible.

### Phase 4 — Organization and search
- [x] Implement topic hierarchy, tag CRUD, collection membership and manual sorting.
- [x] Implement series detection suggestions, numeric sorting, gap handling and next unread.
- [x] Add FTS5 index, ranked search, filters and command palette.
- [x] Implement filesystem watching, debounce and startup reconciliation.
- [x] Add native menu shortcuts, favorites and status transitions.

**Exit:** Search and organization are persistent, and external edits are reflected without a full library rescan on every change.

The native macOS watcher test verifies that edits replace search results and removals clear them. A separate reconciliation test verifies that a reported file change leaves unrelated files untouched. The WKWebView smoke test covers command palette keyboard navigation, stale responses, favorites and tags with fixture native commands.

### Phase 5 — V1 release hardening
- [x] Implement consistent metadata backup and restore with a preview, plus a cancellable, atomic search index rebuild.
- [x] Automate missing-vault, full-database, unwritable import destination, corrupt file, cancellation, and interrupted-job recovery checks.
- [x] Profile the native library with 1,000 and 10,000 articles and address the broad-query search regression.
- [x] Add an original app icon, a local DMG, release notes, and a backup and setup guide.
- [ ] Complete packaged-app relaunch, import and recovery, offline, keyboard, and VoiceOver checks. Measure packaged startup, attributed WebView memory and scrolling.
- [ ] Sign and notarize a public installer with the release credentials.

**Exit:** All P0 acceptance gates pass, actual macOS smoke tests pass, known limitations are documented and a usable release build exists.

[V1 release candidate and validation status](v1-release.md) · [Performance report](performance.md)

### Phase 6 — Annotations

- [x] Save a colored highlight and optional note from rendered text. Restore both from the vault database.
- [x] Re-anchor a passage using the quote, surrounding text, and heading. Flag ambiguous or missing passages in the article's highlights.
- [x] Browse and search highlights and notes across the vault, edit or delete them, and jump to the source passage.
- [x] Export matching annotations to Markdown with the source URL when available. Include annotations in metadata backup and restore.

## 10. Testing strategy and release checklist

| Area | Essential tests |
|---|---|
| Rust unit tests | URL normalization, path checks, metadata parsing, dedupe, limits, search grammar, series gap logic |
| Rust integration | SQLite migrations, FTS consistency, staged import, rollback/recovery, watcher reconciliation, backup/restore |
| UI tests | Reader settings, selection, keyboard focus, library filters, error states, import progress |
| Browser fixtures | Markdown formatting, nested image paths, headings, tables, safe links, long code blocks |
| Actual macOS app | Native dialogs, drag/drop, WKWebView rendering, local images, keyboard/menu, window restoration, offline use |
| Adversarial fixtures | ZIP slip, symlinks, decompression limits, malicious Markdown/HTML/URLs, corrupt media, duplicate IDs, malformed YAML |
| Performance | Startup, search, article navigation, list scroll, large imports, memory |

Release gates:
- [ ] Real exporter sample archives for both URL forms and tweet/article content types work.
- [x] Synthetic single and bulk imports preserve image bytes and correctly handle duplicates.
- [x] The native regression verifies that opening, searching, and reading preserve the original Markdown and image bytes in an existing vault.
- [x] Native imports create bundles in `Library/`. The regression suite covers an unusable import destination and verifies that the vault remains readable.
- [ ] Confirm the packaged app opens a read-only vault and shows the prompt to choose a writable vault on import.
- [ ] Restart preserves metadata, settings, series and reading position.
- [x] Index rebuild and backup restore preserve user-created metadata in automated tests.
- [x] Native watcher and reconciliation tests cover external file changes and removals. Registry tests cover a missing vault and relinking it without losing its index.
- [ ] Keyboard-only core workflow and VoiceOver smoke checks complete.
- [ ] Offline mode confirmed with network disabled.
- [ ] Performance report and known limitations included; no critical security or data-loss bugs.
- [ ] Release build installed and tested on real macOS, not only browser fixtures.

## 11. Success metrics

Collect locally or via manual validation; no external telemetry in V1.

| Metric | Proposed success criterion |
|---|---|
| Import reliability | All valid supported fixture archives import; failures are actionable |
| Asset fidelity | All supported local image references render in correct order in fixture corpus |
| Time to first read | Open a previously exported ZIP and begin reading with no manual path repair |
| Organization | User can find and continue an ordered series in a few interactions |
| Offline reliability | P0 workflows operate with networking disabled |
| Data portability | Original Markdown and assets remain readable in Finder/other Markdown apps |
| Product adoption | Initial user chooses Folio over manually opening downloaded articles during normal reading |

## 12. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Exporter structure changes | Versioned import contract, real fixture corpus, tolerate legacy metadata and layouts |
| Data loss during move/import | Staging, recoverable jobs, explicit destructive actions, backups |
| Incorrect local path resolution | Containment checks, symlink policy, encoded filename tests |
| Slow large-library indexing | Background workers, incremental changes, bounded queues, progress feedback |
| WebView resource overhead | Profile release builds; lazy dependencies, bounded caches, virtualize lists |
| Annotation drift after edits | Quote + context anchoring and unresolved state (P1) |
| Misidentified series entries | Confirmation, gap range rules, supplemental labels |
| Scope creep toward a general-purpose note editor | Strict V1 non-goals; validate reader before optional features |
| macOS permission or distribution issues | Native picker, scoped capabilities, real OS testing, notarization plan |

## 13. Post-V1 opportunities

- Richer knowledge organization: bulk tags, smart collections, multiple simultaneously indexed vaults, related articles and annotation export.
- Better capture: watched download inbox and registered Chrome Native Messaging host; versioned message contract, extension allowlist, acknowledged chunked/file-based transfer within Chrome message-size limits. No exposed unauthenticated HTTP service.
- Learning: review highlights, spaced repetition, reading activity and curated learning paths.
- Extensions: MCP access to user-authorized library data, safe math/diagram rendering, additional document formats. No plugin marketplace until a real need exists.

## 14. Suggested repository layout

```text
folio/
  src/
    app/                 # shell, routing, providers
    components/ui/       # reusable primitives
    components/layout/
    features/
      library/ reader/ importer/ search/ organization/ settings/
      annotations/       # later
    hooks/ stores/ lib/ styles/ assets/fonts/
  src-tauri/
    src/
      commands/
      services/          # vault, importer, indexer, watcher, search, assets
      db/ models/ jobs/
      error.rs lib.rs
    migrations/
    capabilities/
    Cargo.toml
    tauri.conf.json
  tests/
    fixtures/
    integration/
  docs/
    PRD.md
    architecture.md
    import-format.md
    performance.md
```

Keep a modular monolith. Avoid excessive abstraction, separate services or a custom Markdown parser unless a concrete requirement demands them.

## 15. Decisions to validate before implementation

- Final app name, icon, accent palette and whether bundled reader fonts are all necessary.
- Existing exporter ZIP layout and metadata contract, using actual sample files. No extension change required for basic V1.
- Actual memory/startup benchmarks and large-image decoding behavior on target macOS versions.
- Exact dependency versions, redistribution licenses and platform signing requirements.

These are implementation validation tasks, not blockers to starting the project. Decisions in this PRD are proposed defaults where the user has not specified an exact choice.

## 16. Reference documentation

- Tauri 2: https://v2.tauri.app/
- SQLite FTS5: https://www.sqlite.org/fts5.html
- react-markdown: https://github.com/remarkjs/react-markdown
- remark-gfm: https://github.com/remarkjs/remark-gfm
- Shiki: https://shiki.style/
- Chrome Native Messaging: https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging
- TanStack Virtual: https://tanstack.com/virtual/latest

References are starting points for implementation; specific current APIs, package versions and compatibility must be checked when coding.

---

**V1 definition of done:** Folio lets a user open or import a local Markdown library, read the original content and images in a beautiful customizable reader, organize it with tags/topics/collections/series, search instantly, resume progress after restart and retain ownership of their files — without needing an account or internet connection.
