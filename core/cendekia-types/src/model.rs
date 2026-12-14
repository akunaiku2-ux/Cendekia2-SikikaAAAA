use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Article,
    Book,
    Dataset,
    Thesis,
    Gov,
    Journal,
    Preprint,
    #[default]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentKind {
    Doi,
    Isbn,
    Arxiv,
    Pmid,
    Url,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ident {
    pub kind: IdentKind,
    pub value: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Relevance,
    Newest,
    MostCited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Id,
    En,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    pub text: String,
    pub kinds: Vec<Kind>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub lang: Option<String>,
    pub oa_only: bool,
    pub providers: Option<Vec<String>>,
    pub expand_cross_lang: bool,
    pub sort: Sort,
    pub page: u32,
    pub page_size: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorMeta {
    pub name: String,
    pub orcid: Option<String>,
    pub affiliation: Option<String>,
    pub country: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OaLocation {
    pub url: String,
    pub version: Option<String>,
    pub license: Option<String>,
    pub host: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Badge {
    pub kind: String,
    pub label: String,
}

/// Sumber tiap field: `field` (nama field Record) berasal dari `source` pada `fetched_at`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub field: String,
    pub source: String,
    pub fetched_at: i64,
}

/// Model rekaman lintas-sumber (dokumen koordinasi 6.2). Field yang tidak diketahui diabaikan saat parsing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub id_internal: String,
    pub kind: Kind,
    pub title: String,
    pub title_alt: Vec<String>,
    pub authors: Vec<AuthorMeta>,
    pub year: Option<i32>,
    pub date: Option<String>,
    pub venue: Option<String>,
    pub doi: Option<String>,
    pub isbn: Vec<String>,
    pub urls: Vec<String>,
    pub r#abstract: Option<String>,
    pub lang: Option<String>,
    pub subjects: Vec<String>,
    pub citation_count: Option<u64>,
    pub oa_status: Option<String>,
    pub oa_locations: Vec<OaLocation>,
    pub license: Option<String>,
    pub funders: Vec<String>,
    pub is_retracted: Option<bool>,
    pub retraction_info: Option<String>,
    pub source_ids: BTreeMap<String, String>,
    pub fetched_at: i64,
    pub provenance: Vec<Provenance>,
}

/// Deret data statistik (F08, F48, F49).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub id: String,
    pub title: String,
    pub unit: Option<String>,
    pub source: String,
    pub source_url: Option<String>,
    pub region: Option<Region>,
    pub points: Vec<(String, f64)>,
    pub license: Option<String>,
    pub fetched_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub code_bps: Option<String>,
    pub iso3: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetractionStatus {
    None,
    Retracted { notice_url: Option<String> },
    Corrected,
    ExpressionOfConcern,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkMeta {
    pub doi: String,
    pub title: Option<String>,
    pub year: Option<i32>,
    pub authors: Vec<AuthorMeta>,
    pub countries: Vec<String>,
    pub referenced_dois: Vec<String>,
    pub license: Option<String>,
    pub funders: Vec<String>,
    pub is_oa: Option<bool>,
    pub venue: Option<String>,
    pub kind: Option<String>,
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccessKind {
    OpenAccess,
    Repository,
    Preprint,
    CampusProxy,
    AuthorEmail,
    InterLibraryLoan,
    SimilarOpen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessOption {
    pub kind: AccessKind,
    pub url: Option<String>,
    pub version: Option<String>,
    pub license: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrichSet {
    pub badges: bool,
    pub retraction: bool,
    pub access: bool,
    pub funders: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enrichment {
    pub badges: Vec<Badge>,
    pub retraction: RetractionStatus,
    pub access: Vec<AccessOption>,
    pub funders: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThesisHit {
    pub id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<i32>,
    pub repo: String,
    pub url: String,
    pub doi: Option<String>,
    pub score: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortFile {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// Paket ekspor/impor satu domain (F53, F54). `schema_version` dicek sebelum impor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortBundle {
    pub schema_version: u32,
    pub domain: String,
    pub items: serde_json::Value,
    pub files: Vec<PortFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub a: String,
    pub b: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CslItem(pub serde_json::Value);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service {
    Bps,
    Core,
    SemanticScholar,
    Zotero,
    Spn,
    OpenAlex,
    Ai,
}

/// Kunci layanan milik pengguna. Tidak pernah ditampilkan di `Debug`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataSaver {
    pub enabled: bool,
    pub wifi_only: bool,
    pub no_remote_images: bool,
    pub max_download_mb: u32,
}

impl Default for DataSaver {
    fn default() -> Self {
        Self {
            enabled: false,
            wifi_only: true,
            no_remote_images: false,
            max_download_mb: 50,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportScope {
    pub since_unix: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeMode {
    SkipExisting,
    Overwrite,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub imported: u32,
    pub skipped: u32,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub dest_name: String,
    pub expected_mime: Option<String>,
    pub max_bytes: Option<u64>,
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Queued,
    Running {
        bytes_done: u64,
        bytes_total: Option<u64>,
    },
    Paused,
    Done {
        path: String,
        sha256: String,
    },
    Failed {
        reason: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexStatus {
    pub installed: bool,
    pub shard_count: u32,
    pub record_count: u64,
    pub built_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThesisFilter {
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    pub repo: Option<String>,
    pub kind: Option<Kind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeywordCount {
    pub keyword: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleInfo {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    BibTeX,
    Ris,
    CslJson,
    Csv,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependent {
    pub kind: String,
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRef {
    pub item_id: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceStatus {
    Loading,
    Ok { count: u32 },
    Error { reason: String },
    Timeout,
    Disabled,
}
