CREATE TABLE IF NOT EXISTS plat_opportunity_feeds (
    url        TEXT PRIMARY KEY NOT NULL,
    title      TEXT NOT NULL,
    enabled    INTEGER NOT NULL DEFAULT 1,
    added_at   INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS plat_opportunities (
    feed_url   TEXT NOT NULL,
    item_url   TEXT NOT NULL,
    title      TEXT NOT NULL,
    deadline   TEXT,
    published  TEXT,
    followed   INTEGER NOT NULL DEFAULT 0,
    missed     INTEGER NOT NULL DEFAULT 0,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (feed_url, item_url)
);
