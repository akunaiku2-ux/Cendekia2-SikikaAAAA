//! Pemeriksa tautan (F11): GET ringan via `HttpClient` (hanya 2 KB awal isi), klasifikasi
//! hidup/mati, pencarian Wayback, dan Save Page Now dengan kunci milik pengguna. Hasil dapat
//! di-cache di `disc_link_checks` (TTL 7 hari).

use crate::cache;
use cendekia_sources::unpaywall;
use cendekia_sources::util::fetch;
use cendekia_sources::{util::TTL_NONE, Ctx};
use cendekia_types::{Error, LinkHealth, Result};
use serde_json::json;

/// Batas ukuran teks lengkap yang disimpan di memori (5 MB).
pub const FULLTEXT_MAX_BYTES: u64 = 5 * 1024 * 1024;

/// Batas umur cache pemeriksaan tautan (7 hari).
pub const LINK_CACHE_SECS: i64 = 7 * 86_400;

fn parse_url(url: &str) -> Result<String> {
    let t = url.trim();
    if t.is_empty() {
        return Err(Error::Invalid("URL kosong".into()));
    }
    if !(t.starts_with("https://") || t.starts_with("http://")) {
        return Err(Error::Invalid("URL harus http/https".into()));
    }
    Ok(t.to_string())
}

/// Memeriksa satu tautan: GET ringan (hanya awal isi) dan memetakan status HTTP.
pub async fn check_link(ctx: &Ctx, url: &str) -> Result<LinkHealth> {
    let u = parse_url(url)?;
    let opts = cendekia_net::GetOptions {
        ttl: TTL_NONE,
        range_start: Some(0),
        headers: vec![("Range".into(), "bytes=0-2047".into())],
    };
    match ctx.http.get(&u, opts).await {
        Ok(resp) => Ok(classify_status(resp.status)),
        // Galat jaringan/breaker/timeout bukan vonis mati: laporkan `Unknown`.
        Err(Error::Unavailable(_)) | Err(Error::Network(_)) => Ok(LinkHealth::Unknown),
        Err(e) => Err(e),
    }
}

/// Klasifikasi kode status HTTP. 2xx/3xx = hidup; 404/410 = mati; 401/403/429 = tidak diketahui
/// (bisa jadi blokir bot, bukan tautan mati); 5xx = `Unknown` agar sopan.
pub fn classify_status(status: u16) -> LinkHealth {
    match status {
        200..=399 => LinkHealth::Alive { status },
        404 | 410 => LinkHealth::Dead {
            status: Some(status),
        },
        _ => LinkHealth::Unknown,
    }
}

/// Mencari salinan arsip di Wayback Machine.
pub async fn archive_lookup(ctx: &Ctx, url: &str) -> Result<Option<String>> {
    let u = parse_url(url)?;
    unpaywall::wayback_available(ctx, &u).await
}

/// Memeriksa tautan dan mencari arsip bila mati; hasil disimpan di `disc_link_checks`.
pub async fn check_and_archive(ctx: &Ctx, url: &str) -> Result<(LinkHealth, Option<String>)> {
    let u = parse_url(url)?;
    if let Some(store) = &ctx.store {
        if let Ok(Some((hjson, arch, _))) = cache::get_link_check(store, &u, LINK_CACHE_SECS) {
            if let Ok(h) = serde_json::from_str::<LinkHealth>(&hjson) {
                if matches!(h, LinkHealth::Dead { .. }) && arch.is_some() {
                    return Ok((h, arch));
                }
            }
        }
    }
    let health = check_link(ctx, &u).await?;
    let archive = if matches!(health, LinkHealth::Dead { .. }) {
        archive_lookup(ctx, &u).await.unwrap_or(None)
    } else {
        None
    };
    if let Some(store) = &ctx.store {
        let hj = serde_json::to_string(&health).unwrap_or_else(|_| "{\"Unknown\":null}".into());
        let _ = cache::save_link_check(store, &u, &hj, archive.as_deref());
    }
    Ok((health, archive))
}

/// "Arsipkan sekarang": Save Page Now dengan kunci milik pengguna.
pub async fn archive_now(ctx: &Ctx, url: &str) -> Result<Option<String>> {
    let u = parse_url(url)?;
    let archived = unpaywall::save_page_now(ctx, &u).await?;
    if let Some(store) = &ctx.store {
        let hj = json!({"Alive": {"status": 200}}).to_string();
        let _ = cache::save_link_check(store, &u, &hj, archived.as_deref());
    }
    Ok(archived)
}

/// Apakah pengguna sudah menyimpan kunci Save Page Now.
pub fn has_spn_key(ctx: &Ctx) -> bool {
    ctx.settings
        .secret(cendekia_types::Service::Spn)
        .map(|s| !s.0.trim().is_empty())
        .unwrap_or(false)
}

/// Mengambil isi teks ringan (8 KB awal) untuk deteksi halaman "not found" saat status 200.
pub async fn fetch_head_text(ctx: &Ctx, url: &str) -> Result<String> {
    let u = parse_url(url)?;
    let f = fetch(
        ctx,
        &u,
        TTL_NONE,
        &[("Range".into(), "bytes=0-8191".into())],
    )
    .await?;
    Ok(f.body)
}

/// Heuristik halaman mati yang mengembalikan 200 (pesan umum).
pub fn looks_like_not_found(body: &str) -> bool {
    let low = body.to_ascii_lowercase();
    (low.contains("404") || low.contains("not found") || low.contains("tidak ditemukan"))
        && body.len() < 4096
        && !low.contains("<article")
}

/// Nama file aman untuk arsip (dipakai bila perlu).
pub fn safe_name(url: &str) -> String {
    let cleaned: String = url
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    cleaned.chars().take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_sources::MemorySettings;
    use std::sync::Arc;

    fn ctx() -> Arc<Ctx> {
        let http = Arc::new(
            cendekia_net::HttpClient::new(
                cendekia_net::NetConfig::new("Cendekia/test".into()),
                None,
            )
            .expect("http"),
        );
        Arc::new(Ctx::new(http, None, Arc::new(MemorySettings::default())))
    }

    #[test]
    fn status_classification_is_conservative() {
        assert_eq!(classify_status(200), LinkHealth::Alive { status: 200 });
        assert_eq!(classify_status(301), LinkHealth::Alive { status: 301 });
        assert_eq!(classify_status(404), LinkHealth::Dead { status: Some(404) });
        assert_eq!(classify_status(410), LinkHealth::Dead { status: Some(410) });
        assert_eq!(classify_status(403), LinkHealth::Unknown);
        assert_eq!(classify_status(429), LinkHealth::Unknown);
        assert_eq!(classify_status(503), LinkHealth::Unknown);
    }

    #[test]
    fn rejects_non_http_urls() {
        let c = ctx();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");
        rt.block_on(async {
            assert!(check_link(&c, "").await.is_err());
            assert!(check_link(&c, "ftp://x").await.is_err());
            assert!(check_link(&c, "javascript:alert(1)").await.is_err());
            assert!(archive_lookup(&c, "bukan url").await.is_err());
        });
    }

    #[test]
    fn heuristics_and_helpers() {
        assert!(looks_like_not_found("<html><h1>404 Not Found</h1></html>"));
        assert!(!looks_like_not_found(
            "<html><article><p>Artikel lengkap ...</p></article></html>"
        ));
        assert_eq!(
            safe_name("https://x.test/a b?c=1"),
            "https___x_test_a_b_c_1"
        );
        assert!(!has_spn_key(&ctx()));
    }
}
