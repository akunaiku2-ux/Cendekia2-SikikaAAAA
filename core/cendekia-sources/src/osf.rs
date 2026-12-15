//! OSF API v2 (`api.osf.io/v2/search/?q=` dan `/v2/nodes/?filter[q]=`): JSON:API, tanpa kunci
//! (~100 permintaan/menit). Metadata: `attributes.title`, `attributes.description`,
//! `attributes.date_created`, `relationships` (kontributor tidak disertakan di pencarian).

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::Ctx;
use cendekia_types::{AuthorMeta, IndicatorCandidate, Kind, Provenance, Query, Record, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// Mengubah satu resource JSON:API OSF menjadi `Record` (Kind::Dataset).
pub fn parse_resource(res: &Value, fetched_at: i64) -> Option<Record> {
    let attrs = res.get("attributes")?;
    let title = s(attrs, "title")?;
    let id = s(res, "id").unwrap_or_default();
    let kind_name = s(res, "type").unwrap_or_else(|| "nodes".into());
    let html = s(attrs, "description")
        .map(|d| strip_tags(&d))
        .filter(|d| !d.is_empty());
    let year = s(attrs, "date_created")
        .or_else(|| s(attrs, "date_published"))
        .and_then(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
    let url = s(attrs, "html")
        .or_else(|| res.get("links").and_then(|l| s(l, "html")))
        .unwrap_or_else(|| {
            let seg = if kind_name == "preprints" {
                "preprints"
            } else {
                "nodes"
            };
            format!("https://osf.io/{id}/")
        });
    let mut urls = vec![url.clone()];
    if let Some(doi) = s(attrs, "doi").or_else(|| res.get("links").and_then(|l| s(l, "doi"))) {
        let d = crate::util::norm_doi(&doi);
        if d.starts_with("10.") {
            let u = format!("https://doi.org/{d}");
            if !urls.contains(&u) {
                urls.insert(0, u);
            }
        }
    }
    let subjects: Vec<String> = attrs
        .get("subjects")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .take(6)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let tags: Vec<String> = attrs
        .get("tags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|t| t.as_str().map(str::to_string).or_else(|| s(t, "name")))
                .collect()
        })
        .unwrap_or_default();
    let license = res
        .get("embeds")
        .and_then(|e| e.get("license"))
        .and_then(|l| l.get("data"))
        .and_then(|d| s(d, "attributes"))
        .or_else(|| s(attrs, "license"));
    let mut source_ids = BTreeMap::new();
    if !id.is_empty() {
        source_ids.insert("osf".to_string(), format!("{kind_name}/{id}"));
    }
    Some(Record {
        id_internal: format!("osf:{id}"),
        kind: Kind::Dataset,
        title,
        authors: Vec::<AuthorMeta>::new(),
        year,
        venue: Some("OSF".into()),
        urls,
        r#abstract: html,
        subjects: subjects.into_iter().chain(tags).take(8).collect(),
        license,
        oa_status: Some("open".into()),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "osf".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

pub fn parse_search(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|r| parse_resource(r, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian OSF (`/v2/search/?q=`).
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/v2/search/", ctx.endpoints.osf);
    let size = q.page_size.clamp(1, 50).to_string();
    let page = q.page.max(1).to_string();
    let url = qs(
        &base,
        &[("q", q.text.trim()), ("page[size]", &size), ("page", &page)],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_search(&v, cendekia_net::now_unix()))
}

/// Pencarian node OSF (`/v2/nodes/?filter[q]=`).
pub async fn search_nodes(ctx: &Ctx, text: &str, limit: u32) -> Result<Vec<Record>> {
    let base = format!("{}/v2/nodes/", ctx.endpoints.osf);
    let size = limit.clamp(1, 50).to_string();
    let url = qs(&base, &[("filter[q]", text.trim()), ("page[size]", &size)]);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_search(&v, cendekia_net::now_unix()))
}

/// Detail node/registrasi/preprint OSF.
pub async fn get_resource(ctx: &Ctx, kind: &str, id: &str) -> Result<Option<Record>> {
    let seg = match kind {
        "preprints" => "preprints",
        "registrations" => "registrations",
        _ => "nodes",
    };
    let url = format!(
        "{}/v2/{}/{}",
        ctx.endpoints.osf,
        seg,
        crate::util::enc(id.trim())
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    let data = v.get("data").cloned().unwrap_or(v);
    let mut rec = parse_resource(&data, cendekia_net::now_unix())?;
    if seg == "preprints" {
        rec.kind = Kind::Preprint;
    }
    Ok(Some(rec))
}

/// Kandidat indikator OSF (F21).
pub async fn find_indicators(ctx: &Ctx, terms: &[String]) -> Result<Vec<IndicatorCandidate>> {
    let base = format!("{}/v2/search/", ctx.endpoints.osf);
    let url = qs(&base, &[("q", &terms.join(" ")), ("page[size]", "10")]);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_search(&v, 0)
        .into_iter()
        .map(|r| IndicatorCandidate {
            id: format!(
                "osf:{}",
                r.source_ids.get("osf").cloned().unwrap_or_default()
            ),
            title: r.title,
            source: "OSF".into(),
        })
        .collect())
}

/// Total hasil OSF.
pub fn total(v: &Value) -> u64 {
    i64_of(v.get("links").unwrap_or(&Value::Null), "meta")
        .unwrap_or(0)
        .max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_osf_search_resources() {
        let v = json!({"data": [{
            "id": "abc12",
            "type": "nodes",
            "attributes": {
                "title": "Data Kredit Mikro",
                "description": "<p>Berkas terbuka.</p>",
                "date_created": "2023-02-01T10:00:00Z",
                "tags": ["economics"]
            },
            "links": {"html": "https://osf.io/abc12/"}
        }]});
        let recs = parse_search(&v, 1);
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.kind, Kind::Dataset);
        assert_eq!(r.title, "Data Kredit Mikro");
        assert_eq!(r.year, Some(2023));
        assert_eq!(r.urls[0], "https://osf.io/abc12/");
        assert_eq!(r.r#abstract.as_deref(), Some("Berkas terbuka."));
        assert_eq!(
            r.source_ids.get("osf").map(String::as_str),
            Some("nodes/abc12")
        );
    }
}
