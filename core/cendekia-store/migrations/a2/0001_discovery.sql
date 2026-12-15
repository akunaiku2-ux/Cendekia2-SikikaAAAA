-- Agen 2 (PENEMUAN): tabel berprefiks disc_. Forward-only, idempoten, tanpa FK lintas agen.

CREATE TABLE IF NOT EXISTS disc_records (
    id_internal TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,
    title       TEXT NOT NULL,
    year        INTEGER,
    doi         TEXT,
    record_json TEXT NOT NULL,
    fetched_at  INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS disc_records_doi ON disc_records(doi);

CREATE TABLE IF NOT EXISTS disc_record_sources (
    record_id  TEXT NOT NULL,
    provider   TEXT NOT NULL,
    source_id  TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (record_id, provider)
);

CREATE TABLE IF NOT EXISTS disc_authors (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    record_id TEXT NOT NULL,
    name      TEXT NOT NULL,
    orcid     TEXT,
    country   TEXT,
    position  INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS disc_authors_record ON disc_authors(record_id);

CREATE TABLE IF NOT EXISTS disc_search_history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    text        TEXT NOT NULL,
    searched_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS disc_saved_searches (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL DEFAULT '',
    text        TEXT NOT NULL,
    query_json  TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS disc_alerts (
    id           TEXT PRIMARY KEY,
    saved_id     TEXT NOT NULL,
    every_hours  INTEGER NOT NULL DEFAULT 12,
    enabled      INTEGER NOT NULL DEFAULT 1,
    last_run_at  INTEGER,
    created_at   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS disc_seen_results (
    alert_id  TEXT NOT NULL,
    record_id TEXT NOT NULL,
    is_new    INTEGER NOT NULL DEFAULT 1,
    seen_at   INTEGER NOT NULL,
    PRIMARY KEY (alert_id, record_id)
);

CREATE TABLE IF NOT EXISTS disc_retraction_checks (
    doi         TEXT PRIMARY KEY,
    status_json TEXT NOT NULL,
    checked_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS disc_link_checks (
    url         TEXT PRIMARY KEY,
    health_json TEXT NOT NULL,
    archive_url TEXT,
    checked_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS disc_sources_status (
    provider   TEXT PRIMARY KEY,
    status_json TEXT NOT NULL,
    checked_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS disc_prefs (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS disc_records_fts USING fts5(title, abstract, record_id UNINDEXED);
