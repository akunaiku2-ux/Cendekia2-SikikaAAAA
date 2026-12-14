//! SQLite (WAL) dan pelari migrasi. Migrasi dijalankan per agen dari folder terpisah
//! `migrations/a1|a2|a3`, dicatat di `schema_versions(agent, version)`, forward-only dan idempoten.

use cendekia_types::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;

pub struct Migration {
    pub agent: &'static str,
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Seluruh migrasi terpasang. Agen 2 dan 3 menambahkan entri untuk folder `a2` dan `a3` mereka.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        agent: "a1",
        version: 1,
        name: "settings",
        sql: include_str!("../migrations/a1/0001_settings.sql"),
    },
    Migration {
        agent: "a1",
        version: 2,
        name: "http",
        sql: include_str!("../migrations/a1/0002_http.sql"),
    },
    Migration {
        agent: "a1",
        version: 3,
        name: "downloads",
        sql: include_str!("../migrations/a1/0003_downloads.sql"),
    },
    Migration {
        agent: "a1",
        version: 4,
        name: "opportunities",
        sql: include_str!("../migrations/a1/0004_opportunities.sql"),
    },
];

pub struct Store {
    conn: Mutex<Connection>,
}

fn storage<E: std::fmt::Display>(e: E) -> Error {
    Error::Storage(e.to_string())
}

impl Store {
    pub fn open(path: &Path, migrations: &[Migration]) -> Result<Self> {
        let conn = Connection::open(path).map_err(storage)?;
        Self::init(conn, migrations)
    }

    pub fn open_in_memory(migrations: &[Migration]) -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(storage)?;
        Self::init(conn, migrations)
    }

    fn init(mut conn: Connection, migrations: &[Migration]) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(storage)?;
        migrate(&mut conn, migrations)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| Error::Storage("connection lock poisoned".into()))?;
        f(&guard).map_err(storage)
    }
}

/// Menerapkan migrasi yang belum tercatat. Setiap migrasi berjalan dalam transaksinya sendiri.
pub fn migrate(conn: &mut Connection, migrations: &[Migration]) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_versions (
            agent      TEXT NOT NULL,
            version    INTEGER NOT NULL,
            applied_at INTEGER NOT NULL DEFAULT (strftime('%s','now')),
            PRIMARY KEY (agent, version)
        );",
    )
    .map_err(storage)?;

    for m in migrations {
        let tx = conn.transaction().map_err(storage)?;
        let applied: Option<u32> = tx
            .query_row(
                "SELECT version FROM schema_versions WHERE agent = ?1 AND version = ?2",
                params![m.agent, m.version],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage)?;
        if applied.is_none() {
            tx.execute_batch(m.sql).map_err(|e| {
                Error::Storage(format!("{}/{} {}: {e}", m.agent, m.version, m.name))
            })?;
            tx.execute(
                "INSERT INTO schema_versions (agent, version) VALUES (?1, ?2)",
                params![m.agent, m.version],
            )
            .map_err(storage)?;
        }
        tx.commit().map_err(storage)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_once_and_rerun_safely() {
        let store = Store::open_in_memory(MIGRATIONS).expect("open");
        let rows: i64 = store
            .with_conn(|c| c.query_row("SELECT COUNT(*) FROM schema_versions", [], |r| r.get(0)))
            .expect("count");
        assert_eq!(rows, MIGRATIONS.len() as i64);

        let mut conn = Connection::open_in_memory().expect("mem");
        migrate(&mut conn, MIGRATIONS).expect("first");
        migrate(&mut conn, MIGRATIONS).expect("second");
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_versions", [], |r| r.get(0))
            .expect("count");
        assert_eq!(rows, MIGRATIONS.len() as i64);
    }

    #[test]
    fn fts5_is_available() {
        let store = Store::open_in_memory(MIGRATIONS).expect("open");
        let hits: i64 = store
            .with_conn(|c| {
                c.execute_batch("CREATE VIRTUAL TABLE probe USING fts5(body);")?;
                c.execute("INSERT INTO probe (body) VALUES ('ekonomi digital')", [])?;
                c.query_row(
                    "SELECT COUNT(*) FROM probe WHERE probe MATCH 'digital'",
                    [],
                    |r| r.get(0),
                )
            })
            .expect("fts5");
        assert_eq!(hits, 1);
    }
}
