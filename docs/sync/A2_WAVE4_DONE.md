# Gelombang 4 selesai (Agen 2) — UI modul penemuan

- SHA commit: `5b0e635` (di-merge ke `main` lewat PR #34 → `b171031`, 2026-12-16). CI run
  `49708326509`: workflow-lint, ownership, rust, **android** (assembleDebug + lintDebug) semuanya
  hijau — kompilasi Kotlin pertama untuk seluruh `feature-discovery` lolos.
- F-ID yang mendapat UI (belum tersambung Rust, memakai `UnwiredDiscoveryRepository`): F01–F12,
  F13–F15, F17, F18, F21, F28–F32, F43; F09 mode deep-link + `RegulationScreen`; F22/F23 belum
  punya layar (`ForceGraph` belum ada di `core-ui`).
- API/kontrak nyata yang dipakai: `Contracts.kt` (`FeatureModule`, `ServiceBundle`, `AccessActions`,
  `DiscoveryActions`, `LibraryActions`, `CitationActions`, `ReadingActions`, `TranslationService`,
  `BackgroundTasks`, `SettingsSection`, `HubEntry`, `PrimaryTab`, `Notifier`, `NotifChannel`);
  `core-ui` (`RecordCard`, `CredibilityBadges`, `RetractionBanner`, `AccessStatusIcon`, `EmptyState`,
  `LineChart`/`ChartPoint`).
- Berkas: `android/feature-discovery/src/main/kotlin/app/cendekia/discovery/**` (13 berkas Kotlin,
  ±2.300 baris), `android/feature-discovery/src/main/res/values*/strings.xml` (115 kunci `disc_*`
  id + en), `android/feature-discovery/build.gradle.kts` (+ coroutines).
- Belum: `ffi_discovery.rs` + `FfiDiscoveryRepository`, `DiscoveryRuntime.notifier` (A1),
  pendaftaran migrasi `a2`, secret-store (A1), layar F22/F23, kompilasi Kotlin pertama (CI).
- Dokumen: `docs/features/A2.md` (kolom UI/FFI), `docs/limits/A2.md` §1–2, `docs/progress/A2.md`.
- Batasan: UI belum pernah dikompilasi di sandbox — lihat `docs/limits/A2.md` §1.
