//! `IndexApi` nyata di atas satu atau lebih shard FTS5 yang dibuka hanya-baca (F56).

use crate::shard::{kind_label, LIST_SEP};
use cendekia_types::{Error, IndexApi, IndexStatus, KeywordCount, Result, ThesisFilter, ThesisHit};
use rusqlite::{params, Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

const MAX_TERMS: usize = 12;
const SUBJECT_SCAN_LIMIT: i64 = 5000;

pub struct ShardIndex {
    shards: Vec<Mutex<Connection>>,
    records: u64,
    built_at: Option<String>,
}

fn storage(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

/// Token huruf/angka untuk MATCH FTS5. Tanda kutip tidak pernah lolos ke ekspresi.
fn terms(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .take(MAX_TERMS)
        .map(|t| format!("\"{}\"*", t.to_lowercase()))
        .collect()
}

impl ShardIndex {
    /// Membuka shard hanya-baca. `built_at` berasal dari manifest.
    pub fn open(paths: &[PathBuf], built_at: Option<String>) -> Result<Self> {
        let mut shards = Vec::with_capacity(paths.len());
        let mut records = 0u64;
        for path in paths {
            let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(storage)?;
            let n: i64 = conn
                .query_row("SELECT COUNT(*) FROM thesis_fts", [], |r| r.get(0))
                .map_err(storage)?;
            records += n as u64;
            shards.push(Mutex::new(conn));
        }
        Ok(Self {
            shards,
            records,
            built_at,
        })
    }

    fn run<T>(&self, f: impl Fn(&Connection) -> rusqlite::Result<Vec<T>>) -> Result<Vec<T>> {
        let mut out = Vec::new();
        for shard in &self.shards {
            let conn = shard.lock().map_err(|_| storage("kunci shard rusak"))?;
            out.extend(f(&conn).map_err(storage)?);
        }
        Ok(out)
    }
}

fn hit_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(ThesisHit, f64)> {
    let penulis: String = row.get(2)?;
    let year: Option<i32> = row.get(3)?;
    let score: f64 = row.get(7)?;
    Ok((
        ThesisHit {
            id: row.get(0)?,
            title: row.get(1)?,
            authors: penulis
                .split(LIST_SEP)
                .filter(|a| !a.is_empty())
                .map(str::to_string)
                .collect(),
            year,
            repo: row.get(4)?,
            url: row.get(5)?,
            doi: row.get(6)?,
            score: -(score as f32),
        },
        score,
    ))
}

/// Menggabungkan hasil dari banyak shard: buang duplikat id (panen ulang), urutkan skor tertinggi, potong `limit`.
fn merge(mut hits: Vec<(ThesisHit, f64)>, limit: u32) -> Vec<ThesisHit> {
    hits.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter(|(h, _)| seen.insert(h.id.clone()))
        .take(limit as usize)
        .map(|(h, _)| h)
        .collect()
}

impl IndexApi for ShardIndex {
    fn status(&self) -> IndexStatus {
        IndexStatus {
            installed: !self.shards.is_empty(),
            shard_count: self.shards.len() as u32,
            record_count: self.records,
            built_at: self.built_at.clone(),
        }
    }

    fn search_thesis(&self, q: &str, f: &ThesisFilter, limit: u32) -> Result<Vec<ThesisHit>> {
        let terms = terms(q);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let expr = terms.join(" AND ");
        let jenis = f.kind.as_ref().map(|k| kind_label(k).to_string());
        let rows = self.run(|c| {
            let mut stmt = c.prepare(
                "SELECT id, judul, penulis, tahun, repositori, url, doi, bm25(thesis_fts)
                 FROM thesis_fts
                 WHERE thesis_fts MATCH ?1
                   AND (?2 IS NULL OR tahun >= ?2)
                   AND (?3 IS NULL OR tahun <= ?3)
                   AND (?4 IS NULL OR repositori = ?4)
                   AND (?5 IS NULL OR jenis = ?5)
                 ORDER BY bm25(thesis_fts) LIMIT ?6",
            )?;
            let rows = stmt.query_map(
                params![expr, f.year_from, f.year_to, f.repo, jenis, limit],
                hit_from_row,
            )?;
            rows.collect()
        })?;
        Ok(merge(rows, limit))
    }

    fn similar_titles(&self, text: &str, limit: u32) -> Result<Vec<ThesisHit>> {
        let terms: Vec<String> = terms(text).iter().map(|t| format!("judul:{t}")).collect();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let expr = terms.join(" OR ");
        let rows = self.run(|c| {
            let mut stmt = c.prepare(
                "SELECT id, judul, penulis, tahun, repositori, url, doi, bm25(thesis_fts)
                 FROM thesis_fts WHERE thesis_fts MATCH ?1
                 ORDER BY bm25(thesis_fts) LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![expr, limit], hit_from_row)?;
            rows.collect()
        })?;
        Ok(merge(rows, limit))
    }

    fn keyword_stats(&self, topic: &str) -> Result<Vec<KeywordCount>> {
        let terms = terms(topic);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let expr = terms.join(" AND ");
        let subjects: Vec<String> = self.run(|c| {
            let mut stmt =
                c.prepare("SELECT subjek FROM thesis_fts WHERE thesis_fts MATCH ?1 LIMIT ?2")?;
            let rows =
                stmt.query_map(params![expr, SUBJECT_SCAN_LIMIT], |r| r.get::<_, String>(0))?;
            rows.collect()
        })?;
        let topic_lower = topic.trim().to_lowercase();
        let mut counts: HashMap<String, u64> = HashMap::new();
        for line in subjects {
            for s in line.split(LIST_SEP).map(|s| s.trim().to_lowercase()) {
                if !s.is_empty() && s != topic_lower {
                    *counts.entry(s).or_default() += 1;
                }
            }
        }
        let mut out: Vec<KeywordCount> = counts
            .into_iter()
            .map(|(keyword, count)| KeywordCount { keyword, count })
            .collect();
        out.sort_by(|a, b| b.count.cmp(&a.count).then(a.keyword.cmp(&b.keyword)));
        out.truncate(20);
        Ok(out)
    }
}
