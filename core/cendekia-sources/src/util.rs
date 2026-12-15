//! Pembantu HTTP dan teks untuk penyedia: percent-encoding, pengambilan JSON/teks dengan
//! validasi tipe konten, dan pembacaan nilai JSON yang toleran.

use crate::Ctx;
use cendekia_net::GetOptions;
use cendekia_types::{Error, Result};
use serde_json::Value;
use std::time::Duration;

/// Metadata umum: 7 hari (dokumen 6.3).
pub const TTL_METADATA: Option<Duration> = Some(Duration::from_secs(7 * 24 * 3600));
/// Hitungan sitasi: 24 jam.
pub const TTL_CITATIONS: Option<Duration> = Some(Duration::from_secs(24 * 3600));
/// Status retraksi: 24 jam.
pub const TTL_RETRACTION: Option<Duration> = Some(Duration::from_secs(24 * 3600));
/// Data statistik: 30 hari.
pub const TTL_STATS: Option<Duration> = Some(Duration::from_secs(30 * 24 * 3600));
/// Hasil pencarian: 1 jam (hemat kuota memperpanjang otomatis di `cendekia-net`).
pub const TTL_SEARCH: Option<Duration> = Some(Duration::from_secs(3600));
/// Tanpa cache.
pub const TTL_NONE: Option<Duration> = None;

/// Percent-encode ketat (RFC 3986 unreserved dipertahankan). Spasi menjadi `%20`.
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Menyusun URL dengan parameter query berurutan: `base?a=1&b=2`.
pub fn qs(base: &str, params: &[(&str, &str)]) -> String {
    let mut out = String::from(base);
    for (i, (k, v)) in params.iter().enumerate() {
        out.push(if i == 0 {
            if base.contains('?') {
                '&'
            } else {
                '?'
            }
        } else {
            '&'
        });
        out.push_str(k);
        out.push('=');
        out.push_str(&enc(v));
    }
    out
}

/// Hasil GET mentah setelah validasi batas dan tanpa retry tambahan di sini.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub status: u16,
    pub body: String,
    pub content_type: Option<String>,
}

fn allowed_type(ct: Option<&str>) -> bool {
    match ct {
        None => true,
        Some(t) => {
            let t = t
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            t.starts_with("application/json")
                || t.ends_with("+json")
                || t.starts_with("text/")
                || t.ends_with("+xml")
                || t == "application/xml"
                || t == "application/octet-stream"
                || t == "application/x-ndjson"
        }
    }
}

/// GET dengan TTL cache dan header tambahan (mis. kunci API). Menolak tipe konten biner.
pub async fn fetch(
    ctx: &Ctx,
    url: &str,
    ttl: Option<Duration>,
    headers: &[(String, String)],
) -> Result<Fetched> {
    let opts = GetOptions {
        ttl,
        range_start: None,
        headers: headers.to_vec(),
    };
    let resp = ctx.http.get(url, opts).await?;
    if !allowed_type(resp.content_type.as_deref()) {
        return Err(Error::Invalid(format!(
            "tipe konten tidak didukung: {}",
            resp.content_type.unwrap_or_default()
        )));
    }
    let body =
        String::from_utf8(resp.body).map_err(|_| Error::Invalid("respons bukan UTF-8".into()))?;
    Ok(Fetched {
        status: resp.status,
        body,
        content_type: resp.content_type,
    })
}

/// GET dan uraikan sebagai JSON. Status selain 200 menjadi galat jaringan (kecuali 404 → `None`).
pub async fn get_json(
    ctx: &Ctx,
    url: &str,
    ttl: Option<Duration>,
    headers: &[(String, String)],
) -> Result<Option<Value>> {
    let f = fetch(ctx, url, ttl, headers).await?;
    match f.status {
        200 => serde_json::from_str::<Value>(&f.body)
            .map(Some)
            .map_err(|e| Error::Invalid(format!("JSON tidak valid: {e}"))),
        404 | 410 => Ok(None),
        s => Err(Error::Network(format!("HTTP {s}"))),
    }
}

/// GET JSON; status non-200 menjadi galat (untuk endpoint yang wajib berhasil).
pub async fn json_required(
    ctx: &Ctx,
    url: &str,
    ttl: Option<Duration>,
    headers: &[(String, String)],
) -> Result<Value> {
    match get_json(ctx, url, ttl, headers).await? {
        Some(v) => Ok(v),
        None => Err(Error::Network("HTTP 404".into())),
    }
}

/// GET teks (XML/Atom/OAI). Status non-200 menjadi galat.
pub async fn get_text(
    ctx: &Ctx,
    url: &str,
    ttl: Option<Duration>,
    headers: &[(String, String)],
) -> Result<String> {
    let f = fetch(ctx, url, ttl, headers).await?;
    if f.status == 200 {
        Ok(f.body)
    } else {
        Err(Error::Network(format!("HTTP {}", f.status)))
    }
}

/// Menambahkan `mailto=<email>` bila pengguna mengisi email polite pool.
pub fn with_mailto(mut base: String, email: Option<&str>) -> String {
    if let Some(e) = email.map(str::trim).filter(|e| !e.is_empty()) {
        base.push(if base.contains('?') { '&' } else { '?' });
        base.push_str("mailto=");
        base.push_str(&enc(e));
    }
    base
}

/// Akses string dari JSON; string kosong dianggap tidak ada.
pub fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
}

/// Akses string bersarang `v[a][b]`.
pub fn s2(v: &Value, a: &str, b: &str) -> Option<String> {
    v.get(a).and_then(|x| s(x, b))
}

pub fn i64_of(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(|x| {
        x.as_i64()
            .or_else(|| x.as_f64().map(|f| f as i64))
            .or_else(|| x.as_str().and_then(|t| t.trim().parse().ok()))
    })
}

pub fn f64_of(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|t| t.trim().parse().ok()))
    })
}

/// Tahun 4 digit dari string tanggal (`2021-05-03` → 2021).
pub fn year_of_date(s: &str) -> Option<i32> {
    let head: String = s.chars().take(4).collect();
    head.parse::<i32>()
        .ok()
        .filter(|y| (1000..=3000).contains(y))
}

/// DOI ternormalisasi: huruf kecil, tanpa awalan URL/`doi:` dan spasi.
pub fn norm_doi(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    let t = t
        .strip_prefix("https://doi.org/")
        .or_else(|| t.strip_prefix("http://doi.org/"))
        .or_else(|| t.strip_prefix("https://dx.doi.org/"))
        .or_else(|| t.strip_prefix("http://dx.doi.org/"))
        .or_else(|| t.strip_prefix("doi:"))
        .unwrap_or(&t);
    t.trim().to_string()
}

/// Mengambil DOI dari sebuah URL bila ada (`doi.org/10.x/y`).
pub fn doi_from_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    for marker in ["doi.org/", "dx.doi.org/"] {
        if let Some(pos) = lower.find(marker) {
            let rest = &url[pos + marker.len()..];
            let doi = rest
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            if !doi.is_empty() {
                return Some(norm_doi(doi));
            }
        }
    }
    None
}

/// Membersihkan tag HTML/JATS ringan menjadi teks polos satu baris.
pub fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let decoded = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Header autentikasi Bearer.
pub fn bearer(key: &str) -> Vec<(String, String)> {
    vec![("Authorization".into(), format!("Bearer {key}"))]
}

/// Kunci API pengguna untuk layanan tertentu; `None` bila kosong.
pub fn key_for(ctx: &Ctx, service: cendekia_types::Service) -> Option<String> {
    ctx.settings
        .secret(service)
        .map(|s| s.0.trim().to_string())
        .filter(|k| !k.is_empty())
}

/// Tahun sekarang (UTC).
pub fn current_year() -> i32 {
    iso_date(cendekia_net::now_unix())
        .chars()
        .take(4)
        .collect::<String>()
        .parse()
        .unwrap_or(2024)
}

/// Tanggal ISO `YYYY-MM-DD` (UTC) dari waktu Unix.
pub fn iso_date(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_is_strict() {
        assert_eq!(enc("a b&c/d"), "a%20b%26c%2Fd");
        assert_eq!(enc("kemiskinan Aceh"), "kemiskinan%20Aceh");
        assert_eq!(
            qs("https://x.test/s", &[("q", "a b"), ("n", "2")]),
            "https://x.test/s?q=a%20b&n=2"
        );
    }

    #[test]
    fn doi_normalization_and_extraction() {
        assert_eq!(norm_doi("https://doi.org/10.1000/ABC"), "10.1000/abc");
        assert_eq!(norm_doi("doi:10.1000/X"), "10.1000/x");
        assert_eq!(
            doi_from_url("https://doi.org/10.1000/abc?x=1").as_deref(),
            Some("10.1000/abc")
        );
        assert_eq!(doi_from_url("https://example.org/x"), None);
    }

    #[test]
    fn strips_markup_and_decodes_entities() {
        assert_eq!(
            strip_tags("<jats:p>Halo&amp;  <b>dunia</b></jats:p>"),
            "Halo& dunia"
        );
    }

    #[test]
    fn date_helpers_match_known_dates() {
        assert_eq!(iso_date(0), "1970-01-01");
        assert_eq!(iso_date(1_700_000_000), "2023-11-14");
        assert!(current_year() >= 2024);
        assert_eq!(year_of_date("2021-05-03"), Some(2021));
        assert_eq!(
            with_mailto("https://a.test/x?q=1".into(), Some("a@b.id")),
            "https://a.test/x?q=1&mailto=a%40b.id"
        );
        assert_eq!(
            with_mailto("https://a.test/x".into(), None),
            "https://a.test/x"
        );
    }
}
