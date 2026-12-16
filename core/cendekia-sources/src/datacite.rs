//! DataCite REST (`api.datacite.org/dois`): dataset, perangkat lunak, `relatedIdentifiers`.
//! Lisensi DataCite: `rightsList[].rightsIdentifier` / `rightsUri`.

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::Ctx;
use cendekia_types::{AuthorMeta, IndicatorCandidate, Kind, Provenance, Query, Record, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// Peta `resourceTypeGeneral` DataCite ke `Kind`.
pub fn kind_from_resource_type(t: &str) -> Kind {
    match t.to_ascii_lowercase().as_str() {
        "dataset" | "software" | "computationalnotebook" => Kind::Dataset,
        "text" | "journalarticle" | "conferencepaper" | "preprint" | "report" | "dissertation" => {
            Kind::Article
        }
        "book" | "bookchapter" => Kind::Book,
        "collection" | "event" | "image" | "audiovisual" | "workflow" | "model" => Kind::Dataset,
        _ => Kind::Dataset,
    }
}

/// `rightsIdentifier` DataCite (`CC-BY-4.0`, `CC0-1.0`, …) → label ringkas.
pub fn license_label(rights_list: &Value) -> Option<String> {
    let arr = rights_list.as_array()?;
    for r in arr {
        let id = s(r, "rightsIdentifier")
            .or_else(|| s(r, "rights"))
            .or_else(|| s(r, "rightsUri"));
        if let Some(id) = id {
            return Some(crate::license::label_from_raw(&id));
        }
    }
    None
}

/// Mengubah satu resource DataCite (`attributes`) menjadi `Record`.
pub fn parse_doi(v: &Value, fetched_at: i64) -> Option<Record> {
    let attrs = v.get("attributes").unwrap_or(v);
    let titles = attrs.get("titles").and_then(Value::as_array)?;
    let title = titles
        .iter()
        .find_map(|t| s(t, "title"))
        .map(|t| strip_tags(&t))
        .filter(|t| !t.is_empty())?;
    let doi = s(attrs, "doi").map(|d| crate::util::norm_doi(&d));
    let mut authors = Vec::new();
    if let Some(creators) = attrs.get("creators").and_then(Value::as_array) {
        for c in creators {
            let name = s(c, "name")
                .or_else(|| {
                    s(c, "givenName")
                        .zip(s(c, "familyName"))
                        .map(|(g, f)| format!("{g} {f}"))
                })
                .or_else(|| s(c, "familyName"));
            let Some(name) = name else { continue };
            let orcid = c
                .get("nameIdentifiers")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|x| s(x, "nameIdentifier"))
                .and_then(|n| {
                    n.strip_prefix("https://orcid.org/")
                        .or_else(|| n.strip_prefix("http://orcid.org/"))
                        .map(str::to_string)
                });
            let affiliation = c
                .get("affiliation")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|x| s(x, "name").or_else(|| x.as_str().map(str::to_string)));
            authors.push(AuthorMeta {
                name,
                orcid,
                affiliation,
                country: None,
            });
        }
    }
    let year = i64_of(attrs, "publicationYear").map(|y| y as i32);
    let rt = attrs
        .get("types")
        .and_then(|t| s(t, "resourceTypeGeneral"))
        .unwrap_or_else(|| "Dataset".into());
    let kind = kind_from_resource_type(&rt);
    let license = attrs.get("rightsList").and_then(license_label).or_else(|| {
        attrs
            .get("rightsList")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|r| s(r, "rights"))
    });
    let subjects: Vec<String> = attrs
        .get("subjects")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| s(x, "subject")).take(8).collect())
        .unwrap_or_default();
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if let Some(u) = s(attrs, "url") {
        if u.starts_with("http") && !urls.contains(&u) {
            urls.push(u);
        }
    }
    if urls.is_empty() {
        return None;
    }
    let related = related_dois(attrs);
    let mut source_ids = BTreeMap::new();
    if let Some(id) = s(v, "id") {
        source_ids.insert("datacite".to_string(), id);
    }
    if !related.is_empty() {
        source_ids.insert("datacite_related".to_string(), related.join(","));
    }
    let id_internal = match &doi {
        Some(d) => format!("doi:{d}"),
        None => format!(
            "datacite:{}",
            source_ids.get("datacite").cloned().unwrap_or_default()
        ),
    };
    Some(Record {
        id_internal,
        kind,
        title,
        authors,
        year,
        venue: s(attrs, "publisher"),
        doi,
        urls,
        r#abstract: attrs
            .get("descriptions")
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .find(|d| {
                        s(d, "descriptionType")
                            .map(|t| t.eq_ignore_ascii_case("abstract"))
                            .unwrap_or(true)
                    })
                    .and_then(|d| s(d, "description"))
            })
            .map(|d| strip_tags(&d)),
        subjects,
        license,
        oa_status: Some("open".into()),
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "datacite".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// DOI terkait dari `relatedIdentifiers`.
pub fn related_dois(attrs: &Value) -> Vec<String> {
    attrs
        .get("relatedIdentifiers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|r| {
                    let t = s(r, "relatedIdentifierType")
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let id = s(r, "relatedIdentifier")?;
                    if t == "doi" || id.starts_with("10.") {
                        Some(crate::util::norm_doi(&id))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_list(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|d| parse_doi(d, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian DOI DataCite (default: dataset).
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/dois", ctx.endpoints.datacite);
    let size = q.page_size.clamp(1, 50).to_string();
    let page = q.page.max(1).to_string();
    let type_filter = q
        .kinds
        .iter()
        .find_map(|k| match k {
            Kind::Dataset => Some("dataset"),
            Kind::Book => Some("book"),
            Kind::Article => Some("text"),
            _ => None,
        })
        .unwrap_or("dataset");
    let url = qs(
        &base,
        &[
            ("query", q.text.trim()),
            ("resource-type-id", type_filter),
            ("page[size]", &size),
            ("page[number]", &page),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let fetched_at = cendekia_net::now_unix();
    let mut out = parse_list(&v, fetched_at);
    if let (Some(yf), Some(yt)) = (q.year_from, q.year_to) {
        out.retain(|r| r.year.map(|y| y >= yf && y <= yt).unwrap_or(true));
    }
    Ok(out)
}

/// Ambil satu DOI DataCite.
pub async fn get_doi(ctx: &Ctx, doi: &str) -> Result<Option<Record>> {
    let d = crate::util::norm_doi(doi);
    let url = format!("{}/dois/{}", ctx.endpoints.datacite, crate::util::enc(&d));
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    Ok(parse_doi(&v, cendekia_net::now_unix()))
}

/// Kandidat indikator dataset DataCite (F21).
pub async fn find_indicators(ctx: &Ctx, terms: &[String]) -> Result<Vec<IndicatorCandidate>> {
    let base = format!("{}/dois", ctx.endpoints.datacite);
    let url = qs(
        &base,
        &[
            ("query", &terms.join(" ")),
            ("resource-type-id", "dataset"),
            ("page[size]", "10"),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_list(&v, 0)
        .into_iter()
        .map(|r| IndicatorCandidate {
            id: format!("datacite:{}", r.doi.clone().unwrap_or_default()),
            title: r.title,
            source: "DataCite".into(),
        })
        .collect())
}

/// Total hasil DataCite.
pub fn total(v: &Value) -> u64 {
    i64_of(v.get("meta").unwrap_or(&Value::Null), "total")
        .unwrap_or(0)
        .max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_datacite_dataset() {
        let v = json!({"data": [{"id": "10.1234/ds.1", "attributes": {
            "doi": "10.1234/DS.1",
            "titles": [{"title": "Dataset Kemiskinan"}],
            "creators": [{"name": "Aminah, Siti", "nameIdentifiers": [{"nameIdentifier": "https://orcid.org/0000-0002-1825-0097"}], "affiliation": [{"name": "Unsyiah"}]}],
            "publicationYear": 2023,
            "types": {"resourceTypeGeneral": "Dataset"},
            "rightsList": [{"rightsIdentifier": "CC-BY-4.0"}],
            "subjects": [{"subject": "poverty"}],
            "url": "https://data.test/ds/1",
            "relatedIdentifiers": [{"relatedIdentifier": "10.1000/paper", "relatedIdentifierType": "DOI"}],
            "descriptions": [{"descriptionType": "Abstract", "description": "<p>Ringkasan.</p>"}]
        }}]});
        let recs = parse_list(&v, 4);
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.doi.as_deref(), Some("10.1234/ds.1"));
        assert_eq!(r.kind, Kind::Dataset);
        assert_eq!(r.license.as_deref(), Some("CC BY 4.0"));
        assert_eq!(r.authors[0].orcid.as_deref(), Some("0000-0002-1825-0097"));
        assert!(r
            .source_ids
            .get("datacite_related")
            .unwrap()
            .contains("10.1000/paper"));
        assert_eq!(r.r#abstract.as_deref(), Some("Ringkasan."));
    }
}
