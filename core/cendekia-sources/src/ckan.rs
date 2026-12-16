//! Portal CKAN (data.go.id): `GET /api/3/action/package_search?q=&rows=` dan
//! `package_show?id=`. Dataset pemerintah Indonesia; lisensi dibaca dari `license_id`/`license_title`.

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::Ctx;
use cendekia_types::{Error, IndicatorCandidate, Kind, Provenance, Query, Record, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// Peta lisensi CKAN ke label ringkas. `license_id` umum: `cc-by-4.0`, `cc-by-sa-4.0`,
/// `cc-zero`, `open-data`, `odbl`, `other-open`.
pub fn license_label(id: &str, title: Option<&str>) -> Option<String> {
    match id.trim().to_ascii_lowercase().as_str() {
        "cc-by-4.0" => Some("CC BY 4.0".into()),
        "cc-by-sa-4.0" => Some("CC BY-SA 4.0".into()),
        "cc-by-nc-4.0" => Some("CC BY-NC 4.0".into()),
        "cc-zero" => Some("CC0 1.0".into()),
        "odbl" => Some("ODbL 1.0".into()),
        "open-data" => Some("Open Data".into()),
        "" => None,
        _ => title.map(str::to_string),
    }
}

/// Mengubah satu paket CKAN menjadi `Record` (Kind::Dataset).
pub fn parse_package(p: &Value, fetched_at: i64) -> Option<Record> {
    let title = s(p, "title")
        .or_else(|| s(p, "name"))
        .or_else(|| s(p, "id"))?;
    let id = s(p, "id").or_else(|| s(p, "name"))?;
    let mut urls = Vec::new();
    let base_url = s(p, "url");
    let portal = s(p, "portal_url");
    let page = match &portal {
        Some(portal) => format!(
            "{}/dataset/{}",
            portal.trim_end_matches('/'),
            s(p, "name").unwrap_or_else(|| id.clone())
        ),
        None => format!(
            "https://data.go.id/dataset/{}",
            s(p, "name").unwrap_or_else(|| id.clone())
        ),
    };
    urls.push(page);
    let mut extra_urls: Vec<String> = Vec::new();
    if let Some(resources) = p.get("resources").and_then(Value::as_array) {
        for r in resources {
            if let Some(u) = s(r, "url") {
                if u.starts_with("http") && !extra_urls.contains(&u) {
                    extra_urls.push(u);
                }
            }
            if extra_urls.len() >= 4 {
                break;
            }
        }
    }
    urls.extend(extra_urls);
    let notes = s(p, "notes")
        .map(|n| strip_tags(&n))
        .filter(|n| !n.is_empty());
    let license = s(p, "license_id")
        .map(|id| license_label(&id, s(p, "license_title").as_deref()).unwrap_or_default())
        .filter(|l| !l.is_empty())
        .or_else(|| s(p, "license_title"));
    let org = p
        .get("organization")
        .and_then(|o| s(o, "title").or_else(|| s(o, "name")));
    let authors = org
        .iter()
        .map(|name| cendekia_types::AuthorMeta {
            name: name.clone(),
            ..Default::default()
        })
        .collect();
    let subjects: Vec<String> = p
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| s(t, "display_name").or_else(|| s(t, "name")))
                .take(8)
                .collect()
        })
        .unwrap_or_default();
    let year = s(p, "metadata_created")
        .or_else(|| s(p, "metadata_modified"))
        .and_then(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
    let mut source_ids = BTreeMap::new();
    source_ids.insert("ckan".to_string(), id.clone());
    let _ = base_url;
    Some(Record {
        id_internal: format!("ckan:{id}"),
        kind: Kind::Dataset,
        title,
        authors,
        year,
        venue: org,
        urls,
        r#abstract: notes,
        subjects,
        lang: Some("id".into()),
        license,
        oa_status: Some("open".into()),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "ckan".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// Mengurai `package_search`.
pub fn parse_search(v: &Value, fetched_at: i64, portal_url: Option<&str>) -> Vec<Record> {
    let result = v.get("result").unwrap_or(&Value::Null);
    let arr = result.get("results").and_then(Value::as_array);
    let mut out = Vec::new();
    if let Some(arr) = arr {
        for p in arr {
            let mut p = p.clone();
            if let (Some(portal), Some(obj)) = (portal_url, p.as_object_mut()) {
                obj.entry("portal_url".to_string())
                    .or_insert_with(|| Value::String(portal.to_string()));
            }
            if let Some(r) = parse_package(&p, fetched_at) {
                out.push(r);
            }
        }
    }
    out
}

/// Pencarian dataset pada portal CKAN (`data.go.id`).
pub async fn package_search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/api/3/action/package_search", ctx.endpoints.ckan);
    let rows = q.page_size.clamp(1, 50).to_string();
    let start = (q.page.max(1).saturating_sub(1) * q.page_size.clamp(1, 50)).to_string();
    let url = qs(
        &base,
        &[("q", q.text.trim()), ("rows", &rows), ("start", &start)],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    if v.get("success").and_then(Value::as_bool) == Some(false) {
        let msg = s(&v, "error").unwrap_or_else(|| "CKAN menolak permintaan".into());
        return Err(Error::Network(format!("ckan: {msg}")));
    }
    let portal = ctx.endpoints.ckan.clone();
    Ok(parse_search(&v, cendekia_net::now_unix(), Some(&portal)))
}

/// Detail satu paket CKAN (`package_show?id=`).
pub async fn package_show(ctx: &Ctx, id: &str) -> Result<Option<Record>> {
    let url = qs(
        &format!("{}/api/3/action/package_show", ctx.endpoints.ckan),
        &[("id", id.trim())],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    let mut result = v.get("result").cloned().unwrap_or(Value::Null);
    if let Some(obj) = result.as_object_mut() {
        obj.insert(
            "portal_url".to_string(),
            Value::String(ctx.endpoints.ckan.clone()),
        );
    }
    Ok(parse_package(&result, cendekia_net::now_unix()))
}

/// Mencari kandidat indikator dari dataset CKAN (F21): dataset bertipe data statistik.
pub async fn find_indicators(ctx: &Ctx, terms: &[String]) -> Result<Vec<IndicatorCandidate>> {
    let base = format!("{}/api/3/action/package_search", ctx.endpoints.ckan);
    let mut params: Vec<(String, String)> = vec![("rows".into(), "10".into())];
    for t in terms.iter().take(3) {
        params.push(("q".into(), t.clone()));
    }
    let mapped: Vec<(&str, &str)> = params
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let url = qs(&base, &mapped);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let result = v.get("result").cloned().unwrap_or(Value::Null);
    let total = i64_of(&result, "count").unwrap_or(0);
    let mut out = Vec::new();
    if let Some(arr) = result.get("results").and_then(Value::as_array) {
        for p in arr {
            let Some(id) = s(p, "id").or_else(|| s(p, "name")) else {
                continue;
            };
            let title = s(p, "title").unwrap_or_else(|| id.clone());
            out.push(IndicatorCandidate {
                id: format!("ckan:{id}"),
                title,
                source: "Portal Data (CKAN)".into(),
            });
        }
    }
    let _ = total;
    Ok(out)
}

/// Info jumlah hasil pencarian `package_search`.
pub fn search_count(v: &Value) -> u64 {
    i64_of(v.get("result").unwrap_or(&Value::Null), "count")
        .unwrap_or(0)
        .max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_ckan_package_search() {
        let v = json!({"success": true, "result": {"count": 1, "results": [{
            "id": "pkg-1",
            "name": "kemiskinan-aceh",
            "title": "Data Kemiskinan Aceh",
            "notes": "<p>Data kemiskinan kabupaten/kota.</p>",
            "license_id": "cc-by-4.0",
            "organization": {"title": "BPS Aceh"},
            "tags": [{"display_name": "kemiskinan"}],
            "metadata_created": "2024-01-10T00:00:00",
            "resources": [{"url": "https://data.go.id/dataset/x/resource/1.csv"}]
        }]}});
        let recs = parse_search(&v, 9, Some("https://data.go.id"));
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.kind, Kind::Dataset);
        assert_eq!(r.id_internal, "ckan:pkg-1");
        assert_eq!(r.license.as_deref(), Some("CC BY 4.0"));
        assert_eq!(r.venue.as_deref(), Some("BPS Aceh"));
        assert_eq!(r.urls[0], "https://data.go.id/dataset/kemiskinan-aceh");
        assert!(r.urls.iter().any(|u| u.ends_with("1.csv")));
        assert_eq!(r.year, Some(2024));
        assert_eq!(r.subjects, vec!["kemiskinan".to_string()]);
        assert_eq!(search_count(&v), 1);
    }

    #[test]
    fn license_mapping_covers_common_ids() {
        assert_eq!(
            license_label("cc-by-sa-4.0", None).as_deref(),
            Some("CC BY-SA 4.0")
        );
        assert_eq!(license_label("cc-zero", None).as_deref(), Some("CC0 1.0"));
        assert_eq!(
            license_label("other-open", Some("Lisensi Khusus")).as_deref(),
            Some("Lisensi Khusus")
        );
        assert!(license_label("", None).is_none());
    }
}
