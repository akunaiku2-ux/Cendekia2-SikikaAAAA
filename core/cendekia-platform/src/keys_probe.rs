//! Uji koneksi kunci layanan (F57). Hanya satu permintaan ringan per layanan, lewat `cendekia-net`
//! tanpa cache, sehingga kunci tidak pernah ditulis ke basis data. Kunci tidak pernah ikut dalam
//! hasil uji (hanya kategori), dan URL yang memuat kunci tidak pernah dikembalikan.

use cendekia_net::{GetOptions, HttpClient};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// Layanan menerima kunci (HTTP 2xx).
    Valid,
    /// Layanan menolak kunci (HTTP 401/403).
    Rejected,
    /// Tidak tercapai, galat jaringan, atau status lain.
    Unavailable,
    /// Layanan tidak punya uji sederhana (mis. BYOK AI, atau ID Zotero yang butuh pasangan kunci).
    NotTestable,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Probe {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

/// Permintaan uji per layanan. Semua kunci dikirim lewat header, tidak pernah lewat URL.
/// Endpoint selain OpenAlex belum diverifikasi dari sandbox; lihat docs/limits/A1.md.
pub fn probe_for(service: &str, key: &str) -> Option<Probe> {
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    let one = |url: &str, name: &str, value: String| Probe {
        url: url.to_string(),
        headers: vec![(name.to_string(), value)],
    };
    Some(match service {
        "bps" => one(
            "https://webapi.bps.go.id/v1/api/list/model/data/lang/ind/domain/0000/var/31",
            "X-API-Key",
            key.to_string(),
        ),
        "core" => one(
            "https://api.core.ac.uk/v3/search/works?q=test&limit=1",
            "Authorization",
            format!("Bearer {key}"),
        ),
        "semantic_scholar" => one(
            "https://api.semanticscholar.org/graph/v1/paper/search?query=test&limit=1",
            "x-api-key",
            key.to_string(),
        ),
        "zotero_key" => one(
            "https://api.zotero.org/keys/current",
            "Zotero-API-Key",
            key.to_string(),
        ),
        "wayback" => one(
            "https://web.archive.org/save/status/user",
            "Authorization",
            format!("LOW {key}"),
        ),
        "openalex" => one(
            "https://api.openalex.org/rate-limit",
            "Authorization",
            format!("Bearer {key}"),
        ),
        _ => return None,
    })
}

pub fn classify(status: u16) -> ProbeOutcome {
    match status {
        200..=299 => ProbeOutcome::Valid,
        401 | 403 => ProbeOutcome::Rejected,
        _ => ProbeOutcome::Unavailable,
    }
}

pub async fn test(http: &HttpClient, service: &str, key: &str) -> ProbeOutcome {
    let Some(probe) = probe_for(service, key) else {
        return ProbeOutcome::NotTestable;
    };
    let opts = GetOptions {
        ttl: None,
        range_start: None,
        headers: probe.headers,
    };
    match http.get(&probe.url, opts).await {
        Ok(resp) => classify(resp.status),
        Err(_) => ProbeOutcome::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_statuses() {
        assert_eq!(classify(200), ProbeOutcome::Valid);
        assert_eq!(classify(204), ProbeOutcome::Valid);
        assert_eq!(classify(401), ProbeOutcome::Rejected);
        assert_eq!(classify(403), ProbeOutcome::Rejected);
        assert_eq!(classify(500), ProbeOutcome::Unavailable);
        assert_eq!(classify(429), ProbeOutcome::Unavailable);
    }

    #[test]
    fn empty_or_unknown_service_is_not_testable() {
        assert!(probe_for("openalex", "   ").is_none());
        assert!(probe_for("byok_ai", "sk-x").is_none());
        assert!(probe_for("zotero_id", "123").is_none());
    }

    #[test]
    fn keys_travel_in_headers_never_in_urls() {
        for service in [
            "bps",
            "core",
            "semantic_scholar",
            "zotero_key",
            "wayback",
            "openalex",
        ] {
            let probe = probe_for(service, "RAHASIA123").expect("testable");
            assert!(!probe.url.contains("RAHASIA123"), "{service}");
            assert!(
                probe.headers.iter().any(|(_, v)| v.contains("RAHASIA123")),
                "{service}"
            );
            assert!(probe.url.starts_with("https://"), "{service}");
        }
    }

    #[test]
    fn openalex_uses_documented_rate_limit_endpoint() {
        let probe = probe_for("openalex", "k").expect("testable");
        assert_eq!(probe.url, "https://api.openalex.org/rate-limit");
        assert_eq!(
            probe.headers,
            vec![("Authorization".to_string(), "Bearer k".to_string())]
        );
    }
}
