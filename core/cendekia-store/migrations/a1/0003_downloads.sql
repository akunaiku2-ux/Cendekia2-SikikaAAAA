CREATE TABLE IF NOT EXISTS plat_download_queue (
    id          TEXT PRIMARY KEY NOT NULL,
    url         TEXT NOT NULL,
    dest_name   TEXT NOT NULL,
    owner       TEXT NOT NULL,
    expected_mime TEXT,
    max_bytes   INTEGER,
    state       TEXT NOT NULL,
    bytes_done  INTEGER NOT NULL DEFAULT 0,
    bytes_total INTEGER,
    path        TEXT,
    sha256      TEXT,
    reason      TEXT,
    created_at  INTEGER NOT NULL
);
