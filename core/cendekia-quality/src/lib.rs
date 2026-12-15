//! Penilaian kualitas sumber (Agen 2): retraksi/koreksi (F13), pemeriksa jurnal (F15), pendana &
//! konflik kepentingan (F17), ulasan sejawat terbuka (F18), metadata kerja (F41/F22), dan
//! pencocokan referensi. Mengimplementasikan `cendekia_types::IntegrityApi`.

pub mod funders;
pub mod journal;
pub mod meta;
pub mod retraction;
pub mod reviews;

use async_trait::async_trait;
use cendekia_sources::Ctx;
use cendekia_types::{
    Error, Ident, IdentKind, IntegrityApi, JournalIndicators, JournalQuery, Record, Result,
    RetractionStatus, WorkMeta,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Mesin kualitas sumber.
pub struct QualityEngine {
    pub ctx: Arc<Ctx>,
    /// Cache status retraksi di memori (DOI → status, waktu cek) selain `disc_retraction_checks`.
    pub oai_endpoints: Vec<String>,
}

impl QualityEngine {
    pub fn new(ctx: Arc<Ctx>) -> Self {
        Self {
            ctx,
            oai_endpoints: Vec::new(),
        }
    }

    /// Status retraksi untuk satu DOI (memakai cache SQLite 24 jam bila tersedia).
    pub async fn retraction_for(&self, doi: &str) -> Result<RetractionStatus> {
        let d = doi.trim().to_ascii_lowercase();
        if d.is_empty() {
            return Ok(RetractionStatus::None);
        }
        if let Some(store) = &self.ctx.store {
            if let Ok(Some((json, _))) =
                cendekia_search_cache::get_retraction(store, &d, retraction::RETRACTION_CACHE_SECS)
            {
                if let Ok(st) = serde_json::from_str::<RetractionStatus>(&json) {
                    return Ok(st);
                }
            }
        }
        let status = retraction::lookup_status(&self.ctx, &d).await?;
        if let Some(store) = &self.ctx.store {
            if let Ok(json) = serde_json::to_string(&status) {
                let _ = cendekia_search_cache::save_retraction(store, &d, &json);
            }
        }
        Ok(status)
    }

    /// Pendana + kutipan Funding/COI dari JATS (F17).
    pub async fn funding_report(&self, rec: &Record) -> Result<funders::FundingReport> {
        funders::report(&self.ctx, rec).await
    }

    /// Ulasan sejawat terbuka (F18): Crossref `peer-review` + OpenReview.
    pub async fn open_reviews(&self, rec: &Record) -> Result<Vec<reviews::ReviewEntry>> {
        reviews::find_for_record(&self.ctx, rec).await
    }
}

/// Akses langsung ke tabel `disc_retraction_checks` tanpa bergantung pada crate `cendekia-search`
/// (yang justru bergantung pada crate ini).
mod cendekia_search_cache {
    use cendekia_store::Store;
    use cendekia_types::{Error, Result};
    use rusqlite::{params, OptionalExtension};

    fn storage(e: rusqlite::Error) -> Error {
        Error::Storage(e.to_string())
    }

    pub fn save_retraction(store: &Store, doi: &str, status_json: &str) -> Result<()> {
        let now = cendekia_net::now_unix();
        store
            .with_conn(|conn| {
                conn.execute(
                    "INSERT INTO disc_retraction_checks (doi, status_json, checked_at) VALUES (?1, ?2, ?3) \
                     ON CONFLICT(doi) DO UPDATE SET status_json=excluded.status_json, checked_at=excluded.checked_at",
                    params![doi, status_json, now],
                )?;
                Ok(())
            })
            .map_err(storage)
    }

    pub fn get_retraction(
        store: &Store,
        doi: &str,
        max_age_secs: i64,
    ) -> Result<Option<(String, i64)>> {
        let cutoff = cendekia_net::now_unix() - max_age_secs;
        store
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT status_json, checked_at FROM disc_retraction_checks WHERE doi = ?1 AND checked_at >= ?2",
                    params![doi, cutoff],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
                )
                .optional()
            })
            .map_err(storage)
    }
}

#[async_trait]
impl IntegrityApi for QualityEngine {
    async fn retraction_status(
        &self,
        dois: &[String],
    ) -> Result<HashMap<String, RetractionStatus>> {
        let mut out: HashMap<String, RetractionStatus> = HashMap::new();
        for doi in dois {
            let d = doi.trim().to_ascii_lowercase();
            if d.is_empty() {
                continue;
            }
            match self.retraction_for(&d).await {
                Ok(st) => {
                    out.insert(d, st);
                }
                Err(e) => {
                    // Satu DOI gagal tidak menggugurkan yang lain; catat galat bila semua gagal.
                    if dois.len() == 1 {
                        return Err(e);
                    }
                    out.insert(d, RetractionStatus::None);
                }
            }
        }
        Ok(out)
    }

    async fn work_meta(&self, dois: &[String]) -> Result<Vec<WorkMeta>> {
        meta::work_meta_many(&self.ctx, dois).await
    }

    async fn journal_check(&self, q: JournalQuery) -> Result<JournalIndicators> {
        journal::check(&self.ctx, &q).await
    }

    async fn match_reference(&self, text: &str) -> Result<Vec<(Record, f32)>> {
        meta::match_reference(&self.ctx, text).await
    }
}

/// Validasi `Ident` DOI untuk pemanggil yang memilikinya.
pub fn doi_ident(value: &str) -> Ident {
    Ident {
        kind: IdentKind::Doi,
        value: cendekia_sources::util::norm_doi(value),
    }
}

/// Galat bila DOI kosong.
pub fn require_doi(doi: Option<&str>) -> Result<String> {
    doi.map(|d| cendekia_sources::util::norm_doi(d))
        .filter(|d| !d.is_empty())
        .ok_or_else(|| Error::Invalid("DOI kosong".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doi_helpers_normalize_and_validate() {
        let id = doi_ident("https://doi.org/10.1000/ABC");
        assert_eq!(id.value, "10.1000/abc");
        assert_eq!(id.kind, IdentKind::Doi);
        assert_eq!(require_doi(Some("10.1000/ABC")).unwrap(), "10.1000/abc");
        assert!(require_doi(None).is_err());
        assert!(require_doi(Some("  ")).is_err());
    }
}
