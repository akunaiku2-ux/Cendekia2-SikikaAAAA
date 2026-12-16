//! Crossref REST (`api.crossref.org`): works, `query.bibliographic`, `update-to`/`updated-by`
//! (retraksi/koreksi), `license`, `funder`, `link`, tipe `peer-review`.

use crate::util::{
    i64_of, norm_doi, qs, s, strip_tags, with_mailto, TTL_METADATA, TTL_RETRACTION, TTL_SEARCH,
};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result, Sort,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub const BASE: &str = "https://api.crossref.org";

/// Jenis pembaruan Crossref yang relevan bagi integritas (F13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateKind {
    Retraction,
    Correction,
    ExpressionOfConcern,
    Other(String),
}

impl UpdateKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "retraction" => Self::Retraction,
            "correction" | "erratum" | "corrigendum" => Self::Correction,
            "expression_of_concern" | "expression-of-concern" | "expressionofconcern" => {
                Self::ExpressionOfConcern
            }
            other => Self::Other(other.to_string()),
        }
    }
}

/// Entri `update-to`/`updated-by` pada satu work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNotice {
    pub doi: String,
    pub kind: UpdateKind,
    pub notice_url: Option<String>,
    pub source: Option<String>,
    /// `update-to` = pemberitahuan yang menunjuk karya ini; `updated-by` = pemberitahuan atas karya ini.
    pub relation: &'static str,
}

/// Membaca array `update-to` atau `updated-by`.
pub fn parse_update_field(v: &Value, field: &str, relation: &'static str) -> Vec<UpdateNotice> {
    let mut out = Vec::new();
    if let Some(arr) = v.get(field).and_then(Value::as_array) {
        for item in arr {
            let doi = s(item, "DOI").map(|d| norm_doi(&d)).unwrap_or_default();
            let kind = UpdateKind::parse(&s(item, "type").unwrap_or_default());
            let label = s(item, "label");
            let notice_url = if doi.is_empty() {
                None
            } else {
                Some(format!("https://doi.org/{doi}"))
            };
            out.push(UpdateNotice {
                doi,
                kind,
                notice_url,
                source: s(item, "source").or(label),
                relation,
            });
        }
    }
    out
}

fn pick_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_array).and_then(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .find(|x| !x.is_empty())
            .map(str::to_string)
    })
}

fn year_from_parts(v: &Value, key: &str) -> Option<i32> {
    let parts = v
        .get(key)?
        .get("date-parts")?
        .as_array()?
        .first()?
        .as_array()?;
    parts
        .first()
        .and_then(|y| {
            y.as_i64()
                .or_else(|| y.as_str().and_then(|s| s.parse().ok()))
        })
        .map(|y| y as i32)
}

fn date_from_parts(v: &Value, key: &str) -> Option<String> {
    let parts = v
        .get(key)?
        .get("date-parts")?
        .as_array()?
        .first()?
        .as_array()?;
    let nums: Vec<i64> = parts
        .iter()
        .filter_map(|p| {
            p.as_i64()
                .or_else(|| p.as_str().and_then(|s| s.parse().ok()))
        })
        .collect();
    match nums.as_slice() {
        [y, m, d] => Some(format!("{y:04}-{m:02}-{d:02}")),
        [y, m] => Some(format!("{y:04}-{m:02}")),
        [y] => Some(format!("{y:04}")),
        _ => None,
    }
}

/// Mengubah satu work Crossref menjadi `Record`.
pub fn parse_work(w: &Value, fetched_at: i64) -> Option<Record> {
    let title = pick_str(w, "title")
        .map(|t| strip_tags(&t))
        .filter(|t| !t.is_empty())?;
    let doi_raw = s(w, "DOI");
    let doi = doi_raw.as_deref().map(norm_doi).filter(|d| !d.is_empty());
    let mut authors = Vec::new();
    if let Some(arr) = w.get("author").and_then(Value::as_array) {
        for a in arr {
            let name = s(a, "given")
                .zip(s(a, "family"))
                .map(|(g, f)| format!("{g} {f}"))
                .or_else(|| s(a, "name"))
                .or_else(|| s(a, "family"));
            let Some(name) = name else { continue };
            let orcid = s(a, "ORCID").map(|o| {
                o.trim_end_matches('/')
                    .trim_start_matches("https://orcid.org/")
                    .to_string()
            });
            let affiliation = a
                .get("affiliation")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|x| s(x, "name"));
            authors.push(AuthorMeta {
                name,
                orcid,
                affiliation,
                country: None,
            });
        }
    }
    let year = year_from_parts(w, "issued")
        .or_else(|| year_from_parts(w, "published-print"))
        .or_else(|| year_from_parts(w, "published-online"))
        .or_else(|| year_from_parts(w, "created"));
    let date = date_from_parts(w, "issued").or_else(|| date_from_parts(w, "created"));
    let venue = pick_str(w, "container-title").or_else(|| pick_str(w, "publisher"));
    let kind = match s(w, "type")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "journal-article" | "proceedings-article" | "journal-issue" | "journal" => Kind::Article,
        "posted-content" => Kind::Preprint,
        "book" | "monograph" | "book-chapter" | "book-section" | "edited-book"
        | "reference-book" | "book-series" => Kind::Book,
        "dataset" => Kind::Dataset,
        "dissertation" => Kind::Thesis,
        "report" | "standard" => Kind::Gov,
        _ => Kind::Other,
    };
    let abstract_text = s(w, "abstract").map(|a| strip_tags(&a));
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if let Some(u) = s(w, "URL") {
        if u.starts_with("http") && !urls.contains(&u) {
            urls.push(u);
        }
    }
    let mut oa_locations = Vec::new();
    let mut licenses: Vec<String> = Vec::new();
    if let Some(arr) = w.get("license").and_then(Value::as_array) {
        for l in arr {
            let url = s(l, "URL");
            let content_version = s(l, "content-version");
            if let Some(u) = &url {
                if !licenses.contains(u) {
                    licenses.push(u.clone());
                }
                let is_oa = u.contains("creativecommons.org");
                if is_oa && oa_locations.len() < 3 {
                    oa_locations.push(OaLocation {
                        url: urls
                            .iter()
                            .find(|x| x.contains("doi.org"))
                            .cloned()
                            .unwrap_or_else(|| u.clone()),
                        version: content_version,
                        license: Some(u.clone()),
                        host: Some("crossref".into()),
                    });
                }
            }
        }
    }
    if let Some(links) = w.get("link").and_then(Value::as_array) {
        for l in links {
            let url = match s(l, "URL") {
                Some(u) => u,
                None => continue,
            };
            let ct = s(l, "content-type").unwrap_or_default();
            if ct.contains("pdf") && url.starts_with("http") && !urls.contains(&url) {
                // Tautan teks lengkap publisher (belum tentu gratis; hanya sebagai alternatif).
                urls.push(url.clone());
            }
        }
    }
    let funders: Vec<String> = w
        .get("funder")
        .and_then(Value::as_array)
        .map(|arr| {
            let mut names: Vec<String> = arr.iter().filter_map(|f| s(f, "name")).collect();
            names.sort();
            names.dedup();
            names
        })
        .unwrap_or_default();
    let subjects: Vec<String> = w
        .get("subject")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let isbn: Vec<String> = w
        .get("ISBN")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let license = licenses.into_iter().next();
    let mut source_ids = BTreeMap::new();
    if let Some(d) = &doi {
        source_ids.insert("crossref".to_string(), d.clone());
    }
    let id_internal = format!("doi:{}", doi.as_ref()?);
    Some(Record {
        id_internal,
        kind,
        title,
        authors,
        year,
        date,
        venue,
        doi,
        isbn,
        urls,
        r#abstract: abstract_text,
        lang: s(w, "language"),
        subjects,
        citation_count: i64_of(w, "is-referenced-by-count").map(|c| c.max(0) as u64),
        oa_status: None,
        oa_locations,
        license,
        funders,
        is_retracted: None,
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "crossref".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// Mengurai daftar `items` Crossref.
pub fn parse_list(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("message")
        .and_then(|m| m.get("items"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|w| parse_work(w, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian karya.
pub async fn search_works(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/works", ctx.endpoints.crossref);
    let rows = q.page_size.clamp(1, 50).to_string();
    let offset = (q.page.max(1).saturating_sub(1) * q.page_size.clamp(1, 50)).to_string();
    let mut params: Vec<(&str, String)> = vec![
        ("query.bibliographic", q.text.trim().to_string()),
        ("rows", rows),
        ("offset", offset),
    ];
    let mut filters: Vec<String> = Vec::new();
    if let Some(t) = crossref_type_filter(&q.kinds) {
        filters.push(t);
    }
    if let Some(yf) = q.year_from {
        filters.push(format!("from-pub-date:{yf}-01-01"));
    }
    if let Some(yt) = q.year_to {
        filters.push(format!("until-pub-date:{yt}-12-31"));
    }
    if q.oa_only {
        filters.push("has-license:true".into());
    }
    if !filters.is_empty() {
        params.push(("filter", filters.join(",")));
    }
    match q.sort {
        Sort::Newest => params.push(("sort", "published".into())),
        Sort::MostCited => params.push(("sort", "is-referenced-by-count".into())),
        Sort::Relevance => {}
    }
    let mapped = map_params(&params);
    let url = with_mailto(qs(&base, &mapped), ctx.settings.polite_email().as_deref());
    let v = crate::util::json_required(ctx, &url, TTL_SEARCH, &[]).await?;
    Ok(parse_list(&v, cendekia_net::now_unix()))
}

fn map_params<'a>(params: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    params.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

/// Filter `type:` berganda untuk Crossref: beberapa nilai untuk filter yang sama ditulis
/// berulang (`type:journal-article,type:dataset`), bukan dipisah `|`.
fn crossref_type_filter(kinds: &[Kind]) -> Option<String> {
    if kinds.is_empty() {
        return None;
    }
    let mut types: Vec<&str> = Vec::new();
    for k in kinds {
        let t = match k {
            Kind::Article => "journal-article|proceedings-article",
            Kind::Book => "book|book-chapter|monograph|edited-book",
            Kind::Dataset => "dataset",
            Kind::Thesis => "dissertation",
            Kind::Preprint => "posted-content",
            Kind::Gov => "report|standard",
            Kind::Journal | Kind::Other => continue,
        };
        for p in t.split('|') {
            if !types.contains(&p) {
                types.push(p);
            }
        }
    }
    if types.is_empty() {
        None
    } else {
        Some(
            types
                .iter()
                .map(|t| format!("type:{t}"))
                .collect::<Vec<_>>()
                .join(","),
        )
    }
}

/// Ambil satu work lewat DOI.
pub async fn get_work(ctx: &Ctx, doi: &str) -> Result<Option<Record>> {
    let d = norm_doi(doi);
    let base = format!("{}/works/{}", ctx.endpoints.crossref, crate::util::enc(&d));
    let url = with_mailto(base, ctx.settings.polite_email().as_deref());
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    let work = v.get("message").unwrap_or(&Value::Null);
    Ok(parse_work(work, cendekia_net::now_unix()))
}

/// `query.bibliographic` untuk pencocokan string referensi (F35b/F41).
pub async fn match_bibliographic(ctx: &Ctx, text: &str, rows: u32) -> Result<Vec<(Record, f32)>> {
    let base = format!("{}/works", ctx.endpoints.crossref);
    let r = rows.clamp(1, 20).to_string();
    let url = with_mailto(
        qs(&base, &[("query.bibliographic", text.trim()), ("rows", &r)]),
        ctx.settings.polite_email().as_deref(),
    );
    let v = crate::util::json_required(ctx, &url, TTL_SEARCH, &[]).await?;
    let items = v
        .get("message")
        .and_then(|m| m.get("items"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for item in &items {
        let score = item
            .get("score")
            .and_then(Value::as_f64)
            .map(|x| (x / 100.0).clamp(0.0, 1.0) as f32)
            .unwrap_or(0.5);
        if let Some(rec) = parse_work(item, cendekia_net::now_unix()) {
            out.push((rec, score));
        }
    }
    Ok(out)
}

/// Pemberitahuan integritas (`update-to`, `updated-by`) untuk satu work Crossref.
pub async fn update_notices(ctx: &Ctx, doi: &str) -> Result<Vec<UpdateNotice>> {
    let d = norm_doi(doi);
    let base = format!("{}/works/{}", ctx.endpoints.crossref, crate::util::enc(&d));
    let url = with_mailto(base, ctx.settings.polite_email().as_deref());
    let Some(v) = crate::util::get_json(ctx, &url, TTL_RETRACTION, &[]).await? else {
        return Ok(Vec::new());
    };
    let work = v.get("message").unwrap_or(&Value::Null);
    Ok(update_notices_from_work(work))
}

pub fn update_notices_from_work(work: &Value) -> Vec<UpdateNotice> {
    let mut out = parse_update_field(work, "update-to", "update-to");
    out.extend(parse_update_field(work, "updated-by", "updated-by"));
    out
}

/// Karya yang merupakan pemberitahuan (retraksi/koreksi) — `filter=update-type:...`.
pub async fn notice_works(ctx: &Ctx, update_type: &str, rows: u32) -> Result<Vec<Record>> {
    let base = format!("{}/works", ctx.endpoints.crossref);
    let r = rows.clamp(1, 50).to_string();
    let filter = format!("update-type:{update_type}");
    let url = with_mailto(
        qs(&base, &[("filter", &filter), ("rows", &r)]),
        ctx.settings.polite_email().as_deref(),
    );
    let v = crate::util::json_required(ctx, &url, TTL_RETRACTION, &[]).await?;
    Ok(parse_list(&v, cendekia_net::now_unix()))
}

/// Ulasan sejawat terbuka Crossref: work bertipe `peer-review`.
pub async fn peer_reviews(ctx: &Ctx, query: &str, rows: u32) -> Result<Vec<Value>> {
    let base = format!("{}/works", ctx.endpoints.crossref);
    let r = rows.clamp(1, 20).to_string();
    let url = with_mailto(
        qs(
            &base,
            &[
                ("query.bibliographic", query.trim()),
                ("filter", "type:peer-review"),
                ("rows", &r),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let v = crate::util::json_required(ctx, &url, TTL_SEARCH, &[]).await?;
    Ok(v.get("message")
        .and_then(|m| m.get("items"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// Ulasan sejawat yang menunjuk DOI tertentu (`relation.type:is-review-of` dicari lewat
/// `query.bibliographic` DOI + saringan `type:peer-review`).
pub async fn peer_reviews_for_doi(ctx: &Ctx, doi: &str, rows: u32) -> Result<Vec<Value>> {
    peer_reviews(ctx, &norm_doi(doi), rows).await
}

/// Ringkasan satu ulasan (F18): judul, DOI, tautan, kutipan teks bila ada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewItem {
    pub source: String,
    pub title: String,
    pub url: String,
    pub doi: Option<String>,
    pub text: Option<String>,
    pub license: Option<String>,
    pub author: Option<String>,
}

pub fn review_from_crossref(w: &Value) -> Option<ReviewItem> {
    let title = pick_str(w, "title").unwrap_or_else(|| "Peer review".into());
    let doi = s(w, "DOI").map(|d| norm_doi(&d));
    let url = doi
        .as_ref()
        .map(|d| format!("https://doi.org/{d}"))
        .or_else(|| s(w, "URL"))
        .unwrap_or_default();
    if url.is_empty() {
        return None;
    }
    let text = s(w, "review")
        .or_else(|| s(w, "abstract"))
        .map(|t| strip_tags(&t));
    let license = w
        .get("license")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|l| s(l, "URL"));
    let author = w
        .get("author")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|x| s(x, "name").or_else(|| s(x, "family")));
    Some(ReviewItem {
        source: "crossref".into(),
        title,
        url,
        doi,
        text,
        license,
        author,
    })
}

/// Penyedia Crossref sebagai `Provider`.
pub struct CrossrefProvider;

#[async_trait]
impl Provider for CrossrefProvider {
    fn id(&self) -> &'static str {
        "crossref"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[
            Kind::Article,
            Kind::Book,
            Kind::Dataset,
            Kind::Thesis,
            Kind::Preprint,
            Kind::Gov,
        ]
    }
    fn capabilities(&self) -> Caps {
        Caps {
            search: true,
            lookup_by_id: true,
            citations: false,
            oa_locations: true,
            requires_key: false,
        }
    }
    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>> {
        search_works(ctx, q).await
    }
    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        match id.kind {
            IdentKind::Doi => get_work(ctx, &id.value).await,
            IdentKind::Internal => {
                let v = id.value.trim();
                if let Some(d) = v.strip_prefix("doi:") {
                    get_work(ctx, d).await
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
    fn parses_work_with_license_and_funders() {
        let w = json!({
            "DOI": "10.1000/ABC",
            "title": ["Analisis <i>Kredit</i> Mikro"],
            "author": [{"given": "Siti", "family": "Aminah", "ORCID": "https://orcid.org/0000-0002-1825-0097"}],
            "issued": {"date-parts": [[2021, 5, 3]]},
            "container-title": ["Jurnal Ekonomi"],
            "type": "journal-article",
            "abstract": "<jats:p>Ringkasan.</jats:p>",
            "is-referenced-by-count": 7,
            "license": [{"URL": "https://creativecommons.org/licenses/by/4.0/", "content-version": "vor"}],
            "funder": [{"name": "Kemendikbud"}],
            "subject": ["Economics"],
            "ISBN": ["978-3-16-148410-0"],
            "language": "id"
        });
        let rec = parse_work(&w, 10).expect("record");
        assert_eq!(rec.doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(rec.title, "Analisis Kredit Mikro");
        assert_eq!(rec.authors[0].name, "Siti Aminah");
        assert_eq!(rec.year, Some(2021));
        assert_eq!(rec.date.as_deref(), Some("2021-05-03"));
        assert_eq!(rec.kind, Kind::Article);
        assert_eq!(rec.funders, vec!["Kemendikbud".to_string()]);
        assert_eq!(
            rec.license.as_deref(),
            Some("https://creativecommons.org/licenses/by/4.0/")
        );
        assert_eq!(rec.oa_locations.len(), 1);
    }

    #[test]
    fn parses_retraction_update_to() {
        let work = json!({
            "updated-by": [{"DOI": "10.1000/RETRACT", "type": "retraction", "label": "Retraction"}],
            "update-to": [{"DOI": "10.1000/OLD", "type": "correction"}]
        });
        let notices = update_notices_from_work(&work);
        assert_eq!(notices.len(), 2);
        let r = notices
            .iter()
            .find(|n| n.relation == "updated-by")
            .expect("retraction");
        assert_eq!(r.kind, UpdateKind::Retraction);
        assert_eq!(r.doi, "10.1000/retract");
        assert_eq!(
            r.notice_url.as_deref(),
            Some("https://doi.org/10.1000/retract")
        );
        let c = notices
            .iter()
            .find(|n| n.relation == "update-to")
            .expect("correction");
        assert_eq!(c.kind, UpdateKind::Correction);
    }

    #[test]
    fn parses_peer_review_item() {
        let w = json!({
            "DOI": "10.1000/REVIEW",
            "title": ["Review of X"],
            "review": "<p>Metode lemah.</p>",
            "license": [{"URL": "https://creativecommons.org/publicdomain/zero/1.0/"}],
            "author": [{"name": "Reviewer A"}]
        });
        let r = review_from_crossref(&w).expect("review");
        assert_eq!(r.doi.as_deref(), Some("10.1000/review"));
        assert_eq!(r.text.as_deref(), Some("Metode lemah."));
        assert_eq!(r.author.as_deref(), Some("Reviewer A"));
    }

    #[test]
    fn type_filter_lists_crossref_types() {
        assert_eq!(
            crossref_type_filter(&[Kind::Article, Kind::Dataset]).as_deref(),
            Some("type:journal-article,type:proceedings-article,type:dataset")
        );
    }
}
