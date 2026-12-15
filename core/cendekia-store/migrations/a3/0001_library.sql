CREATE TABLE IF NOT EXISTS lib_items (
    id TEXT PRIMARY KEY,
    record_json TEXT NOT NULL,
    csl_json TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'unread',
    favorite INTEGER NOT NULL DEFAULT 0,
    archive_url TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS lib_items_doi ON lib_items(json_extract(record_json, '$.doi')) WHERE json_extract(record_json, '$.doi') IS NOT NULL;
CREATE TABLE IF NOT EXISTS lib_collections (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS lib_item_collections (
    item_id TEXT NOT NULL REFERENCES lib_items(id) ON DELETE CASCADE,
    collection_id TEXT NOT NULL REFERENCES lib_collections(id) ON DELETE CASCADE,
    PRIMARY KEY(item_id, collection_id)
);
CREATE TABLE IF NOT EXISTS lib_tags (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS lib_item_tags (
    item_id TEXT NOT NULL REFERENCES lib_items(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES lib_tags(id) ON DELETE CASCADE,
    PRIMARY KEY(item_id, tag_id)
);
CREATE TABLE IF NOT EXISTS lib_files (
    id TEXT PRIMARY KEY,
    item_id TEXT NOT NULL REFERENCES lib_items(id) ON DELETE CASCADE,
    file_ref TEXT NOT NULL,
    media_type TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS lib_notes (
    id TEXT PRIMARY KEY,
    item_id TEXT REFERENCES lib_items(id) ON DELETE CASCADE,
    title TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS lib_highlights (
    id TEXT PRIMARY KEY,
    item_id TEXT NOT NULL REFERENCES lib_items(id) ON DELETE CASCADE,
    page INTEGER,
    quote TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS lib_note_links (
    source_id TEXT NOT NULL REFERENCES lib_notes(id) ON DELETE CASCADE,
    target_id TEXT NOT NULL REFERENCES lib_notes(id) ON DELETE CASCADE,
    PRIMARY KEY(source_id, target_id),
    CHECK(source_id <> target_id)
);
CREATE VIRTUAL TABLE IF NOT EXISTS lib_fts USING fts5(item_id UNINDEXED, title, authors, abstract, notes, highlights, tokenize='unicode61');
CREATE VIRTUAL TABLE IF NOT EXISTS lib_notes_fts USING fts5(note_id UNINDEXED, title, body, tokenize='unicode61');
CREATE TABLE IF NOT EXISTS lib_flashcards (
    id TEXT PRIMARY KEY,
    item_id TEXT REFERENCES lib_items(id) ON DELETE CASCADE,
    front TEXT NOT NULL,
    back TEXT NOT NULL,
    due_at INTEGER NOT NULL DEFAULT 0,
    interval_days INTEGER NOT NULL DEFAULT 0,
    ease REAL NOT NULL DEFAULT 2.5,
    repetitions INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS lib_card_reviews (
    id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL REFERENCES lib_flashcards(id) ON DELETE CASCADE,
    quality INTEGER NOT NULL CHECK(quality BETWEEN 0 AND 5),
    reviewed_at INTEGER NOT NULL,
    interval_days INTEGER NOT NULL,
    ease REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS lib_matrix_projects (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS lib_matrix_columns (id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES lib_matrix_projects(id) ON DELETE CASCADE, title TEXT NOT NULL, position INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS lib_matrix_cells (project_id TEXT NOT NULL REFERENCES lib_matrix_projects(id) ON DELETE CASCADE, item_id TEXT NOT NULL REFERENCES lib_items(id) ON DELETE CASCADE, column_id TEXT NOT NULL REFERENCES lib_matrix_columns(id) ON DELETE CASCADE, body TEXT NOT NULL DEFAULT '', PRIMARY KEY(project_id,item_id,column_id));
CREATE TABLE IF NOT EXISTS lib_thesis_projects (id TEXT PRIMARY KEY, title TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS lib_thesis_chapters (id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES lib_thesis_projects(id) ON DELETE CASCADE, title TEXT NOT NULL, target_words INTEGER NOT NULL DEFAULT 0, current_words INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL DEFAULT 'planned', due_at INTEGER);
CREATE TABLE IF NOT EXISTS lib_item_chapter_links (item_id TEXT NOT NULL REFERENCES lib_items(id) ON DELETE CASCADE, chapter_id TEXT NOT NULL REFERENCES lib_thesis_chapters(id) ON DELETE CASCADE, PRIMARY KEY(item_id,chapter_id));
CREATE TABLE IF NOT EXISTS lib_thesis_meetings (id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES lib_thesis_projects(id) ON DELETE CASCADE, meeting_at INTEGER NOT NULL, supervisor TEXT NOT NULL DEFAULT '', notes TEXT NOT NULL DEFAULT '', follow_up TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS lib_checklists (id TEXT PRIMARY KEY, title TEXT NOT NULL, template_id TEXT);
CREATE TABLE IF NOT EXISTS lib_checklist_items (id TEXT PRIMARY KEY, checklist_id TEXT NOT NULL REFERENCES lib_checklists(id) ON DELETE CASCADE, title TEXT NOT NULL, checked INTEGER NOT NULL DEFAULT 0, position INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS lib_zotero_state (key TEXT PRIMARY KEY, value TEXT NOT NULL, remote_version INTEGER, synced_at INTEGER);
CREATE TABLE IF NOT EXISTS lib_translation_cache (cache_key TEXT PRIMARY KEY, source_lang TEXT, target_lang TEXT NOT NULL, original TEXT NOT NULL, translated TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS lib_notes_item ON lib_notes(item_id);
CREATE INDEX IF NOT EXISTS lib_highlights_item ON lib_highlights(item_id);
CREATE INDEX IF NOT EXISTS lib_chapters_project ON lib_thesis_chapters(project_id);
