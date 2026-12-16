//! Cache SQLite untuk `disc_link_checks` dan `disc_retraction_checks` (dimiliki crate
//! `cendekia-quality` juga; akses lewat SQL langsung agar tidak ada ketergantungan silang).

use cendekia_store::Store;
use cendekia_types::Result;
use rusqlite::{params, OptionalExtension};

/// Menyimpan status tautan (JSON `LinkHealth`) dan URL arsip opsional.
pub fn save_link_check(
    store: &Store,
    url: &str,
    health_json: &str,
    archive_url: Option<&str>,
) -> Result<()> {
    let now = cendekia_net::now_unix();
    store
        .with_conn(|conn| {
            conn.execute(
                "INSERT INTO disc_link_checks (url, health_json, archive_url, checked_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT(url) DO UPDATE SET health_json=excluded.health_json, \
                 archive_url=COALESCE(excluded.archive_url, disc_link_checks.archive_url), checked_at=excluded.checked_at",
                params![url, health_json, archive_url, now],
            )?;
            Ok(())
        })
}

/// Membaca cache pemeriksaan tautan bila belum kedaluwarsa.
pub fn get_link_check(
    store: &Store,
    url: &str,
    max_age_secs: i64,
) -> Result<Option<(String, Option<String>, i64)>> {
    let cutoff = cendekia_net::now_unix() - max_age_secs;
    store
        .with_conn(|conn| {
            conn.query_row(
                "SELECT health_json, archive_url, checked_at FROM disc_link_checks WHERE url = ?1 AND checked_at >= ?2",
                params![url, cutoff],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()
        })
}

/// Baris pemeriksaan tautan: (url, health_json, archive_url, checked_at).
pub type LinkCheckRow = (String, String, Option<String>, i64);

/// Semua entri pemeriksaan tautan (untuk layar Tautan mati).
pub fn all_link_checks(store: &Store) -> Result<Vec<LinkCheckRow>> {
    store
        .with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT url, health_json, archive_url, checked_at FROM disc_link_checks ORDER BY checked_at DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
}

/// Menghapus pemeriksaan tautan untuk satu URL.
pub fn delete_link_check(store: &Store, url: &str) -> Result<()> {
    store.with_conn(|conn| {
        conn.execute("DELETE FROM disc_link_checks WHERE url = ?1", params![url])?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_store::MIGRATIONS;

    fn store() -> Store {
        let mut m: Vec<cendekia_store::Migration> = MIGRATIONS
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
        Store::open_in_memory(&m).expect("store")
    }

    #[test]
    fn link_check_roundtrip_and_archive_coalesce() {
        let s = store();
        save_link_check(&s, "https://x.test/a", "{\"Dead\":{\"status\":404}}", None).unwrap();
        save_link_check(
            &s,
            "https://x.test/a",
            "{\"Dead\":{\"status\":404}}",
            Some("https://web.archive.org/x"),
        )
        .unwrap();
        let (h, arch, _) = get_link_check(&s, "https://x.test/a", 3600)
            .unwrap()
            .expect("row");
        assert!(h.contains("Dead"));
        assert_eq!(arch.as_deref(), Some("https://web.archive.org/x"));
        // Update tanpa arsip mempertahankan arsip lama.
        save_link_check(&s, "https://x.test/a", "{\"Alive\":{\"status\":200}}", None).unwrap();
        let (h2, arch2, _) = get_link_check(&s, "https://x.test/a", 3600)
            .unwrap()
            .expect("row2");
        assert!(h2.contains("Alive"));
        assert_eq!(arch2.as_deref(), Some("https://web.archive.org/x"));
        assert_eq!(all_link_checks(&s).unwrap().len(), 1);
        delete_link_check(&s, "https://x.test/a").unwrap();
        assert!(all_link_checks(&s).unwrap().is_empty());
    }
}
