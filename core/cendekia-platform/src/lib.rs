//! Fondasi dan layanan platform milik Agen 1. Gelombang 0 menyediakan composition-time
//! `CoreCtx`, pengaturan berbasis tabel `plat_settings_kv`, dan layanan yang belum
//! diimplementasikan (unduhan, glosarium) yang menjawab dengan `Unavailable`.

use cendekia_index::NotInstalledIndex;
use cendekia_net::HttpClient;
use cendekia_store::Store;
use cendekia_types::{
    DataPorter, DataSaver, DownloadApi, DownloadRequest, DownloadStatus, Error, GlossaryApi,
    IndexApi, Lang, Result, Secret, Service, SettingsApi,
};
use std::sync::Arc;

/// Konteks yang dirakit sekali saat aplikasi dibuka dan dibagikan ke seluruh modul.
pub struct CoreCtx {
    pub settings: Arc<dyn SettingsApi>,
    pub http: HttpClient,
    pub store: Arc<Store>,
    pub index: Arc<dyn IndexApi>,
    pub downloads: Arc<dyn DownloadApi>,
    pub glossary: Arc<dyn GlossaryApi>,
}

/// Layanan platform yang diekspos ke composition root. `porters` adalah registri `DataPorter`
/// (F53/F54) yang diisi `cendekia-ffi::app` dari seluruh modul.
#[derive(Default)]
pub struct PlatformServices {
    pub porters: Vec<Arc<dyn DataPorter>>,
}

pub fn build(_core: &CoreCtx) -> PlatformServices {
    PlatformServices::default()
}

/// `SettingsApi` berbasis `plat_settings_kv`. Kunci layanan (F57) menunggu Android Keystore di Gelombang 1.
pub struct StoreSettings {
    store: Arc<Store>,
}

impl StoreSettings {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }
}

impl SettingsApi for StoreSettings {
    fn get(&self, key: &str) -> Option<String> {
        self.store
            .with_conn(|c| {
                use rusqlite::OptionalExtension;
                c.query_row(
                    "SELECT value FROM plat_settings_kv WHERE key = ?1",
                    [key],
                    |row| row.get::<_, String>(0),
                )
                .optional()
            })
            .ok()
            .flatten()
    }

    fn secret(&self, _service: Service) -> Option<Secret> {
        None
    }

    fn polite_email(&self) -> Option<String> {
        self.get("polite_email").filter(|e| !e.trim().is_empty())
    }

    fn campus_proxy(&self) -> Option<String> {
        self.get("campus_proxy").filter(|p| !p.trim().is_empty())
    }

    fn data_saver(&self) -> DataSaver {
        self.get("data_saver")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }
}

/// Glosarium tanpa data. `tools/glossary` (F33, Gelombang 2) mengisi `data/glossary_id_en.csv`.
#[derive(Debug, Default)]
pub struct EmptyGlossary;

impl GlossaryApi for EmptyGlossary {
    fn expand(&self, _term: &str, _from: Lang, _to: Lang) -> Vec<String> {
        Vec::new()
    }
}

/// Antrean unduhan (F45) belum aktif; setiap permintaan ditolak dengan alasan yang jelas.
#[derive(Debug, Default)]
pub struct UnavailableDownloads;

impl DownloadApi for UnavailableDownloads {
    fn enqueue(&self, _req: DownloadRequest) -> Result<String> {
        Err(Error::Unavailable("download queue not yet enabled".into()))
    }
    fn status(&self, _id: &str) -> Result<DownloadStatus> {
        Err(Error::Unavailable("download queue not yet enabled".into()))
    }
}

/// Indeks yang belum dipasang; dipakai composition root sampai F56 aktif.
pub fn default_index() -> Arc<dyn IndexApi> {
    Arc::new(NotInstalledIndex)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_store::MIGRATIONS;

    #[test]
    fn settings_read_back_seeded_values() {
        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        store
            .with_conn(|c| {
                c.execute(
                    "INSERT INTO plat_settings_kv (key, value) VALUES ('polite_email', ' ')",
                    [],
                )
            })
            .expect("seed");
        let settings = StoreSettings::new(store);
        assert_eq!(settings.polite_email(), None);
        assert_eq!(settings.data_saver(), DataSaver::default());
        assert_eq!(settings.get("missing"), None);
    }
}
