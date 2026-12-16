# Gelombang 3 selesai (Agen 2) — data dan wawasan

- SHA commit: `877f321` (squash PR #30 → `8278391`).
- F-ID selesai (logika Rust): F08 (`DataEngine` mengimplementasikan `DataApi`), F21, F22, F23,
  F28, F29, F30, F31, F32, F43 (logika alert di `cendekia-search::orchestrator` + tabel
  `disc_saved_searches`/`disc_alerts`/`disc_seen_results`).
- API/kontrak nyata: `cendekia-data` (`DataEngine`, `catalog::find_all`, `fetch::fetch_for`,
  `claim::verify`, `DiscoveryPorter` domain `discovery`), `cendekia-insight` (`cite_map`,
  `citation_context`, `gap`, `novelty`, `wiki_door`, `trace`, `supervisor`).
- Belum: UI entri hub Data/Tulis/Alat, grafik `Heatmap`/`ForceGraph` (belum ada di `core-ui` A1),
  worker WorkManager F43, `Notifier` peringatan topik, `ffi_discovery.rs`.
- Permintaan terbuka: `to-a1_ffi-deps.md`, `to-a1_register-a2-migration.md`,
  `to-a1_secret-store.md` (BPS untuk F08/F21), `to-a1_uniffi-bindings-visibility.md`.
- Batasan: lihat `docs/limits/A2.md`.
