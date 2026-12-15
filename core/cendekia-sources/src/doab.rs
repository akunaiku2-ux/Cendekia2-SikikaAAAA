//! DOAB (`directory.doabooks.org/rest/search?query=&expand=metadata`) dan OAPEN.
//! Respons DSpace 7 (`_embedded.searchResult._embedded.objects`); bentuk lama (array item dengan
//! `metadata`) juga ditangani.

use crate::util::{norm_doi, qs, s, strip_tags, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result,
};
use serde_json::Value;
use std::collections::BTreeMap;

/// Mengambil daftar item dari respons DOAB (DSpace 7 atau array langsung).
fn items(v: &Value) -> Vec<Value> {
    if let Some(arr) = v
        .pointer("/_embedded/searchResult/_embedded/objects")
        .and_then(Value::as_array)
    {
        return arr
            .iter()
            .filter_map(|o| {
                o.get("_embedded")
                    .and_then(|e| e.get("indexableObject"))
                    .cloned()
                    .or_else(|| Some(o.clone()))
            })
            .collect();
    }
    if let Some(arr) = v.as_array() {
        return arr.clone();
    }
    Vec::new()
}

fn metadata_values(item: &Value, key: &str) -> Vec<String> {
    let Some(md) = item.get("metadata") else {
        return Vec::new();
    };
    if let Some(arr) = md.get(key).and_then(|x| x.as_array()) {
        return arr.iter().filter_map(|x| s(x, "value")).collect();
    }
    Vec::new()
}

fn metadata_first(item: &Value, key: &str) -> Option<String> {
    metadata_values(item, key).into_iter().next()
}

/// Mengubah satu item DOAB menjadi `Record` (Kind::Book).
pub fn parse_item(item: &Value, fetched_at: i64) -> Option<Record> {
    let title = metadata_first(item, "dc.title")
        .or_else(|| metadata_first(item, "oapen.title"))
        .or_else(|| s(item, "name"))
        .map(|t| strip_tags(&t))?;
    let authors: Vec<AuthorMeta> = metadata_values(item, "dc.contributor.author")
        .into_iter()
        .chain(metadata_values(item, "dc.creator"))
        .map(|name| AuthorMeta {
            name,
            ..Default::default()
        })
        .collect();
    let publisher =
        metadata_first(item, "publisher").or_else(|| metadata_first(item, "dc.publisher"));
    let year = metadata_values(item, "dc.date.issued")
        .into_iter()
        .find_map(|d| d.chars().take(4).collect::<String>().parse::<i32>().ok());
    let abstract_text = metadata_first(item, "dc.description.abstract").map(|a| strip_tags(&a));
    let isbn: Vec<String> = metadata_values(item, "oapen.identifier.isbn")
        .into_iter()
        .chain(metadata_values(item, "dc.identifier.isbn"))
        .take(5)
        .collect();
    let subjects: Vec<String> = metadata_values(item, "dc.subject.classification")
        .into_iter()
        .chain(metadata_values(item, "dc.subject.other"))
        .take(8)
        .collect();
    let handle = metadata_first(item, "oapen.identifier.doi")
        .map(|d| norm_doi(&d))
        .filter(|d| d.starts_with("10."));
    let doi = handle.clone().or_else(|| {
        metadata_values(item, "dc.identifier.doi")
            .into_iter()
            .find_map(|d| Some(norm_doi(&d)))
    });
    let url_item = s(item, "handle").or_else(|| s(item, "id"));
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if let Some(h) = url_item {
        if h.starts_with("http") {
            urls.push(h.clone());
        } else if h.starts_with("20.500") || h.starts_with("1") {
            urls.push(format!("https://directory.doabooks.org/handle/{h}"));
        }
    }
    if urls.is_empty() {
        return None;
    }
    let license =
        metadata_first(item, "dc.rights").or_else(|| metadata_first(item, "oapen.imprint"));
    let main_url = urls[0].clone();
    let mut source_ids = BTreeMap::new();
    if let Some(h) = &url_item {
        source_ids.insert("doab".to_string(), h.clone());
    }
    Some(Record {
        id_internal: match &doi {
            Some(d) => format!("doi:{d}"),
            None => format!("doab:{}", url_item.unwrap_or_default()),
        },
        kind: Kind::Book,
        title,
        authors,
        year,
        venue: publisher,
        doi,
        isbn,
        urls,
        r#abstract: abstract_text,
        subjects,
        oa_status: Some("gold".into()),
        oa_locations: vec![OaLocation {
            url: main_url,
            version: Some("published".into()),
            license: license.clone(),
            host: Some("doab".into()),
        }],
        license,
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "doab".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// Pencarian buku OA DOAB.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/rest/search", ctx.endpoints.doab);
    let size = q.page_size.clamp(1, 50).to_string();
    let url = qs(
        &base,
        &[
            ("query", q.text.trim()),
            ("expand", "metadata"),
            ("size", &size),
        ],
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let fetched_at = cendekia_net::now_unix();
    let mut out: Vec<Record> = items(&v)
        .iter()
        .filter_map(|i| parse_item(i, fetched_at))
        .collect();
    if let (Some(yf), Some(yt)) = (q.year_from, q.year_to) {
        out.retain(|r| r.year.map(|y| y >= yf && y <= yt).unwrap_or(true));
    }
    Ok(out)
}

/// Penyedia DOAB.
pub struct DoabProvider;

#[async_trait]
impl Provider for DoabProvider {
    fn id(&self) -> &'static str {
        "doab"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Book]
    }
    fn capabilities(&self) -> Caps {
        Caps {
            search: true,
            lookup_by_id: false,
            citations: false,
            oa_locations: true,
            requires_key: false,
        }
    }
    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>> {
        search(ctx, q).await
    }
    async fn lookup(&self, _id: &Ident, _ctx: &Ctx) -> Result<Option<Record>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_dspace7_embedded_item() {
        let v = json!({"_embedded": {"searchResult": {"_embedded": {"objects": [{
            "_embedded": {"indexableObject": {
                "id": "uuid-1",
                "handle": "20.500.12854/12345",
                "name": "Buku OA Uji",
                "metadata": {
                    "dc.title": [{"value": "Buku OA Uji"}],
                    "dc.contributor.author": [{"value": "Siti Aminah"}],
                    "dc.date.issued": [{"value": "2022-04-01"}],
                    "dc.description.abstract": [{"value": "<p>Ringkasan buku.</p>"}],
                    "oapen.identifier.doi": [{"value": "10.1000/BOOK"}],
                    "oapen.identifier.isbn": [{"value": "978-3-16-148410-0"}],
                    "dc.publisher": [{"value": "Penerbit Uji"}],
                    "dc.rights": [{"value": "CC BY-NC"}]
                }
            }}
        }]}}}});
        let recs: Vec<Record> = items(&v).iter().filter_map(|i| parse_item(i, 5)).collect();
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.kind, Kind::Book);
        assert_eq!(r.doi.as_deref(), Some("10.1000/book"));
        assert_eq!(r.year, Some(2022));
        assert_eq!(r.authors[0].name, "Siti Aminah");
        assert_eq!(r.isbn, vec!["978-3-16-148410-0".to_string()]);
        assert_eq!(r.venue.as_deref(), Some("Penerbit Uji"));
        assert!(r.urls.iter().any(|u| u.contains("doi.org/10.1000/book")));
        assert_eq!(r.url_handle_tail(), "handle/20.500.12854/12345");
    }

    impl Record {
        fn url_handle_tail(&self) -> String {
            self.urls
                .iter()
                .find_map(|u| {
                    u.split("directory.doabooks.org/")
                        .nth(1)
                        .map(str::to_string)
                })
                .unwrap_or_default()
        }
    }
}
