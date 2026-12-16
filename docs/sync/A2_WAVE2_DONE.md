# Gelombang 2 selesai (Agen 2) — akses dan kualitas

- SHA commit: `877f321` (squash PR #30 → `8278391`).
- F-ID selesai (logika Rust): F10, F11, F12, F13, F14, F15, F17, F18.
- API/kontrak nyata: `cendekia-access` (`AccessEngine` mengimplementasikan `AccessApi`),
  `cendekia-quality` (`QualityEngine` mengimplementasikan `IntegrityApi`), `cendekia-sources::license`,
  `cendekia-sources::jats`.
- Komponen bersama UI (`android/core-ui/.../components/discovery/**`, commit setelah merge):
  `RetractionBanner`, `CredibilityBadges`, `AccessStatusIcon`, `RecordCard` — menerima teks lewat
  parameter karena `core-ui` tidak punya `res/`.
- Belum: layar "Periksa jurnal", "Tautan mati", banner/lencana di kartu hasil (menunggu UI dan
  `ffi_discovery.rs`), worker mingguan F11 (WorkManager), kunci Wayback SPN (secret-store A1).
- Permintaan terbuka: sama seperti W1 + `to-a1_secret-store.md`.
- Batasan: lihat `docs/limits/A2.md`.
