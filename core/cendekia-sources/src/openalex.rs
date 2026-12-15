//! OpenAlex (`api.openalex.org`): works, authors, topics, funders, `related_works`,
//! `referenced_works`, `cited_by`, `group_by`. Tanpa kunci tetap berfungsi (anggaran tanpa kunci
//! bersama per IP); kunci gratis milik pengguna (header `Authorization: Bearer`) menaikkan batas.

use crate::util::{
    bearer, i64_of, norm_doi, qs, s, strip_tags, with_mailto, TTL_CITATIONS, TTL_METADATA,
    TTL_SEARCH, TTL_STATS,
};
use crate::{key_for, Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Badge, Error, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record,
    Result, Service, Sort,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub const BASE: &str = "https://api.openalex.org";

fn headers(ctx: &Ctx, with_key: bool) -> Vec<(String, String)> {
    let mut h = Vec::new();
    if with_key {
        if let Some(key) = key_for(ctx, Service::OpenAlex) {
            h = bearer(&key);
        }
    }
    h
}

/// TTL efektif: bila memakai header kunci, jangan memakai cache (aturan `GetOptions`).
fn ttl_for(
    ctx: &Ctx,
    h: &[(String, String)],
    ttl: Option<std::time::Duration>,
) -> Option<std::time::Duration> {
    if h.is_empty() {
        ttl
    } else {
        None
    }
}

/// Rekonstruksi abstrak dari `abstract_inverted_index` OpenAlex.
pub fn abstract_from_inverted(inv: &Value) -> Option<String> {
    let map = inv.as_object()?;
    let mut pairs: Vec<(usize, &str)> = Vec::new();
    for (word, positions) in map {
        if let Some(arr) = positions.as_array() {
            for p in arr {
                if let Some(pos) = p.as_u64() {
                    pairs.push((pos as usize, word.as_str()));
                }
            }
        }
    }
    if pairs.is_empty() {
        return None;
    }
    pairs.sort_by_key(|(p, _)| *p);
    let text = pairs
        .into_iter()
        .map(|(_, w)| w)
        .collect::<Vec<_>>()
        .join(" ");
    Some(text)
}

/// Memetakan tipe kerja OpenAlex ke `Kind`.
pub fn kind_from_type(t: &str) -> Kind {
    match t.to_ascii_lowercase().as_str() {
        "article" | "review" | "letter" | "editorial" => Kind::Article,
        "preprint" | "posted-content" => Kind::Preprint,
        "book" | "ebook" | "book-chapter" | "reference-entry" => Kind::Book,
        "dataset" | "standard" | "supplementary-materials" => Kind::Dataset,
        "dissertation" => Kind::Thesis,
        "report" | "paratext" => Kind::Gov,
        "journal" => Kind::Journal,
        _ => Kind::Other,
    }
}

/// Filter `type:` OpenAlex untuk daftar `Kind`.
pub fn type_filter(kinds: &[Kind]) -> Option<String> {
    if kinds.is_empty() {
        return None;
    }
    let mut types: Vec<&str> = Vec::new();
    for k in kinds {
        let t = match k {
            Kind::Article => "article|review",
            Kind::Preprint => "preprint",
            Kind::Book => "book|book-chapter|ebook",
            Kind::Dataset => "dataset",
            Kind::Thesis => "dissertation",
            Kind::Gov => "report",
            Kind::Journal => "article",
            Kind::Other => continue,
        };
        for part in t.split('|') {
            if !types.contains(&part) {
                types.push(part);
            }
        }
    }
    if types.is_empty() {
        None
    } else {
        Some(format!("type:{}", types.join("|")))
    }
}

fn first_author_orcid(a: &Value) -> Option<String> {
    let raw = s(a, "orcid")?;
    Some(
        raw.trim_end_matches('/')
            .trim_start_matches("https://orcid.org/")
            .to_string(),
    )
}

/// Mengubah satu Work OpenAlex menjadi `Record`.
pub fn parse_work(w: &Value, fetched_at: i64) -> Option<Record> {
    let title = s(w, "title")
        .or_else(|| s(w, "display_name"))
        .map(|t| strip_tags(&t))
        .filter(|t| !t.is_empty())?;
    let id_url = s(w, "id").unwrap_or_default();
    let oa_id = id_url.rsplit('/').next().unwrap_or("").to_string();
    let doi = s(w, "doi").map(|d| norm_doi(&d)).filter(|d| !d.is_empty());
    let mut authors = Vec::new();
    if let Some(arr) = w.get("authorships").and_then(Value::as_array) {
        for a in arr {
            let auth = a.get("author").unwrap_or(&Value::Null);
            let name = s(auth, "display_name").unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let affiliation = a
                .get("institutions")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|i| s(i, "display_name"));
            let country = a
                .get("countries")
                .and_then(Value::as_array)
                .and_then(|c| c.first())
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    a.get("institutions")
                        .and_then(Value::as_array)
                        .and_then(|arr| arr.iter().find_map(|i| s(i, "country_code")))
                });
            authors.push(AuthorMeta {
                name,
                orcid: first_author_orcid(auth),
                affiliation,
                country,
            });
        }
    }
    let year = i64_of(w, "publication_year").map(|y| y as i32);
    let venue = w
        .get("primary_location")
        .and_then(|l| l.get("source"))
        .and_then(|src| s(src, "display_name"))
        .filter(|v| !v.is_empty());
    let oa = w.get("open_access").cloned().unwrap_or(Value::Null);
    let oa_status = s(&oa, "oa_status");
    let is_oa = oa.get("is_oa").and_then(Value::as_bool);
    let mut oa_locations = Vec::new();
    if let Some(best) = w.get("best_oa_location").filter(|b| !b.is_null()) {
        if let Some(url) = s(best, "pdf_url").or_else(|| s(best, "landing_page_url")) {
            oa_locations.push(OaLocation {
                url,
                version: s(best, "version"),
                license: s(best, "license"),
                host: best.get("source").and_then(|src| s(src, "display_name")),
            });
        }
    }
    if let Some(locs) = w.get("locations").and_then(Value::as_array) {
        for loc in locs {
            let url = s(loc, "pdf_url").or_else(|| s(loc, "landing_page_url"));
            let Some(url) = url else { continue };
            if oa_locations.iter().any(|l| l.url == url) {
                continue;
            }
            if loc.get("is_oa").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            oa_locations.push(OaLocation {
                url,
                version: s(loc, "version"),
                license: s(loc, "license"),
                host: loc.get("source").and_then(|src| s(src, "display_name")),
            });
            if oa_locations.len() >= 6 {
                break;
            }
        }
    }
    let license = s(w, "license")
        .or_else(|| w.get("best_oa_location").and_then(|b| s(b, "license")))
        .or_else(|| oa_locations.iter().find_map(|l| l.license.clone()));
    let funders: Vec<String> = w
        .get("grants")
        .and_then(Value::as_array)
        .map(|gs| {
            let mut names: Vec<String> = gs
                .iter()
                .filter_map(|g| s(g, "funder_display_name"))
                .collect();
            names.sort();
            names.dedup();
            names
        })
        .unwrap_or_default();
    let mut subjects: Vec<String> = Vec::new();
    for key in ["topics", "concepts", "keywords"] {
        if let Some(arr) = w.get(key).and_then(Value::as_array) {
            for item in arr {
                if let Some(name) = s(item, "display_name").or_else(|| s(item, "keyword")) {
                    if !subjects.contains(&name) {
                        subjects.push(name);
                    }
                }
                if subjects.len() >= 8 {
                    break;
                }
            }
        }
    }
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if let Some(landing) = w
        .get("primary_location")
        .and_then(|l| s(l, "landing_page_url"))
    {
        if !urls.contains(&landing) {
            urls.push(landing);
        }
    }
    if let Some(oa_url) = s(&oa, "oa_url") {
        if !urls.contains(&oa_url) {
            urls.push(oa_url);
        }
    }
    if urls.is_empty() {
        if let Some(id) = s(w, "id") {
            urls.push(id);
        }
    }
    let abstract_text = w
        .get("abstract_inverted_index")
        .and_then(abstract_from_inverted)
        .or_else(|| s(w, "abstract").map(|a| strip_tags(&a)));
    let mut source_ids = BTreeMap::new();
    if !oa_id.is_empty() {
        source_ids.insert("openalex".to_string(), oa_id.clone());
    }
    let id_internal = match &doi {
        Some(d) => format!("doi:{d}"),
        None => format!("openalex:{oa_id}"),
    };
    let is_retracted = w.get("is_retracted").and_then(Value::as_bool);
    Some(Record {
        id_internal,
        kind: kind_from_type(&s(w, "type").unwrap_or_default()),
        title,
        authors,
        year,
        date: s(w, "publication_date"),
        venue,
        doi,
        urls,
        r#abstract: abstract_text,
        lang: s(w, "language"),
        subjects,
        citation_count: i64_of(w, "cited_by_count").map(|c| c.max(0) as u64),
        oa_status,
        oa_locations,
        license,
        funders,
        is_retracted,
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "openalex".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// Tanda `Kind` dari `type` OpenAlex.
pub fn work_id_of(w: &Value) -> Option<String> {
    let id = s(w, "id")?;
    Some(id.rsplit('/').next().unwrap_or(&id).to_string())
}

/// Pencarian work. `q.page` 1-based; `q.page_size` dibatasi 1..=200.
pub async fn search_works(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/works", ctx.endpoints.openalex);
    let page = q.page.max(1).to_string();
    let per_page = q.page_size.clamp(1, 50).to_string();
    let mut params: Vec<(&str, String)> = vec![
        ("search", q.text.trim().to_string()),
        ("page", page),
        ("per-page", per_page),
    ];
    let mut filters: Vec<String> = Vec::new();
    if let Some(t) = type_filter(&q.kinds) {
        filters.push(t);
    }
    if let Some(yf) = q.year_from {
        filters.push(format!("from_publication_date:{yf}-01-01"));
    }
    if let Some(yt) = q.year_to {
        filters.push(format!("to_publication_date:{yt}-12-31"));
    }
    if let Some(lang) = q.lang.as_ref().filter(|l| !l.trim().is_empty()) {
        filters.push(format!("language:{}", lang.trim().to_ascii_lowercase()));
    }
    if q.oa_only {
        filters.push("is_oa:true".into());
    }
    if !filters.is_empty() {
        params.push(("filter", filters.join(",")));
    }
    match q.sort {
        Sort::Newest => {
            params.push(("sort", "publication_date:desc".into()));
        }
        Sort::MostCited => {
            params.push(("sort", "cited_by_count:desc".into()));
        }
        Sort::Relevance => {}
    }
    let url = with_mailto(
        qs(&base, &map_params(&params)),
        ctx.settings.polite_email().as_deref(),
    );
    let h = headers(ctx, true);
    let ttl = ttl_for(ctx, &h, TTL_SEARCH);
    let v = crate::util::json_required(ctx, &url, ttl, &h).await?;
    Ok(parse_work_list(&v, cendekia_net::now_unix()))
}

fn map_params<'a>(params: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    params.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

pub fn parse_work_list(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|w| parse_work(w, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Ambil satu work lewat DOI atau ID OpenAlex. `None` bila 404.
pub async fn get_work(ctx: &Ctx, doi_or_id: &str) -> Result<Option<Record>> {
    let id = doi_or_id.trim();
    let id = if id.starts_with("http") {
        id.to_string()
    } else if id.starts_with('W') && id[1..].chars().all(|c| c.is_ascii_digit()) {
        id.to_string()
    } else if id.starts_with("10.") {
        format!("https://doi.org/{}", norm_doi(id))
    } else {
        id.to_string()
    };
    let base = format!("{}/works/{}", ctx.endpoints.openalex, crate::util::enc(&id));
    let url = with_mailto(base, ctx.settings.polite_email().as_deref());
    let h = headers(ctx, true);
    let ttl = ttl_for(ctx, &h, TTL_METADATA);
    let Some(v) = crate::util::get_json(ctx, &url, ttl, &h).await? else {
        return Ok(None);
    };
    Ok(parse_work(&v, cendekia_net::now_unix()))
}

/// Works yang merujuk `work_id` (`filter=cites:W...`), terbaru dulu.
pub async fn citing_works(ctx: &Ctx, work_id: &str, limit: u32) -> Result<Vec<Record>> {
    let per_page = limit.clamp(1, 200).to_string();
    let base = format!("{}/works", ctx.endpoints.openalex);
    let url = with_mailto(
        qs(
            &base,
            &[
                ("filter", &format!("cites:{work_id}")),
                ("per-page", &per_page),
                ("sort", "cited_by_count:desc"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let h = headers(ctx, true);
    let ttl = ttl_for(ctx, &h, TTL_CITATIONS);
    let v = crate::util::json_required(ctx, &url, ttl, &h).await?;
    Ok(parse_work_list(&v, cendekia_net::now_unix()))
}

/// Works yang dirujuk oleh `work_id` (batch `filter=openalex_id:W1|W2`).
pub async fn referenced_works(ctx: &Ctx, ids: &[String]) -> Result<Vec<Record>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for chunk in ids.chunks(50) {
        let base = format!("{}/works", ctx.endpoints.openalex);
        let filter = format!("openalex_id:{}", chunk.join("|"));
        let url = with_mailto(
            qs(&base, &[("filter", &filter), ("per-page", "50")]),
            ctx.settings.polite_email().as_deref(),
        );
        let h = headers(ctx, true);
        let ttl = ttl_for(ctx, &h, TTL_CITATIONS);
        let v = crate::util::json_required(ctx, &url, ttl, &h).await?;
        out.extend(parse_work_list(&v, cendekia_net::now_unix()));
    }
    Ok(out)
}

/// Daftar ID work yang dirujuk sebuah work (dari field `referenced_works`).
pub fn referenced_ids(w: &Value) -> Vec<String> {
    w.get("referenced_works")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .filter_map(|u| u.rsplit('/').next())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// `group_by` atas works (F28): kunci + jumlah.
pub async fn group_works(
    ctx: &Ctx,
    search: Option<&str>,
    filter: Option<&str>,
    group_by: &str,
) -> Result<Vec<(String, u64)>> {
    let base = format!("{}/works", ctx.endpoints.openalex);
    let mut params: Vec<(&str, &str)> = vec![("group_by", group_by), ("per-page", "1")];
    if let Some(f) = filter {
        params.push(("filter", f));
    }
    if let Some(q) = search {
        params.push(("search", q));
    }
    let url = with_mailto(qs(&base, &params), ctx.settings.polite_email().as_deref());
    let h = headers(ctx, true);
    let ttl = ttl_for(ctx, &h, TTL_STATS);
    let v = crate::util::json_required(ctx, &url, ttl, &h).await?;
    Ok(parse_groups(&v))
}

pub fn parse_groups(v: &Value) -> Vec<(String, u64)> {
    v.get("group_by")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|g| {
                    let key = s(g, "key_display_name").or_else(|| s(g, "key"))?;
                    let count = i64_of(g, "count").unwrap_or(0).max(0) as u64;
                    Some((key, count))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Penulis untuk F32: aktif dalam 3 tahun terakhir, opsional difilter negara/institusi.
pub async fn search_authors(
    ctx: &Ctx,
    text: &str,
    country: Option<&str>,
    institution: Option<&str>,
    limit: u32,
) -> Result<Vec<Value>> {
    let base = format!("{}/authors", ctx.endpoints.openalex);
    let per_page = limit.clamp(1, 100).to_string();
    let mut filters: Vec<String> = Vec::new();
    if let Some(c) = country.map(str::trim).filter(|c| !c.is_empty()) {
        filters.push(format!(
            "last_known_institutions.country_code:{}",
            c.to_ascii_lowercase()
        ));
    }
    if let Some(inst) = institution.map(str::trim).filter(|i| !i.is_empty()) {
        filters.push(format!("affiliations.institution.id:{}", inst));
    }
    filters.push("works_count:>0".to_string());
    let mut params: Vec<(&str, &str)> = vec![
        ("search", text.trim()),
        ("per-page", &per_page),
        ("sort", "works_count:desc"),
    ];
    let filter_str = filters.join(",");
    params.push(("filter", &filter_str));
    let url = with_mailto(qs(&base, &params), ctx.settings.polite_email().as_deref());
    let h = headers(ctx, true);
    let ttl = ttl_for(ctx, &h, TTL_SEARCH);
    let v = crate::util::json_required(ctx, &url, ttl, &h).await?;
    Ok(v.get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// Topik utama seorang penulis (dari field `topics` bila ada).
pub fn author_topics(a: &Value) -> Vec<String> {
    a.get("topics")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| s(t, "display_name"))
                .take(4)
                .collect()
        })
        .unwrap_or_default()
}

/// Afiliasi terakhir seorang penulis.
pub fn author_affiliation(a: &Value) -> Option<String> {
    a.get("last_known_institutions")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|i| s(i, "display_name"))
}

/// Lencana kredibilitas OpenAlex: OA, jenis, sitasi (F14). Tanpa skor tunggal.
pub fn badges_for(w: &Value) -> Vec<Badge> {
    let mut out = Vec::new();
    if let Some(oa) = w.get("open_access").and_then(|o| s(o, "oa_status")) {
        out.push(Badge {
            kind: "oa".into(),
            label: oa,
        });
    }
    if let Some(t) = s(w, "type") {
        out.push(Badge {
            kind: "type".into(),
            label: t,
        });
    }
    if let Some(c) = i64_of(w, "cited_by_count") {
        out.push(Badge {
            kind: "citations".into(),
            label: c.to_string(),
        });
    }
    if w.get("is_retracted").and_then(Value::as_bool) == Some(true) {
        out.push(Badge {
            kind: "retracted".into(),
            label: "retracted".into(),
        });
    }
    out
}

fn doi_for_lookup(ident: &Ident) -> Result<String> {
    match ident.kind {
        IdentKind::Doi => Ok(norm_doi(&ident.value)),
        IdentKind::Internal => {
            let v = ident.value.trim();
            if v.starts_with("doi:") {
                Ok(norm_doi(&v[4..]))
            } else if v.starts_with("openalex:") || v.starts_with('W') {
                Ok(v.trim_start_matches("openalex:").to_string())
            } else {
                Err(Error::Invalid("identitas tidak dikenali OpenAlex".into()))
            }
        }
        _ => Err(Error::Invalid("OpenAlex lookup butuh DOI/ID".into())),
    }
}

/// Penyedia OpenAlex sebagai `Provider`.
pub struct OpenAlexProvider;

#[async_trait]
impl Provider for OpenAlexProvider {
    fn id(&self) -> &'static str {
        "openalex"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[
            Kind::Article,
            Kind::Book,
            Kind::Dataset,
            Kind::Thesis,
            Kind::Preprint,
            Kind::Gov,
            Kind::Other,
        ]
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
        search_works(ctx, q).await
    }

    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        let key = doi_for_lookup(id)?;
        get_work(ctx, &key).await
    }
}

/// Tautan profil OpenAlex untuk sebuah record (metadata provenance).
pub fn profile_url(openalex_id: &str) -> String {
    format!(
        "https://openalex.org/{}",
        openalex_id.trim_start_matches("https://openalex.org/")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reconstructs_abstract_from_inverted_index() {
        let inv = json!({"Kredit": [0], "mikro": [1], "di": [2], "Aceh": [3]});
        assert_eq!(
            abstract_from_inverted(&inv).as_deref(),
            Some("Kredit mikro di Aceh")
        );
        assert!(abstract_from_inverted(&json!({})).is_none());
    }

    #[test]
    fn parses_work_with_authors_oa_and_grants() {
        let w = json!({
            "id": "https://openalex.org/W123",
            "doi": "https://doi.org/10.1000/ABC",
            "title": "Analisis Kredit Mikro",
            "publication_year": 2021,
            "type": "article",
            "language": "id",
            "cited_by_count": 12,
            "is_retracted": false,
            "authorships": [{
                "author": {"display_name": "Siti Aminah", "orcid": "https://orcid.org/0000-0002-1825-0097"},
                "institutions": [{"display_name": "Universitas Syiah Kuala", "country_code": "ID"}],
                "countries": ["ID"]
            }],
            "primary_location": {
                "source": {"display_name": "Jurnal Ekonomi"},
                "landing_page_url": "https://jurnal.test/1"
            },
            "open_access": {"is_oa": true, "oa_status": "gold", "oa_url": "https://jurnal.test/1.pdf"},
            "best_oa_location": {"pdf_url": "https://jurnal.test/1.pdf", "license": "cc-by", "version": "published", "source": {"display_name": "Jurnal Ekonomi"}},
            "abstract_inverted_index": {"Kredit": [0], "mikro": [1]},
            "grants": [{"funder_display_name": "Kemendikbud"}],
            "topics": [{"display_name": "Microfinance"}]
        });
        let rec = parse_work(&w, 99).expect("record");
        assert_eq!(rec.id_internal, "doi:10.1000/abc");
        assert_eq!(rec.doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(rec.kind, Kind::Article);
        assert_eq!(rec.year, Some(2021));
        assert_eq!(rec.authors[0].name, "Siti Aminah");
        assert_eq!(rec.authors[0].orcid.as_deref(), Some("0000-0002-1825-0097"));
        assert_eq!(rec.authors[0].country.as_deref(), Some("ID"));
        assert_eq!(rec.venue.as_deref(), Some("Jurnal Ekonomi"));
        assert_eq!(rec.citation_count, Some(12));
        assert_eq!(rec.funders, vec!["Kemendikbud".to_string()]);
        assert_eq!(rec.oa_locations[0].license.as_deref(), Some("cc-by"));
        assert_eq!(rec.r#abstract.as_deref(), Some("Kredit mikro"));
        assert_eq!(
            rec.source_ids.get("openalex").map(String::as_str),
            Some("W123")
        );
    }

    #[test]
    fn lists_and_groups_parse() {
        let v = json!({"results": [
            {"id": "https://openalex.org/W1", "title": "A", "type": "dissertation", "publication_year": 2020},
            {"id": "https://openalex.org/W2", "display_name": "B", "type": "preprint"}
        ]});
        let list = parse_work_list(&v, 5);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].kind, Kind::Thesis);
        assert_eq!(list[1].kind, Kind::Preprint);
        assert_eq!(list[1].title, "B");
        let g = parse_groups(
            &json!({"group_by": [{"key": "ID", "key_display_name": "Indonesia", "count": 42}]}),
        );
        assert_eq!(g, vec![("Indonesia".to_string(), 42)]);
    }

    #[test]
    fn type_filter_maps_kinds() {
        assert_eq!(
            type_filter(&[Kind::Article, Kind::Thesis]).as_deref(),
            Some("type:article|review|dissertation")
        );
        assert!(type_filter(&[]).is_none());
    }
}
