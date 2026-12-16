# Gelombang 1 selesai (Agen 2) — logika pencarian

- SHA commit: `877f321` (digabung ke `main` lewat squash PR #30 → `8278391`).
- F-ID selesai (logika Rust): F01, F02, F03, F04 (mode 1 OAI-PMH), F05 (OAI + lencana statis),
  F06, F07, F09 (parsial: `Kind::Gov` via OpenAlex/Crossref; deep-link regulasi di UI belum).
- API/kontrak nyata: `cendekia-sources` (26 penyedia/parser + registri), `cendekia-search`
  (`DiscoveryEngine::search_outcome`, `lookup`, `record_by_id`, `search_outcome` dedup+RRF),
  migrasi `core/cendekia-store/migrations/a2/0001_discovery.sql` (11 tabel + FTS5).
- Belum: `ffi_discovery.rs` (stub; menunggu dep A1), UI tab Cari/detail rekaman, pendaftaran
  migrasi `a2` di `cendekia-store`.
- Permintaan terbuka ke A1: `to-a1_ffi-deps.md`, `to-a1_register-a2-migration.md`,
  `to-a1_secret-store.md`, `to-a1_uniffi-bindings-visibility.md`.
- Batasan: lihat `docs/limits/A2.md`.
