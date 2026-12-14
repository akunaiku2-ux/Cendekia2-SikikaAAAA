# Kontrak antar-agen (ringkasan)

Sumber kebenaran: `core/cendekia-types` (Rust) dan `android/contracts` (Kotlin). Dokumen ini hanya ringkasan.

- Versi: `CONTRACT_VERSION = 1` (Rust dan Kotlin). Dibekukan setelah `docs/sync/A1_WAVE0_DONE.md`.
- Perubahan setelah pembekuan hanya aditif: field atau metode baru dengan nilai default, varian enum baru.
- Nama, tipe, dan semantik yang sudah ada tidak boleh berubah.
- Permintaan perubahan: `docs/handoff/<agen>/to-a1_<slug>.md` dengan `type: contract-change`.

## Penyedia dan pemakai
| Kontrak | Penyedia |
|---|---|
| `DiscoveryApi`, `AccessApi`, `IntegrityApi`, `DataApi` | Agen 2 |
| `LibraryApi`, `CitationApi`, `TextCheckApi`, `ReadingApi`, `TranslationService` | Agen 3 |
| `IndexApi`, `GlossaryApi`, `DownloadApi`, `SettingsApi` | Agen 1 |
| `DataPorter` | Tiap agen untuk datanya |
| `FeatureModule`, `HubEntry`, `SettingsSection`, `ServiceBundle`, `BackgroundTasks`, `Notifier` | Agen 1 (antarmuka) |

## Komposisi
`cendekia_ffi::compose(&CoreCtx, &ForeignDeps) -> AppCore` memanggil `cendekia_platform::build`,
`ffi_discovery::build`, dan `ffi_library::build`. Di sisi Kotlin, `CendekiaApp`/`AppGraph` membuat
`PlatformModule`, `DiscoveryModule`, dan `LibraryModule`.
