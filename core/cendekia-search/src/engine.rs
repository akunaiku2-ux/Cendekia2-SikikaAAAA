//! Orkestrasi fan-out (F06/F07): pencarian paralel ke semua penyedia aktif dengan batas
//! konkurensi, pelaporan bertahap ke `ResultSink`, dedup, RRF + BM25, urut, halaman.

use crate::dedup;
use crate::query::{self, QueryPlan};
use crate::rank::{self, RankedEntry};
use crate::store_ext;
use cendekia_sources::registry;
#[cfg(test)]
use cendekia_sources::MemorySettings;
use cendekia_sources::{Caps, Ctx, Provider, SettingsProvider};
use cendekia_types::{Error, Ident, Query, Record, Result, ResultSink, SearchHandle, SourceStatus};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;

/// Batas penyedia yang berjalan paralel (sopan terhadap perangkat & jaringan).
pub const MAX_CONCURRENCY: usize = 6;

/// Batas waktu satu penyedia (detik) sebelum dianggap `Timeout`.
pub const PROVIDER_TIMEOUT_SECS: u64 = 20;

/// Rencana + konfigurasi yang dipakai engine.
pub struct SearchEngine {
    pub providers: Vec<Arc<dyn Provider>>,
    pub ctx: Arc<Ctx>,
    pub store: Option<Arc<cendekia_store::Store>>,
    /// Penyedia tambahan (mis. repositori OAI dari Pengaturan → Sumber).
    pub extra: Vec<Arc<dyn Provider>>,
}

/// Hasil satu pencarian lengkap (setelah dedup + peringkat).
#[derive(Debug, Clone)]
pub struct SearchOutcome {
    pub handle: SearchHandle,
    pub plan: QueryPlan,
    /// Rekaman halaman ini (sudah diurut).
    pub entries: Vec<RankedEntry>,
    /// Total rekaman unik sebelum paginasi.
    pub total: usize,
    /// Status akhir tiap sumber.
    pub statuses: Vec<(String, SourceStatus)>,
    /// Waktu eksekusi total (ms).
    pub elapsed_ms: u64,
}

impl SearchEngine {
    pub fn new(providers: Vec<Arc<dyn Provider>>, ctx: Arc<Ctx>) -> Self {
        let store = ctx.store.clone();
        Self {
            providers,
            ctx,
            store,
            extra: Vec::new(),
        }
    }

    pub fn with_extra(mut self, extra: Vec<Arc<dyn Provider>>) -> Self {
        self.extra = extra;
        self
    }

    fn active_providers(&self, q: &Query) -> Vec<Arc<dyn Provider>> {
        let all: Vec<Arc<dyn Provider>> = self
            .providers
            .iter()
            .chain(self.extra.iter())
            .cloned()
            .collect();
        match &q.providers {
            Some(ids) if !ids.is_empty() => {
                let want: Vec<String> = ids.iter().map(|s| s.trim().to_ascii_lowercase()).collect();
                all.into_iter()
                    .filter(|p| {
                        want.iter()
                            .any(|w| w == p.id() || (w == "oai" && p.id().starts_with("oai")))
                    })
                    .collect()
            }
            _ => {
                let defaults = registry::default_provider_ids(&q.kinds);
                all.into_iter()
                    .filter(|p| {
                        if p.id().starts_with("oai_") && !self.extra.is_empty() {
                            return true;
                        }
                        defaults.contains(&p.id())
                    })
                    .collect()
            }
        }
    }

    fn status_for_error(provider: &dyn Provider, err: &Error) -> SourceStatus {
        match err {
            Error::Unavailable(msg) => {
                if msg.contains("butuh kunci")
                    || msg.contains("butuh kunci API")
                    || provider.capabilities().requires_key
                {
                    SourceStatus::Disabled
                } else {
                    SourceStatus::Error {
                        reason: msg.clone(),
                    }
                }
            }
            Error::Network(msg) => {
                if msg.to_ascii_lowercase().contains("timeout") {
                    SourceStatus::Timeout
                } else {
                    SourceStatus::Error {
                        reason: msg.clone(),
                    }
                }
            }
            Error::Invalid(msg) => SourceStatus::Error {
                reason: msg.clone(),
            },
            Error::Storage(msg) => SourceStatus::Error {
                reason: msg.clone(),
            },
        }
    }

    /// Menjalankan pencarian penuh. `sink` menerima rekaman mentah per sumber begitu tersedia.
    pub async fn run(&self, q: Query, sink: Arc<dyn ResultSink>) -> Result<SearchOutcome> {
        let started = std::time::Instant::now();
        let plan = query::plan(&q);
        let handle = store_ext::next_handle();

        // Kueri identitas murni: lookup langsung (tanpa pencarian teks).
        if plan.ident_only {
            let outcome = self.run_ident_only(&plan, sink, handle, started).await?;
            return Ok(outcome);
        }

        let providers = self.active_providers(&q);
        if providers.is_empty() {
            return Err(Error::Invalid("tidak ada sumber yang dipilih".into()));
        }
        for p in &providers {
            sink.on_source_status(p.id(), SourceStatus::Loading);
        }

        let provider_ids: Option<Vec<String>> = q.providers.clone();
        let base_query = plan.provider_query(&plan.search_text, provider_ids.clone());
        let expanded = query::expanded_query_text(&plan);
        let expanded_query = expanded
            .as_ref()
            .map(|t| plan.provider_query(t, provider_ids.clone()));

        let sem = Arc::new(Semaphore::new(MAX_CONCURRENCY));
        let mut set = tokio::task::JoinSet::new();
        for provider in providers.clone() {
            let ctx = self.ctx.clone();
            let sem = sem.clone();
            let base_q = base_query.clone();
            let exp_q = expanded_query.clone();
            set.spawn(async move {
                let _permit = sem.acquire_owned().await;
                let id = provider.id().to_string();
                let fut = async {
                    let mut recs = tokio::time::timeout(
                        Duration::from_secs(PROVIDER_TIMEOUT_SECS),
                        provider.search(&base_q, &ctx),
                    )
                    .await
                    .map_err(|_| Error::Network("timeout".into()))??;
                    if let Some(eq) = &exp_q {
                        if let Ok(more) = tokio::time::timeout(
                            Duration::from_secs(PROVIDER_TIMEOUT_SECS),
                            provider.search(eq, &ctx),
                        )
                        .await
                        .map_err(|_| Error::Network("timeout".into()))
                        {
                            recs.extend(more);
                        }
                    }
                    // Saring filter lokal (bahasa, tahun, OA) yang tidak dijamin penyedia.
                    recs = local_filter(recs, &base_q);
                    Ok::<Vec<Record>, Error>(recs)
                };
                let outcome = fut.await;
                (id, outcome)
            });
        }

        let mut per_source: Vec<(String, Vec<Record>)> = Vec::new();
        let mut statuses: Vec<(String, SourceStatus)> = Vec::new();
        let mut caps_map: HashMap<String, Caps> = HashMap::new();
        for p in &providers {
            caps_map.insert(p.id().to_string(), p.capabilities());
        }
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok((id, Ok(recs))) => {
                    let count = recs.len();
                    for r in &recs {
                        sink.on_record(&id, r.clone());
                    }
                    if caps_map.get(&id).map(|c| c.requires_key).unwrap_or(false) && count == 0 {
                        // Penyedia berkunci yang mengembalikan kosong tanpa galat dianggap nonaktif.
                        let st = SourceStatus::Ok { count: 0 };
                        sink.on_source_status(&id, st.clone());
                        statuses.push((id.clone(), st));
                    } else {
                        let st = SourceStatus::Ok { count };
                        sink.on_source_status(&id, st.clone());
                        statuses.push((id.clone(), st));
                    }
                    per_source.push((id, recs));
                }
                Ok((id, Err(e))) => {
                    let provider = providers.iter().find(|p| p.id() == id);
                    let st = match provider {
                        Some(p) => Self::status_for_error(p.as_ref(), &e),
                        None => SourceStatus::Error {
                            reason: e.to_string(),
                        },
                    };
                    sink.on_source_status(&id, st.clone());
                    statuses.push((id, st));
                }
                Err(join_err) => {
                    statuses.push((
                        "internal".to_string(),
                        SourceStatus::Error {
                            reason: format!("tugas gagal: {join_err}"),
                        },
                    ));
                }
            }
        }

        // Simpan status sumber (ringkas) untuk layar Pengaturan → Sumber.
        if let Some(store) = &self.store {
            for (id, st) in &statuses {
                if let Ok(js) = serde_json::to_string(st) {
                    let _ = store_ext::save_source_status(store, id, &js);
                }
            }
        }

        // Dedup → peta ID → BM25 → RRF → urut → halaman.
        let raw: Vec<Record> = per_source
            .iter()
            .flat_map(|(_, recs)| recs.iter().cloned())
            .collect();
        let clusters = dedup::cluster(raw);
        let merged: Vec<Record> = clusters.iter().map(dedup::merge_cluster).collect();
        let id_map = rank::map_ids_to_cluster(&clusters);
        let lists = rank::ranked_lists(&per_source);
        let bm25 = match &self.store {
            Some(store) => {
                let mut map: HashMap<String, f64> = HashMap::new();
                if let Ok(hits) = store_ext::fts_search(store, &plan.search_text, 200) {
                    for (id, score) in hits {
                        let final_id = id_map.get(&id).cloned().unwrap_or(id);
                        let e = map.entry(final_id).or_insert(0.0);
                        *e = e.max(score);
                    }
                }
                map
            }
            None => HashMap::new(),
        };
        let mut ranked = rank::rank_records(merged, &lists, &id_map, &bm25, plan.sort);
        // Filter pasca-dedup (bahasa/tahun/OA) memakai metadata gabungan.
        ranked.retain(|e| passes_filter(&e.record, &base_query));
        let total = ranked.len();
        let (page_entries, _) = rank::paginate(&ranked, plan.page, plan.page_size);

        // Simpan hasil halaman + kueri ke cache & riwayat.
        if let Some(store) = &self.store {
            let _ = store_ext::upsert_records(
                store,
                &page_entries
                    .iter()
                    .map(|e| e.record.clone())
                    .collect::<Vec<_>>(),
            );
            let _ = store_ext::record_history(store, &plan.text, 100);
        }
        // Urutkan status agar stabil.
        statuses.sort_by(|a, b| a.0.cmp(&b.0));

        Ok(SearchOutcome {
            handle,
            plan,
            entries: page_entries,
            total,
            statuses,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }

    /// Pencarian identitas murni: lookup paralel; hasil pertama yang berhasil dilaporkan.
    async fn run_ident_only(
        &self,
        plan: &QueryPlan,
        sink: Arc<dyn ResultSink>,
        handle: SearchHandle,
        started: std::time::Instant,
    ) -> Result<SearchOutcome> {
        let mut recs: Vec<Record> = Vec::new();
        let mut statuses: Vec<(String, SourceStatus)> = Vec::new();
        let all: Vec<Arc<dyn Provider>> = self
            .providers
            .iter()
            .chain(self.extra.iter())
            .cloned()
            .collect();
        for ident in &plan.idents {
            let mut found_any = false;
            for p in &all {
                match p.lookup(ident, &self.ctx).await {
                    Ok(Some(rec)) => {
                        sink.on_record(p.id(), rec.clone());
                        recs.push(rec);
                        statuses.push((p.id().to_string(), SourceStatus::Ok { count: 1 }));
                        found_any = true;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let st = Self::status_for_error(p.as_ref(), &e);
                        if !matches!(st, SourceStatus::Disabled) {
                            statuses.push((p.id().to_string(), st));
                        }
                    }
                }
            }
            if !found_any {
                statuses.push(("lookup".to_string(), SourceStatus::Ok { count: 0 }));
            }
        }
        let clusters = dedup::cluster(recs);
        let merged: Vec<Record> = clusters.iter().map(dedup::merge_cluster).collect();
        let id_map = rank::map_ids_to_cluster(&clusters);
        let mut ranked = rank::rank_records(merged, &[], &id_map, &HashMap::new(), plan.sort);
        ranked.retain(|e| passes_filter(&e.record, &plan.provider_query(&plan.search_text, None)));
        let total = ranked.len();
        let (page_entries, _) = rank::paginate(&ranked, plan.page, plan.page_size);
        if let Some(store) = &self.store {
            let _ = store_ext::upsert_records(
                store,
                &page_entries
                    .iter()
                    .map(|e| e.record.clone())
                    .collect::<Vec<_>>(),
            );
            let _ = store_ext::record_history(store, &plan.text, 100);
        }
        statuses.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(SearchOutcome {
            handle,
            plan: plan.clone(),
            entries: page_entries,
            total,
            statuses,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }
}

fn local_filter(recs: Vec<Record>, q: &Query) -> Vec<Record> {
    recs.into_iter().filter(|r| passes_filter(r, q)).collect()
}

/// Filter lokal: tahun, bahasa (bila diketahui), OA (bila diminta), jenis (bila ada).
pub fn passes_filter(r: &Record, q: &Query) -> bool {
    if let (Some(yf), Some(y)) = (q.year_from, r.year) {
        if y < yf {
            return false;
        }
    }
    if let (Some(yt), Some(y)) = (q.year_to, r.year) {
        if y > yt {
            return false;
        }
    }
    if q.oa_only {
        let open = r
            .oa_status
            .as_deref()
            .map(|s| s != "closed")
            .unwrap_or(false)
            || !r.oa_locations.is_empty();
        if !open {
            return false;
        }
    }
    if let Some(lang) = q
        .lang
        .as_ref()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty())
    {
        if let Some(rl) = r.lang.as_ref().map(|l| l.trim().to_ascii_lowercase()) {
            let norm_rl = match rl.as_str() {
                "in" | "ind" | "indonesian" | "indonesia" => "id".to_string(),
                "eng" | "english" => "en".to_string(),
                other => other.to_string(),
            };
            let want = lang.chars().take(2).collect::<String>();
            let have = norm_rl.chars().take(2).collect::<String>();
            if !have.is_empty() && !want.is_empty() && have != want {
                return false;
            }
        }
    }
    if !q.kinds.is_empty() && !q.kinds.contains(&r.kind) {
        // Jangan buang data yang jenisnya tidak pasti dari OAI (`Other`) bila artikel diminta.
        if !(r.kind == cendekia_types::Kind::Other
            && q.kinds.contains(&cendekia_types::Kind::Article))
        {
            return false;
        }
    }
    true
}

/// Identitas apa pun yang didukung semua penyedia (dipakai `DiscoveryApi::lookup`).
pub async fn lookup_all(
    providers: &[Arc<dyn Provider>],
    ctx: &Ctx,
    ident: &Ident,
) -> Result<Option<Record>> {
    let mut found: Vec<Record> = Vec::new();
    let mut last_err: Option<Error> = None;
    for p in providers {
        if !p.capabilities().lookup_by_id {
            continue;
        }
        match p.lookup(ident, ctx).await {
            Ok(Some(r)) => found.push(r),
            Ok(None) => {}
            Err(e) => last_err = Some(e),
        }
    }
    if found.is_empty() {
        if let Some(e) = last_err {
            // 404 dari sumber tertentu bukan galat fatal bila sumber lain juga tidak punya.
            if !matches!(e, Error::Unavailable(_)) {
                return Err(e);
            }
        }
        return Ok(None);
    }
    let merged = dedup::dedup(found);
    Ok(merged.into_iter().next())
}

/// Penerima hasil kosong (tanpa UI) untuk pencarian latar (alert, pratinjau).
pub struct NullSink;

impl ResultSink for NullSink {
    fn on_record(&self, _source: &str, _record: Record) {}
    fn on_source_status(&self, _source: &str, _status: SourceStatus) {}
}

/// Memastikan pengaturan memiliki email sopan (helper untuk UI/uji).
pub fn has_polite_email(settings: &dyn SettingsProvider) -> bool {
    settings
        .polite_email()
        .map(|e| e.contains('@'))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use cendekia_sources::{Caps, Provider};
    use cendekia_types::{AuthorMeta, Kind, OaLocation, Provenance, Sort};
    use std::sync::Mutex;

    struct FixedProvider {
        id: &'static str,
        recs: Vec<Record>,
        fail: bool,
        delay_ms: u64,
    }

    #[async_trait]
    impl Provider for FixedProvider {
        fn id(&self) -> &'static str {
            self.id
        }
        fn kinds(&self) -> &'static [Kind] {
            &[Kind::Article, Kind::Book]
        }
        fn capabilities(&self) -> Caps {
            Caps {
                search: true,
                lookup_by_id: true,
                citations: false,
                oa_locations: false,
                requires_key: false,
            }
        }
        async fn search(&self, _q: &Query, _ctx: &Ctx) -> Result<Vec<Record>> {
            if self.delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.delay_ms)).await;
            }
            if self.fail {
                return Err(Error::Network("HTTP 503".into()));
            }
            Ok(self.recs.clone())
        }
        async fn lookup(&self, _id: &Ident, _ctx: &Ctx) -> Result<Option<Record>> {
            Ok(self.recs.first().cloned())
        }
    }

    #[derive(Default)]
    struct CollectSink {
        records: Mutex<Vec<(String, Record)>>,
        statuses: Mutex<Vec<(String, SourceStatus)>>,
    }

    impl ResultSink for CollectSink {
        fn on_record(&self, source: &str, record: Record) {
            self.records
                .lock()
                .unwrap()
                .push((source.to_string(), record));
        }
        fn on_source_status(&self, source: &str, status: SourceStatus) {
            self.statuses
                .lock()
                .unwrap()
                .push((source.to_string(), status));
        }
    }

    fn ctx() -> Arc<Ctx> {
        let http = Arc::new(
            cendekia_net::HttpClient::new(
                cendekia_net::NetConfig::new("Cendekia/test".into()),
                None,
            )
            .expect("http"),
        );
        Arc::new(Ctx::new(http, None, Arc::new(MemorySettings::default())))
    }

    fn record(id: &str, title: &str, doi: Option<&str>, source: &str) -> Record {
        let mut r = Record {
            id_internal: id.to_string(),
            kind: Kind::Article,
            title: title.to_string(),
            doi: doi.map(str::to_string),
            year: Some(2021),
            authors: vec![AuthorMeta {
                name: "Siti Aminah".into(),
                ..Default::default()
            }],
            urls: vec![format!("https://x.test/{id}")],
            oa_locations: vec![OaLocation {
                url: format!("https://x.test/{id}.pdf"),
                ..Default::default()
            }],
            oa_status: Some("gold".into()),
            fetched_at: 1,
            provenance: vec![Provenance {
                field: "all".into(),
                source: source.to_string(),
                fetched_at: 1,
            }],
            ..Default::default()
        };
        r.source_ids.insert(source.to_string(), id.to_string());
        r
    }

    fn query(text: &str) -> Query {
        Query {
            text: text.to_string(),
            kinds: vec![],
            year_from: None,
            year_to: None,
            lang: None,
            oa_only: false,
            providers: Some(vec!["alpha".into(), "beta".into()]),
            expand_cross_lang: false,
            sort: Sort::Relevance,
            page: 1,
            page_size: 10,
        }
    }

    #[tokio::test]
    async fn fanout_dedups_ranks_and_reports_sink() {
        let alpha = Arc::new(FixedProvider {
            id: "alpha",
            recs: vec![
                record("a1", "Kredit Mikro Aceh", Some("10.1000/abc"), "alpha"),
                record("a2", "Padi Sawah", None, "alpha"),
            ],
            fail: false,
            delay_ms: 20,
        });
        let beta = Arc::new(FixedProvider {
            id: "beta",
            recs: vec![record(
                "b1",
                "Kredit Mikro Aceh",
                Some("10.1000/abc"),
                "beta",
            )],
            fail: false,
            delay_ms: 5,
        });
        let engine = SearchEngine::new(vec![alpha, beta], ctx());
        let sink = Arc::new(CollectSink::default());
        let out = engine
            .run(query("kredit mikro"), sink.clone())
            .await
            .expect("run");
        assert_eq!(out.total, 2);
        assert_eq!(out.entries.len(), 2);
        // Rekaman dengan DOI sama digabung: 1 klaster dari 2 sumber → skor RRF lebih tinggi.
        assert_eq!(out.entries[0].record.id_internal, "doi:10.1000/abc");
        assert_eq!(out.entries[0].sources.len(), 2);
        assert!(out.entries[0].score > out.entries[1].score);
        // Sink mendapat rekaman mentah semua sumber.
        let recs = sink.records.lock().unwrap();
        assert_eq!(recs.len(), 3);
        let statuses = sink.statuses.lock().unwrap();
        assert!(statuses
            .iter()
            .any(|(s, st)| s == "alpha" && *st == SourceStatus::Ok { count: 2 }));
        assert!(statuses
            .iter()
            .any(|(s, st)| s == "beta" && *st == SourceStatus::Ok { count: 1 }));
    }

    #[tokio::test]
    async fn failed_provider_reports_error_status_and_others_survive() {
        let alpha = Arc::new(FixedProvider {
            id: "alpha",
            recs: vec![],
            fail: true,
            delay_ms: 0,
        });
        let beta = Arc::new(FixedProvider {
            id: "beta",
            recs: vec![record("b1", "Kredit Mikro Aceh", None, "beta")],
            fail: false,
            delay_ms: 0,
        });
        let engine = SearchEngine::new(vec![alpha, beta], ctx());
        let sink = Arc::new(CollectSink::default());
        let out = engine
            .run(query("kredit"), sink.clone())
            .await
            .expect("run");
        assert_eq!(out.total, 1);
        let statuses = sink.statuses.lock().unwrap();
        assert!(statuses
            .iter()
            .any(|(s, st)| s == "alpha" && matches!(st, SourceStatus::Error { .. })));
    }

    #[tokio::test]
    async fn ident_only_query_uses_lookup() {
        let alpha = Arc::new(FixedProvider {
            id: "alpha",
            recs: vec![record(
                "a1",
                "Kredit Mikro Aceh",
                Some("10.1000/abc"),
                "alpha",
            )],
            fail: false,
            delay_ms: 0,
        });
        let engine = SearchEngine::new(vec![alpha], ctx());
        let sink = Arc::new(CollectSink::default());
        let mut q = query("10.1000/ABC");
        q.providers = None;
        q.expand_cross_lang = false;
        let out = engine.run(q, sink).await.expect("run");
        assert!(out.plan.ident_only);
        assert_eq!(out.total, 1);
        assert_eq!(out.entries[0].record.doi.as_deref(), Some("10.1000/abc"));
    }

    #[test]
    fn local_filters_apply_year_oa_lang_kind() {
        let r = record("x", "T", None, "s");
        let mut q = query("t");
        q.year_from = Some(2022);
        assert!(!passes_filter(&r, &q));
        q.year_from = Some(2020);
        q.year_to = Some(2021);
        assert!(passes_filter(&r, &q));
        q.oa_only = true;
        assert!(passes_filter(&r, &q));
        let mut closed = r.clone();
        closed.oa_status = Some("closed".into());
        closed.oa_locations.clear();
        assert!(!passes_filter(&closed, &q));
        q.oa_only = false;
        q.kinds = vec![Kind::Book];
        assert!(!passes_filter(&r, &q));
    }

    #[tokio::test]
    async fn empty_provider_selection_is_invalid() {
        let alpha = Arc::new(FixedProvider {
            id: "alpha",
            recs: vec![],
            fail: false,
            delay_ms: 0,
        });
        let engine = SearchEngine::new(vec![alpha], ctx());
        let mut q = query("x");
        q.providers = Some(vec!["nope".into()]);
        let sink = Arc::new(CollectSink::default());
        assert!(engine.run(q, sink).await.is_err());
    }

    #[test]
    fn polite_email_detection_requires_at_sign() {
        let empty = MemorySettings::default();
        assert!(!has_polite_email(&empty));
        let with = MemorySettings::with_email("a@b.id");
        assert!(has_polite_email(&with));
        let bad = MemorySettings::with_email("bukan-email");
        assert!(!has_polite_email(&bad));
    }
}
