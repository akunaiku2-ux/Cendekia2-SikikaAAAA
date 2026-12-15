//! Klien HTTP tunggal proyek: batas waktu, retry dengan backoff, `Retry-After`, circuit breaker per host,
//! pembatas laju token-bucket per host, cache berkunci dengan TTL, dan penghitung bait per host.

use cendekia_store::Store;
use cendekia_types::{DataSaver, Error, Result};
use reqwest::header::{CONTENT_TYPE, RANGE, RETRY_AFTER};
use reqwest::{StatusCode, Url};
use rusqlite::{params, OptionalExtension};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_RETRY_AFTER: Duration = Duration::from_secs(30);

/// Membentuk `Cendekia/<versi> (+<url repo>; mailto:<email>)`. Email hanya dicantumkan bila pengguna mengisinya.
pub fn user_agent(app_version: &str, repo_url: &str, polite_email: Option<&str>) -> String {
    match polite_email.filter(|e| !e.trim().is_empty()) {
        Some(email) => format!(
            "Cendekia/{app_version} (+{repo_url}; mailto:{})",
            email.trim()
        ),
        None => format!("Cendekia/{app_version} (+{repo_url})"),
    }
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct NetConfig {
    pub user_agent: String,
    pub connect_timeout: Duration,
    pub total_timeout: Duration,
    pub max_retries: u32,
    pub retry_base: Duration,
    pub max_body_bytes: u64,
    pub max_redirects: usize,
    pub rate_per_sec: f64,
    pub rate_burst: f64,
    pub breaker_threshold: u32,
    pub breaker_cooldown: Duration,
    /// Hanya untuk uji lokal (server mock tanpa TLS). Default `false`; HTTPS tetap wajib (H6).
    pub allow_plain_http_for_tests: bool,
    /// Mode hemat kuota (F55). Dibaca saat klien dibuat; perubahan berlaku setelah aplikasi dibuka ulang.
    pub data_saver: DataSaver,
}

impl NetConfig {
    pub fn new(user_agent: String) -> Self {
        Self {
            user_agent,
            connect_timeout: Duration::from_secs(6),
            total_timeout: Duration::from_secs(12),
            max_retries: 2,
            retry_base: Duration::from_millis(500),
            max_body_bytes: 50 * 1024 * 1024,
            max_redirects: 5,
            rate_per_sec: 4.0,
            rate_burst: 4.0,
            breaker_threshold: 3,
            breaker_cooldown: Duration::from_secs(300),
            allow_plain_http_for_tests: false,
            data_saver: DataSaver::default(),
        }
    }

    /// TTL cache; di mode hemat kuota diperpanjang empat kali.
    pub fn effective_ttl(&self, ttl: Option<Duration>) -> Option<Duration> {
        ttl.map(|t| if self.data_saver.enabled { t * 4 } else { t })
    }

    /// Batas ukuran respons; di mode hemat kuota dibatasi `max_download_mb`.
    pub fn body_limit(&self) -> u64 {
        if self.data_saver.enabled && self.data_saver.max_download_mb > 0 {
            self.max_body_bytes
                .min(u64::from(self.data_saver.max_download_mb) * 1024 * 1024)
        } else {
            self.max_body_bytes
        }
    }
}

/// Opsi permintaan. Tanpa `Debug` agar nilai `headers` (mis. kunci API) tidak ikut tercetak.
#[derive(Clone, Default)]
pub struct GetOptions {
    /// TTL cache. `None` berarti tidak membaca maupun menulis cache.
    pub ttl: Option<Duration>,
    /// Lanjutkan unduhan dari bait ini (HTTP Range).
    pub range_start: Option<u64>,
    /// Header tambahan (mis. autentikasi layanan). Jangan dipakai bersama cache TTL.
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
    pub from_cache: bool,
}

#[derive(Debug)]
struct Bucket {
    tokens: f64,
    last: Instant,
}

#[derive(Debug, Default)]
struct Breaker {
    failures: u32,
    open_until: Option<Instant>,
}

pub struct HttpClient {
    client: reqwest::Client,
    cfg: NetConfig,
    store: Option<Arc<Store>>,
    buckets: Mutex<HashMap<String, Bucket>>,
    breakers: Mutex<HashMap<String, Breaker>>,
}

fn network<E: std::fmt::Display>(e: E) -> Error {
    Error::Network(e.to_string())
}

impl HttpClient {
    pub fn new(cfg: NetConfig, store: Option<Arc<Store>>) -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(cfg.user_agent.clone())
            .connect_timeout(cfg.connect_timeout)
            .timeout(cfg.total_timeout)
            .redirect(reqwest::redirect::Policy::limited(cfg.max_redirects))
            .https_only(!cfg.allow_plain_http_for_tests)
            .build()
            .map_err(network)?;
        Ok(Self {
            client,
            cfg,
            store,
            buckets: Mutex::new(HashMap::new()),
            breakers: Mutex::new(HashMap::new()),
        })
    }

    /// Mengambil `url`. Status non-retryable (termasuk 4xx) dikembalikan apa adanya untuk ditangani pemanggil.
    pub async fn get(&self, url: &str, opts: GetOptions) -> Result<Response> {
        let parsed = Url::parse(url).map_err(|e| Error::Invalid(e.to_string()))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| Error::Invalid("url tanpa host".into()))?
            .to_string();
        if !self.cfg.allow_plain_http_for_tests && parsed.scheme() != "https" {
            return Err(Error::Invalid("hanya HTTPS yang diizinkan".into()));
        }

        let cache_key = url.to_string();
        let ttl = self.cfg.effective_ttl(opts.ttl);
        if ttl.is_some() && opts.range_start.is_none() {
            if let Some(hit) = self.cache_read(&cache_key)? {
                return Ok(hit);
            }
        }
        self.breaker_check(&host)?;

        let mut attempt = 0u32;
        loop {
            self.acquire(&host).await;
            let mut req = self.client.get(parsed.clone());
            if let Some(start) = opts.range_start {
                req = req.header(RANGE, format!("bytes={start}-"));
            }
            for (name, value) in &opts.headers {
                req = req.header(name.as_str(), value.as_str());
            }
            let outcome = req.send().await;
            let retry_after = match outcome {
                Err(e) if e.is_timeout() || e.is_connect() || e.is_request() => {
                    if attempt >= self.cfg.max_retries {
                        self.breaker_failure(&host);
                        return Err(network(e));
                    }
                    None
                }
                Err(e) => return Err(network(e)),
                Ok(resp) => {
                    let status = resp.status();
                    if is_retryable(status) {
                        if attempt >= self.cfg.max_retries {
                            self.breaker_failure(&host);
                            return Err(Error::Network(format!("HTTP {}", status.as_u16())));
                        }
                        Some(parse_retry_after(resp.headers().get(RETRY_AFTER)))
                    } else {
                        self.breaker_success(&host);
                        let content_type = resp
                            .headers()
                            .get(CONTENT_TYPE)
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_string);
                        let body = self.read_limited(resp).await?;
                        self.count_bytes(&host, body.len() as u64)?;
                        let response = Response {
                            status: status.as_u16(),
                            content_type: content_type.clone(),
                            body,
                            from_cache: false,
                        };
                        if status == StatusCode::OK && opts.range_start.is_none() {
                            if let Some(ttl) = ttl {
                                self.cache_write(&cache_key, &response, ttl)?;
                            }
                        }
                        return Ok(response);
                    }
                }
            };
            let wait = retry_after.unwrap_or_else(|| self.backoff(attempt));
            tokio::time::sleep(wait).await;
            attempt += 1;
        }
    }

    async fn read_limited(&self, mut resp: reqwest::Response) -> Result<Vec<u8>> {
        if let Some(len) = resp.content_length() {
            if len > self.cfg.body_limit() {
                return Err(Error::Invalid(format!("respons {len} bait melebihi batas")));
            }
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(network)? {
            if body.len() as u64 + chunk.len() as u64 > self.cfg.body_limit() {
                return Err(Error::Invalid("respons melebihi batas ukuran".into()));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    fn backoff(&self, attempt: u32) -> Duration {
        let base = self.cfg.retry_base;
        let exp = base.saturating_mul(2u32.saturating_pow(attempt));
        let span = base.as_nanos().max(1) as u64;
        let jitter = now_nanos() % span;
        exp + Duration::from_nanos(jitter)
    }

    async fn acquire(&self, host: &str) {
        loop {
            let wait = {
                let mut buckets = self.buckets.lock().expect("bucket lock");
                let now = Instant::now();
                let b = buckets.entry(host.to_string()).or_insert(Bucket {
                    tokens: self.cfg.rate_burst,
                    last: now,
                });
                let elapsed = now.duration_since(b.last).as_secs_f64();
                b.tokens = (b.tokens + elapsed * self.cfg.rate_per_sec).min(self.cfg.rate_burst);
                b.last = now;
                if b.tokens >= 1.0 {
                    b.tokens -= 1.0;
                    None
                } else {
                    Some(Duration::from_secs_f64(
                        (1.0 - b.tokens) / self.cfg.rate_per_sec,
                    ))
                }
            };
            match wait {
                None => return,
                Some(d) => tokio::time::sleep(d).await,
            }
        }
    }

    fn breaker_check(&self, host: &str) -> Result<()> {
        let breakers = self.breakers.lock().expect("breaker lock");
        let open_until = breakers.get(host).and_then(|b| b.open_until);
        if let Some(until) = open_until {
            if Instant::now() < until {
                return Err(Error::Unavailable(format!(
                    "{host} sementara dinonaktifkan"
                )));
            }
        }
        Ok(())
    }

    fn breaker_failure(&self, host: &str) {
        let mut breakers = self.breakers.lock().expect("breaker lock");
        let b = breakers.entry(host.to_string()).or_default();
        b.failures += 1;
        if b.failures >= self.cfg.breaker_threshold {
            b.open_until = Some(Instant::now() + self.cfg.breaker_cooldown);
            b.failures = 0;
        }
    }

    fn breaker_success(&self, host: &str) {
        let mut breakers = self.breakers.lock().expect("breaker lock");
        if let Some(b) = breakers.get_mut(host) {
            b.failures = 0;
        }
    }

    fn cache_read(&self, key: &str) -> Result<Option<Response>> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        let now = now_unix();
        store
            .with_conn(|c| {
                c.query_row(
                "SELECT body, content_type FROM plat_http_cache WHERE key = ?1 AND expires_at > ?2",
                params![key, now],
                |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Option<String>>(1)?)),
            )
            .optional()
            })
            .map(|hit| {
                hit.map(|(body, content_type)| Response {
                    status: 200,
                    content_type,
                    body,
                    from_cache: true,
                })
            })
    }

    fn cache_write(&self, key: &str, resp: &Response, ttl: Duration) -> Result<()> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let now = now_unix();
        let expires = now + ttl.as_secs() as i64;
        store.with_conn(|c| {
            c.execute(
                "INSERT OR REPLACE INTO plat_http_cache (key, body, content_type, fetched_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![key, resp.body, resp.content_type, now, expires],
            )
        })?;
        Ok(())
    }

    fn count_bytes(&self, host: &str, bytes: u64) -> Result<()> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        store.with_conn(|c| {
            c.execute(
                "INSERT INTO plat_traffic_counters (host, bytes) VALUES (?1, ?2)
                 ON CONFLICT(host) DO UPDATE SET bytes = bytes + excluded.bytes",
                params![host, bytes as i64],
            )
        })?;
        Ok(())
    }

    /// Total bait yang diterima per host (untuk layar Privasi, F53).
    pub fn traffic(&self) -> Result<Vec<(String, u64)>> {
        let Some(store) = &self.store else {
            return Ok(Vec::new());
        };
        store.with_conn(|c| {
            let mut stmt =
                c.prepare("SELECT host, bytes FROM plat_traffic_counters ORDER BY host")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }
}

fn is_retryable(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error()
}

fn parse_retry_after(value: Option<&reqwest::header::HeaderValue>) -> Duration {
    value
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
        .unwrap_or(Duration::ZERO)
        .min(MAX_RETRY_AFTER)
}

fn now_nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_store::MIGRATIONS;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_client(store: Option<Arc<Store>>) -> HttpClient {
        let mut cfg = NetConfig::new(user_agent("0.1.0", "https://example.org/repo", None));
        cfg.allow_plain_http_for_tests = true;
        cfg.retry_base = Duration::from_millis(1);
        cfg.rate_per_sec = 1000.0;
        cfg.rate_burst = 1000.0;
        HttpClient::new(cfg, store).expect("client")
    }

    #[test]
    fn data_saver_extends_ttl_and_caps_body() {
        let mut cfg = NetConfig::new("t".into());
        assert_eq!(
            cfg.effective_ttl(Some(Duration::from_secs(60))),
            Some(Duration::from_secs(60))
        );
        cfg.data_saver = DataSaver {
            enabled: true,
            wifi_only: true,
            no_remote_images: false,
            max_download_mb: 2,
        };
        assert_eq!(
            cfg.effective_ttl(Some(Duration::from_secs(60))),
            Some(Duration::from_secs(240))
        );
        assert_eq!(cfg.body_limit(), 2 * 1024 * 1024);
    }

    #[test]
    fn user_agent_includes_email_only_when_given() {
        let repo = "https://github.com/akunaiku2-ux/Cendekia2-SikikaAAAA";
        assert_eq!(
            user_agent("0.1.0", repo, None),
            format!("Cendekia/0.1.0 (+{repo})")
        );
        assert!(user_agent("0.1.0", repo, Some(" a@b.id ")).ends_with("; mailto:a@b.id)"));
        assert!(!user_agent("0.1.0", repo, Some("   ")).contains("mailto"));
    }

    #[tokio::test]
    async fn cache_serves_second_request_without_network() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/data"))
            .respond_with(ResponseTemplate::new(200).set_body_string("halo"))
            .expect(1)
            .mount(&server)
            .await;
        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        let client = test_client(Some(store));
        let url = format!("{}/data", server.uri());
        let opts = GetOptions {
            ttl: Some(Duration::from_secs(60)),
            range_start: None,
            headers: Vec::new(),
        };
        let first = client.get(&url, opts.clone()).await.expect("first");
        let second = client.get(&url, opts).await.expect("second");
        assert_eq!(first.body, b"halo");
        assert!(second.from_cache);
    }

    #[tokio::test]
    async fn retries_server_errors_then_succeeds() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/flaky"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/flaky"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .mount(&server)
            .await;
        let client = test_client(None);
        let resp = client
            .get(&format!("{}/flaky", server.uri()), GetOptions::default())
            .await
            .expect("retry");
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, b"ok");
    }

    #[tokio::test]
    async fn breaker_opens_after_repeated_failures() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/down"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let client = test_client(None);
        let url = format!("{}/down", server.uri());
        // Satu panggilan gagal = satu kegagalan breaker (setelah retry habis); ambang default = 3.
        for _ in 0..3 {
            assert!(client.get(&url, GetOptions::default()).await.is_err());
        }
        let blocked = client.get(&url, GetOptions::default()).await;
        assert!(matches!(blocked, Err(Error::Unavailable(_))));
    }

    #[tokio::test]
    async fn rejects_plain_http_by_default() {
        let mut cfg = NetConfig::new("t".into());
        cfg.allow_plain_http_for_tests = false;
        let client = HttpClient::new(cfg, None).expect("client");
        let res = client
            .get("http://example.org/x", GetOptions::default())
            .await;
        assert!(matches!(res, Err(Error::Invalid(_))));
    }

    #[tokio::test]
    async fn counts_body_bytes_per_host() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/bytes"))
            .respond_with(ResponseTemplate::new(200).set_body_string("12345"))
            .mount(&server)
            .await;
        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        let client = test_client(Some(store));
        client
            .get(&format!("{}/bytes", server.uri()), GetOptions::default())
            .await
            .expect("get");
        let traffic = client.traffic().expect("traffic");
        assert_eq!(traffic.iter().map(|(_, b)| *b).sum::<u64>(), 5);
    }
}
