//! DOAJ (`doaj.org/api/search/articles/{query}` dan `/api/search/journals/{query}`). Artikel DOAJ
//! semuanya akses terbuka; jurnal DOAJ dipakai lencana F14 dan pemeriksa jurnal F15.

use crate::util::{i64_of, qs, s, strip_tags, TTL_METADATA, TTL_SEARCH};
use crate::{Caps, Ctx, Provider};
use async_trait::async_trait;
use cendekia_types::{
    AuthorMeta, Error, Ident, IdentKind, Kind, OaLocation, Provenance, Query, Record, Result,
};
use serde_json::Value;
use std::collections::BTreeMap;

/// Satu hasil pencarian DOAJ: `total` dan array `results` (tiap hasil berbentuk `{bibjson: ...}`).
pub fn results(v: &Value) -> Vec<Value> {
    v.get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn title_of(w: &Value) -> Option<String> {
    w.get("title")
        .and_then(|t| s(t, "full"))
        .or_else(|| s(w, "title"))
}

/// Mengubah satu artikel DOAJ menjadi `Record`.
pub fn parse_article(item: &Value, fetched_at: i64) -> Option<Record> {
    let w = item.get("bibjson").unwrap_or(item);
    let title = title_of(w)
        .map(|t| strip_tags(&t))
        .filter(|t| !t.is_empty())?;
    let id = s(item, "id").unwrap_or_default();
    let mut doi: Option<String> = None;
    let mut urls: Vec<String> = Vec::new();
    if let Some(idents) = w.get("identifier").and_then(Value::as_array) {
        for i in idents {
            let t = s(i, "type").unwrap_or_default().to_ascii_lowercase();
            let idv = s(i, "id").unwrap_or_default();
            if t == "doi" && !idv.is_empty() {
                doi = Some(crate::util::norm_doi(&idv));
            } else if t == "eissn" || t == "pissn" {
                // ISSN jurnal, bukan identitas artikel
            }
        }
    }
    if let Some(links) = w.get("link").and_then(Value::as_array) {
        for l in links {
            let t = s(l, "type").unwrap_or_default().to_ascii_lowercase();
            if let Some(u) = s(l, "url") {
                if u.starts_with("http") && (t == "fulltext" || t == "homepage" || urls.is_empty())
                {
                    if !urls.contains(&u) {
                        urls.push(u);
                    }
                }
            }
        }
    }
    if let Some(d) = &doi {
        urls.insert(0, format!("https://doi.org/{d}"));
    }
    if urls.is_empty() {
        return None;
    }
    let authors = w
        .get("author")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let name = s(a, "name")?;
                    let aff = a
                        .get("affiliation")
                        .and_then(Value::as_array)
                        .and_then(|af| af.first())
                        .and_then(|x| s(x, "name"));
                    Some(AuthorMeta {
                        name,
                        affiliation: aff,
                        ..Default::default()
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let year = s(w, "year").and_then(|y| y.trim().parse::<i32>().ok());
    let journal = w.get("journal").cloned().unwrap_or(Value::Null);
    let venue = s(&journal, "title");
    let subjects = w
        .get("subject")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| {
                    s(x, "term").or_else(|| x.as_object().and_then(|o| o.keys().next().cloned()))
                })
                .collect()
        })
        .unwrap_or_default();
    let abstract_text = s(w, "abstract").map(|a| strip_tags(&a));
    let license = w
        .get("journal")
        .and_then(|j| s(j, "license"))
        .and_then(|l| {
            if l.to_ascii_lowercase().starts_with("cc") || l.contains("creativecommons") {
                Some(l)
            } else {
                None
            }
        });
    let pdf = w.get("link").and_then(Value::as_array).and_then(|arr| {
        arr.iter()
            .find(|l| {
                s(l, "type")
                    .map(|t| t.eq_ignore_ascii_case("fulltext"))
                    .unwrap_or(false)
            })
            .and_then(|l| s(l, "url"))
    });
    let mut source_ids = BTreeMap::new();
    if !id.is_empty() {
        source_ids.insert("doaj".to_string(), id);
    }
    let id_internal = match &doi {
        Some(d) => format!("doi:{d}"),
        None => format!(
            "doaj:{}",
            source_ids.get("doaj").cloned().unwrap_or_default()
        ),
    };
    Some(Record {
        id_internal,
        kind: Kind::Article,
        title,
        authors,
        year,
        venue,
        doi,
        urls,
        r#abstract: abstract_text,
        lang: s(w, "language").or_else(|| {
            w.get("language")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .map(str::to_string)
        }),
        subjects,
        oa_status: Some("gold".into()),
        oa_locations: pdf
            .iter()
            .map(|u| OaLocation {
                url: u.clone(),
                version: Some("published".into()),
                license: license.clone(),
                host: Some("doaj".into()),
            })
            .collect(),
        license,
        source_ids,
        fetched_at,
        provenance: vec![Provenance {
            field: "all".into(),
            source: "doaj".into(),
            fetched_at,
        }],
        ..Default::default()
    })
}

/// Pencarian artikel DOAJ. Query ditaruh di segmen path (spasi sebagai `%20`).
pub async fn search_articles(ctx: &Ctx, q: &Query) -> Result<Vec<Record>> {
    let base = format!(
        "{}/api/search/articles/{}",
        ctx.endpoints.doaj,
        crate::util::enc(q.text.trim())
    );
    let page_size = q.page_size.clamp(1, 50).to_string();
    let page = q.page.max(1).to_string();
    let url = qs(&base, &[("pageSize", &page_size), ("page", &page)]);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_SEARCH, &[]).await? else {
        return Ok(Vec::new());
    };
    let fetched_at = cendekia_net::now_unix();
    let mut out: Vec<Record> = results(&v)
        .iter()
        .filter_map(|item| parse_article(item, fetched_at))
        .collect();
    if let Some(lang) = q.lang.as_ref().filter(|l| !l.trim().is_empty()) {
        let want = lang.to_ascii_lowercase();
        out.retain(|r| r.lang.as_deref().map(|l| l.to_ascii_lowercase()) == Some(want.clone()));
    }
    if let (Some(yf), Some(yt)) = (q.year_from, q.year_to) {
        out.retain(|r| r.year.map(|y| y >= yf && y <= yt).unwrap_or(true));
    }
    Ok(out)
}

/// Ringkasan jurnal DOAJ (F14/F15).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JournalInfo {
    pub title: String,
    pub issn: Vec<String>,
    pub publisher: Option<String>,
    pub url: Option<String>,
    pub in_doaj: bool,
    pub apc: Option<String>,
    pub license: Vec<String>,
    pub has_peer_review: Option<bool>,
}

/// Mencari jurnal DOAJ berdasarkan ISSN (query `issn:xxxx-xxxx`).
pub async fn search_journal_by_issn(ctx: &Ctx, issn: &str) -> Result<Option<JournalInfo>> {
    let clean = issn.replace('-', "");
    let query = format!(
        "issn:{}-{}",
        &clean[..clean.len().min(4)],
        clean.get(4..).unwrap_or("")
    );
    let url = format!(
        "{}/api/search/journals/{}",
        ctx.endpoints.doaj,
        crate::util::enc(&query)
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    Ok(results(&v).first().and_then(parse_journal))
}

/// Mencari jurnal DOAJ berdasarkan nama.
pub async fn search_journal_by_name(ctx: &Ctx, name: &str) -> Result<Option<JournalInfo>> {
    let url = format!(
        "{}/api/search/journals/{}",
        ctx.endpoints.doaj,
        crate::util::enc(&format!("bibjson.title:{}", name.trim()))
    );
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    Ok(results(&v).first().and_then(parse_journal))
}

/// Mendapatkan jumlah artikel di DOAJ untuk sebuah ISSN.
pub async fn article_count_for_issn(ctx: &Ctx, issn: &str) -> Result<Option<u64>> {
    let url = format!(
        "{}/api/search/articles/{}",
        ctx.endpoints.doaj,
        crate::util::enc(&format!("issn:{issn}"))
    );
    let url = qs(&url, &[("pageSize", "1")]);
    let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
        return Ok(None);
    };
    Ok(i64_of(&v, "total").map(|t| t.max(0) as u64))
}

pub fn parse_journal(item: &Value) -> Option<JournalInfo> {
    let b = item.get("bibjson").unwrap_or(item);
    let title = s(b, "title")?;
    let mut issn = Vec::new();
    if let Some(p) = s2_issn(b, "pissn") {
        issn.push(p);
    }
    if let Some(e) = s2_issn(b, "eissn") {
        issn.push(e);
    }
    let license: Vec<String> = b
        .get("license")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|l| s(l, "type").or_else(|| s(l, "url")))
                .collect()
        })
        .unwrap_or_default();
    Some(JournalInfo {
        title,
        issn,
        publisher: s(b, "publisher"),
        url: b
            .get("ref")
            .and_then(|r| s(r, "journal"))
            .or_else(|| s(b, "url")),
        in_doaj: true,
        apc: b.get("apc").and_then(|a| s(a, "has_apc")).map(|h| {
            if h == "true" || h == "1" {
                "berbayar"
            } else {
                "gratis"
            }
            .to_string()
        }),
        license,
        // Kriteria DOAJ mewajibkan peer review; keberadaan di DOAJ = indikator punya peer review.
        has_peer_review: Some(true),
    })
}

fn s2_issn(b: &Value, key: &str) -> Option<String> {
    b.get(key).and_then(|x| s(x, "id")).or_else(|| s(b, key))
}

/// Penyedia DOAJ.
pub struct DoajProvider;

#[async_trait]
impl Provider for DoajProvider {
    fn id(&self) -> &'static str {
        "doaj"
    }
    fn kinds(&self) -> &'static [Kind] {
        &[Kind::Article]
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
        search_articles(ctx, q).await
    }
    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>> {
        if let IdentKind::Internal = id.kind {
            if let Some(doaj_id) = id.value.trim().strip_prefix("doaj:") {
                let url = format!(
                    "{}/api/articles/{}",
                    ctx.endpoints.doaj,
                    crate::util::enc(doaj_id)
                );
                let Some(v) = crate::util::get_json(ctx, &url, TTL_METADATA, &[]).await? else {
                    return Ok(None);
                };
                return Ok(parse_article(&v, cendekia_net::now_unix()));
            }
        }
        Err(Error::Invalid("DOAJ lookup hanya untuk id DOAJ".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_doaj_article() {
        let v = json!({
            "total": 1,
            "results": [{
                "id": "abc123",
                "bibjson": {
                    "title": "Analisis <b>Kredit</b> Mikro",
                    "year": "2021",
                    "abstract": "<p>Ringkasan.</p>",
                    "language": ["id"],
                    "identifier": [{"type": "doi", "id": "10.1000/ABC"}],
                    "author": [{"name": "Siti Aminah", "affiliation": [{"name": "Unsyiah"}]}],
                    "journal": {"title": "Jurnal Ekonomi", "license": [{"type": "CC BY"}]},
                    "link": [{"type": "fulltext", "url": "https://jurnal.test/1.pdf"}],
                    "subject": [{"code": "HB", "term": "Economics"}]
                }
            }]
        });
        let r = parse_article(&results(&v)[0], 2).expect("record");
        assert_eq!(r.title, "Analisis Kredit Mikro");
        assert_eq!(r.doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(r.year, Some(2021));
        assert_eq!(r.venue.as_deref(), Some("Jurnal Ekonomi"));
        assert_eq!(r.oa_locations[0].url, "https://jurnal.test/1.pdf");
        assert_eq!(r.subjects, vec!["Economics".to_string()]);
        assert_eq!(r.lang.as_deref(), Some("id"));
    }

    #[test]
    fn parses_doaj_journal() {
        let item = json!({"id": "j1", "bibjson": {"title": "Jurnal Uji",
            "pissn": {"id": "0378-5955"}, "eissn": {"id": "2049-3630"},
            "publisher": "Universitas Uji",
            "license": [{"type": "CC BY", "url": "https://creativecommons.org/licenses/by/4.0/"}]}});
        let j = parse_journal(&item).expect("journal");
        assert_eq!(
            j.issn,
            vec!["0378-5955".to_string(), "2049-3630".to_string()]
        );
        assert!(j.in_doaj);
        assert_eq!(j.publisher.as_deref(), Some("Universitas Uji"));
    }
}
