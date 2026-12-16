//! Dataverse Search API (`/api/search?q=&type=dataset&per_page=`) dan metadata dataset
//! (`/api/datasets/:persistentId/?persistentId=doi:...`). Lisensi dari field `license` bila ada.

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::Ctx;
use cendekia_types::{AuthorMeta, IndicatorCandidate, Kind, Provenance, Query, Record, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// Mengubah satu item hasil `/api/search` menjadi `Record` (Kind::Dataset).
pub fn parse_item(item: &Value, fetched_at: i64) -> Option<Record> {
    let title = s(item, "name")
        .or_else(|| s(item, "title"))
        .map(|t| strip_tags(&t))
        .filter(|t| !t.is_empty())?;
    let url = s(item, "url")
        .or_else(|| s(item, "persistentUrl"))
        .or_else(|| {
            s(item, "global_id").map(|g| {
                let g = g.trim_start_matches("doi:");
                format!("https://doi.org/{g}")
            })
        })?;
    let global_id = s(item, "global_id").or_else(|| s(item, "globalId"));
    let doi = global_id
        .as_deref()
        .map(|g| g.trim_start_matches("doi:").trim())
        .filter(|d| d.starts_with("10."))
        .map(crate::util::norm_doi)
        .or_else(|| crate::util::doi_from_url(&url));
    let authors: Vec<AuthorMeta> = item
        .get("authors")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|n| AuthorMeta {
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect()
        })
        .unwrap_or_default();
    let year = s(item, "published_at")
        .or_else(|| s(item, "createdAt"))
        .and_then(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
    let subjects: Vec<String> = item
        .get("subjects")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string).or_else(|| s(x, "subject")))
                .take(8)
                .collect()
        })
        .unwrap_or_default();
    let license = s(item, "license")
        .or_else(|| item.get("license").and_then(|l| s(l, "name")))
        .map(|l| crate::license::label_from_raw(&l));
    let mut urls = vec![url.clone()];
    if let Some(d) = &doi {
        let two = format!("https://doi.org/{d}");
        if !urls.contains(&two) {
            urls.insert(0, two);
        }
    }
    let mut source_ids = BTreeMap::new();
    if let Some(dataverse) = s(item, "identifier") {
        source_ids.insert("dataverse".to_string(), dataverse);
    } else if let Some(g) = &global_id {
        source_ids.insert("dataverse".to_string(), g.clone());
    }
    Some(Record {
        id_internal: match &doi {
            Some(d) => format!("doi:{d}"),
            None => format!("dataverse:{}", url),
        },
        kind: Kind::Dataset,
        title,
        authors,
        year,
        venue: s(item, "publisher"),
        doi,
        urls,
        r#abstract: s(item, "description").map(|d| strip_tags(&d)),
        subjects,
        license,
        oa_status: Some("open".into()),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "dataverse".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

pub fn parse_search(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("data")
        .and_then(|d| d.get("items"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|i| parse_item(i, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian dataset Dataverse.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/api/search", ctx.endpoints.dataverse);
    let per_page = q.page_size.clamp(1, 50).to_string();
    let start = (q.page.max(1).saturating_sub(1) * q.page_size.clamp(1, 50)).to_string();
    let mut params: Vec<(&str, String)> = vec![
        ("q", q.text.trim().to_string()),
        ("type", "dataset".into()),
        ("per_page", per_page),
        ("start", start),
        ("show_entity_ids", "true".into()),
    ];
    let mut subtitle: Vec<String> = Vec::new();
    if let Some(yf) = q.year_from {
        subtitle.push(format!("publicationDate:[{yf} TO *]"));
    }
    if let Some(yt) = q.year_to {
        subtitle.push(format!("publicationDate:[* TO {yt}]"));
    }
    let sub = subtitle.join(" AND ");
    if !sub.is_empty() {
        params.push(("subtree", "dataverse".into()));
        params.push(("fq", sub));
    }
    let mapped = params
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect::<Vec<_>>();
    let url = qs(&base, &mapped);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_search(&v, cendekia_net::now_unix()))
}

/// Detail dataset lewat `persistentId` (`doi:10.x/y`), termasuk lisensi dari blok `license`.
pub async fn get_dataset(ctx: &Ctx, persistent_id: &str) -> Result<Option<Record>> {
    let pid = if persistent_id.starts_with("doi:") {
        persistent_id.to_string()
    } else {
        format!("doi:{}", persistent_id.trim())
    };
    let url = qs(
        &format!("{}/api/datasets/:persistentId/", ctx.endpoints.dataverse),
        &[("persistentId", &pid)],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    let data = v.get("data").unwrap_or(&Value::Null);
    let latest = data.get("latestVersion").cloned().unwrap_or(Value::Null);
    let fields = latest
        .get("metadataBlocks")
        .and_then(|m| m.get("citation"))
        .and_then(|c| c.get("fields"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let field_val = |name: &str| -> Option<String> {
        fields
            .iter()
            .find(|f| s(f, "typeName").as_deref() == Some(name))
            .and_then(|f| f.get("value"))
            .and_then(|v| {
                v.as_str().map(str::to_string).or_else(|| {
                    v.as_array()
                        .and_then(|a| a.iter().find_map(Value::as_str).map(str::to_string))
                })
            })
    };
    let Some(title) = field_val("title") else {
        return Ok(None);
    };
    let license = latest
        .get("license")
        .and_then(|l| s(l, "name").or_else(|| s(l, "uri")))
        .map(|l| crate::license::label_from_raw(&l));
    let author_names: Vec<String> = fields
        .iter()
        .find(|f| s(f, "typeName").as_deref() == Some("author"))
        .and_then(|f| f.get("value"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    a.get("authorName")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut src = serde_json::json!({
        "name": title,
        "url": s(data, "persistentUrl")
            .unwrap_or_else(|| format!("https://doi.org/{}", pid.trim_start_matches("doi:"))),
        "global_id": format!("doi:{}", pid.trim_start_matches("doi:")),
        "description": field_val("dsDescription"),
        "publisher": field_val("publisher"),
        "published_at": s(&latest, "releaseTime"),
        "authors": author_names,
    });
    if let Some(obj) = src.as_object_mut() {
        if let Some(name) = &license {
            obj.insert("license".to_string(), Value::String(name.clone()));
        }
    }
    Ok(parse_item(&src, cendekia_net::now_unix()))
}

/// Kandidat indikator dataset Dataverse (F21).
pub async fn find_indicators(ctx: &Ctx, terms: &[String]) -> Result<Vec<IndicatorCandidate>> {
    let base = format!("{}/api/search", ctx.endpoints.dataverse);
    let url = qs(
        &base,
        &[
            ("q", &terms.join(" ")),
            ("type", "dataset"),
            ("per_page", "10"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_search(&v, 0)
        .into_iter()
        .map(|r| IndicatorCandidate {
            id: format!(
                "dataverse:{}",
                r.doi.clone().unwrap_or_else(|| r.urls[0].clone())
            ),
            title: r.title,
            source: "Dataverse".into(),
        })
        .collect())
}

/// Total hasil Dataverse.
pub fn total(v: &Value) -> u64 {
    v.pointer("/data/total_count")
        .and_then(|x| i64_of(&serde_json::json!({"v": x}), "v"))
        .unwrap_or(0)
        .max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_dataverse_search_item() {
        let v = json!({"data": {"total_count": 1, "items": [{
            "name": "Survei Kemiskinan Aceh",
            "url": "https://dataverse.harvard.edu/dataset.xhtml?persistentId=doi:10.7910/DVN/ABC",
            "global_id": "doi:10.7910/DVN/ABC",
            "description": "<p>Data survei.</p>",
            "authors": ["Siti Aminah"],
            "published_at": "2022-03-01",
            "subjects": ["Social Sciences"],
            "license": "CC0 1.0"
        }]}});
        let recs = parse_search(&v, 5);
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.doi.as_deref(), Some("10.7910/dvn/abc"));
        assert_eq!(r.kind, Kind::Dataset);
        assert_eq!(r.license.as_deref(), Some("CC0"));
        assert_eq!(r.authors[0].name, "Siti Aminah");
        assert_eq!(r.year, Some(2022));
        assert_eq!(total(&v), 1);
    }
}
