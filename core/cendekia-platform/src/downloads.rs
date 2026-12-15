//! Antrean unduhan terjadwal (F45): jendela waktu, resume dengan HTTP Range, verifikasi tipe dan ukuran,
//! dan sha256. Pemicu dari WorkManager memanggil `run_pending` saat syarat perangkat terpenuhi.

use cendekia_net::{GetOptions, HttpClient};
use cendekia_store::Store;
use cendekia_types::{DownloadApi, DownloadRequest, DownloadStatus, Error, Result};
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Apakah jam `hour` (0–23) berada di dalam jendela `[start, end)`. Jendela boleh melewati tengah malam.
pub fn in_window(hour: u32, start: u32, end: u32) -> bool {
    let (h, s, e) = (hour % 24, start % 24, end % 24);
    if s == e {
        true
    } else if s < e {
        (s..e).contains(&h)
    } else {
        h >= s || h < e
    }
}

/// Baris antrean untuk layar unduhan (F45).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRow {
    pub id: String,
    pub dest_name: String,
    pub state: String,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub reason: Option<String>,
}

pub struct StoreDownloads {
    store: Arc<Store>,
    dir: PathBuf,
    allow_plain_http: bool,
}

fn storage(e: impl std::fmt::Display) -> Error {
    Error::Storage(e.to_string())
}

/// Nama berkas aman: hanya komponen akhir tanpa pemisah path atau `..`.
fn safe_name(raw: &str) -> Result<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if base.is_empty() || base == "." || base == ".." {
        return Err(Error::Invalid("nama berkas tidak valid".into()));
    }
    Ok(base.to_string())
}

impl StoreDownloads {
    pub fn new(store: Arc<Store>, dir: PathBuf) -> Self {
        Self {
            store,
            dir,
            allow_plain_http: false,
        }
    }

    /// Hanya untuk tes: mengizinkan URL HTTP ke server mock. Produksi selalu memakai `new`.
    #[cfg(test)]
    fn new_allow_plain_http(store: Arc<Store>, dir: PathBuf) -> Self {
        Self {
            allow_plain_http: true,
            ..Self::new(store, dir)
        }
    }

    /// Menghapus seluruh berkas unduhan (dipakai saat hapus semua data).
    pub fn remove_files(dir: &std::path::Path) -> Result<()> {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(storage(e)),
        }
    }

    /// Antrean terbaru lebih dulu (maksimum 200 baris).
    pub fn list(&self) -> Result<Vec<DownloadRow>> {
        self.store.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, dest_name, state, bytes_done, bytes_total, reason
                 FROM plat_download_queue ORDER BY created_at DESC, id DESC LIMIT 200",
            )?;
            let rows: rusqlite::Result<Vec<DownloadRow>> = stmt
                .query_map([], |r| {
                    Ok(DownloadRow {
                        id: r.get(0)?,
                        dest_name: r.get(1)?,
                        state: r.get(2)?,
                        bytes_done: r.get::<_, Option<i64>>(3)?.unwrap_or(0) as u64,
                        bytes_total: r.get::<_, Option<i64>>(4)?.map(|v| v as u64),
                        reason: r.get(5)?,
                    })
                })?
                .collect();
            rows
        })
    }

    pub fn set_paused(&self, id: &str, paused: bool) -> Result<()> {
        let (from, to) = if paused {
            ("queued", "paused")
        } else {
            ("paused", "queued")
        };
        self.store.with_conn(|c| {
            c.execute(
                "UPDATE plat_download_queue SET state = ?1 WHERE id = ?2 AND state = ?3",
                params![to, id, from],
            )
        })?;
        Ok(())
    }

    /// Memproses antrean `queued` bila `hour` berada di jendela. Mengembalikan jumlah unduhan yang selesai.
    pub async fn run_pending(
        &self,
        http: &HttpClient,
        hour: u32,
        window: (u32, u32),
    ) -> Result<u32> {
        if !in_window(hour, window.0, window.1) {
            return Ok(0);
        }
        let mut done = 0u32;
        while let Some(job) = self.next_queued()? {
            self.set_state(&job.id, "running", None)?;
            match self.fetch_job(http, &job).await {
                Ok((path, sha, size)) => {
                    self.store.with_conn(|c| {
                        c.execute(
                            "UPDATE plat_download_queue SET state = 'done', path = ?1, sha256 = ?2,
                             bytes_done = ?3, bytes_total = ?3 WHERE id = ?4",
                            params![path, sha, size, job.id],
                        )
                    })?;
                    done += 1;
                }
                Err(e) => self.set_state(&job.id, "failed", Some(e.to_string()))?,
            }
        }
        Ok(done)
    }

    fn next_queued(&self) -> Result<Option<Job>> {
        self.store.with_conn(|c| {
            c.query_row(
                "SELECT id, url, dest_name, expected_mime, max_bytes FROM plat_download_queue
                 WHERE state = 'queued' ORDER BY created_at, id LIMIT 1",
                [],
                |row| {
                    Ok(Job {
                        id: row.get(0)?,
                        url: row.get(1)?,
                        dest_name: row.get(2)?,
                        expected_mime: row.get(3)?,
                        max_bytes: row.get::<_, Option<i64>>(4)?.map(|v| v as u64),
                    })
                },
            )
            .optional()
        })
    }

    fn set_state(&self, id: &str, state: &str, reason: Option<String>) -> Result<()> {
        self.store.with_conn(|c| {
            c.execute(
                "UPDATE plat_download_queue SET state = ?1, reason = ?2 WHERE id = ?3",
                params![state, reason, id],
            )
        })?;
        Ok(())
    }

    async fn fetch_job(&self, http: &HttpClient, job: &Job) -> Result<(String, String, i64)> {
        std::fs::create_dir_all(&self.dir).map_err(storage)?;
        let part = self.dir.join(format!("{}.part", job.dest_name));
        let resume_from = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let range_start = (resume_from > 0).then_some(resume_from);

        let resp = http
            .get(
                &job.url,
                GetOptions {
                    ttl: None,
                    range_start,
                    headers: Vec::new(),
                },
            )
            .await?;
        let append = match resp.status {
            206 => true,
            200 => false,
            other => return Err(Error::Network(format!("HTTP {other}"))),
        };
        if let (Some(expected), Some(got)) = (&job.expected_mime, &resp.content_type) {
            if !got.starts_with(expected.as_str()) {
                return Err(Error::Invalid(format!(
                    "tipe {got} tidak sesuai {expected}"
                )));
            }
        }
        if expected_pdf(job) && !resp.body.starts_with(b"%PDF-") {
            return Err(Error::Invalid("berkas bukan PDF (magic bytes)".into()));
        }

        let mut bytes = if append {
            std::fs::read(&part).map_err(storage)?
        } else {
            Vec::new()
        };
        bytes.extend_from_slice(&resp.body);
        if let Some(max) = job.max_bytes {
            if bytes.len() as u64 > max {
                return Err(Error::Invalid("ukuran melebihi batas unduhan".into()));
            }
        }
        let name = safe_name(&job.dest_name)?;
        let final_path = self.dir.join(&name);
        std::fs::write(&part, &bytes).map_err(storage)?;
        std::fs::rename(&part, &final_path).map_err(storage)?;
        let sha = format!("{:x}", Sha256::digest(&bytes));
        Ok((
            final_path.to_string_lossy().into_owned(),
            sha,
            bytes.len() as i64,
        ))
    }
}

fn expected_pdf(job: &Job) -> bool {
    job.expected_mime.as_deref() == Some("application/pdf")
}

struct Job {
    id: String,
    url: String,
    dest_name: String,
    expected_mime: Option<String>,
    max_bytes: Option<u64>,
}

impl DownloadApi for StoreDownloads {
    fn enqueue(&self, req: DownloadRequest) -> Result<String> {
        if !self.allow_plain_http && !req.url.starts_with("https://") {
            return Err(Error::Invalid("hanya HTTPS yang diizinkan".into()));
        }
        let name = safe_name(&req.dest_name)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = format!("dl-{nanos:x}");
        let now = cendekia_net::now_unix();
        self.store.with_conn(|c| {
            c.execute(
                "INSERT INTO plat_download_queue
                 (id, url, dest_name, owner, expected_mime, max_bytes, state, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'queued', ?7)",
                params![
                    id,
                    req.url,
                    name,
                    req.owner,
                    req.expected_mime,
                    req.max_bytes.map(|v| v as i64),
                    now
                ],
            )
        })?;
        Ok(id)
    }

    fn status(&self, id: &str) -> Result<DownloadStatus> {
        let row = self.store.with_conn(|c| {
            c.query_row(
                "SELECT state, bytes_done, bytes_total, path, sha256, reason
                 FROM plat_download_queue WHERE id = ?1",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .optional()
        })?;
        let Some((state, done, total, path, sha, reason)) = row else {
            return Err(Error::Invalid(format!("unduhan {id} tidak ditemukan")));
        };
        Ok(match state.as_str() {
            "running" => DownloadStatus::Running {
                bytes_done: done as u64,
                bytes_total: total.map(|v| v as u64),
            },
            "paused" => DownloadStatus::Paused,
            "done" => DownloadStatus::Done {
                path: path.unwrap_or_default(),
                sha256: sha.unwrap_or_default(),
            },
            "failed" => DownloadStatus::Failed {
                reason: reason.unwrap_or_default(),
            },
            _ => DownloadStatus::Queued,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_net::NetConfig;
    use cendekia_store::MIGRATIONS;
    use std::time::Duration;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn window_wraps_past_midnight() {
        assert!(in_window(0, 0, 5));
        assert!(!in_window(5, 0, 5));
        assert!(in_window(23, 22, 6));
        assert!(in_window(3, 22, 6));
        assert!(!in_window(12, 22, 6));
    }

    #[test]
    fn unsafe_names_are_rejected_or_reduced() {
        assert_eq!(safe_name("../../etc/passwd").unwrap(), "passwd");
        assert!(safe_name("..").is_err());
    }

    #[test]
    fn enqueue_rejects_plain_http_and_reports_queued() {
        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        let dl = StoreDownloads::new(store, std::env::temp_dir().join("cendekia-test-dl"));
        let base = DownloadRequest {
            url: "http://example.org/a.pdf".into(),
            dest_name: "a.pdf".into(),
            expected_mime: Some("application/pdf".into()),
            max_bytes: None,
            owner: "test".into(),
        };
        assert!(dl.enqueue(base.clone()).is_err());
        let ok = DownloadRequest {
            url: "https://example.org/a.pdf".into(),
            ..base
        };
        let id = dl.enqueue(ok).expect("enqueue");
        assert_eq!(dl.status(&id).expect("status"), DownloadStatus::Queued);
    }

    #[tokio::test]
    async fn downloads_pdf_and_verifies_magic_bytes() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/doc.pdf"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/pdf")
                    .set_body_bytes(b"%PDF-1.4 isi".to_vec()),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/bukan.pdf"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>"))
            .mount(&server)
            .await;

        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        let dir = std::env::temp_dir().join(format!("cendekia-dl-{}", cendekia_net::now_unix()));
        let dl = StoreDownloads::new_allow_plain_http(store.clone(), dir.clone());
        let mut cfg = NetConfig::new("test".into());
        cfg.allow_plain_http_for_tests = true;
        cfg.total_timeout = Duration::from_secs(5);
        let http = HttpClient::new(cfg, None).expect("http");

        let good = dl
            .enqueue(DownloadRequest {
                url: format!("{}/doc.pdf", server.uri()),
                dest_name: "doc.pdf".into(),
                expected_mime: Some("application/pdf".into()),
                max_bytes: None,
                owner: "t".into(),
            })
            .expect("enqueue");
        let bad = dl
            .enqueue(DownloadRequest {
                url: format!("{}/bukan.pdf", server.uri()),
                dest_name: "bukan.pdf".into(),
                expected_mime: Some("application/pdf".into()),
                max_bytes: None,
                owner: "t".into(),
            })
            .expect("enqueue");

        let done = dl.run_pending(&http, 1, (0, 5)).await.expect("run");
        assert_eq!(done, 1);
        assert!(matches!(dl.status(&good), Ok(DownloadStatus::Done { .. })));
        assert!(matches!(dl.status(&bad), Ok(DownloadStatus::Failed { .. })));
        assert_eq!(std::fs::read(dir.join("doc.pdf")).unwrap(), b"%PDF-1.4 isi");
    }
}
