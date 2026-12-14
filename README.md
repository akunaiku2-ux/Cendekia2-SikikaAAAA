# Cendekia

Mesin pencari akademik terpadu untuk mahasiswa, dalam satu APK Android (arm64-v8a) tanpa server milik pemilik.
Inti Rust (`core/`) dan UI Kotlin Jetpack Compose (`android/`).

## Status
Gelombang 0: kerangka Rust (19 crate), kontrak antar-agen, Gradle multi-modul, dan CI dasar.
Fitur belum berfungsi kecuali bagian yang tercantum di `docs/features/A1.md` dan `docs/ARCHITECTURE.md`.

## Build
```bash
# Rust (butuh toolchain stable)
cargo test --workspace --all-features

# Android (butuh JDK 17, Android SDK, dan Gradle 8.10.2; wrapper belum di-commit)
cd android && gradle assembleDebug
```

## Struktur
- `core/`: crate Rust (lihat `docs/ARCHITECTURE.md`)
- `android/`: modul Gradle
- `docs/`: rencana, kontrak, kepemilikan jalur (`docs/OWNERSHIP.yml`), dan catatan per agen
- `data/`: data statis dan sumbernya (`*.source.md`)
- `tools/ci/`: penegakan kepemilikan jalur

## Lisensi
Apache-2.0 (lihat `LICENSE`).
