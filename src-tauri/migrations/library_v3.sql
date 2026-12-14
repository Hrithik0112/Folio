CREATE TABLE topics (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    parent_id TEXT REFERENCES topics(id)
) STRICT;
CREATE UNIQUE INDEX topic_siblings ON topics(coalesce(parent_id, ''), normalized_name);
CREATE INDEX topic_children ON topics(parent_id);
CREATE TABLE article_topics (
    article_id TEXT PRIMARY KEY NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    topic_id TEXT NOT NULL REFERENCES topics(id)
) STRICT;
CREATE INDEX article_topics_by_topic ON article_topics(topic_id);

CREATE TABLE tags (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL UNIQUE
) STRICT;
CREATE TABLE article_tags (
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (article_id, tag_id)
) STRICT;
CREATE INDEX article_tags_by_tag ON article_tags(tag_id);

CREATE TABLE collections (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL UNIQUE
) STRICT;
CREATE TABLE collection_members (
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (collection_id, article_id)
) STRICT;
CREATE INDEX collection_order ON collection_members(collection_id, position);
CREATE INDEX collection_members_by_article ON collection_members(article_id);

CREATE TABLE series (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL UNIQUE
) STRICT;
CREATE TABLE series_members (
    series_id TEXT NOT NULL REFERENCES series(id) ON DELETE CASCADE,
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    part INTEGER NOT NULL,
    supplemental INTEGER NOT NULL CHECK (supplemental IN (0, 1)),
    PRIMARY KEY (series_id, article_id)
) STRICT;
CREATE INDEX series_order ON series_members(series_id, part);
CREATE INDEX series_members_by_article ON series_members(article_id);

CREATE TABLE article_assets (
    path TEXT NOT NULL,
    article_row INTEGER NOT NULL REFERENCES articles(row_id) ON DELETE CASCADE,
    PRIMARY KEY (path, article_row)
) STRICT;
CREATE INDEX article_assets_by_article ON article_assets(article_row);

WITH RECURSIVE covers(row_id, prefix, remaining, candidate) AS (
    SELECT row_id, coalesce(managed_bundle || '/', ''), cover_candidates || char(10), ''
    FROM articles WHERE cover_candidates <> ''
    UNION ALL
    SELECT row_id, prefix, substr(remaining, instr(remaining, char(10)) + 1),
        substr(remaining, 1, instr(remaining, char(10)) - 1)
    FROM covers WHERE remaining <> ''
)
INSERT OR IGNORE INTO article_assets(path, article_row)
SELECT prefix || candidate, row_id FROM covers WHERE candidate <> '';
