CREATE TABLE articles (
    row_id INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    relative_path TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    author TEXT,
    source_key TEXT,
    content_hash TEXT,
    available INTEGER NOT NULL DEFAULT 1 CHECK (available IN (0, 1))
) STRICT;

CREATE INDEX articles_source_key ON articles(source_key);
CREATE INDEX articles_content_hash ON articles(content_hash);

CREATE TABLE reading_state (
    article_id TEXT PRIMARY KEY NOT NULL REFERENCES articles(id),
    status TEXT NOT NULL DEFAULT 'unread' CHECK (status IN ('unread', 'reading', 'completed')),
    progress REAL NOT NULL DEFAULT 0 CHECK (progress BETWEEN 0 AND 1),
    anchor_json TEXT,
    last_opened_at TEXT,
    completed_at TEXT,
    favorite INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1))
) STRICT;

CREATE VIRTUAL TABLE articles_fts USING fts5(title, author, body);
