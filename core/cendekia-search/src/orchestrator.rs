//! `DiscoveryEngine`: implementasi `DiscoveryApi` yang menyatukan penyedia (`cendekia-sources`),
//! `AccessApi` (`cendekia-access`), `IntegrityApi` (`cendekia-quality`), dan cache SQLite `disc_*`.
//! Juga menjalankan alert berkala (F43) dan menyediakan data untuk layar Pengaturan → Sumber.

use crate::engine::{SearchEngine, SearchOutcome};
use crate::query;
use crate::store_ext;
use async_trait::async_trait;
use cendekia_sources::oai_repositories::{self, RepoEntry};
use cendekia_sources::registry;
use cendekia_sources::{Ctx, Provider};
use cendekia_types::{
    AccessApi, AccessOption, Badge, DiscoveryApi, EnrichSet, Enrichment, Error, Ident, IdentKind,
    IntegrityApi, Query, Record, Result, ResultSink, RetractionStatus, SearchHandle, SourceStatus,
    WorkMeta,
};
use std::sync::Arc;

/// Mesin penemuan lengkap.
pub struct DiscoveryEngine {
    pub ctx: Arc<Ctx>,
    pub access: Arc<dyn AccessApi>,
    pub integrity: Arc<dyn IntegrityApi>,
    pub oai_repos: Vec<RepoEntry>,
    search: SearchEngine,
}

impl DiscoveryEngine {
    pub fn new(
        ctx: Arc<Ctx>,
        access: Arc<dyn AccessApi>,
        integrity: Arc<dyn IntegrityApi>,
        oai_repos: Vec<RepoEntry>,
    ) -> Self {
        let providers = registry::all();
        let extra: Vec<Arc<dyn Provider>> = oai_repos
            .iter()
            .filter(|r| r.is_alive())
            .map(|r| Arc::new(oai_repositories::provider_for(r)) as Arc<dyn Provider>)
            .collect();
        let search = SearchEngine::new(providers, ctx.clone()).with_extra(extra);
        Self {
            ctx,
            access,
            integrity,
            oai_repos,
            search,
        }
    }

    /// Membaca daftar repositori dari JSON (berkas `data/oai_repositories.json` atau kurasi).
    pub fn oai_repos_from_json(json: &str) -> Vec<RepoEntry> {
        oai_repositories::parse_repositories(json).unwrap_or_default()
    }

    /// Penyedia aktif (untuk diagnostik/uji).
    pub fn providers(&self) -> &[Arc<dyn Provider>] {
        &self.search.providers
    }

    /// Menjalankan pencarian dan mengembalikan hasil lengkap (untuk FFI: daftar rekaman + status).
    pub async fn search_outcome(
        &self,
        q: Query,
        sink: Arc<dyn ResultSink>,
    ) -> Result<SearchOutcome> {
        self.search.run(q, sink).await
    }

    /// Membaca rekaman dari cache atau jaringan berdasarkan `id_internal`.
    pub async fn record_by_id(&self, id_internal: &str) -> Result<Option<Record>> {
        if let Some(store) = &self.ctx.store {
            if let Some(rec) = store_ext::get_record(store, id_internal)? {
                return Ok(Some(rec));
            }
        }
        if let Some(doi) = id_internal.strip_prefix("doi:") {
            return self
                .lookup(Ident {
                    kind: IdentKind::Doi,
                    value: doi.to_string(),
                })
                .await;
        }
        if let Some(isbn) = id_internal.strip_prefix("isbn:") {
            return self
                .lookup(Ident {
                    kind: IdentKind::Isbn,
                    value: isbn.to_string(),
                })
                .await;
        }
        Ok(None)
    }

    /// Menjalankan satu alert: cari ulang kueri tersimpan, kembalikan rekaman yang belum pernah
    /// dilihat alert ini (F43).
    pub async fn run_alert(&self, alert_id: &str, saved_query: &Query) -> Result<Vec<Record>> {
        let sink: Arc<dyn ResultSink> = Arc::new(crate::engine::NullSink);
        let outcome = self.search.run(saved_query.clone(), sink).await?;
        let mut fresh: Vec<Record> = Vec::new();
        for e in outcome.entries {
            let is_new = match &self.ctx.store {
                Some(store) => store_ext::mark_seen(store, alert_id, &e.record.id_internal)?,
                None => true,
            };
            if is_new {
                fresh.push(e.record);
            }
        }
        if let Some(store) = &self.ctx.store {
            store_ext::touch_alert(store, alert_id)?;
        }
        Ok(fresh)
    }

    /// Daftar sumber + status terakhir untuk layar Pengaturan → Sumber.
    pub fn source_statuses(&self) -> Result<Vec<(String, SourceStatus)>> {
        let Some(store) = &self.ctx.store else {
            return Ok(Vec::new());
        };
        let rows = store_ext::source_statuses(store)?;
        Ok(rows
            .into_iter()
            .map(|(id, js, _)| {
                let st =
                    serde_json::from_str::<SourceStatus>(&js).unwrap_or(SourceStatus::Disabled);
                (id, st)
            })
            .collect())
    }

    /// Urutan prioritas sumber tersimpan (indeks 0 = paling diutamakan); kosong = bawaan.
    pub fn source_order(&self) -> Result<Vec<String>> {
        match &self.ctx.store {
            Some(store) => store_ext::source_order(store),
            None => Ok(Vec::new()),
        }
    }

    /// Menyimpan urutan prioritas sumber (dipakai fan-out pada pencarian berikutnya).
    pub fn set_source_order(&self, ids: &[String]) -> Result<()> {
        let Some(store) = &self.ctx.store else {
            return Err(Error::Storage("penyimpanan belum tersedia".into()));
        };
        store_ext::set_source_order(store, ids)
    }

    /// Sumber yang dinonaktifkan pengguna.
    pub fn disabled_sources(&self) -> Result<Vec<String>> {
        match &self.ctx.store {
            Some(store) => store_ext::disabled_sources(store),
            None => Ok(Vec::new()),
        }
    }

    /// Menyalakan/mematikan satu sumber di preferensi.
    pub fn set_source_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let Some(store) = &self.ctx.store else {
            return Err(Error::Storage("penyimpanan belum tersedia".into()));
        };
        store_ext::set_source_enabled(store, id, enabled)
    }

    /// Batas waktu per penyedia (detik, 5–60; default 20).
    pub fn source_timeout_secs(&self) -> Result<u64> {
        match &self.ctx.store {
            Some(store) => store_ext::source_timeout(store),
            None => Ok(store_ext::DEFAULT_SOURCE_TIMEOUT_SECS),
        }
    }

    /// Menyimpan batas waktu per penyedia (dijepit 5–60 detik).
    pub fn set_source_timeout_secs(&self, seconds: u64) -> Result<u64> {
        let Some(store) = &self.ctx.store else {
            return Err(Error::Storage("penyimpanan belum tersedia".into()));
        };
        store_ext::set_source_timeout(store, seconds)
    }

    /// Daftar sumber terurut prioritas + penanda aktif untuk layar Pengaturan → Sumber.
    pub fn ordered_source_infos(&self) -> Result<Vec<cendekia_sources::registry::SourceInfo>> {
        let mut infos = registry::source_infos();
        let order = self.source_order()?;
        let disabled = self.disabled_sources()?;
        if !order.is_empty() {
            infos.sort_by_key(|s| {
                order
                    .iter()
                    .position(|o| o.as_str() == s.id)
                    .unwrap_or(order.len())
            });
        }
        // Sumber nonaktif dipindahkan ke bawah tanpa mengubah urutan relatif.
        infos.sort_by_key(|s| disabled.iter().any(|d| d.as_str() == s.id));
        Ok(infos)
    }
}

#[async_trait]
impl DiscoveryApi for DiscoveryEngine {
    async fn search(&self, q: Query, sink: Arc<dyn ResultSink>) -> Result<SearchHandle> {
        let outcome = self.search.run(q, sink).await?;
        Ok(outcome.handle)
    }

    async fn lookup(&self, id: Ident) -> Result<Option<Record>> {
        // Cache dulu.
        if let Some(store) = &self.ctx.store {
            let cache_id = match id.kind {
                IdentKind::Doi => Some(format!("doi:{}", id.value.trim().to_ascii_lowercase())),
                IdentKind::Isbn => crate::ident::norm_isbn(&id.value).map(|i| format!("isbn:{i}")),
                IdentKind::Arxiv => Some(format!(
                    "arxiv:{}",
                    crate::ident::strip_version(id.value.trim())
                )),
                IdentKind::Internal => Some(id.value.trim().to_string()),
                _ => None,
            };
            if let Some(cid) = &cache_id {
                if let Some(rec) = store_ext::get_record(store, cid)? {
                    return Ok(Some(rec));
                }
            }
        }
        let all: Vec<Arc<dyn Provider>> = self
            .search
            .providers
            .iter()
            .chain(self.search.extra.iter())
            .cloned()
            .collect();
        let found = crate::engine::lookup_all(&all, &self.ctx, &id).await?;
        if let (Some(store), Some(rec)) = (&self.ctx.store, &found) {
            let _ = store_ext::upsert_record(store, rec);
        }
        Ok(found)
    }

    async fn enrich(&self, rec: &Record, want: EnrichSet) -> Result<Enrichment> {
        let mut out = Enrichment {
            badges: Vec::new(),
            retraction: RetractionStatus::None,
            access: Vec::new(),
            funders: rec.funders.clone(),
        };
        // Retraksi.
        let dois: Vec<String> = rec
            .doi
            .iter()
            .cloned()
            .chain(rec.source_ids.get("crossref").cloned())
            .collect();
        if want.retraction || want.badges {
            if !dois.is_empty() {
                if let Ok(map) = self.integrity.retraction_status(&[dois[0].clone()]).await {
                    if let Some(st) = map.values().next() {
                        out.retraction = st.clone();
                    }
                }
            }
            if matches!(out.retraction, RetractionStatus::None) && rec.is_retracted == Some(true) {
                out.retraction = RetractionStatus::Retracted {
                    notice_url: rec.retraction_info.clone(),
                };
            }
        }
        if want.badges {
            out.badges = compute_badges(rec, &out.retraction);
        }
        if want.access {
            if let Ok(opts) = self.access.resolve(rec).await {
                out.access = opts;
            }
        }
        if want.funders && out.funders.is_empty() {
            if let Some(doi) = &rec.doi {
                if let Ok(Some(meta)) = self.work_meta_for(doi).await {
                    out.funders = meta.funders;
                }
            }
        }
        Ok(out)
    }
}

impl DiscoveryEngine {
    async fn work_meta_for(&self, doi: &str) -> Result<Option<WorkMeta>> {
        let list = self.integrity.work_meta(&[doi.to_string()]).await?;
        Ok(list.into_iter().next())
    }
}

/// Lencana kredibilitas F14 (tanpa skor tunggal): OA, jenis, sitasi, domain, retraksi, pratinjau.
pub fn compute_badges(rec: &Record, retraction: &RetractionStatus) -> Vec<Badge> {
    let mut out: Vec<Badge> = Vec::new();
    if let Some(oa) = &rec.oa_status {
        let label = match oa.to_ascii_lowercase().as_str() {
            "gold" => "Akses terbuka (gold)",
            "green" => "Akses terbuka (green)",
            "hybrid" => "Akses terbuka (hybrid)",
            "bronze" => "Akses terbuka (bronze)",
            "closed" => "Tertutup",
            _ => "Akses terbuka",
        };
        if label != "Tertutup" {
            out.push(Badge {
                kind: "oa".into(),
                label: label.to_string(),
            });
        }
    }
    if let Some(cc) = &rec.license {
        let label = cendekia_sources::license::label_from_raw(cc);
        if label.starts_with("CC") {
            out.push(Badge {
                kind: "license".into(),
                label,
            });
        }
    }
    if rec.isbn.iter().any(|i| crate::ident::isbn_valid(i)) {
        out.push(Badge {
            kind: "isbn".into(),
            label: "ISBN terverifikasi".into(),
        });
    }
    if let Some(c) = rec.citation_count {
        if c > 0 {
            out.push(Badge {
                kind: "citations".into(),
                label: format!("{c} sitasi"),
            });
        }
    }
    for s in rec.source_ids.keys() {
        if s == "doaj" {
            out.push(Badge {
                kind: "doaj".into(),
                label: "Jurnal DOAJ".into(),
            });
            break;
        }
    }
    match retraction {
        RetractionStatus::Retracted { .. } => out.push(Badge {
            kind: "retracted".into(),
            label: "RETRAKSI".into(),
        }),
        RetractionStatus::Corrected => out.push(Badge {
            kind: "corrected".into(),
            label: "Ada koreksi".into(),
        }),
        RetractionStatus::ExpressionOfConcern => out.push(Badge {
            kind: "concern".into(),
            label: "Perhatian (expression of concern)".into(),
        }),
        RetractionStatus::None => {}
    }
    out
}

/// Mengurai `Query` dari JSON tersimpan (untuk pencarian tersimpan / alert).
pub fn query_from_json(json: &str) -> Result<Query> {
    serde_json::from_str::<Query>(json).map_err(|e| Error::Invalid(format!("kueri tersimpan: {e}")))
}

/// Ringkasan `AccessOption` untuk UI (label ikon akses).
pub fn primary_access(options: &[AccessOption]) -> Option<&AccessOption> {
    options.first()
}

/// Memastikan kunci `discovery_alert_hours` tersedia di preferensi (default 12 jam).
pub fn alert_hours_from_pref(store: &cendekia_store::Store) -> i64 {
    store_ext::get_pref(store, "discovery_alert_hours")
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .map(|h| h.clamp(1, 24 * 7))
        .unwrap_or(12)
}

/// Membuat `Query` dari hasil `query::plan` (untuk dipakai ulang saat alert berjalan).
pub fn planned_query(plan: &query::QueryPlan, providers: Option<Vec<String>>) -> Query {
    plan.provider_query(&plan.search_text, providers)
}

/// Konstanta default jumlah hari sebelum cache rekaman dibersihkan.
pub const RECORD_CACHE_DAYS: i64 = 30;

/// Membersihkan cache rekaman lama (dipanggil worker periodik).
pub fn prune_old_records(store: &cendekia_store::Store) -> Result<usize> {
    let cutoff = cendekia_net::now_unix() - RECORD_CACHE_DAYS * 86_400;
    store_ext::prune_records(store, cutoff)
}

/// Helper: jumlah rekaman di cache.
pub fn cached_record_count(store: &cendekia_store::Store) -> Result<i64> {
    store
        .with_conn(|conn| conn.query_row("SELECT COUNT(*) FROM disc_records", [], |r| r.get(0)))
        .map_err(|e| Error::Storage(e.to_string()))
}

/// Membaca semua query tersimpan sebagai `SavedSearch` yang dapat dijalankan.
pub fn saved_search_queries(
    store: &cendekia_store::Store,
) -> Result<Vec<(store_ext::SavedSearch, Option<Query>)>> {
    Ok(store_ext::saved_searches(store)?
        .into_iter()
        .map(|s| {
            let q = query_from_json(&s.query_json).ok();
            (s, q)
        })
        .collect())
}

/// Menyimpan kueri tersimpan + alert dari `Query`.
pub fn save_query_with_alert(
    store: &cendekia_store::Store,
    name: &str,
    q: &Query,
    every_hours: Option<i64>,
) -> Result<store_ext::SavedSearch> {
    let json = serde_json::to_string(q).map_err(|e| Error::Invalid(e.to_string()))?;
    let saved = store_ext::save_search(store, name, &q.text, &json)?;
    if let Some(h) = every_hours {
        store_ext::upsert_alert(store, &saved.id, h, true)?;
        store_ext::set_pref(store, "discovery_alert_hours", &h.to_string())?;
    }
    Ok(saved)
}

/// Menjalankan semua alert aktif yang sudah jatuh tempo (dipanggil worker F43).
pub async fn run_due_alerts(engine: &DiscoveryEngine) -> Result<Vec<(String, Vec<Record>)>> {
    let Some(store) = &engine.ctx.store else {
        return Ok(Vec::new());
    };
    let now = cendekia_net::now_unix();
    let saved = store_ext::saved_searches(store)?;
    let alerts = store_ext::alerts(store)?;
    let mut out: Vec<(String, Vec<Record>)> = Vec::new();
    for alert in alerts {
        if !alert.enabled {
            continue;
        }
        let due = match alert.last_run_at {
            Some(last) => now - last >= alert.every_hours * 3600,
            None => true,
        };
        if !due {
            continue;
        }
        let Some(s) = saved.iter().find(|s| s.id == alert.saved_id) else {
            continue;
        };
        let q = match query_from_json(&s.query_json) {
            Ok(q) => q,
            Err(_) => continue,
        };
        let fresh = engine.run_alert(&alert.id, &q).await?;
        if !fresh.is_empty() {
            out.push((alert.id.clone(), fresh));
        }
    }
    Ok(out)
}

/// Mengosongkan seluruh penyimpanan penemuan (dipanggil `DataPorter::wipe`).
pub fn wipe_discovery(store: &cendekia_store::Store) -> Result<()> {
    store_ext::wipe_all(store)
}

/// Mengambil rekaman dari cache yang belum kedaluwarsa (TTL metadata 7 hari).
pub fn cached_fresh_record(
    store: &cendekia_store::Store,
    id: &str,
    max_age_secs: i64,
) -> Result<Option<Record>> {
    let now = cendekia_net::now_unix();
    match store_ext::get_record(store, id)? {
        Some(r) if now - r.fetched_at <= max_age_secs => Ok(Some(r)),
        _ => Ok(None),
    }
}

/// Tanggal kedaluwarsa cache standar (7 hari).
pub const CACHE_TTL_SECS: i64 = 7 * 86_400;

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_types::{Kind, OaLocation, Provenance, RetractionStatus};

    fn rec(oa: Option<&str>, cites: Option<u64>, license: Option<&str>) -> Record {
        Record {
            id_internal: "x".into(),
            kind: Kind::Article,
            title: "Judul".into(),
            oa_status: oa.map(str::to_string),
            citation_count: cites,
            license: license.map(str::to_string),
            isbn: vec![],
            oa_locations: vec![],
            fetched_at: 1,
            provenance: vec![Provenance {
                field: "all".into(),
                source: "openalex".into(),
                fetched_at: 1,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn badges_cover_oa_license_citations_and_retraction() {
        let r = rec(
            Some("gold"),
            Some(12),
            Some("https://creativecommons.org/licenses/by/4.0/"),
        );
        let badges = compute_badges(
            &r,
            &RetractionStatus::Retracted {
                notice_url: Some("https://retraction.test/x".into()),
            },
        );
        assert!(badges.iter().any(|b| b.kind == "oa"));
        assert!(badges
            .iter()
            .any(|b| b.kind == "license" && b.label == "CC BY 4.0"));
        assert!(badges
            .iter()
            .any(|b| b.kind == "citations" && b.label == "12 sitasi"));
        assert!(badges
            .iter()
            .any(|b| b.kind == "retracted" && b.label == "RETRAKSI"));
        let closed = rec(Some("closed"), None, None);
        let b2 = compute_badges(&closed, &RetractionStatus::None);
        assert!(!b2.iter().any(|b| b.kind == "oa"));
        assert!(b2.is_empty());
        let corrected = compute_badges(&rec(None, None, None), &RetractionStatus::Corrected);
        assert!(corrected.iter().any(|b| b.kind == "corrected"));
        let concern = compute_badges(
            &rec(None, None, None),
            &RetractionStatus::ExpressionOfConcern,
        );
        assert!(concern.iter().any(|b| b.kind == "concern"));
    }

    #[test]
    fn badges_doaj_and_isbn() {
        let mut r = rec(Some("gold"), None, None);
        r.source_ids.insert("doaj".into(), "x".into());
        r.isbn = vec!["9783161484100".into()];
        r.kind = Kind::Book;
        let b = compute_badges(&r, &RetractionStatus::None);
        assert!(b.iter().any(|x| x.kind == "doaj"));
        assert!(b.iter().any(|x| x.kind == "isbn"));
    }

    #[test]
    fn query_roundtrip_json() {
        let q = Query {
            text: "kredit mikro".into(),
            kinds: vec![Kind::Article],
            year_from: Some(2020),
            year_to: None,
            lang: Some("id".into()),
            oa_only: true,
            providers: Some(vec!["openalex".into()]),
            expand_cross_lang: true,
            sort: cendekia_types::Sort::Newest,
            page: 1,
            page_size: 20,
        };
        let json = serde_json::to_string(&q).unwrap();
        let back = query_from_json(&json).unwrap();
        assert_eq!(back, q);
        assert!(query_from_json("bukan json").is_err());
    }

    #[test]
    fn access_primary_is_first_option() {
        let opts = vec![AccessOption {
            kind: cendekia_types::AccessKind::OpenAccess,
            url: Some("https://x.test/a.pdf".into()),
            version: None,
            license: None,
            label: "Akses terbuka".into(),
        }];
        assert_eq!(
            primary_access(&opts).map(|o| o.label.as_str()),
            Some("Akses terbuka")
        );
        assert!(primary_access(&[]).is_none());
    }

    #[test]
    fn compute_badges_ignores_closed_oa_location_with_no_license() {
        let mut r = rec(None, None, None);
        r.oa_locations = vec![OaLocation {
            url: "https://x".into(),
            ..Default::default()
        }];
        let b = compute_badges(&r, &RetractionStatus::None);
        assert!(b.is_empty());
    }
}
