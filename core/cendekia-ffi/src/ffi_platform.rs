//! Jembatan UniFFI untuk layanan platform (owner A1): kamus, status indeks, dan berbagi.
//! Seluruh operasi di sini lokal (tanpa jaringan). Unduhan indeks dijalankan WorkManager lewat antrean F45.

use cendekia_net::HttpClient;
use cendekia_platform::export;
use cendekia_platform::glossary::CsvGlossary;
use cendekia_platform::index_install::IndexInstaller;
use cendekia_platform::keys_probe::{self, ProbeOutcome};
use cendekia_platform::share;
use cendekia_platform::{build, open_core};
use cendekia_types::ExportScope;
use cendekia_types::{DataPorter, MergeMode, CONTRACT_VERSION};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const REPO_URL: &str = "https://github.com/akunaiku2-ux/Cendekia2-SikikaAAAA";

/// Versi kontrak Rust↔Kotlin; Kotlin memeriksanya saat startup.
#[uniffi::export]
pub fn contract_version() -> u32 {
    CONTRACT_VERSION
}

#[derive(Debug, uniffi::Error)]
pub enum FfiError {
    /// Field bernama `detail` (bukan `message`) agar tidak bentrok dengan `Throwable.message` di Kotlin.
    Failed { detail: String },
}

impl std::fmt::Display for FfiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FfiError::Failed { detail } => write!(f, "{detail}"),
        }
    }
}

impl From<cendekia_types::Error> for FfiError {
    fn from(e: cendekia_types::Error) -> Self {
        FfiError::Failed {
            detail: e.to_string(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiGlossaryHit {
    pub term: String,
    pub translation: String,
    pub source: String,
    pub date: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiIndexStatus {
    pub installed: bool,
    pub shards: u32,
    pub records: u64,
    pub bytes: u64,
    pub generated_at: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDomainCount {
    pub domain: String,
    pub items: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiKeyTest {
    Valid,
    Rejected,
    Unavailable,
    NotTestable,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiTraffic {
    pub host: String,
    pub bytes: u64,
}

/// Arsip ekspor tersimpan di `path` (direktori privat aplikasi). Kotlin menyalinnya lalu menghapusnya.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiExport {
    pub path: String,
    pub domains: Vec<String>,
    pub zip_bytes: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiWipeReport {
    pub wiped: Vec<String>,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiShareExport {
    pub bytes: Vec<u8>,
    pub frames: Vec<String>,
}

/// Pegangan platform untuk Kotlin. Dibuat sekali saat aplikasi dibuka.
#[derive(uniffi::Object)]
pub struct CendekiaCore {
    data_dir: PathBuf,
    porters: Vec<Arc<dyn DataPorter>>,
    glossary: CsvGlossary,
    http: Arc<HttpClient>,
    runtime: tokio::runtime::Runtime,
}

#[uniffi::export]
impl CendekiaCore {
    /// Membuka basis data dan indeks di `data_dir` (direktori privat aplikasi).
    #[uniffi::constructor]
    pub fn open(data_dir: String) -> Result<Arc<Self>, FfiError> {
        let dir = PathBuf::from(data_dir);
        let core = open_core(&dir, env!("CARGO_PKG_VERSION"), REPO_URL)?;
        let services = build(&core);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|e| FfiError::Failed {
                detail: e.to_string(),
            })?;
        Ok(Arc::new(Self {
            data_dir: dir,
            porters: services.porters,
            glossary: CsvGlossary::bundled()?,
            http: core.http.clone(),
            runtime,
        }))
    }

    /// Pencarian kamus luring (F33) pada entri glosarium yang dibundel.
    pub fn glossary_search(&self, query: String, limit: u32) -> Vec<FfiGlossaryHit> {
        self.glossary
            .search(&query, limit as usize)
            .into_iter()
            .map(|e| FfiGlossaryHit {
                term: e.id.clone(),
                translation: e.en.clone(),
                source: e.sumber.clone(),
                date: e.tanggal.clone(),
            })
            .collect()
    }

    /// Status indeks statis terpasang (F56).
    pub fn index_status(&self) -> Result<FfiIndexStatus, FfiError> {
        let usage = IndexInstaller::new(self.data_dir.join("index")).usage()?;
        Ok(FfiIndexStatus {
            installed: usage.shards > 0,
            shards: usage.shards as u32,
            records: usage.records,
            bytes: usage.bytes,
            generated_at: usage.generated_at,
        })
    }

    /// Menghapus seluruh indeks terpasang. Pencarian yang sudah terbuka baru berubah setelah aplikasi dibuka ulang.
    pub fn index_remove_all(&self) -> Result<u32, FfiError> {
        let removed = IndexInstaller::new(self.data_dir.join("index")).remove_all()?;
        Ok(removed as u32)
    }

    /// Uji koneksi satu kunci layanan (F57). Memblokir hingga selesai; panggil dari thread IO.
    /// Kunci hanya dikirim sebagai header; hasilnya tidak memuat kunci.
    pub fn keys_test(&self, service: String, key: String) -> FfiKeyTest {
        match self
            .runtime
            .block_on(keys_probe::test(&self.http, &service, &key))
        {
            ProbeOutcome::Valid => FfiKeyTest::Valid,
            ProbeOutcome::Rejected => FfiKeyTest::Rejected,
            ProbeOutcome::Unavailable => FfiKeyTest::Unavailable,
            ProbeOutcome::NotTestable => FfiKeyTest::NotTestable,
        }
    }

    /// Jumlah bait per host yang pernah dihubungi (layar Privasi, F53).
    pub fn traffic(&self) -> Result<Vec<FfiTraffic>, FfiError> {
        Ok(export::traffic_report(&self.http)?
            .into_iter()
            .map(|(host, bytes)| FfiTraffic { host, bytes })
            .collect())
    }

    /// Merakit arsip ZIP dari seluruh porter (F53). Galat satu porter membatalkan ekspor.
    pub fn export_data(&self) -> Result<FfiExport, FfiError> {
        let dir = self.data_dir.join("exports");
        std::fs::create_dir_all(&dir).map_err(|e| FfiError::Failed {
            detail: e.to_string(),
        })?;
        let out = dir.join("cendekia-export.zip");
        let summary = export::export_zip(&self.porters, &ExportScope { since_unix: None }, &out)?;
        Ok(FfiExport {
            path: out.to_string_lossy().into_owned(),
            domains: summary.domains,
            zip_bytes: summary.zip_bytes,
        })
    }

    /// Menghapus data semua porter. Hanya berjalan bila `confirm` sama persis dengan `HAPUS SEMUA DATA`.
    pub fn wipe_all(&self, confirm: String) -> Result<FfiWipeReport, FfiError> {
        let report = export::wipe_all(&self.porters, &confirm)?;
        Ok(FfiWipeReport {
            wiped: report.wiped,
            failed: report.failed,
        })
    }

    /// Mengekspor seluruh domain menjadi berkas `.cendekia` dan bingkai QR (F54).
    pub fn share_export(&self) -> Result<FfiShareExport, FfiError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let bytes = share::export_share(&self.porters, now)?;
        let frames = share::to_qr_frames(&bytes)?;
        Ok(FfiShareExport { bytes, frames })
    }

    /// Pratinjau berkas sebelum impor: domain dan jumlah item.
    pub fn share_preview(&self, bytes: Vec<u8>) -> Result<Vec<FfiDomainCount>, FfiError> {
        let preview = share::preview(&bytes)?;
        Ok(preview
            .domains
            .into_iter()
            .map(|(domain, items)| FfiDomainCount {
                domain,
                items: items as u32,
            })
            .collect())
    }

    /// Mengimpor berkas dengan mode lewati-yang-ada (tanpa duplikat). Galat domain dilaporkan sebagai kegagalan.
    pub fn share_import(&self, bytes: Vec<u8>) -> Result<u32, FfiError> {
        let reports = share::import_share(&self.porters, &bytes, MergeMode::SkipExisting)?;
        let mut imported = 0u32;
        let mut errors = Vec::new();
        for (domain, report) in reports {
            imported += report.imported;
            errors.extend(report.errors.into_iter().map(|e| format!("{domain}: {e}")));
        }
        if errors.is_empty() {
            Ok(imported)
        } else {
            Err(FfiError::Failed {
                detail: errors.join("; "),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> String {
        let d = std::env::temp_dir().join(format!("cendekia-ffi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.to_string_lossy().into_owned()
    }

    #[test]
    fn opens_and_reports_empty_state() {
        let dir = tmp("empty");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        assert!(core.glossary_search("kredit".into(), 10).is_empty());
        let status = core.index_status().expect("status");
        assert!(!status.installed);
        assert_eq!(status.shards, 0);
        assert_eq!(core.index_remove_all().expect("remove"), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn share_export_preview_import_roundtrip() {
        let dir = tmp("share");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        let export = core.share_export().expect("export");
        assert!(!export.frames.is_empty());
        let preview = core.share_preview(export.bytes.clone()).expect("preview");
        assert!(preview.iter().any(|d| d.domain == "platform"));
        assert_eq!(core.share_import(export.bytes).expect("import"), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn share_preview_rejects_garbage() {
        let dir = tmp("garbage");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        assert!(core.share_preview(b"bukan berkas".to_vec()).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keys_test_without_network_for_untestable_inputs() {
        let dir = tmp("keys");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        assert_eq!(
            core.keys_test("byok_ai".into(), "x".into()),
            FfiKeyTest::NotTestable
        );
        assert_eq!(
            core.keys_test("openalex".into(), "  ".into()),
            FfiKeyTest::NotTestable
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn privacy_export_and_wipe() {
        let dir = tmp("privacy");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        assert!(core.traffic().expect("traffic").is_empty());
        let export = core.export_data().expect("export");
        assert!(export.domains.iter().any(|d| d == "platform"));
        assert!(export.zip_bytes > 0);
        assert!(std::path::Path::new(&export.path).exists());
        assert!(core.wipe_all("salah".into()).is_err());
        let confirm = cendekia_platform::export::WIPE_CONFIRMATION;
        let report = core.wipe_all(confirm.into()).expect("wipe");
        assert!(report.failed.is_empty());
        assert!(!report.wiped.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn contract_version_matches_types() {
        assert_eq!(contract_version(), CONTRACT_VERSION);
    }
}
