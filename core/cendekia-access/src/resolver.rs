//! Urutan dan peringkat opsi akses (F10): prioritas versi *published* > *accepted* > *submitted*,
//! klasifikasi jenis opsi (akses terbuka, repositori, preprint, proksi kampus, dll.), label UI,
//! dan langkah 9–10 resolver (kandidat indeks statis, lisensi).

use cendekia_types::{AccessKind, AccessOption, Kind, OaLocation, Record};
use std::cmp::Ordering;

/// Prioritas versi: angka lebih kecil lebih diutamakan.
pub fn version_priority(version: Option<&str>) -> u8 {
    match version.map(|v| v.to_ascii_lowercase()).as_deref() {
        Some("published") | Some("vor") | Some("publishedversion") | Some("publisher") => 0,
        Some("accepted") | Some("am") | Some("acceptedversion") | Some("author") => 1,
        Some("submitted") | Some("preprint") | Some("submittedversion") => 2,
        None => 3,
        Some(_) => 4,
    }
}

/// Prioritas jenis: akses terbuka di penerbit paling diutamakan, lalu repositori/preprint.
pub fn kind_priority(kind: AccessKind) -> u8 {
    match kind {
        AccessKind::OpenAccess => 0,
        AccessKind::Repository => 1,
        AccessKind::Preprint => 2,
        AccessKind::SimilarOpen => 3,
        AccessKind::CampusProxy => 4,
        AccessKind::AuthorEmail => 5,
        AccessKind::InterLibraryLoan => 6,
    }
}

/// Mengurutkan opsi: jenis → versi → ada lisensi terbuka → label.
pub fn rank_options(mut opts: Vec<AccessOption>) -> Vec<AccessOption> {
    opts.sort_by(|a, b| {
        kind_priority(a.kind)
            .cmp(&kind_priority(b.kind))
            .then_with(|| {
                version_priority(a.version.as_deref()).cmp(&version_priority(b.version.as_deref()))
            })
            .then_with(|| {
                let la = a
                    .license
                    .as_deref()
                    .map(cendekia_sources::license::is_open)
                    .unwrap_or(false);
                let lb = b
                    .license
                    .as_deref()
                    .map(cendekia_sources::license::is_open)
                    .unwrap_or(false);
                lb.cmp(&la)
            })
            .then_with(|| a.label.cmp(&b.label))
    });
    // Buang duplikat URL (pertahankan yang lebih diutamakan).
    let mut seen: Vec<String> = Vec::new();
    opts.retain(|o| match &o.url {
        Some(u) => {
            if seen.contains(u) {
                false
            } else {
                seen.push(u.clone());
                true
            }
        }
        None => true,
    });
    opts
}

/// Klasifikasi jenis opsi dari satu lokasi OA.
pub fn kind_for_location(loc: &OaLocation, rec_kind: Kind) -> AccessKind {
    let host = loc.host.clone().unwrap_or_default().to_ascii_lowercase();
    if host.contains("arxiv")
        || host.contains("openreview")
        || loc.version.as_deref() == Some("submitted") && rec_kind == Kind::Preprint
    {
        return AccessKind::Preprint;
    }
    if host.contains("repository")
        || host.contains("core")
        || host.contains("doaj")
        || host.contains("zenodo")
        || host.contains("repositor")
        || host.contains("institutional")
    {
        return AccessKind::Repository;
    }
    AccessKind::OpenAccess
}

/// Label bahasa Indonesia untuk satu opsi.
pub fn label_for(kind: AccessKind, version: Option<&str>) -> String {
    let base = match kind {
        AccessKind::OpenAccess => "Akses terbuka di penerbit",
        AccessKind::Repository => "Salinan repositori",
        AccessKind::Preprint => "Preprint",
        AccessKind::SimilarOpen => "Artikel serupa terbuka",
        AccessKind::CampusProxy => "Lewat proksi kampus",
        AccessKind::AuthorEmail => "Draf surel ke penulis",
        AccessKind::InterLibraryLoan => "Pinjam antar perpustakaan",
    };
    let v = match version.map(|v| v.to_ascii_lowercase()).as_deref() {
        Some("published") | Some("vor") => Some("versi terbit"),
        Some("accepted") | Some("am") => Some("versi diterima"),
        Some("submitted") | Some("preprint") => Some("versi pra-terbit"),
        _ => None,
    };
    match v {
        Some(v) => format!("{base} ({v})"),
        None => base.to_string(),
    }
}

/// Apakah rekaman punya ID Europe PMC (`pmcid` atau `europepmc:*`).
pub fn has_europepmc_id(rec: &Record) -> bool {
    rec.source_ids.contains_key("pmcid")
        || rec.source_ids.keys().any(|k| k.starts_with("europepmc:"))
        || rec.urls.iter().any(|u| u.contains("europepmc.org"))
}

/// Lokasi Europe PMC (halaman artikel / tautan full text list).
pub fn europepmc_locations(rec: &Record) -> Vec<AccessOption> {
    let mut out = Vec::new();
    if let Some(pmcid) = rec.source_ids.get("pmcid") {
        out.push(AccessOption {
            kind: AccessKind::OpenAccess,
            url: Some(format!("https://europepmc.org/articles/{pmcid}")),
            version: Some("published".into()),
            license: rec.license.clone(),
            label: "Teks lengkap Europe PMC".into(),
        });
    }
    for u in &rec.urls {
        if u.contains("europepmc.org") {
            out.push(AccessOption {
                kind: AccessKind::OpenAccess,
                url: Some(u.clone()),
                version: Some("published".into()),
                license: rec.license.clone(),
                label: "Europe PMC".into(),
            });
            break;
        }
    }
    out
}

/// URL teks lengkap JATS Europe PMC untuk `AccessApi::fulltext`.
pub fn europepmc_fulltext_url(rec: &Record) -> Option<String> {
    let pmcid = rec.source_ids.get("pmcid").cloned().or_else(|| {
        rec.source_ids
            .iter()
            .find(|(k, _)| k.ends_with(":pmc"))
            .map(|(_, v)| v.clone())
    })?;
    Some(format!(
        "https://www.ebi.ac.uk/europepmc/webservices/rest/{}/fullTextXML",
        pmcid
    ))
}

/// Langkah 9 resolver: kandidat dari indeks statis repositori (`IndexApi` Agen 1) — dipetakan
/// menjadi `AccessOption` untuk URL repositori yang cocok judulnya.
pub fn index_candidates(urls_and_scores: &[(String, f32)]) -> Vec<AccessOption> {
    urls_and_scores
        .iter()
        .filter(|(url, score)| url.starts_with("http") && *score >= 0.80)
        .map(|(url, _)| AccessOption {
            kind: AccessKind::Repository,
            url: Some(url.clone()),
            version: Some("submitted".into()),
            license: None,
            label: "Salinan repositori (indeks lokal)".into(),
        })
        .collect()
}

/// Langkah 10 resolver: mengisi lisensi pada opsi yang belum memilikinya dan menandai opsi yang
/// lisensinya terbuka.
pub fn attach_license(opts: &mut [AccessOption], license: Option<&str>) {
    let Some(lic) = license.map(str::trim).filter(|l| !l.is_empty()) else {
        return;
    };
    for o in opts.iter_mut() {
        if o.license.is_none() {
            o.license = Some(lic.to_string());
        }
    }
}

/// Membandingkan dua opsi untuk pengujian (stabil).
pub fn cmp_options(a: &AccessOption, b: &AccessOption) -> Ordering {
    kind_priority(a.kind)
        .cmp(&kind_priority(b.kind))
        .then_with(|| {
            version_priority(a.version.as_deref()).cmp(&version_priority(b.version.as_deref()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::OaLocation;

    fn opt(
        kind: AccessKind,
        url: &str,
        version: Option<&str>,
        license: Option<&str>,
    ) -> AccessOption {
        AccessOption {
            kind,
            url: Some(url.into()),
            version: version.map(str::to_string),
            license: license.map(str::to_string),
            label: label_for(kind, version),
        }
    }

    #[test]
    fn version_order_published_then_accepted_then_submitted() {
        assert!(version_priority(Some("published")) < version_priority(Some("accepted")));
        assert!(version_priority(Some("accepted")) < version_priority(Some("submitted")));
        assert!(version_priority(Some("submitted")) < version_priority(None));
        assert_eq!(version_priority(Some("vor")), 0);
    }

    #[test]
    fn ranking_prefers_oa_then_version_and_dedups_urls() {
        let opts = vec![
            opt(
                AccessKind::Preprint,
                "https://arxiv.org/pdf/1",
                Some("submitted"),
                None,
            ),
            opt(
                AccessKind::OpenAccess,
                "https://pub.test/a.pdf",
                Some("accepted"),
                None,
            ),
            opt(
                AccessKind::OpenAccess,
                "https://pub.test/a.pdf",
                Some("published"),
                Some("cc-by"),
            ),
        ];
        let ranked = rank_options(opts);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].version.as_deref(), Some("published"));
        assert_eq!(ranked[1].kind, AccessKind::Preprint);
    }

    #[test]
    fn location_kind_detection() {
        let repo = OaLocation {
            url: "https://repo.kampus.ac.id/x.pdf".into(),
            version: Some("submitted".into()),
            license: None,
            host: Some("repository".into()),
        };
        assert_eq!(
            kind_for_location(&repo, Kind::Article),
            AccessKind::Repository
        );
        let arxiv = OaLocation {
            url: "https://arxiv.org/pdf/1.pdf".into(),
            version: Some("submitted".into()),
            license: None,
            host: Some("arxiv".into()),
        };
        assert_eq!(
            kind_for_location(&arxiv, Kind::Preprint),
            AccessKind::Preprint
        );
        let publ = OaLocation {
            url: "https://pub.test/a.pdf".into(),
            version: Some("published".into()),
            license: Some("cc-by".into()),
            host: Some("publisher".into()),
        };
        assert_eq!(
            kind_for_location(&publ, Kind::Article),
            AccessKind::OpenAccess
        );
    }

    #[test]
    fn labels_describe_version() {
        assert!(label_for(AccessKind::OpenAccess, Some("published")).contains("versi terbit"));
        assert!(label_for(AccessKind::Repository, Some("accepted")).contains("versi diterima"));
        assert_eq!(label_for(AccessKind::Preprint, None), "Preprint");
    }

    #[test]
    fn index_candidates_threshold_and_license_attach() {
        let c = index_candidates(&[
            ("https://repo.test/a".into(), 0.95),
            ("https://repo.test/b".into(), 0.5),
            ("ftp://bad".into(), 0.99),
        ]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].url.as_deref(), Some("https://repo.test/a"));
        let mut opts = vec![opt(
            AccessKind::OpenAccess,
            "https://x",
            Some("published"),
            None,
        )];
        attach_license(&mut opts, Some("cc-by-4.0"));
        assert_eq!(opts[0].license.as_deref(), Some("cc-by-4.0"));
        attach_license(&mut opts, None);
        assert_eq!(opts[0].license.as_deref(), Some("cc-by-4.0"));
    }

    #[test]
    fn europepmc_helpers() {
        let mut rec = Record {
            id_internal: "x".into(),
            kind: Kind::Article,
            title: "t".into(),
            source_ids: [("pmcid".to_string(), "PMC123".to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        assert!(has_europepmc_id(&rec));
        assert_eq!(
            europepmc_fulltext_url(&rec).as_deref(),
            Some("https://www.ebi.ac.uk/europepmc/webservices/rest/PMC123/fullTextXML")
        );
        let opts = europepmc_locations(&rec);
        assert_eq!(
            opts[0].url.as_deref(),
            Some("https://europepmc.org/articles/PMC123")
        );
        rec.source_ids.clear();
        assert!(!has_europepmc_id(&rec));
    }
}
