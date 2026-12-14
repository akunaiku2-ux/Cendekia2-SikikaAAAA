# Arsitektur

- **Rust** (`core/`): semua jaringan, parsing, database, peringkat, dan pemrosesan berkas. Dikompilasi ke `aarch64-linux-android`.
- **Kotlin** (`android/`): UI Jetpack Compose, navigasi, WorkManager, dan izin sistem.
- **Jembatan**: UniFFI mode proc-macro di `core/cendekia-ffi`. Binding Kotlin dihasilkan saat build dan tidak di-commit.
- **Data**: satu berkas SQLite (WAL) di penyimpanan privat aplikasi. Migrasi dari tiga folder (`migrations/a1|a2|a3`).
- **Tanpa server**: tidak ada backend, akun, atau pelacak. Panggilan jaringan langsung dari perangkat ke API publik.

## Lapisan Rust
| Crate | Peran | Status (W0) |
|---|---|---|
| cendekia-types | Tipe dan kontrak, fake (`testing`) | Lengkap untuk kontrak W0 |
| cendekia-net | User-Agent jujur | Kerangka; klien HTTP di W1 |
| cendekia-store | SQLite, migrasi, `plat_settings_kv` | Berfungsi |
| cendekia-graphlayout | Tata letak deterministik | Pengganti sementara (lingkaran) |
| cendekia-index | Indeks F56 | Belum terpasang (`Unavailable`) |
| cendekia-platform | `CoreCtx`, `StoreSettings`, layanan platform | Berfungsi sebagian |
| cendekia-ffi | Composition root dan jembatan | Berfungsi (`contract_version`) |
| crate A2/A3 | Kerangka | Diisi pemiliknya |

## Lapisan Kotlin
| Modul | Peran |
|---|---|
| app | Composition root, 5 tab, NavHost, deep link `cendekia://` |
| core-ui | Tema M3, `HubList`, `EmptyState`, ChartKit (Line, Bar) |
| contracts | Antarmuka `FeatureModule` dan layanan |
| feature-platform | `PlatformModule`, `WorkBackgroundTasks` |
| feature-discovery | Kerangka Agen 2 |
| feature-library | Kerangka Agen 3 |
