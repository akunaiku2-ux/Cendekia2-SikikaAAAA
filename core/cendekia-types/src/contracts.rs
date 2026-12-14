use crate::error::Result;
use crate::model::*;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Penerima hasil bertahap: UI menerima rekaman begitu sebuah sumber selesai.
pub trait ResultSink: Send + Sync {
    fn on_record(&self, source: &str, record: Record);
    fn on_source_status(&self, source: &str, status: SourceStatus);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHandle {
    pub id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct YearRange {
    pub from: i32,
    pub to: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndicatorCandidate {
    pub id: String,
    pub title: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseGuidance {
    pub summary: String,
    pub reuse_allowed: Option<bool>,
    pub attribution_required: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkHealth {
    Alive { status: u16 },
    Dead { status: Option<u16> },
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalQuery {
    pub issn: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalIndicators {
    pub listed: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FullText {
    pub format: String,
    pub url: Option<String>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreePassCards {
    pub summary: String,
    pub method: String,
    pub takeaway: String,
}

#[async_trait]
pub trait DiscoveryApi: Send + Sync {
    async fn search(&self, q: Query, sink: Arc<dyn ResultSink>) -> Result<SearchHandle>;
    async fn lookup(&self, id: Ident) -> Result<Option<Record>>;
    async fn enrich(&self, rec: &Record, want: EnrichSet) -> Result<Enrichment>;
}

#[async_trait]
pub trait AccessApi: Send + Sync {
    async fn resolve(&self, rec: &Record) -> Result<Vec<AccessOption>>;
    fn license_guidance(&self, license: &str) -> LicenseGuidance;
    async fn check_link(&self, url: &str) -> Result<LinkHealth>;
    async fn archive_lookup(&self, url: &str) -> Result<Option<String>>;
    async fn fulltext(&self, rec: &Record) -> Result<Option<FullText>>;
}

#[async_trait]
pub trait IntegrityApi: Send + Sync {
    async fn retraction_status(&self, dois: &[String])
        -> Result<HashMap<String, RetractionStatus>>;
    async fn work_meta(&self, dois: &[String]) -> Result<Vec<WorkMeta>>;
    async fn journal_check(&self, q: JournalQuery) -> Result<JournalIndicators>;
    async fn match_reference(&self, text: &str) -> Result<Vec<(Record, f32)>>;
}

#[async_trait]
pub trait DataApi: Send + Sync {
    async fn find_indicators(&self, text: &str) -> Result<Vec<IndicatorCandidate>>;
    async fn fetch_series(&self, c: &IndicatorCandidate, range: YearRange) -> Result<Vec<Series>>;
}

pub trait LibraryApi: Send + Sync {
    fn save_record(&self, rec: &Record, collection: Option<String>) -> Result<String>;
    fn all_dois(&self) -> Result<Vec<String>>;
    fn dependents_of(&self, doi: &str) -> Result<Vec<Dependent>>;
    fn library_snapshot(&self, collection: Option<&str>) -> Result<Vec<CslItem>>;
    fn all_links(&self) -> Result<Vec<LinkRef>>;
    fn attach_archive_url(&self, url: &str, archive_url: &str) -> Result<()>;
}

pub trait CitationApi: Send + Sync {
    fn styles(&self) -> Vec<StyleInfo>;
    #[allow(clippy::wrong_self_convention)] // nama dikunci oleh kontrak Lampiran A.2
    fn from_record(&self, rec: &Record) -> CslItem;
    fn bibliography(&self, items: &[CslItem], style: &str) -> Result<String>;
    fn in_text(&self, item: &CslItem, style: &str) -> Result<String>;
    fn export(&self, items: &[CslItem], fmt: ExportFormat) -> Result<Vec<u8>>;
}

#[async_trait]
pub trait ReadingApi: Send + Sync {
    async fn three_pass(&self, rec: &Record) -> Result<ThreePassCards>;
}

/// Indeks skripsi/tesis (F04, F28, F29, F10). Disediakan Agen 1.
pub trait IndexApi: Send + Sync {
    fn status(&self) -> IndexStatus;
    fn search_thesis(&self, q: &str, f: &ThesisFilter, limit: u32) -> Result<Vec<ThesisHit>>;
    fn similar_titles(&self, text: &str, limit: u32) -> Result<Vec<ThesisHit>>;
    fn keyword_stats(&self, topic: &str) -> Result<Vec<KeywordCount>>;
}

/// Kamus istilah id↔en (F06, F33). Disediakan Agen 1.
pub trait GlossaryApi: Send + Sync {
    fn expand(&self, term: &str, from: Lang, to: Lang) -> Vec<String>;
}

/// Antrean unduhan terjadwal (F45). Disediakan Agen 1.
pub trait DownloadApi: Send + Sync {
    fn enqueue(&self, req: DownloadRequest) -> Result<String>;
    fn status(&self, id: &str) -> Result<DownloadStatus>;
}

/// Pengaturan, kunci, dan identitas sopan (F55, F57). Disediakan Agen 1.
pub trait SettingsApi: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn secret(&self, service: Service) -> Option<Secret>;
    fn polite_email(&self) -> Option<String>;
    fn campus_proxy(&self) -> Option<String>;
    fn data_saver(&self) -> DataSaver;
}

/// Ekspor/impor/hapus per domain data. Tiap agen mengimplementasikan untuk datanya sendiri.
pub trait DataPorter: Send + Sync {
    fn domain(&self) -> &'static str;
    fn export(&self, scope: &ExportScope) -> Result<PortBundle>;
    fn import(&self, bundle: PortBundle, mode: MergeMode) -> Result<ImportReport>;
    fn wipe(&self) -> Result<()>;
}

/// Layanan agen lain yang dirakit oleh composition root (`cendekia-ffi::app`); `None` bila belum tersedia.
#[derive(Default)]
pub struct ForeignDeps {
    pub discovery: Option<Arc<dyn DiscoveryApi>>,
    pub access: Option<Arc<dyn AccessApi>>,
    pub integrity: Option<Arc<dyn IntegrityApi>>,
    pub data: Option<Arc<dyn DataApi>>,
    pub library: Option<Arc<dyn LibraryApi>>,
    pub citation: Option<Arc<dyn CitationApi>>,
    pub reading: Option<Arc<dyn ReadingApi>>,
}
