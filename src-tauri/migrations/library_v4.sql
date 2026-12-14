CREATE TABLE annotations (
    id TEXT PRIMARY KEY NOT NULL,
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    anchor_json TEXT NOT NULL CHECK (json_valid(anchor_json)),
    color TEXT NOT NULL CHECK (color IN ('yellow', 'green', 'blue', 'pink')),
    note TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX annotations_by_article ON annotations(article_id, created_at, id);
CREATE INDEX annotations_by_recency ON annotations(updated_at DESC, id DESC);
