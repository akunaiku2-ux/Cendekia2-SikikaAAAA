//! Semantic Scholar Graph API (`api.semanticscholar.org/graph/v1`): pencarian, `openAccessPdf`,
//! sitasi dengan `contexts` dan `intents` (F23). Kunci opsional milik pengguna (header `x-api-key`)
//! menaikkan batas; tanpa kunci batas bersama ~1 permintaan/detik.

use crate::util::key_for;
use crate::util::{i64_of, norm_doi, qs, s, TTL_CITATIONS, TTL_METADATA, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Error, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result,
    Service,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub const FIELDS_SEARCH: &str =
    "paperId,title,year,venue,abstract,externalIds,authors,openAccessPdf,citationCount,publicationTypes,fieldsOfStudy";

/// Kunci API pengguna bila ada (header `x-api-key`).
pub fn headers(ctx: &Ctx) -> Vec<(String, String)> {
    key_for(ctx, Service::SemanticScholar)
        .map(|k| vec![("x-api-key".into(), k)])
        .unwrap_or_default()
}

/// Memilih TTL: dengan header kunci jangan pakai cache (aturan `GetOptions`).
pub fn ttl_for(
    h: &[(String, String)],
    ttl: Option<std::time::Duration>,
) -> Option<std::time::Duration> {
    if h.is_empty() {
        ttl
    } else {
        None
    }
}

/// Mengubah satu paper Semantic Scholar menjadi `Record`.
pub fn parse_paper(p: &Value, fetched_at: i64) -> Option<Record> {
    let title = s(p, "title")?;
    let paper_id = s(p, "paperId").unwrap_or_default();
    let ext = p.get("externalIds").cloned().unwrap_or(Value::Null);
    let doi = s(&ext, "DOI").map(|d| norm_doi(&d));
    let arxiv = s(&ext, "ArXiv");
    let pmid = s(&ext, "PubMed");
    let authors = p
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
    let pdf = p
        .get("openAccessPdf")
        .filter(|x| !x.is_null())
        .and_then(|x| s(x, "url"));
    let oa_locations: Vec<OaLocation> = pdf
        .into_iter()
        .map(|url| OaLocation {
            url,
            version: Some("published".into()),
            license: None,
            host: Some("semanticscholar".into()),
        })
        .collect();
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if let Some(a) = &arxiv {
        urls.push(format!("https://arxiv.org/abs/{a}"));
    }
    if !paper_id.is_empty() {
        urls.push(format!("https://www.semanticscholar.org/paper/{paper_id}"));
    }
    let mut source_ids = BTreeMap::new();
    if !paper_id.is_empty() {
        source_ids.insert("semantic_scholar".to_string(), paper_id);
    }
    if let Some(a) = &arxiv {
        source_ids.insert("arxiv".to_string(), a.clone());
    }
    if let Some(p) = &pmid {
        source_ids.insert("pmid".to_string(), p.clone());
    }
    let id_internal = match (&doi, &arxiv) {
        (Some(d), _) => format!("doi:{d}"),
        (None, Some(a)) => format!("arxiv:{a}"),
        _ => format!(
            "s2:{}",
            source_ids
                .get("semantic_scholar")
                .cloned()
                .unwrap_or_default()
        ),
    };
    let kind = match p
        .get("publicationTypes")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .unwrap_or("JournalArticle")
    {
        "Book" | "BookSection" => Kind::Book,
        "Conference" | "JournalArticle" => Kind::Article,
        _ => Kind::Article,
    };
    Some(Record {
        id_internal,
        kind,
        title,
        authors,
        year: i64_of(p, "year").map(|y| y as i32),
        venue: s(p, "venue").filter(|v| !v.is_empty()),
        doi,
        urls,
        r#abstract: s(p, "abstract"),
        subjects: p
            .get("fieldsOfStudy")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        citation_count: i64_of(p, "citationCount").map(|c| c.max(0) as u64),
        oa_status: if oa_locations.is_empty() {
            None
        } else {
            Some("green".into())
        },
        oa_locations,
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "semantic_scholar".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// Pencarian paper.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/graph/v1/paper/search", ctx.endpoints.semantic_scholar);
    let limit = q.page_size.clamp(1, 50).to_string();
    let offset = (q.page.max(1).saturating_sub(1) * q.page_size.clamp(1, 50)).to_string();
    let mut params: Vec<(&str, &str)> = vec![
        ("query", q.text.trim()),
        ("limit", &limit),
        ("offset", &offset),
        ("fields", FIELDS_SEARCH),
    ];
    let mut year = String::new();
    match (q.year_from, q.year_to) {
        (Some(a), Some(b)) => year = format!("{a}-{b}"),
        (Some(a), None) => year = format!("{a}-"),
        (None, Some(b)) => year = format!("-{b}"),
        (None, None) => {}
    }
    if !year.is_empty() {
        params.push(("year", &year));
    }
    if q.oa_only {
        params.push(("openAccessPdf", ""));
    }
    let url = qs(&base, &params);
    let h = headers(ctx);
    let ttl = ttl_for(&h, TTL_SEARCH);
    let Some(v) = crate::util::get_json(ctx, &url, ttl, &h).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_search(&v, cendekia_net::now_unix()))
}

pub fn parse_search(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|p| parse_paper(p, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Ambil satu paper berdasarkan DOI/arXiv/paperId.
pub async fn get_paper(ctx: &Ctx, id: &str, fields: &str) -> Result<Option<Value>> {
    let url = qs(
        &format!(
            "{}/graph/v1/paper/{}",
            ctx.endpoints.semantic_scholar,
            crate::util::enc(id)
        ),
        &[("fields", fields)],
    );
    let h = headers(ctx);
    let ttl = ttl_for(&h, TTL_METADATA);
    crate::util::get_json(ctx, &url, ttl, &h).await
}

/// Satu kutipan beserta konteks dan intent (F23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationContext {
    pub citing_title: String,
    pub citing_id: Option<String>,
    pub citing_doi: Option<String>,
    pub citing_year: Option<i32>,
    pub contexts: Vec<String>,
    pub intents: Vec<String>,
    pub is_influential: bool,
}

/// Memetakan `intents` Semantic Scholar ke label bahasa Indonesia yang dipakai UI.
pub fn intent_label(intent: &str) -> &'static str {
    match intent.to_ascii_lowercase().as_str() {
        "background" => "latar",
        "methodology" | "method" => "metode",
        "result" => "menyebut",
        "supporting" | "support" => "mendukung",
        "contrasting" | "contrast" => "membantah",
        _ => "menyebut",
    }
}

/// Mengurai hasil `/paper/{id}/citations?fields=contexts,intents,isInfluential`.
pub fn parse_citations(v: &Value) -> Vec<CitationContext> {
    let mut out = Vec::new();
    let Some(arr) = v.get("data").and_then(Value::as_array) else {
        return out;
    };
    for item in arr {
        let paper = item.get("citingPaper").unwrap_or(&Value::Null);
        let Some(title) = s(paper, "title") else {
            continue;
        };
        let contexts = item
            .get("contexts")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let intents = item
            .get("intents")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        out.push(CitationContext {
            citing_title: title,
            citing_id: s(paper, "paperId"),
            citing_doi: paper
                .get("externalIds")
                .and_then(|e| s(e, "DOI"))
                .map(|d| norm_doi(&d)),
            citing_year: i64_of(paper, "year").map(|y| y as i32),
            contexts,
            intents,
            is_influential: item
                .get("isInfluential")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    out
}

/// Konteks sitasi untuk sebuah paper (F23).
pub async fn citation_contexts(
    ctx: &Ctx,
    paper_id: &str,
    limit: u32,
) -> Result<Vec<CitationContext>> {
    let url = qs(
        &format!(
            "{}/graph/v1/paper/{}/citations",
            ctx.endpoints.semantic_scholar,
            crate::util::enc(paper_id)
        ),
        &[
            (
                "fields",
                "title,year,externalIds,contexts,intents,isInfluential",
            ),
            ("limit", &limit.clamp(1, 100).to_string()),
        ],
    );
    let h = headers(ctx);
    let ttl = ttl_for(&h, TTL_CITATIONS);
    let Some(v) = crate::util::get_json(ctx, &url, ttl, &h).await? else {
        return Ok(Vec::new());
    };
    Ok(parse_citations(&v))
}

/// Penyedia Semantic Scholar.
pub struct SemanticScholarProvider;

#[async_trait]
impl Provider for SemanticScholarProvider {
    fn id(&self) -> &'static str {
        "semantic_scholar"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Article, Kind::Book, Kind::Preprint]
    }
    fn capabilities(&self) -> Caps {
        Caps {
            search: true,
            lookup_by_id: true,
            citations: true,
            oa_locations: true,
            requires_key: false,
        }
    }
    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>> {
        search(ctx, q).await
    }
    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        let key = match id.kind {
            IdentKind::Doi => format!("DOI:{}", norm_doi(&id.value)),
            IdentKind::Arxiv => format!("ARXIV:{}", id.value.trim()),
            IdentKind::Pmid => format!("PMID:{}", id.value.trim()),
            IdentKind::Internal => {
                let v = id.value.trim();
                if let Some(d) = v.strip_prefix("doi:") {
                    format!("DOI:{}", norm_doi(d))
                } else if let Some(a) = v.strip_prefix("arxiv:") {
                    format!("ARXIV:{a}")
                } else {
                    v.to_string()
                }
            }
            _ => {
                return Err(Error::Invalid(
                    "identitas tidak dikenali Semantic Scholar".into(),
                ))
            }
        };
        let Some(v) = get_paper(ctx, &key, FIELDS_SEARCH).await? else {
            return Ok(None);
        };
        Ok(parse_paper(&v, cendekia_net::now_unix()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_search_results_with_open_access_pdf() {
        let v = json!({"data": [{
            "paperId": "abc123",
            "title": "Kredit Mikro",
            "year": 2020,
            "venue": "Jurnal Ekonomi",
            "abstract": "Abstrak.",
            "externalIds": {"DOI": "10.1000/XYZ", "ArXiv": "2001.00001"},
            "authors": [{"name": "Siti Aminah"}],
            "openAccessPdf": {"url": "https://pdf.test/1.pdf"},
            "citationCount": 9,
            "publicationTypes": ["JournalArticle"],
            "fieldsOfStudy": ["Economics"]
        }]});
        let recs = parse_search(&v, 3);
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.id_internal, "doi:10.1000/xyz");
        assert_eq!(r.doi.as_deref(), Some("10.1000/xyz"));
        assert_eq!(r.oa_locations[0].url, "https://pdf.test/1.pdf");
        assert_eq!(r.citation_count, Some(9));
        assert_eq!(r.authors[0].name, "Siti Aminah");
        assert_eq!(
            r.source_ids.get("arxiv").map(String::as_str),
            Some("2001.00001")
        );
    }

    #[test]
    fn parses_citation_contexts_and_intents() {
        let v = json!({"data": [{
            "citingPaper": {"paperId": "p1", "title": "Paper Pengutip", "year": 2022, "externalIds": {"DOI": "10.1/A"}},
            "contexts": ["Kami mengikuti metode [12]."],
            "intents": ["methodology", "background"],
            "isInfluential": true
        }, {"contexts": []}]});
        let c = parse_citations(&v);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].citing_title, "Paper Pengutip");
        assert_eq!(c[0].citing_doi.as_deref(), Some("10.1/a"));
        assert_eq!(
            c[0].contexts,
            vec!["Kami mengikuti metode [12].".to_string()]
        );
        assert!(c[0].is_influential);
        assert_eq!(intent_label("methodology"), "metode");
        assert_eq!(intent_label("contrasting"), "membantah");
        assert_eq!(intent_label("supporting"), "mendukung");
        assert_eq!(intent_label("result"), "menyebut");
        assert_eq!(intent_label("background"), "latar");
    }
}
