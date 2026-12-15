//! Skema dan penulis shard FTS5 (F56). Dipakai `tools/harvest` untuk membangun dan `ShardIndex` untuk membaca.

use cendekia_types::{Error, Kind, Result};
use rusqlite::{params, Connection};
use std::path::Path;

pub const ABSTRACT_MAX_CHARS: usize = 600;
pub const LIST_SEP: &str = "; ";

pub const SHARD_SCHEMA: &str = "CREATE VIRTUAL TABLE thesis_fts USING fts5(
    id UNINDEXED,
    judul,
    penulis,
    tahun UNINDEXED,
    jenis UNINDEXED,
    repositori,
    url UNINDEXED,
    doi UNINDEXED,
    abstrak,
    subjek,
    bahasa UNINDEXED,
    tokenize = 'unicode61 remove_diacritics 2'
);";

/// Label `jenis` yang tersimpan di shard. Harus tetap stabil karena dipakai sebagai filter.
pub fn kind_label(kind: &Kind) -> &'static str {
    match kind {
        Kind::Article => "article",
        Kind::Book => "book",
        Kind::Dataset => "dataset",
        Kind::Thesis => "thesis",
        Kind::Gov => "gov",
        Kind::Journal => "journal",
        Kind::Preprint => "preprint",
        Kind::Other => "other",
    }
}

pub fn kind_from_label(label: &str) -> Option<Kind> {
    Some(match label {
        "article" => Kind::Article,
        "book" => Kind::Book,
        "dataset" => Kind::Dataset,
        "thesis" => Kind::Thesis,
        "gov" => Kind::Gov,
        "journal" => Kind::Journal,
        "preprint" => Kind::Preprint,
        "other" => Kind::Other,
        _ => return None,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShardRow {
    pub id: String,
    pub judul: String,
    pub penulis: Vec<String>,
    pub tahun: Option<i32>,
    pub jenis: String,
    pub repositori: String,
    pub url: String,
    pub doi: Option<String>,
    pub abstrak: String,
    pub subjek: Vec<String>,
    pub bahasa: String,
}

/// Memotong teks ke `max` karakter (bukan bait) tanpa memecah karakter UTF-8.
pub fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn storage(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

pub struct ShardWriter {
    conn: Connection,
}

impl ShardWriter {
    /// Membuat berkas SQLite baru (menimpa bila ada) dengan skema shard, di dalam satu transaksi.
    pub fn create(path: &Path) -> Result<Self> {
        let _ = std::fs::remove_file(path);
        let conn = Connection::open(path).map_err(storage)?;
        conn.execute_batch("BEGIN; ").map_err(storage)?;
        conn.execute_batch(SHARD_SCHEMA).map_err(storage)?;
        Ok(Self { conn })
    }

    pub fn insert(&self, row: &ShardRow) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO thesis_fts (id, judul, penulis, tahun, jenis, repositori, url, doi,
                 abstrak, subjek, bahasa) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    row.id,
                    row.judul,
                    row.penulis.join(LIST_SEP),
                    row.tahun,
                    row.jenis,
                    row.repositori,
                    row.url,
                    row.doi,
                    truncate_chars(&row.abstrak, ABSTRACT_MAX_CHARS),
                    row.subjek.join(LIST_SEP),
                    row.bahasa,
                ],
            )
            .map_err(storage)?;
        Ok(())
    }

    pub fn finish(self) -> Result<u64> {
        self.conn.execute_batch("COMMIT;").map_err(storage)?;
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM thesis_fts", [], |r| r.get(0))
            .map_err(storage)?;
        self.conn
            .execute_batch("PRAGMA optimize; VACUUM;")
            .map_err(storage)?;
        Ok(n as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_labels_roundtrip() {
        for k in [Kind::Article, Kind::Thesis, Kind::Other] {
            assert_eq!(kind_from_label(kind_label(&k)), Some(k));
        }
    }

    #[test]
    fn truncation_counts_characters() {
        assert_eq!(truncate_chars("ábcd", 2), "áb");
    }
}
