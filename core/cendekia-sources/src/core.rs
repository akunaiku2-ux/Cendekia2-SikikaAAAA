//! CORE v3 (`api.core.ac.uk/v3`): kunci API milik pengguna wajib (header `Authorization: Bearer`);
//! pencarian `POST`/`GET /search/works`, batas laju gratis ~5 permintaan/10 detik.

use crate::util::key_for;
use crate::util::{bearer, norm_doi, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::{needs_key, Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result, Service,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub const BASE: &str = "https://api.core.ac.uk/v3";

fn headers(ctx: &Ctx) -> Result<Vec<(String, String)>> {
    let key = key_for(ctx, Service::Core).ok_or_else(|| needs_key("core", "CORE"))?;
    Ok(bearer(&key))
}

fn ttl_for(
    h: &[(String, String)],
    ttl: Option<std::time::Duration>,
) -> Option<std::time::Duration> {
    if h.is_empty() {
        ttl
    } else {
        None
    }
}

fn pick_lang(v: &Value) -> Option<String> {
    if let Some(code) = s(v, "languageCode") {
        return Some(code.to_ascii_lowercase());
    }
    if let Some(lang) = v.get("language").and_then(|l| s(l, "code")) {
        return Some(lang.to_ascii_lowercase());
    }
    None
}

/// Mengubah satu work CORE menjadi `Record`.
pub fn parse_work(w: &Value, fetched_at: i64) -> Option<Record> {
    let title = s(w, "title")?;
    let core_id = s(w, "id")
        .or_else(|| crate::util::i64_of(w, "id").map(|x| x.to_string()))
        .unwrap_or_default();
    let doi = s(w, "doi")
        .map(|d| norm_doi(&d))
        .filter(|d| d.starts_with("10."));
    let authors = w
        .get("authors")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let name = s(a, "name")?;
                    Some(AuthorMeta {
                        name,
                        ..Default::default()
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let download_url = s(w, "downloadUrl").filter(|u| u.starts_with("http"));
    let fulltext_url = download_url.clone().or_else(|| {
        w.get("links").and_then(|l| l.as_array()).and_then(|a| {
            a.iter()
                .find_map(|x| s(x, "url").filter(|u| u.contains("pdf")))
        })
    });
    let oa_locations = fulltext_url
        .iter()
        .map(|u| OaLocation {
            url: u.clone(),
            version: Some("submitted".into()),
            license: s(w, "license"),
            host: Some("core".into()),
        })
        .collect();
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if let Some(u) = s(w, "sourceFulltextUrls").or_else(|| {
        w.get("sourceFulltextUrls")
            .and_then(|a| a.as_array())
            .and_then(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .next()
                    .map(str::to_string)
            })
    }) {
        if u.starts_with("http") && !urls.contains(&u) {
            urls.push(u);
        }
    }
    if let Some(u) = &fulltext_url {
        if !urls.contains(u) {
            urls.push(u.clone());
        }
    }
    if urls.is_empty() {
        if !core_id.is_empty() {
            urls.push(format!("https://core.ac.uk/works/{core_id}"));
        } else {
            return None;
        }
    }
    let mut source_ids = BTreeMap::new();
    if !core_id.is_empty() {
        source_ids.insert("core".to_string(), core_id);
    }
    let id_internal = match &doi {
        Some(d) => format!("doi:{d}"),
        None => format!(
            "core:{}",
            source_ids.get("core").cloned().unwrap_or_default()
        ),
    };
    let year = w
        .get("yearPublished")
        .and_then(Value::as_i64)
        .map(|y| y as i32);
    let kind = match s(w, "documentType")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "thesis" | "dissertation" => Kind::Thesis,
        "book" => Kind::Book,
        "research" | "article" | "conference_item" => Kind::Article,
        _ => Kind::Article,
    };
    Some(Record {
        id_internal,
        kind,
        title,
        authors,
        year,
        venue: w
            .get("journals")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|j| s(j, "title"))
            .or_else(|| s(w, "publisher")),
        doi,
        urls,
        r#abstract: s(w, "abstract").map(|a| strip_tags(&a)),
        lang: pick_lang(w),
        subjects: w
            .get("fieldOfStudy")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        citation_count: w.get("citationCount").and_then(Value::as_u64),
        oa_status: Some("green".into()),
        oa_locations,
        license: s(w, "license"),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "core".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

pub fn parse_results(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|w| parse_work(w, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian work CORE (butuh kunci).
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let h = headers(ctx)?;
    let base = format!("{}/search/works/", ctx.endpoints.core);
    let limit = q.page_size.clamp(1, 50).to_string();
    let offset = (q.page.max(1).saturating_sub(1) * q.page_size.clamp(1, 50)).to_string();
    let mut params: Vec<(&str, String)> = vec![
        ("q", q.text.trim().to_string()),
        ("limit", limit),
        ("offset", offset),
    ];
    if let (Some(a), Some(b)) = (q.year_from, q.year_to) {
        params.push((
            "q",
            format!(
                "{} AND yearPublished>={a} AND yearPublished<={b}",
                q.text.trim()
            ),
        ));
    }
    let mapped = params
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect::<Vec<_>>();
    let url = qs(&base, &mapped);
    let ttl = ttl_for(&h, TTL_SEARCH);
    let Some(v) = crate::util::get_json(ctx, &url, ttl, &h).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_results(&v, cendekia_net::now_unix()))
}

/// Ambil satu work CORE lewat ID CORE.
pub async fn get_work(ctx: &Ctx, core_id: &str) -> Result<Option<Record>> {
    let h = headers(ctx)?;
    let url = format!(
        "{}/works/{}",
        ctx.endpoints.core,
        crate::util::enc(core_id.trim())
    );
    let ttl = ttl_for(&h, TTL_METADATA);
    let Some(v) = crate::util::get_json(ctx, &url, ttl, &h).await? else {
        return Ok(None);
    };
    Ok(parse_work(&v, cendekia_net::now_unix()))
}

/// Mencari satu work CORE lewat DOI (`GET /search/works/?q=doi:"..."&limit=1`). Dipakai resolver
/// akses F10 langkah 4.
pub async fn lookup_by_doi(ctx: &Ctx, doi: &str) -> Result<Option<Record>> {
    let h = headers(ctx)?;
    let base = format!("{}/search/works/", ctx.endpoints.core);
    let query = format!("doi:\"{}\"", norm_doi(doi));
    let url = qs(&base, &[("q", query.as_str()), ("limit", "1")]);
    let ttl = ttl_for(&h, TTL_METADATA);
    let Some(v) = crate::util::get_json(ctx, &url, ttl, &h).await? else {
        return Ok(None);
    };
    Ok(parse_results(&v, cendekia_net::now_unix())
        .into_iter()
        .next())
}

/// Penyedia CORE (kunci wajib; tanpa kunci mengembalikan galat `Unavailable` yang ditampilkan UI
/// sebagai sumber yang butuh kunci).
pub struct CoreProvider;

#[async_trait]
impl Provider for CoreProvider {
    fn id(&self) -> &'static str {
        "core"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Article, Kind::Thesis, Kind::Book]
    }
    fn capabilities(&self) -> Caps {
        Caps {
            search: true,
            lookup_by_id: true,
            citations: false,
            oa_locations: true,
            requires_key: true,
        }
    }
    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>> {
        search(ctx, q).await
    }
    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        match id.kind {
            IdentKind::Internal => {
                if let Some(c) = id.value.trim().strip_prefix("core:") {
                    get_work(ctx, c).await
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_core_work() {
        let w = json!({
            "id": 12345,
            "title": "Analisis Kredit Mikro",
            "doi": "10.1000/ABC",
            "yearPublished": 2021,
            "authors": [{"name": "Siti Aminah"}],
            "abstract": "<p>Abstrak CORE.</p>",
            "downloadUrl": "https://core.ac.uk/download/1.pdf",
            "documentType": "research",
            "language": {"code": "en"},
            "fieldOfStudy": ["Economics"],
            "citationCount": 3,
            "license": "CC BY"
        });
        let r = parse_work(&w, 1).expect("record");
        assert_eq!(r.doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(r.year, Some(2021));
        assert_eq!(r.id_internal, "doi:10.1000/abc");
        assert_eq!(r.r#abstract.as_deref(), Some("Abstrak CORE."));
        assert_eq!(r.lang.as_deref(), Some("en"));
        assert_eq!(r.oa_locations[0].url, "https://core.ac.uk/download/1.pdf");
        assert_eq!(r.source_ids.get("core").map(String::as_str), Some("12345"));
    }

    #[test]
    fn missing_doi_uses_core_id() {
        let w = json!({"id": 7, "title": "Tanpa DOI"});
        let r = parse_work(&w, 0).expect("record");
        assert_eq!(r.id_internal, "core:7");
        assert_eq!(r.urls[0], "https://core.ac.uk/works/7");
    }
}
