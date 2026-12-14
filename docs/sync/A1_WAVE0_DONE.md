# Gelombang 0 selesai (Agen 1)

- SHA commit kode: lihat riwayat PR `arena/466684be-cendekia2-sikikaaaaa` (commit "Gelombang 0: kerangka dan kontrak").
- F-ID selesai: tidak ada fitur utuh. Kerangka untuk seluruh F-ID Agen 1 sudah tersedia.
- API dan kontrak nyata: `cendekia-types` (seluruh trait Lampiran A.2, `CONTRACT_VERSION = 1`), `cendekia-store` (migrasi tiga folder), `cendekia-platform::StoreSettings`, `cendekia-ffi::compose`.
- Stub (diganti di W1–W2): `HttpClient` (hanya identitas), `NotInstalledIndex`, `UnavailableDownloads`, `EmptyGlossary`, `PlatformModule`, `DiscoveryModule`, `LibraryModule`.
- Permintaan terbuka untuk Agen 2 dan 3: tidak ada. Kerangka `ffi_discovery.rs`, `ffi_library.rs`, `feature-discovery`, dan `feature-library` sudah ada; isi sesuai kepemilikan.
- Batasan: lihat `docs/limits/A1.md`.
