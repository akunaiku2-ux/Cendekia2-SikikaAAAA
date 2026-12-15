//! Akses legal (Agen 2): resolver F10 (urutan 1–10), pelacak lisensi F12, pemeriksa tautan +
//! Wayback F11, teks lengkap, draf surel penulis korespondensi, jalur proksi kampus, dan
//! artikel serupa terbuka. Mengimplementasikan `cendekia_types::AccessApi`.

pub mod cache;
pub mod draft;
pub mod links;
pub mod resolver;

use async_trait::async_trait;
use cendekia_sources::unpaywall;
use cendekia_sources::Ctx;
use cendekia_types::{
    AccessApi, AccessKind, AccessOption, FullText, Ident, Kind, LicenseGuidance, LinkHealth,
    Record, Result,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub use draft::{email_draft, EmailDraft};
pub use resolver::{rank_options, version_priority};

/// Mesin akses.
pub struct AccessEngine {
    pub ctx: Arc<Ctx>,
    dirty: Mutex<HashMap<String, Vec<AccessOption>>>,
}

impl AccessEngine {
    pub fn new(ctx: Arc<Ctx>) -> Self {
        Self {
            ctx,
            dirty: Mutex::new(HashMap::new()),
        }
    }

    /// Resolver F10 penuh. Mengembalikan semua alternatif (terurut), atau kosong bila tidak ada
    /// versi gratis yang ditemukan (UI lalu menawarkan tiga jalur sah: surel, proksi kampus,
    /// artikel serupa terbuka).
    pub async fn resolve_all(&self, rec: &Record) -> Result<Vec<AccessOption>> {
        let mut opts: Vec<AccessOption> = Vec::new();

        // 1. Cache lokal (memori proses) — hasil resolve sebelumnya untuk rekaman yang sama.
        if let Some(cached) = self
            .dirty
            .lock()
            .ok()
            .and_then(|m| m.get(&rec.id_internal).cloned())
        {
            opts.extend(cached);
        }

        // 2. `oa_locations` (OpenAlex dan sumber lain yang sudah membawa lokasi OA).
        let before = opts.len();
        for loc in &rec.oa_locations {
            let kind = resolver::kind_for_location(loc, rec.kind);
            opts.push(AccessOption {
                kind,
                url: Some(loc.url.clone()),
                version: loc.version.clone().or_else(|| Some("published".into())),
                license: loc.license.clone(),
                label: resolver::label_for(kind, loc.version.as_deref()),
            });
        }
        // 3. Unpaywall (butuh email; bila tidak ada, langkah dilewati).
        if let Some(doi) = &rec.doi {
            if opts.is_empty() && unpaywall::unpaywall_email(&self.ctx).is_some() {
                if let Ok(locs) = unpaywall::locations(&self.ctx, doi).await {
                    for loc in locs {
                        let kind = resolver::kind_for_location(&loc, rec.kind);
                        opts.push(AccessOption {
                            kind,
                            url: Some(loc.url.clone()),
                            version: loc.version.clone(),
                            license: loc.license.clone(),
                            label: resolver::label_for(kind, loc.version.as_deref()),
                        });
                    }
                }
            }
        }
        // 4. CORE (butuh kunci).
        if opts.is_empty() {
            if let Some(doi) = &rec.doi {
                if cendekia_sources::util::key_for(&self.ctx, cendekia_types::Service::Core)
                    .is_some()
                {
                    if let Ok(Some(found)) =
                        cendekia_sources::core::lookup_by_doi(&self.ctx, doi).await
                    {
                        for loc in found.oa_locations {
                            opts.push(AccessOption {
                                kind: AccessKind::Repository,
                                url: Some(loc.url),
                                version: loc.version.or_else(|| Some("submitted".into())),
                                license: loc.license,
                                label: "Salinan repositori (CORE)".into(),
                            });
                        }
                    }
                }
            }
        }
        // 5. Europe PMC (bila ada pmcid/pmid).
        if opts.is_empty() && resolver::has_europepmc_id(rec) {
            for loc in resolver::europepmc_locations(rec) {
                opts.push(loc);
            }
        }
        // 6. arXiv (bila ada ID arXiv).
        if opts.is_empty() {
            if let Some(arxiv_id) = rec.source_ids.get("arxiv") {
                let id = cendekia_search_ident::strip_version_pub(arxiv_id.trim());
                opts.push(AccessOption {
                    kind: AccessKind::Preprint,
                    url: Some(format!("https://arxiv.org/pdf/{id}.pdf")),
                    version: Some("submitted".into()),
                    license: None,
                    label: "Preprint (arXiv)".into(),
                });
            }
        }
        // 7. Semantic Scholar `openAccessPdf`.
        if opts.is_empty() {
            if let Some(doi) = &rec.doi {
                let key = format!("DOI:{}", doi.to_ascii_lowercase());
                if let Ok(Some(v)) =
                    cendekia_sources::semantic_scholar::get_paper(&self.ctx, &key, "openAccessPdf")
                        .await
                {
                    if let Some(url) = v
                        .get("openAccessPdf")
                        .and_then(|p| p.get("url"))
                        .and_then(|u| u.as_str())
                        .filter(|u| u.starts_with("http"))
                    {
                        opts.push(AccessOption {
                            kind: AccessKind::OpenAccess,
                            url: Some(url.to_string()),
                            version: Some("published".into()),
                            license: None,
                            label: "PDF akses terbuka (Semantic Scholar)".into(),
                        });
                    }
                }
            }
        }
        // 8. Open Access Button.
        if opts.is_empty() {
            if let Some(doi) = &rec.doi {
                if let Ok(Some(loc)) = unpaywall::oabutton_find(&self.ctx, doi).await {
                    opts.push(AccessOption {
                        kind: AccessKind::Repository,
                        url: Some(loc.url),
                        version: loc.version,
                        license: loc.license,
                        label: "Salinan gratis (Open Access Button)".into(),
                    });
                }
            }
        }
        // Langkah 9 (indeks statis repositori kampus) dan 10 (lisensi) ditambahkan oleh pemanggil
        // lewat `resolver::index_candidates` dan `resolver::license_option` karena membutuhkan
        // `IndexApi` milik Agen 1.

        let mut ranked = rank_options(opts);
        // 10. Cek lisensi: tempelkan lisensi rekaman bila opsi belum punya.
        resolver::attach_license(&mut ranked, rec.license.as_deref());
        if let Ok(mut guard) = self.dirty.lock() {
            if ranked.is_empty() {
                guard.remove(&rec.id_internal);
            } else {
                guard.insert(rec.id_internal.clone(), ranked.clone());
            }
        }
        let _ = before;
        Ok(ranked)
    }
}

/// Pembantu kecil agar `cendekia-access` tidak bergantung pada `cendekia-search` (yang justru
/// bergantung padanya): normalisasi versi arXiv lokal.
mod cendekia_search_ident {
    pub fn strip_version_pub(id: &str) -> String {
        if let Some((base, ver)) = id.rsplit_once('v') {
            if !ver.is_empty() && ver.chars().all(|c| c.is_ascii_digit()) {
                return base.to_string();
            }
        }
        id.to_string()
    }
}

#[async_trait]
impl AccessApi for AccessEngine {
    async fn resolve(&self, rec: &Record) -> Result<Vec<AccessOption>> {
        self.resolve_all(rec).await
    }

    fn license_guidance(&self, license: &str) -> LicenseGuidance {
        cendekia_sources::license::guidance(license)
    }

    async fn check_link(&self, url: &str) -> Result<LinkHealth> {
        links::check_link(&self.ctx, url).await
    }

    async fn archive_lookup(&self, url: &str) -> Result<Option<String>> {
        links::archive_lookup(&self.ctx, url).await
    }

    async fn fulltext(&self, rec: &Record) -> Result<Option<FullText>> {
        // Europe PMC JATS XML bila ada pmcid.
        if resolver::has_europepmc_id(rec) {
            if let Some(xml) = cendekia_sources::europepmc::fulltext_xml(&self.ctx, rec).await? {
                let size = links::FULLTEXT_MAX_BYTES;
                if xml.len() as u64 <= size {
                    return Ok(Some(FullText {
                        format: "jats".into(),
                        url: resolver::europepmc_fulltext_url(rec),
                        body: Some(xml),
                    }));
                }
            }
        }
        // PDF/HTML OA dari lokasi yang sudah diketahui.
        for loc in &rec.oa_locations {
            if loc.url.starts_with("http") {
                let fmt = if loc.url.to_ascii_lowercase().ends_with(".pdf") {
                    "pdf"
                } else {
                    "html"
                };
                return Ok(Some(FullText {
                    format: fmt.into(),
                    url: Some(loc.url.clone()),
                    body: None,
                }));
            }
        }
        Ok(None)
    }
}

/// Kandidat jalur legal tambahan ketika tidak ada versi gratis (untuk UI F10).
#[derive(Debug, Clone, PartialEq)]
pub struct LegalRoutes {
    pub email: Option<EmailDraft>,
    pub campus_proxy_url: Option<String>,
    pub similar_open: Vec<Record>,
}

impl AccessEngine {
    /// Jalur (a) draf surel dan (b) proksi kampus.
    pub async fn legal_routes(&self, rec: &Record) -> LegalRoutes {
        let email = email_draft(rec, None, &self.ctx).await;
        let campus_proxy_url = campus_proxy(&self.ctx, rec);
        LegalRoutes {
            email,
            campus_proxy_url,
            similar_open: Vec::new(),
        }
    }
}

/// Membentuk URL proksi kampus pengguna dari pengaturan (`campus_proxy`), mis.
/// `https://ezproxy.kampus.ac.id/login?url=` + URL artikel ter-url-encode.
pub fn campus_proxy(ctx: &Ctx, rec: &Record) -> Option<String> {
    let prefix = ctx
        .settings
        .campus_proxy()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())?;
    let target = rec
        .doi
        .as_ref()
        .map(|d| format!("https://doi.org/{d}"))
        .or_else(|| rec.urls.iter().find(|u| u.starts_with("http")).cloned())?;
    let encoded = cendekia_sources::util::enc(&target);
    if prefix.contains("{url}") {
        Some(prefix.replace("{url}", &encoded))
    } else if prefix.ends_with('=') || prefix.ends_with('/') || prefix.contains('?') {
        Some(format!("{prefix}{encoded}"))
    } else {
        Some(format!("{prefix}?url={encoded}"))
    }
}

/// Identitas DOI dari rekaman untuk pemeriksaan tautan/arsip.
pub fn doi_ident(rec: &Record) -> Option<Ident> {
    rec.doi.as_ref().map(|d| Ident {
        kind: cendekia_types::IdentKind::Doi,
        value: d.clone(),
    })
}

/// Pemetaan `Kind` untuk pesan "tidak tersedia" (dipakai UI).
pub fn is_open_option(opt: &AccessOption) -> bool {
    matches!(
        opt.kind,
        AccessKind::OpenAccess
            | AccessKind::Repository
            | AccessKind::Preprint
            | AccessKind::SimilarOpen
    )
}

/// `Kind` rekaman untuk label jenis pada kartu akses.
pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Article => "Artikel",
        Kind::Book => "Buku",
        Kind::Dataset => "Dataset",
        Kind::Thesis => "Skripsi/Tesis",
        Kind::Gov => "Dokumen resmi",
        Kind::Journal => "Jurnal",
        Kind::Preprint => "Preprint",
        Kind::Other => "Lainnya",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_sources::{Endpoints, MemorySettings};
    use cendekia_types::{OaLocation, Provenance};

    fn ctx_with(settings: MemorySettings) -> Arc<Ctx> {
        let http = Arc::new(
            cendekia_net::HttpClient::new(
                cendekia_net::NetConfig::new("Cendekia/test".into()),
                None,
            )
            .expect("http"),
        );
        Arc::new(Ctx::new(http, None, Arc::new(settings)))
    }

    fn rec_with(oa: Vec<OaLocation>, doi: Option<&str>) -> Record {
        Record {
            id_internal: "x".into(),
            kind: Kind::Article,
            title: "Judul".into(),
            doi: doi.map(str::to_string),
            oa_locations: oa,
            urls: vec!["https://jurnal.test/1".into()],
            year: Some(2021),
            authors: vec![cendekia_types::AuthorMeta {
                name: "Siti Aminah".into(),
                ..Default::default()
            }],
            fetched_at: 1,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "openalex".into(),
                fetched_at: 1,
            }],
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn resolve_uses_existing_oa_locations_and_ranks_version() {
        let engine = AccessEngine::new(ctx_with(MemorySettings::default()));
        let rec = rec_with(
            vec![
                OaLocation {
                    url: "https://repo.test/accepted.pdf".into(),
                    version: Some("accepted".into()),
                    license: Some("cc-by".into()),
                    host: Some("repo".into()),
                },
                OaLocation {
                    url: "https://pub.test/published.pdf".into(),
                    version: Some("published".into()),
                    license: None,
                    host: Some("publisher".into()),
                },
            ],
            Some("10.1000/abc"),
        );
        let opts = engine.resolve(&rec).await.expect("resolve");
        assert_eq!(opts.len(), 2);
        assert_eq!(
            opts[0].url.as_deref(),
            Some("https://pub.test/published.pdf")
        );
        assert_eq!(opts[0].version.as_deref(), Some("published"));
        // Lisensi rekaman ditempelkan bila opsi tidak punya.
        assert!(opts
            .iter()
            .any(|o| o.version.as_deref() == Some("accepted")));
    }

    #[tokio::test]
    async fn resolve_falls_back_to_arxiv_when_no_oa_locations() {
        let engine = AccessEngine::new(ctx_with(MemorySettings::default()));
        let mut rec = rec_with(vec![], None);
        rec.source_ids.insert("arxiv".into(), "2001.00001v3".into());
        let opts = engine.resolve(&rec).await.expect("resolve");
        assert_eq!(opts.len(), 1);
        assert_eq!(opts[0].kind, AccessKind::Preprint);
        assert_eq!(
            opts[0].url.as_deref(),
            Some("https://arxiv.org/pdf/2001.00001.pdf")
        );
    }

    #[tokio::test]
    async fn resolve_caches_previous_result_in_memory() {
        let engine = AccessEngine::new(ctx_with(MemorySettings::default()));
        let rec = rec_with(
            vec![OaLocation {
                url: "https://x.test/a.pdf".into(),
                version: None,
                license: None,
                host: None,
            }],
            None,
        );
        let first = engine.resolve(&rec).await.unwrap();
        let second = engine.resolve(&rec).await.unwrap();
        assert_eq!(first, second);
        assert_eq!(second.len(), 1);
    }

    #[test]
    fn license_guidance_is_sync_and_maps_cc() {
        let engine = AccessEngine::new(ctx_with(MemorySettings::default()));
        let g = engine.license_guidance("https://creativecommons.org/licenses/by/4.0/");
        assert_eq!(g.reuse_allowed, Some(true));
        assert!(g.summary.contains("atribusi"));
        let g2 = AccessEngine::new(ctx_with(MemorySettings::default())).license_guidance("");
        assert_eq!(g2.reuse_allowed, Some(false));
    }

    #[test]
    fn campus_proxy_builds_ezproxy_url() {
        let s = MemorySettings {
            proxy: Some("https://ezproxy.kampus.ac.id/login?url=".into()),
            ..MemorySettings::default()
        };
        let ctx = ctx_with(s);
        let rec = rec_with(vec![], Some("10.1000/abc"));
        let url = campus_proxy(&ctx, &rec).expect("proxy");
        assert!(url.starts_with(
            "https://ezproxy.kampus.ac.id/login?url=https%3A%2F%2Fdoi.org%2F10.1000%2Fabc"
        ));
        let s2 = MemorySettings {
            proxy: Some("https://proxy.kampus.ac.id/login?url={url}".into()),
            ..MemorySettings::default()
        };
        let url2 = campus_proxy(&ctx_with(s2), &rec).expect("proxy2");
        assert!(url2.contains("login?url=https%3A%2F%2Fdoi.org"));
        let none = campus_proxy(&ctx_with(MemorySettings::default()), &rec);
        assert!(none.is_none());
    }

    #[test]
    fn endpoints_unused_here_stay_constructible() {
        let _e = Endpoints::default();
        let _ = is_open_option(&AccessOption {
            kind: AccessKind::OpenAccess,
            url: None,
            version: None,
            license: None,
            label: String::new(),
        });
        assert_eq!(kind_label(Kind::Thesis), "Skripsi/Tesis");
    }
}
