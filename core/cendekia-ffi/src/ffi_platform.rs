//! Jembatan UniFFI untuk layanan platform (owner A1): kamus, status indeks, dan berbagi.
//! Seluruh operasi di sini lokal (tanpa jaringan). Unduhan indeks dijalankan WorkManager lewat antrean F45.

use cendekia_net::{GetOptions, HttpClient};
use cendekia_platform::downloads::StoreDownloads;
use cendekia_platform::export;
use cendekia_platform::feeds::OpportunityFeeds;
use cendekia_platform::glossary::CsvGlossary;
use cendekia_platform::index_install::{self, IndexInstaller};
use cendekia_platform::keys_probe::{self, ProbeOutcome};
use cendekia_platform::share;
use cendekia_platform::{build, open_core};
use cendekia_types::{DataPorter, MergeMode, CONTRACT_VERSION};
use cendekia_types::{DownloadApi, DownloadRequest, ExportScope};
use std::collections::HashSet;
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiQrProgress {
    Partial { received: u32, total: u32 },
    Complete { bytes: Vec<u8> },
}

/// Perakit bingkai QR hasil pindaian kamera (F54). Satu pemindai untuk satu sesi impor.
#[derive(uniffi::Object)]
pub struct FfiQrScanner {
    inner: std::sync::Mutex<share::QrAssembler>,
}

#[uniffi::export]
impl FfiQrScanner {
    #[uniffi::constructor]
    pub fn start() -> Arc<Self> {
        Arc::new(Self {
            inner: std::sync::Mutex::new(share::QrAssembler::default()),
        })
    }

    /// Mendorong satu bingkai. Bingkai yang bukan milik cendekia ditolak dengan galat.
    pub fn push(&self, frame: String) -> Result<FfiQrProgress, FfiError> {
        let mut asm = self.inner.lock().map_err(|_| FfiError::Failed {
            detail: "pemindai terkunci".into(),
        })?;
        Ok(match asm.push(&frame)? {
            share::QrProgress::Partial { received, total } => FfiQrProgress::Partial {
                received: received as u32,
                total: total as u32,
            },
            share::QrProgress::Complete(bytes) => FfiQrProgress::Complete { bytes },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiIndexUpdate {
    pub queued: u32,
    pub up_to_date: u32,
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
pub struct FfiOpportunity {
    pub title: String,
    pub url: String,
    pub deadline: Option<String>,
    pub followed: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDownload {
    pub id: String,
    pub dest_name: String,
    pub state: String,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub reason: Option<String>,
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
    feeds: OpportunityFeeds,
    downloads: Arc<StoreDownloads>,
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
            feeds: OpportunityFeeds::new(core.store.clone()),
            downloads: core.downloads.clone(),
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

    /// Mengambil manifest indeks dari rilis tetap dan mengantrekan shard baru (F56) lewat antrean F45.
    /// Unduhan dijalankan WorkManager di jendela malam; pemasangan dilakukan `index_apply_downloads`.
    pub fn index_update(&self, groups: Vec<String>) -> Result<FfiIndexUpdate, FfiError> {
        let url = format!("{}/manifest.json", index_install::RELEASE_BASE);
        let resp = self
            .runtime
            .block_on(self.http.get(&url, GetOptions::default()))?;
        if resp.status != 200 {
            return Err(FfiError::Failed {
                detail: format!("manifest indeks: HTTP {}", resp.status),
            });
        }
        let text = String::from_utf8(resp.body).map_err(|_| FfiError::Failed {
            detail: "manifest indeks bukan UTF-8".into(),
        })?;
        let installer = IndexInstaller::new(self.data_dir.join("index"));
        let (planned, up_to_date) = installer.stage_manifest(&text, &groups)?;
        for req in index_install::download_requests(&planned)? {
            self.downloads.enqueue(req)?;
        }
        Ok(FfiIndexUpdate {
            queued: planned.len() as u32,
            up_to_date: up_to_date as u32,
        })
    }

    /// Memasang shard yang sudah terunduh sesuai manifest tersimpan. Mengembalikan jumlah shard yang dipasang.
    pub fn index_apply_downloads(&self) -> Result<u32, FfiError> {
        let installer = IndexInstaller::new(self.data_dir.join("index"));
        Ok(installer.apply_downloads(&self.data_dir.join("downloads"))? as u32)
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

    /// Daftar umpan peluang yang ditambahkan pengguna (F44).
    pub fn opportunity_feeds(&self) -> Result<Vec<String>, FfiError> {
        Ok(self.feeds.feed_urls()?)
    }

    pub fn opportunity_add_feed(&self, url: String, title: String) -> Result<(), FfiError> {
        Ok(self.feeds.add_feed(&url, &title)?)
    }

    pub fn opportunity_remove_feed(&self, url: String) -> Result<(), FfiError> {
        Ok(self.feeds.remove_feed(&url)?)
    }

    /// Mengambil satu umpan (HTTPS). Memblokir; panggil dari thread IO.
    pub fn opportunity_refresh(&self, url: String) -> Result<u32, FfiError> {
        let n = self
            .runtime
            .block_on(self.feeds.refresh(&self.http, &url))?;
        Ok(n as u32)
    }

    /// Daftar peluang terurut tenggat. Peluang yang tenggatnya lewat (`today_iso`, `YYYY-MM-DD`) ditandai terlewat.
    pub fn opportunity_list(
        &self,
        keyword: String,
        today_iso: String,
    ) -> Result<Vec<FfiOpportunity>, FfiError> {
        self.feeds.mark_expired(&today_iso)?;
        let followed: HashSet<String> = self.feeds.followed()?.into_iter().collect();
        Ok(self
            .feeds
            .list(Some(&keyword))?
            .into_iter()
            .map(|(title, url, deadline)| FfiOpportunity {
                followed: followed.contains(&url),
                title,
                url,
                deadline,
            })
            .collect())
    }

    pub fn opportunity_set_followed(&self, url: String, followed: bool) -> Result<(), FfiError> {
        Ok(self.feeds.set_followed(&url, followed)?)
    }

    /// Menambah unduhan ke antrean (F45). Hanya HTTPS; ukuran dibatasi `max_bytes`.
    pub fn download_enqueue(
        &self,
        url: String,
        dest_name: String,
        expected_mime: Option<String>,
        max_bytes: u64,
    ) -> Result<String, FfiError> {
        Ok(self.downloads.enqueue(DownloadRequest {
            url,
            dest_name,
            expected_mime,
            max_bytes: Some(max_bytes),
            owner: "platform".into(),
        })?)
    }

    pub fn download_list(&self) -> Result<Vec<FfiDownload>, FfiError> {
        Ok(self
            .downloads
            .list()?
            .into_iter()
            .map(|r| FfiDownload {
                id: r.id,
                dest_name: r.dest_name,
                state: r.state,
                bytes_done: r.bytes_done,
                bytes_total: r.bytes_total,
                reason: r.reason,
            })
            .collect())
    }

    pub fn download_set_paused(&self, id: String, paused: bool) -> Result<(), FfiError> {
        Ok(self.downloads.set_paused(&id, paused)?)
    }

    /// Memproses antrean bila `hour` berada di jendela `[window_start, window_end)`. Mengembalikan jumlah selesai.
    /// Syarat Wi-Fi dan pengisian daya diperiksa di sisi Android sebelum pemanggilan ini.
    pub fn download_run_now(
        &self,
        hour: u32,
        window_start: u32,
        window_end: u32,
    ) -> Result<u32, FfiError> {
        Ok(self.runtime.block_on(self.downloads.run_pending(
            &self.http,
            hour,
            (window_start, window_end),
        ))?)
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
    fn opportunity_feed_roundtrip() {
        let dir = tmp("feeds");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        assert!(core
            .opportunity_add_feed("http://contoh.test/rss".into(), "x".into())
            .is_err());
        let url = "https://contoh.test/rss.xml".to_string();
        core.opportunity_add_feed(url.clone(), "Contoh".into())
            .expect("add");
        assert_eq!(core.opportunity_feeds().expect("feeds"), vec![url.clone()]);
        assert!(core
            .opportunity_list(String::new(), "2026-12-14".into())
            .expect("list")
            .is_empty());
        core.opportunity_remove_feed(url).expect("remove");
        assert!(core.opportunity_feeds().expect("feeds").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn download_queue_without_network() {
        let dir = tmp("downloads");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        assert!(core
            .download_enqueue(
                "http://contoh.test/a.pdf".into(),
                "a.pdf".into(),
                None,
                1024
            )
            .is_err());
        let id = core
            .download_enqueue(
                "https://contoh.test/a.pdf".into(),
                "a.pdf".into(),
                Some("application/pdf".into()),
                1024,
            )
            .expect("enqueue");
        let rows = core.download_list().expect("list");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, "queued");
        core.download_set_paused(id, true).expect("pause");
        assert_eq!(core.download_list().expect("list")[0].state, "paused");
        assert_eq!(core.download_run_now(12, 0, 5).expect("run"), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn qr_scanner_reassembles_share_frames_out_of_order() {
        let dir = tmp("qr");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        let export = core.share_export().expect("export");
        let scanner = FfiQrScanner::start();
        let mut frames = export.frames.clone();
        frames.reverse();
        let mut last = None;
        for f in frames {
            last = Some(scanner.push(f).expect("push"));
        }
        assert_eq!(
            last,
            Some(FfiQrProgress::Complete {
                bytes: export.bytes.clone()
            })
        );
        assert!(scanner.push("bukan bingkai".into()).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn index_apply_without_manifest_is_noop() {
        let dir = tmp("idxapply");
        let core = CendekiaCore::open(dir.clone()).expect("open");
        assert_eq!(core.index_apply_downloads().expect("apply"), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn contract_version_matches_types() {
        assert_eq!(contract_version(), CONTRACT_VERSION);
    }
}
