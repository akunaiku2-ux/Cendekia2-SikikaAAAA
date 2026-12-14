//! Ekspor "semua" (F53) sebagai satu ZIP yang dirakit dari setiap `DataPorter`, hapus semua data
//! dengan konfirmasi, dan porter milik platform sendiri (pengaturan + umpan peluang).

use crate::downloads::StoreDownloads;
use cendekia_net::HttpClient;
use cendekia_store::Store;
use cendekia_types::{DataPorter, Error, ExportScope, ImportReport, MergeMode, PortBundle, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

/// Frasa yang harus diketik pengguna pada langkah konfirmasi kedua sebelum `wipe_all`.
pub const WIPE_CONFIRMATION: &str = "HAPUS SEMUA DATA";
const SCHEMA_VERSION: u32 = 1;

fn storage(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ExportSummary {
    pub domains: Vec<String>,
    pub zip_bytes: u64,
}

/// Menulis `<domain>.json` per porter dan `manifest.json` ke `out`. Galat satu porter menghentikan ekspor
/// agar pengguna tidak menerima arsip yang diam-diam tidak lengkap.
pub fn export_zip(
    porters: &[Arc<dyn DataPorter>],
    scope: &ExportScope,
    out: &Path,
) -> Result<ExportSummary> {
    let file = std::fs::File::create(out).map_err(storage)?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut domains = Vec::with_capacity(porters.len());
    for porter in porters {
        let domain = porter.domain();
        let bundle = porter.export(scope)?;
        let body = serde_json::to_vec_pretty(&bundle).map_err(storage)?;
        zip.start_file(format!("{domain}.json"), opts)
            .map_err(storage)?;
        zip.write_all(&body).map_err(storage)?;
        domains.push(domain.to_string());
    }
    let manifest = json!({
        "format": "cendekia-export",
        "schema_version": SCHEMA_VERSION,
        "exported_at": cendekia_net::now_unix(),
        "domains": domains,
    });
    zip.start_file("manifest.json", opts).map_err(storage)?;
    zip.write_all(manifest.to_string().as_bytes())
        .map_err(storage)?;
    zip.finish().map_err(storage)?;
    let zip_bytes = std::fs::metadata(out).map_err(storage)?.len();
    Ok(ExportSummary { domains, zip_bytes })
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct WipeReport {
    pub wiped: Vec<String>,
    pub failed: Vec<String>,
}

/// Memanggil `wipe()` setiap porter. Hanya berjalan bila `confirm` sama persis dengan [`WIPE_CONFIRMATION`].
/// Satu kegagalan tidak menghentikan porter lain; hasilnya dilaporkan apa adanya.
pub fn wipe_all(porters: &[Arc<dyn DataPorter>], confirm: &str) -> Result<WipeReport> {
    if confirm != WIPE_CONFIRMATION {
        return Err(Error::Invalid("konfirmasi hapus tidak cocok".into()));
    }
    let mut report = WipeReport::default();
    for porter in porters {
        let domain = porter.domain();
        match porter.wipe() {
            Ok(()) => report.wiped.push(domain.to_string()),
            Err(e) => report.failed.push(format!("{domain}: {e}")),
        }
    }
    Ok(report)
}

/// Daftar host yang pernah dihubungi beserta jumlah bait (layar Privasi, F53).
pub fn traffic_report(http: &HttpClient) -> Result<Vec<(String, u64)>> {
    http.traffic()
}

/// Porter untuk data milik platform: pengaturan (`plat_settings_kv`) dan umpan peluang.
pub struct PlatformPorter {
    store: Arc<Store>,
    downloads_dir: std::path::PathBuf,
}

impl PlatformPorter {
    pub fn new(store: Arc<Store>, downloads_dir: std::path::PathBuf) -> Self {
        Self {
            store,
            downloads_dir,
        }
    }
}

impl DataPorter for PlatformPorter {
    fn domain(&self) -> &'static str {
        "platform"
    }

    fn export(&self, _scope: &ExportScope) -> Result<PortBundle> {
        let (settings, feeds) = self.store.with_conn(|c| {
            let mut s = c.prepare("SELECT key, value FROM plat_settings_kv ORDER BY key")?;
            let settings: Vec<(String, String)> = s
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let mut f = c.prepare("SELECT url, title FROM plat_opportunity_feeds ORDER BY url")?;
            let feeds: Vec<(String, String)> = f
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            Ok((settings, feeds))
        })?;
        Ok(PortBundle {
            schema_version: SCHEMA_VERSION,
            domain: self.domain().into(),
            items: json!({
                "settings": settings.into_iter().map(|(k, v)| json!({"key": k, "value": v})).collect::<Vec<_>>(),
                "feeds": feeds.into_iter().map(|(u, t)| json!({"url": u, "title": t})).collect::<Vec<_>>(),
            }),
            files: Vec::new(),
        })
    }

    fn import(&self, bundle: PortBundle, mode: MergeMode) -> Result<ImportReport> {
        if bundle.schema_version != SCHEMA_VERSION {
            return Err(Error::Invalid(format!(
                "versi skema {} tidak didukung",
                bundle.schema_version
            )));
        }
        let mut report = ImportReport::default();
        let settings = bundle
            .items
            .get("settings")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let feeds = bundle
            .items
            .get("feeds")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let verb = match mode {
            MergeMode::Overwrite => "INSERT OR REPLACE",
            MergeMode::SkipExisting => "INSERT OR IGNORE",
        };
        self.store.with_conn(|c| {
            for s in &settings {
                let key = s.get("key").and_then(Value::as_str).unwrap_or_default();
                let value = s.get("value").and_then(Value::as_str).unwrap_or_default();
                let n = c.execute(
                    &format!("{verb} INTO plat_settings_kv (key, value) VALUES (?1, ?2)"),
                    params![key, value],
                )?;
                if n == 0 { report.skipped += 1 } else { report.imported += 1 }
            }
            for f in &feeds {
                let url = f.get("url").and_then(Value::as_str).unwrap_or_default();
                let title = f.get("title").and_then(Value::as_str).unwrap_or_default();
                if !url.starts_with("https://") {
                    report.errors.push(format!("umpan non-HTTPS dilewati: {url}"));
                    continue;
                }
                let n = c.execute(
                    &format!("{verb} INTO plat_opportunity_feeds (url, title, enabled, added_at) VALUES (?1, ?2, 1, ?3)"),
                    params![url, title, cendekia_net::now_unix()],
                )?;
                if n == 0 { report.skipped += 1 } else { report.imported += 1 }
            }
            Ok(())
        })?;
        Ok(report)
    }

    fn wipe(&self) -> Result<()> {
        self.store.with_conn(|c| {
            for table in [
                "plat_settings_kv",
                "plat_http_cache",
                "plat_traffic_counters",
                "plat_opportunities",
                "plat_opportunity_feeds",
                "plat_download_queue",
            ] {
                c.execute(&format!("DELETE FROM {table}"), [])?;
            }
            Ok(())
        })?;
        StoreDownloads::remove_files(&self.downloads_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_store::MIGRATIONS;
    use std::io::Read;

    fn platform() -> (Arc<Store>, Vec<Arc<dyn DataPorter>>, std::path::PathBuf) {
        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        let dir = std::env::temp_dir().join(format!("cendekia-wipe-{}", cendekia_net::now_unix()));
        let porter: Arc<dyn DataPorter> = Arc::new(PlatformPorter::new(store.clone(), dir.clone()));
        (store, vec![porter], dir)
    }

    #[test]
    fn wipe_requires_exact_confirmation() {
        let (_, porters, _) = platform();
        assert!(wipe_all(&porters, "ya").is_err());
        let report = wipe_all(&porters, WIPE_CONFIRMATION).expect("wipe");
        assert_eq!(report.wiped, vec!["platform".to_string()]);
        assert!(report.failed.is_empty());
    }

    #[test]
    fn export_zip_contains_manifest_and_domain_bundles() {
        let (store, porters, _) = platform();
        store
            .with_conn(|c| c.execute("INSERT INTO plat_settings_kv VALUES ('tema', 'gelap')", []))
            .expect("seed");
        let out =
            std::env::temp_dir().join(format!("cendekia-export-{}.zip", cendekia_net::now_unix()));
        let summary = export_zip(&porters, &ExportScope::default(), &out).expect("export");
        assert_eq!(summary.domains, vec!["platform".to_string()]);
        let mut archive =
            zip::ZipArchive::new(std::fs::File::open(&out).expect("open")).expect("zip");
        let mut body = String::new();
        archive
            .by_name("platform.json")
            .expect("entry")
            .read_to_string(&mut body)
            .expect("read");
        assert!(body.contains("\"tema\"") && body.contains("gelap"));
        assert!(archive.by_name("manifest.json").is_ok());
    }

    #[test]
    fn platform_import_roundtrip_skips_non_https_feeds() {
        let (store, porters, _) = platform();
        let porter = &porters[0];
        let bundle = PortBundle {
            schema_version: SCHEMA_VERSION,
            domain: "platform".into(),
            items: json!({
                "settings": [{"key": "polite_email", "value": "a@b.id"}],
                "feeds": [{"url": "http://x.org/a", "title": "x"}, {"url": "https://x.org/a", "title": "a"}],
            }),
            files: Vec::new(),
        };
        let report = porter
            .import(bundle, MergeMode::SkipExisting)
            .expect("import");
        assert_eq!(report.imported, 2);
        assert_eq!(report.errors.len(), 1);
        let count: i64 = store
            .with_conn(|c| {
                c.query_row("SELECT COUNT(*) FROM plat_opportunity_feeds", [], |r| {
                    r.get(0)
                })
            })
            .expect("count");
        assert_eq!(count, 1);
    }
}
