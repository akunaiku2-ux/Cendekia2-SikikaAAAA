//! Fondasi dan layanan platform milik Agen 1: konteks inti, pengaturan, antrean unduhan (F45),
//! ekspor/impor (F53), umpan kesempatan (F44), glosarium (F33), berbagi (F54), dan logika peta (F49).

pub mod choropleth;
pub mod downloads;
pub mod export;
pub mod feeds;
pub mod glossary;
pub mod index_install;
pub mod keys_probe;
pub mod share;

use cendekia_index::NotInstalledIndex;
use cendekia_net::{user_agent, HttpClient, NetConfig};
use cendekia_store::{Store, MIGRATIONS};
use cendekia_types::{
    DataPorter, DataSaver, Error, GlossaryApi, IndexApi, Result, Secret, Service, SettingsApi,
};
use downloads::StoreDownloads;
use export::PlatformPorter;
use glossary::CsvGlossary;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Konteks yang dirakit sekali saat aplikasi dibuka dan dibagikan ke seluruh modul.
pub struct CoreCtx {
    pub data_dir: PathBuf,
    pub settings: Arc<StoreSettings>,
    pub http: Arc<HttpClient>,
    pub store: Arc<Store>,
    pub index: Arc<dyn IndexApi>,
    pub downloads: Arc<StoreDownloads>,
    pub glossary: Arc<dyn GlossaryApi>,
}

/// Membuka basis data di `data_dir` dan merakit seluruh konteks inti.
/// Email polite pool dibaca saat pembukaan; perubahan baru berlaku setelah aplikasi dibuka ulang.
pub fn open_core(data_dir: &Path, app_version: &str, repo_url: &str) -> Result<CoreCtx> {
    std::fs::create_dir_all(data_dir).map_err(|e| Error::Storage(e.to_string()))?;
    let store = Arc::new(Store::open(&data_dir.join("cendekia.db"), MIGRATIONS)?);
    let settings = Arc::new(StoreSettings::new(store.clone()));
    let ua = user_agent(app_version, repo_url, settings.polite_email().as_deref());
    let mut cfg = NetConfig::new(ua);
    cfg.data_saver = settings.data_saver();
    let http = HttpClient::new(cfg, Some(store.clone()))?;
    let downloads = Arc::new(StoreDownloads::new(
        store.clone(),
        data_dir.join("downloads"),
    ));
    Ok(CoreCtx {
        data_dir: data_dir.to_path_buf(),
        settings,
        http: Arc::new(http),
        store,
        // Shard yang terpasang (F56) dibuka bila ada; galat pembukaan tidak menggagalkan aplikasi,
        // dan indeks dilaporkan belum terpasang (`status().installed == false`).
        index: match index_install::IndexInstaller::new(data_dir.join("index")).open() {
            Ok(Some(idx)) => Arc::new(idx),
            _ => Arc::new(NotInstalledIndex),
        },
        downloads,
        glossary: Arc::new(CsvGlossary::bundled()?),
    })
}

/// Layanan platform yang diekspos ke composition root. `porters` adalah registri `DataPorter`
/// (F53/F54) yang diisi `cendekia-ffi::app` dari seluruh modul.
#[derive(Default)]
pub struct PlatformServices {
    pub porters: Vec<Arc<dyn DataPorter>>,
}

pub fn build(core: &CoreCtx) -> PlatformServices {
    let platform: Arc<dyn DataPorter> = Arc::new(PlatformPorter::new(
        core.store.clone(),
        core.data_dir.join("downloads"),
    ));
    PlatformServices {
        porters: vec![platform],
    }
}

/// `SettingsApi` berbasis `plat_settings_kv`. Kunci layanan (F57) menunggu Android Keystore.
pub struct StoreSettings {
    store: Arc<Store>,
}

impl StoreSettings {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store }
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.store.with_conn(|c| {
            c.execute(
                "INSERT INTO plat_settings_kv (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )
        })?;
        Ok(())
    }

    /// Menyimpan penghemat kuota (F55) sebagai JSON pada kunci `data_saver`.
    pub fn set_data_saver(&self, saver: DataSaver) -> Result<()> {
        let raw = serde_json::to_string(&saver).map_err(|e| Error::Invalid(e.to_string()))?;
        self.set("data_saver", &raw)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_data_saver() {
        let store = Arc::new(Store::open_in_memory(MIGRATIONS).expect("store"));
        let settings = StoreSettings::new(store);
        assert_eq!(settings.polite_email(), None);
        settings.set("polite_email", "  ").expect("set");
        assert_eq!(settings.polite_email(), None);
        settings.set("polite_email", "a@b.id").expect("set");
        assert_eq!(settings.polite_email().as_deref(), Some("a@b.id"));
        let saver = DataSaver {
            enabled: true,
            wifi_only: true,
            no_remote_images: true,
            max_download_mb: 10,
        };
        settings.set_data_saver(saver).expect("saver");
        assert_eq!(settings.data_saver(), saver);
    }
}
