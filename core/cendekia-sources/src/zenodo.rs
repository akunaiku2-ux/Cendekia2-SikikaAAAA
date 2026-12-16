//! Zenodo (`zenodo.org/api/records`): dataset/perangkat lunak dengan DOI, `related_identifiers`,
//! `resource_type`, lisensi. Tanpa kunci (batas bersama); kunci opsional tidak diwajibkan.

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::Ctx;
use cendekia_types::{
    AuthorMeta, IndicatorCandidate, Kind, LicenseGuidance, Provenance, Query, Record, Result,
};
use serde_json::Value;
use std::collections::BTreeMap;

/// Peta jenis sumber daya Zenodo ke `Kind`.
pub fn kind_from_resource_type(t: &str) -> Kind {
    match t.to_ascii_lowercase().as_str() {
        "dataset" => Kind::Dataset,
        "software" | "computationalnotebook" => Kind::Dataset,
        "publication" | "article" | "preprint" | "thesis" | "report" => Kind::Article,
        "book" | "section" | "book-section" => Kind::Book,
        "image" | "video" | "audio" | "other" => Kind::Dataset,
        _ => Kind::Dataset,
    }
}

/// Normalisasi DOI Zenodo (beberapa record menulis `10.5281/zenodo...` di field `doi`).
pub fn norm_zenodo_doi(raw: &str) -> String {
    crate::util::norm_doi(raw)
}

/// Mengubah satu record Zenodo menjadi `Record`.
pub fn parse_record(v: &Value, fetched_at: i64) -> Option<Record> {
    let meta = v.get("metadata").unwrap_or(v);
    let title = s(meta, "title")
        .or_else(|| s(v, "title"))
        .map(|t| strip_tags(&t))
        .filter(|t| !t.is_empty())?;
    let doi = s(v, "doi")
        .or_else(|| s(v, "conceptdoi"))
        .or_else(|| s(meta, "doi"))
        .map(|d| norm_zenodo_doi(&d));
    let mut authors = Vec::new();
    if let Some(creators) = meta.get("creators").and_then(Value::as_array) {
        for c in creators {
            let name = s(c, "name").unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let orcid =
                s(c, "orcid").map(|o| o.trim_start_matches("https://orcid.org/").to_string());
            let affiliation = c
                .get("affiliation")
                .and_then(|a| a.as_str().map(str::to_string).or_else(|| s(a, "name")));
            authors.push(AuthorMeta {
                name,
                orcid,
                affiliation,
                country: None,
            });
        }
    }
    let year = s(meta, "publication_date")
        .or_else(|| s(v, "publication_date"))
        .and_then(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
    let rt = meta
        .get("resource_type")
        .and_then(|r| s(r, "type"))
        .unwrap_or_else(|| "dataset".into());
    let kind = kind_from_resource_type(&rt);
    let license = meta
        .get("license")
        .and_then(|l| s(l, "id").or_else(|| l.as_str().map(str::to_string)));
    let subjects: Vec<String> = meta
        .get("keywords")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .take(10)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if let Some(links) = v.get("links") {
        if let Some(self_html) = s(links, "self_html").or_else(|| s(links, "html")) {
            if !urls.contains(&self_html) {
                urls.push(self_html);
            }
        }
    }
    let file_urls: Vec<String> = v
        .get("files")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    s(f, "links")
                        .and_then(|l| {
                            serde_json::from_str::<Value>(&l)
                                .ok()
                                .and_then(|v| s(&v, "self"))
                        })
                        .or_else(|| {
                            s(f, "key").map(|k| {
                                format!(
                                    "https://zenodo.org/records/{}/files/{k}",
                                    s(v, "id").unwrap_or_default()
                                )
                            })
                        })
                })
                .filter(|u| u.starts_with("http"))
                .take(3)
                .collect()
        })
        .unwrap_or_default();
    for f in &file_urls {
        if !urls.contains(f) {
            urls.push(f.clone());
        }
    }
    let mut source_ids = BTreeMap::new();
    if let Some(id) = v.get("id").and_then(|x| {
        x.as_i64()
            .map(|n| n.to_string())
            .or_else(|| x.as_str().map(str::to_string))
    }) {
        source_ids.insert("zenodo".to_string(), id);
    }
    let related_dois = related_identifiers(v);
    if !related_dois.is_empty() {
        source_ids.insert("zenodo_related".to_string(), related_dois.join(","));
    }
    let id_internal = match &doi {
        Some(d) => format!("doi:{d}"),
        None => format!(
            "zenodo:{}",
            source_ids.get("zenodo").cloned().unwrap_or_default()
        ),
    };
    Some(Record {
        id_internal,
        kind,
        title,
        authors,
        year,
        venue: s(meta, "publisher").or_else(|| Some("Zenodo".into())),
        doi,
        urls,
        r#abstract: s(meta, "description").map(|d| strip_tags(&d)),
        subjects,
        license,
        oa_status: Some("open".into()),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "zenodo".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// DOI terkait dari `related_identifiers` (hanya identifier DOI).
pub fn related_identifiers(v: &Value) -> Vec<String> {
    let meta = v.get("metadata").unwrap_or(v);
    meta.get("related_identifiers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|r| {
                    let scheme = s(r, "scheme").unwrap_or_default().to_ascii_lowercase();
                    let id = s(r, "identifier")?;
                    if scheme == "doi" || id.starts_with("10.") {
                        Some(crate::util::norm_doi(&id))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_hits(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.pointer("/hits/hits")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|r| parse_record(r, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian record Zenodo.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/api/records", ctx.endpoints.zenodo);
    let size = q.page_size.clamp(1, 50).to_string();
    let page = q.page.max(1).to_string();
    let url = qs(
        &base,
        &[
            ("q", q.text.trim()),
            ("size", &size),
            ("page", &page),
            ("sort", "bestmatch"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let mut out = parse_hits(&v, cendekia_net::now_unix());
    if let Some(kinds) = (!q.kinds.is_empty()).then(|| q.kinds.clone()) {
        out.retain(|r| kinds.contains(&r.kind));
    }
    Ok(out)
}

/// Ambil satu record Zenodo lewat ID numerik.
pub async fn get_record(ctx: &Ctx, id: &str) -> Result<Option<Record>> {
    let url = format!(
        "{}/api/records/{}",
        ctx.endpoints.zenodo,
        crate::util::enc(id.trim())
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    Ok(parse_record(&v, cendekia_net::now_unix()))
}

/// Kandidat indikator dari record dataset Zenodo (F21).
pub async fn find_indicators(ctx: &Ctx, terms: &[String]) -> Result<Vec<IndicatorCandidate>> {
    let base = format!("{}/api/records", ctx.endpoints.zenodo);
    let query = terms.join(" ");
    let url = qs(
        &base,
        &[
            ("q", &query),
            ("type", "dataset"),
            ("size", "10"),
            ("sort", "bestmatch"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_hits(&v, 0)
        .into_iter()
        .map(|r| IndicatorCandidate {
            id: format!(
                "zenodo:{}",
                r.source_ids.get("zenodo").cloned().unwrap_or_default()
            ),
            title: r.title,
            source: "Zenodo".into(),
        })
        .collect())
}

/// Panduan penggunaan ulang dari ID lisensi (mis. `cc-by-4.0`).
pub fn license_guidance_for(id: &str) -> LicenseGuidance {
    let low = id.to_ascii_lowercase();
    let reuse = low.contains("cc")
        || low.contains("open")
        || low.contains("mit")
        || low.contains("apache")
        || low.contains("public");
    let attribution = low.contains("-by")
        || (low.contains("cc") && !low.contains("cc0") && !low.contains("zero"));
    LicenseGuidance {
        summary: format!("Lisensi sumber: {id}"),
        reuse_allowed: Some(reuse),
        attribution_required: Some(attribution),
    }
}

/// Jumlah total hit Zenodo (untuk paginasi).
pub fn total_hits(v: &Value) -> u64 {
    i64_of(v.get("hits").unwrap_or(&Value::Null), "total")
        .unwrap_or(0)
        .max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_zenodo_record_with_files_and_related_dois() {
        let v = json!({
            "id": 123456,
            "doi": "10.5281/zenodo.123456",
            "links": {"self_html": "https://zenodo.org/records/123456"},
            "metadata": {
                "title": "Data Kemiskinan Aceh 2024",
                "description": "<p>Dataset terbuka.</p>",
                "publication_date": "2024-06-01",
                "resource_type": {"type": "dataset"},
                "license": {"id": "cc-by-4.0"},
                "keywords": ["kemiskinan", "aceh"],
                "creators": [{"name": "Aminah, Siti", "orcid": "https://orcid.org/0000-0002-1825-0097", "affiliation": "Unsyiah"}],
                "related_identifiers": [{"identifier": "10.1000/PAPER", "scheme": "doi", "relation": "isSupplementTo"},
                                        {"identifier": "https://example.org/x", "scheme": "url"}]
            },
            "files": [{"key": "data.csv", "links": {"self": "https://zenodo.org/api/records/123456/files/data.csv/content"}}]
        });
        let r = parse_record(&v, 1).expect("record");
        assert_eq!(r.kind, Kind::Dataset);
        assert_eq!(r.doi.as_deref(), Some("10.5281/zenodo.123456"));
        assert_eq!(r.year, Some(2024));
        assert_eq!(r.authors[0].orcid.as_deref(), Some("0000-0002-1825-0097"));
        assert_eq!(r.license.as_deref(), Some("cc-by-4.0"));
        assert_eq!(r.subjects.len(), 2);
        assert!(r.urls.iter().any(|u| u.contains("files/data.csv")));
        assert!(r
            .source_ids
            .get("zenodo_related")
            .unwrap()
            .contains("10.1000/paper"));
        assert_eq!(
            r.source_ids.get("zenodo").map(String::as_str),
            Some("123456")
        );
    }

    #[test]
    fn license_guidance_flags_reuse_and_attribution() {
        let g = license_guidance_for("cc-by-4.0");
        assert_eq!(g.reuse_allowed, Some(true));
        assert_eq!(g.attribution_required, Some(true));
        let c0 = license_guidance_for("cc0-1.0");
        assert_eq!(c0.reuse_allowed, Some(true));
        assert_eq!(c0.attribution_required, Some(false));
        let nc = license_guidance_for("cc-by-nc-4.0");
        assert_eq!(nc.reuse_allowed, Some(true));
    }
}
