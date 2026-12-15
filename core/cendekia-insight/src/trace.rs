//! Jejak dataset dan instrumen (F31):
//! - Untuk satu dataset (DOI): siapa yang memakai/mengutipnya — `relatedIdentifiers` DataCite +
//!   karya pengutip OpenAlex (`filter=cites` tidak berlaku untuk dataset; pakai pencarian DOI
//!   dataset di teks/abstrak via OpenAlex `search` + `referenced_works` tidak tersedia untuk
//!   dataset, sehingga dipakai pencarian eksplisit DOI + DataCite related).
//! - Untuk instrumen/kuesioner/skala: pencarian prasetel (validation, adaptation, Indonesian
//!   version, kuesioner, skala, uji validitas) di Zenodo/OSF/Dataverse/Crossref/OpenAlex.

use cendekia_sources::{crossref, datacite, openalex, osf, util, zenodo, Ctx};
use cendekia_types::{Error, Record, Result};
use serde::{Deserialize, Serialize};

/// Kata kunci prasetel untuk pencarian instrumen.
pub const INSTRUMENT_TERMS: &[&str] = &[
    "validation",
    "adaptation",
    "Indonesian version",
    "kuesioner",
    "skala",
    "uji validitas",
];

/// Parameter prasetel untuk F31. `preset` adalah salah satu dari ["validasi", "adaptasi", "versi-indonesia", "semua"].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstrumentQuery {
    pub name: String,
    pub language: Option<String>,
    pub preset: String,
}

impl InstrumentQuery {
    pub fn terms(&self) -> Vec<String> {
        let n = self.name.trim();
        let base = n.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
        let mut out = Vec::new();
        let add = |v: &mut Vec<String>, s: String| {
            let s = s.trim().to_string();
            if !s.is_empty() && !v.contains(&s) {
                v.push(s);
            }
        };
        match self.preset.as_str() {
            "validasi" => {
                add(&mut out, format!("{base} validation"));
                add(&mut out, format!("{base} uji validitas"));
                add(&mut out, format!("{base} validity"));
            }
            "adaptasi" => {
                add(&mut out, format!("{base} adaptation"));
                add(&mut out, format!("{base} cross-cultural adaptation"));
            }
            "versi-indonesia" => {
                add(&mut out, format!("{base} Indonesian version"));
                add(&mut out, format!("{base} versi Indonesia"));
            }
            _ => {
                add(&mut out, format!("{base} validation Indonesian version"));
                add(&mut out, format!("{base} kuesioner skala"));
                add(&mut out, format!("{base} adaptation validity"));
            }
        }
        if let Some(lang) = &self.language {
            let l = lang.trim();
            if !l.is_empty()
                && l.to_ascii_lowercase() != "indonesia"
                && l.to_ascii_lowercase() != "id"
            {
                add(&mut out, format!("{base} {l} version"));
            }
        }
        out
    }
}

/// Satu pihak yang memakai/mengutip dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetUser {
    pub title: String,
    pub doi: Option<String>,
    pub year: Option<i32>,
    pub url: Option<String>,
    /// `datacite-related`, `openalex-citing`, atau `crossref-citing`.
    pub relation: String,
    pub authors: Vec<String>,
}

/// Laporan jejak dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetTrace {
    pub doi: String,
    pub record: Option<Record>,
    pub related: Vec<DatasetUser>,
    pub citing: Vec<DatasetUser>,
    pub note: String,
}

/// Hasil pencarian instrumen per penyedia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstrumentHit {
    pub title: String,
    pub year: Option<i32>,
    pub doi: Option<String>,
    pub url: Option<String>,
    pub venue: Option<String>,
    pub source: String,
    pub is_indonesian: bool,
}

/// Laporan pencarian instrumen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstrumentReport {
    pub queries: Vec<String>,
    pub hits: Vec<InstrumentHit>,
    pub note: String,
}

fn is_indonesian_text(t: &str) -> bool {
    let low = t.to_ascii_lowercase();
    [
        "indonesian",
        "indonesia",
        "bahasa indonesia",
        "versi indonesia",
        "kuesioner",
        "skala",
    ]
    .iter()
    .any(|k| low.contains(k))
}

/// Jejak dataset dari DataCite relatedIdentifiers + sitasi OpenAlex/Crossref.
pub async fn dataset_trace(ctx: &Ctx, doi: &str) -> Result<DatasetTrace> {
    let d = util::norm_doi(doi);
    if d.is_empty() || !d.starts_with("10.") {
        return Err(Error::Invalid("DOI dataset tidak valid".into()));
    }
    // 1. Record dataset (Zenodo → DataCite → Crossref/OpenAlex sebagai cadangan).
    let mut record: Option<Record> = None;
    if let Ok(Some(r)) = datacite::get_doi(ctx, &d).await {
        record = Some(r);
    }
    if record.is_none() {
        if let Ok(Some(r)) = zenodo::get_record(ctx, &d).await {
            record = Some(r);
        }
    }
    if record.is_none() {
        if let Ok(Some(r)) = openalex::get_work(ctx, &d).await {
            record = Some(r);
        }
    }
    if record.is_none() {
        return Err(Error::Unavailable(format!("dataset {d} tidak ditemukan")));
    }
    let record = record.unwrap();

    // 2. relatedIdentifiers dari DataCite (disebut "dipakai oleh" bila relasi is-related/cites).
    let mut related: Vec<DatasetUser> = Vec::new();
    let related_dois: Vec<String> = record
        .source_ids
        .get("datacite_related")
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for rd in related_dois.iter().take(20) {
        let mut title = rd.clone();
        let mut year = None;
        let mut authors = Vec::new();
        let mut url = None;
        if let Ok(Some(r)) = openalex::get_work(ctx, rd).await {
            title = r.title.clone();
            year = r.year;
            authors = r.authors.iter().take(3).map(|a| a.name.clone()).collect();
            url = r.urls.first().cloned();
        } else if let Ok(Some(r)) = crossref::get_work(ctx, rd).await {
            title = r.title.clone();
            year = r.year;
            authors = r.authors.iter().take(3).map(|a| a.name.clone()).collect();
            url = r.urls.first().cloned();
        }
        related.push(DatasetUser {
            title,
            doi: Some(rd.clone()),
            year,
            url,
            relation: "datacite-related".into(),
            authors,
        });
    }
    if related.is_empty() {
        // Coba ambil record DataCite mentah untuk relatedIdentifiers yang tidak tersimpan di
        // `source_ids`.
        if let Ok(Some(v)) = fetch_datacite_raw(ctx, &d).await {
            for rd in datacite::related_dois(v.pointer("/data/attributes").unwrap_or(&v)) {
                if rd == d
                    || related
                        .iter()
                        .any(|u| u.doi.as_deref() == Some(rd.as_str()))
                {
                    continue;
                }
                related.push(DatasetUser {
                    title: rd.clone(),
                    doi: Some(rd.clone()),
                    year: None,
                    url: Some(format!("https://doi.org/{rd}")),
                    relation: "datacite-related".into(),
                    authors: Vec::new(),
                });
                if related.len() >= 20 {
                    break;
                }
            }
        }
    }

    // 3. Sitasi OpenAlex: work yang teks/abstraknya menyebut DOI dataset ini.
    let mut citing: Vec<DatasetUser> = Vec::new();
    let base = format!("{}/works", ctx.endpoints.openalex);
    let url = util::with_mailto(
        util::qs(
            &base,
            &[
                ("search", &d),
                ("per-page", "25"),
                ("sort", "cited_by_count:desc"),
            ],
        ),
        ctx.settings.polite_email().as_deref(),
    );
    if let Ok(Some(v)) = util::get_json(ctx, &url, util::TTL_CITATIONS, &[]).await {
        for r in openalex::parse_work_list(&v, cendekia_net::now_unix()) {
            if r.doi.as_deref() == Some(d.as_str()) {
                continue;
            }
            citing.push(DatasetUser {
                title: r.title.clone(),
                doi: r.doi.clone(),
                year: r.year,
                url: r.urls.first().cloned(),
                relation: "openalex-citing".into(),
                authors: r.authors.iter().take(3).map(|a| a.name.clone()).collect(),
            });
            if citing.len() >= 25 {
                break;
            }
        }
    }

    Ok(DatasetTrace {
        doi: d,
        record: Some(record),
        related,
        citing,
        note: "Sitasi dataset berasal dari pencarian teks OpenAlex (DOI disebut di judul/abstrak) dan relatedIdentifiers DataCite; cakupan sitasi dataset selalu lebih rendah dari sitasi artikel karena praktik pengutipan yang tidak seragam.".into(),
    })
}

async fn fetch_datacite_raw(ctx: &Ctx, doi: &str) -> Result<Option<serde_json::Value>> {
    let url = format!("{}/dois/{}", ctx.endpoints.datacite, util::enc(doi));
    util::get_json(ctx, &url, util::TTL_METADATA, &[]).await
}

/// Pencarian instrumen prasetel di Zenodo, OSF, Dataverse (lewat OSF nodes), Crossref, OpenAlex.
pub async fn instrument_search(ctx: &Ctx, q: &InstrumentQuery) -> Result<InstrumentReport> {
    if q.name.trim().len() < 3 {
        return Err(Error::Invalid("nama instrumen terlalu pendek".into()));
    }
    let queries = q.terms();
    let mut hits: Vec<InstrumentHit> = Vec::new();
    for term in &queries {
        let t = term.as_str();
        // Zenodo (dataset/instrumen)
        if let Ok(items) = zenodo::find_indicators(ctx, std::slice::from_ref(&term.clone())).await {
            for c in items.into_iter().take(5) {
                if let Ok(Some(rec)) = zenodo::get_record(ctx, &c.id).await {
                    let hit = InstrumentHit {
                        is_indonesian: is_indonesian_text(&format!(
                            "{} {}",
                            rec.title,
                            rec.subjects.join(" ")
                        )),
                        title: rec.title.clone(),
                        year: rec.year,
                        doi: rec.doi.clone(),
                        url: rec.urls.first().cloned(),
                        venue: Some("Zenodo".into()),
                        source: "zenodo".into(),
                    };
                    hits.push(hit);
                }
            }
        }
        // OSF
        if let Ok(items) = osf::search_nodes(ctx, t, 5).await {
            for rec in items.into_iter().take(5) {
                hits.push(InstrumentHit {
                    is_indonesian: is_indonesian_text(&rec.title),
                    title: rec.title.clone(),
                    year: rec.year,
                    doi: rec.doi.clone(),
                    url: rec.urls.first().cloned(),
                    venue: Some("OSF".into()),
                    source: "osf".into(),
                });
            }
        }
        // Crossref (artikel validasi/adaptasi)
        let qq = cendekia_types::Query {
            text: t.to_string(),
            kinds: vec![cendekia_types::Kind::Article],
            page_size: 5,
            ..Default::default()
        };
        if let Ok(items) = crossref::search_works(ctx, &qq).await {
            for rec in items.into_iter().take(5) {
                hits.push(InstrumentHit {
                    is_indonesian: is_indonesian_text(&rec.title),
                    title: rec.title.clone(),
                    year: rec.year,
                    doi: rec.doi.clone(),
                    url: rec.urls.first().cloned(),
                    venue: rec.venue.clone(),
                    source: "crossref".into(),
                });
            }
        }
        // OpenAlex
        let oq = cendekia_types::Query {
            text: t.to_string(),
            kinds: vec![cendekia_types::Kind::Article, cendekia_types::Kind::Book],
            page_size: 5,
            ..Default::default()
        };
        if let Ok(items) = openalex::search_works(ctx, &oq).await {
            for rec in items.into_iter().take(5) {
                hits.push(InstrumentHit {
                    is_indonesian: is_indonesian_text(&rec.title),
                    title: rec.title.clone(),
                    year: rec.year,
                    doi: rec.doi.clone(),
                    url: rec.urls.first().cloned(),
                    venue: rec.venue.clone(),
                    source: "openalex".into(),
                });
            }
        }
    }
    // Dedup berdasarkan DOI atau judul lipat, urutkan versi Indonesia dulu lalu tahun terbaru.
    let mut seen: Vec<String> = Vec::new();
    hits.retain(|h| {
        let key = h
            .doi
            .clone()
            .unwrap_or_else(|| h.title.to_ascii_lowercase().replace(' ', ""));
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    hits.sort_by(|a, b| {
        b.is_indonesian
            .cmp(&a.is_indonesian)
            .then_with(|| b.year.cmp(&a.year))
            .then_with(|| a.title.cmp(&b.title))
    });
    hits.truncate(30);
    Ok(InstrumentReport {
        queries,
        hits,
        note: "Hasil gabungan dari Zenodo, OSF, Crossref, dan OpenAlex. Tanda \"versi Indonesia\" didasarkan pada kata kunci judul/subjek; periksa lisensi dan izin adaptasi instrumen sebelum dipakai.".into(),
    })
}

/// Jumlah hit yang ditandai versi Indonesia.
pub fn indonesian_count(r: &InstrumentReport) -> usize {
    r.hits.iter().filter(|h| h.is_indonesian).count()
}

/// Semua userId (bukan) — kumpulan sumber yang dicari.
pub const SOURCES_SEARCHED: &[&str] = &["zenodo", "osf", "crossref", "openalex"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instrument_terms_follow_preset_and_language() {
        let q = InstrumentQuery {
            name: "Motivasi Belajar".into(),
            language: Some("Indonesia".into()),
            preset: "validasi".into(),
        };
        let t = q.terms();
        assert!(t.iter().any(|x| x.contains("validation")));
        assert!(t.iter().any(|x| x.contains("uji validitas")));
        assert!(!t.iter().any(|x| x.contains("Indonesian version")));
        let q2 = InstrumentQuery {
            name: "Skala Stres".into(),
            language: Some("Indonesia".into()),
            preset: "versi-indonesia".into(),
        };
        assert!(q2
            .terms()
            .iter()
            .any(|x| x == "Skala Stres Indonesian version"));
        let q3 = InstrumentQuery {
            name: "Skala Stres".into(),
            language: None,
            preset: "semua".into(),
        };
        assert!(!q3.terms().is_empty());
        assert!(q3.terms()[0].contains("Skala Stres"));
    }

    #[test]
    fn indonesian_detection_and_count() {
        assert!(is_indonesian_text("The Indonesian Version of the Scale"));
        assert!(is_indonesian_text("Kuesioner motivasi"));
        assert!(!is_indonesian_text("Motivation scale validation"));
        let r = InstrumentReport {
            queries: vec!["x".into()],
            hits: vec![
                InstrumentHit {
                    title: "A (Indonesian version)".into(),
                    year: Some(2022),
                    doi: None,
                    url: None,
                    venue: None,
                    source: "crossref".into(),
                    is_indonesian: true,
                },
                InstrumentHit {
                    title: "B".into(),
                    year: Some(2020),
                    doi: None,
                    url: None,
                    venue: None,
                    source: "openalex".into(),
                    is_indonesian: false,
                },
            ],
            note: String::new(),
        };
        assert_eq!(indonesian_count(&r), 1);
        assert_eq!(SOURCES_SEARCHED.len(), 4);
    }

    #[test]
    fn dataset_trace_rejects_bad_doi() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let http = std::sync::Arc::new(
                cendekia_net::HttpClient::new(
                    cendekia_net::NetConfig::new("Cendekia/test".into()),
                    None,
                )
                .unwrap(),
            );
            let ctx = cendekia_sources::Ctx::new(
                http,
                None,
                std::sync::Arc::new(cendekia_sources::MemorySettings::default()),
            );
            assert!(dataset_trace(&ctx, "bukan-doi").await.is_err());
            assert!(dataset_trace(&ctx, "").await.is_err());
        });
    }
}
