//! Europe PMC REST (`/search?format=json&resultType=core`): metadata + abstrak + grants;
//! teks lengkap JATS XML (`/{source}/{id}/fullTextXML`) untuk OA, `corresp`, Funding/COI (F17).

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result,
};
use serde_json::Value;
use std::collections::BTreeMap;

/// Mengubah satu hasil Europe PMC `resultType=core` menjadi `Record`.
pub fn parse_result(r: &Value, fetched_at: i64) -> Option<Record> {
    let title = s(r, "title")?.trim_end_matches('.').to_string();
    let source = s(r, "source").unwrap_or_else(|| "MED".into());
    let id = s(r, "id").unwrap_or_default();
    let pmcid = s(r, "pmcid");
    let doi = s(r, "doi").map(|d| crate::util::norm_doi(&d));
    let mut authors = Vec::new();
    if let Some(list) = r
        .get("authorList")
        .and_then(|a| a.get("author"))
        .and_then(Value::as_array)
    {
        for a in list {
            let name = s(a, "fullName")
                .or_else(|| s(a, "collectiveName"))
                .or_else(|| {
                    s(a, "firstName")
                        .zip(s(a, "lastName"))
                        .map(|(f, l)| format!("{f} {l}"))
                })
                .or_else(|| s(a, "lastName"));
            let Some(name) = name else { continue };
            let aff = a
                .get("authorAffiliationDetailsList")
                .and_then(|d| d.get("authorAffiliation"))
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(|x| s(x, "affiliation"));
            // `authorId` berisi ORCID hanya bila berbentuk URL orcid.org.
            let orcid = s(a, "authorId").and_then(|v| {
                v.strip_prefix("https://orcid.org/")
                    .or_else(|| v.strip_prefix("http://orcid.org/"))
                    .map(str::to_string)
            });
            authors.push(AuthorMeta {
                name,
                orcid,
                affiliation: aff,
                country: None,
            });
        }
    }
    let year = i64_of(r, "pubYear").map(|y| y as i32);
    let venue = s(r, "journalTitle").or_else(|| {
        r.get("journalInfo")
            .and_then(|j| j.get("journal"))
            .and_then(|j| s(j, "title"))
    });
    let is_open_access = s(r, "isOpenAccess").map(|v| v.eq_ignore_ascii_case("Y"));
    let mut urls = Vec::new();
    if let Some(d) = &doi {
        urls.push(format!("https://doi.org/{d}"));
    }
    if !id.is_empty() {
        urls.push(format!("https://europepmc.org/article/{source}/{id}"));
    }
    let mut oa_locations = Vec::new();
    if is_open_access == Some(true) {
        let url = if let Some(pmcid) = &pmcid {
            format!("https://europepmc.org/articles/{pmcid}")
        } else {
            format!("https://europepmc.org/article/{source}/{id}")
        };
        oa_locations.push(OaLocation {
            url: url.clone(),
            version: Some("published".into()),
            license: s(r, "license"),
            host: Some("europepmc".into()),
        });
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    let funders: Vec<String> = r
        .get("grantsList")
        .and_then(|g| g.get("grant"))
        .and_then(Value::as_array)
        .map(|arr| {
            let mut names: Vec<String> = arr.iter().filter_map(|g| s(g, "agency")).collect();
            names.sort();
            names.dedup();
            names
        })
        .unwrap_or_default();
    let subjects: Vec<String> = r
        .get("keywordList")
        .and_then(|k| k.get("keyword"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut source_ids = BTreeMap::new();
    if !id.is_empty() {
        source_ids.insert(format!("europepmc:{}", source.to_lowercase()), id.clone());
    }
    if let Some(pmcid) = &pmcid {
        source_ids.insert("pmcid".to_string(), pmcid.clone());
    }
    let id_internal = match &doi {
        Some(d) => format!("doi:{d}"),
        None => format!("europepmc:{}:{}", source.to_lowercase(), id),
    };
    let mut record = Record {
        id_internal,
        kind: Kind::Article,
        title,
        authors,
        year,
        date: s(r, "firstPublicationDate"),
        venue,
        doi,
        urls,
        r#abstract: s(r, "abstractText").map(|a| strip_tags(&a)),
        lang: s(r, "language"),
        subjects,
        citation_count: i64_of(r, "citedByCount").map(|c| c.max(0) as u64),
        oa_status: if is_open_access == Some(true) {
            Some("green".into())
        } else {
            None
        },
        oa_locations,
        license: s(r, "license"),
        funders,
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "europepmc".into(),
            fetched_at,
        }],
        ..Default::default()
    };
    if let Some(pmcid) = record.source_ids.get("pmcid").cloned() {
        record.provenance.push(Provenance {
            field: "fulltext".into(),
            source: format!("pmc:{pmcid}"),
            fetched_at,
        });
    }
    Some(record)
}

/// Mengurai respons `/search`.
pub fn parse_search(v: &Value, fetched_at: i64) -> Vec<Record> {
    v.get("resultList")
        .and_then(|l| l.get("result"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|r| parse_result(r, fetched_at))
                .collect()
        })
        .unwrap_or_default()
}

/// Pencarian Europe PMC.
pub async fn search(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!("{}/search", ctx.endpoints.europepmc);
    let page_size = q.page_size.clamp(1, 50).to_string();
    let page = q.page.max(1).to_string();
    let mut params: Vec<(&str, String)> = vec![
        ("query", q.text.trim().to_string()),
        ("format", "json".into()),
        ("resultType", "core".into()),
        ("pageSize", page_size),
        ("page", page),
    ];
    let mut query = q.text.trim().to_string();
    if let Some(lang) = q.lang.as_ref().filter(|l| !l.trim().is_empty()) {
        query.push_str(&format!(
            " AND LANG:\"{}\"",
            lang.trim().to_ascii_lowercase()
        ));
    }
    if q.oa_only {
        query.push_str(" AND OPEN_ACCESS:y");
    }
    if let (Some(a), Some(b)) = (q.year_from, q.year_to) {
        query.push_str(&format!(" AND (PUB_YEAR:[{a} TO {b}])"));
    } else if let Some(a) = q.year_from {
        query.push_str(&format!(" AND (PUB_YEAR:[{a} TO 3000])"));
    } else if let Some(b) = q.year_to {
        query.push_str(&format!(" AND (PUB_YEAR:[1000 TO {b}])"));
    }
    params[0].1 = query;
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

/// Mengambil teks lengkap JATS XML untuk rekaman OA. `source`/`id` dari `source_ids`
/// (`europepmc:pmc` → `PMC` + `pmcid`).
pub async fn fulltext_xml(ctx: &Ctx, rec: &Record) -> Result<Option<String>> {
    let pmcid = rec.source_ids.get("pmcid").cloned().or_else(|| {
        rec.source_ids
            .iter()
            .find(|(k, _)| k.ends_with(":pmc"))
            .map(|(_, v)| v.clone())
    });
    let Some(pmcid) = pmcid else {
        return Ok(None);
    };
    let url = format!(
        "{}/{}/fullTextXML",
        ctx.endpoints.europepmc,
        crate::util::enc(&pmcid)
    );
    match crate::util::fetch(ctx, &url, TTL_METADATA, &[]).await {
        Ok(f) if f.status == 200 => Ok(Some(f.body)),
        _ => Ok(None),
    }
}

/// Penyedia Europe PMC.
pub struct EuropePmcProvider;

#[async_trait]
impl Provider for EuropePmcProvider {
    fn id(&self) -> &'static str {
        "europepmc"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Article, Kind::Preprint]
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
    async fn lookup(&self, ident: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        let query = match ident.kind {
            IdentKind::Doi => format!("DOI:\"{}\"", crate::util::norm_doi(&ident.value)),
            IdentKind::Pmid => format!("EXT_ID:{}", ident.value.trim()),
            IdentKind::Internal => {
                let v = ident.value.trim();
                if let Some(d) = v.strip_prefix("doi:") {
                    format!("DOI:\"{}\"", crate::util::norm_doi(d))
                } else if let Some(rest) = v.strip_prefix("europepmc:") {
                    if let Some((src, id)) = rest.split_once(':') {
                        format!("SRC:{} AND EXT_ID:{}", src.to_uppercase(), id)
                    } else {
                        return Ok(None);
                    }
                } else {
                    return Ok(None);
                }
            }
            _ => return Ok(None),
        };
        let url = qs(
            &format!("{}/search", ctx.endpoints.europepmc),
            &[
                ("query", &query),
                ("format", "json"),
                ("resultType", "core"),
                ("pageSize", "1"),
            ],
        );
        let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
            return Ok(None);
        };
        Ok(parse_search(&v, cendekia_net::now_unix())
            .into_iter()
            .next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_europepmc_core_result() {
        let v = json!({"resultList": {"result": [{
            "source": "MED", "id": "12345", "pmcid": "PMC999", "doi": "10.1000/ABC",
            "title": "Kredit Mikro.", "pubYear": "2020", "journalTitle": "J Ekonomi",
            "isOpenAccess": "Y", "license": "cc by",
            "abstractText": "<h4>Latar</h4><p>Ringkasan.</p>",
            "authorList": {"author": [{"fullName": "Siti Aminah", "authorAffiliationDetailsList": {"authorAffiliation": [{"affiliation": "Unsyiah"}]}}]},
            "grantsList": {"grant": [{"agency": "Kemendikbud"}]},
            "keywordList": {"keyword": ["microfinance"]},
            "citedByCount": 5,
            "language": "eng"
        }]}});
        let recs = parse_search(&v, 7);
        assert_eq!(recs.len(), 1);
        let r = &recs[0];
        assert_eq!(r.doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(r.title, "Kredit Mikro");
        assert_eq!(r.authors[0].affiliation.as_deref(), Some("Unsyiah"));
        assert_eq!(r.funders, vec!["Kemendikbud".to_string()]);
        assert_eq!(
            r.oa_locations[0].url,
            "https://europepmc.org/articles/PMC999"
        );
        assert_eq!(
            r.source_ids.get("pmcid").map(String::as_str),
            Some("PMC999")
        );
        assert_eq!(
            r.source_ids.get("europepmc:med").map(String::as_str),
            Some("12345")
        );
        assert!(r.r#abstract.as_deref().unwrap().contains("Ringkasan."));
    }
}
