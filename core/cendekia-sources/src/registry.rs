//! Registri penyedia: satu tempat untuk menambah sumber baru (dokumen 6.1). Urutan di sini
//! menentukan urutan tampil sumber di UI dan urutan fan-out.

use crate::{Caps, Provider};
use std::sync::Arc;

fn oai_kinds() -> &'static [cendekia_types::Kind] {
    &[
        cendekia_types::Kind::Thesis,
        cendekia_types::Kind::Article,
        cendekia_types::Kind::Other,
    ]
}

/// Semua penyedia yang dapat dipakai pencarian (tanpa OAI repositori dinamis dari berkas).
pub fn all() -> Vec<Arc<dyn Provider>> {
    vec![
        Arc::new(crate::openalex::OpenAlexProvider),
        Arc::new(crate::crossref::CrossrefProvider),
        Arc::new(crate::semantic_scholar::SemanticScholarProvider),
        Arc::new(crate::core::CoreProvider),
        Arc::new(crate::doaj::DoajProvider),
        Arc::new(crate::europepmc::EuropePmcProvider),
        Arc::new(crate::arxiv::ArxivProvider),
        Arc::new(crate::openreview::OpenReviewProvider),
        Arc::new(crate::openlibrary::OpenLibraryProvider),
        Arc::new(crate::doab::DoabProvider),
        Arc::new(crate::gutenberg::GutenbergProvider),
        Arc::new(crate::oai::OaiProvider::new(
            "oai_eprints",
            "eprints",
            "EPrints",
            "https://eprints.example.ac.id",
            "eprints",
            oai_kinds(),
        )),
        Arc::new(crate::oai::OaiProvider::new(
            "oai_dspace",
            "dspace",
            "DSpace",
            "https://dspace.example.ac.id",
            "dspace",
            oai_kinds(),
        )),
        Arc::new(crate::oai::OaiProvider::new(
            "oai_ojs",
            "ojs",
            "OJS",
            "https://ojs.example.ac.id",
            "ojs",
            oai_kinds(),
        )),
    ]
}

/// Kunci penyedia yang dikenal `Query.providers` (untuk validasi masukan).
pub const PROVIDER_IDS: &[&str] = &[
    "openalex",
    "crossref",
    "semantic_scholar",
    "core",
    "doaj",
    "europepmc",
    "arxiv",
    "openreview",
    "openlibrary",
    "archive_org",
    "doab",
    "oapen",
    "gutenberg",
    "google_books",
    "worldbank",
    "bps",
    "ckan",
    "zenodo",
    "datacite",
    "dataverse",
    "osf",
    "oai",
    "oai_eprints",
    "oai_dspace",
    "oai_ojs",
];

pub fn is_known_provider(id: &str) -> bool {
    PROVIDER_IDS.contains(&id)
}

/// Informasi sumber untuk layar Pengaturan → Sumber (F56): kunci, jenis, butuh kunci.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub kinds: &'static [cendekia_types::Kind],
    pub caps: Caps,
    pub note: &'static str,
}

/// Daftar sumber untuk ditampilkan di UI pengaturan (tanpa kunci rahasia).
pub fn source_infos() -> Vec<SourceInfo> {
    use crate::Provider as _;
    vec![
        SourceInfo {
            id: "openalex",
            title: "OpenAlex",
            kinds: &[cendekia_types::Kind::Article, cendekia_types::Kind::Thesis],
            caps: crate::openalex::OpenAlexProvider.capabilities(),
            note: "Katalog terbuka lintas disiplin; kunci gratis menaikkan batas.",
        },
        SourceInfo {
            id: "crossref",
            title: "Crossref",
            kinds: &[cendekia_types::Kind::Article, cendekia_types::Kind::Book],
            caps: crate::crossref::CrossrefProvider.capabilities(),
            note: "Metadata DOI resmi, retraksi, lisensi.",
        },
        SourceInfo {
            id: "semantic_scholar",
            title: "Semantic Scholar",
            kinds: &[
                cendekia_types::Kind::Article,
                cendekia_types::Kind::Preprint,
            ],
            caps: crate::semantic_scholar::SemanticScholarProvider.capabilities(),
            note: "Kutipan dengan konteks dan intent.",
        },
        SourceInfo {
            id: "core",
            title: "CORE",
            kinds: &[cendekia_types::Kind::Article, cendekia_types::Kind::Thesis],
            caps: crate::core::CoreProvider.capabilities(),
            note: "Repositori akses terbuka; butuh kunci API gratis.",
        },
        SourceInfo {
            id: "doaj",
            title: "DOAJ",
            kinds: &[cendekia_types::Kind::Article],
            caps: crate::doaj::DoajProvider.capabilities(),
            note: "Jurnal akses terbuka terverifikasi.",
        },
        SourceInfo {
            id: "europepmc",
            title: "Europe PMC",
            kinds: &[cendekia_types::Kind::Article],
            caps: crate::europepmc::EuropePmcProvider.capabilities(),
            note: "Biomedis; teks lengkap JATS untuk OA.",
        },
        SourceInfo {
            id: "arxiv",
            title: "arXiv",
            kinds: &[cendekia_types::Kind::Preprint],
            caps: crate::arxiv::ArxivProvider.capabilities(),
            note: "Preprint.",
        },
        SourceInfo {
            id: "openreview",
            title: "OpenReview",
            kinds: &[cendekia_types::Kind::Preprint],
            caps: crate::openreview::OpenReviewProvider.capabilities(),
            note: "Submisi dan ulasan sejawat terbuka.",
        },
        SourceInfo {
            id: "openlibrary",
            title: "Open Library",
            kinds: &[cendekia_types::Kind::Book],
            caps: crate::openlibrary::OpenLibraryProvider.capabilities(),
            note: "Buku dan ISBN.",
        },
        SourceInfo {
            id: "archive_org",
            title: "Internet Archive",
            kinds: &[cendekia_types::Kind::Book],
            caps: Caps {
                search: true,
                lookup_by_id: false,
                citations: false,
                oa_locations: true,
                requires_key: false,
            },
            note: "Hanya item teks yang dapat dipinjam/diunduh legal.",
        },
        SourceInfo {
            id: "doab",
            title: "DOAB",
            kinds: &[cendekia_types::Kind::Book],
            caps: crate::doab::DoabProvider.capabilities(),
            note: "Buku akses terbuka.",
        },
        SourceInfo {
            id: "gutenberg",
            title: "Project Gutenberg",
            kinds: &[cendekia_types::Kind::Book],
            caps: crate::gutenberg::GutenbergProvider.capabilities(),
            note: "Buku domain publik.",
        },
        SourceInfo {
            id: "google_books",
            title: "Google Books",
            kinds: &[cendekia_types::Kind::Book],
            caps: Caps {
                search: false,
                lookup_by_id: true,
                citations: false,
                oa_locations: false,
                requires_key: false,
            },
            note: "Cadangan metadata ISBN.",
        },
        SourceInfo {
            id: "oai",
            title: "Repositori OAI-PMH",
            kinds: oai_kinds(),
            caps: Caps {
                search: true,
                lookup_by_id: true,
                citations: false,
                oa_locations: true,
                requires_key: false,
            },
            note: "EPrints, DSpace, OJS kampus (daftar di Pengaturan → Sumber).",
        },
        SourceInfo {
            id: "sinta",
            title: "SINTA",
            kinds: &[cendekia_types::Kind::Journal],
            caps: Caps {
                search: false,
                lookup_by_id: false,
                citations: false,
                oa_locations: false,
                requires_key: false,
            },
            note: "Tautan resmi saja (tanpa pengambilan otomatis).",
        },
    ]
}

/// Penyedia default yang dipakai pencarian saat `Query.providers` kosong.
pub fn default_provider_ids(kinds: &[cendekia_types::Kind]) -> Vec<&'static str> {
    use cendekia_types::Kind;
    if kinds.is_empty() {
        return vec![
            "openalex",
            "crossref",
            "semantic_scholar",
            "doaj",
            "openlibrary",
            "doab",
        ];
    }
    let mut out: Vec<&'static str> = Vec::new();
    for k in kinds {
        let ids: &[&'static str] = match k {
            Kind::Article => &[
                "openalex",
                "crossref",
                "doaj",
                "semantic_scholar",
                "europepmc",
                "core",
            ],
            Kind::Book => &["openlibrary", "doab", "gutenberg"],
            Kind::Dataset => &["zenodo", "datacite", "ckan", "dataverse", "osf"],
            Kind::Thesis => &["openalex", "core", "oai"],
            Kind::Preprint => &["arxiv", "openreview", "semantic_scholar"],
            Kind::Gov => &["openalex", "crossref"],
            Kind::Journal => &["doaj"],
            Kind::Other => &["openalex", "crossref"],
        };
        for id in ids {
            if !out.contains(id) {
                out.push(id);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_ids_match_provider_ids() {
        for p in all() {
            assert!(
                PROVIDER_IDS.contains(&p.id()),
                "penyedia {} tidak terdaftar di PROVIDER_IDS",
                p.id()
            );
            assert!(p.capabilities().search || p.capabilities().lookup_by_id);
            assert!(!p.kinds().is_empty());
        }
    }

    #[test]
    fn source_infos_cover_registry_ids() {
        let infos = source_infos();
        for id in [
            "openalex",
            "crossref",
            "semantic_scholar",
            "core",
            "doaj",
            "europepmc",
            "arxiv",
            "openreview",
            "openlibrary",
            "doab",
            "gutenberg",
        ] {
            assert!(infos.iter().any(|i| i.id == id), "info hilang: {id}");
        }
        assert!(is_known_provider("zenodo"));
        assert!(!is_known_provider("nope"));
    }

    #[test]
    fn default_providers_follow_kind() {
        assert!(default_provider_ids(&[cendekia_types::Kind::Dataset]).contains(&"zenodo"));
        assert_eq!(
            default_provider_ids(&[]),
            vec![
                "openalex",
                "crossref",
                "semantic_scholar",
                "doaj",
                "openlibrary",
                "doab"
            ]
        );
    }
}
