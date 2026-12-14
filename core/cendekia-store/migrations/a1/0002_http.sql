CREATE TABLE IF NOT EXISTS plat_http_cache (
    key          TEXT PRIMARY KEY NOT NULL,
    body         BLOB NOT NULL,
    content_type TEXT,
    fetched_at   INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS plat_traffic_counters (
    host  TEXT PRIMARY KEY NOT NULL,
    bytes INTEGER NOT NULL DEFAULT 0
);
