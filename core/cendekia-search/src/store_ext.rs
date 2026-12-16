//! Akses SQLite untuk tabel `disc_*` (migrasi a2/0001): simpan rekaman + FTS5, riwayat pencarian,
//! pencarian tersimpan, alert, hasil terlihat, status sumber, dan preferensi. Semua fungsi
//! menerima `&Store` milik Agen 1 (`with_conn`).

use crate::normalize;
use cendekia_store::Store;
use cendekia_types::{Error, Result, SearchHandle};
use rusqlite::{params, OptionalExtension};

fn now() -> i64 {
    cendekia_net::now_unix()
}

/// Entri migrasi A2 untuk didaftarkan Agen 1 di `cendekia_store::MIGRATIONS` (lihat handoff).
pub fn a2_migration() -> cendekia_store::Migration {
    cendekia_store::Migration {
        agent: "a2",
        version: 1,
        name: "discovery",
        sql: include_str!("../../cendekia-store/migrations/a2/0001_discovery.sql"),
    }
}

/// Menyimpan/memperbarui satu `Record` (JSON) dan indeks FTS5-nya.
pub fn upsert_record(store: &Store, rec: &cendekia_types::Record) -> Result<()> {
    let json = serde_json::to_string(rec).map_err(|e| Error::Storage(e.to_string()))?;
    let kind = serde_json::to_value(rec.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "other".into());
    store
        .with_conn(|conn| {
            conn.execute(
                "INSERT INTO disc_records (id_internal, kind, title, year, doi, record_json, fetched_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
                 ON CONFLICT(id_internal) DO UPDATE SET kind=excluded.kind, title=excluded.title, \
                 year=excluded.year, doi=excluded.doi, record_json=excluded.record_json, \
                 fetched_at=excluded.fetched_at",
                params![
                    rec.id_internal,
                    kind,
                    rec.title,
                    rec.year,
                    rec.doi,
                    json,
                    rec.fetched_at
                ],
            )?;
            for (provider, sid) in &rec.source_ids {
                conn.execute(
                    "INSERT INTO disc_record_sources (record_id, provider, source_id, fetched_at) \
                     VALUES (?1, ?2, ?3, ?4) \
                     ON CONFLICT(record_id, provider) DO UPDATE SET source_id=excluded.source_id, fetched_at=excluded.fetched_at",
                    params![rec.id_internal, provider, sid, rec.fetched_at],
                )?;
            }
            conn.execute(
                "DELETE FROM disc_authors WHERE record_id = ?1",
                params![rec.id_internal],
            )?;
            for (i, a) in rec.authors.iter().enumerate() {
                conn.execute(
                    "INSERT INTO disc_authors (record_id, name, orcid, country, position) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![rec.id_internal, a.name, a.orcid, a.country, i as i64],
                )?;
            }
            replace_fts(conn, rec)?;
            Ok(())
        })
        .map_err(|e| match e {
            Error::Storage(_) => e,
            other => Error::Storage(other.to_string()),
        })
}

fn replace_fts(conn: &rusqlite::Connection, rec: &cendekia_types::Record) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM disc_records_fts WHERE record_id = ?1",
        params![rec.id_internal],
    )?;
    let body = format!(
        "{} {}",
        rec.title,
        rec.r#abstract.clone().unwrap_or_default()
    );
    let folded = normalize::fold_title(&body);
    conn.execute(
        "INSERT INTO disc_records_fts (title, abstract, record_id) VALUES (?1, ?2, ?3)",
        params![normalize::fold_title(&rec.title), folded, rec.id_internal],
    )?;
    Ok(())
}

/// Menyimpan banyak rekaman sekaligus.
pub fn upsert_records(store: &Store, recs: &[cendekia_types::Record]) -> Result<usize> {
    let mut n = 0usize;
    for r in recs {
        upsert_record(store, r)?;
        n += 1;
    }
    Ok(n)
}

/// Membaca satu rekaman dari cache.
pub fn get_record(store: &Store, id_internal: &str) -> Result<Option<cendekia_types::Record>> {
    let raw: Option<String> = store.with_conn(|conn| {
        conn.query_row(
            "SELECT record_json FROM disc_records WHERE id_internal = ?1",
            params![id_internal],
            |row| row.get::<_, String>(0),
        )
        .optional()
    })?;
    match raw {
        Some(j) => serde_json::from_str(&j)
            .map(Some)
            .map_err(|e| Error::Storage(e.to_string())),
        None => Ok(None),
    }
}

/// Mencari rekaman di cache berdasarkan DOI.
pub fn get_record_by_doi(store: &Store, doi: &str) -> Result<Option<cendekia_types::Record>> {
    let raw: Option<String> = store.with_conn(|conn| {
        conn.query_row(
            "SELECT record_json FROM disc_records WHERE doi = ?1 ORDER BY fetched_at DESC LIMIT 1",
            params![doi.trim().to_ascii_lowercase()],
            |row| row.get::<_, String>(0),
        )
        .optional()
    })?;
    match raw {
        Some(j) => serde_json::from_str(&j)
            .map(Some)
            .map_err(|e| Error::Storage(e.to_string())),
        None => Ok(None),
    }
}

/// Pencarian FTS5 atas judul/abstrak yang tersimpan; mengembalikan (id_internal, bm25 positif).
pub fn fts_search(store: &Store, text: &str, limit: u32) -> Result<Vec<(String, f64)>> {
    let tokens = normalize::content_tokens(text);
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let match_expr = tokens
        .iter()
        .take(12)
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" OR ");
    let lim = limit.clamp(1, 200) as i64;
    store.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT record_id, -bm25(disc_records_fts) AS score FROM disc_records_fts \
                 WHERE disc_records_fts MATCH ?1 ORDER BY score DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![match_expr, lim], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (id, score) = r?;
            if !id.is_empty() {
                out.push((id, score));
            }
        }
        Ok(out)
    })
}

/// Menghapus rekaman yang lebih tua dari `cutoff` (GC cache).
pub fn prune_records(store: &Store, cutoff: i64) -> Result<usize> {
    store.with_conn(|conn| {
        let ids: Vec<String> = {
            let mut stmt =
                conn.prepare("SELECT id_internal FROM disc_records WHERE fetched_at < ?1")?;
            let rows = stmt.query_map(params![cutoff], |r| r.get::<_, String>(0))?;
            rows.filter_map(std::result::Result::ok).collect()
        };
        for id in &ids {
            conn.execute(
                "DELETE FROM disc_records_fts WHERE record_id = ?1",
                params![id],
            )?;
            conn.execute(
                "DELETE FROM disc_records WHERE id_internal = ?1",
                params![id],
            )?;
            conn.execute(
                "DELETE FROM disc_record_sources WHERE record_id = ?1",
                params![id],
            )?;
            conn.execute("DELETE FROM disc_authors WHERE record_id = ?1", params![id])?;
        }
        Ok(ids.len())
    })
}

/// Mencatat riwayat pencarian (dedup teks berurutan: teks sama menimpa waktu).
pub fn record_history(store: &Store, text: &str, limit: usize) -> Result<()> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(());
    }
    // Waktu monoton naik per panggilan agar dua pencarian berurutan tidak bertabrakan pada
    // detik yang sama (ORDER BY searched_at DESC harus stabil).
    let ts = store.with_conn(|conn| {
        let prev: Option<i64> = conn
            .query_row(
                "SELECT MAX(searched_at) FROM disc_search_history",
                [],
                |r| r.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten();
        Ok(prev.unwrap_or(0).max(now() - 1) + 1)
    })?;
    store.with_conn(|conn| {
        conn.execute(
            "DELETE FROM disc_search_history WHERE text = ?1",
            params![t],
        )?;
        conn.execute(
            "INSERT INTO disc_search_history (text, searched_at) VALUES (?1, ?2)",
            params![t, ts],
        )?;
        conn.execute(
            "DELETE FROM disc_search_history WHERE id NOT IN \
                 (SELECT id FROM disc_search_history ORDER BY searched_at DESC LIMIT ?1)",
            params![limit as i64],
        )?;
        Ok(())
    })
}

/// Riwayat pencarian terbaru (teks, waktu).
pub fn history(store: &Store, limit: usize) -> Result<Vec<(String, i64)>> {
    store.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT text, searched_at FROM disc_search_history ORDER BY searched_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

/// Menghapus satu riwayat atau seluruh riwayat.
pub fn delete_history(store: &Store, text: Option<&str>) -> Result<()> {
    store.with_conn(|conn| {
        match text {
            Some(t) => conn.execute(
                "DELETE FROM disc_search_history WHERE text = ?1",
                params![t],
            )?,
            None => conn.execute("DELETE FROM disc_search_history", [])?,
        };
        Ok(())
    })
}

/// Pencarian tersimpan (F43).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedSearch {
    pub id: String,
    pub name: String,
    pub text: String,
    pub query_json: String,
    pub created_at: i64,
}

/// ID stabil dari teks kueri (FNV-1a 64-bit, heksadesimal).
pub fn stable_id(prefix: &str, text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in text.trim().to_lowercase().as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{prefix}-{hash:016x}")
}

pub fn save_search(store: &Store, name: &str, text: &str, query_json: &str) -> Result<SavedSearch> {
    let id = stable_id("s", text);
    let created = now();
    store.with_conn(|conn| {
        conn.execute(
            "INSERT INTO disc_saved_searches (id, name, text, query_json, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name, query_json=excluded.query_json",
            params![id, name, text.trim(), query_json, created],
        )?;
        Ok(())
    })?;
    Ok(SavedSearch {
        id,
        name: name.to_string(),
        text: text.trim().to_string(),
        query_json: query_json.to_string(),
        created_at: created,
    })
}

pub fn saved_searches(store: &Store) -> Result<Vec<SavedSearch>> {
    store
        .with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, text, query_json, created_at FROM disc_saved_searches ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(SavedSearch {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    text: r.get(2)?,
                    query_json: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
}

pub fn delete_saved_search(store: &Store, id: &str) -> Result<()> {
    store.with_conn(|conn| {
        conn.execute("DELETE FROM disc_saved_searches WHERE id = ?1", params![id])?;
        conn.execute("DELETE FROM disc_alerts WHERE saved_id = ?1", params![id])?;
        Ok(())
    })
}

/// Alert (F43): pembaruan berkala untuk pencarian tersimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub id: String,
    pub saved_id: String,
    pub every_hours: i64,
    pub enabled: bool,
    pub last_run_at: Option<i64>,
    pub created_at: i64,
}

pub fn upsert_alert(
    store: &Store,
    saved_id: &str,
    every_hours: i64,
    enabled: bool,
) -> Result<Alert> {
    let id = format!("a-{saved_id}");
    let created = now();
    let hours = every_hours.clamp(1, 24 * 7);
    store
        .with_conn(|conn| {
            conn.execute(
                "INSERT INTO disc_alerts (id, saved_id, every_hours, enabled, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(id) DO UPDATE SET every_hours=excluded.every_hours, enabled=excluded.enabled",
                params![id, saved_id, hours, if enabled { 1 } else { 0 }, created],
            )?;
            Ok(())
        })
        ?;
    Ok(Alert {
        id,
        saved_id: saved_id.to_string(),
        every_hours: hours,
        enabled,
        last_run_at: None,
        created_at: created,
    })
}

pub fn alerts(store: &Store) -> Result<Vec<Alert>> {
    store
        .with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, saved_id, every_hours, enabled, last_run_at, created_at FROM disc_alerts ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(Alert {
                    id: r.get(0)?,
                    saved_id: r.get(1)?,
                    every_hours: r.get(2)?,
                    enabled: r.get::<_, i64>(3)? != 0,
                    last_run_at: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
}

pub fn delete_alert(store: &Store, id: &str) -> Result<()> {
    store.with_conn(|conn| {
        conn.execute("DELETE FROM disc_alerts WHERE id = ?1", params![id])?;
        conn.execute(
            "DELETE FROM disc_seen_results WHERE alert_id = ?1",
            params![id],
        )?;
        Ok(())
    })
}

/// Mencatat hasil yang sudah dilihat alert; mengembalikan `true` untuk hasil baru.
pub fn mark_seen(store: &Store, alert_id: &str, record_id: &str) -> Result<bool> {
    store
        .with_conn(|conn| {
            let exists: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM disc_seen_results WHERE alert_id = ?1 AND record_id = ?2",
                    params![alert_id, record_id],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_some() {
                return Ok(false);
            }
            conn.execute(
                "INSERT INTO disc_seen_results (alert_id, record_id, is_new, seen_at) VALUES (?1, ?2, 1, ?3)",
                params![alert_id, record_id, now()],
            )?;
            Ok(true)
        })
}

/// Memperbarui waktu jalan terakhir sebuah alert.
pub fn touch_alert(store: &Store, alert_id: &str) -> Result<()> {
    store.with_conn(|conn| {
        conn.execute(
            "UPDATE disc_alerts SET last_run_at = ?1 WHERE id = ?2",
            params![now(), alert_id],
        )?;
        Ok(())
    })
}

/// Status sumber terakhir (JSON `SourceStatus`) untuk layar Pengaturan → Sumber.
pub fn save_source_status(store: &Store, provider: &str, status_json: &str) -> Result<()> {
    store
        .with_conn(|conn| {
            conn.execute(
                "INSERT INTO disc_sources_status (provider, status_json, checked_at) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(provider) DO UPDATE SET status_json=excluded.status_json, checked_at=excluded.checked_at",
                params![provider, status_json, now()],
            )?;
            Ok(())
        })
}

pub fn source_statuses(store: &Store) -> Result<Vec<(String, String, i64)>> {
    store.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT provider, status_json, checked_at FROM disc_sources_status ORDER BY provider",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

/// Preferensi `disc_prefs` (mis. frekuensi alert bawaan).
pub fn set_pref(store: &Store, key: &str, value: &str) -> Result<()> {
    store.with_conn(|conn| {
        conn.execute(
            "INSERT INTO disc_prefs (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    })
}

pub fn get_pref(store: &Store, key: &str) -> Result<Option<String>> {
    store.with_conn(|conn| {
        conn.query_row(
            "SELECT value FROM disc_prefs WHERE key = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .optional()
    })
}

/// Kunci preferensi untuk urutan prioritas sumber (daftar ID dipisah koma).
pub const PREF_SOURCE_ORDER: &str = "discovery_source_order";
/// Kunci preferensi untuk sumber yang dinonaktifkan (daftar ID dipisah koma).
pub const PREF_SOURCES_DISABLED: &str = "discovery_sources_disabled";
/// Kunci preferensi untuk batas waktu per penyedia (detik).
pub const PREF_SOURCE_TIMEOUT: &str = "discovery_source_timeout";
/// Batas waktu penyedia bawaan (detik) sama dengan `engine::PROVIDER_TIMEOUT_SECS`.
pub const DEFAULT_SOURCE_TIMEOUT_SECS: u64 = 20;
/// Rentang batas waktu yang diterima (detik).
pub const MIN_SOURCE_TIMEOUT_SECS: u64 = 5;
pub const MAX_SOURCE_TIMEOUT_SECS: u64 = 60;

/// Daftar ID dari preferensi dipisah koma (tanpa entri kosong/duplikat).
fn csv_pref(store: &Store, key: &str) -> Result<Vec<String>> {
    let raw = get_pref(store, key)?.unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(',') {
        let id = part.trim().to_string();
        if !id.is_empty() && !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

fn write_csv_pref(store: &Store, key: &str, ids: &[String]) -> Result<()> {
    let mut clean: Vec<&str> = Vec::new();
    for id in ids {
        let t = id.trim();
        if !t.is_empty() && !clean.contains(&t) {
            clean.push(t);
        }
    }
    set_pref(store, key, &clean.join(","))
}

/// Urutan prioritas sumber yang disimpan pengguna (indeks 0 = paling diutamakan).
pub fn source_order(store: &Store) -> Result<Vec<String>> {
    csv_pref(store, PREF_SOURCE_ORDER)
}

/// Menyimpan urutan prioritas sumber; urutan ini dipakai fan-out `engine`.
pub fn set_source_order(store: &Store, ids: &[String]) -> Result<()> {
    write_csv_pref(store, PREF_SOURCE_ORDER, ids)
}

/// Sumber yang dinonaktifkan pengguna lewat Pengaturan → Sumber aktif.
pub fn disabled_sources(store: &Store) -> Result<Vec<String>> {
    csv_pref(store, PREF_SOURCES_DISABLED)
}

/// Menyalakan/mematikan satu sumber di preferensi (id disimpan dalam huruf kecil).
pub fn set_source_enabled(store: &Store, id: &str, enabled: bool) -> Result<()> {
    let id = id.trim().to_ascii_lowercase();
    if id.is_empty() {
        return Err(Error::Invalid("id sumber kosong".into()));
    }
    let mut ids = disabled_sources(store)?;
    ids.retain(|x| x != &id);
    if !enabled {
        ids.push(id);
    }
    write_csv_pref(store, PREF_SOURCES_DISABLED, &ids)
}

/// Batas waktu per penyedia (detik) dari preferensi; default 20, dijepit 5–60.
pub fn source_timeout(store: &Store) -> Result<u64> {
    Ok(get_pref(store, PREF_SOURCE_TIMEOUT)?
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|v| v.clamp(MIN_SOURCE_TIMEOUT_SECS, MAX_SOURCE_TIMEOUT_SECS))
        .unwrap_or(DEFAULT_SOURCE_TIMEOUT_SECS))
}

/// Menyimpan batas waktu per penyedia (detik, dijepit 5–60).
pub fn set_source_timeout(store: &Store, seconds: u64) -> Result<u64> {
    let secs = seconds.clamp(MIN_SOURCE_TIMEOUT_SECS, MAX_SOURCE_TIMEOUT_SECS);
    set_pref(store, PREF_SOURCE_TIMEOUT, &secs.to_string())?;
    Ok(secs)
}

/// Menghapus seluruh data domain penemuan (dipakai `DataPorter::wipe`).
pub fn wipe_all(store: &Store) -> Result<()> {
    store.with_conn(|conn| {
        let tx = conn.unchecked_transaction()?;
        for t in [
            "disc_records_fts",
            "disc_records",
            "disc_record_sources",
            "disc_authors",
            "disc_search_history",
            "disc_saved_searches",
            "disc_alerts",
            "disc_seen_results",
            "disc_retraction_checks",
            "disc_link_checks",
            "disc_sources_status",
            "disc_prefs",
        ] {
            tx.execute(&format!("DELETE FROM {t}"), [])?;
        }
        tx.commit()?;
        Ok(())
    })
}

/// Menyimpan pemeriksaan retraksi (DOI → status JSON) untuk cache 24 jam.
pub fn save_retraction(store: &Store, doi: &str, status_json: &str) -> Result<()> {
    store
        .with_conn(|conn| {
            conn.execute(
                "INSERT INTO disc_retraction_checks (doi, status_json, checked_at) VALUES (?1, ?2, ?3) \
                 ON CONFLICT(doi) DO UPDATE SET status_json=excluded.status_json, checked_at=excluded.checked_at",
                params![doi.trim().to_ascii_lowercase(), status_json, now()],
            )?;
            Ok(())
        })
}

/// Membaca cache retraksi bila belum kedaluwarsa (`max_age_secs`).
pub fn get_retraction(
    store: &Store,
    doi: &str,
    max_age_secs: i64,
) -> Result<Option<(String, i64)>> {
    let cutoff = now() - max_age_secs;
    store
        .with_conn(|conn| {
            conn.query_row(
                "SELECT status_json, checked_at FROM disc_retraction_checks WHERE doi = ?1 AND checked_at >= ?2",
                params![doi.trim().to_ascii_lowercase(), cutoff],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()
        })
}

/// Menyimpan status tautan (F11).
pub fn save_link_check(
    store: &Store,
    url: &str,
    health_json: &str,
    archive_url: Option<&str>,
) -> Result<()> {
    store
        .with_conn(|conn| {
            conn.execute(
                "INSERT INTO disc_link_checks (url, health_json, archive_url, checked_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT(url) DO UPDATE SET health_json=excluded.health_json, \
                 archive_url=COALESCE(excluded.archive_url, disc_link_checks.archive_url), checked_at=excluded.checked_at",
                params![url, health_json, archive_url, now()],
            )?;
            Ok(())
        })
}

pub fn get_link_check(
    store: &Store,
    url: &str,
    max_age_secs: i64,
) -> Result<Option<(String, Option<String>, i64)>> {
    let cutoff = now() - max_age_secs;
    store
        .with_conn(|conn| {
            conn.query_row(
                "SELECT health_json, archive_url, checked_at FROM disc_link_checks WHERE url = ?1 AND checked_at >= ?2",
                params![url, cutoff],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)),
            )
            .optional()
        })
}

/// Pencarian ID untuk `SearchHandle` (bilangan naik sederhana dari waktu).
pub fn next_handle() -> SearchHandle {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    SearchHandle {
        id: ((now() as u64) << 16) ^ seq,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_store::MIGRATIONS;
    use cendekia_types::{Kind, Record};

    fn memory_store() -> Store {
        let mut migrations: Vec<cendekia_store::Migration> = MIGRATIONS
            .iter()
            .map(|x| cendekia_store::Migration {
                agent: x.agent,
                version: x.version,
                name: x.name,
                sql: x.sql,
            })
            .collect();
        migrations.push(a2_migration());
        Store::open_in_memory(&migrations).expect("store")
    }

    fn rec(id: &str, title: &str) -> Record {
        Record {
            id_internal: id.to_string(),
            kind: Kind::Article,
            title: title.to_string(),
            r#abstract: Some("Studi tentang kredit mikro di Aceh.".into()),
            fetched_at: 10,
            source_ids: [("openalex".to_string(), id.to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn upsert_and_get_record_roundtrip() {
        let store = memory_store();
        let r = rec("doi:10.1/a", "Kredit Mikro Aceh");
        upsert_record(&store, &r).expect("upsert");
        let got = get_record(&store, "doi:10.1/a")
            .expect("get")
            .expect("some");
        assert_eq!(got.title, "Kredit Mikro Aceh");
        assert_eq!(got.authors.len(), 0);
        // idempoten
        upsert_record(&store, &r).expect("upsert2");
        assert_eq!(
            get_record(&store, "doi:10.1/a")
                .unwrap()
                .unwrap()
                .id_internal,
            "doi:10.1/a"
        );
    }

    #[test]
    fn fts_search_returns_bm25_scores() {
        let store = memory_store();
        upsert_record(&store, &rec("a", "Kredit Mikro di Aceh")).unwrap();
        // Rekaman `b` tanpa abstrak: abstrak bawaan `rec()` memuat "kredit mikro" untuk semua.
        let mut b = rec("b", "Budidaya Padi Sawah");
        b.r#abstract = None;
        upsert_record(&store, &b).unwrap();
        let hits = fts_search(&store, "kredit mikro", 10).unwrap();
        assert_eq!(hits.len(), 1, "hits={:?}", hits);
        assert_eq!(hits[0].0, "a");
        assert!(hits[0].1 > 0.0);
        assert!(fts_search(&store, "yang di", 10).unwrap().is_empty());
    }

    #[test]
    fn history_dedups_and_orders() {
        let store = memory_store();
        record_history(&store, "kredit mikro", 10).unwrap();
        record_history(&store, "padi sawah", 10).unwrap();
        record_history(&store, "kredit mikro", 10).unwrap();
        let h = history(&store, 10).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].0, "kredit mikro");
        delete_history(&store, None).unwrap();
        assert!(history(&store, 10).unwrap().is_empty());
    }

    #[test]
    fn saved_searches_and_alerts_lifecycle() {
        let store = memory_store();
        let s = save_search(&store, "Pantau", "kredit mikro", "{}").unwrap();
        assert!(s.id.starts_with("s-"));
        let a = upsert_alert(&store, &s.id, 12, true).unwrap();
        assert_eq!(a.every_hours, 12);
        assert!(mark_seen(&store, &a.id, "doi:10.1/a").unwrap());
        assert!(!mark_seen(&store, &a.id, "doi:10.1/a").unwrap());
        touch_alert(&store, &a.id).unwrap();
        assert_eq!(alerts(&store).unwrap().len(), 1);
        delete_saved_search(&store, &s.id).unwrap();
        assert!(saved_searches(&store).unwrap().is_empty());
        assert!(alerts(&store).unwrap().is_empty());
    }

    #[test]
    fn source_prefs_order_enabled_and_timeout() {
        let store = memory_store();
        // Bawaan: urutan kosong, semua aktif, timeout 20 detik.
        assert!(source_order(&store).unwrap().is_empty());
        assert!(disabled_sources(&store).unwrap().is_empty());
        assert_eq!(source_timeout(&store).unwrap(), DEFAULT_SOURCE_TIMEOUT_SECS);
        // Urutan prioritas: trim, buang kosong & duplikat.
        let raw_ids: Vec<String> = vec![
            " crossref ".into(),
            "".into(),
            "openalex".into(),
            "crossref".into(),
        ];
        set_source_order(&store, &raw_ids).unwrap();
        assert_eq!(source_order(&store).unwrap(), vec!["crossref", "openalex"]);
        // Sakelar sumber: nonaktifkan lalu aktifkan lagi.
        set_source_enabled(&store, "DOAJ", false).unwrap();
        set_source_enabled(&store, "openalex", false).unwrap();
        assert_eq!(disabled_sources(&store).unwrap(), vec!["doaj", "openalex"]);
        set_source_enabled(&store, "doaj", true).unwrap();
        assert_eq!(disabled_sources(&store).unwrap(), vec!["openalex"]);
        assert!(set_source_enabled(&store, "  ", false).is_err());
        // Timeout dijepit 5–60 detik.
        assert_eq!(
            set_source_timeout(&store, 1).unwrap(),
            MIN_SOURCE_TIMEOUT_SECS
        );
        assert_eq!(source_timeout(&store).unwrap(), MIN_SOURCE_TIMEOUT_SECS);
        assert_eq!(
            set_source_timeout(&store, 999).unwrap(),
            MAX_SOURCE_TIMEOUT_SECS
        );
        set_pref(&store, PREF_SOURCE_TIMEOUT, "bukan-angka").unwrap();
        assert_ne!(source_timeout(&store).unwrap(), 0);
        assert_eq!(source_timeout(&store).unwrap(), DEFAULT_SOURCE_TIMEOUT_SECS);
        // Wipe menghapus semuanya.
        wipe_all(&store).unwrap();
        assert!(source_order(&store).unwrap().is_empty());
        assert!(disabled_sources(&store).unwrap().is_empty());
    }

    #[test]
    fn prefs_and_status_roundtrip() {
        let store = memory_store();
        set_pref(&store, "alert_hours", "24").unwrap();
        assert_eq!(
            get_pref(&store, "alert_hours").unwrap().as_deref(),
            Some("24")
        );
        save_source_status(&store, "openalex", "{\"ok\":true}").unwrap();
        assert_eq!(source_statuses(&store).unwrap().len(), 1);
        save_retraction(&store, "10.1/a", "{\"status\":\"none\"}").unwrap();
        assert!(get_retraction(&store, "10.1/a", 60).unwrap().is_some());
        assert!(get_retraction(&store, "10.1/a", -1).unwrap().is_none());
        save_link_check(
            &store,
            "https://x.test/a",
            "{\"alive\":true}",
            Some("https://web.archive.org/x"),
        )
        .unwrap();
        assert!(get_link_check(&store, "https://x.test/a", 60)
            .unwrap()
            .is_some());
        wipe_all(&store).unwrap();
        assert!(get_pref(&store, "alert_hours").unwrap().is_none());
    }
}
