//! `IntegrityApi::work_meta` dan `match_reference` (F41/F22/F31): metadata kerja lintas sumber
//! untuk DOI (OpenAlex + Crossref) dan pencocokan string referensi ke rekaman.

use cendekia_sources::util::{norm_doi, with_mailto};
use cendekia_sources::{crossref, openalex, Ctx};
use cendekia_types::{AuthorMeta, Error, Record, Result, WorkMeta};

/// Nama JSON jenis rekaman (mis. `article`, `book`).
pub fn kind_str(k: cendekia_types::Kind) -> &'static str {
    match k {
        cendekia_types::Kind::Article => "article",
        cendekia_types::Kind::Book => "book",
        cendekia_types::Kind::Dataset => "dataset",
        cendekia_types::Kind::Thesis => "thesis",
        cendekia_types::Kind::Gov => "gov",
        cendekia_types::Kind::Journal => "journal",
        cendekia_types::Kind::Preprint => "preprint",
        cendekia_types::Kind::Other => "other",
    }
}

/// Menyusun `WorkMeta` dari satu rekaman (`Record`) yang sudah digabung.
pub fn work_meta_from_record(rec: &Record) -> WorkMeta {
    let mut countries: Vec<String> = rec
        .authors
        .iter()
        .filter_map(|a| a.country.clone())
        .collect();
    countries.sort();
    countries.dedup();
    WorkMeta {
        doi: rec.doi.clone().unwrap_or_default(),
        title: Some(rec.title.clone()),
        year: rec.year,
        authors: rec.authors.clone(),
        countries,
        referenced_dois: Vec::new(),
        license: rec.license.clone(),
        funders: rec.funders.clone(),
        is_oa: rec.oa_status.as_deref().map(|s| s != "closed").or_else(|| {
            Some(!rec.oa_locations.is_empty()).filter(|_| !rec.oa_locations.is_empty())
        }),
        venue: rec.venue.clone(),
        kind: Some(kind_str(rec.kind).to_string()),
        lang: rec.lang.clone(),
    }
}

/// Melengkapi `WorkMeta` dari work OpenAlex mentah (countries, referenced_works, funders, OA).
pub fn enrich_meta_with_openalex(meta: &mut WorkMeta, w: &serde_json::Value) {
    if let Some(authorships) = w.get("authorships").and_then(|a| a.as_array()) {
        let mut authors = Vec::new();
        let mut countries: Vec<String> = Vec::new();
        for a in authorships {
            let auth = a.get("author").unwrap_or(&serde_json::Value::Null);
            let name = auth
                .get("display_name")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            let country = a
                .get("countries")
                .and_then(|c| c.as_array())
                .and_then(|c| c.first())
                .and_then(|x| x.as_str())
                .map(str::to_string);
            if let Some(c) = &country {
                if !countries.contains(c) {
                    countries.push(c.clone());
                }
            }
            authors.push(AuthorMeta {
                name,
                orcid: auth.get("orcid").and_then(|x| x.as_str()).map(|o| {
                    o.trim_end_matches('/')
                        .trim_start_matches("https://orcid.org/")
                        .to_string()
                }),
                affiliation: a
                    .get("institutions")
                    .and_then(|i| i.as_array())
                    .and_then(|i| i.first())
                    .and_then(|x| x.get("display_name"))
                    .and_then(|x| x.as_str())
                    .map(str::to_string),
                country,
            });
        }
        if !authors.is_empty() {
            meta.authors = authors;
        }
        if !countries.is_empty() {
            meta.countries = countries;
        }
    }
    meta.referenced_dois = openalex::referenced_ids(w);
    if let Some(funders) = w.get("grants").and_then(|g| g.as_array()) {
        for f in funders {
            if let Some(name) = f.get("funder_display_name").and_then(|x| x.as_str()) {
                if !meta.funders.iter().any(|x| x == name) {
                    meta.funders.push(name.to_string());
                }
            }
        }
    }
    if meta.is_oa.is_none() {
        meta.is_oa = w.pointer("/open_access/is_oa").and_then(|x| x.as_bool());
    }
}

/// Metadata kerja untuk daftar DOI: OpenAlex dulu (lengkap), lalu Crossref untuk DOI yang belum
/// ditemukan. Menjaga urutan sesuai masukan.
pub async fn work_meta_many(ctx: &Ctx, dois: &[String]) -> Result<Vec<WorkMeta>> {
    let mut out: Vec<WorkMeta> = Vec::new();
    for doi in dois {
        let d = norm_doi(doi);
        if d.is_empty() {
            continue;
        }
        if let Some(meta) = work_meta_one(ctx, &d).await {
            out.push(meta);
        }
    }
    Ok(out)
}

async fn work_meta_one(ctx: &Ctx, doi: &str) -> Option<WorkMeta> {
    // OpenAlex work (termasuk referenced_works, countries, grants).
    let url = with_mailto(
        cendekia_sources::util::qs(
            &format!("{}/works", ctx.endpoints.openalex),
            &[("filter", &format!("doi:{doi}")), ("per-page", "1")],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    let headers = cendekia_sources::util::key_for(ctx, cendekia_types::Service::OpenAlex)
        .map(|k| cendekia_sources::util::bearer(&k))
        .unwrap_or_default();
    let ttl = if headers.is_empty() {
        cendekia_sources::util::TTL_METADATA
    } else {
        None
    };
    if let Ok(Some(v)) = cendekia_sources::util::get_json(ctx, &url, ttl, &headers).await {
        if let Some(w) = v
            .get("results")
            .and_then(|r| r.as_array())
            .and_then(|a| a.first())
        {
            if let Some(rec) = openalex::parse_work(w, cendekia_net::now_unix()) {
                let mut meta = work_meta_from_record(&rec);
                meta.doi = doi.to_string();
                enrich_meta_with_openalex(&mut meta, w);
                return Some(meta);
            }
        }
    }
    // Crossref sebagai cadangan.
    if let Ok(Some(rec)) = crossref::get_work(ctx, doi).await {
        let mut meta = work_meta_from_record(&rec);
        meta.doi = doi.to_string();
        return Some(meta);
    }
    None
}

/// Skor kemiripan string sederhana (rasio token yang sama, 0..1) untuk peringkat kandidat.
pub fn token_similarity(a: &str, b: &str) -> f32 {
    let ta: Vec<String> = a
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 3)
        .map(str::to_string)
        .collect();
    let tb: Vec<String> = b
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 3)
        .map(str::to_string)
        .collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let common = ta.iter().filter(|t| tb.contains(t)).count();
    (2.0 * common as f32) / (ta.len() + tb.len()) as f32
}

/// Pencocokan string referensi (F41) ke rekaman: `query.bibliographic` Crossref lalu diurutkan
/// ulang dengan kemiripan token judul. Mengembalikan maksimal 5 kandidat dengan skor 0..1.
pub async fn match_reference(ctx: &Ctx, text: &str) -> Result<Vec<(Record, f32)>> {
    let t = text.trim();
    if t.len() < 8 {
        return Err(Error::Invalid("teks referensi terlalu pendek".into()));
    }
    let mut cands = crossref::match_bibliographic(ctx, t, 10).await?;
    for (rec, score) in cands.iter_mut() {
        let sim = token_similarity(t, &rec.title);
        let combined = (0.5 * sim + 0.5 * *score).clamp(0.0, 1.0);
        *score = (combined * 1000.0).round() / 1000.0;
    }
    cands.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.title.cmp(&b.0.title))
    });
    cands.truncate(5);
    Ok(cands)
}

/// Ekstrak DOI pertama dari teks referensi bila ada (jalan pintas tanpa jaringan).
pub fn doi_in_reference(text: &str) -> Option<String> {
    let idx = text.to_ascii_lowercase().find("10.")?;
    let rest = &text[idx..];
    let candidate: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != ',' && *c != ';' && *c != ')')
        .collect();
    let candidate = candidate.trim_end_matches('.');
    if candidate.contains('/') && candidate.len() >= 7 {
        Some(norm_doi(candidate))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Kind, Provenance};

    #[test]
    fn work_meta_from_record_maps_fields() {
        let rec = Record {
            id_internal: "doi:10.1/a".into(),
            kind: Kind::Article,
            title: "Judul Uji".into(),
            doi: Some("10.1/a".into()),
            year: Some(2021),
            authors: vec![
                AuthorMeta {
                    name: "Siti".into(),
                    country: Some("ID".into()),
                    ..Default::default()
                },
                AuthorMeta {
                    name: "Budi".into(),
                    country: Some("ID".into()),
                    ..Default::default()
                },
            ],
            license: Some("cc-by".into()),
            funders: vec!["Kemendikbud".into()],
            oa_status: Some("gold".into()),
            venue: Some("Jurnal Uji".into()),
            lang: Some("id".into()),
            fetched_at: 1,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "openalex".into(),
                fetched_at: 1,
            }],
            ..Default::default()
        };
        let m = work_meta_from_record(&rec);
        assert_eq!(m.doi, "10.1/a");
        assert_eq!(m.countries, vec!["ID".to_string()]);
        assert_eq!(m.is_oa, Some(true));
        assert_eq!(m.kind.as_deref(), Some("article"));
        assert_eq!(m.venue.as_deref(), Some("Jurnal Uji"));
    }

    #[test]
    fn enriches_meta_with_openalex_payload() {
        let w = serde_json::json!({
            "authorships": [
                {"author": {"display_name": "Siti Aminah", "orcid": "https://orcid.org/0000-0002-1825-0097"},
                 "institutions": [{"display_name": "Unsyiah"}], "countries": ["ID"]},
                {"author": {"display_name": "John Doe"}, "countries": ["US"]}
            ],
            "referenced_works": ["https://openalex.org/W11", "https://openalex.org/W22"],
            "grants": [{"funder_display_name": "BRIN"}],
            "open_access": {"is_oa": true}
        });
        let mut meta = WorkMeta {
            doi: "10.1/a".into(),
            ..Default::default()
        };
        enrich_meta_with_openalex(&mut meta, &w);
        assert_eq!(meta.countries, vec!["ID".to_string(), "US".to_string()]);
        assert_eq!(
            meta.authors[0].orcid.as_deref(),
            Some("0000-0002-1825-0097")
        );
        assert_eq!(
            meta.referenced_dois,
            vec!["W11".to_string(), "W22".to_string()]
        );
        assert_eq!(meta.funders, vec!["BRIN".to_string()]);
        assert_eq!(meta.is_oa, Some(true));
    }

    #[test]
    fn token_similarity_and_doi_extraction() {
        let sim = token_similarity(
            "Analisis Kredit Mikro di Aceh",
            "analisis kredit mikro aceh 2021",
        );
        assert!(sim > 0.7, "sim={sim}");
        assert_eq!(token_similarity("", "x"), 0.0);
        assert_eq!(
            doi_in_reference("Smith, J. (2020). Judul. doi:10.1000/ABC.123, hlm. 5").as_deref(),
            Some("10.1000/abc.123")
        );
        assert!(doi_in_reference("Smith, J. (2020). Judul tanpa doi.").is_none());
    }
}
