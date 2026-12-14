# Agen 1 — Gelombang 0.5 (optimasi CI) selesai

- SHA commit (isi CI, sudah hijau di PR #5): `0792d26`
- Teknologi terdeteksi: Rust/Cargo (`core/`), Gradle/Android (`android/`). Tidak ada Node, Flutter, atau Python di workflow.
- Cache:
  - Rust: `Swatinem/rust-cache@v2`, `shared-key: workspace`, `save-if` hanya di `main`.
  - Gradle: `gradle/actions/setup-gradle@v4`, `cache-read-only` pada PR. `setup-java` tanpa `cache: gradle`.
  - PDFium dan `cargo-ndk` belum dipakai; belum di-cache.
- Pemicu: `push` hanya `main`; `pull_request` hanya ke `main`; `release.yml` pada tag `v*` atau manual; tidak ada eksekusi ganda.
- Concurrency: `ci.yml` dengan `cancel-in-progress: true`; `release.yml` dengan `cancel-in-progress: false` (membatalkan rilis di tengah dapat meninggalkan Release setengah jadi).
- Debug/release: PR → `assembleDebug lintDebug`; push ke `main` → `assembleRelease`; tag → `release.yml` (`assembleRelease`).
- Validasi: `workflow-lint` menjalankan actionlint 1.7.7; galat di `release.yml` (SC2012) sudah diperbaiki.
- Job `ownership` tetap berjalan pada PR.

## Perilaku baru untuk Agen 2 dan 3
- Jangan mengubah `.github/**`. Butuh langkah CI baru? Ajukan handoff ke a1.
- Kumpulkan perubahan dalam satu PR; setiap push ke PR memicu ulang seluruh job.

## Batasan yang diketahui
- `index.yml` (F56) belum ada; menunggu `tools/harvest`.
- `scripts/fetch_pdfium.sh` belum ada; PDFium belum masuk APK.
- Belum ada perlindungan branch `main` (butuh izin admin); usulan pengaturan ada di README.
