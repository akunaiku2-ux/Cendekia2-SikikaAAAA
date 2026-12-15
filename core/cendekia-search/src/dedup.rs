//! Deduplikasi lintas sumber (F07).
//!
//! Aturan pengelompokan:
//! 1. Kunci kuat: DOI (huruf kecil), ISBN-13 (ISBN-10 dikonversi), arXiv (tanpa versi), PMID
//!    dari `source_ids` (`arxiv`, `pmid`, `pmcid` tidak dipakai sebagai kunci lemah), lalu `id_internal`.
//! 2. Dua rekaman yang memiliki kunci kuat **berbeda** tidak pernah digabung (kecuali DOI sama
//!    setelah normalisasi).
//! 3. Kunci lemah: `fold_title` (NFKC, lowercase, alfanumerik) — dua judul dengan kemiripan
//!    Jaro-Winkler ≥ 0,94 dan tahun yang kompatibel (salah satu kosong atau selisih ≤ 1)
//!    digabung, asalkan tidak ada konflik kunci kuat.
//! 4. Penggabungan memakai prioritas sumber; daftar (penulis, URL, lokasi OA, subjek, funder,
//!    `source_ids`, provenance) disatukan; abstrak terpanjang dipilih; `citation_count` maksimum.

use crate::ident;
use crate::normalize;
use cendekia_types::{AuthorMeta, OaLocation, Provenance, Record};
use std::collections::BTreeMap;

/// Ambang Jaro-Winkler untuk kunci lemah judul (dokumen 4.3).
pub const WEAK_TITLE_THRESHOLD: f64 = 0.94;

/// Prioritas sumber untuk pemilihan metadata utama (indeks lebih kecil = lebih diutamakan).
pub const SOURCE_PRIORITY: &[&str] = &[
    "crossref",
    "openalex",
    "europepmc",
    "doaj",
    "semantic_scholar",
    "core",
    "arxiv",
    "openreview",
    "openlibrary",
    "doab",
    "archive_org",
    "gutenberg",
    "google_books",
    "zenodo",
    "datacite",
    "dataverse",
    "osf",
    "ckan",
    "oai",
];

/// Peringkat prioritas sebuah kunci sumber.
pub fn source_priority(source: &str) -> usize {
    SOURCE_PRIORITY
        .iter()
        .position(|s| *s == source)
        .unwrap_or(SOURCE_PRIORITY.len())
}

/// Kunci kuat sebuah `Record`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StrongKey {
    Doi(String),
    Isbn13(String),
    Arxiv(String),
    Pmid(String),
    Internal(String),
}

impl StrongKey {
    pub fn label(&self) -> String {
        match self {
            StrongKey::Doi(v) => format!("doi:{v}"),
            StrongKey::Isbn13(v) => format!("isbn13:{v}"),
            StrongKey::Arxiv(v) => format!("arxiv:{v}"),
            StrongKey::Pmid(v) => format!("pmid:{v}"),
            StrongKey::Internal(v) => format!("id:{v}"),
        }
    }
}

/// Semua kunci kuat sebuah `Record` (untuk deteksi konflik antar-rekaman).
pub fn strong_keys(rec: &Record) -> Vec<StrongKey> {
    let mut keys: Vec<StrongKey> = Vec::new();
    if let Some(doi) = &rec.doi {
        let d = crate::ident::strip_version(doi).trim().to_ascii_lowercase();
        let d = d
            .trim_start_matches("https://doi.org/")
            .trim_start_matches("http://doi.org/")
            .trim_start_matches("doi:")
            .to_string();
        if !d.is_empty() {
            keys.push(StrongKey::Doi(d));
        }
    }
    for isbn in &rec.isbn {
        if let Some(n) = ident::norm_isbn(isbn) {
            keys.push(StrongKey::Isbn13(n));
        }
    }
    if let Some(a) = rec.source_ids.get("arxiv") {
        let v = ident::strip_version(a.trim().trim_start_matches("arXiv:")).to_string();
        if !v.is_empty() {
            keys.push(StrongKey::Arxiv(v.to_ascii_lowercase()));
        }
    }
    for k in ["pmid"] {
        if let Some(p) = rec.source_ids.get(k) {
            let v = p.trim().to_string();
            if !v.is_empty() {
                keys.push(StrongKey::Pmid(v));
            }
        }
    }
    if !rec.id_internal.is_empty() {
        keys.push(StrongKey::Internal(rec.id_internal.clone()));
    }
    keys
}

/// Apakah dua himpunan kunci kuat saling bertentangan (ada pasangan kunci sejenis yang berbeda).
pub fn conflicts(a: &[StrongKey], b: &[StrongKey]) -> bool {
    for ka in a {
        for kb in b {
            match (ka, kb) {
                (StrongKey::Doi(x), StrongKey::Doi(y)) if x != y => return true,
                (StrongKey::Isbn13(x), StrongKey::Isbn13(y)) if x != y => return true,
                (StrongKey::Arxiv(x), StrongKey::Arxiv(y)) if x != y => return true,
                (StrongKey::Pmid(x), StrongKey::Pmid(y)) if x != y => return true,
                _ => {}
            }
        }
    }
    false
}

/// Judul terlipat untuk kunci lemah.
pub fn weak_title(rec: &Record) -> String {
    normalize::fold_title(&rec.title)
}

fn years_compatible(a: Option<i32>, b: Option<i32>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => (x - y).abs() <= 1,
        _ => true,
    }
}

/// Satu kelompok duplikat sebelum digabung.
#[derive(Debug, Clone)]
pub struct Cluster {
    pub members: Vec<Record>,
    pub keys: Vec<StrongKey>,
    pub weak: Vec<String>,
    pub years: Vec<Option<i32>>,
}

impl Cluster {
    fn new(rec: Record) -> Self {
        let keys = strong_keys(&rec);
        let weak = weak_title(&rec);
        let years = vec![rec.year];
        Self {
            members: vec![rec],
            keys,
            weak: vec![weak],
            years,
        }
    }

    fn can_join(&self, rec: &Record, rec_keys: &[StrongKey]) -> bool {
        if conflicts(&self.keys, rec_keys) {
            return false;
        }
        // Kunci kuat yang sama → langsung gabung.
        let shared = self
            .keys
            .iter()
            .any(|k| rec_keys.contains(k) && !matches!(k, StrongKey::Internal(_)));
        if shared {
            return true;
        }
        // id_internal sama (kunci internal) juga dianggap sama.
        if self
            .keys
            .iter()
            .any(|k| rec_keys.contains(k) && matches!(k, StrongKey::Internal(_)))
        {
            return true;
        }
        // Kunci lemah judul.
        let tw = weak_title(rec);
        if tw.is_empty() {
            return false;
        }
        for (i, w) in self.weak.iter().enumerate() {
            if w.is_empty() {
                continue;
            }
            if ident::jaro_winkler(w, &tw) >= WEAK_TITLE_THRESHOLD {
                let compatible = self
                    .years
                    .get(i)
                    .copied()
                    .flatten()
                    .map(|y| years_compatible(Some(y), rec.year))
                    .unwrap_or(true);
                if compatible {
                    return true;
                }
            }
        }
        false
    }

    fn add(&mut self, rec: Record) {
        for k in strong_keys(&rec) {
            if !self.keys.contains(&k) {
                self.keys.push(k);
            }
        }
        let w = weak_title(&rec);
        self.weak.push(w);
        self.years.push(rec.year);
        self.members.push(rec);
    }
}

/// Mengelompokkan rekaman menjadi klaster duplikat. Urutan klaster mengikuti kemunculan pertama.
pub fn cluster(records: Vec<Record>) -> Vec<Cluster> {
    let mut clusters: Vec<Cluster> = Vec::new();
    for rec in records {
        let rec_keys = strong_keys(&rec);
        let mut placed = false;
        for c in clusters.iter_mut() {
            if c.can_join(&rec, &rec_keys) {
                c.add(rec.clone());
                placed = true;
                break;
            }
        }
        if !placed {
            clusters.push(Cluster::new(rec));
        }
    }
    clusters
}

/// Menggabungkan satu klaster menjadi satu `Record` representatif.
pub fn merge_cluster(cluster: &Cluster) -> Record {
    let mut members = cluster.members.clone();
    members.sort_by_key(|r| {
        let best_source = r
            .source_ids
            .keys()
            .map(|s| source_priority(s))
            .min()
            .unwrap_or(SOURCE_PRIORITY.len());
        best_source
    });
    // Sumber utama = sumber dengan prioritas tertinggi yang tercantum di provenance/source_ids.
    let primary = members
        .iter()
        .min_by_key(|r| primary_source_priority(r))
        .cloned()
        .unwrap_or_else(|| members[0].clone());
    let mut out = primary.clone();
    // Abstrak terpanjang.
    for m in &members {
        if m.r#abstract.as_ref().map(|a| a.len()).unwrap_or(0)
            > out.r#abstract.as_ref().map(|a| a.len()).unwrap_or(0)
        {
            out.r#abstract = m.r#abstract.clone();
        }
    }
    // Penulis: daftar terpanjang (bila seri, dari sumber utama).
    for m in &members {
        if m.authors.len() > out.authors.len() {
            out.authors = m.authors.clone();
        }
    }
    // Pastikan penulis punya afiliasi/ORCID bila rekaman lain memilikinya untuk nama sama.
    for m in &members {
        for a in &m.authors {
            if let Some(existing) = out
                .authors
                .iter_mut()
                .find(|x| x.name.eq_ignore_ascii_case(&a.name))
            {
                if existing.orcid.is_none() {
                    existing.orcid = a.orcid.clone();
                }
                if existing.affiliation.is_none() {
                    existing.affiliation = a.affiliation.clone();
                }
                if existing.country.is_none() {
                    existing.country = a.country.clone();
                }
            } else if !a.name.trim().is_empty() {
                out.authors.push(AuthorMeta {
                    name: a.name.clone(),
                    orcid: a.orcid.clone(),
                    affiliation: a.affiliation.clone(),
                    country: a.country.clone(),
                });
            }
        }
    }
    for m in &members {
        // URL: urutan prioritas, unik.
        for u in &m.urls {
            if !out.urls.contains(u) {
                out.urls.push(u.clone());
            }
        }
        for loc in &m.oa_locations {
            let exists = out.oa_locations.iter().any(|l| l.url == loc.url);
            if !exists {
                out.oa_locations.push(OaLocation {
                    url: loc.url.clone(),
                    version: loc.version.clone(),
                    license: loc.license.clone(),
                    host: loc.host.clone(),
                });
            } else if let Some(existing) = out.oa_locations.iter_mut().find(|l| l.url == loc.url) {
                if existing.license.is_none() {
                    existing.license = loc.license.clone();
                }
                if existing.version.is_none() {
                    existing.version = loc.version.clone();
                }
            }
        }
        for isbn in &m.isbn {
            if !out.isbn.contains(isbn) {
                out.isbn.push(isbn.clone());
            }
        }
        for subj in &m.subjects {
            if !out.subjects.contains(subj) && out.subjects.len() < 12 {
                out.subjects.push(subj.clone());
            }
        }
        for f in &m.funders {
            if !out.funders.contains(f) {
                out.funders.push(f.clone());
            }
        }
        for (k, v) in &m.source_ids {
            out.source_ids.entry(k.clone()).or_insert_with(|| v.clone());
        }
        for p in &m.provenance {
            if !out
                .provenance
                .iter()
                .any(|x| x.field == p.field && x.source == p.source)
            {
                out.provenance.push(Provenance {
                    field: p.field.clone(),
                    source: p.source.clone(),
                    fetched_at: p.fetched_at,
                });
            }
        }
        if out.doi.is_none() {
            out.doi = m.doi.clone();
        }
        if out.venue.is_none() {
            out.venue = m.venue.clone();
        }
        if out.license.is_none() {
            out.license = m.license.clone();
        }
        if out.oa_status.is_none() {
            out.oa_status = m.oa_status.clone();
        }
        if out.year.is_none() {
            out.year = m.year;
        }
        if out.date.is_none() {
            out.date = m.date.clone();
        }
        if out.lang.is_none() {
            out.lang = m.lang.clone();
        }
        if out.title_alt.is_empty() && !m.title.eq_ignore_ascii_case(&out.title) {
            out.title_alt.push(m.title.clone());
        }
        out.citation_count = match (out.citation_count, m.citation_count) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        if m.is_retracted == Some(true) {
            out.is_retracted = Some(true);
            if out.retraction_info.is_none() {
                out.retraction_info = m.retraction_info.clone();
            }
        } else if out.is_retracted.is_none() {
            out.is_retracted = m.is_retracted;
        }
        // DOI ternormalisasi disimpan.
        if let Some(d) = &out.doi {
            let d2 = d.trim().to_ascii_lowercase();
            let d2 = d2
                .trim_start_matches("https://doi.org/")
                .trim_start_matches("http://doi.org/")
                .trim_start_matches("doi:")
                .to_string();
            out.doi = Some(d2);
        }
        out.fetched_at = out.fetched_at.max(m.fetched_at);
    }
    // `id_internal` final mengikuti DOI bila ada, agar stabil lintas sumber.
    if let Some(doi) = &out.doi {
        out.id_internal = format!("doi:{doi}");
    } else if out.id_internal.is_empty() {
        if let Some((_, v)) = out.source_ids.iter().next() {
            out.id_internal = format!("merged:{v}");
        }
    }
    // Provenance ringkas per sumber.
    let sources: BTreeMap<String, i64> = members
        .iter()
        .flat_map(|m| m.source_ids.keys().cloned())
        .map(|s| (s, out.fetched_at))
        .collect();
    for (src, ts) in sources {
        if !out.provenance.iter().any(|p| p.source == src) {
            out.provenance.push(Provenance {
                field: "all".into(),
                source: src,
                fetched_at: ts,
            });
        }
    }
    out
}

fn primary_source_priority(rec: &Record) -> usize {
    let mut best = SOURCE_PRIORITY.len() + 1;
    for p in &rec.provenance {
        let s = p.source.split(':').next().unwrap_or(&p.source);
        best = best.min(source_priority(s));
    }
    for k in rec.source_ids.keys() {
        let s = k.split(':').next().unwrap_or(k);
        let s = match s {
            "zenodo_related" | "datacite_related" | "zenodo" | "datacite" => s,
            other => other,
        };
        best = best.min(source_priority(s));
    }
    best
}

/// Dedup lengkap: klaster → gabungkan → kembalikan daftar rekaman unik (urutan klaster).
pub fn dedup(records: Vec<Record>) -> Vec<Record> {
    cluster(records).iter().map(merge_cluster).collect()
}

/// Sumber-sumber yang berkontribusi pada sebuah rekaman gabungan.
pub fn contributing_sources(rec: &Record) -> Vec<String> {
    let mut out: Vec<String> = rec
        .provenance
        .iter()
        .map(|p| p.source.split(':').next().unwrap_or(&p.source).to_string())
        .collect();
    for k in rec.source_ids.keys() {
        let s = k.split(':').next().unwrap_or(k).to_string();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Kind, Provenance};

    fn rec(id: &str, title: &str, source: &str) -> Record {
        let mut r = Record {
            id_internal: id.to_string(),
            kind: Kind::Article,
            title: title.to_string(),
            fetched_at: 100,
            provenance: vec![Provenance {
                field: "all".into(),
                source: source.into(),
                fetched_at: 100,
            }],
            ..Default::default()
        };
        r.source_ids
            .insert(source.to_string(), format!("{source}-id"));
        r
    }

    #[test]
    fn merges_same_doi_across_sources() {
        let mut a = rec("doi:10.1000/abc", "Analisis Kredit Mikro", "crossref");
        a.doi = Some("10.1000/ABC".into());
        a.r#abstract = Some("Pendek.".into());
        a.citation_count = Some(10);
        a.urls = vec!["https://doi.org/10.1000/abc".into()];
        let mut b = rec("openalex:W1", "Analisis Kredit Mikro di Aceh", "openalex");
        b.doi = Some("https://doi.org/10.1000/abc".into());
        b.r#abstract = Some("Abstrak yang jauh lebih panjang dari OpenAlex.".into());
        b.citation_count = Some(15);
        b.authors = vec![AuthorMeta {
            name: "Siti Aminah".into(),
            orcid: Some("0000-0002-1825-0097".into()),
            ..Default::default()
        }];
        b.urls = vec!["https://openalex.org/W1".into()];
        let out = dedup(vec![a, b]);
        assert_eq!(out.len(), 1);
        let m = &out[0];
        assert_eq!(m.id_internal, "doi:10.1000/abc");
        assert_eq!(m.doi.as_deref(), Some("10.1000/abc"));
        assert_eq!(m.citation_count, Some(15));
        assert!(m.r#abstract.as_deref().unwrap().contains("OpenAlex"));
        assert_eq!(m.authors.len(), 1);
        assert_eq!(m.urls.len(), 2);
        assert!(m.source_ids.contains_key("crossref"));
        assert!(m.source_ids.contains_key("openalex"));
        let srcs = contributing_sources(m);
        assert!(srcs.contains(&"crossref".to_string()));
        assert!(srcs.contains(&"openalex".to_string()));
    }

    #[test]
    fn merges_isbn10_with_isbn13() {
        let mut a = rec("openlibrary:1", "Ekonomi Mikro", "openlibrary");
        a.isbn = vec!["0-8044-2957-X".into()];
        let mut b = rec("googlebooks:2", "Ekonomi Mikro Edisi 2", "google_books");
        b.isbn = vec!["978-0-8044-2957-3".into()];
        let k = strong_keys(&a);
        assert!(k
            .iter()
            .any(|x| matches!(x, StrongKey::Isbn13(v) if v == "9780804429573")));
        let out = dedup(vec![a, b]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].isbn.len(), 2);
    }

    #[test]
    fn merges_arxiv_versions_without_version_suffix() {
        let mut a = rec("arxiv:2001.00001", "Kredit Mikro", "arxiv");
        a.source_ids.insert("arxiv".into(), "2001.00001v2".into());
        let mut b = rec("s2:abc", "Kredit Mikro", "semantic_scholar");
        b.source_ids.insert("arxiv".into(), "2001.00001".into());
        let out = dedup(vec![a, b]);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn weak_title_key_merges_near_identical_titles() {
        let mut a = rec(
            "a:1",
            "Analisis Kredit Mikro dan Kemiskinan di Aceh",
            "doaj",
        );
        a.year = Some(2021);
        let mut b = rec(
            "b:2",
            "Analisis Kredit Mikro dan Kemiskinan di Aceh ",
            "core",
        );
        b.year = Some(2021);
        assert!(ident::jaro_winkler(&weak_title(&a), &weak_title(&b)) >= WEAK_TITLE_THRESHOLD);
        assert_eq!(dedup(vec![a, b]).len(), 1);
    }

    #[test]
    fn differing_dois_never_merge_even_with_same_title() {
        let mut a = rec("doi:10.1000/a", "Studi Kemiskinan", "crossref");
        a.doi = Some("10.1000/a".into());
        let mut b = rec("doi:10.1000/b", "Studi Kemiskinan", "crossref");
        b.doi = Some("10.1000/b".into());
        assert_eq!(dedup(vec![a, b]).len(), 2);
    }

    #[test]
    fn incompatible_years_block_weak_merge() {
        let mut a = rec("a:1", "Studi Kemiskinan Aceh", "doaj");
        a.year = Some(2005);
        let mut b = rec("b:2", "Studi Kemiskinan Aceh", "core");
        b.year = Some(2024);
        assert_eq!(dedup(vec![a, b]).len(), 2);
    }

    #[test]
    fn different_titles_without_ids_stay_separate() {
        let a = rec("a:1", "Kredit Mikro", "doaj");
        let b = rec("b:2", "Budidaya Padi Sawah", "doaj");
        assert_eq!(dedup(vec![a, b]).len(), 2);
    }

    #[test]
    fn retracted_flag_propagates() {
        let mut a = rec("doi:10.1000/x", "Studi X", "crossref");
        a.doi = Some("10.1000/x".into());
        let mut b = rec("openalex:W9", "Studi X", "openalex");
        b.doi = Some("10.1000/x".into());
        b.is_retracted = Some(true);
        b.retraction_info = Some("https://retractionwatch.com/x".into());
        let out = dedup(vec![a, b]);
        assert_eq!(out[0].is_retracted, Some(true));
        assert_eq!(
            out[0].retraction_info.as_deref(),
            Some("https://retractionwatch.com/x")
        );
    }
}
