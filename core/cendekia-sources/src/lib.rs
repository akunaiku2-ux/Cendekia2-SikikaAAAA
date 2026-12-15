//! Penyedia sumber (Agen 2). Satu berkas per sumber; menambah sumber = satu berkas + satu baris
//! registrasi di [`registry::all`]. Semua panggilan memakai `HttpClient` milik `cendekia-net`.

pub mod arxiv;
pub mod bps;
pub mod ckan;
pub mod core;
pub mod crossref;
pub mod datacite;
pub mod dataverse;
pub mod doab;
pub mod doaj;
pub mod europepmc;
pub mod gutenberg;
pub mod jats;
pub mod license;
pub mod oai;
pub mod oai_repositories;
pub mod openalex;
pub mod openlibrary;
pub mod openreview;
pub mod osf;
pub mod registry;
pub mod semantic_scholar;
pub mod sinta;
pub mod unpaywall;
pub mod util;
pub mod wikipedia;
pub mod worldbank;
pub mod zenodo;

use async_trait::async_trait;
use cendekia_net::HttpClient;
use cendekia_store::Store;
use cendekia_types::{
    DataSaver, Error, Ident, Kind, Query, Record, Result, Secret, Service, SettingsApi,
};
use std::sync::Arc;

/// Kemampuan sebuah penyedia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Caps {
    pub search: bool,
    pub lookup_by_id: bool,
    pub citations: bool,
    pub oa_locations: bool,
    /// Penyedia butuh kunci API milik pengguna untuk berfungsi penuh.
    pub requires_key: bool,
}

/// Sumber pengaturan yang dibutuhkan penyedia (dipenuhi `SettingsApi` milik Agen 1).
pub trait SettingsProvider: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn secret(&self, service: Service) -> Option<Secret>;
    fn polite_email(&self) -> Option<String>;
    fn campus_proxy(&self) -> Option<String>;
    fn data_saver(&self) -> DataSaver;
}

impl SettingsProvider for Arc<dyn SettingsApi> {
    fn get(&self, key: &str) -> Option<String> {
        SettingsApi::get(self.as_ref(), key)
    }
    fn secret(&self, service: Service) -> Option<Secret> {
        SettingsApi::secret(self.as_ref(), service)
    }
    fn polite_email(&self) -> Option<String> {
        SettingsApi::polite_email(self.as_ref())
    }
    fn campus_proxy(&self) -> Option<String> {
        SettingsApi::campus_proxy(self.as_ref())
    }
    fn data_saver(&self) -> DataSaver {
        SettingsApi::data_saver(self.as_ref())
    }
}

/// Pengaturan sederhana di memori untuk uji tanpa Kotlin.
#[derive(Default)]
pub struct MemorySettings {
    pub values: std::collections::HashMap<String, String>,
    /// Daftar (layanan, kunci); `Service` tidak mengimplementasikan `Hash`.
    pub secrets: Vec<(Service, String)>,
    pub email: Option<String>,
    pub proxy: Option<String>,
    pub saver: DataSaver,
}

impl MemorySettings {
    pub fn with_email(email: &str) -> Self {
        Self {
            email: Some(email.to_string()),
            ..Default::default()
        }
    }
    pub fn with_secret(mut self, service: Service, value: &str) -> Self {
        self.secrets.push((service, value.to_string()));
        self
    }
}

impl SettingsProvider for MemorySettings {
    fn get(&self, key: &str) -> Option<String> {
        self.values.get(key).cloned()
    }
    fn secret(&self, service: Service) -> Option<Secret> {
        self.secrets
            .iter()
            .find(|(s, _)| *s == service)
            .map(|(_, v)| Secret(v.clone()))
    }
    fn polite_email(&self) -> Option<String> {
        self.email.clone()
    }
    fn campus_proxy(&self) -> Option<String> {
        self.proxy.clone()
    }
    fn data_saver(&self) -> DataSaver {
        self.saver
    }
}

/// Alamat dasar seluruh sumber; dapat diganti saat uji ke server `wiremock`.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub openalex: String,
    pub crossref: String,
    pub semantic_scholar: String,
    pub core: String,
    pub doaj: String,
    pub europepmc: String,
    pub arxiv: String,
    pub openreview: String,
    pub unpaywall: String,
    pub oabutton: String,
    pub openlibrary: String,
    pub archive_org: String,
    pub doab: String,
    pub gutendex: String,
    pub google_books: String,
    pub worldbank: String,
    pub bps: String,
    pub ckan: String,
    pub zenodo: String,
    pub datacite: String,
    pub dataverse: String,
    pub osf: String,
    pub wikipedia_id: String,
    pub wikipedia_en: String,
    pub wikidata: String,
    pub wayback: String,
    pub orcid: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            openalex: "https://api.openalex.org".into(),
            crossref: "https://api.crossref.org".into(),
            semantic_scholar: "https://api.semanticscholar.org".into(),
            core: "https://api.core.ac.uk".into(),
            doaj: "https://doaj.org".into(),
            europepmc: "https://www.ebi.ac.uk/europepmc/webservices/rest".into(),
            arxiv: "https://export.arxiv.org".into(),
            openreview: "https://api2.openreview.net".into(),
            unpaywall: "https://api.unpaywall.org".into(),
            oabutton: "https://api.openaccessbutton.org".into(),
            openlibrary: "https://openlibrary.org".into(),
            archive_org: "https://archive.org".into(),
            doab: "https://directory.doabooks.org".into(),
            gutendex: "https://gutendex.com".into(),
            google_books: "https://www.googleapis.com".into(),
            worldbank: "https://api.worldbank.org".into(),
            bps: "https://webapi.bps.go.id".into(),
            ckan: "https://data.go.id".into(),
            zenodo: "https://zenodo.org".into(),
            datacite: "https://api.datacite.org".into(),
            dataverse: "https://dataverse.harvard.edu".into(),
            osf: "https://api.osf.io".into(),
            wikipedia_id: "https://id.wikipedia.org".into(),
            wikipedia_en: "https://en.wikipedia.org".into(),
            wikidata: "https://www.wikidata.org".into(),
            wayback: "https://web.archive.org".into(),
            orcid: "https://pub.orcid.org".into(),
        }
    }
}

/// Konteks satu panggilan penyedia (dokumen 6.1).
#[derive(Clone)]
pub struct Ctx {
    pub http: Arc<HttpClient>,
    pub store: Option<Arc<Store>>,
    pub settings: Arc<dyn SettingsProvider>,
    pub endpoints: Endpoints,
}

impl Ctx {
    pub fn new(
        http: Arc<HttpClient>,
        store: Option<Arc<Store>>,
        settings: Arc<dyn SettingsProvider>,
    ) -> Self {
        Self {
            http,
            store,
            settings,
            endpoints: Endpoints::default(),
        }
    }

    pub fn with_endpoints(mut self, endpoints: Endpoints) -> Self {
        self.endpoints = endpoints;
        self
    }
}

/// Antarmuka penyedia (dokumen 6.1).
#[async_trait]
pub trait Provider: Send + Sync {
    /// Kunci stabil (`"openalex"`, `"crossref"`, …) yang juga dipakai `Query.providers`.
    fn id(&self) -> &'static str;
    fn kinds(&self) -> &'static [Kind];
    fn capabilities(&self) -> Caps;
    async fn search(&self, q: &Query, ctx: &Ctx) -> Result<Vec<Record>>;
    async fn lookup(&self, id: &Ident, ctx: &Ctx) -> Result<Option<Record>>;
}

/// Galat baku untuk penyedia yang tidak mendukung operasi atau butuh kunci.
pub fn unsupported(provider: &str) -> Error {
    Error::Unavailable(format!("{provider}: operasi tidak didukung"))
}

pub fn needs_key(provider: &str, service: &str) -> Error {
    Error::Unavailable(format!(
        "{provider}: butuh kunci {service} (isi di Pengaturan → Kunci & akun layanan)"
    ))
}
