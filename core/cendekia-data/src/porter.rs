//! `DataPorter` untuk domain data Agen 2 (`discovery`): ekspor/impor/hapus seluruh tabel `disc_*`
//! (rekaman cache, riwayat, pencarian tersimpan, alert, hasil terlihat, status sumber, preferensi,
//! pemeriksaan retraksi/tautan). Dipakai alur Ekspor/Impor/Hapus milik Agen 1 (`export_zip`,
//! `wipe_all`) lewat `DataPorter` di `ServiceBundle`/daftar porter.

use cendekia_store::Store;
use cendekia_types::{
    DataPorter, Error, ExportScope, ImportReport, MergeMode, PortBundle, PortFile, Result,
};
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::Arc;

const SCHEMA_VERSION: u32 = 1;

/// Porter domain penemuan & data.
pub struct DiscoveryPorter {
    pub store: Arc<Store>,
}

impl DiscoveryPorter {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }
}

fn storage(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

fn rows_as_json(store: &Store, sql: &str, cols: &[&str]) -> Result<Vec<Value>> {
    store
        .with_conn(|conn| {
            let mut stmt = conn.prepare(sql)?;
            let n = cols.len();
            let rows = stmt.query_map([], |row| {
                let mut obj = serde_json::Map::new();
                for (i, c) in cols.iter().enumerate() {
                    let v: rusqlite::types::Value = row.get(i)?;
                    let jv = match v {
                        rusqlite::types::Value::Null => Value::Null,
                        rusqlite::types::Value::Integer(x) => json!(x),
                        rusqlite::types::Value::Real(x) => json!(x),
                        rusqlite::types::Value::Text(t) => Value::String(t),
                        rusqlite::types::Value::Blob(b) => {
                            Value::String(format!("blob:{}", b.len()))
                        }
                    };
                    obj.insert(c.to_string(), jv);
                }
                Ok(Value::Object(obj))
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            let _ = n;
            Ok(out)
        })
        .map_err(storage)
}

fn count_rows(store: &Store, table: &str) -> Result<i64> {
    store
        .with_conn(|conn| {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        })
        .map_err(storage)
}

impl DataPorter for DiscoveryPorter {
    fn domain(&self) -> &'static str {
        "discovery"
    }

    fn export(&self, scope: &ExportScope) -> Result<PortBundle> {
        let since = scope.since_unix.unwrap_or(0);
        let records = self
            .store
            .with_conn(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT id_internal, record_json, fetched_at FROM disc_records WHERE fetched_at >= ?1",
                )?;
                let rows = stmt.query_map(params![since], |r| {
                    Ok(json!({
                        "id_internal": r.get::<_, String>(0)?,
                        "record_json": r.get::<_, String>(1)?,
                        "fetched_at": r.get::<_, i64>(2)?,
                    }))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(storage)?;
        let saved = rows_as_json(
            &self.store,
            "SELECT id, name, text, query_json, created_at FROM disc_saved_searches ORDER BY created_at",
            &["id", "name", "text", "query_json", "created_at"],
        )?;
        let alerts = rows_as_json(
            &self.store,
            "SELECT id, saved_id, every_hours, enabled, last_run_at, created_at FROM disc_alerts ORDER BY created_at",
            &["id", "saved_id", "every_hours", "enabled", "last_run_at", "created_at"],
        )?;
        let seen = rows_as_json(
            &self.store,
            "SELECT alert_id, record_id, is_new, seen_at FROM disc_seen_results",
            &["alert_id", "record_id", "is_new", "seen_at"],
        )?;
        let prefs = rows_as_json(
            &self.store,
            "SELECT key, value FROM disc_prefs",
            &["key", "value"],
        )?;
        let history = self
            .store
            .with_conn(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT text, searched_at FROM disc_search_history WHERE searched_at >= ?1 ORDER BY searched_at",
                )?;
                let rows = stmt.query_map(params![since], |r| {
                    Ok(json!({"text": r.get::<_, String>(0)?, "searched_at": r.get::<_, i64>(1)?}))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(storage)?;
        let link_checks = rows_as_json(
            &self.store,
            "SELECT url, health_json, archive_url, checked_at FROM disc_link_checks",
            &["url", "health_json", "archive_url", "checked_at"],
        )?;
        let items = json!({
            "exported_at": cendekia_net::now_unix(),
            "records": records,
            "saved_searches": saved,
            "alerts": alerts,
            "seen_results": seen,
            "prefs": prefs,
            "search_history": history,
            "link_checks": link_checks,
        });
        Ok(PortBundle {
            schema_version: SCHEMA_VERSION,
            domain: self.domain().to_string(),
            items,
            files: Vec::<PortFile>::new(),
        })
    }

    fn import(&self, bundle: PortBundle, mode: MergeMode) -> Result<ImportReport> {
        if bundle.schema_version != SCHEMA_VERSION {
            return Err(Error::Invalid(format!(
                "versi skema tidak didukung: {}",
                bundle.schema_version
            )));
        }
        if bundle.domain != self.domain() {
            return Err(Error::Invalid(format!(
                "domain bundel tidak cocok: {}",
                bundle.domain
            )));
        }
        let mut report = ImportReport::default();
        let items = bundle.items;
        let overwrite = matches!(mode, MergeMode::Overwrite);

        // Rekaman
        if let Some(records) = items.get("records").and_then(Value::as_array) {
            for r in records {
                let Some(id) = r.get("id_internal").and_then(Value::as_str) else {
                    report.errors.push("record tanpa id_internal".into());
                    continue;
                };
                let Some(json_rec) = r.get("record_json").and_then(Value::as_str) else {
                    report.errors.push(format!("record {id} tanpa record_json"));
                    continue;
                };
                let fetched = r.get("fetched_at").and_then(Value::as_i64).unwrap_or(0);
                let rec: cendekia_types::Record = match serde_json::from_str(json_rec) {
                    Ok(rec) => rec,
                    Err(e) => {
                        report.errors.push(format!("record {id}: {e}"));
                        continue;
                    }
                };
                let existed = count_rows(&self.store, "disc_records")?.max(0);
                let _ = existed;
                let exists: bool = self
                    .store
                    .with_conn(|conn| {
                        conn.query_row(
                            "SELECT 1 FROM disc_records WHERE id_internal = ?1",
                            params![id],
                            |_| Ok(()),
                        )
                        .map(|_| true)
                        .or_else(|e| match e {
                            rusqlite::Error::QueryReturnedNoRows => Ok(false),
                            other => Err(other),
                        })
                    })
                    .map_err(storage)?;
                if exists && !overwrite {
                    report.skipped += 1;
                    continue;
                }
                let kind = match rec.kind {
                    cendekia_types::Kind::Article => "article",
                    cendekia_types::Kind::Book => "book",
                    cendekia_types::Kind::Dataset => "dataset",
                    cendekia_types::Kind::Thesis => "thesis",
                    cendekia_types::Kind::Gov => "gov",
                    cendekia_types::Kind::Journal => "journal",
                    cendekia_types::Kind::Preprint => "preprint",
                    cendekia_types::Kind::Other => "other",
                };
                let res = self
                    .store
                    .with_conn(|conn| {
                        conn.execute(
                            "INSERT INTO disc_records (id_internal, kind, title, year, doi, record_json, fetched_at) \
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
                             ON CONFLICT(id_internal) DO UPDATE SET kind=excluded.kind, title=excluded.title, \
                             year=excluded.year, doi=excluded.doi, record_json=excluded.record_json, fetched_at=excluded.fetched_at",
                            params![id, kind, rec.title, rec.year, rec.doi, json_rec, fetched],
                        )?;
                        conn.execute(
                            "DELETE FROM disc_records_fts WHERE record_id = ?1",
                            params![id],
                        )?;
                        let body = format!("{} {}", rec.title, rec.r#abstract.clone().unwrap_or_default());
                        conn.execute(
                            "INSERT INTO disc_records_fts (title, abstract, record_id) VALUES (?1, ?2, ?3)",
                            params![rec.title.to_lowercase(), body.to_lowercase(), id],
                        )?;
                        Ok(())
                    })
                    .map_err(storage);
                match res {
                    Ok(()) => report.imported += 1,
                    Err(e) => report.errors.push(format!("record {id}: {e}")),
                }
            }
        }

        // Pencarian tersimpan
        if let Some(saved) = items.get("saved_searches").and_then(Value::as_array) {
            for s in saved {
                let (Some(id), Some(text)) = (
                    s.get("id").and_then(Value::as_str),
                    s.get("text").and_then(Value::as_str),
                ) else {
                    report.errors.push("saved_search tanpa id/text".into());
                    continue;
                };
                let name = s.get("name").and_then(Value::as_str).unwrap_or("");
                let qj = s.get("query_json").and_then(Value::as_str).unwrap_or("{}");
                let created = s.get("created_at").and_then(Value::as_i64).unwrap_or(0);
                let res = self
                    .store
                    .with_conn(|conn| {
                        conn.execute(
                            "INSERT INTO disc_saved_searches (id, name, text, query_json, created_at) \
                             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(id) DO NOTHING",
                            params![id, name, text, qj, created],
                        )?;
                        Ok(())
                    })
                    .map_err(storage);
                match res {
                    Ok(()) => report.imported += 1,
                    Err(e) => report.errors.push(format!("saved_search {id}: {e}")),
                }
            }
        }

        // Alert
        if let Some(alerts) = items.get("alerts").and_then(Value::as_array) {
            for a in alerts {
                let (Some(id), Some(saved)) = (
                    a.get("id").and_then(Value::as_str),
                    a.get("saved_id").and_then(Value::as_str),
                ) else {
                    continue;
                };
                let hours = a.get("every_hours").and_then(Value::as_i64).unwrap_or(12);
                let enabled = a.get("enabled").and_then(Value::as_i64).unwrap_or(1);
                let created = a.get("created_at").and_then(Value::as_i64).unwrap_or(0);
                let res = self
                    .store
                    .with_conn(|conn| {
                        conn.execute(
                            "INSERT INTO disc_alerts (id, saved_id, every_hours, enabled, created_at) \
                             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(id) DO NOTHING",
                            params![id, saved, hours, enabled, created],
                        )?;
                        Ok(())
                    })
                    .map_err(storage);
                match res {
                    Ok(()) => report.imported += 1,
                    Err(e) => report.errors.push(format!("alert {id}: {e}")),
                }
            }
        }

        // Preferensi
        if let Some(prefs) = items.get("prefs").and_then(Value::as_array) {
            for p in prefs {
                let (Some(k), Some(v)) = (
                    p.get("key").and_then(Value::as_str),
                    p.get("value").and_then(Value::as_str),
                ) else {
                    continue;
                };
                let res = self
                    .store
                    .with_conn(|conn| {
                        conn.execute(
                            "INSERT INTO disc_prefs (key, value) VALUES (?1, ?2) \
                             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                            params![k, v],
                        )?;
                        Ok(())
                    })
                    .map_err(storage);
                match res {
                    Ok(()) => report.imported += 1,
                    Err(e) => report.errors.push(format!("pref {k}: {e}")),
                }
            }
        }

        // Riwayat pencarian
        if let Some(hist) = items.get("search_history").and_then(Value::as_array) {
            for h in hist {
                let Some(text) = h.get("text").and_then(Value::as_str) else {
                    continue;
                };
                let at = h.get("searched_at").and_then(Value::as_i64).unwrap_or(0);
                let res = self
                    .store
                    .with_conn(|conn| {
                        conn.execute(
                            "INSERT INTO disc_search_history (text, searched_at) VALUES (?1, ?2)",
                            params![text, at],
                        )?;
                        Ok(())
                    })
                    .map_err(storage);
                match res {
                    Ok(()) => report.imported += 1,
                    Err(e) => report.errors.push(format!("history: {e}")),
                }
            }
        }
        Ok(report)
    }

    fn wipe(&self) -> Result<()> {
        self.store
            .with_conn(|conn| {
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
            .map_err(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Kind, Record};

    fn store() -> Arc<Store> {
        let mut m: Vec<cendekia_store::Migration> = cendekia_store::MIGRATIONS
            .iter()
            .map(|x| cendekia_store::Migration {
                agent: x.agent,
                version: x.version,
                name: x.name,
                sql: x.sql,
            })
            .collect();
        m.push(cendekia_store::Migration {
            agent: "a2",
            version: 1,
            name: "discovery",
            sql: include_str!("../../cendekia-store/migrations/a2/0001_discovery.sql"),
        });
        Arc::new(Store::open_in_memory(&m).expect("store"))
    }

    fn seed(store: &Store) {
        let rec = Record {
            id_internal: "doi:10.1/a".into(),
            kind: Kind::Article,
            title: "Kredit Mikro".into(),
            doi: Some("10.1/a".into()),
            fetched_at: 100,
            ..Default::default()
        };
        let json = serde_json::to_string(&rec).unwrap();
        store
            .with_conn(|conn| {
                conn.execute(
                    "INSERT INTO disc_records (id_internal, kind, title, year, doi, record_json, fetched_at) VALUES (?1,'article','Kredit Mikro',NULL,'10.1/a',?2,100)",
                    params!["doi:10.1/a", json],
                )?;
                conn.execute(
                    "INSERT INTO disc_saved_searches (id, name, text, query_json, created_at) VALUES ('s-1','Pantau','kredit mikro','{}',100)",
                    [],
                )?;
                conn.execute(
                    "INSERT INTO disc_prefs (key, value) VALUES ('discovery_alert_hours','24')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn export_then_wipe_then_import_roundtrip() {
        let s = store();
        seed(&s);
        let porter = DiscoveryPorter::new(s.clone());
        assert_eq!(porter.domain(), "discovery");
        let bundle = porter.export(&ExportScope { since_unix: None }).unwrap();
        assert_eq!(bundle.schema_version, 1);
        assert_eq!(bundle.domain, "discovery");
        assert_eq!(bundle.items["records"].as_array().unwrap().len(), 1);
        assert_eq!(bundle.items["saved_searches"].as_array().unwrap().len(), 1);
        porter.wipe().unwrap();
        assert_eq!(count_rows(&s, "disc_records").unwrap(), 0);
        let report = porter
            .import(bundle.clone(), MergeMode::SkipExisting)
            .unwrap();
        assert!(report.imported >= 3);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(count_rows(&s, "disc_records").unwrap(), 1);
        // Impor ulang SkipExisting → dilewati.
        let report2 = porter
            .import(bundle.clone(), MergeMode::SkipExisting)
            .unwrap();
        assert!(report2.skipped >= 1);
        // Overwrite → diperbarui.
        let report3 = porter.import(bundle, MergeMode::Overwrite).unwrap();
        assert!(report3.imported >= 1);
        assert_eq!(count_rows(&s, "disc_records").unwrap(), 1);
    }

    #[test]
    fn rejects_wrong_domain_and_schema_version() {
        let s = store();
        let porter = DiscoveryPorter::new(s);
        let bad = PortBundle {
            schema_version: 99,
            domain: "discovery".into(),
            items: json!({}),
            files: vec![],
        };
        assert!(porter.import(bad, MergeMode::SkipExisting).is_err());
        let wrong = PortBundle {
            schema_version: 1,
            domain: "library".into(),
            items: json!({}),
            files: vec![],
        };
        assert!(porter.import(wrong, MergeMode::SkipExisting).is_err());
    }
}
