# Phase 0 · Contracts and fixtures

## Git workflow

Use one branch per phase. Start each phase from `main` after the preceding phase is merged. Keep implementation and verification for that phase on its branch.

| Phase | Branch |
| --- | --- |
| 0 — Contracts and fixtures | `phase-0/contracts-and-fixtures` |
| 1 — Foundation | `phase-1/foundation` |
| 2 — Import and library | `phase-2/import-and-library` |
| 3 — Reader | `phase-3/reader` |
| 4 — Organization and search | `phase-4/organization-and-search` |
| 5 — V1 release hardening | `phase-5/v1-release-hardening` |
| 6 — Annotations | `phase-6/annotations` |
| 7 — Capture and learning | `phase-7/capture-and-learning` |
| 8 — Advanced | `phase-8/advanced` |

## Decisions

- One active vault. The Markdown and assets remain user-owned files. Opening and indexing a vault never rewrites them.
- Managed imports create document bundles in the active vault’s `Library/` directory. If that location is unwritable, keep the vault readable and prompt the user to choose a writable vault when importing.
- SQLite in Application Support holds stable article identities, organization and reading state. The search index and thumbnails can be rebuilt. Search uses FTS5 and series suggestions match title patterns.
- Use Georgia, the macOS UI system font, and Menlo with generic family fallbacks. Use installed fonts by name, so the first build requires zero bundled font files.

## Reader wireframes

```text
┌──────────────┬─────────────────────┬─────────────────────────────────────┐
│ Library      │ All articles        │ Outline        Find     Aa    Focus │
│ Inbox        │ Sort: Last opened   │                                     │
│ Reading      │                     │ Article title                       │
│ Completed    │ Selected article    │ Author · 5 min                      │
│ Favorites    │ Next article        │                                     │
│              │                     │ Heading                             │
│ Topics       │                     │ Text and inline diagrams            │
│ Series       │                     │                                     │
│              │                     │ Progress                 Mark read │
└──────────────┴─────────────────────┴─────────────────────────────────────┘

┌──────────────────────────────────────────────────────────────────────────┐
│ Back to library                                   Outline    Find    Aa │
│                                                                          │
│                       Article title                                      │
│                       Author · 5 min                                     │
│                                                                          │
│                       Centered reader column                             │
│                                                                          │
│ Progress                                                      Mark read │
└──────────────────────────────────────────────────────────────────────────┘
```

Start with a 1280 × 800 window, 220 px navigation and a 300 px list. Near 900 px, collapse navigation first and keep it reachable from the toolbar. Restore pane widths and the article position when leaving focus mode.

| Role | Initial value |
| --- | --- |
| Light surfaces | Navigation `#F5F4F0`, list `#FAF9F6`, reader `#FFFDF8` |
| Light text and selection | Text `#242923`, muted text `#565D53`, accent `#2F6249`, selected row `#E0EDE3` |
| Spacing | 4 px base, 8 px control gap, 16 px pane padding, 32 px reader gutter |
| Typography | System UI 13 px, article body Georgia 19 px at 1.7 line height, code Menlo 14 px, reader width 72ch |

Validate semantic colors for Dark, Sepia, OLED and System during UI implementation, including selected and focused states.

## Phase 0 validation

The exporter source and an extracted nine-post batch were inspected locally. The repository fixture generator covers the observed layouts with synthetic content. The original single-article, regular-post, image-only-post, and mixed bulk ZIPs from the installed extension still need to be captured and retained locally as the real compatibility corpus. See the [fixture matrix](../tests/fixtures/README.md).
