ALTER TABLE articles ADD COLUMN source_url TEXT;
ALTER TABLE articles ADD COLUMN word_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE articles ADD COLUMN cover_path TEXT;
ALTER TABLE articles ADD COLUMN thumbnail TEXT;
ALTER TABLE articles ADD COLUMN cover_candidates TEXT NOT NULL DEFAULT '';
ALTER TABLE articles ADD COLUMN cover_signature TEXT NOT NULL DEFAULT '';
ALTER TABLE articles ADD COLUMN fingerprint TEXT;
ALTER TABLE articles ADD COLUMN file_identity TEXT;
ALTER TABLE articles ADD COLUMN modified_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE articles ADD COLUMN imported_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE articles ADD COLUMN managed_bundle TEXT;
CREATE INDEX articles_identity ON articles(file_identity);
CREATE INDEX articles_library ON articles(available, imported_at, row_id);
CREATE TABLE retired_bundles (
    path TEXT NOT NULL PRIMARY KEY
) STRICT;
CREATE TABLE pending_bundles (
    path TEXT NOT NULL PRIMARY KEY,
    document TEXT NOT NULL,
    replace_row INTEGER,
    replace_bundle TEXT
) STRICT;
CREATE TABLE import_stages (
    path TEXT NOT NULL PRIMARY KEY
) STRICT;
