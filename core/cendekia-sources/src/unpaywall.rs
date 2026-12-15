//! Unpaywall (`api.unpaywall.org/v2/{doi}?email=`), Open Access Button
//! (`api.openaccessbutton.org/find?id={doi}`), dan Wayback Machine (`/wayback/available`).
//! Unpaywall mewajibkan email (pakai email polite pool pengguna) dan membatasi 100.000 panggilan/hari.

use crate::util::{norm_doi, qs, s, TTL_METADATA, TTL_RETRACTION};
use crate::Ctx;
use cendekia_types::{Error, OaLocation, Result};
use serde_json::Value;

/// Satu lokasi OA Unpaywall (`oa_locations[]`).
pub fn parse_locations(v: &Value) -> Vec<OaLocation> {
    let mut out = Vec::new();
    if let Some(best) = v.get("best_oa_location").filter(|b| !b.is_null()) {
        if let Some(loc) = location_from(best) {
            out.push(loc);
        }
    }
    if let Some(arr) = v.get("oa_locations").and_then(Value::as_array) {
        for item in arr {
            if let Some(loc) = location_from(item) {
                if !out.iter().any(|l| l.url == loc.url) {
                    out.push(loc);
                }
            }
            if out.len() >= 5 {
                break;
            }
        }
    }
    out
}

/// `version` Unpaywall (`publishedVersion` → `published`, `acceptedVersion` → `accepted`, `submittedVersion` → `submitted`).
pub fn normalize_version(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "publishedversion" | "published" | "vor" => "published".into(),
        "acceptedversion" | "accepted" | "am" => "accepted".into(),
        "submittedversion" | "submitted" => "submitted".into(),
        other => other.to_string(),
    }
}

fn location_from(l: &Value) -> Option<OaLocation> {
    let url = s(l, "url_for_pdf").or_else(|| s(l, "url"))?;
    if !url.starts_with("http") {
        return None;
    }
    let version = s(l, "version").map(|v| normalize_version(&v));
    let license = s(l, "license");
    let host = s(l, "host_type").or_else(|| s(l, "repository_institution"));
    Some(OaLocation {
        url,
        version,
        license,
        host,
    })
}

/// Email wajib untuk Unpaywall. `None` bila pengguna belum mengisi email.
pub fn unpaywall_email(ctx: &Ctx) -> Option<String> {
    ctx.settings
        .polite_email()
        .or_else(|| ctx.settings.get("polite_email"))
        .map(|e| e.trim().to_string())
        .filter(|e| e.contains('@') && e.len() >= 5)
}

/// Ambil data OA satu DOI dari Unpaywall. `None` bila DOI tidak dikenal.
pub async fn lookup(ctx: &Ctx, doi: &str) -> Result<Option<Value>> {
    let email = unpaywall_email(ctx)
        .ok_or_else(|| Error::Unavailable("unpaywall: isi email di Pengaturan".into()))?;
    let d = norm_doi(doi);
    let url = qs(
        &format!("{}/v2/{}", ctx.endpoints.unpaywall, crate::util::enc(&d)),
        &[("email", email.as_str())],
    );
    crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await
}

/// Lokasi OA untuk DOI via Unpaywall.
pub async fn locations(ctx: &Ctx, doi: &str) -> Result<Vec<OaLocation>> {
    Ok(lookup(ctx, doi)
        .await?
        .map(|v| parse_locations(&v))
        .unwrap_or_default())
}

/// `is_oa` dari respons Unpaywall.
pub fn is_oa(v: &Value) -> Option<bool> {
    v.get("is_oa").and_then(Value::as_bool)
}

/// Lisensi pertama yang tidak kosong dari lokasi terbaik.
pub fn best_license(v: &Value) -> Option<String> {
    for loc in [
        v.get("best_oa_location"),
        v.get("oa_locations").and_then(|a| a.get(0)),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(l) = s(loc, "license") {
            return Some(l);
        }
    }
    None
}

/// Open Access Button: cari salinan gratis untuk DOI. Respons berisi `metadata` dan/atau `url`.
pub async fn oabutton_find(ctx: &Ctx, doi: &str) -> Result<Option<OaLocation>> {
    let d = norm_doi(doi);
    let url = qs(
        &format!("{}/find", ctx.endpoints.oabutton),
        &[("id", d.as_str())],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_RETRACTION, &[]).await? else {
        return Ok(None);
    };
    let loc = location_from_oabutton(&v);
    Ok(loc)
}

pub fn location_from_oabutton(v: &Value) -> Option<OaLocation> {
    let url = s(v, "url")
        .or_else(|| v.get("metadata").and_then(|m| s(m, "url")))
        .or_else(|| {
            v.get("locations")
                .and_then(|l| l.as_array())
                .and_then(|a| a.first())
                .and_then(|x| s(x, "url"))
        })?;
    if !url.starts_with("http") {
        return None;
    }
    Some(OaLocation {
        url,
        version: Some("submitted".into()),
        license: s(v, "licence").or_else(|| s(v, "license")),
        host: Some("openaccessbutton".into()),
    })
}

/// Wayback `/wayback/available?url=...`: mengembalikan URL arsip terdekat bila ada.
pub async fn wayback_available(ctx: &Ctx, url: &str) -> Result<Option<String>> {
    let api = qs(
        &format!("{}/wayback/available", ctx.endpoints.wayback),
        &[("url", url.trim())],
    );
    let Some(v) = crate::util::get_json(ctx, &api, TTL_RETRACTION, &[]).await? else {
        return Ok(None);
    };
    Ok(archived_url_from(&v))
}

pub fn archived_url_from(v: &Value) -> Option<String> {
    v.get("archived_snapshots")
        .and_then(|a| a.get("closest"))
        .and_then(|c| s(c, "url"))
        .filter(|u| u.starts_with("http"))
}

/// URL Save Page Now (F11) — membutuhkan kunci `access:secret` milik pengguna. Kunci dikirim
/// sebagai header `Authorization: LOW access:secret` (bukan di URL) agar tidak bocor ke log host.
pub fn save_page_now_request(ctx: &Ctx, target: &str) -> Result<(String, Vec<(String, String)>)> {
    let creds = ctx
        .settings
        .secret(cendekia_types::Service::Spn)
        .map(|s| s.0.trim().to_string())
        .filter(|k| !k.is_empty())
        .ok_or_else(|| Error::Unavailable("wayback: butuh kunci SPN".into()))?;
    if !creds.contains(':') {
        return Err(Error::Invalid(
            "kunci SPN harus berformat access:secret".into(),
        ));
    }
    let url = qs(
        &format!("{}/save", ctx.endpoints.wayback),
        &[("url", target.trim()), ("capture_all", "on")],
    );
    Ok((url, vec![("Authorization".into(), format!("LOW {creds}"))]))
}

/// Memanggil Save Page Now untuk mengarsipkan `target`. Mengembalikan URL arsip bila tersedia.
pub async fn save_page_now(ctx: &Ctx, target: &str) -> Result<Option<String>> {
    let (url, headers) = save_page_now_request(ctx, target)?;
    let resp = crate::util::fetch(ctx, &url, None, &headers).await?;
    if resp.status != 200 && resp.status != 302 && resp.status != 201 {
        return Err(Error::Network(format!("SPN HTTP {}", resp.status)));
    }
    // Respons SPN berupa JSON `{"url": "...", "job_id": ...}`; bila bukan JSON, anggap sukses tanpa URL.
    Ok(serde_json::from_str::<Value>(&resp.body)
        .ok()
        .and_then(|v| s(&v, "url"))
        .filter(|u| u.starts_with("http")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_unpaywall_locations_with_version_mapping() {
        let v = json!({
            "best_oa_location": {"url": "https://repo.test/a.pdf", "url_for_pdf": "https://repo.test/a.pdf",
                "version": "publishedVersion", "license": "cc-by", "host_type": "repository"},
            "oa_locations": [
                {"url": "https://repo.test/a.pdf", "version": "publishedVersion"},
                {"url": "https://pub.test/a", "version": "acceptedVersion", "license": "cc-by-nc"}
            ]
        });
        let locs = parse_locations(&v);
        assert_eq!(locs.len(), 2);
        assert_eq!(locs[0].version.as_deref(), Some("published"));
        assert_eq!(locs[0].license.as_deref(), Some("cc-by"));
        assert_eq!(locs[1].version.as_deref(), Some("accepted"));
        assert_eq!(best_license(&v).as_deref(), Some("cc-by"));
        assert_eq!(is_oa(&json!({"is_oa": true})), Some(true));
    }

    #[test]
    fn parses_oabutton_and_wayback_payloads() {
        let loc =
            location_from_oabutton(&json!({"url": "https://oa.test/x.pdf", "licence": "CC BY"}))
                .expect("location");
        assert_eq!(loc.url, "https://oa.test/x.pdf");
        assert!(location_from_oabutton(&json!({})).is_none());
        let wayback = json!({"archived_snapshots": {"closest": {"url": "https://web.archive.org/web/2020/https://x.test"}}});
        assert_eq!(
            archived_url_from(&wayback).as_deref(),
            Some("https://web.archive.org/web/2020/https://x.test")
        );
        assert!(archived_url_from(&json!({"archived_snapshots": {}})).is_none());
    }

    #[test]
    fn version_normalization() {
        assert_eq!(normalize_version("submittedVersion"), "submitted");
        assert_eq!(normalize_version("vor"), "published");
        assert_eq!(normalize_version("AcceptedVersion"), "accepted");
    }
}
